//! Retail Silent Hill 2 BGM descriptors, page mappings, room lookup tables, and `_SOUND_DATA` volumes.
//!
//! Extracted and cross-verified 1:1 from:
//! - PS2 Debug Prototype ELF (`SLUS_202.28`: `sound/sh_sound.c` & `sound/snd_select.c`)
//! - Retail PC Binary (`sh2pc.exe`: `0x8A70B0` BGM files, `0x8A75D0` BGM pages, `0x8BC8C0` stage `_SOUND_DATA`, `0x494DB0` room grid lookup)

#![allow(clippy::match_single_binding)]

use std::sync::LazyLock;

/// Descriptor for a streaming BGM `.adx` or `.aix` audio file (`0x8A70B0` in `sh2pc.exe`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BgmFileEntry {
    /// Load command ID (`5030..=5083`, `0x13A6..=0x13DB`).
    pub load_id: i32,
    /// `true` if single-stream `.adx`, `false` if multi-layer `.aix`.
    pub is_adx: bool,
    /// Relative path under `sound/adx/` (e.g. `"forest/bgm_114_a.adx"`).
    pub path: &'static str,
}

/// Descriptor for a BGM page (`0..=47` at `0x8A75D0` in `sh2pc.exe`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BgmPageEntry {
    /// File load command ID (`5030..=5083`, or `-1` for silence).
    pub load_id: i32,
    /// Playback start command ID (`50000..=50130`, or `-1` for silence).
    pub start_id: i32,
}

/// Spatial BGM mixing volume record (`_SOUND_DATA`, 64 bytes per record at `0x8BC8C0`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SoundDataRecord {
    /// Minimum X coordinate of the sound area bounding box (`[0x00]`).
    pub x0: f32,
    /// Maximum Z coordinate of the sound area bounding box (`[0x04]`).
    pub z0: f32,
    /// Secondary X coordinate (`[0x08]`).
    pub x1: f32,
    /// Secondary Z coordinate (`[0x0C]`).
    pub z1: f32,
    /// Maximum X coordinate of the sound area bounding box (`[0x10]`).
    pub x2: f32,
    /// Minimum Z coordinate of the sound area bounding box (`[0x14]`).
    pub z2: f32,
    /// Maximum Y (vertical ceiling/floor) coordinate (`[0x18]`).
    pub max_y: f32,
    /// Minimum Y (vertical floor/ceiling) coordinate (`[0x1C]`).
    pub min_y: f32,
    /// Situation page enable bitmask (`[0x20]`). Bit `p` enables situation `p` (`chanstat >> (5 * p)`).
    pub flags: i32,
    /// Packed 5-bit channel status words for each of the 7 AIX tracks (`[0x24..0x40]`).
    /// For situation `p`: bit 0 = track active, bits 1..2 = `fade_in - 1`, bits 3..4 = `fade_out - 1`.
    pub chanstat: [u32; 7],
}

/// All 47 retail BGM file entries (`0x8A70B0` in `sh2pc.exe`).
pub const BGM_FILES: [BgmFileEntry; 47] = [
    BgmFileEntry {
        load_id: 5069,
        is_adx: true,
        path: "forest/bgm_114_a.adx",
    },
    BgmFileEntry {
        load_id: 5070,
        is_adx: false,
        path: "forest/bgm_114_b.aix",
    },
    BgmFileEntry {
        load_id: 5068,
        is_adx: false,
        path: "forest/bgm_114.aix",
    },
    BgmFileEntry {
        load_id: 5051,
        is_adx: true,
        path: "forest/bgm_022.adx",
    },
    BgmFileEntry {
        load_id: 5071,
        is_adx: false,
        path: "forest/bgm_115.aix",
    },
    BgmFileEntry {
        load_id: 5032,
        is_adx: true,
        path: "apart/bgm_003.adx",
    },
    BgmFileEntry {
        load_id: 5074,
        is_adx: false,
        path: "apart/bgm_118.aix",
    },
    BgmFileEntry {
        load_id: 5056,
        is_adx: false,
        path: "apart/bgm_103.aix",
    },
    BgmFileEntry {
        load_id: 5030,
        is_adx: true,
        path: "apart/bgm_001.adx",
    },
    BgmFileEntry {
        load_id: 5043,
        is_adx: true,
        path: "apart/bgm_014.adx",
    },
    BgmFileEntry {
        load_id: 5054,
        is_adx: false,
        path: "apart/bgm_101.aix",
    },
    BgmFileEntry {
        load_id: 5055,
        is_adx: false,
        path: "apart/bgm_102.aix",
    },
    BgmFileEntry {
        load_id: 5073,
        is_adx: false,
        path: "town/bgm_117.aix",
    },
    BgmFileEntry {
        load_id: 5081,
        is_adx: false,
        path: "apart/bgm_125.aix",
    },
    BgmFileEntry {
        load_id: 5033,
        is_adx: true,
        path: "town/bgm_004.adx",
    },
    BgmFileEntry {
        load_id: 5034,
        is_adx: true,
        path: "town/bgm_005.adx",
    },
    BgmFileEntry {
        load_id: 5047,
        is_adx: true,
        path: "town/bgm_018.adx",
    },
    BgmFileEntry {
        load_id: 5075,
        is_adx: false,
        path: "hospital/bgm_119.aix",
    },
    BgmFileEntry {
        load_id: 5064,
        is_adx: false,
        path: "hospital/bgm_111.aix",
    },
    BgmFileEntry {
        load_id: 5079,
        is_adx: false,
        path: "hospital/bgm_123.aix",
    },
    BgmFileEntry {
        load_id: 5045,
        is_adx: true,
        path: "hospital/bgm_016.adx",
    },
    BgmFileEntry {
        load_id: 5058,
        is_adx: false,
        path: "hospital/bgm_105.aix",
    },
    BgmFileEntry {
        load_id: 5053,
        is_adx: false,
        path: "hospital/bgm_100.aix",
    },
    BgmFileEntry {
        load_id: 5059,
        is_adx: false,
        path: "hospital/bgm_106.aix",
    },
    BgmFileEntry {
        load_id: 5050,
        is_adx: true,
        path: "hospital/bgm_021.adx",
    },
    BgmFileEntry {
        load_id: 5060,
        is_adx: false,
        path: "prison/bgm_107.aix",
    },
    BgmFileEntry {
        load_id: 5063,
        is_adx: false,
        path: "prison/bgm_110.aix",
    },
    BgmFileEntry {
        load_id: 5062,
        is_adx: false,
        path: "prison/bgm_109.aix",
    },
    BgmFileEntry {
        load_id: 5072,
        is_adx: false,
        path: "prison/bgm_116.aix",
    },
    BgmFileEntry {
        load_id: 5044,
        is_adx: true,
        path: "prison/bgm_015.adx",
    },
    BgmFileEntry {
        load_id: 5083,
        is_adx: false,
        path: "prison/bgm_128.aix",
    },
    BgmFileEntry {
        load_id: 5049,
        is_adx: true,
        path: "prison/bgm_020.adx",
    },
    BgmFileEntry {
        load_id: 5076,
        is_adx: false,
        path: "prison/bgm_120.aix",
    },
    BgmFileEntry {
        load_id: 5082,
        is_adx: true,
        path: "hotel/bgm_126.adx",
    },
    BgmFileEntry {
        load_id: 5046,
        is_adx: true,
        path: "hotel/bgm_017.adx",
    },
    BgmFileEntry {
        load_id: 5065,
        is_adx: false,
        path: "hotel/bgm_112.aix",
    },
    BgmFileEntry {
        load_id: 5066,
        is_adx: false,
        path: "hotel/bgm_112_NG.aix",
    },
    BgmFileEntry {
        load_id: 5077,
        is_adx: false,
        path: "hotel/bgm_121.aix",
    },
    BgmFileEntry {
        load_id: 5038,
        is_adx: true,
        path: "hotel/bgm_009.adx",
    },
    BgmFileEntry {
        load_id: 5061,
        is_adx: false,
        path: "hotel/bgm_108.aix",
    },
    BgmFileEntry {
        load_id: 5080,
        is_adx: false,
        path: "hotel/bgm_124.aix",
    },
    BgmFileEntry {
        load_id: 5078,
        is_adx: false,
        path: "hotel/bgm_122.aix",
    },
    BgmFileEntry {
        load_id: 5067,
        is_adx: false,
        path: "hotel/bgm_113.aix",
    },
    BgmFileEntry {
        load_id: 5031,
        is_adx: true,
        path: "end/bgm_002.adx",
    },
    BgmFileEntry {
        load_id: 5041,
        is_adx: true,
        path: "end/bgm_012.adx",
    },
    BgmFileEntry {
        load_id: 5036,
        is_adx: true,
        path: "hotel/bgm_007.adx",
    },
    BgmFileEntry {
        load_id: 5057,
        is_adx: false,
        path: "mansion/bgm_104.aix",
    },
];

/// All 48 retail BGM page descriptors (`0x8A75D0` in `sh2pc.exe`).
pub const BGM_PAGES: [BgmPageEntry; 48] = [
    BgmPageEntry {
        load_id: -1,
        start_id: -1,
    }, // Page 0
    BgmPageEntry {
        load_id: 5068,
        start_id: 50114,
    }, // Page 1
    BgmPageEntry {
        load_id: 5051,
        start_id: 50021,
    }, // Page 2
    BgmPageEntry {
        load_id: 5071,
        start_id: 50115,
    }, // Page 3
    BgmPageEntry {
        load_id: 5032,
        start_id: 50002,
    }, // Page 4
    BgmPageEntry {
        load_id: 5074,
        start_id: 50118,
    }, // Page 5
    BgmPageEntry {
        load_id: 5056,
        start_id: 50103,
    }, // Page 6
    BgmPageEntry {
        load_id: 5030,
        start_id: 50000,
    }, // Page 7
    BgmPageEntry {
        load_id: 5043,
        start_id: 50013,
    }, // Page 8
    BgmPageEntry {
        load_id: 5054,
        start_id: 50101,
    }, // Page 9
    BgmPageEntry {
        load_id: 5055,
        start_id: 50102,
    }, // Page 10
    BgmPageEntry {
        load_id: 5073,
        start_id: 50117,
    }, // Page 11
    BgmPageEntry {
        load_id: 5081,
        start_id: 50125,
    }, // Page 12
    BgmPageEntry {
        load_id: 5033,
        start_id: 50003,
    }, // Page 13
    BgmPageEntry {
        load_id: 5034,
        start_id: 50004,
    }, // Page 14
    BgmPageEntry {
        load_id: 5047,
        start_id: 50017,
    }, // Page 15
    BgmPageEntry {
        load_id: 5075,
        start_id: 50119,
    }, // Page 16
    BgmPageEntry {
        load_id: 5064,
        start_id: 50111,
    }, // Page 17
    BgmPageEntry {
        load_id: 5079,
        start_id: 50123,
    }, // Page 18
    BgmPageEntry {
        load_id: 5045,
        start_id: 50015,
    }, // Page 19
    BgmPageEntry {
        load_id: 5058,
        start_id: 50105,
    }, // Page 20
    BgmPageEntry {
        load_id: 5053,
        start_id: 50100,
    }, // Page 21
    BgmPageEntry {
        load_id: 5059,
        start_id: 50106,
    }, // Page 22
    BgmPageEntry {
        load_id: 5050,
        start_id: 50020,
    }, // Page 23
    BgmPageEntry {
        load_id: 5060,
        start_id: 50107,
    }, // Page 24
    BgmPageEntry {
        load_id: 5063,
        start_id: 50110,
    }, // Page 25
    BgmPageEntry {
        load_id: 5062,
        start_id: 50109,
    }, // Page 26
    BgmPageEntry {
        load_id: 5072,
        start_id: 50116,
    }, // Page 27
    BgmPageEntry {
        load_id: 5044,
        start_id: 50014,
    }, // Page 28
    BgmPageEntry {
        load_id: 5083,
        start_id: 50128,
    }, // Page 29
    BgmPageEntry {
        load_id: 5049,
        start_id: 50019,
    }, // Page 30
    BgmPageEntry {
        load_id: 5076,
        start_id: 50120,
    }, // Page 31
    BgmPageEntry {
        load_id: 5082,
        start_id: 50126,
    }, // Page 32
    BgmPageEntry {
        load_id: 5046,
        start_id: 50016,
    }, // Page 33
    BgmPageEntry {
        load_id: 5065,
        start_id: 50112,
    }, // Page 34
    BgmPageEntry {
        load_id: 5066,
        start_id: 50127,
    }, // Page 35
    BgmPageEntry {
        load_id: 5077,
        start_id: 50121,
    }, // Page 36
    BgmPageEntry {
        load_id: 5038,
        start_id: 50008,
    }, // Page 37
    BgmPageEntry {
        load_id: 5061,
        start_id: 50108,
    }, // Page 38
    BgmPageEntry {
        load_id: 5080,
        start_id: 50124,
    }, // Page 39
    BgmPageEntry {
        load_id: 5078,
        start_id: 50122,
    }, // Page 40
    BgmPageEntry {
        load_id: 5067,
        start_id: 50113,
    }, // Page 41
    BgmPageEntry {
        load_id: 5031,
        start_id: 50001,
    }, // Page 42
    BgmPageEntry {
        load_id: 5041,
        start_id: 50011,
    }, // Page 43
    BgmPageEntry {
        load_id: 5036,
        start_id: 50006,
    }, // Page 44
    BgmPageEntry {
        load_id: 5057,
        start_id: 50104,
    }, // Page 45
    BgmPageEntry {
        load_id: 5069,
        start_id: 50129,
    }, // Page 46
    BgmPageEntry {
        load_id: 5070,
        start_id: 50130,
    }, // Page 47
];

/// Stage `glb_crd` coordinate space index for stages `0..=58`.
pub const STAGE_GLB_CRD: [u8; 59] = [
    0, 10, 6, 5, 1, 2, 9, 9, 9, 9, 9, 9, 9, 2, 3, 7, 3, 8, 10, 10, 10, 10, 10, 10, 10, 10, 10, 10,
    11, 11, 11, 11, 11, 11, 11, 11, 11, 11, 4, 12, 12, 12, 12, 13, 13, 13, 13, 13, 13, 13, 13, 13,
    14, 8, 3, 16, 16, 16, 9,
];

/// Byte size of one packed little-endian `_SOUND_DATA` record in [`BGM_SOUND_DATA_BIN`] (`0x40` bytes).
const BGM_SOUND_DATA_RECORD_BYTES: usize = 64;

/// Total number of `_SOUND_DATA` records across stages `0..=58` (`0x8BC8C0` in `sh2pc.exe`).
const BGM_SOUND_DATA_TOTAL_RECORDS: usize = 1_128;

/// Packed little-endian `_SOUND_DATA` binary blob extracted 1:1 from `sh2pc.exe` (`0x8BC8C0`).
const BGM_SOUND_DATA_BIN: &[u8] = include_bytes!("../data/bgm_sound_data.bin");

const _: () =
    assert!(BGM_SOUND_DATA_BIN.len() == BGM_SOUND_DATA_TOTAL_RECORDS * BGM_SOUND_DATA_RECORD_BYTES);

/// Per-stage `(start_record, record_count)` ranges inside [`BGM_SOUND_DATA_BIN`] for stages `0..=58`.
const STAGE_SOUND_DATA_RANGES: [(usize, usize); 59] = [
    (0, 2),     // stage 00
    (2, 9),     // stage 01
    (11, 6),    // stage 02
    (17, 6),    // stage 03
    (23, 16),   // stage 04
    (39, 80),   // stage 05
    (119, 15),  // stage 06
    (134, 38),  // stage 07
    (172, 9),   // stage 08
    (181, 25),  // stage 09
    (206, 11),  // stage 10
    (217, 15),  // stage 11
    (232, 41),  // stage 12
    (273, 11),  // stage 13
    (284, 73),  // stage 14
    (357, 5),   // stage 15
    (362, 2),   // stage 16
    (364, 6),   // stage 17
    (370, 20),  // stage 18
    (390, 21),  // stage 19
    (411, 21),  // stage 20
    (432, 16),  // stage 21
    (448, 10),  // stage 22
    (458, 11),  // stage 23
    (469, 7),   // stage 24
    (476, 14),  // stage 25
    (490, 29),  // stage 26
    (519, 12),  // stage 27
    (531, 7),   // stage 28
    (538, 12),  // stage 29
    (550, 14),  // stage 30
    (564, 26),  // stage 31
    (590, 15),  // stage 32
    (605, 6),   // stage 33
    (611, 37),  // stage 34
    (648, 59),  // stage 35
    (707, 23),  // stage 36
    (730, 6),   // stage 37
    (736, 12),  // stage 38
    (748, 19),  // stage 39
    (767, 28),  // stage 40
    (795, 16),  // stage 41
    (811, 6),   // stage 42
    (817, 11),  // stage 43
    (828, 19),  // stage 44
    (847, 14),  // stage 45
    (861, 6),   // stage 46
    (867, 3),   // stage 47
    (870, 16),  // stage 48
    (886, 16),  // stage 49
    (902, 16),  // stage 50
    (918, 16),  // stage 51
    (934, 16),  // stage 52
    (950, 6),   // stage 53
    (956, 73),  // stage 54
    (1029, 32), // stage 55
    (1061, 24), // stage 56
    (1085, 17), // stage 57
    (1102, 26), // stage 58
];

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
/// Decoded lazily once from [`BGM_SOUND_DATA_BIN`] with zero `unsafe` code.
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

#[cfg(test)]
mod tests {
    use super::*;

    fn encode_sound_data_record(rec: &SoundDataRecord) -> [u8; BGM_SOUND_DATA_RECORD_BYTES] {
        let mut buf = [0u8; BGM_SOUND_DATA_RECORD_BYTES];
        buf[0..4].copy_from_slice(&rec.x0.to_le_bytes());
        buf[4..8].copy_from_slice(&rec.z0.to_le_bytes());
        buf[8..12].copy_from_slice(&rec.x1.to_le_bytes());
        buf[12..16].copy_from_slice(&rec.z1.to_le_bytes());
        buf[16..20].copy_from_slice(&rec.x2.to_le_bytes());
        buf[20..24].copy_from_slice(&rec.z2.to_le_bytes());
        buf[24..28].copy_from_slice(&rec.max_y.to_le_bytes());
        buf[28..32].copy_from_slice(&rec.min_y.to_le_bytes());
        buf[32..36].copy_from_slice(&rec.flags.to_le_bytes());
        for (i, &c) in rec.chanstat.iter().enumerate() {
            buf[36 + i * 4..40 + i * 4].copy_from_slice(&c.to_le_bytes());
        }
        buf
    }

    #[test]
    fn stage_sound_data_counts_and_stage_lengths_match_sh2pc() {
        assert_eq!(STAGE_SOUND_DATA.len(), 59);
        assert_eq!(stage_sound_data(59), &[]);

        let mut total = 0usize;
        for (stage_idx, &(_start, expected_len)) in STAGE_SOUND_DATA_RANGES.iter().enumerate() {
            let slice = stage_sound_data(stage_idx);
            assert_eq!(
                slice.len(),
                expected_len,
                "stage {stage_idx} length mismatch"
            );
            total += slice.len();
        }
        assert_eq!(total, BGM_SOUND_DATA_TOTAL_RECORDS);
    }

    #[test]
    fn stage_sound_data_boundary_records_and_fnv1a_parity() {
        // First record in blob: Stage 0, Record 0
        let s0_r0 = &stage_sound_data(0)[0];
        assert_eq!(s0_r0.x0, 9_900_000_256.0_f32);
        assert_eq!(s0_r0.min_y, 9_900_000_256.0_f32);
        assert_eq!(s0_r0.flags, 1_073_741_824);
        assert_eq!(s0_r0.chanstat, [0; 7]);

        // Representative middle record: Stage 40 (Lakeview Hotel 1F), Record 19 (1F Lobby)
        let s40_r19 = &stage_sound_data(40)[19];
        assert_eq!(s40_r19.x0, -20_000.0);
        assert_eq!(s40_r19.z0, 61_000.0);
        assert_eq!(s40_r19.x2, -19_200.0);
        assert_eq!(s40_r19.z2, 59_600.0);
        assert_eq!(s40_r19.max_y, 50.0);
        assert_eq!(s40_r19.min_y, -2_100.0);
        assert_eq!(s40_r19.flags, 1_073_741_841);
        assert_eq!(
            s40_r19.chanstat,
            [0x0, 0x0, 0x0, 0x0, 0x0010_0000, 0x0000_0001, 0x0]
        );

        // Last record in blob: Stage 58, Record 25
        let s58 = stage_sound_data(58);
        let last = &s58[s58.len() - 1];
        assert_eq!(last.x0, 97_525.0);
        assert_eq!(last.z0, -16_850.0);
        assert_eq!(last.x2, 98_725.0);
        assert_eq!(last.z2, -18_050.0);
        assert_eq!(last.max_y, 50.0);
        assert_eq!(last.min_y, -1_450.0);
        assert_eq!(last.flags, 1_073_741_833);
        assert_eq!(last.chanstat, [0x15, 0x15, 0x8000, 0x0, 0x8000, 0x0, 0x0]);

        // Bit-for-bit FNV-1a-64 checksum across all 1,128 decoded records matching original Rust table
        let mut h: u64 = 0xCBF2_9CE4_8422_2325;
        for stage in STAGE_SOUND_DATA.iter() {
            for rec in *stage {
                for b in encode_sound_data_record(rec) {
                    h ^= u64::from(b);
                    h = h.wrapping_mul(0x0000_0100_0000_01B3);
                }
            }
        }
        assert_eq!(h, 0x4561_9D9F_3A90_3526);
    }
}
