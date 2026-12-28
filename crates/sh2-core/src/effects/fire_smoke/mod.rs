//! Angela's Blazing Staircase Fire & Rising Smoke (`SH2-100`).
//!
//! Ported 1:1 from:
//! - `Event/stage/stg_hotel_fire.c` (`SLPM_123.45` `EvProgAngelaInFire` `0x0022a960`)
//! - `Effect2/hh_class_fire_phenomenon_00.c` (`SLUS_202.28` `0x00280c00..0x00280c80`)
//! - `Effect2/hh_class_flame_00..03.c` (`SLUS_202.28` `0x00280ff0..0x00293a30`)
//! - `Effect/ef_smoke.c` (`SLUS_202.28` `0x0022d700..0x0022e5b0`)

use glam::Vec3;
use std::f32::consts::PI;

use super::FxRng;

mod hotel_tables;
mod sim;

pub use hotel_tables::*;
pub use sim::*;

/// PS2 30 Hz effect step (`0.033333335f32`, `hh_class_flame_00.c` `0x002813b0`).
pub const PS2_EFFECT_DT_SEC: f32 = 1.0 / 30.0;

/// Upward buoyancy acceleration scale in PS2 Y-down mm/s^2 (`-2450.0`, `hh_class_flame_00.c` `0x00281110`).
pub const FLAME_GRAVITY_ACCEL_MM_S2: f32 = -2450.0;

/// 4x4 sub-atlas UV rects (`[u_min, v_min, u_max, v_max]`) from `_square_stq_list` (`0x00377a50`)
/// for `fire00.tbn2`, `fire01.tbn2`, `flame003.tbn2`, `flame032.tbn2` (`512x512`).
pub const FLAME_UV_QUADRANTS: [[f32; 4]; 4] = [
    [0.0, 0.0, 0.24804688, 0.24804688],
    [0.0, 0.25, 0.24804688, 0.49804688],
    [0.0, 0.5, 0.24804688, 0.748_046_9],
    [0.0, 0.75, 0.24804688, 0.998_046_9],
];

/// Parameter row from `_flame_init_parm_table` (`0x60` bytes per entry, `SLUS_202.28` `0x00377b50`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FlameInitParams {
    pub particle_count: u32,
    pub axis_flags: [u32; 3],
    pub spread_init: f32,
    pub spread_delta: f32,
    pub buoyancy_scale: f32,
    pub alpha_peak: f32,
    pub base_scale: f32,
    pub life_base: f32,
    pub life_center_bonus: f32,
    pub vel_span: [i32; 3],
    pub pos_span: [i32; 3],
    pub base_rgba: [f32; 4],
}

/// Exact 8-entry `_flame_init_parm_table` (`SLUS_202.28` `0x00377b50`, shared by `flame_00`, `flame_01`, `flame_03`).
pub const FLAME_00_PARM_TABLE: [FlameInitParams; 8] = [
    FlameInitParams {
        particle_count: 80,
        axis_flags: [0, 0, 1],
        spread_init: 1.0,
        spread_delta: -0.03,
        buoyancy_scale: 0.18,
        alpha_peak: 80.0,
        base_scale: 190.0,
        life_base: 0.4,
        life_center_bonus: 1.8,
        vel_span: [700, 100, 700],
        pos_span: [10, 250, 500],
        base_rgba: [255.0, 255.0, 255.0, 0.0],
    },
    FlameInitParams {
        particle_count: 100,
        axis_flags: [0, 0, 1],
        spread_init: 1.0,
        spread_delta: -0.035,
        buoyancy_scale: 0.30,
        alpha_peak: 90.0,
        base_scale: 210.0,
        life_base: 0.4,
        life_center_bonus: 1.8,
        vel_span: [100, 100, 700],
        pos_span: [10, 350, 700],
        base_rgba: [255.0, 255.0, 255.0, 0.0],
    },
    FlameInitParams {
        particle_count: 80,
        axis_flags: [1, 0, 0],
        spread_init: 1.0,
        spread_delta: -0.03,
        buoyancy_scale: 0.18,
        alpha_peak: 80.0,
        base_scale: 190.0,
        life_base: 0.4,
        life_center_bonus: 1.8,
        vel_span: [700, 100, 700],
        pos_span: [500, 250, 10],
        base_rgba: [255.0, 255.0, 255.0, 0.0],
    },
    FlameInitParams {
        particle_count: 80,
        axis_flags: [0, 1, 0],
        spread_init: 1.0,
        spread_delta: -0.03,
        buoyancy_scale: 0.20,
        alpha_peak: 100.0,
        base_scale: 170.0,
        life_base: 0.4,
        life_center_bonus: 1.8,
        vel_span: [700, 100, 700],
        pos_span: [10, 600, 100],
        base_rgba: [255.0, 255.0, 255.0, 0.0],
    },
    FlameInitParams {
        particle_count: 100,
        axis_flags: [0, 1, 0],
        spread_init: 1.0,
        spread_delta: -0.03,
        buoyancy_scale: 0.20,
        alpha_peak: 80.0,
        base_scale: 180.0,
        life_base: 0.4,
        life_center_bonus: 2.0,
        vel_span: [700, 100, 700],
        pos_span: [10, 700, 100],
        base_rgba: [255.0, 255.0, 255.0, 0.0],
    },
    FlameInitParams {
        particle_count: 100,
        axis_flags: [0, 1, 0],
        spread_init: 1.0,
        spread_delta: -0.03,
        buoyancy_scale: 0.25,
        alpha_peak: 90.0,
        base_scale: 190.0,
        life_base: 0.4,
        life_center_bonus: 2.0,
        vel_span: [100, 100, 700],
        pos_span: [10, 600, 200],
        base_rgba: [255.0, 255.0, 255.0, 0.0],
    },
    FlameInitParams {
        particle_count: 70,
        axis_flags: [0, 0, 0],
        spread_init: 1.0,
        spread_delta: -0.03,
        buoyancy_scale: 0.15,
        alpha_peak: 128.0,
        base_scale: 120.0,
        life_base: 0.4,
        life_center_bonus: 1.8,
        vel_span: [700, 100, 700],
        pos_span: [150, 200, 150],
        base_rgba: [255.0, 255.0, 255.0, 0.0],
    },
    FlameInitParams {
        particle_count: 100,
        axis_flags: [0, 0, 0],
        spread_init: 1.0,
        spread_delta: -0.03,
        buoyancy_scale: 0.30,
        alpha_peak: 100.0,
        base_scale: 200.0,
        life_base: 0.4,
        life_center_bonus: 1.8,
        vel_span: [900, 300, 900],
        pos_span: [400, 300, 400],
        base_rgba: [255.0, 255.0, 255.0, 0.0],
    },
];

/// Exact 19-tile `_square_stq_list` UV rects (`[u0, v0, u1, v1]`) for `HH_Class_Smoke_00`
/// (`SLUS_202.28` `0x00379790`, `0x003792d0..0x00379750`; identical in retail PC `sh2pc.exe`
/// `0x00895978`) targeting `playable0.tbn2`.
/// Entries `4..8` flip V and `8..12` flip U+V to break visual repetition.
pub const SMOKE_00_UV_RECTS: [[f32; 4]; 19] = [
    [0.5, 0.5, 0.748_046_9, 0.748_046_9],
    [0.5, 0.75, 0.748_046_9, 0.998_046_9],
    [0.75, 0.5, 0.998_046_9, 0.748_046_9],
    [0.75, 0.75, 0.998_046_9, 0.998_046_9],
    [0.5, 0.748_046_9, 0.748_046_9, 0.5],
    [0.5, 0.998_046_9, 0.748_046_9, 0.75],
    [0.75, 0.748_046_9, 0.998_046_9, 0.5],
    [0.75, 0.998_046_9, 0.998_046_9, 0.75],
    [0.748_046_9, 0.748_046_9, 0.5, 0.5],
    [0.748_046_9, 0.998_046_9, 0.5, 0.75],
    [0.998_046_9, 0.748_046_9, 0.75, 0.5],
    [0.998_046_9, 0.998_046_9, 0.75, 0.75],
    [0.5, 0.5, 0.748_046_9, 0.748_046_9],
    [0.5, 0.75, 0.748_046_9, 0.998_046_9],
    [0.75, 0.5, 0.998_046_9, 0.748_046_9],
    [0.75, 0.75, 0.998_046_9, 0.998_046_9],
    [0.25, 0.875, 0.373_046_9, 0.998_046_9],
    [0.375, 0.75, 0.498_046_9, 0.873_046_9],
    [0.375, 0.875, 0.498_046_9, 0.998_046_9],
];

/// Exact 4-entry `_flame_init_parm_table` for `HH_Class_Smoke_00` (`Effect2` class `0x2f` in
/// `SLUS_202.28` `0x00370854`, class `0x34` in retail PC `sh2pc.exe`).
///
/// Uses retail PC `sh2pc.exe` (`0x008959c8`, stride `0x5c`) values:
/// - counts `[12, 12, 8, 12]`
/// - `alpha_peak`: PC `[90, 95, 80, 80]` (prototype `SLUS_202.28` `0x003797e0` drift: `[50, 50, 40, 40]`)
/// - `base_rgba` RGB: PC `[25, 20, 30, 30]` (prototype `SLUS_202.28` `0x003797e0` drift: `[30, 30, 40, 40]`)
pub const SMOKE_00_PARM_TABLE: [FlameInitParams; 4] = [
    FlameInitParams {
        particle_count: 12,
        axis_flags: [0, 0, 1],
        spread_init: 1.0,
        spread_delta: -0.01,
        buoyancy_scale: 0.09,
        alpha_peak: 90.0,
        base_scale: 600.0,
        life_base: 1.5,
        life_center_bonus: 1.8,
        vel_span: [100, 100, 800],
        pos_span: [10, 250, 500],
        base_rgba: [25.0, 25.0, 25.0, 0.0],
    },
    FlameInitParams {
        particle_count: 12,
        axis_flags: [1, 0, 0],
        spread_init: 1.0,
        spread_delta: -0.01,
        buoyancy_scale: 0.09,
        alpha_peak: 95.0,
        base_scale: 600.0,
        life_base: 1.5,
        life_center_bonus: 1.8,
        vel_span: [800, 100, 100],
        pos_span: [500, 250, 10],
        base_rgba: [20.0, 20.0, 20.0, 0.0],
    },
    FlameInitParams {
        particle_count: 8,
        axis_flags: [0, 1, 0],
        spread_init: 1.0,
        spread_delta: -0.03,
        buoyancy_scale: 0.10,
        alpha_peak: 80.0,
        base_scale: 600.0,
        life_base: 0.4,
        life_center_bonus: 1.8,
        vel_span: [1000, 100, 1000],
        pos_span: [100, 150, 100],
        base_rgba: [30.0, 30.0, 30.0, 0.0],
    },
    FlameInitParams {
        particle_count: 12,
        axis_flags: [0, 1, 0],
        spread_init: 1.2,
        spread_delta: -0.005,
        buoyancy_scale: 0.05,
        alpha_peak: 80.0,
        base_scale: 900.0,
        life_base: 2.5,
        life_center_bonus: 1.5,
        vel_span: [500, 100, 500],
        pos_span: [100, 250, 100],
        base_rgba: [30.0, 30.0, 30.0, 0.0],
    },
];

/// Effect2 class IDs from `SLUS_202.28` Effect2 dispatch table (`0x00370564`, stride `0x10`,
/// entries `0x2b..=0x2f` at `0x00370814..=0x00370854`; `hh_class_flame_02.c` `0x0037b130` and
/// `hh_class_flame_03.c` `0x0037cd10` share identical rows with `FLAME_00_PARM_TABLE`).
///
/// Prototype vs. retail PC class numbering drift: retail PC `sh2pc.exe` `_post_info_normal`
/// stores `Flame00 = 0x2f`, `Smoke00 = 0x34`; `HOTEL_FIRE_POST_INFO_NORMAL` uses the prototype
/// `0x2b..=0x2f` IDs verified verbatim from `SLUS_202.28` `0x00376510`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u32)]
pub enum FlameClassKind {
    None = 0x00,
    Flame00 = 0x2b,
    Flame01 = 0x2c,
    Flame02 = 0x2d,
    Flame03 = 0x2e,
    /// `HH_Class_Smoke_00` (`SLUS_202.28` `0x00282d80`, table `0x003797e0`; retail PC `0x008959c8`).
    Smoke00 = 0x2f,
}

impl FlameClassKind {
    #[must_use]
    pub const fn from_raw(id: u32) -> Self {
        match id {
            0x2b => Self::Flame00,
            0x2c => Self::Flame01,
            0x2d => Self::Flame02,
            0x2e => Self::Flame03,
            0x2f => Self::Smoke00,
            _ => Self::None,
        }
    }
}
