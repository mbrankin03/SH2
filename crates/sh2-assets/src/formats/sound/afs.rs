use super::{parse_single_wav, WavEntry, AFS_MAGIC, RIFF_MAGIC, WAVE_MAGIC};
use crate::error::AssetError;
use crate::formats::binary::read_u32;

/// Byte offset descriptor for a single entry inside an `AFS\0` container (`voice.afs`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AfsEntry {
    /// Entry index (`0..count`).
    pub index: usize,
    /// Byte offset from the start of the `.afs` file.
    pub offset: u32,
    /// Byte length of the entry payload.
    pub length: u32,
}

/// Parsed directory index of an `AFS\0` container (`data/sound/adx/voice/voice.afs` or `sh2e/sound/adx/voice/voice.afs`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AfsArchiveIndex {
    /// Indexed entries in sequential order (`159` entries in retail `voice.afs`).
    pub entries: Vec<AfsEntry>,
}

impl AfsArchiveIndex {
    /// Returns the entry descriptor at `index`, if present.
    pub fn get(&self, index: usize) -> Option<&AfsEntry> {
        self.entries.get(index)
    }

    /// Extracts the raw byte slice for `index` from the backing `.afs` buffer.
    pub fn slice_entry<'a>(
        &self,
        afs_data: &'a [u8],
        index: usize,
    ) -> Result<&'a [u8], AssetError> {
        let entry = self.entries.get(index).ok_or_else(|| {
            AssetError::InvalidData(format!(
                "AFS entry index {index} out of bounds (count = {})",
                self.entries.len()
            ))
        })?;
        let start = entry.offset as usize;
        let end = start.saturating_add(entry.length as usize);
        if end > afs_data.len() {
            return Err(AssetError::BufferUnderflow {
                required: end,
                available: afs_data.len(),
            });
        }
        Ok(&afs_data[start..end])
    }
}

/// Parses the header and offset/size directory table of an `AFS\0` archive (`voice.afs`).
///
/// Format:
/// - `0x00..0x04`: `"AFS\0"` (`[0x41, 0x46, 0x53, 0x00]`)
/// - `0x04..0x08`: `u32` little-endian `entry_count` (`159` in `voice.afs`)
/// - `0x08..`: `entry_count` pairs of `(offset: u32, length: u32)` little-endian.
pub fn parse_afs_index(data: &[u8]) -> Result<AfsArchiveIndex, AssetError> {
    if data.len() < 8 {
        return Err(AssetError::BufferUnderflow {
            required: 8,
            available: data.len(),
        });
    }
    if data[0..4] != AFS_MAGIC {
        return Err(AssetError::InvalidMagic {
            expected: &AFS_MAGIC,
            found: data[0..4].to_vec(),
        });
    }

    let count = read_u32(data, 4)? as usize;
    let table_end = 8usize.saturating_add(count.saturating_mul(8));
    if table_end > data.len() {
        return Err(AssetError::BufferUnderflow {
            required: table_end,
            available: data.len(),
        });
    }

    let mut entries = Vec::with_capacity(count);
    for index in 0..count {
        let p = 8 + index * 8;
        let offset = read_u32(data, p)?;
        let length = read_u32(data, p + 4)?;
        entries.push(AfsEntry {
            index,
            offset,
            length,
        });
    }

    Ok(AfsArchiveIndex { entries })
}

/// Extracts and decodes an audio entry from an `AFS\0` archive (`voice.afs`) into a [`WavEntry`].
///
/// Supports both:
/// - Standard CRI ADX streams (`0x8000` header magic, used in `data/sound/adx/voice/voice.afs` and most `sh2e` entries), and
/// - Embedded RIFF WAVE streams (`"RIFF"..."WAVE"`, used in `sh2e/sound/adx/voice/voice.afs` for entries like `17`, `24`, and `35`).
pub fn decode_afs_entry_to_wav(
    afs_data: &[u8],
    entry_index: usize,
) -> Result<WavEntry, AssetError> {
    let index = parse_afs_index(afs_data)?;
    let slice = index.slice_entry(afs_data, entry_index)?;
    decode_afs_slice_to_wav(slice, entry_index as u32)
}

/// Reads the raw bytes of a single `AFS\0` archive entry (`entry_index`) from a seekable reader
/// without loading the entire archive file (e.g. `voice.afs`) into memory.
///
/// Validates the 8-byte `AFS\0` header, TOC table bounds, entry index, and entry byte range
/// against the stream length before seeking directly to the entry payload.
pub fn read_afs_entry_from_reader<R: std::io::Read + std::io::Seek>(
    reader: &mut R,
    entry_index: usize,
) -> Result<Vec<u8>, AssetError> {
    use std::io::SeekFrom;

    let file_len = reader.seek(SeekFrom::End(0))?;
    if file_len < 8 {
        return Err(AssetError::BufferUnderflow {
            required: 8,
            available: file_len as usize,
        });
    }

    reader.seek(SeekFrom::Start(0))?;
    let mut header = [0u8; 8];
    reader.read_exact(&mut header)?;
    if header[0..4] != AFS_MAGIC {
        return Err(AssetError::InvalidMagic {
            expected: &AFS_MAGIC,
            found: header[0..4].to_vec(),
        });
    }

    let count = u32::from_le_bytes([header[4], header[5], header[6], header[7]]) as usize;
    let table_bytes = (count as u64)
        .checked_mul(8)
        .and_then(|n| n.checked_add(8))
        .ok_or_else(|| AssetError::InvalidData(format!("AFS entry count overflow ({count})")))?;
    if table_bytes > file_len {
        return Err(AssetError::BufferUnderflow {
            required: usize::try_from(table_bytes).unwrap_or(usize::MAX),
            available: usize::try_from(file_len).unwrap_or(usize::MAX),
        });
    }

    if entry_index >= count {
        return Err(AssetError::InvalidData(format!(
            "AFS entry index {entry_index} out of bounds (count = {count})"
        )));
    }

    let toc_offset = 8u64 + (entry_index as u64) * 8;
    reader.seek(SeekFrom::Start(toc_offset))?;
    let mut toc_entry = [0u8; 8];
    reader.read_exact(&mut toc_entry)?;
    let offset = u32::from_le_bytes([toc_entry[0], toc_entry[1], toc_entry[2], toc_entry[3]]);
    let length = u32::from_le_bytes([toc_entry[4], toc_entry[5], toc_entry[6], toc_entry[7]]);

    let end = (offset as u64).checked_add(length as u64).ok_or_else(|| {
        AssetError::InvalidData(format!(
            "AFS entry {entry_index} range overflow (offset={offset}, length={length})"
        ))
    })?;
    if end > file_len {
        return Err(AssetError::BufferUnderflow {
            required: usize::try_from(end).unwrap_or(usize::MAX),
            available: usize::try_from(file_len).unwrap_or(usize::MAX),
        });
    }

    reader.seek(SeekFrom::Start(offset as u64))?;
    let mut payload = vec![0u8; length as usize];
    reader.read_exact(&mut payload)?;
    Ok(payload)
}

/// Seeks to and decodes a single audio entry (`entry_index`) from an `AFS\0` archive reader
/// (`voice.afs`) into a [`WavEntry`] without reading the full archive into memory.
pub fn decode_afs_entry_from_reader<R: std::io::Read + std::io::Seek>(
    reader: &mut R,
    entry_index: usize,
) -> Result<WavEntry, AssetError> {
    let payload = read_afs_entry_from_reader(reader, entry_index)?;
    decode_afs_slice_to_wav(&payload, entry_index as u32)
}

/// Decodes a raw slice extracted from an `AFS\0` entry (either `RIFF....WAVE` or CRI ADX `0x8000`) into a [`WavEntry`].
pub fn decode_afs_slice_to_wav(slice: &[u8], id: u32) -> Result<WavEntry, AssetError> {
    if slice.len() >= 12 && slice[0..4] == RIFF_MAGIC && slice[8..12] == WAVE_MAGIC {
        return parse_single_wav(slice, id);
    }

    let (header, pcm_bytes) = crate::formats::adx::decode_adx_to_pcm_i16_le(slice)?;

    Ok(WavEntry {
        id,
        channels: header.channels,
        sample_rate: header.sample_rate,
        bits_per_sample: 16,
        data: pcm_bytes,
        loops: header.has_loop,
        loop_start: header.loop_start_sample,
        loop_end: header.loop_end_sample,
    })
}
