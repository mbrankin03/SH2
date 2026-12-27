//! Lakeview Hotel Otherworld basement (`HH_Class_Water_11..15`) and Final Boss (`HH_Class_Water_10`)
//! indoor water room specifications.
//!
//! All `_Area_Info_List` geometries, lighting multipliers, UV scroll parameters, room ID bindings,
//! and retail `.tbn2` texture paths are ported 1:1 from `SLUS_202.28`:
//! - Dispatch table `0x00370560[32..37]` + room-association table `0x00370910[32..37]`:
//!   - `[32]` `HH_Class_Water_10` (`0x0025fa00`) -> `0xBB` (`ROOM_FINAL_BOSS_RM`)
//!   - `[33]` `HH_Class_Water_11` (`0x00260b60`) -> `0xB6` (`ROOM_HTL_ALT_BAR`)
//!   - `[34]` `HH_Class_Water_12` (`0x00262050`) -> `0xB7` (`ROOM_HTL_ALT_BAR_KITCHEN`)
//!   - `[35]` `HH_Class_Water_13` (`0x00263510`) -> `0xAB` (`ROOM_HTL_ALT_EMPLOYEE_STAIRS`)
//!   - `[36]` `HH_Class_Water_14` (`0x00264760`) -> `0xB8` (`ROOM_HTL_ALT_ELEVATOR`)
//!   - `[37]` `HH_Class_Water_15` (`0x00265b00`) -> `0xB9` (`ROOM_HTL_ALT_EMPLOYEE_HALL_BF`)
//! - Texture slots `_TextureInfomeation_Table` (`0x00371420`):
//!   - Slot `0x0E` (`14`): `pic/effect/water02.tbn2` (`Water_10`)
//!   - Slot `0x06` (`6`):  `pic/effect/bar00.tbn2` (`Water_11`)
//!   - Slot `0x07` (`7`):  `pic/effect/kitchen00.tbn2` (`Water_12`)
//!   - Slot `0x0A` (`10`): `pic/effect/hbstair00.tbn2` (`Water_13`)
//!   - Slot `0x08` (`8`):  `pic/effect/passba00.tbn2` (`Water_14`)
//!   - Slot `0x09` (`9`):  `pic/effect/passbb00.tbn2` (`Water_15`)

use super::profiles::{
    ROOM_APT_W_STAIRCASE_N, ROOM_FINAL_BOSS_RM, ROOM_HTL_ALT_BAR, ROOM_HTL_ALT_BAR_KITCHEN,
    ROOM_HTL_ALT_ELEVATOR, ROOM_HTL_ALT_EMPLOYEE_HALL_BF, ROOM_HTL_ALT_EMPLOYEE_STAIRS,
};
use super::{IndoorWaterAreaRect, IndoorWaterRoomSpec, INDOOR_WATER_COS_BETA_MIN};

/// `SLUS_202.28` `Effect2/hh_class_water_30.c` `cos_beta_min$80` (`0x00370420`, `0x3f51b3f2`):
/// `cos(35 deg) ≈ 0.819152` specular cutoff for Blue Creek Pyramid Head Stairwell (`ap88`).
pub const WATER_30_COS_BETA_MIN: f32 = 0.819_152;

/// `sh2pc.exe` `HH_Class_Water_30` (`0x004e318b..0x004e31a0`, `SLUS_202.28` `0x00267940:538`):
/// stairwell water drain rate in PS2 Y-down mm/s (`(50.0 / 10.0) * 30.0 = 150.0` mm/s, where
/// `0x006a6dcc = 50.0`, `0x0089c1a4 = 10.0`, `0x006bc194 = 1.0/30.0`).
pub const WATER_30_DRAIN_SPEED_MM_PER_SEC: f32 = 150.0;

/// `sh2pc.exe` `HH_Class_Water_30` (`0x004e31b2`, `0x006aef34 = 1700.0`, `SLUS_202.28`
/// `0x00267940:540`): total downward Y displacement in PS2 mm before setting `flag(148)`
/// (`flag_work[4] |= 0x100000`) and despawning the stairwell water surface.
pub const WATER_30_DRAIN_MAX_OFFSET_MM: f32 = 1_700.0;

/// `SLUS_202.28` `Effect2/hh_class_water_30.c` `_Area_Info_List` (`0x00370390`) & retail
/// `sh2pc.exe` (`0x0089c0e0`) — Blue Creek Apartments Pyramid Head Stairwell (`0x21`, `ap88`).
pub const WATER_30_AREAS: [IndoorWaterAreaRect; 1] = [IndoorWaterAreaRect {
    origin_mm: [98_750.0, -1_450.0, -100_850.0],
    size_xz_mm: [3_000.0, 2_400.0],
    pitch_mm: 150.0,
    nx: 20,
    nz: 16,
}];

/// Complete room spec for `HH_Class_Water_30` (`SLUS_202.28` `0x00267940`, `_water_30_list`
/// `0x003708e8 = 0x21`, `sh2pc.exe` `0x004e2e60` / `0x0089c0e0`, `ap88` Pyramid Head Stairwell).
///
/// Texture slot `0x0b` (`HH_Class_Prefix_Water_30` `0x00267800`) loads `pic/effect/apstair00.tbn2`;
/// lighting vectors `0x00370450 = [48,48,48]`, `0x00370460 = [64,64,64]`, `0x00370470 = [128,128,128,64]`,
/// `ambient_off_rgba = [19,19,19,192]` (`sh2pc.exe` `0x0089c16c..0x0089c178`, `0x004e2799..0x004e27d1`),
/// `amb_alpha = 64.0` (`0x00370480`), `light_alpha = 32.0` (`0x00370488`), UV scroll
/// `degree = 40.0` (`0x0089c1d8`), `base_move = 8.0` (`0x0089c1d4`), `center = 0.0` (`0x0089c1dc`).
pub const WATER_30_APART_STAIRWELL: IndoorWaterRoomSpec = IndoorWaterRoomSpec {
    room_id: ROOM_APT_W_STAIRCASE_N,
    areas: &WATER_30_AREAS,
    texture_rel_path: "pic/effect/apstair00.tbn2",
    light_base_rgb: [48.0, 48.0, 48.0],
    amb_base_rgb: [64.0, 64.0, 64.0],
    ambient_off_rgba: [19.0, 19.0, 19.0, 192.0],
    specular_rgba: [128.0, 128.0, 128.0, 64.0],
    cos_beta_min: WATER_30_COS_BETA_MIN,
    amb_alpha: 64.0,
    light_alpha: 32.0,
    uv_scale_st: [1.0, 1.0],
    uv_degree: 40.0,
    uv_center: 0.0,
    uv_base_move: 8.0,
    cull_min_y_mm: None,
    stretch_uv_01: true,
    unconditional_specular: true,
};

/// Deterministic 1:1 drain animation state for Blue Creek Stairwell `HH_Class_Water_30`
/// (`SLUS_202.28` `0x00267940:534-549`, `sh2pc.exe` `0x004e317f..0x004e31d3`, `SH2-386`).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct StairwellWaterDrainState {
    /// Cumulative downward Y displacement in PS2 mm (`0.0..=WATER_30_DRAIN_MAX_OFFSET_MM`).
    pub y_offset_mm: f32,
}

impl StairwellWaterDrainState {
    /// Resets the drain offset to `0.0` mm (flooded baseline).
    pub fn reset(&mut self) {
        self.y_offset_mm = 0.0;
    }

    /// Advances the stairwell drain animation by `dt_secs` when `flag(147)` (`draining`) is set
    /// and `flag(148)` (`already_drained`) is clear.
    ///
    /// Returns `(y_offset_mm, finished_now)`, where `finished_now` is `true` on the step that
    /// crosses `WATER_30_DRAIN_MAX_OFFSET_MM` (`1700.0` mm, raising `flag(148)`).
    pub fn step(&mut self, dt_secs: f32, draining: bool, already_drained: bool) -> (f32, bool) {
        if already_drained {
            self.y_offset_mm = WATER_30_DRAIN_MAX_OFFSET_MM;
            return (self.y_offset_mm, false);
        }
        if !draining {
            self.y_offset_mm = 0.0;
            return (0.0, false);
        }
        let dt = dt_secs.max(0.0);
        self.y_offset_mm += WATER_30_DRAIN_SPEED_MM_PER_SEC * dt;
        if self.y_offset_mm > WATER_30_DRAIN_MAX_OFFSET_MM {
            self.y_offset_mm = WATER_30_DRAIN_MAX_OFFSET_MM;
            return (self.y_offset_mm, true);
        }
        (self.y_offset_mm, false)
    }
}

/// `SLUS_202.28` `Effect2/hh_class_water_10.c` `_Area_Info_List` (`0x0036f510`) — Final Boss Room (`0xBB`).
pub const WATER_10_AREAS: [IndoorWaterAreaRect; 1] = [IndoorWaterAreaRect {
    origin_mm: [58_000.0, 160.0, 56_000.0],
    size_xz_mm: [4_200.0, 8_200.0],
    pitch_mm: 200.0,
    nx: 21,
    nz: 41,
}];

/// `SLUS_202.28` `Effect2/hh_class_water_11.c` `_Area_Info_List` (`0x0036f6a0`) — Hotel Alt Bar (`0xB6`).
pub const WATER_11_AREAS: [IndoorWaterAreaRect; 1] = [IndoorWaterAreaRect {
    origin_mm: [-21_200.0, -280.0, -22_000.0],
    size_xz_mm: [2_500.0, 3_700.0],
    pitch_mm: 100.0,
    nx: 25,
    nz: 37,
}];

/// `SLUS_202.28` `Effect2/hh_class_water_12.c` `_Area_Info_List` (`0x0036f860`) — Hotel Alt Kitchen (`0xB7`).
pub const WATER_12_AREAS: [IndoorWaterAreaRect; 1] = [IndoorWaterAreaRect {
    origin_mm: [-60_800.0, -310.0, -21_200.0],
    size_xz_mm: [1_700.0, 2_900.0],
    pitch_mm: 100.0,
    nx: 17,
    nz: 29,
}];

/// `SLUS_202.28` `Effect2/hh_class_water_13.c` `_Area_Info_List` (`0x0036fa20`) — Hotel Alt Employee Stairs (`0xAB`, `0x370910[35]`).
pub const WATER_13_AREAS: [IndoorWaterAreaRect; 1] = [IndoorWaterAreaRect {
    origin_mm: [-101_200.0, -320.0, -20_600.0],
    size_xz_mm: [2_900.0, 1_300.0],
    pitch_mm: 100.0,
    nx: 29,
    nz: 13,
}];

/// `SLUS_202.28` `Effect2/hh_class_water_14.c` `_Area_Info_List` (`0x0036fbf0`) — Hotel Alt Elevator (`0xB8`, `0x370910[36]`).
pub const WATER_14_AREAS: [IndoorWaterAreaRect; 1] = [IndoorWaterAreaRect {
    origin_mm: [-18_800.0, -360.0, -57_200.0],
    size_xz_mm: [4_200.0, 1_500.0],
    pitch_mm: 100.0,
    nx: 42,
    nz: 15,
}];

/// `SLUS_202.28` `Effect2/hh_class_water_15.c` `_Area_Info_List` (`0x0036fe10`) — Hotel Alt Employee Hall BF (`0xB9`, 4 rects).
pub const WATER_15_AREAS: [IndoorWaterAreaRect; 4] = [
    IndoorWaterAreaRect {
        origin_mm: [-63_200.0, -350.0, -64_800.0],
        size_xz_mm: [2_900.0, 900.0],
        pitch_mm: 100.0,
        nx: 29,
        nz: 9,
    },
    IndoorWaterAreaRect {
        origin_mm: [-60_400.0, -350.0, -64_800.0],
        size_xz_mm: [900.0, 5_300.0],
        pitch_mm: 100.0,
        nx: 9,
        nz: 53,
    },
    IndoorWaterAreaRect {
        origin_mm: [-62_400.0, -350.0, -62_800.0],
        size_xz_mm: [2_100.0, 1_300.0],
        pitch_mm: 100.0,
        nx: 21,
        nz: 13,
    },
    IndoorWaterAreaRect {
        origin_mm: [-59_600.0, -350.0, -63_600.0],
        size_xz_mm: [1_700.0, 800.0],
        pitch_mm: 100.0,
        nx: 17,
        nz: 8,
    },
];

/// Complete room spec for `HH_Class_Water_10` (`0x0025fa00`, `R_FINAL_BOSS_RM` `0xBB`).
///
/// `HH_Class_Water_10` (`0x0025fa00:390`) culls the water plane when `player_y < -6000.0` mm.
pub const WATER_10_FINAL_BOSS: IndoorWaterRoomSpec = IndoorWaterRoomSpec {
    room_id: ROOM_FINAL_BOSS_RM,
    areas: &WATER_10_AREAS,
    texture_rel_path: "pic/effect/water02.tbn2",
    light_base_rgb: [16.0, 16.0, 16.0],
    amb_base_rgb: [64.0, 64.0, 64.0],
    ambient_off_rgba: [19.0, 19.0, 19.0, 255.0],
    specular_rgba: [255.0, 255.0, 255.0, 64.0],
    cos_beta_min: INDOOR_WATER_COS_BETA_MIN,
    amb_alpha: 32.0,
    light_alpha: 128.0,
    uv_scale_st: [7.0, 7.0],
    uv_degree: 10.0,
    uv_center: 128.0,
    uv_base_move: 128.0,
    cull_min_y_mm: Some(-6_000.0),
    stretch_uv_01: false,
    unconditional_specular: false,
};

/// Complete room spec for `HH_Class_Water_11` (`0x00260b60`, `R_HTL_ALT_BAR` `0xB6`).
pub const WATER_11_HOTEL_BAR: IndoorWaterRoomSpec = IndoorWaterRoomSpec {
    room_id: ROOM_HTL_ALT_BAR,
    areas: &WATER_11_AREAS,
    texture_rel_path: "pic/effect/bar00.tbn2",
    light_base_rgb: [16.0, 16.0, 16.0],
    amb_base_rgb: [64.0, 64.0, 64.0],
    ambient_off_rgba: [19.0, 19.0, 19.0, 255.0],
    specular_rgba: [255.0, 255.0, 255.0, 64.0],
    cos_beta_min: INDOOR_WATER_COS_BETA_MIN,
    amb_alpha: 32.0,
    light_alpha: 128.0,
    uv_scale_st: [2.5, 2.5],
    uv_degree: 40.0,
    uv_center: 0.0,
    uv_base_move: 8.0,
    cull_min_y_mm: None,
    stretch_uv_01: false,
    unconditional_specular: false,
};

/// Complete room spec for `HH_Class_Water_12` (`0x00262050`, `R_HTL_ALT_BAR_KITCHEN` `0xB7`).
pub const WATER_12_HOTEL_KITCHEN: IndoorWaterRoomSpec = IndoorWaterRoomSpec {
    room_id: ROOM_HTL_ALT_BAR_KITCHEN,
    areas: &WATER_12_AREAS,
    texture_rel_path: "pic/effect/kitchen00.tbn2",
    light_base_rgb: [16.0, 16.0, 16.0],
    amb_base_rgb: [64.0, 64.0, 64.0],
    ambient_off_rgba: [19.0, 19.0, 19.0, 255.0],
    specular_rgba: [255.0, 255.0, 255.0, 64.0],
    cos_beta_min: INDOOR_WATER_COS_BETA_MIN,
    amb_alpha: 32.0,
    light_alpha: 128.0,
    uv_scale_st: [2.5, 2.5],
    uv_degree: 40.0,
    uv_center: 0.0,
    uv_base_move: 8.0,
    cull_min_y_mm: None,
    stretch_uv_01: false,
    unconditional_specular: false,
};

/// Complete room spec for `HH_Class_Water_13` (`0x00263510`, `R_HTL_ALT_EMPLOYEE_STAIRS` `0xAB`, `0x370910[35]`).
pub const WATER_13_HOTEL_STAIRS: IndoorWaterRoomSpec = IndoorWaterRoomSpec {
    room_id: ROOM_HTL_ALT_EMPLOYEE_STAIRS,
    areas: &WATER_13_AREAS,
    texture_rel_path: "pic/effect/hbstair00.tbn2",
    light_base_rgb: [16.0, 16.0, 16.0],
    amb_base_rgb: [64.0, 64.0, 64.0],
    ambient_off_rgba: [19.0, 19.0, 19.0, 255.0],
    specular_rgba: [255.0, 255.0, 255.0, 64.0],
    cos_beta_min: INDOOR_WATER_COS_BETA_MIN,
    amb_alpha: 32.0,
    light_alpha: 128.0,
    uv_scale_st: [2.5, 2.5],
    uv_degree: 40.0,
    uv_center: 0.0,
    uv_base_move: 8.0,
    cull_min_y_mm: None,
    stretch_uv_01: false,
    unconditional_specular: false,
};

/// Complete room spec for `HH_Class_Water_14` (`0x00264760`, `R_HTL_ALT_ELEVATOR` `0xB8`, `0x370910[36]`).
pub const WATER_14_HOTEL_ELEVATOR: IndoorWaterRoomSpec = IndoorWaterRoomSpec {
    room_id: ROOM_HTL_ALT_ELEVATOR,
    areas: &WATER_14_AREAS,
    texture_rel_path: "pic/effect/passba00.tbn2",
    light_base_rgb: [16.0, 16.0, 16.0],
    amb_base_rgb: [64.0, 64.0, 64.0],
    ambient_off_rgba: [19.0, 19.0, 19.0, 255.0],
    specular_rgba: [255.0, 255.0, 255.0, 64.0],
    cos_beta_min: INDOOR_WATER_COS_BETA_MIN,
    amb_alpha: 128.0,
    light_alpha: 128.0,
    uv_scale_st: [2.5, 2.5],
    uv_degree: 40.0,
    uv_center: 0.0,
    uv_base_move: 8.0,
    cull_min_y_mm: None,
    stretch_uv_01: false,
    unconditional_specular: false,
};

/// Complete room spec for `HH_Class_Water_15` (`0x00265b00`, `R_HTL_ALT_EMPLOYEE_HALL_BF` `0xB9`).
pub const WATER_15_HOTEL_HALL_BF: IndoorWaterRoomSpec = IndoorWaterRoomSpec {
    room_id: ROOM_HTL_ALT_EMPLOYEE_HALL_BF,
    areas: &WATER_15_AREAS,
    texture_rel_path: "pic/effect/passbb00.tbn2",
    light_base_rgb: [16.0, 16.0, 16.0],
    amb_base_rgb: [64.0, 64.0, 64.0],
    ambient_off_rgba: [19.0, 19.0, 19.0, 255.0],
    specular_rgba: [255.0, 255.0, 255.0, 64.0],
    cos_beta_min: INDOOR_WATER_COS_BETA_MIN,
    amb_alpha: 32.0,
    light_alpha: 128.0,
    uv_scale_st: [2.5, 2.5],
    uv_degree: 40.0,
    uv_center: 0.0,
    uv_base_move: 8.0,
    cull_min_y_mm: None,
    stretch_uv_01: false,
    unconditional_specular: false,
};
