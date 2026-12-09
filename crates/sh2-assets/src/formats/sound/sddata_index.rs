//! Lightweight file-offset indexer and on-demand reader for `sddata.bin` (`SH2-297`).
//!
//! Retail PC (`~18 MB`) and SH2:EE 48 kHz lossless (`~120–160 MB`) `sddata.bin` archives pack 417
//! RIFF WAVE files back-to-back. Indexing each entry's metadata and PCM file offset by seeking
//! past `data` chunk payloads avoids loading or permanently retaining all 417 raw PCM buffers in RAM.

use std::fs::File;
use std::io::{BufReader, Read, Seek, SeekFrom};
use std::path::Path;

use super::{parse_wav_smpl_loop, WavEntry, RIFF_MAGIC, WAVE_MAGIC};
use crate::error::AssetError;
use crate::formats::binary::{read_u16, read_u32};

/// Lightweight metadata and file-offset descriptor for a single RIFF WAVE entry inside `sddata.bin` (`SH2-297`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SddataEntryMeta {
    /// Zero-based entry index in `sddata.bin` (`0..417`).
    pub id: u32,
    /// Byte offset of the entry's `RIFF....WAVE` header from the start of `sddata.bin`.
    pub file_offset: u64,
    /// Total byte span of the entry in `sddata.bin` (up to the next `RIFF` header or EOF).
    pub byte_len: u32,
    /// Byte offset of the raw PCM `data` chunk payload from the start of `sddata.bin`.
    pub pcm_file_offset: u64,
    /// Byte length of the raw PCM `data` chunk payload.
    pub pcm_byte_len: u32,
    /// Number of audio channels (`1` mono, `2` stereo).
    pub channels: u16,
    /// Sample rate in Hertz (`16000`/`22050`/`48000`).
    pub sample_rate: u32,
    /// Quantization bit depth (typically `16`).
    pub bits_per_sample: u16,
    /// Whether this sound effect loops continuously during playback.
    pub loops: bool,
    /// Start loop sample offset if looping.
    pub loop_start: u32,
    /// End loop sample offset if looping.
    pub loop_end: u32,
}

impl SddataEntryMeta {
    /// Builds an [`SddataEntryMeta`] from an in-memory [`WavEntry`] (for synthetic test banks).
    #[must_use]
    pub fn from_wav_entry(wav: &WavEntry) -> Self {
        Self {
            id: wav.id,
            file_offset: 0,
            byte_len: wav.data.len() as u32,
            pcm_file_offset: 0,
            pcm_byte_len: wav.data.len() as u32,
            channels: wav.channels,
            sample_rate: wav.sample_rate,
            bits_per_sample: wav.bits_per_sample,
            loops: wav.loops,
            loop_start: wav.loop_start,
            loop_end: wav.loop_end,
        }
    }
}

fn read_bytes_at<R: Read + Seek>(
    reader: &mut R,
    pos: u64,
    buf: &mut [u8],
) -> Result<(), AssetError> {
    reader.seek(SeekFrom::Start(pos))?;
    reader.read_exact(buf)?;
    Ok(())
}

fn is_riff_wave_at_reader<R: Read + Seek>(reader: &mut R, file_len: u64, pos: u64) -> bool {
    if pos.saturating_add(12) > file_len {
        return false;
    }
    let mut hdr = [0u8; 12];
    if read_bytes_at(reader, pos, &mut hdr).is_err() {
        return false;
    }
    hdr[0..4] == RIFF_MAGIC && hdr[8..12] == WAVE_MAGIC
}

/// Computes the next scan offset after a `RIFF....WAVE` header at `p` by seeking over payloads.
fn advance_past_riff_wave_reader<R: Read + Seek>(
    reader: &mut R,
    file_len: u64,
    p: u64,
    riff_size: u64,
) -> u64 {
    if riff_size >= 4 {
        if let Some(cand) = 8u64.checked_add(riff_size).and_then(|s| p.checked_add(s)) {
            if cand <= file_len {
                let lands_at_eof = file_len - cand <= 4;
                let lands_at_next_riff = (0..=4u64)
                    .any(|pad| is_riff_wave_at_reader(reader, file_len, cand.saturating_add(pad)));
                if lands_at_eof || lands_at_next_riff {
                    return cand;
                }
            }
        }
    }

    let mut q = p + 12;
    let mut chunk_hdr = [0u8; 8];
    while q.saturating_add(8) <= file_len {
        if is_riff_wave_at_reader(reader, file_len, q) {
            return q;
        }
        if read_bytes_at(reader, q, &mut chunk_hdr).is_err() {
            break;
        }
        let cid = &chunk_hdr[0..4];
        if !matches!(
            cid,
            b"fmt " | b"data" | b"smpl" | b"fact" | b"cue " | b"JUNK" | b"PAD " | b"LIST"
        ) {
            break;
        }
        let clen =
            u32::from_le_bytes([chunk_hdr[4], chunk_hdr[5], chunk_hdr[6], chunk_hdr[7]]) as u64;
        let Some(mut next_q) = q.checked_add(8).and_then(|x| x.checked_add(clen)) else {
            break;
        };
        if next_q > file_len {
            break;
        }
        if !clen.is_multiple_of(2)
            && next_q < file_len
            && !is_riff_wave_at_reader(reader, file_len, next_q)
        {
            next_q += 1;
        }
        q = next_q;
        if cid == b"data" {
            return q;
        }
    }

    q.max(p + 12)
}

/// Parses RIFF metadata chunks for a single entry `[start_pos..end_pos)` without reading PCM bytes.
fn parse_single_wav_meta_reader<R: Read + Seek>(
    reader: &mut R,
    start_pos: u64,
    end_pos: u64,
    idx: usize,
) -> Result<SddataEntryMeta, AssetError> {
    let mut p = start_pos + 12;
    let mut channels = 1u16;
    let mut sample_rate = 22050u32;
    let mut bits_per_sample = 16u16;
    let mut pcm_file_offset = 0u64;
    let mut pcm_byte_len = 0u32;
    let mut loops = false;
    let mut loop_start = 0u32;
    let mut loop_end = 0u32;

    let mut chunk_hdr = [0u8; 8];
    while p.saturating_add(8) <= end_pos {
        read_bytes_at(reader, p, &mut chunk_hdr)?;
        let chunk_id = &chunk_hdr[0..4];
        let chunk_len =
            u32::from_le_bytes([chunk_hdr[4], chunk_hdr[5], chunk_hdr[6], chunk_hdr[7]]) as u64;
        let chunk_data = p + 8;

        if chunk_data.saturating_add(chunk_len) > end_pos {
            break;
        }

        if chunk_id == b"fmt " && chunk_len >= 14 {
            let read_len = (chunk_len as usize).min(16);
            let mut fmt_buf = [0u8; 16];
            read_bytes_at(reader, chunk_data, &mut fmt_buf[..read_len])?;
            channels = read_u16(&fmt_buf[..read_len], 2)?;
            sample_rate = read_u32(&fmt_buf[..read_len], 4)?;
            if read_len >= 16 {
                bits_per_sample = read_u16(&fmt_buf[..read_len], 14)?;
            }
        } else if chunk_id == b"smpl" && chunk_len >= 52 {
            let mut smpl_buf = [0u8; 52];
            read_bytes_at(reader, chunk_data, &mut smpl_buf)?;
            if let Some((start_s, end_s)) = parse_wav_smpl_loop(&smpl_buf) {
                loops = true;
                loop_start = start_s;
                loop_end = end_s;
            }
        } else if chunk_id == b"data" {
            pcm_file_offset = chunk_data;
            pcm_byte_len = chunk_len.min(u32::MAX as u64) as u32;
            let after_data = chunk_data + chunk_len;
            if after_data.saturating_add(2) <= end_pos {
                let mut trail = [0u8; 2];
                if read_bytes_at(reader, after_data, &mut trail).is_ok() && trail[1] == 1 {
                    loops = true;
                }
            }
        }

        p = chunk_data + chunk_len;
        if !(p - start_pos).is_multiple_of(2) {
            p += 1;
        }
    }

    // Trailing 2-byte Konami loop flag (`[b0, 0x01]`) + 18 continuous looping entries (`350..=366`, `416`).
    let mut end_flag = false;
    if end_pos >= 2 {
        let mut last_byte = [0u8; 1];
        if read_bytes_at(reader, end_pos - 1, &mut last_byte).is_ok() && last_byte[0] == 1 {
            end_flag = true;
        }
    }
    if end_flag || (350..=366).contains(&idx) || idx == 416 {
        loops = true;
    }

    let bytes_per_sample = (channels.max(1) as u32) * ((bits_per_sample.max(8) as u32) / 8);
    let total_frames = pcm_byte_len.checked_div(bytes_per_sample).unwrap_or(0);
    if loops && (loop_end == 0 || loop_end > total_frames) {
        loop_end = total_frames;
    }

    // Chainsaw idle loop (`sddata[352]`, internal ID `0x1642`) skips its startup rev transient
    // (`ChainsawSoundFix.cpp`: `0x4796` bytes at 16 kHz or `0x12180` bytes at 48 kHz).
    if idx == 352 && loops && loop_start == 0 {
        let skip_bytes: u32 = if sample_rate >= 44100 {
            0x12180
        } else {
            0x4796
        };
        if skip_bytes < pcm_byte_len && bytes_per_sample > 0 {
            loop_start = skip_bytes / bytes_per_sample;
        }
    }
    if loops && loop_end <= loop_start && bytes_per_sample > 0 {
        loop_end = total_frames;
    }

    Ok(SddataEntryMeta {
        id: idx as u32,
        file_offset: start_pos,
        byte_len: (end_pos - start_pos).min(u32::MAX as u64) as u32,
        pcm_file_offset,
        pcm_byte_len,
        channels,
        sample_rate,
        bits_per_sample,
        loops,
        loop_start,
        loop_end,
    })
}

/// Indexes all RIFF WAVE entries in an `sddata.bin` stream without loading PCM payloads into RAM (`SH2-297`).
pub fn index_sddata_reader<R: Read + Seek>(
    reader: &mut R,
) -> Result<Vec<SddataEntryMeta>, AssetError> {
    let file_len = reader.seek(SeekFrom::End(0))?;
    let mut riff_positions = Vec::with_capacity(417);
    let mut p = 0u64;
    let mut hdr = [0u8; 12];

    while p.saturating_add(12) <= file_len {
        read_bytes_at(reader, p, &mut hdr)?;
        if hdr[0..4] == RIFF_MAGIC && hdr[8..12] == WAVE_MAGIC {
            let riff_size = u32::from_le_bytes([hdr[4], hdr[5], hdr[6], hdr[7]]) as u64;
            riff_positions.push(p);
            p = advance_past_riff_wave_reader(reader, file_len, p, riff_size);
        } else {
            p += 1;
        }
    }

    let mut entries = Vec::with_capacity(riff_positions.len());
    for (idx, &start_pos) in riff_positions.iter().enumerate() {
        let end_pos = if idx + 1 < riff_positions.len() {
            riff_positions[idx + 1]
        } else {
            file_len
        };
        if let Ok(meta) = parse_single_wav_meta_reader(reader, start_pos, end_pos, idx) {
            entries.push(meta);
        }
    }
    Ok(entries)
}

/// Indexes all RIFF WAVE entries in an on-disk `sddata.bin` file without reading PCM bytes (`SH2-297`).
pub fn index_sddata_file(path: &Path) -> Result<Vec<SddataEntryMeta>, AssetError> {
    let file = File::open(path)?;
    let mut reader = BufReader::with_capacity(16 * 1024, file);
    index_sddata_reader(&mut reader)
}

/// Reads and materializes a single [`WavEntry`] from `reader` using a previously indexed [`SddataEntryMeta`] (`SH2-297`).
pub fn read_sddata_entry_from_reader<R: Read + Seek>(
    reader: &mut R,
    meta: &SddataEntryMeta,
) -> Result<WavEntry, AssetError> {
    let mut data = vec![0u8; meta.pcm_byte_len as usize];
    if !data.is_empty() {
        reader.seek(SeekFrom::Start(meta.pcm_file_offset))?;
        reader.read_exact(&mut data)?;
    }
    Ok(WavEntry {
        id: meta.id,
        channels: meta.channels,
        sample_rate: meta.sample_rate,
        bits_per_sample: meta.bits_per_sample,
        data,
        loops: meta.loops,
        loop_start: meta.loop_start,
        loop_end: meta.loop_end,
    })
}

/// Reads and materializes a single [`WavEntry`] from an on-disk `sddata.bin` file via [`SddataEntryMeta`] (`SH2-297`).
pub fn read_sddata_entry_from_path(
    path: &Path,
    meta: &SddataEntryMeta,
) -> Result<WavEntry, AssetError> {
    let mut file = File::open(path)?;
    read_sddata_entry_from_reader(&mut file, meta)
}
