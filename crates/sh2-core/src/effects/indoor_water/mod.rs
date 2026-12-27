//! Flooded Lakeview Hotel Basement (`HH_Class_Water_10..15`), Historical Society (`HH_Class_Water_01`),
//! and Labyrinth (`HH_Class_Water_03, 04, 06, 07, 08, 09`) indoor water specifications, SH2:EE
//! `WaterEnhancement.cpp` room profiles, `HotelWater.cpp` flashlight-off overrides, and depth-buffer
//! shoreline math (`SH2-104`, `SH2-394`).
//!
//! All `_Area_Info_List` geometries, lighting multipliers, specular cutoffs, texture slots, and
//! spotlight equations are ported 1:1 from `SLUS_202.28`:
//! - `Effect2/hh_class_water_01.c` (`0x0025d470`, `_Area_Info_List` `0x0036ee80`, room `0x63`)
//! - `Effect2/hh_class_water_03..09.c` (`0x00276640..0x0027ca60`, rooms `0x7A/7C/7E/80/82/85`)
//! - `Effect2/hh_class_water_10..15.c` (`0x0025fa00..0x00265b00`, rooms `0xBB/B6/B7/AB/B8/B9`)
//! - `Effect2/hh_class_wrapper.c` `HH_ClassWrapper_SpotLight_ColorRatio_Calculator` (`0x00269840`)

pub mod hotel_specs;
pub mod labyrinth_specs;
pub mod profiles;

pub use hotel_specs::*;
pub use labyrinth_specs::*;
pub use profiles::*;

use glam::Vec3;

/// `SLUS_202.28` `hh_class_water_08/09/11..15.c` `cos_beta_min` (`0x003756d8`, `0x00375a38`,
/// `0x0036f730`, `0x0036f8f0`, `0x0036fab0`, `0x0036fc80`, `0x003700d8`): cosine cutoff
/// `cos(7.5 deg) ≈ 0.991444` for indoor water ripple specular highlight.
pub const INDOOR_WATER_COS_BETA_MIN: f32 = 0.991_444;

/// Single rectangular water grid area from `SLUS_202.28` `_Area_Info_List` (`0x90`-byte entry).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct IndoorWaterAreaRect {
    /// World-space minimum corner `(x, y, z)` in PS2 mm (`_Area_Info_List + 0x00`).
    pub origin_mm: [f32; 3],
    /// World-space horizontal extent `(size_x, size_z)` in PS2 mm (`_Area_Info_List + 0x10/+0x18`).
    pub size_xz_mm: [f32; 2],
    /// Grid cell spacing in PS2 mm (`_Area_Info_List + 0x1C`: `100.0` for Hotel, `200.0` for Labyrinth/Society/Boss).
    pub pitch_mm: f32,
    /// Grid vertex count along X (`_Area_Info_List + 0x20`).
    pub nx: u32,
    /// Grid vertex count along Z (`_Area_Info_List + 0x24`).
    pub nz: u32,
}

/// Complete PS2 `SLUS_202.28` indoor water room specification (`HH_Class_Water_01, 03..09, 10..15`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct IndoorWaterRoomSpec {
    /// Room ID (`SLUS_202.28` `0x00370910`, `Patches/Patches.h`).
    pub room_id: u32,
    /// One or more rectangular water sub-grids (`_Area_Info_List`).
    pub areas: &'static [IndoorWaterAreaRect],
    /// Retail `.tbn2` texture path relative to `data/` (`_TextureInfomeation_Table` `0x00371420`).
    pub texture_rel_path: &'static str,
    /// `Light_Base` RGB multiplier in PS2 `0..255` units (`16.0` Hotel, `20.0` Labyrinth, `30.0` Society).
    pub light_base_rgb: [f32; 3],
    /// `Amb_Base` RGB multiplier in PS2 `0..255` units (`[64.0, 64.0, 64.0]`).
    pub amb_base_rgb: [f32; 3],
    /// `Ambient_Color2` flashlight-off fallback RGBA (`[19.0, 19.0, 19.0, 255.0]`).
    pub ambient_off_rgba: [f32; 4],
    /// `SpecularRgba` ripple specular tint (`0..255` units).
    pub specular_rgba: [f32; 4],
    /// `Specular_Calculator` cosine cutoff (`cos_beta_min`: `0.991444`, `0.965925`, `0.939692`, or `0.906307`).
    pub cos_beta_min: f32,
    /// `amb_alpha` (`32.0` Hotel default, `128.0` Hotel Elevator `Water_14`, `40.0` Labyrinth, `60.0` Society).
    pub amb_alpha: f32,
    /// `light_alpha` (`128.0` Hotel, `80.0` Labyrinth, `120.0` Society).
    pub light_alpha: f32,
    /// `(sx, ty)` UV tile scale denominators (`2.5` indoor rooms, `7.0` Final Boss `Water_10`).
    pub uv_scale_st: [f32; 2],
    /// `degree` UV scroll angular speed in deg/s (`40.0` indoor rooms, `10.0` Final Boss).
    pub uv_degree: f32,
    /// UV scroll center offset in texels over `512.0` (`128.0` for `Water_10`, `0.0` for `Water_01..09, 11..15`).
    pub uv_center: f32,
    /// `base_move` UV scroll amplitude in texels over `512.0` (`8.0` Hotel/Labyrinth, `24.0` Society, `128.0` Boss).
    pub uv_base_move: f32,
    /// Optional PS2 Y-down player height cull threshold (`Some(-6000.0)` for `HH_Class_Water_10` `0x0025fa00:390`).
    pub cull_min_y_mm: Option<f32>,
    /// When `true`, map mesh UVs across `[0.0..=1.0] x [0.0..=1.0]` (`hh_class_water_30.c`
    /// `Object_Draw` `0x00266f30:199-204`), rather than tiling per cell pitch (`Water_01..15`).
    pub stretch_uv_01: bool,
    /// When `true`, evaluate `SpecularRGBA_Calculator` (`0x00266ef0`) unconditionally even when
    /// `wave_height_mm == 0.0`, and in strict Vanilla PS2 (`ClassicPs2`) use `ambient_rgba`
    /// (`amb_base_rgb * ambient_rgb`, `a = 64.0`) at `spot_ratio == 0.0` per `hh_class_water_30.c`
    /// (`0x00266f30:205-207, 278-286`).
    pub unconditional_specular: bool,
}

impl IndoorWaterRoomSpec {
    /// Returns `true` if the water plane is visible for the given player Y position (PS2 Y-down mm).
    #[inline]
    #[must_use]
    pub fn is_visible_for_player_y(&self, player_y_mm: f32) -> bool {
        self.cull_min_y_mm.is_none_or(|min_y| player_y_mm >= min_y)
    }
}

/// Looks up the exact PS2 `HH_Class_Water_01, 03..09, 10..15, 30` room specification for `room_id`.
#[must_use]
pub const fn indoor_water_spec_for_room(room_id: u32) -> Option<&'static IndoorWaterRoomSpec> {
    match room_id {
        ROOM_APT_W_STAIRCASE_N => Some(&WATER_30_APART_STAIRWELL),
        ROOM_STRANGE_AREA_2_B => Some(&WATER_01_STRANGE_AREA_2B),
        ROOM_LAB_BOTTOM_E => Some(&WATER_03_LAB_BOTTOM_E),
        ROOM_LAB_BOTTOM_I => Some(&WATER_04_LAB_BOTTOM_I),
        ROOM_LAB_BOTTOM_H => Some(&WATER_06_LAB_BOTTOM_H),
        ROOM_LAB_BOTTOM_G => Some(&WATER_07_LAB_BOTTOM_G),
        ROOM_LAB_BOTTOM_F => Some(&WATER_08_LAB_BOTTOM_F),
        ROOM_LAB_BOTTOM_C => Some(&WATER_09_LAB_BOTTOM_C),
        ROOM_FINAL_BOSS_RM => Some(&WATER_10_FINAL_BOSS),
        ROOM_HTL_ALT_BAR => Some(&WATER_11_HOTEL_BAR),
        ROOM_HTL_ALT_BAR_KITCHEN => Some(&WATER_12_HOTEL_KITCHEN),
        ROOM_HTL_ALT_EMPLOYEE_STAIRS => Some(&WATER_13_HOTEL_STAIRS),
        ROOM_HTL_ALT_ELEVATOR => Some(&WATER_14_HOTEL_ELEVATOR),
        ROOM_HTL_ALT_EMPLOYEE_HALL_BF => Some(&WATER_15_HOTEL_HALL_BF),
        _ => None,
    }
}

/// Evaluates `SLUS_202.28` `hh_class_water_*.c` `Specular_Calculator` with a custom `cos_beta_min`.
#[must_use]
fn indoor_water_specular_with_cutoff(
    view_dir: Vec3,
    light_dir: Vec3,
    normal: Vec3,
    cos_beta_min: f32,
) -> f32 {
    let n_dot_l = light_dir.dot(normal).abs();
    let reflected = (normal * (2.0 * n_dot_l) - light_dir).normalize_or_zero();
    let cos_v = reflected.dot(view_dir).abs();
    if cos_v < cos_beta_min {
        0.0
    } else {
        (1.0 - (1.0 - cos_v) / (1.0 - cos_beta_min).max(1e-6)).clamp(0.0, 1.0)
    }
}

/// Evaluates `SLUS_202.28` `hh_class_water_11..15.c` `Specular_Calculator` (`0x00260080`,
/// `0x00261540`, `0x00262a30`, `0x00263c80`, `0x00265020`) using [`INDOOR_WATER_COS_BETA_MIN`].
#[must_use]
pub fn indoor_water_specular(view_dir: Vec3, light_dir: Vec3, normal: Vec3) -> f32 {
    indoor_water_specular_with_cutoff(view_dir, light_dir, normal, INDOOR_WATER_COS_BETA_MIN)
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
