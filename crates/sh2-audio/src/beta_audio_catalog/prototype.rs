//! PS2 Prototype (`SLUS_202.28` July 13, 2001 & `SLPM_123.45` E3 2001) `.sfc` / `.sdb` catalogs (`SH2-62`).

use crate::bgm_data::SoundDataRecord;

/// Metadata entry for the 33 PS2 S-Force 3D positional audio `.sfc` banks in `SLUS_202.28` (`se_file_list$1329` at `0x2b8570`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Ps2PrototypeSfcEntry {
    /// Index in `se_file_list$1329` (`0..=34`).
    pub list_index: usize,
    /// Relative path inside `DATA/SOUND.MGF`.
    pub path: &'static str,
    /// Byte offset inside July 13, 2001 `DATA/SOUND.MGF`.
    pub mgf_offset: u32,
    /// Size in bytes inside July 13, 2001 `DATA/SOUND.MGF`.
    pub byte_length: u32,
    /// Notes on stage usage or developer attribution.
    pub notes: &'static str,
}

/// Notable PS2 Prototype `.sfc` S-Force 3D positional audio banks (`SLUS_202.28` `0x2b8570`).
pub const PS2_PROTOTYPE_SFC_CATALOG: [Ps2PrototypeSfcEntry; 8] = [
    Ps2PrototypeSfcEntry {
        list_index: 1,
        path: "data/sound/s_force/town_east_a.sfc",
        mgf_offset: 0x0000_0000,
        byte_length: 446_512,
        notes: "Town East (prologue fog streets) S-Force 3D PCM bank",
    },
    Ps2PrototypeSfcEntry {
        list_index: 2,
        path: "data/sound/s_force/apart_e.sfc",
        mgf_offset: 0x0006_D800,
        byte_length: 616_576,
        notes: "Wood Side Apartments S-Force 3D PCM bank",
    },
    Ps2PrototypeSfcEntry {
        list_index: 5,
        path: "data/sound/s_force/apart_stair.sfc",
        mgf_offset: 0x001F_A800,
        byte_length: 500_784,
        notes: "Apartment Stairwell Pyramid Head Boss S-Force 3D PCM bank",
    },
    Ps2PrototypeSfcEntry {
        list_index: 9,
        path: "data/sound/s_force/hospital_1f_f.sfc",
        mgf_offset: 0x0037_8000,
        byte_length: 646_208,
        notes: "Brookhaven Hospital 1F Normal S-Force 3D PCM bank (largest .sfc)",
    },
    Ps2PrototypeSfcEntry {
        list_index: 15,
        path: "data/sound/s_force/iketani.sfc",
        mgf_offset: 0x0059_1000,
        byte_length: 528_512,
        notes: "Developer test soundbank named after Sound Designer Takayuki Iketani",
    },
    Ps2PrototypeSfcEntry {
        list_index: 24,
        path: "data/sound/s_force/labyrinth_e.sfc",
        mgf_offset: 0x009B_B800,
        byte_length: 528_512,
        notes: "Labyrinth East S-Force 3D PCM bank",
    },
    Ps2PrototypeSfcEntry {
        list_index: 27,
        path: "data/sound/s_force/eddie_boss.sfc",
        mgf_offset: 0x00B3_F800,
        byte_length: 590_096,
        notes: "Eddie Boss Meat Locker S-Force 3D PCM bank",
    },
    Ps2PrototypeSfcEntry {
        list_index: 28,
        path: "data/sound/s_force/hotel_1f_f.sfc",
        mgf_offset: 0x00BD_0000,
        byte_length: 416_336,
        notes: "Lakeview Hotel 1F S-Force 3D PCM bank",
    },
];

/// Metadata for the 14 cut/prototype `.sdb` spatial BGM mixing files in E3 2001 (`SLPM_123.45` `data_sound_snd_data.c`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Ps2PrototypeSdbSummary {
    /// `.sdb` filename in E3 `data/sound/snd_data/`.
    pub filename: &'static str,
    /// Offset inside E3 `snd_data.mgf` (`DATA.MGF + 340,490,240`).
    pub snd_data_mgf_offset: u32,
    /// File size in bytes.
    pub byte_length: u32,
    /// Number of 64-byte `_SOUND_DATA` records (`byte_length / 64`).
    pub record_count: usize,
    /// Comparison notes against July 13 (`SLUS_202.28`) and retail PC (`0x8BC8C0`).
    pub notes: &'static str,
}

/// Catalog of the E3 2001 (`SLPM_123.45`) cut 2-letter stage `.sdb` files and 75-record `tgs_trial.sdb`.
pub const E3_PROTOTYPE_SDB_CATALOG: [Ps2PrototypeSdbSummary; 15] = [
    Ps2PrototypeSdbSummary {
        filename: "tgs_trial.sdb",
        snd_data_mgf_offset: 141_312,
        byte_length: 4_800,
        record_count: 75,
        notes: "E3/TGS Trial 75-box spatial BGM layout (shrunk to 10 boxes in July 13 & Retail Stage 1)",
    },
    Ps2PrototypeSdbSummary {
        filename: "ap.sdb",
        snd_data_mgf_offset: 0,
        byte_length: 6_848,
        record_count: 107,
        notes: "Cut unified Apartments ('ap') 107-box table (split into apart_e1f..w2f before July 13)",
    },
    Ps2PrototypeSdbSummary {
        filename: "hp.sdb",
        snd_data_mgf_offset: 40_960,
        byte_length: 7_680,
        record_count: 120,
        notes: "Cut unified Brookhaven Hospital ('hp') 120-box table (split into hospital_bf..rf before July 13)",
    },
    Ps2PrototypeSdbSummary {
        filename: "rr.sdb",
        snd_data_mgf_offset: 102_400,
        byte_length: 2_496,
        record_count: 39,
        notes: "Cut unified Lakeview Hotel ('rr') 39-box table",
    },
    Ps2PrototypeSdbSummary {
        filename: "ru.sdb",
        snd_data_mgf_offset: 112_640,
        byte_length: 2_688,
        record_count: 42,
        notes: "Cut unified Labyrinth ('ru') 42-box table",
    },
    Ps2PrototypeSdbSummary {
        filename: "bw.sdb",
        snd_data_mgf_offset: 8_192,
        byte_length: 640,
        record_count: 10,
        notes: "Cut early Bowling Alley ('bw') 10-box table",
    },
    Ps2PrototypeSdbSummary {
        filename: "ca.sdb",
        snd_data_mgf_offset: 12_288,
        byte_length: 640,
        record_count: 10,
        notes: "Cut early Town East ('ca') 10-box table",
    },
    Ps2PrototypeSdbSummary {
        filename: "cb.sdb",
        snd_data_mgf_offset: 16_384,
        byte_length: 640,
        record_count: 10,
        notes: "Cut early Town ('cb') 10-box table",
    },
    Ps2PrototypeSdbSummary {
        filename: "cc.sdb",
        snd_data_mgf_offset: 20_480,
        byte_length: 640,
        record_count: 10,
        notes: "Cut early Town West ('cc') 10-box table",
    },
    Ps2PrototypeSdbSummary {
        filename: "cd.sdb",
        snd_data_mgf_offset: 24_576,
        byte_length: 640,
        record_count: 10,
        notes: "Cut early Rosewater Park ('cd') 10-box table",
    },
    Ps2PrototypeSdbSummary {
        filename: "er.sdb",
        snd_data_mgf_offset: 28_672,
        byte_length: 640,
        record_count: 10,
        notes: "Cut early Restroom ('er') 10-box table",
    },
    Ps2PrototypeSdbSummary {
        filename: "ob.sdb",
        snd_data_mgf_offset: 81_920,
        byte_length: 640,
        record_count: 10,
        notes: "Cut early Observation Deck ('ob') 10-box table",
    },
    Ps2PrototypeSdbSummary {
        filename: "ps.sdb",
        snd_data_mgf_offset: 88_064,
        byte_length: 640,
        record_count: 10,
        notes: "Cut early Prison ('ps') 10-box table",
    },
    Ps2PrototypeSdbSummary {
        filename: "qp.sdb",
        snd_data_mgf_offset: 94_208,
        byte_length: 640,
        record_count: 10,
        notes: "Cut early stage ('qp') 10-box table",
    },
    Ps2PrototypeSdbSummary {
        filename: "th.sdb",
        snd_data_mgf_offset: 147_456,
        byte_length: 640,
        record_count: 10,
        notes: "Cut early Historical Society ('th') 10-box table",
    },
];

/// Representative subset of E3 2001 `tgs_trial.sdb` (`SLPM_123.45`, `DATA.MGF + 340,631,552`)
/// `_SOUND_DATA` spatial bounding boxes extracted directly from the E3 trial binary (`SH2-62`),
/// enabling 3D wireframe inspection and comparison against retail `STAGE_01_SOUND_DATA` even when
/// the 2 GB E3 ISO is not mounted on disk.
pub const E3_TGS_TRIAL_SDB_SAMPLE_RECORDS: [SoundDataRecord; 11] = [
    // Record #0: Default fallback record (sentinel 9900000256.0)
    SoundDataRecord {
        x0: 9900000256.0,
        z0: 9900000256.0,
        x1: 9900000256.0,
        z1: 9900000256.0,
        x2: 9900000256.0,
        z2: 9900000256.0,
        max_y: 9900000256.0,
        min_y: 9900000256.0,
        flags: 0,
        chanstat: [0x21, 0, 0, 0, 0, 0, 0],
    },
    // Record #1: E3 TGS Trial West Corridor Box 1
    SoundDataRecord {
        x0: -25400.0,
        z0: -17550.0,
        x1: -25400.0,
        z1: -22950.0,
        x2: -9050.0,
        z2: -22950.0,
        max_y: 0.0,
        min_y: -3000.0,
        flags: 0,
        chanstat: [0x21, 0x20, 0, 0, 0, 0, 0],
    },
    // Record #2: E3 TGS Trial Room 101 Box
    SoundDataRecord {
        x0: -23600.0,
        z0: -22750.0,
        x1: -23600.0,
        z1: -29950.0,
        x2: -13550.0,
        z2: -29950.0,
        max_y: 0.0,
        min_y: -3000.0,
        flags: 0,
        chanstat: [0x21, 0x21, 0x20, 0, 0, 0, 0],
    },
    // Record #3: E3 TGS Trial Room 102 Box
    SoundDataRecord {
        x0: -24250.0,
        z0: -12050.0,
        x1: -24250.0,
        z1: -17850.0,
        x2: -17650.0,
        z2: -17850.0,
        max_y: 0.0,
        min_y: -3000.0,
        flags: 0,
        chanstat: [0x21, 0x20, 0x21, 0, 0, 0, 0],
    },
    // Record #4: E3 TGS Trial Room 103 Box
    SoundDataRecord {
        x0: -17900.0,
        z0: -10250.0,
        x1: -17900.0,
        z1: -17750.0,
        x2: -13300.0,
        z2: -17750.0,
        max_y: 0.0,
        min_y: -3000.0,
        flags: 0,
        chanstat: [0x21, 0, 0x21, 0x20, 0, 0, 0],
    },
    // Record #5: E3 TGS Trial Room 104 Box
    SoundDataRecord {
        x0: -13550.0,
        z0: -11950.0,
        x1: -13550.0,
        z1: -17800.0,
        x2: -8900.0,
        z2: -17800.0,
        max_y: 0.0,
        min_y: -3000.0,
        flags: 0,
        chanstat: [0x21, 0x21, 0, 0x21, 0, 0, 0],
    },
    // Record #6: E3 TGS Trial Central Hallway Box
    SoundDataRecord {
        x0: -9250.0,
        z0: -4900.0,
        x1: -9250.0,
        z1: -22900.0,
        x2: -5150.0,
        z2: -22900.0,
        max_y: 0.0,
        min_y: -3000.0,
        flags: 0,
        chanstat: [0x21, 0x21, 0x21, 0, 0, 0, 0],
    },
    // Record #7: E3 TGS Trial East Wing Box A
    SoundDataRecord {
        x0: 14700.0,
        z0: 22950.0,
        x1: 14700.0,
        z1: 17550.0,
        x2: 31050.0,
        z2: 17550.0,
        max_y: 0.0,
        min_y: -3000.0,
        flags: 0,
        chanstat: [0x21, 0, 0x21, 0x21, 0, 0, 0],
    },
    // Record #8: E3 TGS Trial East Wing Box B
    SoundDataRecord {
        x0: 54700.0,
        z0: 22950.0,
        x1: 54700.0,
        z1: 17550.0,
        x2: 71050.0,
        z2: 17550.0,
        max_y: 0.0,
        min_y: -3000.0,
        flags: 0,
        chanstat: [0x20, 0x21, 0x21, 0x21, 0, 0, 0],
    },
    // Record #9: E3 TGS Trial North Wing Box C
    SoundDataRecord {
        x0: 94700.0,
        z0: 62950.0,
        x1: 94700.0,
        z1: 57550.0,
        x2: 111050.0,
        z2: 57550.0,
        max_y: 0.0,
        min_y: -3000.0,
        flags: 0,
        chanstat: [0x21, 0x21, 0, 0, 0x21, 0, 0],
    },
    // Record #10: E3 TGS Trial Far Upper Wing Box D
    SoundDataRecord {
        x0: 130850.0,
        z0: 100600.0,
        x1: 130850.0,
        z1: 82600.0,
        x2: 134950.0,
        z2: 82600.0,
        max_y: 0.0,
        min_y: -3000.0,
        flags: 0,
        chanstat: [0x21, 0, 0x21, 0, 0x21, 0, 0],
    },
];
