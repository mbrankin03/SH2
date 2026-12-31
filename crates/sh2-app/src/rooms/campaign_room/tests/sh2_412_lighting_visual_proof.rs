//! Layer 4 offscreen visual proof test for `SH2-412`:
//! Renders Vanilla (`Ps2Authentic` / `ClassicPs2` / `OriginalPs2`) and `NativeEnhanced`
//! (`aces_tonemapping = false`, `contact_gtao = false`, `ModernVolumetric`, `clustered_lighting = true`)
//! PNGs for `er01` (`first_toilet` frame 605.3), `ob01`, `ap30` (Room 205 mannequin dress spotlight),
//! `cc68` (`X=25461` -> `X=24750` stateful fog), and `ru25` (`red_taiketsu` frame 60.0).

use glam::{Mat4, Vec3};
use sh2_assets::formats::anm::{
    compute_skin_matrices_with_inv_into, evaluate_pose_into, interpolate_frames_into,
};
use sh2_core::campaign::{evaluate_room_fake_spot, evaluate_stage_model_props};
use sh2_core::config::{FogQuality, GameLanguage, LightingProfile, WorldTextureQuality};
use sh2_core::cutscene::drama_demo_catalog_position_by_id;
use sh2_core::events::EventFlags;
use sh2_core::fog::{evaluate_stage_fog_with_fixes, room_id_from_stage_code, RoomFogContext};
use sh2_core::lighting::stage_draw_hooks::{
    evaluate_stage_predraw_hooks, StageDrawHookState, StagePreDrawInput,
};
use sh2_core::lighting::{
    darkness_room_id_from_code, evaluate_room_darkness, lookup_draw_env,
    packed_map_id_from_draw_env, RoomDarknessInput, ShadowChapter, PS2_FLASHLIGHT_INNER_COS,
};
use sh2_core::{CutsceneBorderMode, CutsceneWidescreenMode};
use sh2_renderer::fog::FogUniforms;
use sh2_renderer::light::{
    build_cutscene_light_uniforms_with_profile, CharacterLightPool, ClusterLightKind,
    ClusteredLightInput, CutsceneLightInput, SpotlightUniforms,
};
use sh2_renderer::shadow::ShadowTileSize;
use sh2_renderer::{MapDrawItem, RenderContext, RendererConfig, SkeletalDrawItem};

use super::harness::{readback_ldr, save_preview_png_in_env_dir};
use crate::assets::{
    load_map_for_quality_from_roots_with_fixes, open_drama_demo_session, ActiveDramaDemoSession,
    MapTierAssets,
};
use crate::rooms::campaign_room::props::CampaignStagePropCache;

fn mean_luma(rgba: &[u8]) -> f32 {
    let sum: f64 = rgba
        .as_chunks::<4>()
        .0
        .iter()
        .map(|px| 0.299 * f64::from(px[0]) + 0.587 * f64::from(px[1]) + 0.114 * f64::from(px[2]))
        .sum();
    (sum / (rgba.len() / 4).max(1) as f64) as f32
}

fn configure_mode(ctx: &RenderContext, enhanced: bool) {
    ctx.set_contact_gtao_enabled(false);
    ctx.set_clustered_lighting_enabled(enhanced);
    ctx.update_post(&sh2_renderer::post::PostUniforms {
        grain_intensity: 0.0,
        exposure: 1.0,
        flags: sh2_renderer::post::POST_FLAG_PS2_LCG_NOISE,
        ..Default::default()
    });
}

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

fn upload_fog(ctx: &RenderContext, room: &str, cam_y: f32, ply_y: f32, enhanced: bool) {
    let fog_eval = evaluate_stage_fog_with_fixes(
        room,
        &RoomFogContext {
            room_id: room_id_from_stage_code(room),
            camera_pos_y_mm: cam_y,
            james_pos_y_mm: ply_y,
            ..Default::default()
        },
        enhanced,
    );
    let q = if enhanced {
        FogQuality::ModernVolumetric
    } else {
        FogQuality::ClassicPs2
    };
    let mut fog_u = FogUniforms::from_room_evaluation(&fog_eval, q, enhanced);
    fog_u.time = 0.0;
    ctx.update_fog(&fog_u);
}

#[allow(clippy::too_many_arguments)]
fn render_cutscene_pair(
    ctx: &RenderContext,
    demo_id: &str,
    rel_map: &str,
    room_code: &str,
    area_prefix: &str,
    room_no: u16,
    target_frame: f32,
    is_dark_room: bool,
    out_prefix: &str,
) -> (f32, f32) {
    let mut lumas = [0.0f32; 2];
    for (i, enhanced) in [false, true].into_iter().enumerate() {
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
        let map = load_map_for_quality_from_roots_with_fixes(rel_map, room_code, quality, enhanced)
            .expect("load cutscene map");
        let map_assets = MapTierAssets::from_map(ctx, map);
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

        let env = lookup_draw_env(area_prefix, room_no).expect("DrawEnvData");
        let darkness = evaluate_room_darkness(&RoomDarknessInput {
            packed_map_id: packed_map_id_from_draw_env(env),
            room_id: darkness_room_id_from_code(room_code),
            chapter: ShadowChapter::MainScenario,
            is_dark_room,
            has_flashlight: true,
            flashlight_on: false,
            flag_625_set: false,
            world_color_rgb: Some(env.effective_fog_color_rgb(is_dark_room)),
            lighting_profile: profile,
        });
        let env_lum = env.ambient[0].max(env.ambient[1]).max(env.ambient[2]);
        let base_amb = (env_lum * 2.2).clamp(0.25, 2.2)
            * if is_dark_room {
                darkness.ambient_scale
            } else {
                1.0
            };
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
                draw_env: Some(env),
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
        ctx.update_gameplay_character_light_pool(Some((pool, is_dark_room, true)));
        ctx.update_spotlight(&spot);
        ctx.set_room_clear_color(
            is_dark_room,
            Some(env.effective_clear_color_rgba(is_dark_room, false, false)),
        );
        configure_mode(ctx, enhanced);
        ctx.update_clustered_lights(&[]);
        upload_fog(ctx, room_code, cam.eye.y, actor_pos.y, enhanced);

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
        ctx.render_scene(
            Some(&map_assets.gpu_map),
            Some(&map_assets.texture_bind_groups),
            &skel_items,
        );
        let rgba = readback_ldr(ctx, out_prefix);
        lumas[i] = mean_luma(&rgba);
        let tag = if enhanced { "enhanced" } else { "vanilla" };
        save_preview_png_in_env_dir(
            "SH2_PREVIEW_OUT",
            &format!("{out_prefix}_{tag}.png"),
            &rgba,
            ctx.config.width,
            ctx.config.height,
        );
    }
    (lumas[0], lumas[1])
}

fn render_ob01_ap30_cc68(ctx: &RenderContext) {
    let ob_eye = Vec3::new(19_350.25, -4_570.0, -16_552.0);
    let ob_target = Vec3::new(19_350.25, -70.0, -525.0);
    let ob_env = lookup_draw_env("OB", 1).expect("OB 1");
    for enhanced in [false, true] {
        let q = if enhanced {
            WorldTextureQuality::Ai4kMaster
        } else {
            WorldTextureQuality::OriginalPs2
        };
        let profile = if enhanced {
            LightingProfile::NativeEnhanced
        } else {
            LightingProfile::Ps2Authentic
        };
        let map = load_map_for_quality_from_roots_with_fixes("bg/ob/ob01.map", "ob01", q, enhanced)
            .expect("ob01.map");
        let assets = MapTierAssets::from_map(ctx, map);
        let view = Mat4::look_at_rh(ob_eye, ob_target, Vec3::NEG_Y);
        let (proj, inv_proj) = ctx.perspective_projection(45.0_f32.to_radians(), 25.0, 45_000.0);
        ctx.update_camera(proj * view, inv_proj, ob_eye);
        let mut pool = CharacterLightPool::new();
        let spot = build_cutscene_light_uniforms_with_profile(
            &mut pool,
            &CutsceneLightInput {
                draw_env: Some(ob_env),
                demo_lights: &[],
                ambient_tint: [1.0; 4],
                base_amb_scale: 1.4,
                is_dark_room: false,
                cam_eye: ob_eye,
                actor_pos: ob_target,
                flashlight_suppressed: false,
                dark_trim: 0.0,
            },
            None,
            0.0,
            profile,
        );
        ctx.update_spotlight(&spot);
        ctx.set_room_clear_color(
            false,
            Some(ob_env.effective_clear_color_rgba(false, false, true)),
        );
        configure_mode(ctx, enhanced);
        ctx.update_clustered_lights(&[]);
        upload_fog(ctx, "ob01", ob_eye.y, ob_target.y, enhanced);
        ctx.render_scene(
            Some(&assets.gpu_map),
            Some(&assets.texture_bind_groups),
            &[],
        );
        let rgba = readback_ldr(ctx, "ob01");
        let tag = if enhanced { "enhanced" } else { "vanilla" };
        save_preview_png_in_env_dir(
            "SH2_PREVIEW_OUT",
            &format!("ob01_{tag}.png"),
            &rgba,
            ctx.config.width,
            ctx.config.height,
        );
    }

    let ap_eye = Vec3::new(-20_550.0, -1_000.0, 21_000.0);
    let ap_target = Vec3::new(-20_000.0, -720.0, 20_000.0);
    let ap_env = lookup_draw_env("AP", 30).expect("AP 30");
    let bg = evaluate_room_fake_spot(7, "ap30", 0x17, false).expect("ap30 bg spot");
    let ap_spawns: Vec<_> = evaluate_stage_model_props(7, &EventFlags::new())
        .into_iter()
        .filter(|s| s.kind == 0x0516 || s.kind == 0x0705)
        .collect();
    let mut prop_cache = CampaignStagePropCache::new();
    let mut ap_luma = [0.0f32; 2];
    for (i, enhanced) in [false, true].into_iter().enumerate() {
        let q = if enhanced {
            WorldTextureQuality::Ai4kMaster
        } else {
            WorldTextureQuality::OriginalPs2
        };
        let profile = if enhanced {
            LightingProfile::NativeEnhanced
        } else {
            LightingProfile::Ps2Authentic
        };
        let map = load_map_for_quality_from_roots_with_fixes("bg/ap/ap30.map", "ap30", q, enhanced)
            .expect("ap30.map");
        let assets = MapTierAssets::from_map(ctx, map);
        prop_cache.sync_active_props(ctx, &ap_spawns, q);
        prop_cache.evaluate_transforms_with_clock(None);
        let mut ap_props = Vec::new();
        prop_cache.collect_draw_items(&mut ap_props);
        let view = Mat4::look_at_rh(ap_eye, ap_target, Vec3::NEG_Y);
        let (proj, inv_proj) = ctx.perspective_projection(55.0_f32.to_radians(), 25.0, 10_000.0);
        ctx.update_camera(proj * view, inv_proj, ap_eye);
        let mut spot = SpotlightUniforms {
            position: [bg.position[0], bg.position[1], bg.position[2], 1.0],
            direction_inner: [
                bg.direction[0],
                bg.direction[1],
                bg.direction[2],
                PS2_FLASHLIGHT_INNER_COS,
            ],
            color_outer: [bg.color[0], bg.color[1], bg.color[2], bg.cos_outer],
            ambient_tint: [1.0, 1.0, 1.0, 0.75],
            fill_and_range: [0.075, bg.far_dist, 1.0, 0.0],
            ..Default::default()
        };
        spot.set_ps2_falloff(bg.near_dist, bg.far_dist, false);
        spot.set_draw_env_constants(ap_env, 0.0, 1.0, true, profile);
        ctx.update_spotlight(&spot);
        ctx.set_room_clear_color(true, Some([0, 0, 0, 0x7c]));
        configure_mode(ctx, enhanced);
        if enhanced {
            ctx.update_clustered_lights(&[ClusteredLightInput {
                kind: ClusterLightKind::Spot,
                position_mm: bg.position,
                direction: bg.direction,
                color: bg.color,
                near_mm: bg.near_dist,
                far_mm: bg.far_dist,
                inner_cos: PS2_FLASHLIGHT_INNER_COS,
                outer_cos: bg.cos_outer,
                casts_shadow: true,
                shadow_tile_size: ShadowTileSize::Hero2048,
                shadow_near_mm: 240.0,
                shadow_opacity: 0.5,
                include_skeletal_shadows: false,
                skip_skeletal_index: None,
                casts_volumetric: true,
                volumetric_gain: 1.0,
                is_primary_flashlight: true,
                character_only: false,
            }]);
        } else {
            ctx.update_clustered_lights(&[]);
        }
        upload_fog(ctx, "ap30", ap_eye.y, ap_target.y, enhanced);
        ctx.render_scene(
            Some(&assets.gpu_map),
            Some(&assets.texture_bind_groups),
            &ap_props,
        );
        let rgba = readback_ldr(ctx, "ap30");
        ap_luma[i] = mean_luma(&rgba);
        let tag = if enhanced { "enhanced" } else { "vanilla" };
        save_preview_png_in_env_dir(
            "SH2_PREVIEW_OUT",
            &format!("ap30_{tag}.png"),
            &rgba,
            ctx.config.width,
            ctx.config.height,
        );
    }
    assert!(ap_luma[0] > 1.0 && ap_luma[1] > 1.0);

    let mut hook_state = StageDrawHookState::default();
    let east_out = evaluate_stage_predraw_hooks(
        &mut hook_state,
        &StagePreDrawInput {
            packed_map_id: 0x0003_0044,
            player_pos_mm: [25_461.473, 0.0, -60_208.8],
            ..Default::default()
        },
    );
    let west_out = evaluate_stage_predraw_hooks(
        &mut hook_state,
        &StagePreDrawInput {
            packed_map_id: 0x0003_0044,
            player_pos_mm: [24_749.56, 0.0, -60_267.406],
            ..Default::default()
        },
    );
    assert_eq!(east_out.fog_override, west_out.fog_override);
    let tiles: Vec<MapTierAssets> = ["cc06", "cc15", "cc16", "cc68"]
        .into_iter()
        .filter_map(|t| {
            load_map_for_quality_from_roots_with_fixes(
                &format!("bg/cc/{t}.map"),
                t,
                WorldTextureQuality::OriginalPs2,
                false,
            )
            .map(|m| MapTierAssets::from_map(ctx, m))
        })
        .collect();
    let items: Vec<MapDrawItem<'_>> = tiles
        .iter()
        .map(|a| MapDrawItem::new(a.gpu_map.as_ref(), Some(&a.texture_bind_groups)))
        .collect();
    let cc_env = *lookup_draw_env("CC", 68).expect("CC 68");
    for (enhanced, eye, target, ov, tag) in [
        (
            false,
            Vec3::new(23_551.594, -1_387.5, -60_184.188),
            Vec3::new(24_749.56, -700.0, -60_267.406),
            &west_out,
            "west_vanilla",
        ),
        (
            true,
            Vec3::new(24_181.645, -1_387.5, -59_990.766),
            Vec3::new(25_461.473, -700.0, -60_208.8),
            &east_out,
            "east_enhanced",
        ),
    ] {
        let mut env = cc_env;
        ov.apply_to_draw_env(&mut env);
        let view = Mat4::look_at_rh(eye, target, Vec3::NEG_Y);
        let (proj, inv_proj) = ctx.perspective_projection(45.0_f32.to_radians(), 25.0, 7_500.0);
        ctx.update_camera(proj * view, inv_proj, eye);
        let mut pool = CharacterLightPool::new();
        let spot = build_cutscene_light_uniforms_with_profile(
            &mut pool,
            &CutsceneLightInput {
                draw_env: Some(&env),
                demo_lights: &[],
                ambient_tint: [1.0; 4],
                base_amb_scale: 1.4,
                is_dark_room: false,
                cam_eye: eye,
                actor_pos: target,
                flashlight_suppressed: false,
                dark_trim: 0.0,
            },
            None,
            0.0,
            if enhanced {
                LightingProfile::NativeEnhanced
            } else {
                LightingProfile::Ps2Authentic
            },
        );
        ctx.update_spotlight(&spot);
        ctx.set_room_clear_color(false, Some([125, 125, 125, 0x40]));
        configure_mode(ctx, enhanced);
        ctx.update_clustered_lights(&[]);
        upload_fog(ctx, "cc68", eye.y, target.y, enhanced);
        ctx.render_scene_multi_map(&items, &[]);
        let rgba = readback_ldr(ctx, tag);
        assert!(mean_luma(&rgba) > 1.0);
        save_preview_png_in_env_dir(
            "SH2_PREVIEW_OUT",
            &format!("cc68_{tag}.png"),
            &rgba,
            ctx.config.width,
            ctx.config.height,
        );
    }
}

#[test]
fn sh2_412_lighting_and_fog_visual_proofs() {
    let resolver = sh2_assets::AssetPathResolver::resolve();
    if !resolver.data_dir.join("bg/ru/ru25.map").exists() {
        eprintln!("[SH2-412] Skipping visual proof: retail ru25.map absent");
        return;
    }
    let Some(ctx) = RenderContext::new_headless(RendererConfig {
        width: 640,
        height: 360,
        enable_hdr: true,
        enable_fog: true,
        enable_post: true,
    }) else {
        eprintln!("[SH2-412] Skipping visual proof: no headless GPU adapter");
        return;
    };
    let (er_v, er_e) = render_cutscene_pair(
        &ctx,
        "first_toilet",
        "bg/er/er01.map",
        "er01",
        "ER",
        1,
        605.3,
        false,
        "er01_f605",
    );
    assert!(
        (er_v - er_e).abs() < 20.0,
        "er01 drift: {er_v:.2} vs {er_e:.2}"
    );
    let (ru_v, ru_e) = render_cutscene_pair(
        &ctx,
        "red_taiketsu",
        "bg/ru/ru25.map",
        "ru25",
        "RU",
        25,
        60.0,
        true,
        "ru25_f60",
    );
    assert!(
        (ru_v - ru_e).abs() < 20.0,
        "ru25 drift: {ru_v:.2} vs {ru_e:.2}"
    );
    render_ob01_ap30_cc68(&ctx);
}
