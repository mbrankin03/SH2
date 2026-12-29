//! Unified character `.kg1` stencil & drop-shadow volume builder (`sh2shd_renew_shadow_man`
//! `0x001a3020`, `sh2pc.exe` `FUN_005a69f0` `0x005a69f0`, `FUN_005aaf60`, `FUN_005ac570`,
//! `FUN_005abb00`, `FUN_005ad010`, `SH2-268`, `SH2-440`).

use glam::Vec3;
use sh2_assets::formats::kg::KgFile;

use super::super::bg_extrude::SHADOW_ENV_FLAG_SUPPRESS;
use super::super::bg_shadow::BG_PARALLEL_VIRTUAL_LIGHT_DIST_MM;
use super::super::draw_order::JamesSelfShadowExclusion;
use super::super::drop_override::apply_renew_shadow_man_light_adjustments;
use super::super::shadow_env::{
    apply_pc_char_shadow_light_override, is_pc_gameplay_char_shadow_suppressed,
    sh2shd_get_demo_shadow_env_for_char_full, sh2shd_get_jms_shadow_env,
    sh2shd_get_shadow_env_chr_full, CharShadowLightOverride, CharShadowLightState, DropShadowEnv,
    JmsShadowEnv, JmsShadowEnvAction, JMS_SHADOW_ENV_DEMO_DEFAULT,
};
use super::super::shadow_off::ShadowOffWork;
use super::super::volume::{
    extrude_kg1_self_parallel_planar_volume_into, extrude_kg1_stencil_volume_with_spot_cull_into,
    flatten_kg1_drop_shadow_with_plane, ChrSpotCullContext, ShadowVolumeScratch,
    ShadowVolumeVertex,
};
use super::{
    check_self_para, check_self_spot, sh2shd_calc_light_position_for_self,
    sh2shd_calc_light_position_for_self_spot, should_del_jms_upper_body_for_point_light,
};

/// Hardcoded `DramaDemo #10` (`0x0a`) self-spot light position override from `sh2shd_renew_shadow_man`
/// (`SLUS_202.28` `0x001a3020` lines 730–733: `-58387.0, -1500.0, 19326.0`).
pub(super) const DEMO_10_SELF_SPOT_LIGHT_POS_MM: Vec3 = Vec3::new(
    f32::from_bits(0xc764_1300),
    f32::from_bits(0xc4bb_8000),
    f32::from_bits(0x4696_fc00),
);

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
    /// Optional unit parallel light travel direction for `caller_shadow_type == 4`.
    pub parallel_light_dir: Option<Vec3>,
    pub drop_light_dir: Vec3,
    /// Vertical floor upward offset subtracted from `ground_y_mm` (`DROP_SHADOW_FLOOR_BIAS_MM`
    /// = `10.0` mm PS2 baseline, `0x001a4eb0`).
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

/// Optional drop-shadow fade, tilted ground-normal, `DropShadowEnv`, and `sh2shd_renew_shadow_man`
/// parameters (`SLUS_202.28` `0x001a3020` / `sh2pc.exe` `FUN_005a69f0`, `FUN_005a7560`, `FUN_004445c0`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DropShadowBuildOptions {
    /// Camera-distance fade factor in `[0.3, 1.0]` (`evaluate_drop_shadow_distance_fade`).
    pub alpha_scale: f32,
    /// Optional inherited `(high_y, low_y)` range (for held weapons `0x800..=0x80a` inheriting James).
    pub height_range_override: Option<(f32, f32)>,
    /// Floor surface normal sampled from `.cld` (`Vec3::NEG_Y` for flat horizontal floor).
    pub ground_normal: Vec3,
    /// Optional retail [`DropShadowEnv`] (`param1`, `radius_or_alpha`) evaluated via `FUN_004445c0`.
    pub drop_env: Option<DropShadowEnv>,
    /// Live cutscene frame (for `FUN_005ac570` and `FUN_005ad010` when `drama_demo_number > 0`).
    pub demo_frame: f32,
    /// Active spotlight forward direction (for `get_spot_camera_angle` in `sh2shd_renew_shadow_man`).
    pub spot_light_dir: Vec3,
    /// Active spotlight outer cone cosine (`spot_uniforms.color_outer[3]`) for `FUN_00444960`
    /// `.kg1` per-part/strip culling (`SH2-445`).
    pub spot_outer_cos: f32,
    /// When `true` (`NativeEnhanced` only), rejects `.kg1` parts/strips strictly behind the
    /// spotlight plane (`proj < -radius`) even when `env.flag == 999` (e.g. `ps97` `0xb:0x61`,
    /// `SH2-445`). Strictly `false` in `Ps2Authentic` / `EnhancedEdition`.
    pub cull_behind_hemisphere_when_forced: bool,
    /// `true` when `input.light_pos_mm` came from a valid room point light, BG spotlight, or
    /// map override (never James's chest pocket). When `false` and `is_james` enters mode `5`
    /// without an explicit override, stencil extrusion is suppressed (`effective_type = 9`, `SH2-445`).
    pub has_valid_point_light: bool,
    /// Point-light far radius in PS2 mm (for `FUN_005a69f0` `light_far * 1.2` extrusion).
    pub point_light_far_mm: Option<f32>,
    /// Whether the active room is dark (`sh2gfw_Get_NightOrDay() != 0`, for `FUN_005abb00`).
    pub is_dark_room: bool,
}

impl Default for DropShadowBuildOptions {
    fn default() -> Self {
        Self {
            alpha_scale: 1.0,
            height_range_override: None,
            ground_normal: Vec3::NEG_Y,
            drop_env: None,
            demo_frame: 0.0,
            spot_light_dir: Vec3::Z,
            spot_outer_cos: std::f32::consts::FRAC_1_SQRT_2,
            cull_behind_hemisphere_when_forced: false,
            has_valid_point_light: true,
            point_light_far_mm: None,
            is_dark_room: true,
        }
    }
}

/// Builds a character's `.kg1` stencil shadow volume and height-faded floor drop shadow.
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

/// Extended entry point accepting an optional cutscene [`JmsShadowEnv`].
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
/// and [`DropShadowBuildOptions`].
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
    let is_weapon = (0x800..=0x80a).contains(&input.chara_id);
    if input.drama_demo_number == 0
        && is_pc_gameplay_char_shadow_suppressed(
            input.stage_id,
            input.room_id,
            input.chara_id,
            input.chara_pos_mm,
            input.view_pos_mm,
            drop_opts.is_dark_room,
            drop_opts.ground_normal,
        )
    {
        return CharacterShadowBuildResult {
            effective_shadow_type: 9,
            extrude_dist_mm: 0.0,
            effective_light_pos_mm: input.light_pos_mm,
            excluded_parts: Vec::new(),
            all_parts_suppressed: true,
        };
    }

    let (chr_env, chr_light_ov) = if input.drama_demo_number > 0 {
        sh2shd_get_demo_shadow_env_for_char_full(
            input.drama_demo_number as i32,
            input.room_id,
            input.chara_id,
            drop_opts.demo_frame,
            input.view_pos_mm,
        )
    } else {
        sh2shd_get_shadow_env_chr_full(
            input.stage_id,
            input.room_id,
            input.chara_id,
            input.chara_pos_mm,
            input.view_pos_mm,
            input.light_pos_mm,
            input.jms_spot_on,
        )
    };
    let mut effective_type = input.caller_shadow_type;
    let mut effective_light_pos = input.light_pos_mm;
    let mut effective_parallel_dir = input.parallel_light_dir;
    let mut extrude_dist = chr_env.dist_mm;
    let mut point_far_mm = drop_opts.point_light_far_mm;
    let mut has_valid_point_light = drop_opts.has_valid_point_light || point_far_mm.is_some();
    if is_weapon && check_self_spot(effective_type) {
        // `sh2pc.exe` `FUN_005a69f0:1892-1910`: held weapons (`0x800..=0x80a`) in self-spot
        // modes (`6..=8`) inherit James's resolved `DAT_01dbbd00` light position and `6000.0` mm
        // extrusion distance (`local_dc = 6000.0`).
        extrude_dist = 6000.0;
    }

    if let Some(ov) = chr_light_ov {
        match ov {
            CharShadowLightOverride::PosAndDir {
                position_mm,
                direction,
            } => {
                effective_light_pos = position_mm;
                effective_parallel_dir = Some(direction);
                has_valid_point_light = true;
            }
            CharShadowLightOverride::SetLightY(y) => effective_light_pos.y = y,
            CharShadowLightOverride::OffsetLightXy(dx, dy) => {
                effective_light_pos.x += dx;
                effective_light_pos.y += dy;
            }
            CharShadowLightOverride::SetPointFar(far) => {
                point_far_mm = Some(far);
            }
        }
    }

    let mut pc_override_state = CharShadowLightState {
        shadow_type: effective_type,
        light_pos_mm: effective_light_pos,
        parallel_light_dir: effective_parallel_dir,
        disable_bg_shadow: false,
    };
    apply_pc_char_shadow_light_override(
        &mut pc_override_state,
        input.chara_id,
        input.chara_pos_mm,
        input.view_pos_mm,
        input.drama_demo_number,
        drop_opts.demo_frame,
        input.stage_id,
        input.room_id,
        input.jms_spot_on,
    );
    effective_type = pc_override_state.shadow_type;
    effective_light_pos = pc_override_state.light_pos_mm;
    effective_parallel_dir = pc_override_state.parallel_light_dir;
    if pc_override_state.disable_bg_shadow {
        shadow_off.bg_shadow_off();
    }

    let mut self_parallel_offset: Option<Vec3> = None;

    if is_james {
        let resolved_jms_env = if input.drama_demo_number == 0 {
            let (jms_env, action) = sh2shd_get_jms_shadow_env(
                input.stage_id,
                input.room_id,
                effective_type,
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
                Some(JmsShadowEnvAction::OverridePointLight {
                    position_mm,
                    direction,
                }) => {
                    effective_light_pos = position_mm;
                    has_valid_point_light = true;
                    if let Some(d) = direction {
                        effective_parallel_dir = Some(d);
                    }
                }
                None => {}
            }
            if effective_type == 5
                && should_del_jms_upper_body_for_point_light(
                    input.chara_pos_mm,
                    input.view_pos_mm,
                    effective_light_pos,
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
            self_parallel_offset = Some(offset.truncate());
            effective_light_pos = Vec3::new(
                input.chara_pos_mm.x + offset.x,
                input.ground_y_mm + 100.0 + offset.y,
                input.chara_pos_mm.z + offset.z,
            );
        }
    }

    apply_renew_shadow_man_light_adjustments(
        effective_type,
        input.chara_id,
        input.stage_id,
        input.room_id,
        input.drama_demo_number,
        input.chara_pos_mm,
        input.view_pos_mm,
        drop_opts.spot_light_dir,
        point_far_mm,
        &mut effective_light_pos,
        &mut extrude_dist,
    );

    // `SLUS_202.28` `sh2gfw_set_JmsLIGHT` (`0x00130050:572`) calls `LightDelete(0)` before
    // `Store_ShadowLight`; suppress James (`effective_type = 9`) if room rules switched him to
    // point-light mode `5` without a valid room point light or explicit override (`SH2-445`).
    if is_james && effective_type == 5 && !has_valid_point_light {
        effective_type = 9;
    }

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
    let chr_env_suppressed = chr_env.flag == SHADOW_ENV_FLAG_SUPPRESS;
    // `sh2pc.exe` `FUN_005a69f0:2061-2065`: in self-parallel modes (`1..=3`), held weapons
    // (`0x800..=0x80a`) only emit stencil shadows when `shadow_type == 1 || shadow_type == 3`
    // (skipping mode `2`, where James's upper body is excluded from self-parallel casting).
    let weapon_self_para_suppressed = is_weapon && effective_type == 2;
    let stencil_suppressed = shadow_off_suppressed
        || chr_env_suppressed
        || effective_type == 9
        || missing_parallel_dir
        || weapon_self_para_suppressed;
    if !shadow_off_suppressed {
        let exclusion = JamesSelfShadowExclusion::for_character(input.chara_id, effective_type);
        for &p in exclusion.excluded_parts() {
            if !excluded_parts.contains(&p) {
                excluded_parts.push(p);
            }
        }
        if !stencil_suppressed {
            if let Some(offset) = self_parallel_offset {
                extrude_kg1_self_parallel_planar_volume_into(
                    input.kg,
                    input.bone_matrices,
                    offset,
                    input.ground_y_mm + 100.0,
                    &excluded_parts,
                    scratch,
                    stencil_out,
                );
            } else {
                let spot_cull = (effective_type == 0).then_some(ChrSpotCullContext {
                    light_dir: drop_opts.spot_light_dir,
                    spot_outer_cos: drop_opts.spot_outer_cos,
                    env_flag: chr_env.flag,
                    cull_behind_hemisphere_when_forced: drop_opts
                        .cull_behind_hemisphere_when_forced,
                });
                extrude_kg1_stencil_volume_with_spot_cull_into(
                    input.kg,
                    input.bone_matrices,
                    effective_light_pos,
                    extrude_dist,
                    &excluded_parts,
                    spot_cull,
                    scratch,
                    stencil_out,
                );
            }
        }
        let drop_verts = flatten_kg1_drop_shadow_with_plane(
            input.kg,
            input.bone_matrices,
            Vec3::new(
                input.chara_pos_mm.x,
                input.ground_y_mm,
                input.chara_pos_mm.z,
            ),
            drop_opts.ground_normal,
            input.drop_light_dir,
            Some(input.chara_id),
            input.drama_demo_number,
            &excluded_parts,
            input.drop_floor_bias_mm,
            drop_opts.alpha_scale,
            drop_opts.height_range_override,
            drop_opts.drop_env,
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
