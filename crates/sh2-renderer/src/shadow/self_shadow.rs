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

use super::bg_shadow::BG_PARALLEL_VIRTUAL_LIGHT_DIST_MM;
use super::draw_order::JamesSelfShadowExclusion;
use super::shadow_env::{
    sh2shd_get_jms_shadow_env, sh2shd_get_shadow_env_chr, JmsShadowEnv, JmsShadowEnvAction,
    JMS_SHADOW_ENV_DEMO_DEFAULT,
};
use super::shadow_off::ShadowOffWork;
use super::volume::{
    extrude_kg1_stencil_volume_filtered_into, flatten_kg1_drop_shadow_with_options,
    ShadowVolumeScratch, ShadowVolumeVertex, PS2_DEFAULT_DROP_SHADOW_LIGHT_DIR,
};

/// Evaluates `sh2gfw_ShadowControl_Main` (`SLUS_202.28` `0x00176ac0`, `GFW/sh2_shadow_main.c:19-40`;
/// `sh2pc.exe` `FUN_005a81a0:2695-2720`): returns `true` when the active room/cutscene uses
/// `shadow_main` (3D stencil shadow volumes) and `false` when it uses `drop_shadow_main`
/// (flat floor drop shadows only).
///
/// - Daytime / lit rooms (`!is_dark_room`, `sh2gfw_Get_NightOrDay() == 0`): ALWAYS `false`
///   (`drop_shadow_main` only; `stencil_shadow_main` never executes).
/// - Dark rooms with `shadow_dense == 0` (`Get_NowRoomShadowDense()` `0x00250ec0` reading
///   `*(i16*)(DrawEnvData + 0x0E)`, e.g. Eddie Meat Locker `ps189` / `ps193`): `false`
///   (`drop_shadow_main` only; never `.kg2` or stencil volumes).
/// - Dark rooms with `shadow_dense != 0` (`-1`, `1`, `2`): `true` (`shadow_main`).
#[inline]
#[must_use]
pub const fn sh2gfw_use_stencil_shadow(is_dark_room: bool, shadow_dense: i16) -> bool {
    is_dark_room && shadow_dense != 0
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
    /// Optional unit parallel light travel direction for `caller_shadow_type == 4`
    /// (`DrawEnvData +0x0C = 0x01xx`, `map_shadow_light_override(0x0c, 0x5b)`, or
    /// `sh2shd_get_jms_shadow_env(9, 0x48)`). When `None`, `effective_type == 4` suppresses
    /// stencil extrusion rather than extruding as a point light from an OFF `light_pos_mm`.
    pub parallel_light_dir: Option<Vec3>,
    pub drop_light_dir: Vec3,
    /// Vertical floor upward offset subtracted from `ground_y_mm` (`PC_DROP_SHADOW_FLOOR_BIAS_MM`
    /// = `16.0` mm from `sh2pc.exe` `FUN_005a7560:2193` or `DROP_SHADOW_FLOOR_BIAS_MM` = `10.0`).
    pub drop_floor_bias_mm: f32,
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

/// Optional drop-shadow fade & parent-weapon inheritance parameters (`sh2pc.exe` `FUN_005a7560:2202-2252`,
/// `FUN_005aa620:4195-4203`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DropShadowBuildOptions {
    /// Camera-distance fade factor in `[0.3, 1.0]` (`evaluate_drop_shadow_distance_fade`).
    pub alpha_scale: f32,
    /// Optional inherited `(high_y, low_y)` range (for held weapons `0x800..=0x80a` inheriting James).
    pub height_range_override: Option<(f32, f32)>,
}

impl Default for DropShadowBuildOptions {
    fn default() -> Self {
        Self {
            alpha_scale: 1.0,
            height_range_override: None,
        }
    }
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
    build_character_shadow_volumes_with_options(
        input,
        demo_jms_env,
        DropShadowBuildOptions::default(),
        shadow_off,
        scratch,
        stencil_out,
        drop_out,
    )
}

/// Full entry point for [`build_character_shadow_volumes`] accepting both cutscene [`JmsShadowEnv`]
/// and [`DropShadowBuildOptions`] (`alpha_scale` + inherited `(high_y, low_y)` range).
#[allow(clippy::too_many_arguments)]
pub fn build_character_shadow_volumes_with_options(
    input: &CharacterShadowBuildInput<'_>,
    demo_jms_env: Option<JmsShadowEnv>,
    drop_opts: DropShadowBuildOptions,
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
    let mut effective_parallel_dir = input.parallel_light_dir;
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
                Some(JmsShadowEnvAction::HideHeadWithLightDir(dir)) => {
                    shadow_off.del_jms_head(input.chara_id as i16, input.sub_id);
                    effective_parallel_dir = Some(dir);
                }
                Some(JmsShadowEnvAction::DeleteJmsHead) => {
                    shadow_off.del_jms_head(input.chara_id as i16, input.sub_id);
                }
                Some(JmsShadowEnvAction::DisableBgShadowWithLightDir(dir)) => {
                    shadow_off.bg_shadow_off();
                    effective_parallel_dir = Some(dir);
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

    // Parallel directional mode (`effective_type == 4`): derive virtual light position at
    // `chara_pos - dir * 10000.0` (`sh2shd_renew_shadow_man` `0x001a3020:917`), never falling back
    // to an OFF `spot_uniforms.position`!
    let mut missing_parallel_dir = false;
    if effective_type == 4 {
        if let Some(dir) = effective_parallel_dir.filter(|d| d.length_squared() > 1e-6) {
            effective_light_pos =
                input.chara_pos_mm - dir.normalize() * BG_PARALLEL_VIRTUAL_LIGHT_DIST_MM;
        } else {
            missing_parallel_dir = true;
        }
    }

    let mut excluded_parts = Vec::new();
    let shadow_off_suppressed = shadow_off.collect_char_excluded_parts(
        input.chara_id as i16,
        input.sub_id,
        &mut excluded_parts,
    );
    let stencil_suppressed = shadow_off_suppressed || effective_type == 9 || missing_parallel_dir;
    if !shadow_off_suppressed {
        let exclusion = JamesSelfShadowExclusion::for_character(input.chara_id, effective_type);
        for &p in exclusion.excluded_parts() {
            if !excluded_parts.contains(&p) {
                excluded_parts.push(p);
            }
        }
        if !stencil_suppressed {
            extrude_kg1_stencil_volume_filtered_into(
                input.kg,
                input.bone_matrices,
                effective_light_pos,
                extrude_dist,
                &excluded_parts,
                scratch,
                stencil_out,
            );
        }
        // `sh2gfw_ShadowControl_Main` (`0x00176ac0`): `drop_shadow_main` runs independently of
        // stencil shadow lights in daytime and `shadow_dense == 0` rooms (`ps189`/`ps193`), so
        // drop shadows still emit whenever `!shadow_off_suppressed`.
        let drop_verts = flatten_kg1_drop_shadow_with_options(
            input.kg,
            input.bone_matrices,
            input.ground_y_mm,
            input.drop_light_dir,
            Some(input.chara_id),
            input.drama_demo_number,
            &excluded_parts,
            input.drop_floor_bias_mm,
            drop_opts.alpha_scale,
            drop_opts.height_range_override,
        );
        drop_out.extend_from_slice(&drop_verts);
    }

    CharacterShadowBuildResult {
        effective_shadow_type: effective_type,
        extrude_dist_mm: extrude_dist,
        effective_light_pos_mm: effective_light_pos,
        excluded_parts,
        all_parts_suppressed: stencil_suppressed,
    }
}

#[cfg(test)]
#[path = "self_shadow_tests.rs"]
mod tests;
