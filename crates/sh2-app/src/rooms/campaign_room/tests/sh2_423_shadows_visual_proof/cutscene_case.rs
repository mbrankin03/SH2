//! Cutscene `.dds` multi-actor shadow proof renderer (`SH2-423`).

use glam::Vec3;
use sh2_assets::formats::anm::{
    compute_skin_matrices_with_inv_into, evaluate_pose_into, interpolate_frames_into,
};
use sh2_assets::formats::demo::{CutsceneBorderMode, CutsceneWidescreenMode};
use sh2_core::config::{
    FogQuality, GameLanguage, LightingProfile, ShadowQualityMode, WorldTextureQuality,
};
use sh2_core::cutscene::drama_demo_catalog_position_by_id;
use sh2_core::fog::{evaluate_stage_fog_with_fixes, room_id_from_stage_code, RoomFogContext};
use sh2_core::lighting::{
    darkness_room_id_from_code, evaluate_room_darkness, packed_map_id_from_draw_env,
    resolve_room_draw_env_and_night_mode, resolve_room_shadow_opacity, RoomDarknessInput,
    ShadowChapter,
};
use sh2_core::scenario::ScenarioKind;
use sh2_renderer::fog::FogUniforms;
use sh2_renderer::light::{
    build_cutscene_light_uniforms_with_profile, CharacterLightPool, CutsceneLightInput,
};
use sh2_renderer::shadow::{
    build_bg_kg2_shadow_volumes, build_character_shadow_volumes_with_options, check_bg_light_exist,
    check_draw_order_at_frame, compute_drop_shadow_height_range,
    evaluate_drop_shadow_distance_fade, is_drop_shadow_caster_allowed,
    is_pc_demo_char_shadow_suppressed, resolve_character_shadow_light,
    resolve_cutscene_drop_shadow_override, sh2gfw_use_stencil_shadow, sh2shd_drop_shadow_light_dir,
    sh2shd_get_demo_drop_shadow_env_at_frame, sh2shd_get_demo_jms_shadow_env, BgShadowBuildInput,
    CharacterShadowBuildInput, CharacterShadowLightInput, DropShadowBuildOptions,
    ShadowCompositeMode, ShadowOffWork, ShadowVolumeScratch, ShadowVolumeVertex,
    DROP_SHADOW_FLOOR_BIAS_MM,
};
use sh2_renderer::{MapDrawItem, RenderContext, SkeletalDrawItem};

use super::super::harness::{readback_ldr, save_preview_png_in_env_dir};
use super::{build_world_bones, load_collision, load_kg2};
use crate::assets::{
    load_map_for_quality_from_roots_with_fixes, open_drama_demo_session, ActiveDramaDemoSession,
    MapTierAssets,
};

fn skin_demo_actors(session: &mut ActiveDramaDemoSession) {
    let f = session
        .player
        .scene_frame
        .clamp(0.0, session.player.max_scene_frame());
    for (actor, asset_opt) in session
        .player
        .actors
        .iter()
        .zip(session.actor_assets.iter_mut())
    {
        let (true, Some(asset)) = (actor.visible, asset_opt) else {
            continue;
        };
        if asset.anm.frames.is_empty() {
            continue;
        }
        let (f0, f1, frac) = asset.anm.sample_span_at(actor.global_anm_frame(f));
        interpolate_frames_into(
            &asset.anm.frames[f0],
            &asset.anm.frames[f1],
            frac,
            &mut asset.frame_scratch_a,
        );
        evaluate_pose_into(
            &asset.model.parents,
            &asset.bind_locals,
            &asset.frame_scratch_a,
            &mut asset.pose_scratch,
        );
        compute_skin_matrices_with_inv_into(
            &asset.pose_scratch,
            &asset.model.inv_initial_matrices,
            &mut asset.skin_scratch,
        );
        let world_mat = actor.world_matrix_row_major();
        for m_skin in &mut asset.skin_scratch {
            let orig = *m_skin;
            for r in 0..4 {
                for col in 0..4 {
                    m_skin[r][col] = world_mat[r][0] * orig[0][col]
                        + world_mat[r][1] * orig[1][col]
                        + world_mat[r][2] * orig[2][col]
                        + world_mat[r][3] * orig[3][col];
                }
            }
        }
    }
}

#[derive(Clone, Copy)]
struct ParentJmsDrop {
    ground_y_mm: f32,
    ground_normal: Vec3,
    light_dir: Vec3,
    alpha_scale: f32,
    height_range: Option<(f32, f32)>,
}

#[allow(clippy::too_many_arguments)]
pub(super) fn render_cutscene_case(
    ctx: &RenderContext,
    demo_id: &str,
    area: &str,
    room_code: &str,
    area_prefix: &str,
    room_no: u16,
    target_frame: f32,
    tag: &str,
    out_stem: &str,
    enhanced: bool,
) {
    let quality = if enhanced {
        WorldTextureQuality::Ai4kMaster
    } else {
        WorldTextureQuality::OriginalPs2
    };
    let profile = if enhanced {
        LightingProfile::NativeEnhanced
    } else {
        LightingProfile::Ps2Authentic
    };
    let rel_map = format!("bg/{area}/{room_code}.map");
    let map = load_map_for_quality_from_roots_with_fixes(&rel_map, room_code, quality, enhanced)
        .expect("load map");
    let map_assets = MapTierAssets::from_map(ctx, map);
    let collision = load_collision(area, room_code);
    let kg2_opt = load_kg2(area, room_code);

    let idx = drama_demo_catalog_position_by_id(demo_id).expect("catalog demo");
    let mut session = open_drama_demo_session(
        ctx,
        idx,
        ctx.config.width as f32 / ctx.config.height as f32,
        CutsceneWidescreenMode::UltrawideHorPlusSmartCull,
        CutsceneBorderMode::default(),
        quality,
        enhanced,
        sh2_core::AudioPackSource::Ps2Original,
        GameLanguage::English,
    )
    .expect("open drama demo");
    session.player.seek_to_frame(target_frame, false);
    skin_demo_actors(&mut session);

    let cam = &session.player.camera;
    let view = cam.view_matrix();
    let (proj, inv_proj) = ctx.perspective_projection(cam.fov_y_radians, 25.0, 20_000.0);
    ctx.update_camera(proj * view, inv_proj, cam.eye);

    let (env_opt, is_dark_room) = resolve_room_draw_env_and_night_mode(
        area_prefix,
        room_no,
        room_code,
        false,
        ScenarioKind::LetterFromSilentHeaven,
        profile,
    );
    let demo_no = u32::from(session.player.info.demo_no);
    let shadow_dense = env_opt.as_ref().map_or(-1, |e| e.shadow_dense);
    let use_stencil = sh2gfw_use_stencil_shadow(is_dark_room, shadow_dense);
    let packed = env_opt
        .as_ref()
        .and_then(packed_map_id_from_draw_env)
        .or_else(|| sh2_core::fog::packed_map_id_from_stage_code(room_code))
        .unwrap_or(0);
    let stage_id = ((packed >> 16) & 0xFFFF) as i16;
    let room_id = (packed & 0xFFFF) as i16;
    let sh2ee_room_id = darkness_room_id_from_code(room_code).unwrap_or(0);

    let darkness = evaluate_room_darkness(&RoomDarknessInput {
        packed_map_id: env_opt.as_ref().and_then(packed_map_id_from_draw_env),
        room_id: Some(sh2ee_room_id),
        chapter: ShadowChapter::MainScenario,
        is_dark_room,
        has_flashlight: true,
        flashlight_on: false,
        flag_625_set: false,
        world_color_rgb: env_opt
            .as_ref()
            .map(|e| e.effective_fog_color_rgb(is_dark_room)),
        lighting_profile: profile,
    });
    let base_amb = env_opt.as_ref().map_or(1.0, |env| {
        let env_lum = env.ambient[0].max(env.ambient[1]).max(env.ambient[2]);
        (env_lum * 2.2).clamp(0.25, 2.2)
            * if is_dark_room {
                darkness.ambient_scale
            } else {
                1.0
            }
    });
    let mut pool = CharacterLightPool::new();
    let demo_lights = session.player.dds_lights().to_vec();
    let actor_pos = session
        .player
        .player_handoff_transform()
        .map(|(p, _)| p)
        .unwrap_or(cam.interest);
    let mut spot = build_cutscene_light_uniforms_with_profile(
        &mut pool,
        &CutsceneLightInput {
            draw_env: env_opt.as_ref(),
            demo_lights: &demo_lights,
            ambient_tint: session.player.atmosphere.ambient_tint_rgba,
            base_amb_scale: base_amb,
            is_dark_room,
            cam_eye: cam.eye,
            actor_pos,
            flashlight_suppressed: false,
            dark_trim: darkness.flash_level,
        },
        None,
        0.0,
        profile,
    );
    if is_dark_room {
        spot.fill_and_range[0] = darkness.camera_fill_k;
        spot.fill_and_range[2] = darkness.flash_level;
    }
    let has_active_spotlight_cone = spot.color_outer[3] > 0.0
        && (spot.color_outer[0] + spot.color_outer[1] + spot.color_outer[2]) > 0.01;
    ctx.update_gameplay_character_light_pool(Some((pool, is_dark_room, true)));
    ctx.update_spotlight(&spot);
    ctx.set_room_clear_color(
        is_dark_room,
        env_opt
            .as_ref()
            .map(|e| e.effective_clear_color_rgba(is_dark_room, false, false)),
    );
    ctx.set_contact_gtao_enabled(false);
    ctx.set_clustered_lighting_enabled(false);
    ctx.update_post(&sh2_renderer::post::PostUniforms {
        grain_intensity: 0.0,
        exposure: 1.0,
        flags: sh2_renderer::post::POST_FLAG_PS2_LCG_NOISE,
        ..Default::default()
    });
    let fog_eval = evaluate_stage_fog_with_fixes(
        room_code,
        &RoomFogContext {
            room_id: room_id_from_stage_code(room_code),
            camera_pos_y_mm: cam.eye.y,
            james_pos_y_mm: actor_pos.y,
            ..Default::default()
        },
        enhanced,
    );
    let mut fog_u = FogUniforms::from_room_evaluation(
        &fog_eval,
        if enhanced {
            FogQuality::ModernVolumetric
        } else {
            FogQuality::ClassicPs2
        },
        enhanced,
    );
    fog_u.time = 0.0;
    ctx.update_fog(&fog_u);

    // Shadow pass mirroring updated `shadow_volumes/{mod,casters}.rs`
    let mut shadow_off = ShadowOffWork::default();
    shadow_off.apply_demo_rules(demo_no as i32, target_frame, 0.0);
    let mut scratch = ShadowVolumeScratch::default();
    let mut stencil_verts: Vec<ShadowVolumeVertex> = Vec::new();
    let mut drop_verts: Vec<ShadowVolumeVertex> = Vec::new();
    let drop_env = sh2shd_get_demo_drop_shadow_env_at_frame(demo_no as i32, target_frame);
    let light_pos_mm = Vec3::new(spot.position[0], spot.position[1], spot.position[2]);
    let drop_dir = sh2shd_drop_shadow_light_dir(demo_no);

    let shadow_mode = if enhanced {
        ShadowQualityMode::EnhancedEditionSoft
    } else {
        ShadowQualityMode::ClassicPs2Stencil
    };
    let opacity = resolve_room_shadow_opacity(
        env_opt.as_ref(),
        false,
        ShadowChapter::MainScenario,
        sh2ee_room_id,
        profile,
        shadow_mode,
    );
    if !enhanced {
        println!(
            "=== DIAG {out_stem} (demo={demo_id} no={demo_no:#x} frame={target_frame}) room={room_code} stg={stage_id:#x} rm={room_id:#x} dark={is_dark_room} dense={shadow_dense} use_stencil={use_stencil} shd_col={:?} opacity={opacity:.4} drop_env={drop_env:?} ===",
            env_opt.as_ref().map(|e| e.shadow_color),
        );
    }

    let mut parent_jms: Option<ParentJmsDrop> = None;
    for weapon_pass in [false, true] {
        for (actor, asset_opt) in session
            .player
            .actors
            .iter()
            .zip(session.actor_assets.iter())
        {
            if !actor.visible {
                continue;
            }
            let Some(asset) = asset_opt.as_ref() else {
                continue;
            };
            let chara_id = actor.anim_info.map_or(0x0103, |info| info.kind_id);
            let is_weapon = (0x800..=0x80a).contains(&chara_id);
            if is_weapon != weapon_pass {
                continue;
            }
            if is_pc_demo_char_shadow_suppressed(demo_no, chara_id, target_frame) {
                continue;
            }
            if !use_stencil && !is_drop_shadow_caster_allowed(demo_no, stage_id, room_id, chara_id)
            {
                if !enhanced {
                    println!(
                        "  actor {:16} kind={chara_id:#06x} SKIPPED by FUN_005a7ac0",
                        actor.actor_name
                    );
                }
                continue;
            }
            if is_weapon && parent_jms.is_none() {
                continue;
            }
            let (Some(ref kg1), false) = (&asset.kg1, asset.pose_scratch.is_empty()) else {
                continue;
            };
            let world_row = actor.world_matrix_row_major();
            let pos = Vec3::new(world_row[0][3], world_row[1][3], world_row[2][3]);
            let sampled = collision.sample_floor_surface(pos.x, pos.z, pos.y, 300.0, 2000.0);
            let (ground_y, ground_normal) = if is_weapon {
                parent_jms.map_or((pos.y, Vec3::NEG_Y), |j| (j.ground_y_mm, j.ground_normal))
            } else {
                sampled.map_or((pos.y, Vec3::NEG_Y), |s| (s.height_y, s.normal))
            };
            let spot_light_dir = Vec3::new(
                spot.direction_inner[0],
                spot.direction_inner[1],
                spot.direction_inner[2],
            )
            .normalize_or(Vec3::Y);
            let bone_buf = build_world_bones(&world_row, &asset.pose_scratch);
            let is_james = (0x100..=0x103).contains(&chara_id);
            let resolved_light = resolve_character_shadow_light(&CharacterShadowLightInput {
                stage_id,
                room_id,
                chara_id,
                chara_pos_mm: pos,
                demo_id: demo_no,
                use_stencil_shadow: use_stencil,
                draw_env: env_opt.as_ref(),
                jms_spot_on: has_active_spotlight_cone,
                has_active_spotlight_cone,
                bg_spot_active: false,
                spot_light_pos_mm: light_pos_mm,
            });
            let demo_jms_env = if is_james {
                Some(sh2shd_get_demo_jms_shadow_env(
                    demo_no as i32,
                    target_frame,
                    0.0,
                ))
            } else {
                None
            };
            let caller_shadow_type = match demo_jms_env {
                Some(de) if de.shadow_type != -1 => de.shadow_type,
                _ => resolved_light.caller_shadow_type,
            };
            let (drop_gy, drop_ld, drop_opts) = if let (true, Some(jms)) = (is_weapon, parent_jms) {
                (
                    jms.ground_y_mm,
                    jms.light_dir,
                    DropShadowBuildOptions {
                        alpha_scale: jms.alpha_scale,
                        height_range_override: jms.height_range,
                        ground_normal: jms.ground_normal,
                        drop_env: Some(drop_env),
                        demo_frame: target_frame,
                        spot_light_dir,
                        point_light_far_mm: resolved_light.point_light_far_mm,
                        is_dark_room,
                        ..Default::default()
                    },
                )
            } else {
                let ov = resolve_cutscene_drop_shadow_override(
                    demo_no,
                    chara_id,
                    pos.y,
                    target_frame,
                    ground_y,
                    drop_dir,
                );
                let dist = (cam.eye
                    - Vec3::new(pos.x, ov.ground_y_mm - DROP_SHADOW_FLOOR_BIAS_MM, pos.z))
                .length();
                (
                    ov.ground_y_mm,
                    ov.light_dir,
                    DropShadowBuildOptions {
                        alpha_scale: evaluate_drop_shadow_distance_fade(dist),
                        height_range_override: None,
                        ground_normal,
                        drop_env: Some(drop_env),
                        demo_frame: target_frame,
                        spot_light_dir,
                        point_light_far_mm: resolved_light.point_light_far_mm,
                        is_dark_room,
                        ..Default::default()
                    },
                )
            };
            let before_drop = drop_verts.len();
            let before_st = stencil_verts.len();
            let _ = build_character_shadow_volumes_with_options(
                &CharacterShadowBuildInput {
                    kg: kg1,
                    bone_matrices: &bone_buf,
                    chara_id,
                    sub_id: 0,
                    stage_id,
                    room_id,
                    caller_shadow_type,
                    drama_demo_number: demo_no,
                    event_progress: 0,
                    jms_spot_on: has_active_spotlight_cone,
                    chara_pos_mm: pos,
                    ground_y_mm: drop_gy,
                    view_pos_mm: cam.eye,
                    light_pos_mm: resolved_light.light_pos_mm,
                    parallel_light_dir: resolved_light.parallel_light_dir,
                    drop_light_dir: drop_ld,
                    drop_floor_bias_mm: DROP_SHADOW_FLOOR_BIAS_MM,
                },
                demo_jms_env,
                drop_opts,
                &mut shadow_off,
                &mut scratch,
                &mut stencil_verts,
                &mut drop_verts,
            );
            if is_james {
                parent_jms = Some(ParentJmsDrop {
                    ground_y_mm: drop_gy,
                    ground_normal,
                    light_dir: drop_ld,
                    alpha_scale: drop_opts.alpha_scale,
                    height_range: compute_drop_shadow_height_range(chara_id, &bone_buf, demo_no),
                });
            }
            if !enhanced {
                println!(
                    "  actor {:16} kind={chara_id:#06x} cld_ground={:?} used_gy={:.1} fade={:.2} +drop={} +stencil={}",
                    actor.actor_name,
                    sampled.map(|s| s.height_y),
                    drop_gy,
                    drop_opts.alpha_scale,
                    drop_verts.len() - before_drop,
                    stencil_verts.len() - before_st,
                );
            }
        }
    }

    if use_stencil {
        if (!has_active_spotlight_cone || shadow_dense == 2)
            && check_bg_light_exist(stage_id, room_id) == 9
        {
            shadow_off.bg_shadow_off();
        }
        if let Some(ref kg2) = kg2_opt {
            let _ = build_bg_kg2_shadow_volumes(
                &BgShadowBuildInput {
                    kg2_maps: &[kg2],
                    stage_id,
                    room_id,
                    drama_demo_number: demo_no,
                    demo_frame: target_frame,
                    event_progress: 0,
                    jms_spot_on: has_active_spotlight_cone,
                    is_spotlight: has_active_spotlight_cone,
                    jms_x_mm: actor_pos.x,
                    jms_z_mm: actor_pos.z,
                    jms_yaw: 0.0,
                    view_pos_mm: cam.eye,
                    light_pos_mm,
                    light_dir: Vec3::new(
                        spot.direction_inner[0],
                        spot.direction_inner[1],
                        spot.direction_inner[2],
                    )
                    .normalize_or(Vec3::Y),
                    spot_outer_cos: spot.color_outer[3],
                },
                &shadow_off,
                &mut scratch,
                &mut stencil_verts,
            );
        }
    }

    ctx.update_shadow_config(shadow_mode, opacity, if enhanced { 0.5 } else { 1.0 });
    ctx.set_soft_shadow_blur_enabled(true);
    ctx.set_shadow_composite_mode(if is_dark_room {
        ShadowCompositeMode::Multiplicative
    } else {
        ShadowCompositeMode::Subtractive
    });
    ctx.set_shadow_blur_opacity(opacity);
    ctx.set_shadow_draw_order(check_draw_order_at_frame(
        packed,
        demo_no,
        target_frame,
        room_id as u32,
    ));
    let st_slice: &[ShadowVolumeVertex] = if use_stencil { &stencil_verts } else { &[] };
    let dr_slice: &[ShadowVolumeVertex] = if !use_stencil && drop_env.enable != 0 {
        &drop_verts
    } else {
        &[]
    };
    let upload_opacity = if use_stencil { opacity } else { 1.0 };
    ctx.update_shadow_volumes(st_slice, dr_slice, upload_opacity);

    let skel_items: Vec<SkeletalDrawItem<'_>> = session
        .player
        .actors
        .iter()
        .zip(session.actor_assets.iter())
        .filter_map(|(actor, asset_opt)| match (actor.visible, asset_opt) {
            (true, Some(asset)) => Some((
                &asset.gpu_mesh,
                asset.skin_scratch.as_slice(),
                Some(asset.texture_bind_groups.as_slice()),
            )),
            _ => None,
        })
        .collect();

    ctx.render_scene_multi_map(
        &[MapDrawItem {
            gpu_map: &map_assets.gpu_map,
            texture_bind_groups: Some(&map_assets.texture_bind_groups),
        }],
        &skel_items,
    );
    let suffix = if enhanced { "enhanced" } else { "vanilla" };
    let fname = format!("{out_stem}_{tag}_{suffix}.png");
    let rgba = readback_ldr(ctx, &fname);
    save_preview_png_in_env_dir("SH2_PREVIEW_OUT", &fname, &rgba, 640, 360);
}
