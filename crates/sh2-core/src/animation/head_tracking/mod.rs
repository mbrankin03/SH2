//! Procedural head & neck bone tracking toward nearby pickup items, doors, Maria,
//! or enemies (`SLUS_202.28` `PlayerCheckNeckAngle` `0x00108e10`, `PlayerSetSearchArea`
//! `0x00108390`, `sh2pc.exe` `FUN_0052f670` `0x0052f670`, `FUN_005424a0` / `FUN_005426b0`
//! `0x005424a0..0x00542910`, and `Patches/TeddyBearLookFix.cpp`).
//!
//! # Ground Truth & Binary References
//! - **`PlayerCheckNeckAngle` (`SLUS_202.28` `Chacter/m3_play.c` `0x00108e10`):**
//!   - Pitch (`param_1 + 0x230`): clamped to `[-0.4, +0.5]` rad (`0xbecccccd..0x3f000000`).
//!   - Yaw (`param_1 + 0x234`): clamped to `[-0.8, +0.8]` rad (`0xbf4ccccd..0x3f4ccccd`).
//!   - Angular slew speed: `20.0` rad/s (`0x41a00000`) via `close_to_angle_target`.
//!   - Upper-spine / neck distribution (`0x250 = 0x230 * 0.2`, `0x254 = 0x234 * 0.2`):
//!     20% on the neck/chest parent bone and 80% on the cranial head bone.
//! - **`PlayerSetSearchArea` (`SLUS_202.28` `0x00108390`) & `FUN_0052f670` (`sh2pc.exe` `0x0052f670`):**
//!   - Look/feel search spheres indexed by lighting regime (including Born From a Wish Maria `0x10e`)
//!     and action difficulty (`0..=4`).
//! - **`FUN_005424a0` / `FUN_005426b0` (`sh2pc.exe` `0x005424a0..0x00542910`):**
//!   - Scans object list for `kind >> 8` in `{1 (NPC/Maria), 2 (Enemy), 7 (Item/Door prop)}`,
//!     filtering items (`0x700`) to `dy in [-600.0, +1000.0]` mm and sorting by Euclidean distance.
//! - **`TeddyBearLookFix` (`Patches/TeddyBearLookFix.cpp`, `0x00542769`):**
//!   - Ignores `kind == 0x0727` (`i_bear`) once game flag `0xAA` (`170`, `Bent needle` acquired) is set.

pub mod arm_pitch;
pub mod pose;
pub mod search_area;
pub mod target_selection;

pub use arm_pitch::{
    arm_pitch_bones_for_weapon, compute_desired_arm_pitch, BothArmsPitchTracker,
    ARM_PITCH_BONES_WEAPON1, ARM_PITCH_BONES_WEAPON3, ARM_PITCH_BONES_WEAPON9,
    ARM_PITCH_CLAMP_DEFAULT_RAD, ARM_PITCH_CLAMP_WEAPON3_RAD, ARM_PITCH_SHOULDER_Y_OFFSET_MM,
    ARM_PITCH_SLEW_SPEED_PC, ARM_PITCH_SLEW_SPEED_PS2, ARM_PITCH_TIER_HIGH_RAD,
    ARM_PITCH_TIER_LOW_RAD,
};

pub use search_area::{
    enemy_look_target_y_offset_mm, PlayerSearchArea, DEFAULT_LOOK_SEARCH_RADIUS_MM,
    PLAYER_FEEL_OFFSET_TABLE, PLAYER_FEEL_RADIUS_TABLE, PLAYER_LOOK_OFFSET_TABLE,
    PLAYER_LOOK_RADIUS_TABLE, SEARCH_AREA_UNIT_MM,
};
pub use target_selection::{
    select_head_look_target, select_head_look_target_with_los, LookTargetCandidate, LookTargetKind,
    PlayerLookContext, LOOK_ITEM_MAX_DY_MM, LOOK_ITEM_MIN_DY_MM, MAX_LOOK_TARGET_CANDIDATES,
    PLAYER_BODY_CENTER_Y_OFFSET_MM, PLAYER_HIT_COLUMN_BOTTOM_Y_OFFSET_MM,
    PLAYER_HIT_COLUMN_TOP_Y_OFFSET_MM,
};

use glam::Vec3;
use pose::{apply_bone_yaw_pitch, apply_pose_bone_yaw_pitch};

/// Minimum neck/head pitch in radians (`0xbecccccd` = `-0.4` rad, `PlayerCheckNeckAngle` `0x00108e10`).
pub const NECK_PITCH_MIN_RAD: f32 = -0.4;
/// Maximum neck/head pitch in radians (`0x3f000000` = `+0.5` rad, `PlayerCheckNeckAngle` `0x00108e10`).
pub const NECK_PITCH_MAX_RAD: f32 = 0.5;
/// Minimum neck/head yaw in radians (`0xbf4ccccd` = `-0.8` rad, `PlayerCheckNeckAngle` `0x00108e10`).
pub const NECK_YAW_MIN_RAD: f32 = -0.8;
/// Maximum neck/head yaw in radians (`0x3f4ccccd` = `+0.8` rad, `PlayerCheckNeckAngle` `0x00108e10`).
pub const NECK_YAW_MAX_RAD: f32 = 0.8;
/// Neck/head angular slew speed (`0x41a00000` = `20.0`, `PlayerCheckNeckAngle` `0x00108e10`).
pub const NECK_TURN_SPEED: f32 = 20.0;
/// Fraction of neck rotation applied to the upper-spine/neck bone (`0.2`, `m3_play.c:1578-1579`).
pub const NECK_UPPER_SPINE_SHARE: f32 = 0.2;
/// Remaining fraction of neck rotation applied to the cranial head bone (`0.8 = 1.0 - 0.2`).
pub const NECK_CRANIAL_SHARE: f32 = 1.0 - NECK_UPPER_SPINE_SHARE;

/// James's neck/upper-spine bone index (`lll_jms.mdl` / `hll_jms.mdl` / `hhh_jms.mdl`, `body_region.rs`).
pub const JAMES_NECK_BONE_INDEX: usize = 8;
/// James's cranial head bone index (`lll_jms.mdl` / `hll_jms.mdl` / `hhh_jms.mdl`, `CharacterHeadRigSpec::JAMES`).
pub const JAMES_HEAD_BONE_INDEX: usize = 15;
/// Maria's neck/upper-spine bone index (`lll_mar.mdl` / `hhh_mar.mdl`, `parents[9] == 6`, parent of cranial bone `9`).
pub const MARIA_NECK_BONE_INDEX: usize = 6;
/// Maria's cranial head bone index (`lll_mar.mdl` / `hhh_mar.mdl`, `CharacterHeadRigSpec::MARIA`).
pub const MARIA_HEAD_BONE_INDEX: usize = 9;

/// Stateful procedural head/neck look-at tracker (`PlayerCheckNeckAngle` `0x00108e10`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HeadLookTracker {
    /// Current smoothed pitch (`+0x230`, radians, clamped to `[-0.4, +0.5]`).
    pub pitch_rad: f32,
    /// Current smoothed yaw (`+0x234`, radians, clamped to `[-0.8, +0.8]`).
    pub yaw_rad: f32,
    /// Previous-tick pitch for sub-frame interpolation.
    pub prev_pitch_rad: f32,
    /// Previous-tick yaw for sub-frame interpolation.
    pub prev_yaw_rad: f32,
}

impl Default for HeadLookTracker {
    fn default() -> Self {
        Self {
            pitch_rad: 0.0,
            yaw_rad: 0.0,
            prev_pitch_rad: 0.0,
            prev_yaw_rad: 0.0,
        }
    }
}

impl HeadLookTracker {
    /// Steps pitch and yaw toward `target_world_pos` (or back to `0.0` when `None` or suppressed)
    /// using `PlayerCheckNeckAngle` (`0x00108e10`) clamps and slew speed.
    pub fn step(
        &mut self,
        player_eye_pos: Vec3,
        player_yaw: f32,
        target_world_pos: Option<Vec3>,
        suppressed: bool,
        dt: f32,
    ) {
        self.step_with_search_view(
            player_eye_pos,
            player_yaw,
            target_world_pos,
            None,
            suppressed,
            dt,
        );
    }

    /// Steps pitch and yaw using `PlayerCheckNeckAngle` (`SLUS_202.28` `0x00108e10`,
    /// `Chacter/m3_play.c:1502-1581`; `sh2pc.exe` `0x00535da6`, `sh2pc_00530000.c:2665-2722`).
    ///
    /// When `search_view_look` is `Some((stick_x, stick_y))` (Search View / L2 held and not
    /// suppressed), manual right-stick look overrides automatic POI/enemy head tracking so
    /// James's head turns in lockstep with the `vcMakeFarWatchTgtPos` camera look.
    pub fn step_with_search_view(
        &mut self,
        player_eye_pos: Vec3,
        player_yaw: f32,
        target_world_pos: Option<Vec3>,
        search_view_look: Option<(f32, f32)>,
        suppressed: bool,
        dt: f32,
    ) {
        self.prev_pitch_rad = self.pitch_rad;
        self.prev_yaw_rad = self.yaw_rad;

        let (desired_pitch, desired_yaw) = if suppressed {
            (0.0, 0.0)
        } else if let Some((stick_x, stick_y)) = search_view_look {
            compute_search_view_neck_angles(stick_x, stick_y)
        } else if let Some(target) = target_world_pos {
            compute_desired_neck_angles(player_eye_pos, player_yaw, target)
        } else {
            (0.0, 0.0)
        };

        self.pitch_rad = close_to_angle_target(
            desired_pitch,
            NECK_PITCH_MIN_RAD,
            NECK_PITCH_MAX_RAD,
            NECK_TURN_SPEED,
            self.pitch_rad,
            dt,
        );
        self.yaw_rad = close_to_angle_target(
            desired_yaw,
            NECK_YAW_MIN_RAD,
            NECK_YAW_MAX_RAD,
            NECK_TURN_SPEED,
            self.yaw_rad,
            dt,
        );
    }

    /// Applies the 20% neck / 80% head rotational split (`m3_play.c:1578-1579`) to row-major local
    /// bone matrices `locals` in-place without transposing or rotating local translation
    /// (`M_new[0..3][0..3] = R_delta * M[0..3][0..3]`, matching `shCharacterAnimePartsControl`
    /// `0x00100a40`, `Chacter/anime.c:415-429`: `sceVu0MulMatrix(param_2 + 0x10, auStack_90, param_2 + 0x10)`).
    pub fn apply_to_locals(
        &self,
        locals: &mut [[[f32; 4]; 4]],
        neck_bone: usize,
        head_bone: usize,
        alpha: f32,
    ) {
        let t = alpha.clamp(0.0, 1.0);
        let pitch = self.prev_pitch_rad + (self.pitch_rad - self.prev_pitch_rad) * t;
        let yaw = self.prev_yaw_rad + (self.yaw_rad - self.prev_yaw_rad) * t;

        if pitch.abs() < 1e-5 && yaw.abs() < 1e-5 {
            return;
        }

        apply_bone_yaw_pitch(
            locals,
            neck_bone,
            yaw * NECK_UPPER_SPINE_SHARE,
            pitch * NECK_UPPER_SPINE_SHARE,
        );
        apply_bone_yaw_pitch(
            locals,
            head_bone,
            yaw * NECK_CRANIAL_SHARE,
            pitch * NECK_CRANIAL_SHARE,
        );
    }

    /// Applies the 20% neck / 80% head rotational split (`PlayerCheckNeckAngle` `0x00108e10`,
    /// `shCharacterAnimePartsControl` `0x00100a40`) **after** `evaluate_pose_into` on evaluated
    /// model-space row-major matrices `pose_world`, propagating each bone's pivot rotation to all
    /// descendant bones in `parents` without overwriting keyframed rotations or corrupting translations.
    pub fn apply_to_pose(
        &self,
        pose_world: &mut [[[f32; 4]; 4]],
        parents: &[u8],
        neck_bone: usize,
        head_bone: usize,
        alpha: f32,
    ) {
        let t = alpha.clamp(0.0, 1.0);
        let pitch = self.prev_pitch_rad + (self.pitch_rad - self.prev_pitch_rad) * t;
        let yaw = self.prev_yaw_rad + (self.yaw_rad - self.prev_yaw_rad) * t;

        if pitch.abs() < 1e-5 && yaw.abs() < 1e-5 {
            return;
        }

        apply_pose_bone_yaw_pitch(
            pose_world,
            parents,
            neck_bone,
            yaw * NECK_UPPER_SPINE_SHARE,
            pitch * NECK_UPPER_SPINE_SHARE,
        );
        apply_pose_bone_yaw_pitch(
            pose_world,
            parents,
            head_bone,
            yaw * NECK_CRANIAL_SHARE,
            pitch * NECK_CRANIAL_SHARE,
        );
    }
}

/// Computes Search View manual look `(desired_pitch_rad, desired_yaw_rad)` from normalized
/// right-stick deflection `(stick_x, stick_y)` (`+1.0` = right / up), matching
/// `PlayerCheckNeckAngle` (`SLUS_202.28` `0x00108e10`, `Chacter/m3_play.c:1564-1573`;
/// `sh2pc.exe` `0x00535da6`, `sh2pc_00530000.c:2677-2682`):
/// - `yaw = stick_x * 0.8` rad (`[-0.8, +0.8]`)
/// - `pitch = stick_y * 0.5` rad upward (`stick_y >= 0`) or `stick_y * 0.4` rad downward (`[-0.4, +0.5]`)
///
/// Note: Both `SLUS_202.28` (`m3_play.c:1567`) and `sh2pc.exe` (`sh2pc_00530000.c:2677`) contain
/// an original Team Silent typo that branched on yaw (`stick_x * 0.8 < 0.0`) instead of pitch when
/// choosing `0.5` vs `0.4` immediately before clamping pitch to `[-0.4, +0.5]`. Branching on
/// `sy >= 0.0` here intentionally preserves the symmetric upward (`+0.5`) / downward (`-0.4`) pitch
/// range without coupling vertical sensitivity to horizontal stick sign.
#[must_use]
pub fn compute_search_view_neck_angles(stick_x: f32, stick_y: f32) -> (f32, f32) {
    let sx = stick_x.clamp(-1.0, 1.0);
    let sy = stick_y.clamp(-1.0, 1.0);
    let yaw = sx * NECK_YAW_MAX_RAD;
    let pitch = if sy >= 0.0 {
        sy * NECK_PITCH_MAX_RAD
    } else {
        sy * NECK_PITCH_MIN_RAD.abs()
    };
    (pitch, yaw)
}

/// Computes `(desired_pitch_rad, desired_yaw_rad)` matching `PlayerCheckNeckAngle`
/// (`0x00108e10` lines 1539-1559).
#[must_use]
pub fn compute_desired_neck_angles(
    player_eye_pos: Vec3,
    player_yaw: f32,
    target_pos: Vec3,
) -> (f32, f32) {
    let dx = target_pos.x - player_eye_pos.x;
    let dy = target_pos.y - player_eye_pos.y;
    let dz = target_pos.z - player_eye_pos.z;
    let horiz = (dx * dx + dz * dz).sqrt();

    // `shAtan2(dx, dz)` (`rot_y = 0` faces `+Z`).
    let world_yaw = dx.atan2(dz);
    let yaw = wrap_angle_pi(world_yaw - player_yaw);
    // `+Y` is down in SH2 world space: target above eye (`dy < 0`) gives positive upward pitch.
    let pitch = wrap_angle_pi(-dy.atan2(horiz));
    (pitch, yaw)
}

pub(super) fn close_to_angle_target(
    target: f32,
    min_rad: f32,
    max_rad: f32,
    speed: f32,
    current: f32,
    dt: f32,
) -> f32 {
    let clamped_target = target.clamp(min_rad, max_rad);
    let step = speed * dt.max(0.0);
    let diff = wrap_angle_pi(clamped_target - current);
    if diff.abs() <= step {
        clamped_target
    } else {
        (current + diff.signum() * step).clamp(min_rad, max_rad)
    }
}

pub(super) fn wrap_angle_pi(mut a: f32) -> f32 {
    while a > std::f32::consts::PI {
        a -= std::f32::consts::TAU;
    }
    while a < -std::f32::consts::PI {
        a += std::f32::consts::TAU;
    }
    a
}
