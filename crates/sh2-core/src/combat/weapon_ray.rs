//! Animated weapon & foot bone ray extraction and 5-ray `clswPerc` melee sweep.
//!
//! # Ground Truth & Binary References
//! - **`shGetJamesWeaponPos` (`SLUS_202.28` `0x00120220`, `Chacter/m3_wep.c`):**
//!   - `shGetJamesWeaponStartPos` (`0x00120510`, `param_3 = 0`): origin = weapon bone 0 world pos,
//!     direction = `normalize(bone1_world - bone0_world)`.
//!   - `shGetJamesWeaponEndPos` (`0x00120540`, `param_3 = 1`): origin = weapon bone 1 world pos,
//!     direction = `normalize(bone1_world_rot * _890[weapon_id])`.
//!   - `_890` direction vector table at `SLUS_202.28` `0x002a9410`:
//!     - `[0]` (`None`): `(0.0, 0.0, 0.0)`
//!     - `[1..=4]` (`Handgun`, `Shotgun`, `HuntingRifle`, `HyperSpray`): `(500.0, 0.0, 0.0)`
//!     - `[5..=8]` (`WoodenPlank`, `SteelPipe`, `Chainsaw`, `GreatKnife`): `(0.0, 500.0, 0.0)`
//! - **`shGetJamesFootPos` (`SLUS_202.28` `0x00110b60`, `Chacter/m3_play.c`):**
//!   - `shGetJamesKickStartPos` (`0x00110d60`, `param_3 = 0`): James bone `0x1e` (`30`),
//!     local direction `_3577[0]` (`0x002a8e80`) = `(400.0, 80.0, 540.0)`.
//!   - `shGetJamesTrampStartPos` (`0x00110d90`, `param_3 = 1`): James bone `0x1a` (`26`),
//!     local direction `_3577[1]` (`0x002a8e90`) = `(677.0, -10.0, 79.0)`.
//! - **`clCheckHitSwordWeapon` (`SLUS_202.28` `0x001363f0`, `Collision/cl_main.c`):**
//!   - 5-ray sweep using `clswPerc` (`0x002a9980`): `[1.0, 0.7, 0.5, 0.3, 0.0]`.
//!   - Ray `i in 0..5`:
//!     - `start_i = curr_base * clswPerc[i] + prev_base * clswPerc[4 - i]`
//!     - `end_i   = curr_tip  * clswPerc[i] + prev_tip  * clswPerc[4 - i]`

use super::attack_list::WeaponGrip;
use glam::Vec3;

/// James skeletal bone index for Kick finisher (`shGetJamesKickStartPos`, `0x00110b60`: `0x1e` = `30`).
pub const JAMES_KICK_BONE_INDEX: usize = 0x1e;

/// James skeletal bone index for Tramp/Stomp finisher (`shGetJamesTrampStartPos`, `0x00110b60`: `0x1a` = `26`).
pub const JAMES_TRAMP_BONE_INDEX: usize = 0x1a;

/// Local-space kick foot ray direction `_3577[0]` (`SLUS_202.28` `0x002a8e80`).
pub const JAMES_KICK_LOCAL_DIR: Vec3 = Vec3::new(400.0, 80.0, 540.0);

/// Local-space stomp/tramp foot ray direction `_3577[1]` (`SLUS_202.28` `0x002a8e90`).
pub const JAMES_TRAMP_LOCAL_DIR: Vec3 = Vec3::new(677.0, -10.0, 79.0);

/// Non-skinned fallback upper-chest / weapon-origin vertical offset in PS2 mm (`-Y` is up).
///
/// Single verified source of truth derived directly from retail `hhh_jms.mdl`
/// `initial_matrices[3]` × `JAMES_POCKET_LOCAL_OFFSET_MM` (`FlashlightSweepState::CHEST_HEIGHT_OFFSET`
/// = `-693.52`, `SLUS_202.28` `shGetJamesLightPos_Calc_Chest` `0x0010f0f0`). Used only when no
/// evaluated skeletal bone pose (`PlayerCombatBonePose`) is available (e.g., headless unit tests).
pub const FALLBACK_WEAPON_CHEST_Y_OFFSET_MM: f32 =
    crate::timing::FlashlightSweepState::CHEST_HEIGHT_OFFSET;

/// Non-skinned fallback forward weapon-origin reach in PS2 mm (`200.0` mm = `JAMES_MOVE_RADIUS`
/// `175.0` + `PLAYER_BASE_FORWARD_OFFSET` `25.0`, `SLUS_202.28` `PlayerSetColumn_SetTarget`
/// `0x00107d40`). Places the fallback ray origin on the front perimeter of James's movement column.
pub const FALLBACK_WEAPON_FORWARD_OFFSET_MM: f32 = crate::collision::character::JAMES_MOVE_RADIUS
    + crate::collision::character::PLAYER_BASE_FORWARD_OFFSET;

/// Exact 5-ray interpolation weights `clswPerc` (`SLUS_202.28` `0x002a9980`, `clCheckHitSwordWeapon` `0x001363f0`).
pub const CLSW_PERC: [f32; 5] = [1.0, 0.7, 0.5, 0.3, 0.0];

/// Evaluated world-space bone transforms for James's equipped weapon and feet, populated each frame
/// by `sh2-app`'s skeletal skinning pass (`skinning.rs`) and consumed by `sh2-core` combat hitboxes.
///
/// When running headless (unit tests or without GPU skinning), fields remain `None` and the
/// weapon/foot ray resolvers fall back cleanly to player-position + aim-direction rays.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct PlayerCombatBonePose {
    /// Weapon root bone 0 world position (PS2 mm).
    pub weapon_bone0_pos: Option<Vec3>,
    /// Weapon child bone 1 world position (PS2 mm).
    pub weapon_bone1_pos: Option<Vec3>,
    /// Weapon child bone 1 world 3×3 row-major rotation matrix.
    pub weapon_bone1_rot: Option<[[f32; 3]; 3]>,
    /// James Kick foot bone `0x1e` (`30`) world position (PS2 mm).
    pub kick_bone_pos: Option<Vec3>,
    /// James Kick foot bone `0x1e` (`30`) world 3×3 row-major rotation matrix.
    pub kick_bone_rot: Option<[[f32; 3]; 3]>,
    /// James Tramp/Stomp foot bone `0x1a` (`26`) world position (PS2 mm).
    pub tramp_bone_pos: Option<Vec3>,
    /// James Tramp/Stomp foot bone `0x1a` (`26`) world 3×3 row-major rotation matrix.
    pub tramp_bone_rot: Option<[[f32; 3]; 3]>,
    /// James upper-chest bone `3` world position (PS2 mm) for `shGetJamesLightPos_Calc_Chest`
    /// (`SLUS_202.28` `0x0010f0f0`).
    pub chest_bone_pos: Option<Vec3>,
    /// James upper-chest bone `3` world 3×3 row-major rotation matrix for
    /// `shGetJamesLightPos_Calc_Chest` (`SLUS_202.28` `0x0010f0f0`).
    pub chest_bone_rot: Option<[[f32; 3]; 3]>,
}

/// Applies a 3×3 row-major rotation matrix to a 3D vector.
#[inline]
pub fn mul_mat3_vec3(rot: &[[f32; 3]; 3], v: Vec3) -> Vec3 {
    Vec3::new(
        rot[0][0] * v.x + rot[0][1] * v.y + rot[0][2] * v.z,
        rot[1][0] * v.x + rot[1][1] * v.y + rot[1][2] * v.z,
        rot[2][0] * v.x + rot[2][1] * v.y + rot[2][2] * v.z,
    )
}

/// Returns the authentic `_890` local weapon direction vector (`SLUS_202.28` `0x002a9410`) for `weapon`.
///
/// - Firearms & Hyper Spray (`1..=4`, Maria Revolver): `(500.0, 0.0, 0.0)`
/// - Melee weapons (`5..=8`, Maria Cleaver): `(0.0, 500.0, 0.0)`
/// - `None`: `(0.0, 0.0, 0.0)`
#[inline]
#[must_use]
pub const fn weapon_local_dir_890(weapon: WeaponGrip) -> Vec3 {
    match weapon {
        WeaponGrip::Handgun
        | WeaponGrip::Shotgun
        | WeaponGrip::HuntingRifle
        | WeaponGrip::HyperSpray
        | WeaponGrip::MariaRevolver => Vec3::new(500.0, 0.0, 0.0),
        WeaponGrip::WoodenPlank
        | WeaponGrip::SteelPipe
        | WeaponGrip::Chainsaw
        | WeaponGrip::GreatKnife
        | WeaponGrip::MariaChineseCleaver => Vec3::new(0.0, 500.0, 0.0),
        WeaponGrip::None => Vec3::ZERO,
    }
}

/// Computes `(origin, unit_dir)` matching `shGetJamesWeaponStartPos` (`SLUS_202.28` `0x00120510` ->
/// `shGetJamesWeaponPos(..., 0)` `0x00120220`), used by `shBattleAttackByHumanFightType` (`0x00121370`).
///
/// When `pose` has both `weapon_bone0_pos` and `weapon_bone1_pos`, returns
/// `(bone0, normalize(bone1 - bone0))`. Otherwise falls back to
/// `(player_pos + (0, FALLBACK_WEAPON_CHEST_Y_OFFSET_MM, 0) + aim_dir * FALLBACK_WEAPON_FORWARD_OFFSET_MM, aim_dir)`.
#[must_use]
pub fn james_weapon_start_ray(
    pose: &PlayerCombatBonePose,
    player_pos: Vec3,
    aim_dir: Vec3,
) -> (Vec3, Vec3) {
    let fallback_dir = aim_dir.normalize_or_zero();
    let fallback_dir = if fallback_dir.length_squared() > 1e-6 {
        fallback_dir
    } else {
        Vec3::Z
    };
    if let (Some(b0), Some(b1)) = (pose.weapon_bone0_pos, pose.weapon_bone1_pos) {
        let diff = b1 - b0;
        let len_sq = diff.length_squared();
        if len_sq > 1e-6 {
            return (b0, diff / len_sq.sqrt());
        }
    }
    let origin = player_pos
        + Vec3::new(0.0, FALLBACK_WEAPON_CHEST_Y_OFFSET_MM, 0.0)
        + fallback_dir * FALLBACK_WEAPON_FORWARD_OFFSET_MM;
    (origin, fallback_dir)
}

/// Computes `(origin, unit_dir)` matching `shGetJamesWeaponEndPos` (`SLUS_202.28` `0x00120540` ->
/// `shGetJamesWeaponPos(..., 1)` `0x00120220`), used by `GunshotTypeA`, `GunshotTypeB`, and `HumanFog`.
///
/// When `pose` has `weapon_bone1_pos` and `weapon_bone1_rot` (and not overridden by modern free-aim),
/// transforms `_890[weapon]` by `weapon_bone1_rot` and normalizes. Otherwise uses `aim_dir` with
/// fallback muzzle origin `player_pos + (0, FALLBACK_WEAPON_CHEST_Y_OFFSET_MM, 0) + aim_dir * FALLBACK_WEAPON_FORWARD_OFFSET_MM`.
#[must_use]
pub fn james_weapon_end_ray(
    weapon: WeaponGrip,
    pose: &PlayerCombatBonePose,
    player_pos: Vec3,
    aim_dir: Vec3,
    use_aim_dir_override: bool,
) -> (Vec3, Vec3) {
    let fallback_dir = aim_dir.normalize_or_zero();
    let fallback_dir = if fallback_dir.length_squared() > 1e-6 {
        fallback_dir
    } else {
        Vec3::Z
    };
    if let (Some(b1_pos), Some(b1_rot)) = (pose.weapon_bone1_pos, pose.weapon_bone1_rot) {
        if use_aim_dir_override {
            return (b1_pos, fallback_dir);
        }
        let local_vec = weapon_local_dir_890(weapon);
        let world_dir = mul_mat3_vec3(&b1_rot, local_vec);
        let len_sq = world_dir.length_squared();
        if len_sq > 1e-6 {
            return (b1_pos, world_dir / len_sq.sqrt());
        }
    }
    let origin = player_pos
        + Vec3::new(0.0, FALLBACK_WEAPON_CHEST_Y_OFFSET_MM, 0.0)
        + fallback_dir * FALLBACK_WEAPON_FORWARD_OFFSET_MM;
    (origin, fallback_dir)
}

/// Computes `(origin, unit_dir)` matching `shGetJamesFootPos` (`SLUS_202.28` `0x00110b60`):
/// - `is_tramp == false`: `shGetJamesKickStartPos` (`0x00110d60`, bone `30`, `_3577[0]`).
/// - `is_tramp == true`: `shGetJamesTrampStartPos` (`0x00110d90`, bone `26`, `_3577[1]`).
///
/// Returns `None` when no evaluated foot bone pose is available (caller uses elevated-floor-safe
/// XZ + Y-tolerance fallback).
#[must_use]
pub fn james_foot_ray(pose: &PlayerCombatBonePose, is_tramp: bool) -> Option<(Vec3, Vec3)> {
    let (pos_opt, rot_opt, local_dir) = if is_tramp {
        (
            pose.tramp_bone_pos,
            pose.tramp_bone_rot,
            JAMES_TRAMP_LOCAL_DIR,
        )
    } else {
        (pose.kick_bone_pos, pose.kick_bone_rot, JAMES_KICK_LOCAL_DIR)
    };
    let origin = pos_opt?;
    let rot = rot_opt?;
    let world_dir = mul_mat3_vec3(&rot, local_dir);
    let len_sq = world_dir.length_squared();
    if len_sq > 1e-6 {
        Some((origin, world_dir / len_sq.sqrt()))
    } else {
        None
    }
}

/// Generates the 5 interpolated 3D sword/foot sweep segments `(start_i, end_i)` matching
/// `clCheckHitSwordWeapon` (`SLUS_202.28` `0x001363f0`) with `clswPerc` (`0x002a9980`).
#[must_use]
pub fn generate_sword_sweep_rays(
    curr_base: Vec3,
    curr_tip: Vec3,
    prev_base: Vec3,
    prev_tip: Vec3,
) -> [(Vec3, Vec3); 5] {
    let mut rays = [(Vec3::ZERO, Vec3::ZERO); 5];
    for (i, slot) in rays.iter_mut().enumerate() {
        let w_curr = CLSW_PERC[i];
        let w_prev = CLSW_PERC[4 - i];
        let start = curr_base * w_curr + prev_base * w_prev;
        let end = curr_tip * w_curr + prev_tip * w_prev;
        *slot = (start, end);
    }
    rays
}
