//! Flooded Historical Society (`HH_Class_Water_01`) and Labyrinth (`HH_Class_Water_03, 04, 06, 07, 08, 09`)
//! indoor water room specifications (`SH2-394`).
//!
//! All `_Area_Info_List` geometries, lighting multipliers, `cos_beta_min` specular cutoffs, UV scroll
//! parameters, room ID bindings, and retail `.tbn2` texture paths are ported 1:1 from `SLUS_202.28`:
//! - Dispatch table `0x00370560[24, 26..31]` + room-association table `0x00370910[24, 26..31]`:
//!   - `[24]` `HH_Class_Water_01` (`0x0025d470`, `_Area_Info_List` `0x0036ee80`, 5 areas) -> `0x63` (`ROOM_STRANGE_AREA_2_B`)
//!   - `[26]` `HH_Class_Water_03` (`0x00276640`, `_Area_Info_List` `0x00373810`, 4 areas) -> `0x80` (`ROOM_LAB_BOTTOM_E`)
//!   - `[27]` `HH_Class_Water_04` (`0x00277a60`, `_Area_Info_List` `0x00373c80`, 7 areas) -> `0x85` (`ROOM_LAB_BOTTOM_I`)
//!   - `[28]` `HH_Class_Water_06` (`0x00278e80`, `_Area_Info_List` `0x00374360`, 8 areas) -> `0x7A` (`ROOM_LAB_BOTTOM_H`)
//!   - `[29]` `HH_Class_Water_07` (`0x0027a2b0`, `_Area_Info_List` `0x00374af0`, 7 areas) -> `0x7C` (`ROOM_LAB_BOTTOM_G`)
//!   - `[30]` `HH_Class_Water_08` (`0x0027b6d0`, `_Area_Info_List` `0x003751a0`, 7 areas) -> `0x7E` (`ROOM_LAB_BOTTOM_F`)
//!   - `[31]` `HH_Class_Water_09` (`0x0027ca60`, `_Area_Info_List` `0x00375830`, 3 areas) -> `0x82` (`ROOM_LAB_BOTTOM_C`)
//! - Texture slots `_TextureInfomeation_Table` (`0x00371420`):
//!   - Slot `0x05` (`5`): `pic/effect/gesui01.tbn2` (`Water_01`, room `0x63`)
//!   - Slot `0x04` (`4`): `pic/effect/psground02.tbn2` (`Water_03, 04, 06, 07, 08, 09`, rooms `0x7A..0x85`)

use super::profiles::{
    ROOM_LAB_BOTTOM_C, ROOM_LAB_BOTTOM_E, ROOM_LAB_BOTTOM_F, ROOM_LAB_BOTTOM_G, ROOM_LAB_BOTTOM_H,
    ROOM_LAB_BOTTOM_I, ROOM_STRANGE_AREA_2_B,
};
use super::{IndoorWaterAreaRect, IndoorWaterRoomSpec, INDOOR_WATER_COS_BETA_MIN};

/// `SLUS_202.28` `hh_class_water_01.c` `cos_beta_min$72` (`0x0036f208`): `cos(15 deg) ≈ 0.965925`.
pub const WATER_01_COS_BETA_MIN: f32 = 0.965_925;

/// `SLUS_202.28` `hh_class_water_03.c` (`0x00275b80:105`) & `hh_class_water_04.c` (`0x00276f40:115`):
/// `cos(25 deg) ≈ 0.906307`.
pub const WATER_03_04_COS_BETA_MIN: f32 = 0.906_307;

/// `SLUS_202.28` `hh_class_water_06.c` (`0x002783b0:121`) & `hh_class_water_07.c` (`0x002797f0:115`):
/// `cos(20 deg) ≈ 0.939692`.
pub const WATER_06_07_COS_BETA_MIN: f32 = 0.939_692;

/// `SLUS_202.28` `Effect2/hh_class_water_01.c` `_Area_Info_List` (`0x0036ee80`, 5 rects) — Strange Area 2B (`0x63`).
pub const WATER_01_AREAS: [IndoorWaterAreaRect; 5] = [
    IndoorWaterAreaRect {
        origin_mm: [-142_800.0, -200.0, 43_400.0],
        size_xz_mm: [6_200.0, 1_400.0],
        pitch_mm: 200.0,
        nx: 31,
        nz: 7,
    },
    IndoorWaterAreaRect {
        origin_mm: [-138_000.0, -200.0, 44_600.0],
        size_xz_mm: [1_400.0, 5_000.0],
        pitch_mm: 200.0,
        nx: 7,
        nz: 25,
    },
    IndoorWaterAreaRect {
        origin_mm: [-140_000.0, -200.0, 49_400.0],
        size_xz_mm: [3_400.0, 1_400.0],
        pitch_mm: 200.0,
        nx: 17,
        nz: 7,
    },
    IndoorWaterAreaRect {
        origin_mm: [-141_200.0, -200.0, 49_400.0],
        size_xz_mm: [1_400.0, 2_600.0],
        pitch_mm: 200.0,
        nx: 7,
        nz: 13,
    },
    IndoorWaterAreaRect {
        origin_mm: [-142_400.0, -200.0, 50_600.0],
        size_xz_mm: [1_400.0, 6_200.0],
        pitch_mm: 200.0,
        nx: 7,
        nz: 31,
    },
];

/// `SLUS_202.28` `Effect2/hh_class_water_03.c` `_Area_Info_List` (`0x00373810`, 4 rects) — Labyrinth Bottom E (`0x80`).
pub const WATER_03_AREAS: [IndoorWaterAreaRect; 4] = [
    IndoorWaterAreaRect {
        origin_mm: [56_700.0, -180.0, 17_100.0],
        size_xz_mm: [2_600.0, 1_600.0],
        pitch_mm: 200.0,
        nx: 13,
        nz: 8,
    },
    IndoorWaterAreaRect {
        origin_mm: [59_100.0, -180.0, 17_100.0],
        size_xz_mm: [1_600.0, 4_200.0],
        pitch_mm: 200.0,
        nx: 8,
        nz: 21,
    },
    IndoorWaterAreaRect {
        origin_mm: [59_100.0, -180.0, 21_100.0],
        size_xz_mm: [4_000.0, 1_600.0],
        pitch_mm: 200.0,
        nx: 20,
        nz: 8,
    },
    IndoorWaterAreaRect {
        origin_mm: [59_100.0, -180.0, 22_500.0],
        size_xz_mm: [1_600.0, 7_800.0],
        pitch_mm: 200.0,
        nx: 8,
        nz: 39,
    },
];

/// `SLUS_202.28` `Effect2/hh_class_water_04.c` `_Area_Info_List` (`0x00373c80`, 7 rects) — Labyrinth Bottom I (`0x85`).
pub const WATER_04_AREAS: [IndoorWaterAreaRect; 7] = [
    IndoorWaterAreaRect {
        origin_mm: [96_300.0, -180.0, 19_100.0],
        size_xz_mm: [3_800.0, 1_600.0],
        pitch_mm: 200.0,
        nx: 19,
        nz: 8,
    },
    IndoorWaterAreaRect {
        origin_mm: [99_900.0, -180.0, 19_100.0],
        size_xz_mm: [1_200.0, 2_800.0],
        pitch_mm: 200.0,
        nx: 6,
        nz: 14,
    },
    IndoorWaterAreaRect {
        origin_mm: [100_900.0, -180.0, 19_100.0],
        size_xz_mm: [3_800.0, 1_600.0],
        pitch_mm: 200.0,
        nx: 19,
        nz: 8,
    },
    IndoorWaterAreaRect {
        origin_mm: [104_500.0, -180.0, 19_100.0],
        size_xz_mm: [4_000.0, 1_600.0],
        pitch_mm: 200.0,
        nx: 20,
        nz: 8,
    },
    IndoorWaterAreaRect {
        origin_mm: [99_900.0, -180.0, 21_700.0],
        size_xz_mm: [1_200.0, 3_800.0],
        pitch_mm: 200.0,
        nx: 6,
        nz: 19,
    },
    IndoorWaterAreaRect {
        origin_mm: [96_100.0, -180.0, 24_300.0],
        size_xz_mm: [4_000.0, 1_200.0],
        pitch_mm: 200.0,
        nx: 20,
        nz: 6,
    },
    IndoorWaterAreaRect {
        origin_mm: [95_100.0, -180.0, 23_500.0],
        size_xz_mm: [1_200.0, 2_000.0],
        pitch_mm: 200.0,
        nx: 6,
        nz: 10,
    },
];

/// `SLUS_202.28` `Effect2/hh_class_water_06.c` `_Area_Info_List` (`0x00374360`, 8 rects) — Labyrinth Bottom H (`0x7A`).
pub const WATER_06_AREAS: [IndoorWaterAreaRect; 8] = [
    IndoorWaterAreaRect {
        origin_mm: [136_300.0, -165.0, 53_300.0],
        size_xz_mm: [3_200.0, 3_200.0],
        pitch_mm: 200.0,
        nx: 16,
        nz: 16,
    },
    IndoorWaterAreaRect {
        origin_mm: [137_100.0, -165.0, 56_300.0],
        size_xz_mm: [3_200.0, 3_600.0],
        pitch_mm: 200.0,
        nx: 16,
        nz: 18,
    },
    IndoorWaterAreaRect {
        origin_mm: [138_700.0, -165.0, 59_700.0],
        size_xz_mm: [4_800.0, 1_600.0],
        pitch_mm: 200.0,
        nx: 24,
        nz: 8,
    },
    IndoorWaterAreaRect {
        origin_mm: [139_300.0, -165.0, 54_100.0],
        size_xz_mm: [4_200.0, 1_600.0],
        pitch_mm: 200.0,
        nx: 21,
        nz: 8,
    },
    IndoorWaterAreaRect {
        origin_mm: [141_900.0, -165.0, 55_500.0],
        size_xz_mm: [1_600.0, 4_400.0],
        pitch_mm: 200.0,
        nx: 8,
        nz: 22,
    },
    IndoorWaterAreaRect {
        origin_mm: [141_900.0, -165.0, 61_100.0],
        size_xz_mm: [1_600.0, 5_400.0],
        pitch_mm: 200.0,
        nx: 8,
        nz: 27,
    },
    IndoorWaterAreaRect {
        origin_mm: [137_900.0, -165.0, 64_900.0],
        size_xz_mm: [4_200.0, 1_600.0],
        pitch_mm: 200.0,
        nx: 21,
        nz: 8,
    },
    IndoorWaterAreaRect {
        origin_mm: [139_500.0, -165.0, 66_300.0],
        size_xz_mm: [1_600.0, 3_800.0],
        pitch_mm: 200.0,
        nx: 8,
        nz: 19,
    },
];

/// `SLUS_202.28` `Effect2/hh_class_water_07.c` `_Area_Info_List` (`0x00374af0`, 7 rects) — Labyrinth Bottom G (`0x7C`).
pub const WATER_07_AREAS: [IndoorWaterAreaRect; 7] = [
    IndoorWaterAreaRect {
        origin_mm: [139_900.0, -165.0, 9_500.0],
        size_xz_mm: [4_000.0, 4_000.0],
        pitch_mm: 200.0,
        nx: 20,
        nz: 20,
    },
    IndoorWaterAreaRect {
        origin_mm: [141_100.0, -165.0, 13_300.0],
        size_xz_mm: [1_600.0, 4_800.0],
        pitch_mm: 200.0,
        nx: 8,
        nz: 24,
    },
    IndoorWaterAreaRect {
        origin_mm: [138_900.0, -165.0, 16_700.0],
        size_xz_mm: [2_400.0, 1_400.0],
        pitch_mm: 200.0,
        nx: 12,
        nz: 7,
    },
    IndoorWaterAreaRect {
        origin_mm: [137_500.0, -165.0, 16_700.0],
        size_xz_mm: [1_600.0, 5_600.0],
        pitch_mm: 200.0,
        nx: 8,
        nz: 28,
    },
    IndoorWaterAreaRect {
        origin_mm: [138_900.0, -165.0, 18_100.0],
        size_xz_mm: [2_400.0, 1_400.0],
        pitch_mm: 200.0,
        nx: 12,
        nz: 7,
    },
    IndoorWaterAreaRect {
        origin_mm: [141_100.0, -165.0, 18_100.0],
        size_xz_mm: [3_800.0, 2_800.0],
        pitch_mm: 200.0,
        nx: 19,
        nz: 14,
    },
    IndoorWaterAreaRect {
        origin_mm: [138_900.0, -165.0, 20_700.0],
        size_xz_mm: [3_000.0, 1_600.0],
        pitch_mm: 200.0,
        nx: 15,
        nz: 8,
    },
];

/// `SLUS_202.28` `Effect2/hh_class_water_08.c` `_Area_Info_List` (`0x003751a0`, 7 rects) — Labyrinth Bottom F (`0x7E`).
pub const WATER_08_AREAS: [IndoorWaterAreaRect; 7] = [
    IndoorWaterAreaRect {
        origin_mm: [57_700.0, -180.0, -24_300.0],
        size_xz_mm: [1_600.0, 1_600.0],
        pitch_mm: 200.0,
        nx: 8,
        nz: 8,
    },
    IndoorWaterAreaRect {
        origin_mm: [57_700.0, -180.0, -25_300.0],
        size_xz_mm: [4_800.0, 1_200.0],
        pitch_mm: 200.0,
        nx: 24,
        nz: 6,
    },
    IndoorWaterAreaRect {
        origin_mm: [62_300.0, -180.0, -25_300.0],
        size_xz_mm: [1_200.0, 8_400.0],
        pitch_mm: 200.0,
        nx: 6,
        nz: 42,
    },
    IndoorWaterAreaRect {
        origin_mm: [60_300.0, -180.0, -22_900.0],
        size_xz_mm: [2_200.0, 1_600.0],
        pitch_mm: 200.0,
        nx: 11,
        nz: 8,
    },
    IndoorWaterAreaRect {
        origin_mm: [57_700.0, -180.0, -18_100.0],
        size_xz_mm: [4_800.0, 1_200.0],
        pitch_mm: 200.0,
        nx: 24,
        nz: 6,
    },
    IndoorWaterAreaRect {
        origin_mm: [56_700.0, -180.0, -24_300.0],
        size_xz_mm: [1_200.0, 7_400.0],
        pitch_mm: 200.0,
        nx: 6,
        nz: 37,
    },
    IndoorWaterAreaRect {
        origin_mm: [57_700.0, -180.0, -19_300.0],
        size_xz_mm: [3_000.0, 1_400.0],
        pitch_mm: 200.0,
        nx: 15,
        nz: 7,
    },
];

/// `SLUS_202.28` `Effect2/hh_class_water_09.c` `_Area_Info_List` (`0x00375830`, 3 rects) — Labyrinth Bottom C (`0x82`).
pub const WATER_09_AREAS: [IndoorWaterAreaRect; 3] = [
    IndoorWaterAreaRect {
        origin_mm: [19_500.0, -180.0, -58_700.0],
        size_xz_mm: [1_600.0, 5_000.0],
        pitch_mm: 200.0,
        nx: 8,
        nz: 25,
    },
    IndoorWaterAreaRect {
        origin_mm: [19_500.0, -180.0, -60_100.0],
        size_xz_mm: [4_000.0, 1_600.0],
        pitch_mm: 200.0,
        nx: 20,
        nz: 8,
    },
    IndoorWaterAreaRect {
        origin_mm: [21_900.0, -180.0, -62_900.0],
        size_xz_mm: [1_600.0, 3_000.0],
        pitch_mm: 200.0,
        nx: 8,
        nz: 15,
    },
];

/// Complete room spec for `HH_Class_Water_01` (`0x0025d470`, `R_STRANGE_AREA_2_B` `0x63`).
pub const WATER_01_STRANGE_AREA_2B: IndoorWaterRoomSpec = IndoorWaterRoomSpec {
    room_id: ROOM_STRANGE_AREA_2_B,
    areas: &WATER_01_AREAS,
    texture_rel_path: "pic/effect/gesui01.tbn2",
    light_base_rgb: [30.0, 30.0, 30.0],
    amb_base_rgb: [64.0, 64.0, 64.0],
    ambient_off_rgba: [19.0, 19.0, 19.0, 255.0],
    specular_rgba: [96.0, 96.0, 96.0, 96.0],
    cos_beta_min: WATER_01_COS_BETA_MIN,
    amb_alpha: 60.0,
    light_alpha: 120.0,
    uv_scale_st: [2.5, 2.5],
    uv_degree: 40.0,
    uv_center: 0.0,
    uv_base_move: 24.0,
    cull_min_y_mm: None,
    stretch_uv_01: false,
    unconditional_specular: false,
};

/// Complete room spec for `HH_Class_Water_03` (`0x00276640`, `R_LAB_BOTTOM_E` `0x80`).
pub const WATER_03_LAB_BOTTOM_E: IndoorWaterRoomSpec = IndoorWaterRoomSpec {
    room_id: ROOM_LAB_BOTTOM_E,
    areas: &WATER_03_AREAS,
    texture_rel_path: "pic/effect/psground02.tbn2",
    light_base_rgb: [20.0, 20.0, 20.0],
    amb_base_rgb: [64.0, 64.0, 64.0],
    ambient_off_rgba: [19.0, 19.0, 19.0, 255.0],
    specular_rgba: [48.0, 48.0, 48.0, 32.0],
    cos_beta_min: WATER_03_04_COS_BETA_MIN,
    amb_alpha: 40.0,
    light_alpha: 80.0,
    uv_scale_st: [2.5, 2.5],
    uv_degree: 40.0,
    uv_center: 0.0,
    uv_base_move: 8.0,
    cull_min_y_mm: None,
    stretch_uv_01: false,
    unconditional_specular: false,
};

/// Complete room spec for `HH_Class_Water_04` (`0x00277a60`, `R_LAB_BOTTOM_I` `0x85`).
pub const WATER_04_LAB_BOTTOM_I: IndoorWaterRoomSpec = IndoorWaterRoomSpec {
    room_id: ROOM_LAB_BOTTOM_I,
    areas: &WATER_04_AREAS,
    texture_rel_path: "pic/effect/psground02.tbn2",
    light_base_rgb: [20.0, 20.0, 20.0],
    amb_base_rgb: [64.0, 64.0, 64.0],
    ambient_off_rgba: [19.0, 19.0, 19.0, 255.0],
    specular_rgba: [48.0, 48.0, 48.0, 32.0],
    cos_beta_min: WATER_03_04_COS_BETA_MIN,
    amb_alpha: 40.0,
    light_alpha: 80.0,
    uv_scale_st: [2.5, 2.5],
    uv_degree: 40.0,
    uv_center: 0.0,
    uv_base_move: 8.0,
    cull_min_y_mm: None,
    stretch_uv_01: false,
    unconditional_specular: false,
};

/// Complete room spec for `HH_Class_Water_06` (`0x00278e80`, `R_LAB_BOTTOM_H` `0x7A`).
pub const WATER_06_LAB_BOTTOM_H: IndoorWaterRoomSpec = IndoorWaterRoomSpec {
    room_id: ROOM_LAB_BOTTOM_H,
    areas: &WATER_06_AREAS,
    texture_rel_path: "pic/effect/psground02.tbn2",
    light_base_rgb: [20.0, 20.0, 20.0],
    amb_base_rgb: [64.0, 64.0, 64.0],
    ambient_off_rgba: [19.0, 19.0, 19.0, 255.0],
    specular_rgba: [48.0, 48.0, 48.0, 64.0],
    cos_beta_min: WATER_06_07_COS_BETA_MIN,
    amb_alpha: 40.0,
    light_alpha: 80.0,
    uv_scale_st: [2.5, 2.5],
    uv_degree: 40.0,
    uv_center: 0.0,
    uv_base_move: 8.0,
    cull_min_y_mm: None,
    stretch_uv_01: false,
    unconditional_specular: false,
};

/// Complete room spec for `HH_Class_Water_07` (`0x0027a2b0`, `R_LAB_BOTTOM_G` `0x7C`).
pub const WATER_07_LAB_BOTTOM_G: IndoorWaterRoomSpec = IndoorWaterRoomSpec {
    room_id: ROOM_LAB_BOTTOM_G,
    areas: &WATER_07_AREAS,
    texture_rel_path: "pic/effect/psground02.tbn2",
    light_base_rgb: [20.0, 20.0, 20.0],
    amb_base_rgb: [64.0, 64.0, 64.0],
    ambient_off_rgba: [19.0, 19.0, 19.0, 255.0],
    specular_rgba: [48.0, 48.0, 48.0, 64.0],
    cos_beta_min: WATER_06_07_COS_BETA_MIN,
    amb_alpha: 40.0,
    light_alpha: 80.0,
    uv_scale_st: [2.5, 2.5],
    uv_degree: 40.0,
    uv_center: 0.0,
    uv_base_move: 8.0,
    cull_min_y_mm: None,
    stretch_uv_01: false,
    unconditional_specular: false,
};

/// Complete room spec for `HH_Class_Water_08` (`0x0027b6d0`, `R_LAB_BOTTOM_F` `0x7E`).
pub const WATER_08_LAB_BOTTOM_F: IndoorWaterRoomSpec = IndoorWaterRoomSpec {
    room_id: ROOM_LAB_BOTTOM_F,
    areas: &WATER_08_AREAS,
    texture_rel_path: "pic/effect/psground02.tbn2",
    light_base_rgb: [20.0, 20.0, 20.0],
    amb_base_rgb: [64.0, 64.0, 64.0],
    ambient_off_rgba: [19.0, 19.0, 19.0, 255.0],
    specular_rgba: [48.0, 48.0, 48.0, 64.0],
    cos_beta_min: INDOOR_WATER_COS_BETA_MIN,
    amb_alpha: 40.0,
    light_alpha: 80.0,
    uv_scale_st: [2.5, 2.5],
    uv_degree: 40.0,
    uv_center: 0.0,
    uv_base_move: 8.0,
    cull_min_y_mm: None,
    stretch_uv_01: false,
    unconditional_specular: false,
};

/// Complete room spec for `HH_Class_Water_09` (`0x0027ca60`, `R_LAB_BOTTOM_C` `0x82`).
pub const WATER_09_LAB_BOTTOM_C: IndoorWaterRoomSpec = IndoorWaterRoomSpec {
    room_id: ROOM_LAB_BOTTOM_C,
    areas: &WATER_09_AREAS,
    texture_rel_path: "pic/effect/psground02.tbn2",
    light_base_rgb: [20.0, 20.0, 20.0],
    amb_base_rgb: [64.0, 64.0, 64.0],
    ambient_off_rgba: [19.0, 19.0, 19.0, 255.0],
    specular_rgba: [48.0, 48.0, 48.0, 64.0],
    cos_beta_min: INDOOR_WATER_COS_BETA_MIN,
    amb_alpha: 40.0,
    light_alpha: 80.0,
    uv_scale_st: [2.5, 2.5],
    uv_degree: 40.0,
    uv_center: 0.0,
    uv_base_move: 8.0,
    cull_min_y_mm: None,
    stretch_uv_01: false,
    unconditional_specular: false,
};
