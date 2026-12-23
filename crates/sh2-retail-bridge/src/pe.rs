//! Bounds-checked PE32 x86 image parser for `sh2pc.exe` `.text` signature resolution.

use crate::{BridgeError, Result};

/// Parsed PE32 section descriptor mapping virtual addresses to raw file offsets.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PeSection {
    /// ASCII section name (e.g., `".text"`, `".rdata"`, `".data"`).
    pub name: String,
    /// Virtual address (`image_base + virtual_address`).
    pub va_start: u32,
    /// Virtual size in memory (bytes).
    pub virtual_size: u32,
    /// Raw offset inside the on-disk PE file (bytes).
    pub raw_offset: usize,
    /// Raw size on disk (bytes).
    pub raw_size: usize,
}

/// Owned PE32 image bytes with parsed header metadata and section map.
#[derive(Debug, Clone)]
pub struct PeImage {
    bytes: Vec<u8>,
    image_base: u32,
    sections: Vec<PeSection>,
}

impl PeImage {
    /// Parse a PE32 executable from raw bytes.
    pub fn parse(bytes: Vec<u8>) -> Result<Self> {
        if bytes.len() < 0x40 || &bytes[0..2] != b"MZ" {
            return Err(BridgeError::InvalidPe("missing MZ header".into()));
        }
        let pe_off = read_u32_le(&bytes, 0x3C)? as usize;
        if pe_off + 24 > bytes.len() || &bytes[pe_off..pe_off + 4] != b"PE\0\0" {
            return Err(BridgeError::InvalidPe("missing PE signature".into()));
        }

        let machine = read_u16_le(&bytes, pe_off + 4)?;
        if machine != 0x014C {
            return Err(BridgeError::InvalidPe(format!(
                "expected x86 PE32 machine 0x014C, got 0x{machine:04X}"
            )));
        }

        let num_sections = read_u16_le(&bytes, pe_off + 6)? as usize;
        let opt_header_size = read_u16_le(&bytes, pe_off + 20)? as usize;
        let opt_off = pe_off + 24;
        if opt_off + opt_header_size > bytes.len() || opt_header_size < 32 {
            return Err(BridgeError::InvalidPe("truncated optional header".into()));
        }

        let opt_magic = read_u16_le(&bytes, opt_off)?;
        if opt_magic != 0x010B {
            return Err(BridgeError::InvalidPe(format!(
                "expected PE32 magic 0x010B, got 0x{opt_magic:04X}"
            )));
        }

        let image_base = read_u32_le(&bytes, opt_off + 28)?;
        let sec_table_off = opt_off + opt_header_size;
        let sec_table_end = sec_table_off
            .checked_add(num_sections.saturating_mul(40))
            .ok_or_else(|| BridgeError::InvalidPe("section table overflow".into()))?;
        if sec_table_end > bytes.len() {
            return Err(BridgeError::InvalidPe("truncated section table".into()));
        }

        let mut sections = Vec::with_capacity(num_sections);
        for i in 0..num_sections {
            let s = sec_table_off + i * 40;
            let raw_name = &bytes[s..s + 8];
            let nul = raw_name.iter().position(|&b| b == 0).unwrap_or(8);
            let name = String::from_utf8_lossy(&raw_name[..nul]).into_owned();
            let virtual_size = read_u32_le(&bytes, s + 8)?;
            let virtual_address = read_u32_le(&bytes, s + 12)?;
            let raw_size = read_u32_le(&bytes, s + 16)? as usize;
            let raw_offset = read_u32_le(&bytes, s + 20)? as usize;
            let va_start = image_base.wrapping_add(virtual_address);
            sections.push(PeSection {
                name,
                va_start,
                virtual_size,
                raw_offset,
                raw_size,
            });
        }

        Ok(Self {
            bytes,
            image_base,
            sections,
        })
    }

    /// Raw file bytes.
    pub fn bytes(&self) -> &[u8] {
        &self.bytes
    }

    /// Preferred PE image base VA (typically `0x00400000` for `sh2pc.exe`).
    pub fn image_base(&self) -> u32 {
        self.image_base
    }

    /// Parsed section descriptors.
    pub fn sections(&self) -> &[PeSection] {
        &self.sections
    }

    /// Translate a 32-bit virtual address to its raw file offset, if mapped on disk.
    pub fn va_to_file_offset(&self, va: u32) -> Option<usize> {
        for sec in &self.sections {
            let span = sec.raw_size as u32;
            if va >= sec.va_start && va < sec.va_start.saturating_add(span) {
                let off = sec.raw_offset + (va - sec.va_start) as usize;
                if off < self.bytes.len() {
                    return Some(off);
                }
            }
        }
        None
    }

    /// Translate a raw file offset to its 32-bit virtual address.
    pub fn file_offset_to_va(&self, offset: usize) -> Option<u32> {
        for sec in &self.sections {
            if offset >= sec.raw_offset && offset < sec.raw_offset.saturating_add(sec.raw_size) {
                return Some(sec.va_start.wrapping_add((offset - sec.raw_offset) as u32));
            }
        }
        None
    }

    /// Read a little-endian `u32` at virtual address `va`.
    pub fn read_u32_va(&self, va: u32) -> Option<u32> {
        let off = self.va_to_file_offset(va)?;
        read_u32_le(&self.bytes, off).ok()
    }

    /// Read a byte slice of length `len` at virtual address `va`.
    pub fn read_bytes_va(&self, va: u32, len: usize) -> Option<&[u8]> {
        let off = self.va_to_file_offset(va)?;
        self.bytes.get(off..off.checked_add(len)?)
    }

    /// Search for `pattern` starting with an exact check at `hint_va` (matching SH2:EE's
    /// `SearchAndGetAddresses`), then falling back to a unique scan within `[hint_va - window,
    /// hint_va + window]` clamped to `.text`.
    pub fn find_unique_near_va(&self, hint_va: u32, window: u32, pattern: &[u8]) -> Option<u32> {
        if pattern.is_empty() {
            return None;
        }
        if self.read_bytes_va(hint_va, pattern.len()) == Some(pattern) {
            return Some(hint_va);
        }
        let text = self.sections.iter().find(|s| s.name == ".text")?;
        let text_va_end = text.va_start.saturating_add(text.raw_size as u32);
        let lo_va = hint_va.saturating_sub(window).max(text.va_start);
        let hi_va = hint_va.saturating_add(window).min(text_va_end);
        if lo_va >= hi_va {
            return None;
        }

        let lo_off = self.va_to_file_offset(lo_va)?;
        let hi_off = text.raw_offset + (hi_va - text.va_start) as usize;
        let hay = self.bytes.get(lo_off..hi_off.min(self.bytes.len()))?;

        let mut found: Option<u32> = None;
        let mut cursor = 0usize;
        while cursor + pattern.len() <= hay.len() {
            if let Some(rel) = find_subslice(&hay[cursor..], pattern) {
                let match_off = lo_off + cursor + rel;
                let match_va = self.file_offset_to_va(match_off)?;
                if found.is_some() {
                    return None;
                }
                found = Some(match_va);
                cursor += rel + 1;
            } else {
                break;
            }
        }
        found
    }
}

fn find_subslice(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack.windows(needle.len()).position(|w| w == needle)
}

fn read_u16_le(bytes: &[u8], off: usize) -> Result<u16> {
    let slice = bytes
        .get(off..off + 2)
        .ok_or_else(|| BridgeError::InvalidPe(format!("EOF reading u16 at 0x{off:X}")))?;
    Ok(u16::from_le_bytes([slice[0], slice[1]]))
}

fn read_u32_le(bytes: &[u8], off: usize) -> Result<u32> {
    let slice = bytes
        .get(off..off + 4)
        .ok_or_else(|| BridgeError::InvalidPe(format!("EOF reading u32 at 0x{off:X}")))?;
    Ok(u32::from_le_bytes([slice[0], slice[1], slice[2], slice[3]]))
}
