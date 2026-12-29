//! Layer 4 offscreen visual proof test for `SH2-439` ([Lighting Overhaul P1] 1:1 PS2 Character
//! Lighting Parity): renders Vanilla (`Ps2Authentic` / `ClassicPs2` / `OriginalPs2`) and Enhanced
//! (`NativeEnhanced` / `ModernVolumetric`) PNGs for `hp137`, `ru25`, `ap30`, `er01`, and `bw01`.

use glam::{Mat4, Vec3};
use sh2_assets::formats::anm::{
    compute_skin_matrices_with_inv_into, evaluate_pose_into, interpolate_frames_into,
};
use sh2_assets::formats::demo::{CutsceneBorderMode, CutsceneWidescreenMode};
use sh2_assets::AssetPathResolver;
use sh2_core::campaign::{evaluate_room_fake_spot, evaluate_stage_model_props};
use sh2_core::config::{GameLanguage, LightingProfile, WorldTextureQuality};
use sh2_core::cutscene::drama_demo_catalog_position_by_id;
use sh2_core::events::EventFlags;
use sh2_core::lighting::{
    darkness_room_id_from_code, evaluate_ps2_flashlight_rgb, evaluate_room_darkness,
    lookup_draw_env, packed_map_id_from_draw_env, RoomDarknessInput, ShadowChapter,
    PS2_FLASHLIGHT_INNER_COS,
};
use sh2_renderer::light::character_pool::{
    is_bg_is_out, populate_common_character_lights, CharacterLightFrameContext,
    CharacterSpotSnapshot,
};
use sh2_renderer::light::{
    build_cutscene_light_uniforms_with_profile, CharacterLightPool, CutsceneLightInput,
    ParallelLightParams, SpotlightUniforms, PS2_DEFAULT_FLASHLIGHT_FAR_MM,
    PS2_DEFAULT_FLASHLIGHT_NEAR_MM,
};
use sh2_renderer::{RenderContext, RendererConfig, SkeletalDrawItem};

use super::harness::{readback_ldr, save_preview_png_in_env_dir};
use super::sh2_424_lighting_visual_proof::{
    configure_proof_mode, load_chr_asset, mean_luma, skin_static_actor_at, upload_room_fog,
    PROOF_H, PROOF_W,
};
use crate::assets::{
    load_map_for_quality_from_roots_with_fixes, open_drama_demo_session, ActiveDramaDemoSession,
    MapTierAssets,
};
use crate::rooms::campaign_room::props::CampaignStagePropCache;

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

fn mode_profile_quality(enhanced: bool) -> (LightingProfile, WorldTextureQuality) {
    if enhanced {
        (
            LightingProfile::NativeEnhanced,
            WorldTextureQuality::Ai4kMaster,
        )
    } else {
        (
            LightingProfile::Ps2Authentic,
            WorldTextureQuality::OriginalPs2,
        )
    }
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
        let (profile, quality) = mode_profile_quality(enhanced);
        configure_proof_mode(ctx, enhanced);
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
        .expect("open cutscene session");
        session.player.seek_to_frame(target_frame, false);
        skin_demo_actors(&mut session);

        let cam = &session.player.camera;
        let view = cam.view_matrix();
        let (proj, inv_proj) =
            ctx.perspective_projection(cam.fov_y_radians.clamp(0.25, 1.4), 25.0, 20_000.0);
        ctx.update_camera(proj * view, inv_proj, cam.eye);

        let env = lookup_draw_env(area_prefix, room_no).expect("draw_env");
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
        let amb_scale = if is_dark_room {
            darkness.ambient_scale
        } else {
            1.0
        };
        let actor_pos = session
            .player
            .actors
            .iter()
            .find(|a| a.visible)
            .map(|a| a.position)
            .unwrap_or(cam.interest);

        let mut pool = CharacterLightPool::new();
        let mut u = build_cutscene_light_uniforms_with_profile(
            &mut pool,
            &CutsceneLightInput {
                draw_env: Some(env),
                demo_lights: session.player.dds_lights(),
                ambient_tint: session.player.atmosphere.ambient_tint_rgba,
                base_amb_scale: amb_scale,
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
            u.fill_and_range[0] = darkness.camera_fill_k;
            u.fill_and_range[2] = darkness.flash_level;
        }
        ctx.update_spotlight(&u);
        ctx.update_gameplay_character_light_pool(Some((pool, is_dark_room, true)));
        ctx.set_room_clear_color(
            is_dark_room,
            Some(env.effective_clear_color_rgba(is_dark_room, false, false)),
        );
        ctx.update_clustered_lights(&[]);
        upload_room_fog(ctx, room_code, cam.eye.y, actor_pos.y, enhanced);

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
        let suffix = if enhanced { "enhanced" } else { "vanilla" };
        save_preview_png_in_env_dir(
            "SH2_439_PROOF_DIR",
            &format!("{out_prefix}_{suffix}.png"),
            &rgba,
            PROOF_W,
            PROOF_H,
        );
    }
    ctx.update_gameplay_character_light_pool(None);
    (lumas[0], lumas[1])
}

#[test]
fn sh2_439_character_lighting_visual_proofs() {
    let resolver = AssetPathResolver::resolve();
    if !resolver.data_dir.join("bg/hp/hp137.map").exists()
        || !resolver.data_dir.join("bg/ap/ap30.map").exists()
        || !resolver.data_dir.join("bg/ru/ru25.map").exists()
        || !resolver.data_dir.join("bg/er/er01.map").exists()
        || !resolver.data_dir.join("bg/bw/bw01.map").exists()
    {
        eprintln!("[SH2-439] Skipping visual proofs: retail assets missing");
        return;
    }
    let Some(ctx) = RenderContext::new_headless(RendererConfig {
        width: PROOF_W,
        height: PROOF_H,
        enable_hdr: true,
        enable_fog: true,
        enable_post: true,
    }) else {
        return;
    };

    // 1. `hp137` Brookhaven Roof — Flashlight ON: James reversed bounce + Maria raw 7.0 spot.
    if let (
        Some((jms_gpu, jms_bgs, jms_mdl, jms_anm)),
        Some((mar_gpu, mar_bgs, mar_mdl, mar_anm)),
    ) = (
        load_chr_asset(
            &ctx,
            &resolver.data_dir,
            "chr/jms/hhh_jms.mdl",
            "chr/jms/jms_basic1.anm",
        ),
        load_chr_asset(
            &ctx,
            &resolver.data_dir,
            "chr/mar/lll_mar.mdl",
            "chr/mar/lll_mar.anm",
        ),
    ) {
        let jms_pos = Vec3::new(16_400.0, 0.0, -23_150.0);
        let mar_pos = Vec3::new(16_600.0, 0.0, -24_000.0);
        let cam_eye = Vec3::new(16_946.883, -1_400.0, -24_917.3);
        let cam_target = Vec3::new(16_450.0, -1_050.0, -23_300.0);
        let jms_skin = skin_static_actor_at(&jms_mdl, &jms_anm, 1.0, jms_pos, std::f32::consts::PI);
        let mar_skin = skin_static_actor_at(&mar_mdl, &mar_anm, 1.0, mar_pos, 0.0);

        for enhanced in [false, true] {
            let (profile, quality) = mode_profile_quality(enhanced);
            configure_proof_mode(&ctx, enhanced);
            let map = load_map_for_quality_from_roots_with_fixes(
                "bg/hp/hp137.map",
                "hp137",
                quality,
                enhanced,
            )
            .expect("hp137 map");
            let map_assets = MapTierAssets::from_map(&ctx, map);
            let view = Mat4::look_at_rh(cam_eye, cam_target, Vec3::NEG_Y);
            let (proj, inv_proj) =
                ctx.perspective_projection(50.0_f32.to_radians(), 25.0, 20_000.0);
            ctx.update_camera(proj * view, inv_proj, cam_eye);

            let env = lookup_draw_env("HP", 137).expect("HP 137");
            let darkness = evaluate_room_darkness(&RoomDarknessInput {
                packed_map_id: packed_map_id_from_draw_env(env),
                room_id: darkness_room_id_from_code("hp137"),
                chapter: ShadowChapter::MainScenario,
                is_dark_room: true,
                has_flashlight: true,
                flashlight_on: true,
                flag_625_set: true,
                world_color_rgb: Some(env.effective_fog_color_rgb(true)),
                lighting_profile: profile,
            });
            let spot_pos = jms_pos + Vec3::new(0.0, -1350.0, 0.0);
            let spot_dir = Vec3::new(0.0, 0.05, -1.0).normalize();
            let outer_cos = env.flashlight_outer_rad.cos();
            let fl_bg = evaluate_ps2_flashlight_rgb(Some(env), 1.0, profile);

            let mut pool = CharacterLightPool::new();
            populate_common_character_lights(&mut pool, Some(env), true, spot_dir, &[], &[]);
            pool.frame_ctx = CharacterLightFrameContext {
                active: true,
                james_flashlight: Some(CharacterSpotSnapshot {
                    position: spot_pos,
                    direction: spot_dir,
                    color: Vec3::from_array(env.flashlight_color),
                    inner_cos: PS2_FLASHLIGHT_INNER_COS,
                    outer_cos,
                    near_mm: PS2_DEFAULT_FLASHLIGHT_NEAR_MM,
                    far_mm: PS2_DEFAULT_FLASHLIGHT_FAR_MM,
                }),
                has_flashlight: true,
                ..Default::default()
            };
            pool.update_reflections((cam_eye - jms_pos).normalize_or(Vec3::Z), Vec3::NEG_Y);

            let mut u = SpotlightUniforms {
                position: [spot_pos.x, spot_pos.y, spot_pos.z, 1.0],
                direction_inner: [spot_dir.x, spot_dir.y, spot_dir.z, PS2_FLASHLIGHT_INNER_COS],
                color_outer: [fl_bg[0], fl_bg[1], fl_bg[2], outer_cos],
                ambient_tint: [1.0, 1.0, 1.0, darkness.ambient_scale],
                fill_and_range: [0.0, darkness.flashlight_reach_mm, darkness.flash_level, 0.0],
                ..Default::default()
            };
            u.set_ps2_falloff(
                PS2_DEFAULT_FLASHLIGHT_NEAR_MM,
                darkness.flashlight_reach_mm,
                false,
            );
            u.set_primary_spot_prescaled_2x(true);
            u.set_draw_env_constants(env, 0.0, 0.0, true, profile);
            ctx.update_spotlight(&u);
            ctx.update_gameplay_character_light_pool(Some((pool, true, false)));
            ctx.set_room_clear_color(true, Some([0, 0, 0, 0x7c]));
            ctx.update_clustered_lights(&[]);
            upload_room_fog(&ctx, "hp137", cam_eye.y, jms_pos.y, enhanced);

            let skel: [SkeletalDrawItem<'_>; 2] = [
                (&jms_gpu, &jms_skin, Some(&jms_bgs)),
                (&mar_gpu, &mar_skin, Some(&mar_bgs)),
            ];
            ctx.render_scene(
                Some(&map_assets.gpu_map),
                Some(&map_assets.texture_bind_groups),
                &skel,
            );
            let rgba = readback_ldr(&ctx, "hp137_fl_on");
            let luma = mean_luma(&rgba);
            assert!(
                luma > 2.0,
                "hp137 fl_on must not render black (luma={luma:.2})"
            );
            let suffix = if enhanced { "enhanced" } else { "vanilla" };
            save_preview_png_in_env_dir(
                "SH2_439_PROOF_DIR",
                &format!("hp137_fl_on_{suffix}.png"),
                &rgba,
                PROOF_W,
                PROOF_H,
            );
        }
        ctx.update_gameplay_character_light_pool(None);
    }

    // 2. `ap30` Wood Side Room 205 — BG spot + `0x0516` (`mne.mdl`) uncollected flashlight light.
    if let Some((jms_gpu, jms_bgs, jms_mdl, jms_anm)) = load_chr_asset(
        &ctx,
        &resolver.data_dir,
        "chr/jms/hhh_jms.mdl",
        "chr/jms/jms_basic1.anm",
    ) {
        let jms_pos = Vec3::new(-20_000.0, 0.0, 21_900.0);
        let cam_eye = Vec3::new(-20_000.0, -1_250.0, 17_400.0);
        let cam_target = Vec3::new(-20_000.0, -900.0, 21_900.0);
        let jms_skin = skin_static_actor_at(&jms_mdl, &jms_anm, 1.0, jms_pos, 0.0);
        let mut prop_cache = CampaignStagePropCache::new();
        let active_props: Vec<_> = evaluate_stage_model_props(7, &EventFlags::new())
            .into_iter()
            .filter(|s| s.kind == 0x0516 || s.kind == 0x0705)
            .collect();
        let env = lookup_draw_env("AP", 30).expect("AP 30");
        let bg = evaluate_room_fake_spot(7, "ap30", 0x17, false).expect("ap30 bg spot");

        for enhanced in [false, true] {
            let (profile, quality) = mode_profile_quality(enhanced);
            configure_proof_mode(&ctx, enhanced);
            let map = load_map_for_quality_from_roots_with_fixes(
                "bg/ap/ap30.map",
                "ap30",
                quality,
                enhanced,
            )
            .expect("ap30 map");
            let map_assets = MapTierAssets::from_map(&ctx, map);
            prop_cache.sync_active_props(&ctx, &active_props, quality);
            prop_cache.evaluate_transforms_with_clock(None);
            let view = Mat4::look_at_rh(cam_eye, cam_target, Vec3::NEG_Y);
            let (proj, inv_proj) =
                ctx.perspective_projection(48.0_f32.to_radians(), 25.0, 20_000.0);
            ctx.update_camera(proj * view, inv_proj, cam_eye);

            let darkness = evaluate_room_darkness(&RoomDarknessInput {
                packed_map_id: packed_map_id_from_draw_env(env),
                room_id: darkness_room_id_from_code("ap30"),
                chapter: ShadowChapter::MainScenario,
                is_dark_room: true,
                has_flashlight: false,
                flashlight_on: false,
                flag_625_set: false,
                world_color_rgb: Some(env.effective_fog_color_rgb(true)),
                lighting_profile: profile,
            });
            let mut pool = CharacterLightPool::new();
            populate_common_character_lights(&mut pool, Some(env), true, Vec3::Z, &[], &[]);
            pool.frame_ctx = CharacterLightFrameContext {
                active: true,
                bg_spot: Some(CharacterSpotSnapshot {
                    position: Vec3::from_array(bg.position),
                    direction: Vec3::from_array(bg.direction).normalize_or(Vec3::Z),
                    color: Vec3::from_array(bg.color),
                    inner_cos: PS2_FLASHLIGHT_INNER_COS,
                    outer_cos: bg.cos_outer,
                    near_mm: bg.near_dist,
                    far_mm: bg.far_dist,
                }),
                has_flashlight: false,
                is_day_outdoor: is_bg_is_out(env.stage_id),
                ..Default::default()
            };
            pool.update_reflections((cam_eye - jms_pos).normalize_or(Vec3::Z), Vec3::NEG_Y);

            let mut u = SpotlightUniforms {
                position: [bg.position[0], bg.position[1], bg.position[2], 1.0],
                direction_inner: [
                    bg.direction[0],
                    bg.direction[1],
                    bg.direction[2],
                    PS2_FLASHLIGHT_INNER_COS,
                ],
                color_outer: [bg.color[0], bg.color[1], bg.color[2], bg.cos_outer],
                ambient_tint: [1.0, 1.0, 1.0, darkness.ambient_scale],
                fill_and_range: [
                    darkness.camera_fill_k,
                    bg.far_dist,
                    darkness.flash_level,
                    0.0,
                ],
                ..Default::default()
            };
            u.set_ps2_falloff(bg.near_dist, bg.far_dist, false);
            u.set_parallel_lights(&[
                ParallelLightParams::default(),
                ParallelLightParams {
                    direction: env.directional_lights[1].direction,
                    color: env.directional_lights[1].color,
                    enabled: true,
                },
                ParallelLightParams {
                    direction: env.directional_lights[2].direction,
                    color: env.directional_lights[2].color,
                    enabled: true,
                },
            ]);
            u.set_draw_env_constants(env, 0.0, darkness.flash_level, true, profile);
            ctx.update_spotlight(&u);
            ctx.update_gameplay_character_light_pool(Some((pool, true, false)));
            ctx.set_room_clear_color(true, Some([0, 0, 0, 0x7c]));
            ctx.update_clustered_lights(&[]);
            upload_room_fog(&ctx, "ap30", cam_eye.y, jms_pos.y, enhanced);

            let mut skel: Vec<SkeletalDrawItem<'_>> = vec![(&jms_gpu, &jms_skin, Some(&jms_bgs))];
            prop_cache.collect_draw_items(&mut skel);
            ctx.render_scene(
                Some(&map_assets.gpu_map),
                Some(&map_assets.texture_bind_groups),
                &skel,
            );
            let rgba = readback_ldr(&ctx, "ap30");
            assert!(mean_luma(&rgba) > 1.5, "ap30 must not render black");
            let suffix = if enhanced { "enhanced" } else { "vanilla" };
            save_preview_png_in_env_dir(
                "SH2_439_PROOF_DIR",
                &format!("ap30_{suffix}.png"),
                &rgba,
                PROOF_W,
                PROOF_H,
            );
        }
        ctx.update_gameplay_character_light_pool(None);
    }

    // 3. `ru25` (`red_taiketsu` frame 60.0 & 260.0 across camera cuts)
    let (ru_v, ru_e) = render_cutscene_pair(
        &ctx,
        "red_taiketsu",
        "bg/ru/ru25.map",
        "ru25",
        "RU",
        25,
        60.0,
        true,
        "ru25_red_taiketsu_f60",
    );
    assert!(ru_v > 1.0 && ru_e > 1.0, "ru25 f60 must be visible");

    // 4. `er01` (`first_toilet` frame 605.3 — indoor daytime `dir[0]` gated + `fake_spot[0]` active)
    let (er_v, er_e) = render_cutscene_pair(
        &ctx,
        "first_toilet",
        "bg/er/er01.map",
        "er01",
        "ER",
        1,
        605.3,
        false,
        "er01_first_toilet",
    );
    assert!(er_v > 5.0 && er_e > 5.0, "er01 must be visible");

    // 5. `bw01` (`bp_edi_1` frame 120.0 — Bowling Alley indoor cutscene)
    let (bw_v, bw_e) = render_cutscene_pair(
        &ctx,
        "bp_edi_1",
        "bg/bw/bw01.map",
        "bw01",
        "BW",
        1,
        120.0,
        true,
        "bw01_bp_edi_1",
    );
    assert!(bw_v > 1.0 && bw_e > 1.0, "bw01 must be visible");
}
