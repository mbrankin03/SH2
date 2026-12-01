//! Flooded Lakeview Hotel Basement (`HH_Class_Water_10..15`), SH2:EE `WaterEnhancement.cpp`
//! room profiles, `HotelWater.cpp` flashlight-off overrides, and depth-buffer shoreline math (`SH2-104`).
//!
//! All `_Area_Info_List` geometries, lighting multipliers, and specular/spotlight equations are
//! ported 1:1 from `SLUS_202.28`:
//! - `Effect2/hh_class_water_10.c` (`0x0025efb0..0x0025fa00`, `_Area_Info_List` `0x0036f510`)
//! - `Effect2/hh_class_water_11.c` (`0x00260080..0x00260b60`, `_Area_Info_List` `0x0036f6a0`)
//! - `Effect2/hh_class_water_12.c` (`0x00261540..0x00262050`, `_Area_Info_List` `0x0036f860`)
//! - `Effect2/hh_class_water_13.c` (`0x00262a30..0x00263510`, `_Area_Info_List` `0x0036fa20`)
//! - `Effect2/hh_class_water_14.c` (`0x00263c80..0x00264760`, `_Area_Info_List` `0x0036fbf0`)
//! - `Effect2/hh_class_water_15.c` (`0x00265020..0x00265b00`, `_Area_Info_List` `0x0036fe10`)
//! - `Effect2/hh_class_wrapper.c` `HH_ClassWrapper_SpotLight_ColorRatio_Calculator` (`0x00269840`)

pub mod profiles;

pub use profiles::*;

use glam::Vec3;

/// `SLUS_202.28` `hh_class_water_11..15.c` `cos_beta_min$66` (`0x0036f730`, `0x0036f8f0`,
/// `0x0036fab0`, `0x0036fc80`, `0x003700d8`): cosine cutoff `cos(7.5 deg) ≈ 0.991444` for indoor
/// water ripple specular highlight.
pub const INDOOR_WATER_COS_BETA_MIN: f32 = 0.991_444;

/// Single rectangular water grid area from `SLUS_202.28` `_Area_Info_List` (`0x90`-byte entry).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct IndoorWaterAreaRect {
    /// World-space minimum corner `(x, y, z)` in PS2 mm (`_Area_Info_List + 0x00`).
    pub origin_mm: [f32; 3],
    /// World-space horizontal extent `(size_x, size_z)` in PS2 mm (`_Area_Info_List + 0x10/+0x18`).
    pub size_xz_mm: [f32; 2],
    /// Grid cell spacing in PS2 mm (`_Area_Info_List + 0x1C`: `100.0` for Hotel, `200.0` for Final Boss).
    pub pitch_mm: f32,
    /// Grid vertex count along X (`_Area_Info_List + 0x20`).
    pub nx: u32,
    /// Grid vertex count along Z (`_Area_Info_List + 0x24`).
    pub nz: u32,
}

/// Complete PS2 `SLUS_202.28` indoor water room specification (`HH_Class_Water_10..15`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct IndoorWaterRoomSpec {
    /// Room ID (`Patches/Patches.h`).
    pub room_id: u32,
    /// One or more rectangular water sub-grids (`_Area_Info_List`).
    pub areas: &'static [IndoorWaterAreaRect],
    /// `Light_Base` RGB multiplier in PS2 `0..255` units (`[16.0, 16.0, 16.0]`).
    pub light_base_rgb: [f32; 3],
    /// `Amb_Base` RGB multiplier in PS2 `0..255` units (`[64.0, 64.0, 64.0]`).
    pub amb_base_rgb: [f32; 3],
    /// `Ambient_Color2` flashlight-off fallback RGBA (`[19.0, 19.0, 19.0, 255.0]`).
    pub ambient_off_rgba: [f32; 4],
    /// `SpecularRgba` ripple specular tint (`[255.0, 255.0, 255.0, 64.0]`).
    pub specular_rgba: [f32; 4],
    /// `amb_alpha` (`32.0` default; `128.0` for Employee Stairs `Water_14` `0x0036fcf0`).
    pub amb_alpha: f32,
    /// `light_alpha` (`128.0`).
    pub light_alpha: f32,
    /// `(sx, ty)` UV tile scale denominators (`2.5` for Hotel `Water_11..15`, `7.0` for Final Boss `Water_10`).
    pub uv_scale_st: [f32; 2],
    /// `degree` UV scroll angular speed in deg/s (`40.0` for Hotel, `10.0` for Final Boss).
    pub uv_degree: f32,
    /// UV scroll center offset in texels over `512.0` (`128.0` for `Water_10` `0x0025fa00:377`,
    /// `0.0` for `Water_11..15` `_center_171` at `0x00260b60:446`).
    pub uv_center: f32,
    /// `base_move` UV scroll amplitude in texels over `512.0` (`8.0` for Hotel, `128.0` for Final Boss).
    pub uv_base_move: f32,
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

/// `SLUS_202.28` `Effect2/hh_class_water_13.c` `_Area_Info_List` (`0x0036fa20`) — Hotel Alt Elevator (`0xB8`).
pub const WATER_13_AREAS: [IndoorWaterAreaRect; 1] = [IndoorWaterAreaRect {
    origin_mm: [-101_200.0, -320.0, -20_600.0],
    size_xz_mm: [2_900.0, 1_300.0],
    pitch_mm: 100.0,
    nx: 29,
    nz: 13,
}];

/// `SLUS_202.28` `Effect2/hh_class_water_14.c` `_Area_Info_List` (`0x0036fbf0`) — Hotel Alt Employee Stairs (`0xAB`).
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
pub const WATER_10_FINAL_BOSS: IndoorWaterRoomSpec = IndoorWaterRoomSpec {
    room_id: ROOM_FINAL_BOSS_RM,
    areas: &WATER_10_AREAS,
    light_base_rgb: [16.0, 16.0, 16.0],
    amb_base_rgb: [64.0, 64.0, 64.0],
    ambient_off_rgba: [19.0, 19.0, 19.0, 255.0],
    specular_rgba: [255.0, 255.0, 255.0, 64.0],
    amb_alpha: 32.0,
    light_alpha: 128.0,
    uv_scale_st: [7.0, 7.0],
    uv_degree: 10.0,
    uv_center: 128.0,
    uv_base_move: 128.0,
};

/// Complete room spec for `HH_Class_Water_11` (`0x00260b60`, `R_HTL_ALT_BAR` `0xB6`).
pub const WATER_11_HOTEL_BAR: IndoorWaterRoomSpec = IndoorWaterRoomSpec {
    room_id: ROOM_HTL_ALT_BAR,
    areas: &WATER_11_AREAS,
    light_base_rgb: [16.0, 16.0, 16.0],
    amb_base_rgb: [64.0, 64.0, 64.0],
    ambient_off_rgba: [19.0, 19.0, 19.0, 255.0],
    specular_rgba: [255.0, 255.0, 255.0, 64.0],
    amb_alpha: 32.0,
    light_alpha: 128.0,
    uv_scale_st: [2.5, 2.5],
    uv_degree: 40.0,
    uv_center: 0.0,
    uv_base_move: 8.0,
};

/// Complete room spec for `HH_Class_Water_12` (`0x00262050`, `R_HTL_ALT_BAR_KITCHEN` `0xB7`).
pub const WATER_12_HOTEL_KITCHEN: IndoorWaterRoomSpec = IndoorWaterRoomSpec {
    room_id: ROOM_HTL_ALT_BAR_KITCHEN,
    areas: &WATER_12_AREAS,
    light_base_rgb: [16.0, 16.0, 16.0],
    amb_base_rgb: [64.0, 64.0, 64.0],
    ambient_off_rgba: [19.0, 19.0, 19.0, 255.0],
    specular_rgba: [255.0, 255.0, 255.0, 64.0],
    amb_alpha: 32.0,
    light_alpha: 128.0,
    uv_scale_st: [2.5, 2.5],
    uv_degree: 40.0,
    uv_center: 0.0,
    uv_base_move: 8.0,
};

/// Complete room spec for `HH_Class_Water_13` (`0x00263510`, `R_HTL_ALT_ELEVATOR` `0xB8`).
pub const WATER_13_HOTEL_ELEVATOR: IndoorWaterRoomSpec = IndoorWaterRoomSpec {
    room_id: ROOM_HTL_ALT_ELEVATOR,
    areas: &WATER_13_AREAS,
    light_base_rgb: [16.0, 16.0, 16.0],
    amb_base_rgb: [64.0, 64.0, 64.0],
    ambient_off_rgba: [19.0, 19.0, 19.0, 255.0],
    specular_rgba: [255.0, 255.0, 255.0, 64.0],
    amb_alpha: 32.0,
    light_alpha: 128.0,
    uv_scale_st: [2.5, 2.5],
    uv_degree: 40.0,
    uv_center: 0.0,
    uv_base_move: 8.0,
};

/// Complete room spec for `HH_Class_Water_14` (`0x00264760`, `R_HTL_ALT_EMPLOYEE_STAIRS` `0xAB`).
pub const WATER_14_HOTEL_STAIRS: IndoorWaterRoomSpec = IndoorWaterRoomSpec {
    room_id: ROOM_HTL_ALT_EMPLOYEE_STAIRS,
    areas: &WATER_14_AREAS,
    light_base_rgb: [16.0, 16.0, 16.0],
    amb_base_rgb: [64.0, 64.0, 64.0],
    ambient_off_rgba: [19.0, 19.0, 19.0, 255.0],
    specular_rgba: [255.0, 255.0, 255.0, 64.0],
    amb_alpha: 128.0,
    light_alpha: 128.0,
    uv_scale_st: [2.5, 2.5],
    uv_degree: 40.0,
    uv_center: 0.0,
    uv_base_move: 8.0,
};

/// Complete room spec for `HH_Class_Water_15` (`0x00265b00`, `R_HTL_ALT_EMPLOYEE_HALL_BF` `0xB9`).
pub const WATER_15_HOTEL_HALL_BF: IndoorWaterRoomSpec = IndoorWaterRoomSpec {
    room_id: ROOM_HTL_ALT_EMPLOYEE_HALL_BF,
    areas: &WATER_15_AREAS,
    light_base_rgb: [16.0, 16.0, 16.0],
    amb_base_rgb: [64.0, 64.0, 64.0],
    ambient_off_rgba: [19.0, 19.0, 19.0, 255.0],
    specular_rgba: [255.0, 255.0, 255.0, 64.0],
    amb_alpha: 32.0,
    light_alpha: 128.0,
    uv_scale_st: [2.5, 2.5],
    uv_degree: 40.0,
    uv_center: 0.0,
    uv_base_move: 8.0,
};

/// Looks up the exact PS2 `HH_Class_Water_10..15` room specification for `room_id`.
#[must_use]
pub const fn indoor_water_spec_for_room(room_id: u32) -> Option<&'static IndoorWaterRoomSpec> {
    match room_id {
        ROOM_FINAL_BOSS_RM => Some(&WATER_10_FINAL_BOSS),
        ROOM_HTL_ALT_BAR => Some(&WATER_11_HOTEL_BAR),
        ROOM_HTL_ALT_BAR_KITCHEN => Some(&WATER_12_HOTEL_KITCHEN),
        ROOM_HTL_ALT_ELEVATOR => Some(&WATER_13_HOTEL_ELEVATOR),
        ROOM_HTL_ALT_EMPLOYEE_STAIRS => Some(&WATER_14_HOTEL_STAIRS),
        ROOM_HTL_ALT_EMPLOYEE_HALL_BF => Some(&WATER_15_HOTEL_HALL_BF),
        _ => None,
    }
}

/// Evaluates `SLUS_202.28` `hh_class_water_11..15.c` `Specular_Calculator` (`0x00260080`,
/// `0x00261540`, `0x00262a30`, `0x00263c80`, `0x00265020`).
#[must_use]
pub fn indoor_water_specular(view_dir: Vec3, light_dir: Vec3, normal: Vec3) -> f32 {
    let n_dot_l = light_dir.dot(normal).abs();
    let reflected = (normal * (2.0 * n_dot_l) - light_dir).normalize_or_zero();
    let cos_v = reflected.dot(view_dir).abs();
    if cos_v < INDOOR_WATER_COS_BETA_MIN {
        0.0
    } else {
        (1.0 - (1.0 - cos_v) / (1.0 - INDOOR_WATER_COS_BETA_MIN)).clamp(0.0, 1.0)
    }
}

/// Evaluates `SLUS_202.28` `Effect2/hh_class_wrapper.c` `HH_ClassWrapper_SpotLight_ColorRatio_Calculator`
/// (`0x00269840`, lines 536–547):
/// `if dist <= spot_range_mm && cone_cos > outer_cos`:
/// `(1.0 - dist / spot_range_mm) * ((cone_cos - outer_cos) / (1.0 - outer_cos))`.
#[must_use]
pub fn indoor_water_spotlight_ratio(
    outer_cos: f32,
    spot_range_mm: f32,
    spot_pos: Vec3,
    spot_dir: Vec3,
    vert_pos: Vec3,
) -> f32 {
    if spot_range_mm <= 0.0 {
        return 0.0;
    }
    let delta = vert_pos - spot_pos;
    let dist = delta.length();
    if dist <= spot_range_mm && dist > 1e-4 {
        let dir = delta / dist;
        let cone_cos = dir.dot(spot_dir.normalize_or_zero());
        if cone_cos > outer_cos {
            let denom = (1.0 - outer_cos).max(1e-4);
            return ((1.0 - dist / spot_range_mm) * ((cone_cos - outer_cos) / denom))
                .clamp(0.0, 1.0);
        }
    }
    0.0
}

/// Evaluates the native depth-buffer shoreline alpha fade factor (`SH2-104`):
/// `smoothstep(0.0, shoreline_depth_mm, scene_linear_z - water_linear_z)`.
#[must_use]
pub fn shoreline_alpha_factor(
    scene_linear_z: f32,
    water_linear_z: f32,
    shoreline_depth_mm: f32,
) -> f32 {
    if shoreline_depth_mm <= 0.0 {
        return 1.0;
    }
    let depth_diff = scene_linear_z - water_linear_z;
    let t = (depth_diff / shoreline_depth_mm).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

#[cfg(test)]
mod tests;
