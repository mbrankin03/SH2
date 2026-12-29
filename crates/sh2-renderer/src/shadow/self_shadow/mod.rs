//! PS2 James self-shadow light calculation & unified character shadow-volume builder (`SH2-268`,
//! `SH2-440`).
//!
//! Ported 1:1 from `SLUS_202.28`:
//! - `sh2shd/sh2shd_char_jms.c`: `sh2shd_calc_light_position_for_self` (`0x0018ce20`),
//!   `sh2shd_calc_light_position_for_self_spot` (`0x0018cfe0`), `_1193` (`0x002b6500`),
//!   `_1216` (`0x002b6510`).
//! - `sh2shd/sh2shd_shadow_model.c`: `check_self_spot` (`0x001a5df0`), `check_self_para`
//!   (`0x001a5e30`), `sh2shd_add_char` (`0x001a20b0`), `sh2shd_renew_shadow_man` (`0x001a3020`).

mod builder;

use glam::{Vec3, Vec4};

use super::shadow_env::JmsShadowEnv;
use super::volume::PS2_DEFAULT_DROP_SHADOW_LIGHT_DIR;

pub use builder::{
    build_character_shadow_volumes, build_character_shadow_volumes_with_demo_env,
    build_character_shadow_volumes_with_options, CharacterShadowBuildInput,
    CharacterShadowBuildResult, DropShadowBuildOptions,
};

/// Evaluates `sh2gfw_ShadowControl_Main` (`SLUS_202.28` `0x00176ac0`, `GFW/sh2_shadow_main.c:19-40`;
/// `sh2pc.exe` `FUN_005a81a0:2695-2720`): returns `true` when the active room/cutscene uses
/// `shadow_main` (3D stencil shadow volumes) and `false` when it uses `drop_shadow_main`
/// (flat floor drop shadows only).
#[inline]
#[must_use]
pub const fn sh2gfw_use_stencil_shadow(is_dark_room: bool, shadow_dense: i16) -> bool {
    is_dark_room && shadow_dense != 0
}

/// Resolves the PS2 overhead drop-shadow light travel direction from `sh2shd_renew_drop_shadow_man`
/// (`SLUS_202.28` `0x001a4eb0`, `sh2shd/sh2shd_shadow_model.c` lines 1508–1535).
#[must_use]
pub fn sh2shd_drop_shadow_light_dir(demo_id: u32) -> Vec3 {
    let raw = if demo_id == 3 || demo_id == 4 {
        Vec3::new(-2_000.0, 10_000.0, -2_000.0)
    } else {
        Vec3::from_array(PS2_DEFAULT_DROP_SHADOW_LIGHT_DIR)
    };
    raw.normalize()
}

/// Local forward basis vector `_1193` (`0x002b6500`) & `_1216` (`0x002b6510`) = `(0, 0, 1, 0)`.
pub const SELF_SHADOW_FORWARD_VEC: [f32; 4] = [0.0, 0.0, 1.0, 0.0];

/// Pelvis height offset constant in PS2 world mm (`0x44238000` = `654.0`, `0x0018ce20` & `0x0018cfe0`).
pub const SELF_SHADOW_PELVIS_HEIGHT_OFFSET_MM: f32 = 654.0;

/// Fallback Y value when `ground_y_mm == env.height_mm` (`0x3dcccccd` = `0.1`, `0x0018cf90` & `0x0018d13c`).
pub const SELF_SHADOW_EQUAL_HEIGHT_Y_FALLBACK: f32 = f32::from_bits(0x3dcc_cccd);

/// Point-light camera/light opposition dot threshold (`sh2shd_add_char` `0x001a20b0` line 278: `-0.707`).
pub const SELF_SHADOW_CAMERA_DOT_THRESHOLD: f32 = -0.707;

/// Point-light camera proximity threshold in PS2 world mm (`sh2shd_add_char` `0x001a20b0` line 287: `1800.0`).
pub const SELF_SHADOW_CAMERA_DIST_THRESHOLD_MM: f32 = 1800.0;

/// Evaluates `check_self_spot` (`SLUS_202.28` `0x001a5df0`): `true` for shadow modes `6..=8`.
#[must_use]
pub const fn check_self_spot(shadow_mode: i16) -> bool {
    shadow_mode >= 6 && shadow_mode <= 8
}

/// Evaluates `check_self_para` (`SLUS_202.28` `0x001a5e30`): `true` for shadow modes `1..=3`.
#[must_use]
pub const fn check_self_para(shadow_mode: i16) -> bool {
    shadow_mode >= 1 && shadow_mode <= 3
}

/// Extracts the normalized horizontal forward vector `(x, 0, z)` by applying the XZ-only rotation
/// of `root_mat` (part 0) to `_1193` / `_1216` = `(0, 0, 1, 0)` (`0x0018ce88..0x0018cf10`).
#[must_use]
fn extract_root_forward_xz(root_mat: &[[f32; 4]; 4]) -> Vec3 {
    let fwd = Vec3::new(root_mat[2][0], 0.0, root_mat[2][2]);
    let len_sq = fwd.length_squared();
    if len_sq > 1e-8 {
        fwd / len_sq.sqrt()
    } else {
        Vec3::Z
    }
}

/// Evaluates `sh2shd_calc_light_position_for_self` (`SLUS_202.28` `0x0018ce20`, `sh2shd_char_jms.c`).
#[must_use]
pub fn sh2shd_calc_light_position_for_self(
    ground_y_mm: f32,
    root_mat: &[[f32; 4]; 4],
    pelvis_y_mm: f32,
    env: &JmsShadowEnv,
) -> Vec4 {
    let fwd_xz = extract_root_forward_xz(root_mat);
    let mut dist = env.bias_mm
        + ((pelvis_y_mm - ground_y_mm) + SELF_SHADOW_PELVIS_HEIGHT_OFFSET_MM) * env.scale;
    if dist < 0.0 {
        dist = -dist;
    }
    let xz = fwd_xz * dist;
    let y = if ground_y_mm == env.height_mm {
        SELF_SHADOW_EQUAL_HEIGHT_Y_FALLBACK
    } else {
        -env.height_mm
    };
    Vec4::new(xz.x, y, xz.z, 0.0)
}

/// Evaluates `sh2shd_calc_light_position_for_self_spot` (`SLUS_202.28` `0x0018cfe0`, `sh2shd_char_jms.c`).
#[must_use]
pub fn sh2shd_calc_light_position_for_self_spot(
    ground_y_mm: f32,
    root_mat: &[[f32; 4]; 4],
    pelvis_y_mm: f32,
    env: &JmsShadowEnv,
    ground_pos_mm: Vec3,
) -> Vec4 {
    let fwd_xz = extract_root_forward_xz(root_mat);
    let dist = env.bias_mm
        + ((pelvis_y_mm - ground_y_mm) + SELF_SHADOW_PELVIS_HEIGHT_OFFSET_MM) * env.scale;
    let xz = fwd_xz * dist;
    let y = if ground_y_mm == env.height_mm {
        SELF_SHADOW_EQUAL_HEIGHT_Y_FALLBACK
    } else {
        ground_y_mm - env.height_mm
    };
    Vec4::new(xz.x + ground_pos_mm.x, y, xz.z + ground_pos_mm.z, 1.0)
}

/// Evaluates the point-light (`_jms_shadow_env == 5`) camera-behind-James check from
/// `sh2shd_add_char` (`SLUS_202.28` `0x001a20b0` lines 234–291).
#[must_use]
pub fn should_del_jms_upper_body_for_point_light(
    jms_pos_mm: Vec3,
    view_pos_mm: Vec3,
    light_pos_mm: Vec3,
) -> bool {
    let to_cam_xz = Vec3::new(
        view_pos_mm.x - jms_pos_mm.x,
        0.0,
        view_pos_mm.z - jms_pos_mm.z,
    );
    let to_light_xz = Vec3::new(
        light_pos_mm.x - jms_pos_mm.x,
        0.0,
        light_pos_mm.z - jms_pos_mm.z,
    );
    let cam_len = to_cam_xz.length();
    let light_len = to_light_xz.length();
    if cam_len <= 1e-4 || light_len <= 1e-4 {
        return false;
    }
    let dot = (to_cam_xz / cam_len).dot(to_light_xz / light_len);
    dot < SELF_SHADOW_CAMERA_DOT_THRESHOLD
        && (jms_pos_mm - view_pos_mm).length() < SELF_SHADOW_CAMERA_DIST_THRESHOLD_MM
}

#[cfg(test)]
use super::shadow_off::ShadowOffWork;
#[cfg(test)]
use super::volume::ShadowVolumeScratch;
#[cfg(test)]
use builder::DEMO_10_SELF_SPOT_LIGHT_POS_MM;
#[cfg(test)]
use sh2_assets::formats::kg::KgFile;

#[cfg(test)]
#[path = "../self_shadow_tests.rs"]
mod tests;
