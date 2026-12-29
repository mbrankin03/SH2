use super::{SoundBank, WavEntry, PS2_VAG_HEAD_MAGIC, PS2_VAG_VAGI_MAGIC, PS2_VAG_VERS_MAGIC};
use crate::error::AssetError;
use crate::formats::binary::{read_f32, read_i16, read_u16, read_u32};

/// 64-byte spatial `_SOUND_DATA` bounding-box and 7-layer AIX mix record parsed from a PS2 `.sdb` file
/// (`data/sound/snd_data/*.sdb`, e.g. `tgs_trial.sdb`, `apart_e1f.sdb`, or E3 2-letter stage `.sdb`s) (`SH2-62`).
///
/// Mirrors `sh2pc.exe`'s compiled-in `_SOUND_DATA` struct at `0x8BC8C0` (`crates/sh2-audio/src/bgm_data/tables.rs`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Ps2SdbSoundDataRecord {
    /// Bounding box X0 coordinate (or `9900000256.0` sentinel on record `0`).
    pub x0: f32,
    /// Bounding box Z0 coordinate.
    pub z0: f32,
    /// Bounding box X1 coordinate.
    pub x1: f32,
    /// Bounding box Z1 coordinate.
    pub z1: f32,
    /// Bounding box X2 coordinate.
    pub x2: f32,
    /// Bounding box Z2 coordinate.
    pub z2: f32,
    /// Maximum Y ceiling height in world coordinates (Y-down).
    pub max_y: f32,
    /// Minimum Y floor height in world coordinates (Y-down).
    pub min_y: f32,
    /// Area flags (`flags < 0` / `0x80000000` marks the end-of-table sentinel record).
    pub flags: i32,
    /// Packed 5-bit situation nibble states for AIX layers `0..=6` across situations `0..=5`.
    pub chanstat: [u32; 7],
}

/// Parses a PS2 `.sdb` spatial BGM mixing table (`data/sound/snd_data/*.sdb`) into 64-byte [`Ps2SdbSoundDataRecord`] entries (`SH2-62`).
///
/// Stops at the first terminal record where `flags < 0` (e.g. `-0x8000_0000`), matching `sndGetSoundAryByCharaPos`
/// (`0x00221540` in `SLUS_202.28` `sound/snd_select.c`, `FUN_00518b90` at `0x00518b90` in `sh2pc.exe`).
pub fn parse_ps2_sdb_sound_data(data: &[u8]) -> Result<Vec<Ps2SdbSoundDataRecord>, AssetError> {
    const RECORD_SIZE: usize = 64;
    if data.len() < RECORD_SIZE {
        return Err(AssetError::BufferUnderflow {
            required: RECORD_SIZE,
            available: data.len(),
        });
    }

    let max_records = data.len() / RECORD_SIZE;
    let mut records = Vec::with_capacity(max_records);

    for i in 0..max_records {
        let p = i * RECORD_SIZE;
        let x0 = read_f32(data, p)?;
        let z0 = read_f32(data, p + 4)?;
        let x1 = read_f32(data, p + 8)?;
        let z1 = read_f32(data, p + 12)?;
        let x2 = read_f32(data, p + 16)?;
        let z2 = read_f32(data, p + 20)?;
        let max_y = read_f32(data, p + 24)?;
        let min_y = read_f32(data, p + 28)?;
        let flags = read_u32(data, p + 32)? as i32;

        if flags < 0 {
            break;
        }

        let mut chanstat = [0u32; 7];
        for (ch, slot) in chanstat.iter_mut().enumerate() {
            *slot = read_u32(data, p + 36 + ch * 4)?;
        }

        records.push(Ps2SdbSoundDataRecord {
            x0,
            z0,
            x1,
            z1,
            x2,
            z2,
            max_y,
            min_y,
            flags,
            chanstat,
        });
    }

    Ok(records)
}

/// Converts a PS2 `.sfc` S-Force 3D positional audio buffer (`data/sound/s_force/*.sfc` in `DATA/SOUND.MGF`,
/// raw 16-bit signed little-endian mono PCM loaded by `SeSoundEffect3dLoad` at `0x192fd0`) into a playable [`WavEntry`] (`SH2-62`).
pub fn parse_ps2_sfc_pcm(data: &[u8], id: u32, sample_rate: u32) -> Result<WavEntry, AssetError> {
    if data.len() < 2 {
        return Err(AssetError::BufferUnderflow {
            required: 2,
            available: data.len(),
        });
    }
    let aligned_len = data.len() & !1;
    let sr = if sample_rate == 0 { 22050 } else { sample_rate };
    Ok(WavEntry {
        id,
        channels: 1,
        sample_rate: sr,
        bits_per_sample: 16,
        data: data[..aligned_len].to_vec(),
        loops: false,
        loop_start: 0,
        loop_end: 0,
    })
}

/// Descriptor for a single SPU2 ADPCM sample inside a PS2 `IECSsreV` / `IECSigaV` soundbank (`IOP/SD0712/SOUND.DAT`) (`SH2-62`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Ps2VagSampleHeader {
    /// Sample index (`0..sample_count`) within the `IECSigaV` table.
    pub sample_index: usize,
    /// Byte offset of the SPU2 ADPCM payload relative to the bank's BD (Body Data) section.
    pub bd_offset: u32,
    /// Sample rate in Hz (e.g. `16000`, `18163`, `22050`, `44100`).
    pub sample_rate: u32,
}

/// Decodes raw PS2 SPU2 16-byte ADPCM blocks into a 16-bit PCM [`WavEntry`] (`SH2-62`).
///
/// Each 16-byte SPU2 ADPCM block encodes 28 16-bit mono PCM samples:
/// - `byte[0]`: `shift = byte[0] & 0x0F`, `filter = (byte[0] >> 4) & 0x07` (clamped to `0..=4`).
/// - `byte[1]`: loop/end flags (`bit 0` = loop end / end of sample, `bit 1` = loop sustain / repeat, `bit 2` = loop start).
/// - `byte[2..16]`: 14 bytes = 28 4-bit signed nibbles (low nibble first, then high nibble).
pub fn decode_spu2_vag_to_wav(
    vag_bytes: &[u8],
    id: u32,
    sample_rate: u32,
) -> Result<WavEntry, AssetError> {
    if vag_bytes.len() < 16 {
        return Err(AssetError::BufferUnderflow {
            required: 16,
            available: vag_bytes.len(),
        });
    }

    // Sony PS2 SPU2 ADPCM IIR prediction filter coefficients (scaled by 1/64)
    const K0: [i32; 5] = [0, 60, 115, 98, 122];
    const K1: [i32; 5] = [0, 0, -52, -55, -60];

    let num_blocks = vag_bytes.len() / 16;
    let mut pcm_bytes = Vec::with_capacity(num_blocks * 28 * 2);
    let mut hist1: i32 = 0;
    let mut hist2: i32 = 0;
    let mut loops = false;
    let mut loop_start_sample: u32 = 0;
    let mut loop_end_sample: u32 = 0;
    let mut current_sample: u32 = 0;

    for b in 0..num_blocks {
        let blk = &vag_bytes[b * 16..(b + 1) * 16];
        // Skip leading 16-byte all-zero SPU2 padding block if present
        if b == 0 && blk.iter().all(|&x| x == 0) {
            continue;
        }

        let shift_filter = blk[0];
        let flags = blk[1];
        if flags == 0x07 {
            break;
        }

        // PS2 SPU2 hardware ADPCM spec: valid shift is `0..=12`; values `> 12` (`13..=15`)
        // are mapped by SPU2 hardware to `9` (not clamped to `12`).
        let raw_shift = shift_filter & 0x0F;
        let shift = if raw_shift > 12 { 9 } else { raw_shift };
        let filter = ((shift_filter >> 4) as usize).min(4);
        let f0 = K0[filter];
        let f1 = K1[filter];

        if (flags & 0x04) != 0 {
            loop_start_sample = current_sample;
        }

        for &byte in &blk[2..16] {
            for nib_idx in 0..2 {
                let nib = if nib_idx == 0 { byte & 0x0F } else { byte >> 4 };
                // Sign-extend 4-bit nibble to 16-bit and apply shift
                let brr = ((nib as i16) << 12) as i32 >> shift;
                let predicted = brr + ((hist1 * f0 + hist2 * f1 + 32) >> 6);
                let clamped = predicted.clamp(i16::MIN as i32, i16::MAX as i32);
                hist2 = hist1;
                hist1 = clamped;

                pcm_bytes.extend_from_slice(&(clamped as i16).to_le_bytes());
                current_sample += 1;
            }
        }

        if (flags & 0x01) != 0 {
            if (flags & 0x02) != 0 {
                loops = true;
                loop_end_sample = current_sample;
            }
            break;
        }
    }

    Ok(WavEntry {
        id,
        channels: 1,
        sample_rate: sample_rate.max(8000),
        bits_per_sample: 16,
        data: pcm_bytes,
        loops,
        loop_start: loop_start_sample,
        loop_end: loop_end_sample,
    })
}

/// Parses a PS2 `IECSsreV` / `IECSdaeH` / `IECSigaV` soundbank (`IOP/SD0712/SOUND.DAT`) into a [`SoundBank`] of decoded PCM [`WavEntry`] samples (`SH2-62`).
///
/// Format layout verified against July 13, 2001 `IOP/SD0712/SOUND.DAT` (79 banks, 1,422 VAG samples) and E3 2001 `SOUND.DAT` (26 banks, 269 VAG samples):
/// - `0x00..0x10`: `IECSsreV` version chunk (`16` bytes).
/// - `0x10..0x38`: `IECSdaeH` header chunk (`+0x08`: `hd_size: u32`, `+0x0C`: `bd_size: u32`, `+0x14`: `vag_i_offset: u32`).
/// - `vag_i_offset`: `IECSigaV` chunk (`+0x08`: `chunk_size: u32`, `+0x0C`: `max_vag_idx: u32` where `count = max_vag_idx + 1`,
///   `+0x10..`: `count` `u32` offsets relative to `vag_i_offset`, each pointing to an 8-byte `{bd_offset: u32, sample_rate: u16, flags: u16}` descriptor).
/// - `hd_size..hd_size + bd_size`: SPU2 ADPCM BD sample payload.
pub fn parse_ps2_sound_dat_bank(bank_bytes: &[u8]) -> Result<SoundBank, AssetError> {
    if bank_bytes.len() < 0x38 {
        return Err(AssetError::BufferUnderflow {
            required: 0x38,
            available: bank_bytes.len(),
        });
    }
    if bank_bytes[0..8] != PS2_VAG_VERS_MAGIC {
        return Err(AssetError::InvalidMagic {
            expected: &PS2_VAG_VERS_MAGIC,
            found: bank_bytes[0..8].to_vec(),
        });
    }
    if bank_bytes[0x10..0x18] != PS2_VAG_HEAD_MAGIC {
        return Err(AssetError::InvalidMagic {
            expected: &PS2_VAG_HEAD_MAGIC,
            found: bank_bytes[0x10..0x18].to_vec(),
        });
    }

    let hd_size = read_u32(bank_bytes, 0x18)? as usize;
    let bd_size = read_u32(bank_bytes, 0x1C)? as usize;
    let vagi_offset = read_u32(bank_bytes, 0x24)? as usize;

    if vagi_offset + 0x10 > bank_bytes.len() || hd_size > bank_bytes.len() {
        return Err(AssetError::BufferUnderflow {
            required: (vagi_offset + 0x10).max(hd_size),
            available: bank_bytes.len(),
        });
    }
    if bank_bytes[vagi_offset..vagi_offset + 8] != PS2_VAG_VAGI_MAGIC {
        return Err(AssetError::InvalidMagic {
            expected: &PS2_VAG_VAGI_MAGIC,
            found: bank_bytes[vagi_offset..vagi_offset + 8].to_vec(),
        });
    }

    let max_idx = read_u32(bank_bytes, vagi_offset + 0x0C)?;
    if max_idx == 0xFFFF_FFFF {
        return Ok(SoundBank::default());
    }
    let count = (max_idx as usize).saturating_add(1);
    let table_end = vagi_offset.saturating_add(0x10 + count * 4);
    if table_end > bank_bytes.len() {
        return Err(AssetError::BufferUnderflow {
            required: table_end,
            available: bank_bytes.len(),
        });
    }

    let mut descriptors = Vec::with_capacity(count);
    for idx in 0..count {
        let rel_ofs = read_u32(bank_bytes, vagi_offset + 0x10 + idx * 4)? as usize;
        let desc_pos = vagi_offset.saturating_add(rel_ofs);
        if desc_pos + 8 > bank_bytes.len() {
            break;
        }
        let bd_offset = read_u32(bank_bytes, desc_pos)?;
        let sample_rate = read_u16(bank_bytes, desc_pos + 4)? as u32;
        descriptors.push(Ps2VagSampleHeader {
            sample_index: idx,
            bd_offset,
            sample_rate,
        });
    }

    let bd_end = hd_size.saturating_add(bd_size).min(bank_bytes.len());
    let bd_slice = &bank_bytes[hd_size..bd_end];

    let mut entries = Vec::with_capacity(descriptors.len());
    for (i, desc) in descriptors.iter().enumerate() {
        let start = desc.bd_offset as usize;
        let end = descriptors
            .get(i + 1)
            .map(|next| next.bd_offset as usize)
            .unwrap_or(bd_slice.len())
            .min(bd_slice.len());

        if start < end && end - start >= 16 {
            if let Ok(wav) = decode_spu2_vag_to_wav(
                &bd_slice[start..end],
                desc.sample_index as u32,
                desc.sample_rate,
            ) {
                entries.push(wav);
            }
        }
    }

    Ok(SoundBank { entries })
}

/// Slices a decoded [`WavEntry`] to the time range `[start_sec, end_sec]` (in seconds),
/// used to extract timed cutscene voiceover segments such as Mary's 11-page letter to Laura (`SCENE_45` in `PlayUnusedAudio.cpp`) (`SH2-62`).
pub fn slice_wav_time_range(wav: &WavEntry, start_sec: f32, end_sec: f32) -> WavEntry {
    let bytes_per_sample =
        (wav.channels.max(1) as usize) * ((wav.bits_per_sample.max(8) as usize) / 8);
    if bytes_per_sample == 0 || wav.sample_rate == 0 || end_sec <= start_sec {
        return WavEntry {
            id: wav.id,
            channels: wav.channels,
            sample_rate: wav.sample_rate,
            bits_per_sample: wav.bits_per_sample,
            data: Vec::new(),
            loops: false,
            loop_start: 0,
            loop_end: 0,
        };
    }

    let total_frames = wav.data.len() / bytes_per_sample;
    let start_frame =
        ((start_sec.max(0.0) * wav.sample_rate as f32).round() as usize).min(total_frames);
    let end_frame =
        ((end_sec.max(start_sec) * wav.sample_rate as f32).round() as usize).min(total_frames);

    let start_byte = start_frame * bytes_per_sample;
    let end_byte = end_frame * bytes_per_sample;

    // Apply a smooth 10ms micro-fade at slice boundaries to eliminate zero-crossing clicks when slicing mid-stream
    let mut data = wav.data[start_byte..end_byte].to_vec();
    let slice_frames = end_frame.saturating_sub(start_frame);
    let fade_frames = ((wav.sample_rate as usize) / 100).min(slice_frames / 4);
    if wav.bits_per_sample == 16 && fade_frames > 0 {
        let ch_count = wav.channels.max(1) as usize;
        for f in 0..fade_frames {
            let gain_in = f as f32 / fade_frames as f32;
            let gain_out = (fade_frames - 1 - f) as f32 / fade_frames as f32;
            for c in 0..ch_count {
                let in_ofs = (f * ch_count + c) * 2;
                if in_ofs + 2 <= data.len() {
                    if let Ok(s) = read_i16(&data, in_ofs) {
                        let scaled = ((s as f32) * gain_in).round() as i16;
                        data[in_ofs..in_ofs + 2].copy_from_slice(&scaled.to_le_bytes());
                    }
                }
                let out_frame = slice_frames - fade_frames + f;
                let out_ofs = (out_frame * ch_count + c) * 2;
                if out_ofs + 2 <= data.len() {
                    if let Ok(s) = read_i16(&data, out_ofs) {
                        let scaled = ((s as f32) * gain_out).round() as i16;
                        data[out_ofs..out_ofs + 2].copy_from_slice(&scaled.to_le_bytes());
                    }
                }
            }
        }
    }

    WavEntry {
        id: wav.id,
        channels: wav.channels,
        sample_rate: wav.sample_rate,
        bits_per_sample: wav.bits_per_sample,
        data,
        loops: false,
        loop_start: 0,
        loop_end: 0,
    }
}
