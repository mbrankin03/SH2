//! Minimal pure-Rust ZIP archive reader supporting Store (`0`) and Deflate (`8`) entries (`SH2-299`).

use std::io::Read;
use std::path::PathBuf;

use flate2::read::DeflateDecoder;
use flate2::Crc;

use super::package::{validate_zip_entry_path, DriverPackageError};

/// Maximum uncompressed size permitted per archive entry (128 MiB) to guard against zip bombs.
pub(super) const MAX_ENTRY_UNCOMPRESSED_BYTES: usize = 128 * 1024 * 1024;

pub(super) const ZIP_EOCD_SIG: u32 = 0x0605_4b50;
pub(super) const ZIP_CD_SIG: u32 = 0x0201_4b50;
pub(super) const ZIP_LFH_SIG: u32 = 0x0403_4b50;
pub(super) const ZIP_METHOD_STORE: u16 = 0;
pub(super) const ZIP_METHOD_DEFLATE: u16 = 8;

/// Decoded file entry extracted from a validated ZIP archive.
pub(super) struct ZipEntry {
    pub(super) rel_path: PathBuf,
    pub(super) raw_name: String,
    pub(super) data: Vec<u8>,
}

fn checked_offset(base: usize, delta: usize, label: &str) -> Result<usize, DriverPackageError> {
    base.checked_add(delta)
        .ok_or_else(|| DriverPackageError::InvalidZip(format!("{label} overflowed usize")))
}

fn read_u16_le(bytes: &[u8], offset: usize) -> Result<u16, DriverPackageError> {
    let end = checked_offset(offset, 2, "u16 offset")?;
    let slice = bytes
        .get(offset..end)
        .ok_or_else(|| DriverPackageError::InvalidZip("unexpected EOF reading u16".to_string()))?;
    Ok(u16::from_le_bytes([slice[0], slice[1]]))
}

fn read_u32_le(bytes: &[u8], offset: usize) -> Result<u32, DriverPackageError> {
    let end = checked_offset(offset, 4, "u32 offset")?;
    let slice = bytes
        .get(offset..end)
        .ok_or_else(|| DriverPackageError::InvalidZip("unexpected EOF reading u32".to_string()))?;
    Ok(u32::from_le_bytes([slice[0], slice[1], slice[2], slice[3]]))
}

fn find_eocd(bytes: &[u8]) -> Result<usize, DriverPackageError> {
    if bytes.len() < 22 {
        return Err(DriverPackageError::InvalidZip(
            "archive smaller than 22-byte EOCD record".to_string(),
        ));
    }
    let min_pos = bytes.len().saturating_sub(22 + usize::from(u16::MAX));
    let mut pos = bytes.len() - 22;
    loop {
        if read_u32_le(bytes, pos)? == ZIP_EOCD_SIG {
            let comment_len = usize::from(read_u16_le(bytes, pos + 20)?);
            let eocd_end = checked_offset(pos, 22, "EOCD header")
                .and_then(|v| checked_offset(v, comment_len, "EOCD comment"))?;
            if eocd_end == bytes.len() {
                return Ok(pos);
            }
        }
        if pos == min_pos {
            break;
        }
        pos -= 1;
    }
    Err(DriverPackageError::InvalidZip(
        "End of Central Directory record not found".to_string(),
    ))
}

/// Parses and validates all file entries in a ZIP archive, verifying paths and IEEE CRC-32.
pub(super) fn read_zip_entries(bytes: &[u8]) -> Result<Vec<ZipEntry>, DriverPackageError> {
    let eocd_pos = find_eocd(bytes)?;
    let entry_count = usize::from(read_u16_le(bytes, eocd_pos + 10)?);
    let cd_size = read_u32_le(bytes, eocd_pos + 12)? as usize;
    let cd_offset = read_u32_le(bytes, eocd_pos + 16)? as usize;
    let cd_end = cd_offset
        .checked_add(cd_size)
        .filter(|&end| end <= eocd_pos)
        .ok_or_else(|| {
            DriverPackageError::InvalidZip("Central Directory exceeds archive bounds".to_string())
        })?;

    let mut entries = Vec::with_capacity(entry_count);
    let mut cursor = cd_offset;
    for _ in 0..entry_count {
        let name_start = checked_offset(cursor, 46, "Central Directory header")?;
        if name_start > cd_end || read_u32_le(bytes, cursor)? != ZIP_CD_SIG {
            return Err(DriverPackageError::InvalidZip(
                "invalid Central Directory header".to_string(),
            ));
        }
        let method = read_u16_le(bytes, cursor + 10)?;
        let expected_crc = read_u32_le(bytes, cursor + 16)?;
        let compressed_size = read_u32_le(bytes, cursor + 20)? as usize;
        let uncompressed_size = read_u32_le(bytes, cursor + 24)? as usize;
        let name_len = usize::from(read_u16_le(bytes, cursor + 28)?);
        let extra_len = usize::from(read_u16_le(bytes, cursor + 30)?);
        let comment_len = usize::from(read_u16_le(bytes, cursor + 32)?);
        let local_header_offset = read_u32_le(bytes, cursor + 42)? as usize;

        let name_end = checked_offset(name_start, name_len, "Central Directory filename")?;
        let next_cursor = checked_offset(name_end, extra_len, "Central Directory extra")
            .and_then(|v| checked_offset(v, comment_len, "Central Directory comment"))?;
        if name_end > cd_end || next_cursor > cd_end {
            return Err(DriverPackageError::InvalidZip(
                "Central Directory entry exceeds bounds".to_string(),
            ));
        }
        let raw_name = std::str::from_utf8(&bytes[name_start..name_end])
            .map_err(|_| DriverPackageError::InvalidZip("non-UTF-8 ZIP entry name".to_string()))?
            .to_string();
        cursor = next_cursor;

        // Skip directory entries while still checking their paths for zip-slip traversal.
        if raw_name.ends_with('/') {
            let trimmed = raw_name.trim_end_matches('/');
            if !trimmed.is_empty() {
                let _ = validate_zip_entry_path(trimmed)?;
            }
            continue;
        }
        let rel_path = validate_zip_entry_path(&raw_name)?;

        if uncompressed_size > MAX_ENTRY_UNCOMPRESSED_BYTES {
            return Err(DriverPackageError::InvalidZip(format!(
                "entry `{raw_name}` exceeds maximum permitted size ({uncompressed_size} bytes)"
            )));
        }
        let lfh_fixed_end = checked_offset(local_header_offset, 30, "local file header")?;
        if lfh_fixed_end > bytes.len() || read_u32_le(bytes, local_header_offset)? != ZIP_LFH_SIG {
            return Err(DriverPackageError::InvalidZip(format!(
                "invalid local file header for `{raw_name}`"
            )));
        }
        let local_name_len = usize::from(read_u16_le(bytes, local_header_offset + 26)?);
        let local_extra_len = usize::from(read_u16_le(bytes, local_header_offset + 28)?);
        let data_start = checked_offset(lfh_fixed_end, local_name_len, "local header filename")
            .and_then(|v| checked_offset(v, local_extra_len, "local header extra"))?;
        let data_end = data_start
            .checked_add(compressed_size)
            .filter(|&end| end <= bytes.len())
            .ok_or_else(|| {
                DriverPackageError::InvalidZip(format!("entry `{raw_name}` payload out of bounds"))
            })?;
        let compressed = &bytes[data_start..data_end];

        let data = match method {
            ZIP_METHOD_STORE => {
                if compressed_size > MAX_ENTRY_UNCOMPRESSED_BYTES
                    || compressed_size != uncompressed_size
                {
                    return Err(DriverPackageError::InvalidZip(format!(
                        "stored entry `{raw_name}` size mismatch (compressed={compressed_size}, uncompressed={uncompressed_size})"
                    )));
                }
                compressed.to_vec()
            }
            ZIP_METHOD_DEFLATE => {
                let decoder = DeflateDecoder::new(compressed);
                let mut out = Vec::with_capacity(uncompressed_size.min(4 * 1024 * 1024));
                decoder
                    .take((MAX_ENTRY_UNCOMPRESSED_BYTES + 1) as u64)
                    .read_to_end(&mut out)?;
                if out.len() > MAX_ENTRY_UNCOMPRESSED_BYTES {
                    return Err(DriverPackageError::InvalidZip(format!(
                        "deflated entry `{raw_name}` exceeded maximum permitted size"
                    )));
                }
                if out.len() != uncompressed_size {
                    return Err(DriverPackageError::InvalidZip(format!(
                        "deflated entry `{raw_name}` length mismatch (actual={}, header={uncompressed_size})",
                        out.len()
                    )));
                }
                out
            }
            other => return Err(DriverPackageError::UnsupportedCompression(other)),
        };

        let mut crc = Crc::new();
        crc.update(&data);
        let actual_crc = crc.sum();
        if actual_crc != expected_crc {
            return Err(DriverPackageError::CrcMismatch {
                entry: raw_name,
                expected: expected_crc,
                actual: actual_crc,
            });
        }

        entries.push(ZipEntry {
            rel_path,
            raw_name,
            data,
        });
    }

    Ok(entries)
}
