//! Pure `_SOUND_DATA` decoder and BGM page/file/room grid lookup functions (`sh2pc.exe` `0x494DB0`).

#![allow(clippy::match_single_binding)]

use std::sync::LazyLock;

use super::tables::{
    BgmFileEntry, BgmPageEntry, SoundDataRecord, BGM_FILES, BGM_PAGES, BGM_SOUND_DATA_BIN,
    BGM_SOUND_DATA_RECORD_BYTES, BGM_SOUND_DATA_TOTAL_RECORDS, STAGE_GLB_CRD,
    STAGE_SOUND_DATA_RANGES,
};

#[inline]
fn read_f32_le(bytes: &[u8], offset: usize) -> f32 {
    f32::from_le_bytes([
        bytes[offset],
        bytes[offset + 1],
        bytes[offset + 2],
        bytes[offset + 3],
    ])
}

#[inline]
fn read_i32_le(bytes: &[u8], offset: usize) -> i32 {
    i32::from_le_bytes([
        bytes[offset],
        bytes[offset + 1],
        bytes[offset + 2],
        bytes[offset + 3],
    ])
}

#[inline]
fn read_u32_le(bytes: &[u8], offset: usize) -> u32 {
    u32::from_le_bytes([
        bytes[offset],
        bytes[offset + 1],
        bytes[offset + 2],
        bytes[offset + 3],
    ])
}

/// Decodes one 64-byte little-endian `_SOUND_DATA` record.
fn decode_sound_data_record(chunk: &[u8; BGM_SOUND_DATA_RECORD_BYTES]) -> SoundDataRecord {
    SoundDataRecord {
        x0: read_f32_le(chunk, 0),
        z0: read_f32_le(chunk, 4),
        x1: read_f32_le(chunk, 8),
        z1: read_f32_le(chunk, 12),
        x2: read_f32_le(chunk, 16),
        z2: read_f32_le(chunk, 20),
        max_y: read_f32_le(chunk, 24),
        min_y: read_f32_le(chunk, 28),
        flags: read_i32_le(chunk, 32),
        chanstat: std::array::from_fn(|i| read_u32_le(chunk, 36 + i * 4)),
    }
}

/// Flat decoded storage for all 1,128 retail `_SOUND_DATA` records.
static ALL_SOUND_DATA: LazyLock<Box<[SoundDataRecord]>> = LazyLock::new(|| {
    let (chunks, rem) = BGM_SOUND_DATA_BIN.as_chunks::<BGM_SOUND_DATA_RECORD_BYTES>();
    assert!(
        rem.is_empty() && chunks.len() == BGM_SOUND_DATA_TOTAL_RECORDS,
        "bgm_sound_data.bin byte length mismatch"
    );
    chunks
        .iter()
        .map(decode_sound_data_record)
        .collect::<Vec<_>>()
        .into_boxed_slice()
});

/// Per-stage `_SOUND_DATA` spatial volume tables for stages `0..=58` (`0x8BC8C0` in `sh2pc.exe`).
///
/// Decoded lazily once from `BGM_SOUND_DATA_BIN` with zero `unsafe` code.
pub static STAGE_SOUND_DATA: LazyLock<[&'static [SoundDataRecord]; 59]> = LazyLock::new(|| {
    let all: &'static [SoundDataRecord] = &ALL_SOUND_DATA;
    STAGE_SOUND_DATA_RANGES.map(|(start, len)| &all[start..start + len])
});

/// Returns the `_SOUND_DATA` slice for `stage_id` (`0..=58`), or an empty slice if out of range.
#[must_use]
pub fn stage_sound_data(stage_id: usize) -> &'static [SoundDataRecord] {
    STAGE_SOUND_DATA.get(stage_id).copied().unwrap_or(&[])
}

/// Looks up a BGM file entry by its `load_id` (`5030..=5083`).
pub fn find_bgm_file_by_load_id(load_id: i32) -> Option<&'static BgmFileEntry> {
    BGM_FILES.iter().find(|f| f.load_id == load_id)
}

/// Looks up the BGM page descriptor for `page` (`0..=47`).
pub fn bgm_page_entry(page: u32) -> BgmPageEntry {
    BGM_PAGES
        .get(page as usize)
        .copied()
        .unwrap_or(BgmPageEntry {
            load_id: -1,
            start_id: -1,
        })
}

/// Returns the `glb_crd` coordinate space index for `stage_id` (`0..=58`).
pub fn stage_glb_crd(stage_id: u32) -> u8 {
    STAGE_GLB_CRD.get(stage_id as usize).copied().unwrap_or(0)
}

/// Computes the 20,000-unit grid cell index for world coordinates `(x, z)` (`FUN_00494db0`).
#[inline]
pub fn bgm_grid_cell(x: f32, z: f32) -> i32 {
    let ix = (x * 5e-5_f32 + 16.0_f32) as i32;
    let iz = (z * 5e-5_f32 + 16.0_f32) as i32;
    (ix << 5) + iz
}

/// Resolves the room ID (`room_id`) from `glb_crd` (`1..=17`) and world position `(x, z)`.
///
/// Matches `FUN_00494db0` (`0x494DB0` in `sh2pc.exe`) 1:1:
/// - Cuts world space into 20,000-unit cells (`cell = int(x * 5e-5 + 16) * 32 + int(z * 5e-5 + 16)`).
/// - Checks exact cell overrides first, then 2x2 even block corner `(cell - (cell & 0x20)) - (cell & 1)`.
pub fn bgm_room_id(glb_crd: u8, x: f32, z: f32) -> u32 {
    let cell = bgm_grid_cell(x, z);
    let block = (cell - (cell & 0x20)) - (cell & 1);
    match glb_crd {
        1 => 0x03,
        2 => match cell {
            0x26B => 0x07,
            0x26C => 0x07,
            0x28B => 0x07,
            0x28C => 0x07,
            0x2AB => 0x07,
            0x2AC => 0x07,
            _ => 0x04,
        },
        3 => 0x08,
        4 => 0x0E,
        5 => 0x02,
        6 => match cell {
            _ => match block {
                0x1CE => 0xBE,
                0x1D0 => 0x01,
                0x20E => 0x06,
                0x210 => 0x05,
                _ => 0x00,
            },
        },
        7 => match cell {
            _ => match block {
                0x1D0 => 0x0A,
                0x20E => 0x09,
                0x210 => 0x0B,
                _ => 0x00,
            },
        },
        8 => match cell {
            _ => match block {
                0x1D0 => 0x0D,
                0x210 => 0x0C,
                0x250 => 0xD5,
                _ => 0x00,
            },
        },
        9 => match cell {
            0x16C => 0x11,
            0x16D => 0x11,
            0x18C => 0x11,
            0x18D => 0x11,
            0x1AA => 0x12,
            0x1AB => 0x12,
            0x1AC => 0x12,
            0x1AD => 0x12,
            _ => match block {
                0x14E => 0x10,
                0x150 => 0x15,
                0x18E => 0x0F,
                0x190 => 0x18,
                0x192 => 0x19,
                0x1CA => 0x13,
                0x1CC => 0x14,
                0x1CE => 0x1A,
                0x1D0 => 0x17,
                0x1D2 => 0x16,
                0x1D4 => 0x1D,
                0x20A => 0x28,
                0x20E => 0x27,
                0x210 => 0x1B,
                0x212 => 0x1C,
                0x214 => 0x1E,
                0x24A => 0x24,
                0x24C => 0x23,
                0x24E => 0x22,
                0x250 => 0x1F,
                0x28A => 0x21,
                0x28C => 0x25,
                0x28E => 0x26,
                0x2CE => 0x20,
                _ => 0x00,
            },
        },
        10 => match cell {
            _ => match block {
                0x102 => 0x4B,
                0x104 => 0x4C,
                0x10A => 0x31,
                0x10C => 0x34,
                0x10E => 0x30,
                0x110 => 0x3A,
                0x112 => 0x38,
                0x140 => 0x4F,
                0x142 => 0x4E,
                0x144 => 0x48,
                0x14C => 0x32,
                0x14E => 0x2A,
                0x150 => 0x3B,
                0x180 => 0x49,
                0x184 => 0x47,
                0x186 => 0x51,
                0x188 => 0x50,
                0x18A => 0x29,
                0x18C => 0x2E,
                0x18E => 0x2D,
                0x190 => 0x39,
                0x192 => 0x37,
                0x194 => 0x3C,
                0x1C0 => 0x46,
                0x1C2 => 0x4A,
                0x1C4 => 0x4D,
                0x1C6 => 0x53,
                0x1C8 => 0x52,
                0x1CA => 0x2F,
                0x1CC => 0x2C,
                0x1CE => 0x33,
                0x1D0 => 0x36,
                0x1D2 => 0x35,
                0x200 => 0x5A,
                0x202 => 0x5B,
                0x204 => 0x59,
                0x206 => 0x58,
                0x208 => 0x54,
                0x20E => 0x2B,
                0x212 => 0x3F,
                0x214 => 0x3E,
                0x246 => 0x57,
                0x248 => 0x55,
                0x250 => 0x44,
                0x252 => 0x45,
                0x254 => 0x3D,
                0x286 => 0x56,
                0x290 => 0x42,
                0x292 => 0x41,
                0x2D2 => 0x40,
                0x2D4 => 0x43,
                _ => 0x00,
            },
        },
        11 => match cell {
            0x112 => 0x63,
            0x113 => 0x6D,
            0x114 => 0x6D,
            0x115 => 0x6E,
            0x132 => 0x63,
            0x133 => 0x65,
            0x134 => 0x6D,
            0x135 => 0x6E,
            0x14F => 0x6A,
            0x154 => 0x66,
            0x155 => 0x74,
            0x16E => 0x6A,
            0x16F => 0x6A,
            0x174 => 0x66,
            0x175 => 0x74,
            0x18C => 0x60,
            0x18D => 0x70,
            0x18E => 0x71,
            0x18F => 0x64,
            0x194 => 0x6B,
            0x195 => 0x67,
            0x1AC => 0x60,
            0x1AD => 0x70,
            0x1AE => 0x62,
            0x1AF => 0x64,
            0x1B4 => 0x6B,
            0x1B5 => 0x67,
            0x1CC => 0x6F,
            0x1CD => 0x77,
            0x1CE => 0x76,
            0x1CF => 0x75,
            0x1D2 => 0x5E,
            0x1D3 => 0x5E,
            0x1D4 => 0x61,
            0x1D5 => 0x61,
            0x1EC => 0x6F,
            0x1ED => 0x77,
            0x1EE => 0x76,
            0x1EF => 0x75,
            0x1F2 => 0x5D,
            0x1F3 => 0x5D,
            0x1F4 => 0x5D,
            0x1F5 => 0x5D,
            _ => match block {
                0x10E => 0x73,
                0x110 => 0x72,
                0x150 => 0x69,
                0x152 => 0x68,
                0x190 => 0x5F,
                0x192 => 0x6C,
                0x1CA => 0x78,
                0x1D0 => 0x5C,
                0x20A => 0x88,
                0x20C => 0x82,
                0x20E => 0x87,
                0x210 => 0x89,
                0x212 => 0x8A,
                0x214 => 0x79,
                0x24A => 0x83,
                0x24C => 0x86,
                0x24E => 0x7E,
                0x250 => 0x80,
                0x252 => 0x7D,
                0x254 => 0x84,
                0x28A => 0x8F,
                0x28C => 0x8E,
                0x28E => 0x8D,
                0x290 => 0x85,
                0x292 => 0x7B,
                0x294 => 0x81,
                0x2CA => 0x90,
                0x2CC => 0x8C,
                0x2CE => 0x8B,
                0x2D0 => 0x7C,
                0x2D2 => 0x7A,
                0x2D4 => 0x7F,
                _ => 0x00,
            },
        },
        12 => match cell {
            0x132 => 0x96,
            0x133 => 0x96,
            _ => match block {
                0x14C => 0xA7,
                0x14E => 0x91,
                0x150 => 0x9A,
                0x152 => 0x97,
                0x18C => 0xA9,
                0x18E => 0xA6,
                0x190 => 0x99,
                0x192 => 0x98,
                0x194 => 0x94,
                0x1CC => 0xA8,
                0x1CE => 0xA5,
                0x1D0 => 0x92,
                0x1D2 => 0x93,
                0x1D4 => 0x95,
                0x20A => 0x9E,
                0x20C => 0x9B,
                0x20E => 0x9F,
                0x210 => 0xA3,
                0x24C => 0x9D,
                0x24E => 0xA0,
                0x250 => 0xA2,
                0x28C => 0x9C,
                0x28E => 0xA1,
                0x290 => 0xA4,
                _ => 0x00,
            },
        },
        13 => match cell {
            _ => match block {
                0x14C => 0xAA,
                0x14E => 0xAB,
                0x150 => 0xAE,
                0x18C => 0xB9,
                0x18E => 0xB7,
                0x190 => 0xAD,
                0x1CC => 0xB8,
                0x1CE => 0xB6,
                0x1D0 => 0xAC,
                0x1D2 => 0xAF,
                0x20C => 0xB0,
                0x20E => 0xB1,
                0x210 => 0xB5,
                0x24C => 0xB4,
                0x24E => 0xB2,
                0x250 => 0xBA,
                0x252 => 0xBB,
                0x28E => 0xB3,
                _ => 0x00,
            },
        },
        14 => match cell {
            _ => match block {
                0x1D0 => 0xBC,
                0x210 => 0xBD,
                _ => 0x00,
            },
        },
        15 => 0xBF,
        16 => match cell {
            _ => match block {
                0x192 => 0xD0,
                0x194 => 0xC8,
                0x1CC => 0xCE,
                0x1CE => 0xC2,
                0x1D0 => 0xC6,
                0x1D4 => 0xC5,
                0x20A => 0xD2,
                0x20C => 0xC9,
                0x20E => 0xC3,
                0x210 => 0xC0,
                0x212 => 0xCD,
                0x214 => 0xCB,
                0x24A => 0xD1,
                0x24C => 0xCC,
                0x24E => 0xC7,
                0x250 => 0xC1,
                0x252 => 0xCF,
                0x254 => 0xCA,
                0x28C => 0xD4,
                0x28E => 0xD3,
                0x290 => 0xC4,
                _ => 0x00,
            },
        },
        17 => 0x0E,
        _ => 0,
    }
}
