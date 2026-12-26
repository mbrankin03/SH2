//! PS2 James self-shadow light calculation & unified character shadow-volume builder (`SH2-268`).
//!
//! Ported 1:1 from `SLUS_202.28`:
//! - `sh2shd/sh2shd_char_jms.c`: `sh2shd_calc_light_position_for_self` (`0x0018ce20`),
//!   `sh2shd_calc_light_position_for_self_spot` (`0x0018cfe0`), `_1193` (`0x002b6500`),
//!   `_1216` (`0x002b6510`).
//! - `sh2shd/sh2shd_shadow_model.c`: `check_self_spot` (`0x001a5df0`), `check_self_para`
//!   (`0x001a5e30`), `sh2shd_add_char` (`0x001a20b0` lines 234–291 point-light camera occlusion
//!   upper-body exclusion), `sh2shd_renew_shadow_man` (`0x001a3020`).

use glam::{Vec3, Vec4};
use sh2_assets::formats::kg::KgFile;

use super::draw_order::JamesSelfShadowExclusion;
use super::shadow_env::{
    sh2shd_get_jms_shadow_env, sh2shd_get_shadow_env_chr, JmsShadowEnv, JmsShadowEnvAction,
    JMS_SHADOW_ENV_DEMO_DEFAULT,
};
use super::shadow_off::ShadowOffWork;
use super::volume::{
    extrude_kg1_stencil_volume_filtered_into, flatten_kg1_drop_shadow_with_height_alpha,
    ShadowVolumeScratch, ShadowVolumeVertex, PS2_DEFAULT_DROP_SHADOW_LIGHT_DIR,
};

/// Evaluates `sh2gfw_ShadowControl_Main` (`SLUS_202.28` `0x00176ac0`, `GFW/sh2_shadow_main.c`):
/// returns `true` when the active room/cutscene uses `shadow_main` (3D stencil shadow volumes)
/// and `false` when it uses `drop_shadow_main` (flat floor drop shadows only).
///
/// - Daytime / lit rooms (`!is_dark_room`, `sh2gfw_Get_NightOrDay() == 0`): ALWAYS `false`
///   (`drop_shadow_main` only; `stencil_shadow_main` never executes).
/// - Dark rooms with `shadow_darkness == 0` (`Get_NowRoomShadowDense() == 0`): `false`
///   (`drop_shadow_main` only).
/// - Dark rooms with `shadow_darkness != 0`: `true` (`shadow_main` / `stencil_shadow_main` only).
#[inline]
#[must_use]
pub const fn sh2gfw_use_stencil_shadow(is_dark_room: bool, shadow_darkness: u8) -> bool {
    is_dark_room && shadow_darkness != 0
}

/// Resolves the PS2 overhead drop-shadow light travel direction from `sh2shd_renew_drop_shadow_man`
/// (`SLUS_202.28` `0x001a4eb0`, `sh2shd/sh2shd_shadow_model.c` lines 1508–1535):
/// - Default `_1871` (`0x002b96c0`): light vector `(1000.0, -10000.0, 1000.0)` -> travel direction
///   `(-1000.0, +10000.0, -1000.0)` normalized.
/// - `DramaDemo` `3` or `4` (Angela graveyard, lines 1532–1533: `0x44fa0000` = `2000.0`):
///   light vector `(2000.0, -10000.0, 2000.0)` -> travel direction `(-2000.0, +10000.0, -2000.0)` normalized.
#[must_use]
pub fn sh2shd_drop_shadow_light_dir(demo_id: u32) -> Vec3 {
    let raw = if demo_id == 3 || demo_id == 4 {
        Vec3::new(-2_000.0, 10_000.0, -2_000.0)
    } else {
        Vec3::from_array(PS2_DEFAULT_DROP_SHADOW_LIGHT_DIR)
    };
    raw.normalize()
}

/// Hardcoded `DramaDemo #10` (`0x0a`) self-spot light position override from `sh2shd_renew_shadow_man`
/// (`SLUS_202.28` `0x001a3020` lines 730–733: `0xc7641300` = `-58387.0`, `0xc4bb8000` = `-1500.0`,
/// `0x4696fc00` = `19326.0`).
const DEMO_10_SELF_SPOT_LIGHT_POS_MM: Vec3 = Vec3::new(
    f32::from_bits(0xc764_1300),
    f32::from_bits(0xc4bb_8000),
    f32::from_bits(0x4696_fc00),
);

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
    // Applying zero-translation, zero-Y matrix to (0, 0, 1, 0) yields column 2's (x, 0, z).
    let fwd = Vec3::new(root_mat[2][0], 0.0, root_mat[2][2]);
    let len_sq = fwd.length_squared();
    if len_sq > 1e-8 {
        fwd / len_sq.sqrt()
    } else {
        Vec3::Z
    }
}

/// Evaluates `sh2shd_calc_light_position_for_self` (`SLUS_202.28` `0x0018ce20`, `sh2shd_char_jms.c`).
///
/// Computes the parallel self-shadow light offset vector `(x, y, z, 0.0)` from:
/// - `ground_y_mm`: ground height under character (`param_1`)
/// - `root_mat`: character part `0` world matrix (`shCharacterGetPartsMatrixForShadow(..., 0)`)
/// - `pelvis_y_mm`: character part `3` world Y translation (`shCharacterGetPartsMatrixForShadow(..., 3)[3][1]`)
/// - `env`: [`JmsShadowEnv`] (`bias_mm`, `height_mm`, `scale`)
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
///
/// Computes the world-space spotlight self-shadow light position `(x, y, z, 1.0)` from:
/// - `ground_y_mm`: ground height under character (`param_1`)
/// - `root_mat`: character part `0` world matrix
/// - `pelvis_y_mm`: character part `3` world Y translation
/// - `env`: [`JmsShadowEnv`]
/// - `ground_pos_mm`: character ground contact position (`param_6`)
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
///
/// Returns `true` when the camera and light sit on opposite sides of James in XZ (`dot < -0.707`)
/// and the camera is within `1800.0` mm, triggering `sh2shd_del_jms_upper_body`.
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

/// Inputs for building a character's PS2 stencil and/or drop shadow vertices (`SH2-268`).
pub struct CharacterShadowBuildInput<'a> {
    pub kg: &'a KgFile,
    pub bone_matrices: &'a [[[f32; 4]; 4]],
    pub chara_id: u16,
    pub sub_id: i16,
    pub stage_id: i16,
    pub room_id: i16,
    pub caller_shadow_type: i16,
    pub drama_demo_number: u32,
    pub event_progress: i32,
    pub jms_spot_on: bool,
    pub chara_pos_mm: Vec3,
    pub ground_y_mm: f32,
    pub view_pos_mm: Vec3,
    pub light_pos_mm: Vec3,
    pub drop_light_dir: Vec3,
}

/// Result of [`build_character_shadow_volumes`], reporting the resolved shadow mode, light position,
/// and excluded parts alongside populated stencil and drop-shadow vertex buffers.
#[derive(Debug, Clone, PartialEq)]
pub struct CharacterShadowBuildResult {
    pub effective_shadow_type: i16,
    pub extrude_dist_mm: f32,
    pub effective_light_pos_mm: Vec3,
    pub excluded_parts: Vec<u16>,
    pub all_parts_suppressed: bool,
}

/// Builds a character's `.kg1` stencil shadow volume and height-faded floor drop shadow using the
/// full PS2 `sh2shd` rule stack:
/// 1. `ShadowOffWork` (`sh2shd_shadow_off` / `sh2shd_demo_shadow_off`)
/// 2. `sh2shd_get_shadow_env_chr` (`0x0027e7c0`) extrusion distance
/// 3. `sh2shd_get_jms_shadow_env` (`0x0027f1b0`) & `JamesSelfShadowExclusion` (`0x001a5e60`/`0x001a5f60`)
/// 4. `sh2shd_calc_light_position_for_self(_spot)` (`0x0018ce20`/`0x0018cfe0`)
/// 5. `flatten_kg1_drop_shadow_with_height_alpha` (`sh2shd_get_height_for_alpha` `0x0018dc50`)
pub fn build_character_shadow_volumes(
    input: &CharacterShadowBuildInput<'_>,
    shadow_off: &mut ShadowOffWork,
    scratch: &mut ShadowVolumeScratch,
    stencil_out: &mut Vec<ShadowVolumeVertex>,
    drop_out: &mut Vec<ShadowVolumeVertex>,
) -> CharacterShadowBuildResult {
    build_character_shadow_volumes_with_demo_env(
        input,
        None,
        shadow_off,
        scratch,
        stencil_out,
        drop_out,
    )
}

/// Extended entry point for [`build_character_shadow_volumes`] accepting an optional cutscene
/// [`JmsShadowEnv`] from `sh2shd_get_demo_jms_shadow_env` (`0x0027f600`) so `sh2shd_renew_shadow_man`
/// (`0x001a3020` lines 718–736 & 804–847) evaluates `sh2shd_calc_light_position_for_self_spot`
/// (modes `6..=8`, including `demo_id == 10`) and `sh2shd_calc_light_position_for_self` (modes
/// `1..=3`) identically during dark-room cutscenes (`drama_demo_number > 0`).
pub fn build_character_shadow_volumes_with_demo_env(
    input: &CharacterShadowBuildInput<'_>,
    demo_jms_env: Option<JmsShadowEnv>,
    shadow_off: &mut ShadowOffWork,
    scratch: &mut ShadowVolumeScratch,
    stencil_out: &mut Vec<ShadowVolumeVertex>,
    drop_out: &mut Vec<ShadowVolumeVertex>,
) -> CharacterShadowBuildResult {
    let is_james = (0x100..=0x103).contains(&input.chara_id);
    let chr_env = sh2shd_get_shadow_env_chr(
        input.stage_id,
        input.room_id,
        input.chara_id,
        input.chara_pos_mm,
        input.jms_spot_on,
    );
    let mut effective_type = input.caller_shadow_type;
    let mut effective_light_pos = input.light_pos_mm;
    let mut extrude_dist = chr_env.dist_mm;

    if is_james {
        let resolved_jms_env = if input.drama_demo_number == 0 {
            let (jms_env, action) = sh2shd_get_jms_shadow_env(
                input.stage_id,
                input.room_id,
                input.caller_shadow_type,
                input.chara_pos_mm,
                input.view_pos_mm,
                input.event_progress,
                input.jms_spot_on,
            );
            if jms_env.shadow_type != -1 {
                effective_type = jms_env.shadow_type;
            }
            match action {
                Some(JmsShadowEnvAction::HideHeadWithLightDir(_))
                | Some(JmsShadowEnvAction::DeleteJmsHead) => {
                    shadow_off.del_jms_head(input.chara_id as i16, input.sub_id);
                }
                Some(JmsShadowEnvAction::DisableBgShadowWithLightDir(_)) => {
                    shadow_off.bg_shadow_off();
                }
                None => {}
            }
            if effective_type == 5
                && should_del_jms_upper_body_for_point_light(
                    input.chara_pos_mm,
                    input.view_pos_mm,
                    input.light_pos_mm,
                )
            {
                shadow_off.del_jms_upper_body(input.chara_id as i16, input.sub_id);
            }
            jms_env
        } else {
            let env = demo_jms_env.unwrap_or(JMS_SHADOW_ENV_DEMO_DEFAULT);
            if env.shadow_type != -1 {
                effective_type = env.shadow_type;
            }
            env
        };

        let root_mat = input
            .bone_matrices
            .first()
            .copied()
            .unwrap_or(glam::Mat4::IDENTITY.to_cols_array_2d());
        let pelvis_y = input
            .bone_matrices
            .get(3)
            .map_or(input.ground_y_mm - 900.0, |m| m[3][1]);
        if check_self_spot(effective_type) {
            if input.drama_demo_number == 10 {
                effective_light_pos = DEMO_10_SELF_SPOT_LIGHT_POS_MM;
            } else {
                let spot_pos = sh2shd_calc_light_position_for_self_spot(
                    input.ground_y_mm,
                    &root_mat,
                    pelvis_y,
                    &resolved_jms_env,
                    Vec3::new(
                        input.chara_pos_mm.x,
                        input.ground_y_mm,
                        input.chara_pos_mm.z,
                    ),
                );
                effective_light_pos = spot_pos.truncate();
            }
            extrude_dist = 6000.0; // sh2shd_renew_shadow_man line 735
        } else if check_self_para(effective_type) {
            let offset = sh2shd_calc_light_position_for_self(
                input.ground_y_mm,
                &root_mat,
                pelvis_y,
                &resolved_jms_env,
            );
            effective_light_pos = Vec3::new(
                input.chara_pos_mm.x + offset.x,
                input.ground_y_mm + 100.0 + offset.y,
                input.chara_pos_mm.z + offset.z,
            );
        }
    }

    let mut excluded_parts = Vec::new();
    let all_suppressed = effective_type == 9
        || shadow_off.collect_char_excluded_parts(
            input.chara_id as i16,
            input.sub_id,
            &mut excluded_parts,
        );
    if !all_suppressed {
        let exclusion = JamesSelfShadowExclusion::for_character(input.chara_id, effective_type);
        for &p in exclusion.excluded_parts() {
            if !excluded_parts.contains(&p) {
                excluded_parts.push(p);
            }
        }
        extrude_kg1_stencil_volume_filtered_into(
            input.kg,
            input.bone_matrices,
            effective_light_pos,
            extrude_dist,
            &excluded_parts,
            scratch,
            stencil_out,
        );
        let drop_verts = flatten_kg1_drop_shadow_with_height_alpha(
            input.kg,
            input.bone_matrices,
            input.ground_y_mm,
            input.drop_light_dir,
            Some(input.chara_id),
            input.drama_demo_number,
            &excluded_parts,
        );
        drop_out.extend_from_slice(&drop_verts);
    }

    CharacterShadowBuildResult {
        effective_shadow_type: effective_type,
        extrude_dist_mm: extrude_dist,
        effective_light_pos_mm: effective_light_pos,
        excluded_parts,
        all_parts_suppressed: all_suppressed,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shadow::shadow_env::JMS_SHADOW_ENV_DEFAULT;

    #[test]
    fn self_shadow_light_positions_match_slus_0018ce20_and_0018cfe0() {
        let root = glam::Mat4::IDENTITY.to_cols_array_2d();
        // Ground at y = 0.0, pelvis at y = -900.0, default env (bias=200, height=1500, scale=1):
        // dist = 200 + ((-900 - 0) + 654) * 1.0 = -46.0
        // For self (parallel): abs(-46.0) = 46.0, y = -1500.0, w = 0.0
        let para = sh2shd_calc_light_position_for_self(0.0, &root, -900.0, &JMS_SHADOW_ENV_DEFAULT);
        assert!((para.x - 0.0).abs() < 1e-4);
        assert!((para.y - (-1500.0)).abs() < 1e-4);
        assert!((para.z - 46.0).abs() < 1e-4);
        assert_eq!(para.w, 0.0);

        // For self_spot: signed dist = -46.0, added to ground_pos (1000, 0, 2000), y = 0 - 1500, w = 1.0
        let spot = sh2shd_calc_light_position_for_self_spot(
            0.0,
            &root,
            -900.0,
            &JMS_SHADOW_ENV_DEFAULT,
            Vec3::new(1000.0, 0.0, 2000.0),
        );
        assert!((spot.x - 1000.0).abs() < 1e-4);
        assert!((spot.y - (-1500.0)).abs() < 1e-4);
        assert!((spot.z - 1954.0).abs() < 1e-4);
        assert_eq!(spot.w, 1.0);

        // Equal-height fallback (ground_y == env.height_mm -> y = 0.1)
        let eq = sh2shd_calc_light_position_for_self(1500.0, &root, 600.0, &JMS_SHADOW_ENV_DEFAULT);
        assert!((eq.y - 0.1).abs() < 1e-6);
    }

    #[test]
    fn self_shadow_mode_checks_and_point_light_camera_occlusion_match_slus() {
        assert!(check_self_para(1) && check_self_para(2) && check_self_para(3));
        assert!(!check_self_para(0) && !check_self_para(4));
        assert!(check_self_spot(6) && check_self_spot(7) && check_self_spot(8));
        assert!(!check_self_spot(5) && !check_self_spot(9));

        // Camera behind James (-Z, dist 1200 < 1800) and light in front (+Z) -> dot = -1.0 < -0.707
        assert!(should_del_jms_upper_body_for_point_light(
            Vec3::ZERO,
            Vec3::new(0.0, 0.0, -1200.0),
            Vec3::new(0.0, 0.0, 2000.0),
        ));
        // Camera too far (2200 >= 1800) -> false
        assert!(!should_del_jms_upper_body_for_point_light(
            Vec3::ZERO,
            Vec3::new(0.0, 0.0, -2200.0),
            Vec3::new(0.0, 0.0, 2000.0),
        ));
    }

    #[test]
    fn shadow_control_main_and_drop_light_dir_match_slus_00176ac0_and_001a4eb0() {
        // `sh2gfw_ShadowControl_Main` (`0x00176ac0`): lit rooms (`!is_dark_room`) and
        // `shadow_darkness == 0` rooms MUST use `drop_shadow_main` only (never stencil).
        assert!(!sh2gfw_use_stencil_shadow(false, 0));
        assert!(!sh2gfw_use_stencil_shadow(false, 1));
        assert!(!sh2gfw_use_stencil_shadow(true, 0));
        assert!(sh2gfw_use_stencil_shadow(true, 1));
        assert!(sh2gfw_use_stencil_shadow(true, 2));

        // `sh2shd_renew_drop_shadow_man` (`0x001a4eb0` / `_1871` `0x002b96c0`):
        let default_dir = sh2shd_drop_shadow_light_dir(0);
        let expected_default = Vec3::new(-1_000.0, 10_000.0, -1_000.0).normalize();
        assert!((default_dir - expected_default).length() < 1e-6);

        // Angela graveyard (`demo_id == 3 | 4`): `0x44fa0000` = `2000.0` X/Z override.
        let grave_dir = sh2shd_drop_shadow_light_dir(3);
        let expected_grave = Vec3::new(-2_000.0, 10_000.0, -2_000.0).normalize();
        assert!((grave_dir - expected_grave).length() < 1e-6);
        assert!((sh2shd_drop_shadow_light_dir(4) - expected_grave).length() < 1e-6);
    }

    #[test]
    fn cutscene_demo10_self_spot_uses_slus_001a3020_hardcoded_light_pos() {
        let empty_kg = KgFile {
            header_flags: 0,
            header_type: 0,
            parts: Vec::new(),
        };
        let mut shadow_off = ShadowOffWork::default();
        let mut scratch = ShadowVolumeScratch::default();
        let mut stencil_out = Vec::new();
        let mut drop_out = Vec::new();
        let demo_env = super::super::shadow_env::sh2shd_get_demo_jms_shadow_env(10, 0.0, 0.0);
        let input = CharacterShadowBuildInput {
            kg: &empty_kg,
            bone_matrices: &[],
            chara_id: 0x103,
            sub_id: 0,
            stage_id: 9,
            room_id: 1,
            caller_shadow_type: demo_env.shadow_type,
            drama_demo_number: 10,
            event_progress: 0,
            jms_spot_on: true,
            chara_pos_mm: Vec3::ZERO,
            ground_y_mm: 0.0,
            view_pos_mm: Vec3::ZERO,
            light_pos_mm: Vec3::ZERO,
            drop_light_dir: sh2shd_drop_shadow_light_dir(10),
        };
        let res = build_character_shadow_volumes_with_demo_env(
            &input,
            Some(demo_env),
            &mut shadow_off,
            &mut scratch,
            &mut stencil_out,
            &mut drop_out,
        );
        assert_eq!(res.effective_shadow_type, 6);
        assert!((res.extrude_dist_mm - 6000.0).abs() < 1e-4);
        assert!((res.effective_light_pos_mm - DEMO_10_SELF_SPOT_LIGHT_POS_MM).length() < 1e-3);
    }
}
