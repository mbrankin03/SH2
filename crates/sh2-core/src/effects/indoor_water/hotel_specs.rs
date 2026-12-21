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
    ROOM_FINAL_BOSS_RM, ROOM_HTL_ALT_BAR, ROOM_HTL_ALT_BAR_KITCHEN, ROOM_HTL_ALT_ELEVATOR,
    ROOM_HTL_ALT_EMPLOYEE_HALL_BF, ROOM_HTL_ALT_EMPLOYEE_STAIRS,
};
use super::{IndoorWaterAreaRect, IndoorWaterRoomSpec, INDOOR_WATER_COS_BETA_MIN};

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
};
