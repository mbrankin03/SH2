//! Sensory awareness, `.cld` line-of-sight, and HP-scaled walk speed model for Silent Hill 2
//! enemies (1:1 PS2/PC parity).
//!
//! # Ground Truth & Binary References
//! - **`SLUS_202.28` (`docs/decomp/slus/Enemy/`):**
//!   - `enGetWorldCondition` (`0x00141ca0`): 4 world-lighting states (`1` Day, `2` NightOutdoorLightOn,
//!     `3` NightIndoorLightOn, `4` NightLightOff, plus `0` Lit override).
//!   - `enCheckHitEyes` (`0x00145540`) & `enCheckHitEyes2` (`0x00145770`): `.cld` wall LOS raycast
//!     (negative distance = clear LOS, positive distance = wall hit distance).
//!   - `enSCUCanSeePlayer` (`0x00163b80`), `enSCUGetFeelRange` (`0x001647f0`),
//!     `enSCUGetAttackRange` (`0x00164860`), `enSCUGetAttackAngle` (`0x001648e0`),
//!     `enSCUGetWalkSpeed` (`0x001646a0`), `enSCUGetCrawlSpeed` (`0x00164740`).
//!   - `enMKNCanSeePlayer` (`0x00156800`), `enMKNGetFeelRange` (`0x00157330`),
//!     `enMKNGetWalkSpeed` (`0x00157290`).
//!   - `enNSECanSeePlayer` (`0x00159400`, dual cones `1500mm @ 5°` + `900mm @ 30°`),
//!     `enNSEGetFeelRange` (`0x00159ba0`), `enNSEGetWalkSpeed` (`0x00159b00`).
//!   - `enTYUCanSeePlayer` (`0x001679c0`), `enTYUGetSpeed` (`0x00167bf0`).
//!   - `enREDCanSeePlayer` (`0x0015f530`), `enREDGetFeelRange` (`0x001600e0`),
//!     `enREDGetSpeed` (`0x0015ff60`), `enREDGetWalkSpeed` (`0x0015ffa0`).
//!   - `enONICanSeePlayer` (`0x0022b520`), `enONIGetFeelRange` (`0x0022be10`),
//!     `enONIGetSpeed` (`0x0022bc90`), `enONIGetWalkSpeed` (`0x0022bcd0`).
//!   - `enPAPGetWalkSpeed` (`0x0015cc70`), `enIKEGetMoveSpeed` (`0x00153280`),
//!     `enARMGetMoveSpeed` (`0x0023ab30`).
//! - **`sh_character_status.c`:** `shBattleListenHumanSound` (`0x00124b00`),
//!   `shBattleSeeHumanLight` (`0x00124b20`).

use crate::ai::creatures::{EnemySize, EnemySpecies};
use crate::collision::raycast::{
    intersect_segment_xz_t, should_skip_material_for_mode, EyeRayMode,
};
use crate::collision::CollisionWorld;
use glam::Vec3;
use serde::{Deserialize, Serialize};
use sh2_assets::formats::cld::WallSegment;
use std::f32::consts::{FRAC_PI_3, FRAC_PI_6, PI};

mod evaluation;
mod speed;
#[cfg(test)]
mod tests;

pub use evaluation::*;
pub use speed::*;

/// World lighting / visibility condition returned by `enGetWorldCondition`
/// (`SLUS_202.28` `0x00141ca0`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[repr(u8)]
pub enum RoomLighting {
    /// `0`: Unshadowed / fully lit override (`5000.0` mm sight for SCU/MKN).
    #[default]
    Lit = 0,
    /// `1`: Daytime (`sh2gfw_Get_NightOrDay() == 0`).
    Day = 1,
    /// `2`: Nighttime outdoor with player flashlight ON (`BgIsOut() != 0`, `DAT_011268fe != 0`).
    NightOutdoorLightOn = 2,
    /// `3`: Nighttime indoor with player flashlight ON (`BgIsOut() == 0`, `DAT_011268fe != 0`).
    NightIndoorLightOn = 3,
    /// `4`: Nighttime with player flashlight OFF (`DAT_011268fe == 0`, near-blind).
    NightLightOff = 4,
}

impl RoomLighting {
    /// Evaluate `enGetWorldCondition` (`SLUS_202.28` `0x00141ca0`).
    pub const fn from_world_condition(
        is_night: bool,
        is_outdoor: bool,
        is_flashlight_on: bool,
    ) -> Self {
        if !is_night {
            Self::Day
        } else if !is_flashlight_on {
            Self::NightLightOff
        } else if is_outdoor {
            Self::NightOutdoorLightOn
        } else {
            Self::NightIndoorLightOn
        }
    }

    /// Returns `true` for the dark/unlit state (`enGetWorldCondition() == 4`).
    #[inline]
    pub const fn is_dark_no_light(self) -> bool {
        matches!(self, Self::NightLightOff)
    }

    /// Returns `true` when nighttime (`enGetWorldCondition() >= 2`, enables flashlight beam alert).
    #[inline]
    pub const fn is_night(self) -> bool {
        matches!(
            self,
            Self::NightOutdoorLightOn | Self::NightIndoorLightOn | Self::NightLightOff
        )
    }
}

/// Difficulty level influencing perception, HP, endurance, and movement speed (`enGetMode()` `0..=3`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum DifficultyLevel {
    Beginner,
    Easy,
    #[default]
    Normal,
    Hard,
}

impl DifficultyLevel {
    /// Returns the 0-based difficulty table index (`enGetMode()` `0..=3`: Beginner..Hard).
    pub const fn as_index(self) -> usize {
        match self {
            Self::Beginner => 0,
            Self::Easy => 1,
            Self::Normal => 2,
            Self::Hard => 3,
        }
    }

    /// Converts this AI sensory difficulty level back to [`crate::config::ActionDifficulty`].
    #[must_use]
    pub const fn to_action_difficulty(self) -> crate::config::ActionDifficulty {
        match self {
            Self::Beginner => crate::config::ActionDifficulty::Beginner,
            Self::Easy => crate::config::ActionDifficulty::Easy,
            Self::Normal => crate::config::ActionDifficulty::Normal,
            Self::Hard => crate::config::ActionDifficulty::Hard,
        }
    }
}

impl From<crate::config::ActionDifficulty> for DifficultyLevel {
    fn from(diff: crate::config::ActionDifficulty) -> Self {
        match diff {
            crate::config::ActionDifficulty::Beginner => Self::Beginner,
            crate::config::ActionDifficulty::Easy => Self::Easy,
            crate::config::ActionDifficulty::Normal => Self::Normal,
            crate::config::ActionDifficulty::Hard => Self::Hard,
        }
    }
}

/// Information about a perceivable character (James or Maria) passed to sensory routines.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PerceivableTarget {
    pub position: Vec3,
    pub yaw: f32,
    pub is_flashlight_on: bool,
    pub is_running: bool,
    pub is_alive: bool,
}

impl PerceivableTarget {
    pub fn new(position: Vec3, yaw: f32, is_flashlight_on: bool, is_running: bool) -> Self {
        Self {
            position,
            yaw,
            is_flashlight_on,
            is_running,
            is_alive: true,
        }
    }
}

/// Sensory check output flags / state (`en*CanSeePlayer` return codes `0..=3`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum SensoryNotice {
    /// `0`: Target is completely undetected.
    None,
    /// `1`: Target detected by sight (within vision cone and distance) or flashlight beam.
    VisualContact,
    /// Target detected by hearing / proximity feel range (`en*GetFeelRange`).
    AuditoryContact,
    /// `2`: Target is in primary close-combat attack range/cone.
    InAttackRange,
    /// `3`: Target is in Nurse's long narrow lunge cone (`1500mm @ 5°`, `enNSECanSeePlayer` `0x00159400`).
    InLungeRange,
}

/// Sensory configuration profile per enemy species (`SLUS_202.28` `Enemy/en_*.c`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SensoryProfile {
    /// Max sight distance for `RoomLighting::Lit` (`0`, units: mm).
    pub sight_lit: f32,
    /// Max sight distance for `RoomLighting::Day` (`1`, units: mm).
    pub sight_day: f32,
    /// Max sight distance for `RoomLighting::NightOutdoorLightOn` (`2`) & `NightIndoorLightOn` (`3`).
    pub sight_night_light_on: f32,
    /// Max sight distance for `RoomLighting::NightLightOff` (`4`, units: mm).
    pub sight_night_light_off: f32,
    /// Field of view half-angle in radians.
    pub view_half_angle: f32,
    /// Difficulty-indexed feel / hearing ranges `[Beginner, Easy, Normal, Hard]` (`en*GetFeelRange`).
    pub hearing_ranges: [f32; 4],
    /// Optional `NightLightOff` (`4`) fixed override for feel/hearing range (e.g. `500.0` SCU/MKN, `750.0` NSE).
    pub hearing_dark_override: Option<f32>,
    /// Multiplier applied to `hearing_ranges[diff]` in `NightLightOff` when `hearing_dark_override` is `None` (e.g. `0.75` RED/ONI).
    pub hearing_dark_scale: f32,
    /// Primary attack range threshold by difficulty `[Beginner, Easy, Normal, Hard]` (mm).
    pub attack_ranges: [f32; 4],
    /// Primary attack half-angle threshold by difficulty `[Beginner, Easy, Normal, Hard]` (rad).
    pub attack_half_angles: [f32; 4],
    /// Optional secondary long narrow lunge cone `(range_mm, half_angle_rad)` (Nurse `1500mm @ 5°`).
    pub lunge_cone: Option<(f32, f32)>,
    /// Eye height magnitude in mm (`enSetSize` `work+0x84` SLUS / `work+0x88` PC, from
    /// [`EnemySize::standing_for`]) used by `enCheckPath2` (`SLUS_202.28` `0x00145440` /
    /// `sh2pc.exe` `0x004a9d20`).
    pub eye_y_mm: f32,
}

impl SensoryProfile {
    /// Lying Figure (`SCU`, `en_scu.c` `0x00163b80`, `0x001647f0`, `0x00164860`, `0x001648e0`).
    pub const fn lying_figure() -> Self {
        Self {
            sight_lit: 5000.0,
            sight_day: 3000.0,
            sight_night_light_on: 4000.0,
            sight_night_light_off: 1000.0,
            view_half_angle: 70.0 * PI / 180.0, // 1.22173 rad
            // `0x2ab150`: [400.0, 750.0, 1000.0, 1500.0]; NightLightOff -> 500.0 (`0x43fa0000`)
            hearing_ranges: [400.0, 750.0, 1000.0, 1500.0],
            hearing_dark_override: Some(500.0),
            hearing_dark_scale: 1.0,
            // `0x2ab170`: [750.0, 900.0, 1200.0, 1500.0]
            attack_ranges: [750.0, 900.0, 1200.0, 1500.0],
            // `0x2ab190`: [5°, 8°, 10°, 20°]
            attack_half_angles: [0.087_266_46, 0.139_626_34, 0.174_532_92, 0.349_065_84],
            lunge_cone: None,
            eye_y_mm: EnemySize::standing_for(EnemySpecies::LyingFigure).eye_y,
        }
    }

    /// Mannequin (`MKN`, `en_mkn.c` `0x00156800`, `0x00157330`).
    pub const fn mannequin() -> Self {
        Self {
            sight_lit: 5000.0,
            sight_day: 2000.0,
            sight_night_light_on: 4000.0,
            sight_night_light_off: 1100.0,
            view_half_angle: 60.0 * PI / 180.0, // 1.0471976 rad
            // `0x2aa560`: [400.0, 750.0, 1000.0, 1500.0]; NightLightOff -> 500.0 (`0x43fa0000`)
            hearing_ranges: [400.0, 750.0, 1000.0, 1500.0],
            hearing_dark_override: Some(500.0),
            hearing_dark_scale: 1.0,
            attack_ranges: [1100.0; 4],
            attack_half_angles: [0.261_799_4; 4], // 15°
            lunge_cone: None,
            eye_y_mm: EnemySize::standing_for(EnemySpecies::Mannequin).eye_y,
        }
    }

    /// Bubble Head Nurse (`NSE`, `en_nse.c` `0x00159400`, `0x00159ba0`).
    ///
    /// Dual attack cones:
    /// - Lunge (`InLungeRange`, code `3`): `1500.0` mm @ `5°` (`0.08726646` rad), disabled in `NightLightOff`.
    /// - Strike (`InAttackRange`, code `2`): `900.0` mm @ `30°` (`0.5235988` rad).
    pub const fn nurse() -> Self {
        Self {
            sight_lit: 4000.0,
            sight_day: 4000.0,
            sight_night_light_on: 4000.0,
            sight_night_light_off: 1000.0,
            view_half_angle: 1.396_263_4, // 80°
            // `0x2aa720`: [1000.0, 1250.0, 1500.0, 1500.0]; NightLightOff -> 750.0 (`0x443b8000`)
            hearing_ranges: [1000.0, 1250.0, 1500.0, 1500.0],
            hearing_dark_override: Some(750.0),
            hearing_dark_scale: 1.0,
            attack_ranges: [900.0; 4],
            attack_half_angles: [FRAC_PI_6; 4], // 30° (`0.5235988`)
            lunge_cone: Some((1500.0, 0.087_266_46)), // 1500mm @ 5°
            eye_y_mm: EnemySize::standing_for(EnemySpecies::Nurse).eye_y,
        }
    }

    /// Pyramid Head (`RED`, `en_red.c` `0x0015f530`, `0x001600e0`).
    pub const fn pyramid_head() -> Self {
        Self {
            sight_lit: 2500.0,
            sight_day: 2500.0,
            sight_night_light_on: 2500.0,
            sight_night_light_off: 1875.0,
            view_half_angle: PI, // 360° feel range gated in enREDCanSeePlayer
            // `0x2aab40`: [1000.0, 1500.0, 2000.0, 2500.0]; NightLightOff -> * 0.75
            hearing_ranges: [1000.0, 1500.0, 2000.0, 2500.0],
            hearing_dark_override: None,
            hearing_dark_scale: 0.75,
            attack_ranges: [900.0; 4],
            attack_half_angles: [0.174_532_92; 4],    // 10°
            lunge_cone: Some((1500.0, 0.122_173_05)), // 1500mm @ 7° (overhead cleave)
            eye_y_mm: EnemySize::standing_for(EnemySpecies::PyramidHead).eye_y,
        }
    }

    /// Creeper (`TYU`, `en_tyu.c` `0x001679c0`, `0x2ab330`).
    pub const fn creeper() -> Self {
        Self {
            sight_lit: 750.0,
            sight_day: 750.0,
            sight_night_light_on: 750.0,
            sight_night_light_off: 500.0,
            view_half_angle: PI,
            // `0x2ab330`: [0.0, 500.0, 600.0, 750.0]
            hearing_ranges: [0.0, 500.0, 600.0, 750.0],
            hearing_dark_override: None,
            hearing_dark_scale: 1.0,
            attack_ranges: [150.0; 4],
            attack_half_angles: [FRAC_PI_3; 4], // 60° (`1.0471976`)
            lunge_cone: None,
            eye_y_mm: EnemySize::standing_for(EnemySpecies::Creeper).eye_y,
        }
    }

    /// Compute effective sight cutoff distance in mm for `lighting` (`en*CanSeePlayer`).
    #[inline]
    pub const fn sight_range(&self, lighting: RoomLighting) -> f32 {
        match lighting {
            RoomLighting::Lit => self.sight_lit,
            RoomLighting::Day => self.sight_day,
            RoomLighting::NightOutdoorLightOn | RoomLighting::NightIndoorLightOn => {
                self.sight_night_light_on
            }
            RoomLighting::NightLightOff => self.sight_night_light_off,
        }
    }

    /// Compute difficulty- and lighting-indexed feel/hearing range in mm (`en*GetFeelRange`).
    #[inline]
    pub fn feel_range(&self, difficulty: DifficultyLevel, lighting: RoomLighting) -> f32 {
        if lighting.is_dark_no_light() {
            if let Some(override_mm) = self.hearing_dark_override {
                return override_mm;
            }
            return self.hearing_ranges[difficulty.as_index()] * self.hearing_dark_scale;
        }
        self.hearing_ranges[difficulty.as_index()]
    }
}

/// Normalizes an angle into (-PI, PI] range (`shAngleRegulate`).
pub fn normalize_angle(mut rad: f32) -> f32 {
    while rad > PI {
        rad -= 2.0 * PI;
    }
    while rad <= -PI {
        rad += 2.0 * PI;
    }
    rad
}

/// Evaluates whether the target is directly illuminating the enemy with their flashlight
/// (`shBattleSeeHumanLight` `SLUS_202.28` `0x00124b20` / `sh2pc.exe` `0x00542cd0`).
pub fn is_lit_by_flashlight(
    enemy_pos: Vec3,
    target_pos: Vec3,
    target_yaw: f32,
    target_light_on: bool,
) -> bool {
    if !target_light_on {
        return false;
    }
    let dx = enemy_pos.x - target_pos.x;
    let dz = enemy_pos.z - target_pos.z;
    let dist_sq = dx * dx + dz * dz;
    if dist_sq > 6000.0 * 6000.0 {
        return false;
    }

    let angle_to_enemy = dx.atan2(dz);
    let diff = (normalize_angle(angle_to_enemy - target_yaw)).abs();
    diff < 0.42
}

/// `.cld` wall line-of-sight check matching `enCheckHitEyes` (`SLUS_202.28` `0x00145540`) /
/// `enCheckHitEyes2` (`0x00145770`).
///
/// Casts a horizontal segment from `eye_from` to `eye_to` against `.cld` `walls` spanning the
/// ray's Y elevation:
/// - Returns **negative Euclidean distance** (`-dist`) when line-of-sight is **clear** (`< 0.0`).
/// - Returns **positive hit distance** (`+hit_dist >= 0.0`) when occluded by a `.cld` wall.
pub fn check_hit_eyes(eye_from: Vec3, eye_to: Vec3, walls: &[WallSegment]) -> f32 {
    let total_dist = (eye_to - eye_from).length();
    if total_dist <= 1e-4 {
        return -total_dist;
    }

    let ray_y = (eye_from.y + eye_to.y) * 0.5;
    let mut best_t: Option<f32> = None;

    for w in walls {
        // Group 2 = ceiling/non-blocking wall planes in `.cld`
        if w.group == 2 {
            continue;
        }
        // Check vertical span (Y-down PS2 coordinates: y_top <= ray_y <= y_bottom)
        if !(w.y_top <= ray_y && ray_y <= w.y_bottom) {
            continue;
        }
        if let Some(t) = intersect_segment_xz_t(eye_from.x, eye_from.z, eye_to.x, eye_to.z, w) {
            if t > 0.0 && t < 1.0 && best_t.is_none_or(|b| t < b) {
                best_t = Some(t);
            }
        }
    }

    match best_t {
        Some(t) => total_dist * t,
        None => -total_dist,
    }
}

/// Internal flat-slice helper for `clCheckHitEyes` (`0x00138ea0` / `sh2pc.exe` `0x00527c00`)
/// modes `NoThru` (`0`) and `Thru` (`1`): tests `fld`/`wld`/`ced` including `group == 2` ceiling
/// planes, skipping `group == 3` side walls (`swd`) and materials filtered by `mode`.
fn check_hit_eyes_slice_with_mode(
    eye_from: Vec3,
    eye_to: Vec3,
    walls: &[WallSegment],
    mode: EyeRayMode,
) -> f32 {
    let total_dist = (eye_to - eye_from).length();
    if total_dist <= 1e-4 {
        return -total_dist;
    }

    let ray_y = (eye_from.y + eye_to.y) * 0.5;
    let mut best_t: Option<f32> = None;

    for w in walls {
        if w.group == 3 || should_skip_material_for_mode(w.material, mode) {
            continue;
        }
        if !(w.y_top <= ray_y && ray_y <= w.y_bottom) {
            continue;
        }
        if let Some(t) = intersect_segment_xz_t(eye_from.x, eye_from.z, eye_to.x, eye_to.z, w) {
            if t > 0.0 && t < 1.0 && best_t.is_none_or(|b| t < b) {
                best_t = Some(t);
            }
        }
    }

    match best_t {
        Some(t) => total_dist * t,
        None => -total_dist,
    }
}

/// `.cld` wall line-of-sight check matching `enCheckPlayerHitEyes` (`SLUS_202.28` `0x00145920` /
/// `sh2pc.exe` `FUN_004a7630` `0x004a7630`), which dispatches `clCheckHitEyes(..., 0)`
/// (`clCheckHitEyeVectorNoThru` `0x00139680`: tests `fld`/`wld`/`ced` including `group == 2`
/// ceiling planes at sector offset `0x168`, skipping only `material == 12` and `group == 3` side
/// walls `swd`).
///
/// Note: `SLUS_202.28` prototype `enCheckHitEyes2` (`0x00145770`) also used mode `0` (`NoThru`),
/// but retail `sh2pc.exe` `FUN_004a7550` (`0x004a7550`) switched it to mode `1` (`Thru`; see
/// [`check_hit_eyes_thru`]).
pub fn check_hit_eyes_no_thru(eye_from: Vec3, eye_to: Vec3, walls: &[WallSegment]) -> f32 {
    check_hit_eyes_slice_with_mode(eye_from, eye_to, walls, EyeRayMode::NoThru)
}

/// `.cld` wall line-of-sight check matching final retail `enCheckHitEyes2` (`sh2pc.exe`
/// `FUN_004a7550` `0x004a7550` -> `FUN_00527c00(..., 1)` `EyeRayMode::Thru` -> `FUN_00526cd0`):
/// tests `fld`/`wld`/`ced` including `group == 2` ceiling planes, skipping `group == 3` side
/// walls (`swd`) and `Thru` materials `9` (chainlink fences/railings), `11` (bars/grates), and
/// `12` (invisible walk boundaries).
///
/// Note: Jul 13, 2001 PS2 prototype `SLUS_202.28` `enCheckHitEyes2` (`0x00145770`) had mode `0`
/// (`NoThru`), which Team Silent fixed to mode `1` (`Thru`) before final retail master.
pub fn check_hit_eyes_thru(eye_from: Vec3, eye_to: Vec3, walls: &[WallSegment]) -> f32 {
    check_hit_eyes_slice_with_mode(eye_from, eye_to, walls, EyeRayMode::Thru)
}

/// `SpatialGrid`-accelerated `.cld` wall line-of-sight check matching `enCheckHitEyes`
/// (`SLUS_202.28` `0x00145540`) / `enCheckHitEyes2` (`0x00145770`).
#[inline]
pub fn check_hit_eyes_world(eye_from: Vec3, eye_to: Vec3, world: &CollisionWorld) -> f32 {
    world.check_ai_los(eye_from, eye_to)
}
