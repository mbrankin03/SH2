//! Safe binary parser for Silent Hill 2 Sound Effect Audio Banks (`sddata.bin`, PS2 `.sdb`, `SOUND.DAT`, `voice.afs`).
//!
//! # Format Architecture & Memory Layout
//!
//! ### PC Audio Bank (`sddata.bin`)
//! Silent Hill 2 sound effects reside in `data/sound/sddata.bin`, containing 417 standard
//! RIFF WAVE audio files concatenated back-to-back.
//!
//! - **RIFF WAVE Chunks**:
//!   - `RIFF` header with chunk size.
//!   - `WAVE` format header (`fmt ` chunk: audio format, channels, sample rate, bit depth).
//!   - `data` chunk: raw PCM audio samples.
//! - **Loop Flags**:
//!   - Each RIFF file in `sddata.bin` is followed by 2 trailing bytes.
//!   - When `trailing[1] == 1`, the sound effect is looping (e.g., ambient hums, siren loops).
//!   - The original executable (`sh2pc.exe`) resolves sound IDs via direct byte offset tables
//!     (table at `0x8A45A8 + 4 * id`).
//!
//! ### PS2 Sound Formats (`.sdb`, `SOUND.DAT`, `.sfc`)
//! - `.sdb` (`data/sound/snd_data/*.sdb`): 64-byte `_SOUND_DATA` spatial BGM mixing records
//!   (`SLUS_202.28` `sndGetSoundAryByCharaPos` `0x00221540` in `sound/snd_select.c` / `sh2pc.exe` `FUN_00518b90` `0x00518b90`).
//! - `SOUND.DAT` (`IOP/SD0712/SOUND.DAT`): Sony `libsd` / Modhsyn `IECSsreV` / `IECSdaeH` / `IECSigaV`
//!   SPU2 16-byte ADPCM VAG sample banks.
//! - `.sfc` (`data/sound/s_force/*.sfc`): Raw 16-bit signed LE mono PCM S-Force 3D positional audio.

use super::binary::{read_u16, read_u32};
use crate::error::AssetError;

mod afs;
mod ps2;
mod sddata_index;

pub use afs::{
    decode_afs_entry_from_reader, decode_afs_entry_to_wav, decode_afs_slice_to_wav,
    parse_afs_index, read_afs_entry_from_reader, AfsArchiveIndex, AfsEntry,
};
pub use ps2::{
    decode_spu2_vag_to_wav, parse_ps2_sdb_sound_data, parse_ps2_sfc_pcm, parse_ps2_sound_dat_bank,
    slice_wav_time_range, Ps2SdbSoundDataRecord, Ps2VagSampleHeader,
};
pub use sddata_index::{
    index_sddata_file, index_sddata_reader, read_sddata_entry_from_path,
    read_sddata_entry_from_reader, SddataEntryMeta,
};

/// Header identifier for RIFF containers (`RIFF`).
pub const RIFF_MAGIC: [u8; 4] = *b"RIFF";

/// Wave container format tag (`WAVE`).
pub const WAVE_MAGIC: [u8; 4] = *b"WAVE";

/// Magic identifier for CRI Middleware AFS archives (`AFS\0`, e.g. `sound/adx/voice/voice.afs`).
pub const AFS_MAGIC: [u8; 4] = *b"AFS\0";

/// Magic identifier for PS2 `libsd` / Modhsyn `SOUND.DAT` bank version chunk (`IECSsreV`).
pub const PS2_VAG_VERS_MAGIC: [u8; 8] = *b"IECSsreV";

/// Magic identifier for PS2 `libsd` / Modhsyn `SOUND.DAT` bank header chunk (`IECSdaeH`).
pub const PS2_VAG_HEAD_MAGIC: [u8; 8] = *b"IECSdaeH";

/// Magic identifier for PS2 `libsd` / Modhsyn `SOUND.DAT` VAG descriptor table (`IECSigaV`).
pub const PS2_VAG_VAGI_MAGIC: [u8; 8] = *b"IECSigaV";

/// Extracted sound effect waveform entry.
#[derive(Debug, Clone)]
pub struct WavEntry {
    /// Sound or program ID if indexed in bank.
    pub id: u32,
    /// Number of audio channels (typically 1 for mono, 2 for stereo).
    pub channels: u16,
    /// Sample rate in Hertz (e.g. 11025, 22050, 44100, 48000).
    pub sample_rate: u32,
    /// Quantization bit depth (typically 16-bit PCM).
    pub bits_per_sample: u16,
    /// Raw uncompressed PCM sample data bytes.
    pub data: Vec<u8>,
    /// Indicates whether this sound effect loops continuously during playback.
    pub loops: bool,
    /// Start loop sample offset if looping.
    pub loop_start: u32,
    /// End loop sample offset if looping.
    pub loop_end: u32,
}

/// Collection of sound effect waveforms parsed from `sddata.bin` or PS2 `SOUND.DAT`.
#[derive(Debug, Clone, Default)]
pub struct SoundBank {
    /// Audio sample entries in sequential file order.
    pub entries: Vec<WavEntry>,
}

impl SoundBank {
    /// Finds a sound effect entry by its index.
    pub fn get_entry(&self, index: usize) -> Option<&WavEntry> {
        self.entries.get(index)
    }

    /// Finds a sound effect entry by its assigned ID.
    pub fn get_by_id(&self, id: u32) -> Option<&WavEntry> {
        self.entries.iter().find(|e| e.id == id)
    }
}

/// Returns `true` if `data[pos..]` begins with a `RIFF....WAVE` header.
#[inline]
fn is_riff_wave_at(data: &[u8], pos: usize) -> bool {
    pos + 12 <= data.len()
        && data[pos..pos + 4] == RIFF_MAGIC
        && data[pos + 8..pos + 12] == WAVE_MAGIC
}

/// Computes a safe next scan offset after a `RIFF....WAVE` header at `p` (`SH2-179`).
///
/// 1. Fast path: if `p + 8 + riff_size` lands at EOF (within 4 trailing bytes) or directly at a
///    subsequent `RIFF....WAVE` header (allowing up to 4 bytes for the 2-byte Konami loop flag /
///    alignment padding), jump straight to `p + 8 + riff_size`.
/// 2. Sub-chunk fallback: some SH2:EE `sddata.bin` entries had trailing metadata stripped without
///    updating `riff_size` (overshooting by ~50–52 bytes). In that case, step over known RIFF
///    sub-chunks (`fmt `, `data`, `smpl`, `fact`, `LIST`, etc.) to skip the multi-MB PCM payload
///    in O(1) without ever overshooting the next `RIFF....WAVE` boundary.
fn advance_past_riff_wave(data: &[u8], p: usize) -> usize {
    let riff_size =
        u32::from_le_bytes([data[p + 4], data[p + 5], data[p + 6], data[p + 7]]) as usize;
    if riff_size >= 4 {
        if let Some(cand) = 8usize.checked_add(riff_size).and_then(|s| p.checked_add(s)) {
            if cand <= data.len() {
                let lands_at_eof = data.len() - cand <= 4;
                let lands_at_next_riff =
                    (0..=4).any(|pad| is_riff_wave_at(data, cand.saturating_add(pad)));
                if lands_at_eof || lands_at_next_riff {
                    return cand;
                }
            }
        }
    }

    // Fallback: step over valid inner sub-chunks (`fmt `, `data`, etc.) from `p + 12`
    let mut q = p + 12;
    while q + 8 <= data.len() {
        if is_riff_wave_at(data, q) {
            return q;
        }
        let cid = &data[q..q + 4];
        if !matches!(
            cid,
            b"fmt " | b"data" | b"smpl" | b"fact" | b"cue " | b"JUNK" | b"PAD " | b"LIST"
        ) {
            break;
        }
        let clen =
            u32::from_le_bytes([data[q + 4], data[q + 5], data[q + 6], data[q + 7]]) as usize;
        let Some(mut next_q) = q.checked_add(8).and_then(|x| x.checked_add(clen)) else {
            break;
        };
        if next_q > data.len() {
            break;
        }
        if !clen.is_multiple_of(2) && next_q < data.len() && !is_riff_wave_at(data, next_q) {
            next_q += 1;
        }
        q = next_q;
        if cid == b"data" {
            // Stop right after the PCM payload so any trailing 2-byte loop flag or immediate
            // next `RIFF....WAVE` is inspected without overshooting.
            return q;
        }
    }

    q.max(p + 12)
}

/// Parses sound data from `sddata.bin`, which packs RIFF WAVE files back-to-back.
///
/// In the retail PC and SH2:EE sound packs, `sddata.bin` contains 417 RIFF WAVE audio streams.
/// Because some enhanced WAV containers append metadata chunks with differing padding lengths,
/// robust ingestion locates each authentic `RIFF....WAVE` stream boundary.
pub fn parse_sddata(data: &[u8]) -> Result<SoundBank, AssetError> {
    // 1. Locate all valid RIFF WAVE stream start positions, stepping by validated RIFF / sub-chunk
    // sizes instead of scanning 100+ MB of PCM payload byte-by-byte (`SH2-179`).
    let mut riff_positions = Vec::with_capacity(417);
    let mut p = 0usize;
    while p + 12 <= data.len() {
        if is_riff_wave_at(data, p) {
            riff_positions.push(p);
            p = advance_past_riff_wave(data, p);
        } else {
            p += 1;
        }
    }

    let mut entries = Vec::with_capacity(riff_positions.len());
    for (idx, &start_pos) in riff_positions.iter().enumerate() {
        let end_pos = if idx + 1 < riff_positions.len() {
            riff_positions[idx + 1]
        } else {
            data.len()
        };

        let wav_slice = &data[start_pos..end_pos];
        if let Ok(mut entry) = parse_single_wav(wav_slice, idx as u32) {
            // Check trailing 2 bytes before next stream for loop flag (`[b0, 0x01]`).
            // Also note: in retail/SH2:EE `sddata.bin` (`mergebin.cpp`), entries `350..=366` and `416`
            // are the 18 continuous looping sound effects (`0x517820` / `AudioScripts/SFX/README.md`).
            if (end_pos >= 2 && data[end_pos - 1] == 1) || (350..=366).contains(&idx) || idx == 416
            {
                entry.loops = true;
            }

            let bytes_per_sample =
                (entry.channels.max(1) as u32) * ((entry.bits_per_sample.max(8) as u32) / 8);

            // Chainsaw idle loop (`sddata[352]`, internal ID `0x1642`) skips its startup rev transient
            // when looping (`ChainsawSoundFix.cpp`: `0x4796` bytes at 16 kHz or `0x12180` bytes at 48 kHz).
            if idx == 352 && entry.loops && entry.loop_start == 0 {
                let skip_bytes: u32 = if entry.sample_rate >= 44100 {
                    0x12180
                } else {
                    0x4796
                };
                if (skip_bytes as usize) < entry.data.len() && bytes_per_sample > 0 {
                    entry.loop_start = skip_bytes / bytes_per_sample;
                }
            }

            if entry.loops && entry.loop_end <= entry.loop_start && bytes_per_sample > 0 {
                entry.loop_end = (entry.data.len() as u32) / bytes_per_sample;
            }
            entries.push(entry);
        }
    }

    Ok(SoundBank { entries })
}

/// Extracts `(loop_start_sample, loop_end_sample)` from a RIFF WAVE `smpl` (Sampler) chunk payload (`SH2-55`).
///
/// Standard RIFF `smpl` chunk layout:
/// - `[0..28]`: 7 `u32` header fields (`manufacturer`, `product`, `sample_period`, `midi_unity_note`,
///   `midi_pitch_fraction`, `smpte_format`, `smpte_offset`).
/// - `[28..32]`: `num_sample_loops: u32`.
/// - `[32..36]`: `sampler_data: u32`.
/// - `[36..60]`: First `SampleLoop` descriptor (`cue_point_id: u32`, `loop_type: u32`,
///   `start_sample: u32` at `+44`, `end_sample: u32` at `+48`, `fraction: u32`, `play_count: u32`).
pub fn parse_wav_smpl_loop(smpl_chunk: &[u8]) -> Option<(u32, u32)> {
    if smpl_chunk.len() < 52 {
        return None;
    }
    let num_loops = read_u32(smpl_chunk, 28).ok()?;
    if num_loops == 0 {
        return None;
    }
    let loop_start = read_u32(smpl_chunk, 44).ok()?;
    let loop_end = read_u32(smpl_chunk, 48).ok()?;
    if loop_end > loop_start {
        Some((loop_start, loop_end))
    } else {
        None
    }
}

/// Parses a single RIFF WAVE container and extracts channel, rate, depth, loop points, and PCM data.
fn parse_single_wav(data: &[u8], id: u32) -> Result<WavEntry, AssetError> {
    let mut p = 12usize;
    let mut channels = 1u16;
    let mut sample_rate = 22050u32;
    let mut bits_per_sample = 16u16;
    let mut pcm_data = Vec::new();
    let mut loops = false;
    let mut loop_start = 0u32;
    let mut loop_end = 0u32;

    while p + 8 <= data.len() {
        let chunk_id = &data[p..p + 4];
        let chunk_len = read_u32(data, p + 4)? as usize;
        let chunk_data = p + 8;

        if chunk_data + chunk_len > data.len() {
            break;
        }

        if chunk_id == b"fmt " && chunk_len >= 14 {
            channels = read_u16(data, chunk_data + 2)?;
            sample_rate = read_u32(data, chunk_data + 4)?;
            if chunk_len >= 16 {
                bits_per_sample = read_u16(data, chunk_data + 14)?;
            }
        } else if chunk_id == b"smpl" {
            if let Some((start_s, end_s)) =
                parse_wav_smpl_loop(&data[chunk_data..chunk_data + chunk_len])
            {
                loops = true;
                loop_start = start_s;
                loop_end = end_s;
            }
        } else if chunk_id == b"data" {
            pcm_data = data[chunk_data..chunk_data + chunk_len].to_vec();
            // In `sh2e/sound/sddata.bin` (48 kHz lossless), the 2-byte Konami loop flag (`[b0, 0x01]`)
            // is placed immediately after the `data` chunk payload (before an optional `LIST....INFO` chunk).
            let after_data = chunk_data + chunk_len;
            if after_data + 2 <= data.len() && data[after_data + 1] == 1 {
                loops = true;
            }
        }

        p = chunk_data + chunk_len;
        // Chunks are 2-byte aligned
        if !p.is_multiple_of(2) {
            p += 1;
        }
    }

    let bytes_per_frame = (channels.max(1) as u32) * ((bits_per_sample.max(8) as u32) / 8);
    let total_frames = (pcm_data.len() as u32)
        .checked_div(bytes_per_frame)
        .unwrap_or(0);
    if loops && (loop_end == 0 || loop_end > total_frames) {
        loop_end = total_frames;
    }

    Ok(WavEntry {
        id,
        channels,
        sample_rate,
        bits_per_sample,
        data: pcm_data,
        loops,
        loop_start,
        loop_end,
    })
}

#[cfg(test)]
mod tests;
