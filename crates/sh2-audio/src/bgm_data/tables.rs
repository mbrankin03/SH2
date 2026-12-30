//! Pure static retail BGM descriptors, page mappings, coordinate indices, and packed
//! `_SOUND_DATA` blob ranges (`sh2pc.exe` `0x8A70B0`, `0x8A75D0`, `0x8BC8C0`).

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

/// Byte size of one packed little-endian `_SOUND_DATA` record in `BGM_SOUND_DATA_BIN` (`0x40` bytes).
pub(super) const BGM_SOUND_DATA_RECORD_BYTES: usize = 64;

/// Total number of `_SOUND_DATA` records across stages `0..=58` (`0x8BC8C0` in `sh2pc.exe`).
pub(super) const BGM_SOUND_DATA_TOTAL_RECORDS: usize = 1_128;

/// Packed little-endian `_SOUND_DATA` binary blob extracted 1:1 from `sh2pc.exe` (`0x8BC8C0`).
pub(super) const BGM_SOUND_DATA_BIN: &[u8] = include_bytes!("../../data/bgm_sound_data.bin");

const _: () =
    assert!(BGM_SOUND_DATA_BIN.len() == BGM_SOUND_DATA_TOTAL_RECORDS * BGM_SOUND_DATA_RECORD_BYTES);

/// Per-stage `(start_record, record_count)` ranges inside `BGM_SOUND_DATA_BIN` for stages `0..=58`.
pub(super) const STAGE_SOUND_DATA_RANGES: [(usize, usize); 59] = [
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
