//! Multi-character `.kg1` stencil & drop-shadow extrusion (`sh2shd_add_char` `0x001a20b0`,
//! `sh2shd_exe_drop_shadow` `0x001a4890`, `SH2-397`).
//!
//! Handles the active player (James/Maria), companion Maria (`0x0105`), active enemies
//! (`0x0200..=0x020a`), live campaign NPCs (`0x0104..=0x0108`), and cutscene DramaDemo actors
//! within the PS2 16-caster limit (`_DAT_011254be < 0x10`).

use glam::{Mat4, Vec3};
use sh2_assets::formats::kg::KgFile;
use sh2_core::lighting::DrawEnvData;
use sh2_renderer::shadow::{
    build_character_shadow_volumes_with_options, compute_drop_shadow_height_range,
    evaluate_drop_shadow_distance_fade, is_drop_shadow_caster_allowed,
    resolve_character_shadow_light, resolve_cutscene_drop_shadow_override,
    resolve_gameplay_drop_shadow_override, sh2shd_get_demo_jms_shadow_env,
    CharacterShadowBuildInput, CharacterShadowBuildResult, CharacterShadowLightInput,
    DropShadowBuildOptions, DropShadowEnv, ShadowOffWork, ShadowVolumeScratch, ShadowVolumeVertex,
    DROP_SHADOW_FLOOR_BIAS_MM, PC_DROP_SHADOW_FLOOR_BIAS_MM,
};

use crate::state::AppState;

/// Maximum simultaneous character `.kg1` shadow casters per frame on PS2
/// (`SLUS_202.28` `sh2shd_add_char` `0x001a20b0:298`: `if (_DAT_011254be < 0x10)`).
pub(super) const MAX_PS2_SHADOW_CHAR_CASTERS: usize = 16;

/// Converts row-major `(world_mat, pose_scratch[i])` into column-major world bone transforms
/// matching `extrude_kg1_stencil_volume_filtered_into` & `compute_drop_shadow_height_range`.
pub(super) fn build_world_bone_matrices_col_major(
    pos: Vec3,
    yaw: f32,
    pose_scratch: &[[[f32; 4]; 4]],
    out: &mut Vec<[[f32; 4]; 4]>,
) {
    let (s, c_yaw) = yaw.sin_cos();
    let world_row = [
        [c_yaw, 0.0, s, pos.x],
        [0.0, 1.0, 0.0, pos.y],
        [-s, 0.0, c_yaw, pos.z],
        [0.0, 0.0, 0.0, 1.0],
    ];
    build_world_bone_matrices_from_row_major(&world_row, pose_scratch, out);
}

/// Converts a prebuilt row-major world matrix + `pose_scratch[i]` into column-major world bone
/// transforms.
pub(super) fn build_world_bone_matrices_from_row_major(
    world_row: &[[f32; 4]; 4],
    pose_scratch: &[[[f32; 4]; 4]],
    out: &mut Vec<[[f32; 4]; 4]>,
) {
    out.clear();
    let world_col = Mat4::from_cols_array_2d(world_row).transpose();
    out.reserve(pose_scratch.len());
    for local_row in pose_scratch {
        let local_col = Mat4::from_cols_array_2d(local_row).transpose();
        out.push((world_col * local_col).to_cols_array_2d());
    }
}

/// Converts row-major `(skin_scratch[i], initial_matrices[i])` into column-major world bone
/// transforms (`world_bone = skin * initial`, cancelling `inv_initial_matrices`) for held weapons
/// (`0x800..=0x80a`, `shUpdateWeaponMatrixAfterAnime` `0x00120120`, `SH2-444`).
pub(super) fn build_weapon_world_bone_matrices_col_major(
    skin_scratch: &[[[f32; 4]; 4]],
    initial_matrices: &[[[f32; 4]; 4]],
    out: &mut Vec<[[f32; 4]; 4]>,
) {
    out.clear();
    out.reserve(skin_scratch.len());
    for (i, skin_row) in skin_scratch.iter().enumerate() {
        let skin_col = Mat4::from_cols_array_2d(skin_row).transpose();
        let init_col = initial_matrices
            .get(i)
            .map_or(Mat4::IDENTITY, |m| Mat4::from_cols_array_2d(m).transpose());
        out.push((skin_col * init_col).to_cols_array_2d());
    }
}

/// Shared frame parameters passed to [`append_character_caster`].
pub(super) struct CasterFrameParams {
    pub stage_id: i16,
    pub room_id: i16,
    pub demo_id: u32,
    pub demo_frame: f32,
    pub angela_z_mm: f32,
    pub event_progress: i32,
    pub is_dark_room: bool,
    pub use_stencil_shadow: bool,
    pub draw_env: Option<DrawEnvData>,
    pub jms_spot_on: bool,
    pub has_active_spotlight_cone: bool,
    pub bg_spot_active: bool,
    pub view_pos_mm: Vec3,
    pub light_pos_mm: Vec3,
    pub spot_light_dir: Vec3,
    pub spot_outer_cos: f32,
    pub use_pc_drop_bias: bool,
    pub cull_behind_hemisphere_force_draw: bool,
    pub drop_light_dir: Vec3,
    pub drop_env: DropShadowEnv,
}

/// Cached parent James shadow parameters inherited by held weapon actors (`0x800..=0x80a`):
/// - Drop-shadow floor plane, light dir, `(high_y, low_y)`, and distance fade
///   (`sh2pc.exe` `FUN_005a7560:2228-2252`, `FUN_005aa620:4195-4203`),
/// - Stencil resolved `effective_shadow_type`, self-spot / self-parallel light position
///   `DAT_01dbbd00`, and point-light far distance (`sh2pc.exe` `FUN_005a69f0:1892-1908, 2033-2044`,
///   `SH2-444`, `SH2-445`).
#[derive(Clone, Copy)]
pub(super) struct InheritedJmsShadow {
    pub ground_y_mm: f32,
    pub ground_normal: Vec3,
    pub light_dir: Vec3,
    pub alpha_scale: f32,
    pub height_range: Option<(f32, f32)>,
    pub stencil_shadow_type: i16,
    pub stencil_light_pos_mm: Vec3,
    pub stencil_point_light_far_mm: Option<f32>,
    pub stencil_has_valid_point_light: bool,
}

/// Evaluates [`build_character_shadow_volumes_with_options`] for a single character caster
/// (`sh2shd_add_char` `0x001a20b0`) and appends its stencil & drop shadow vertices into the
/// shared frame buffers.
#[allow(clippy::too_many_arguments)]
pub(super) fn append_character_caster(
    kg: &KgFile,
    bone_matrices: &[[[f32; 4]; 4]],
    chara_id: u16,
    sub_id: i16,
    chara_pos_mm: Vec3,
    ground_y_mm: f32,
    ground_normal: Vec3,
    params: &CasterFrameParams,
    shadow_off: &mut ShadowOffWork,
    scratch: &mut ShadowVolumeScratch,
    stencil_out: &mut Vec<ShadowVolumeVertex>,
    drop_out: &mut Vec<ShadowVolumeVertex>,
) -> CharacterShadowBuildResult {
    append_character_caster_with_parent(
        kg,
        bone_matrices,
        chara_id,
        sub_id,
        chara_pos_mm,
        ground_y_mm,
        ground_normal,
        None,
        params,
        shadow_off,
        scratch,
        stencil_out,
        drop_out,
    )
    .0
}

#[allow(clippy::too_many_arguments)]
pub(super) fn append_character_caster_with_parent(
    kg: &KgFile,
    bone_matrices: &[[[f32; 4]; 4]],
    chara_id: u16,
    sub_id: i16,
    chara_pos_mm: Vec3,
    ground_y_mm: f32,
    ground_normal: Vec3,
    parent_jms: Option<InheritedJmsShadow>,
    params: &CasterFrameParams,
    shadow_off: &mut ShadowOffWork,
    scratch: &mut ShadowVolumeScratch,
    stencil_out: &mut Vec<ShadowVolumeVertex>,
    drop_out: &mut Vec<ShadowVolumeVertex>,
) -> (CharacterShadowBuildResult, Option<InheritedJmsShadow>) {
    let is_james = (0x100..=0x103).contains(&chara_id);
    let is_weapon = (0x800..=0x80a).contains(&chara_id);
    let resolved_light = resolve_character_shadow_light(&CharacterShadowLightInput {
        stage_id: params.stage_id,
        room_id: params.room_id,
        chara_id,
        chara_pos_mm,
        demo_id: params.demo_id,
        use_stencil_shadow: params.use_stencil_shadow,
        draw_env: params.draw_env.as_ref(),
        jms_spot_on: params.jms_spot_on,
        has_active_spotlight_cone: params.has_active_spotlight_cone,
        bg_spot_active: params.bg_spot_active,
        spot_light_pos_mm: params.light_pos_mm,
    });
    let demo_jms_env = if params.demo_id > 0 && is_james {
        Some(sh2shd_get_demo_jms_shadow_env(
            params.demo_id as i32,
            params.demo_frame,
            params.angela_z_mm,
        ))
    } else {
        None
    };
    let caller_shadow_type = match demo_jms_env {
        Some(demo_env) if demo_env.shadow_type != -1 => demo_env.shadow_type,
        _ => resolved_light.caller_shadow_type,
    };
    // Ported `sh2pc.exe` `FUN_005adbc0` (`0x005adbc0`) & `FUN_005ab660` (`0x005ab660`):
    // overrides `ground_y` and `drop_light_dir` for cutscenes (including `mry_yarinaoshi_a`
    // `demo_id = 0x58` in `ru73`: `ground_y = -15995.0`, `target_y = -16011.0`) and gameplay
    // rooms (including `ps189`/`ps193` straight-down drop shadows). Held weapons (`0x800..=0x80a`)
    // inherit James's plane matrix, `(high_y, low_y)`, and distance fade (`FUN_005a7560:2228-2252`).
    // Prototype-vs-retail drift: `SLUS_202.28` `0x001a4eb0:1525` used `10.0 mm`, whereas retail PC
    // `sh2pc.exe` `FUN_005a7560:2193` uses `16.0 mm` (`PC_DROP_SHADOW_FLOOR_BIAS_MM`, fixing `cc77`
    // floor-lip Z-clipping under Enhanced profiles while keeping strict PS2 `10.0 mm` in
    // `Ps2Authentic`, `SH2-445`).
    let drop_floor_bias_mm = if params.use_pc_drop_bias {
        PC_DROP_SHADOW_FLOOR_BIAS_MM
    } else {
        DROP_SHADOW_FLOOR_BIAS_MM
    };
    let (drop_ground_y, drop_light_dir, drop_opts) = if is_weapon {
        if let Some(jms) = parent_jms {
            (
                jms.ground_y_mm,
                jms.light_dir,
                DropShadowBuildOptions {
                    alpha_scale: jms.alpha_scale,
                    height_range_override: jms.height_range,
                    ground_normal: jms.ground_normal,
                    drop_env: Some(params.drop_env),
                    demo_frame: params.demo_frame,
                    spot_light_dir: params.spot_light_dir,
                    spot_outer_cos: params.spot_outer_cos,
                    cull_behind_hemisphere_when_forced: params.cull_behind_hemisphere_force_draw,
                    has_valid_point_light: jms.stencil_has_valid_point_light,
                    point_light_far_mm: jms.stencil_point_light_far_mm,
                    is_dark_room: params.is_dark_room,
                },
            )
        } else {
            // Standalone weapon fallback (only reachable when no James caster ran earlier in the
            // frame to populate `parent_jms`); uses the weapon's own resolved light & range instead
            // of inheriting James's `far * 1.2` (`FUN_005a69f0:1892-1908`).
            (
                ground_y_mm,
                params.drop_light_dir,
                DropShadowBuildOptions {
                    ground_normal,
                    drop_env: Some(params.drop_env),
                    demo_frame: params.demo_frame,
                    spot_light_dir: params.spot_light_dir,
                    spot_outer_cos: params.spot_outer_cos,
                    cull_behind_hemisphere_when_forced: params.cull_behind_hemisphere_force_draw,
                    has_valid_point_light: resolved_light.has_valid_point_light,
                    point_light_far_mm: resolved_light.point_light_far_mm,
                    is_dark_room: params.is_dark_room,
                    ..Default::default()
                },
            )
        }
    } else {
        let drop_override = if params.demo_id > 0 {
            resolve_cutscene_drop_shadow_override(
                params.demo_id,
                chara_id,
                chara_pos_mm.y,
                params.demo_frame,
                ground_y_mm,
                params.drop_light_dir,
            )
        } else {
            resolve_gameplay_drop_shadow_override(
                params.stage_id,
                params.room_id,
                chara_id,
                chara_pos_mm.x,
                ground_y_mm,
                params.drop_light_dir,
            )
        };
        let target_pt = Vec3::new(
            chara_pos_mm.x,
            drop_override.ground_y_mm - drop_floor_bias_mm,
            chara_pos_mm.z,
        );
        let alpha_scale =
            evaluate_drop_shadow_distance_fade((params.view_pos_mm - target_pt).length());
        (
            drop_override.ground_y_mm,
            drop_override.light_dir,
            DropShadowBuildOptions {
                alpha_scale,
                height_range_override: None,
                ground_normal,
                drop_env: Some(params.drop_env),
                demo_frame: params.demo_frame,
                spot_light_dir: params.spot_light_dir,
                spot_outer_cos: params.spot_outer_cos,
                cull_behind_hemisphere_when_forced: params.cull_behind_hemisphere_force_draw,
                has_valid_point_light: resolved_light.has_valid_point_light,
                point_light_far_mm: resolved_light.point_light_far_mm,
                is_dark_room: params.is_dark_room,
            },
        )
    };

    // Held weapons (`0x800..=0x80a`) share James's resolved self-spot / self-parallel light
    // position `DAT_01dbbd00` and shadow type (`sh2pc.exe` `FUN_005a69f0:1892-1908, 2033-2044`).
    let (weapon_shadow_type, weapon_light_pos) = if is_weapon {
        if let Some(jms) = parent_jms {
            (jms.stencil_shadow_type, jms.stencil_light_pos_mm)
        } else {
            (caller_shadow_type, resolved_light.light_pos_mm)
        }
    } else {
        (caller_shadow_type, resolved_light.light_pos_mm)
    };

    let input = CharacterShadowBuildInput {
        kg,
        bone_matrices,
        chara_id,
        sub_id,
        stage_id: params.stage_id,
        room_id: params.room_id,
        caller_shadow_type: weapon_shadow_type,
        drama_demo_number: params.demo_id,
        event_progress: params.event_progress,
        jms_spot_on: params.jms_spot_on,
        chara_pos_mm,
        ground_y_mm: drop_ground_y,
        view_pos_mm: params.view_pos_mm,
        light_pos_mm: weapon_light_pos,
        parallel_light_dir: resolved_light.parallel_light_dir,
        drop_light_dir,
        drop_floor_bias_mm,
    };
    let result = build_character_shadow_volumes_with_options(
        &input,
        demo_jms_env,
        drop_opts,
        shadow_off,
        scratch,
        stencil_out,
        drop_out,
    );
    let cached_jms = if is_james {
        Some(InheritedJmsShadow {
            ground_y_mm: drop_ground_y,
            ground_normal,
            light_dir: drop_light_dir,
            alpha_scale: drop_opts.alpha_scale,
            height_range: compute_drop_shadow_height_range(chara_id, bone_matrices, params.demo_id),
            stencil_shadow_type: result.effective_shadow_type,
            stencil_light_pos_mm: result.effective_light_pos_mm,
            stencil_point_light_far_mm: resolved_light.point_light_far_mm,
            stencil_has_valid_point_light: resolved_light.has_valid_point_light,
        })
    } else {
        None
    };
    (result, cached_jms)
}

#[inline]
pub(super) fn sample_ground_surface(state: &AppState, pos: Vec3) -> (f32, Vec3) {
    // `CollisionWorld::sample_floor_surface` (`SLUS_202.28` `clCollectCharaHeightNormal`
    // `0x00135090`, `Collision/cl_main.c:1179`, window `y - 500.0 .. y + 1500.0`; delegates to
    // `clCheckHitEyesOnlyFloor` `0x00138f10`): PS2 `+Y` points downward, so `up = 300.0` searches
    // above `pos.y` (`y >= pos.y - 300.0`) and `down = 2000.0` searches below (`y <= pos.y + 2000.0`).
    state
        .sim_core
        .collision
        .sample_floor_surface(pos.x, pos.z, pos.y, 300.0, 2000.0)
        .map_or((pos.y, Vec3::NEG_Y), |s| (s.height_y, s.normal))
}

/// Returns `true` when a secondary caster may emit shadows under retail PC `sh2pc.exe`
/// `FUN_005a7ac0` (`0x005a7ac0`, `sh2pc_005a0000.c:2365-2392`) drop-shadow rules.
#[inline]
pub(super) const fn is_secondary_caster_allowed(params: &CasterFrameParams, chara_id: u16) -> bool {
    params.use_stencil_shadow
        || is_drop_shadow_caster_allowed(params.demo_id, params.stage_id, params.room_id, chara_id)
}

/// Appends `.kg1` stencil & drop shadows for all secondary characters in the active scene:
/// - Cutscene DramaDemo actors (`demo_id > 0`), OR during gameplay:
///   - Companion Maria (`0x0105`, `state.companion_maria`)
///   - Active enemies (`state.skinned_enemies_scratch[..state.skinned_enemies_count]`)
///   - Active live campaign NPCs (`state.campaign_npcs`)
///
/// Respects the PS2 16-caster limit (`MAX_PS2_SHADOW_CHAR_CASTERS`, `0x001a20b0:298`).
pub(super) fn append_secondary_character_shadows(
    state: &mut AppState,
    params: &CasterFrameParams,
    initial_caster_count: usize,
    gameplay_parent_jms: Option<InheritedJmsShadow>,
) -> usize {
    let mut casters = initial_caster_count;

    // Cutscene multi-actor pass (`DramaDemoNumber() > 0`): extrude every visible drama actor's `.kg1`.
    if params.demo_id > 0 {
        return super::cutscene_casters::append_cutscene_character_shadows(
            state,
            params,
            initial_caster_count,
        );
    }

    // Gameplay secondary casters: borrow `state` immutably by moving scratch buffers out briefly.
    let mut bone_buf = std::mem::take(&mut state.shadow_pass.bone_matrices_scratch);
    let mut shadow_off = std::mem::take(&mut state.shadow_pass.shadow_off);
    let mut scratch = std::mem::take(&mut state.shadow_pass.scratch);
    let mut stencil_buf = std::mem::take(&mut state.shadow_pass.stencil_verts_scratch);
    let mut drop_buf = std::mem::take(&mut state.shadow_pass.drop_verts_scratch);

    // 0. Gameplay held weapon (`0x800..=0x80a`, `sh2pc.exe` `FUN_005a69f0:1892-1908, 2033-2044`):
    // inherits James's resolved `DAT_01dbbd00` light position & drop-shadow plane/alpha.
    if casters < MAX_PS2_SHADOW_CHAR_CASTERS {
        if let Some(parent_jms) = gameplay_parent_jms {
            let equipped = state.combat_arena.player.weapon;
            if let (Some(spec), Some(wp)) = (
                sh2_core::animation::player_weapon_asset_spec(equipped),
                state.james_weapon_asset(equipped),
            ) {
                if (0x800..=0x80a).contains(&spec.model_id)
                    && is_secondary_caster_allowed(params, spec.model_id)
                {
                    if let Some(ref kg1) = wp.kg1 {
                        if !wp.skin_scratch.is_empty() {
                            build_weapon_world_bone_matrices_col_major(
                                &wp.skin_scratch,
                                &wp.model.initial_matrices,
                                &mut bone_buf,
                            );
                            let wp_pos =
                                Vec3::new(bone_buf[0][3][0], bone_buf[0][3][1], bone_buf[0][3][2]);
                            let _ = append_character_caster_with_parent(
                                kg1,
                                &bone_buf,
                                spec.model_id,
                                0,
                                wp_pos,
                                parent_jms.ground_y_mm,
                                parent_jms.ground_normal,
                                Some(parent_jms),
                                params,
                                &mut shadow_off,
                                &mut scratch,
                                &mut stencil_buf,
                                &mut drop_buf,
                            );
                            casters += 1;
                        }
                    }
                }
            }
        }
    }

    // 1. Live companion Maria (`0x0105`, `lll_mar.kg1`)
    if casters < MAX_PS2_SHADOW_CHAR_CASTERS
        && !state.active_maria
        && state.combat_arena.ai.maria.is_present
        && is_secondary_caster_allowed(params, 0x0105)
    {
        if let Some(ref mar) = state.companion_maria {
            if let Some(ref kg1) = mar.kg1 {
                if !mar.pose_scratch.is_empty() {
                    let mar_pos = state.combat_arena.ai.maria.position;
                    let mar_yaw = state.combat_arena.ai.maria.yaw;
                    let (ground_y, ground_normal) = sample_ground_surface(state, mar_pos);
                    build_world_bone_matrices_col_major(
                        mar_pos,
                        mar_yaw,
                        &mar.pose_scratch,
                        &mut bone_buf,
                    );
                    let _ = append_character_caster(
                        kg1,
                        &bone_buf,
                        0x0105,
                        0,
                        mar_pos,
                        ground_y,
                        ground_normal,
                        params,
                        &mut shadow_off,
                        &mut scratch,
                        &mut stencil_buf,
                        &mut drop_buf,
                    );
                    casters += 1;
                }
            }
        }
    }

    // 2. Active enemies (`0x0200..=0x020a`, `scu.kg1`, `mkn.kg1`, `nse.kg1`, `red.kg1`, ...)
    let skinned_enemies = &state.skinned_enemies_scratch[..state.skinned_enemies_count];
    for skinned in skinned_enemies {
        if casters >= MAX_PS2_SHADOW_CHAR_CASTERS {
            break;
        }
        if skinned.world_bone_matrices.is_empty()
            || !is_secondary_caster_allowed(params, skinned.species as u16)
        {
            continue;
        }
        let Some(ea) = state
            .enemy_asset_for_species(skinned.species, false)
            .or_else(|| state.enemy_asset(skinned.enemy_id))
        else {
            continue;
        };
        let Some(ref kg1) = ea.kg1 else {
            continue;
        };
        let (ground_y, ground_normal) = sample_ground_surface(state, skinned.pos);
        let _ = append_character_caster(
            kg1,
            &skinned.world_bone_matrices,
            skinned.species as u16,
            0,
            skinned.pos,
            ground_y,
            ground_normal,
            params,
            &mut shadow_off,
            &mut scratch,
            &mut stencil_buf,
            &mut drop_buf,
        );
        casters += 1;
    }

    // 3. Active live campaign NPCs (`0x0107` Angela, `0x0108` Laura, `0x0106` Eddie, etc.)
    if state.active_map_source == crate::state::ActiveMapSource::Campaign {
        for (chara_id, npc_pos, npc_yaw, kg1, pose_scratch) in
            state.campaign_npcs.iter_shadow_casters()
        {
            if casters >= MAX_PS2_SHADOW_CHAR_CASTERS {
                break;
            }
            if !is_secondary_caster_allowed(params, chara_id) {
                continue;
            }
            let (ground_y, ground_normal) = sample_ground_surface(state, npc_pos);
            build_world_bone_matrices_col_major(npc_pos, npc_yaw, pose_scratch, &mut bone_buf);
            let _ = append_character_caster(
                kg1,
                &bone_buf,
                chara_id,
                0,
                npc_pos,
                ground_y,
                ground_normal,
                params,
                &mut shadow_off,
                &mut scratch,
                &mut stencil_buf,
                &mut drop_buf,
            );
            casters += 1;
        }
    }

    state.shadow_pass.bone_matrices_scratch = bone_buf;
    state.shadow_pass.shadow_off = shadow_off;
    state.shadow_pass.scratch = scratch;
    state.shadow_pass.stencil_verts_scratch = stencil_buf;
    state.shadow_pass.drop_verts_scratch = drop_buf;
    casters
}
