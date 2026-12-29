//! Layer 4 offscreen visual proof suite for `SH2-442` ([Lighting Overhaul P4]):
//! - `ru25` (`red_taiketsu` hair cap vs cards with active Pass 1.5 stencil shadow cohesion)
//! - `ps85` (soft shadow blur edge bleed check: `ClassicPs2Stencil` vs `EnhancedEditionSoft` bilateral)
//! - `ap30` (single BG spotlight + no double-spot in `NativeEnhanced` clustered lighting)
//! - `ru49` (FL-OFF actor-to-BG consistency: `NativeEnhanced` stays matched to PS2 baseline)
//! - `ob01` (dense-fog hair regression check)
//! - `bw01` (`bp_edi_1` hair)

use glam::{Mat4, Vec3};
use sh2_assets::formats::demo::{CutsceneBorderMode, CutsceneWidescreenMode};
use sh2_assets::AssetPathResolver;
use sh2_core::config::{GameLanguage, LightingProfile, ShadowQualityMode, WorldTextureQuality};
use sh2_core::cutscene::drama_demo_catalog_position_by_id;
use sh2_core::lighting::{
    evaluate_ps2_flashlight_rgb, evaluate_room_darkness, lookup_draw_env,
    packed_map_id_from_draw_env, RoomDarknessInput, ShadowChapter, PS2_FLASHLIGHT_INNER_COS,
};
use sh2_renderer::light::{
    build_cutscene_light_uniforms_with_profile, CharacterLightPool, CutsceneLightInput,
    ParallelLightParams, SpotlightUniforms, PS2_DEFAULT_FLASHLIGHT_NEAR_MM,
};
use sh2_renderer::shadow::ShadowCompositeMode;
use sh2_renderer::{RenderContext, RendererConfig, SkeletalDrawItem};

use super::harness::{readback_ldr, save_preview_png_in_env_dir};
use super::sh2_424_lighting_visual_proof::{
    configure_proof_mode, dark_env_and_profile, load_chr_asset, mean_luma, skin_demo_actors,
    skin_static_actor_at, upload_room_fog, upload_room_kg2_shadow_volume, PROOF_H, PROOF_W,
};
use crate::assets::{
    load_map_for_quality_from_roots_with_fixes, open_drama_demo_session, MapTierAssets,
};
use crate::rooms::combat_arena::camera_wiring::clustered_lights::build_clustered_light_inputs;

#[allow(clippy::too_many_arguments)]
fn render_cutscene_proof(
    ctx: &mut RenderContext,
    demo_id: &str,
    rel_map: &str,
    room_code: &str,
    area_prefix: &str,
    room_no: u16,
    target_frame: f32,
    out_prefix: &str,
) {
    for enhanced in [false, true] {
        let (env, darkness, profile, quality) =
            dark_env_and_profile(room_code, area_prefix, room_no, false, enhanced);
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

        let env_lum = env.ambient[0].max(env.ambient[1]).max(env.ambient[2]);
        let base_amb = (env_lum * 2.2).clamp(0.25, 2.2) * darkness.ambient_scale;
        let demo_lights = session.player.dds_lights().to_vec();
        let actor_pos = session
            .player
            .player_handoff_transform()
            .map(|(p, _)| p)
            .unwrap_or(cam.interest);
        let mut pool = CharacterLightPool::new();
        let mut spot = build_cutscene_light_uniforms_with_profile(
            &mut pool,
            &CutsceneLightInput {
                draw_env: Some(env),
                demo_lights: &demo_lights,
                ambient_tint: session.player.atmosphere.ambient_tint_rgba,
                base_amb_scale: base_amb,
                is_dark_room: true,
                cam_eye: cam.eye,
                actor_pos,
                flashlight_suppressed: false,
                dark_trim: darkness.flash_level,
            },
            None,
            0.0,
            profile,
        );
        spot.fill_and_range[0] = darkness.camera_fill_k;
        spot.fill_and_range[2] = darkness.flash_level;
        ctx.update_gameplay_character_light_pool(Some((pool, true, true)));
        ctx.update_jms_gun_light(sh2_renderer::light::GUN_LIGHT_JMS_BASE_OFFSET);
        ctx.update_spotlight(&spot);
        ctx.update_clustered_lights(&[]);
        if room_code == "ps85" || room_code == "ru25" {
            let resolver = AssetPathResolver::resolve();
            let light_dir = [
                spot.direction_inner[0],
                spot.direction_inner[1],
                spot.direction_inner[2],
            ];
            let spot_pos = [spot.position[0], spot.position[1], spot.position[2]];
            let is_spot = spot.color_outer[3] > 0.0;
            upload_room_kg2_shadow_volume(
                ctx,
                &resolver.data_dir,
                room_code,
                env.stage_id as i16,
                env.room_no as i16,
                is_spot,
                light_dir,
                spot_pos,
                spot.color_outer[3],
                cam.eye.to_array(),
                actor_pos.z,
                0.5,
            );
        } else {
            ctx.update_shadow_volumes(&[], &[], 0.5);
        }
        ctx.set_room_clear_color(
            true,
            Some(env.effective_clear_color_rgba(true, false, false)),
        );
        configure_proof_mode(ctx, enhanced);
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
        let tag = if enhanced { "enhanced" } else { "vanilla" };
        let luma = mean_luma(&rgba);
        assert!(
            luma > 0.5,
            "{out_prefix}_{tag} rendered black (luma={luma})"
        );
        save_preview_png_in_env_dir(
            "SH2_442_VISUAL_PROOF_DIR",
            &format!("{out_prefix}_{tag}.png"),
            &rgba,
            PROOF_W,
            PROOF_H,
        );
    }
}

#[allow(clippy::too_many_arguments)]
fn render_gameplay_proof(
    ctx: &RenderContext,
    data_dir: &std::path::Path,
    rel_map: &str,
    room_code: &str,
    area_prefix: &str,
    room_no: u16,
    is_dark_room: bool,
    flashlight_on: bool,
    player_pos: Vec3,
    player_yaw_deg: f32,
    cam_eye: Vec3,
    cam_target: Vec3,
    with_kg2: bool,
    out_prefix: &str,
) {
    let Some((james_gpu, james_bgs, james_mdl, james_anm)) = load_chr_asset(
        ctx,
        data_dir,
        "chr/jms/hhh_jms.mdl",
        "chr/jms/jms_basic1.anm",
    ) else {
        return;
    };
    let james_skin = skin_static_actor_at(
        &james_mdl,
        &james_anm,
        1.0,
        player_pos,
        player_yaw_deg.to_radians(),
    );

    for enhanced in [false, true] {
        let profile = if enhanced {
            LightingProfile::NativeEnhanced
        } else {
            LightingProfile::Ps2Authentic
        };
        let quality = if enhanced {
            WorldTextureQuality::Ai4kMaster
        } else {
            WorldTextureQuality::OriginalPs2
        };
        let env = lookup_draw_env(area_prefix, room_no).expect("DrawEnvData");
        let darkness = evaluate_room_darkness(&RoomDarknessInput {
            packed_map_id: packed_map_id_from_draw_env(env),
            room_id: sh2_core::lighting::darkness_room_id_from_code(room_code),
            chapter: ShadowChapter::MainScenario,
            is_dark_room,
            has_flashlight: true,
            flashlight_on,
            flag_625_set: true,
            world_color_rgb: Some(env.effective_fog_color_rgb(is_dark_room)),
            lighting_profile: profile,
        });

        let map = load_map_for_quality_from_roots_with_fixes(rel_map, room_code, quality, enhanced)
            .expect("load gameplay map");
        let map_assets = MapTierAssets::from_map(ctx, map);

        let view = Mat4::look_at_rh(cam_eye, cam_target, Vec3::NEG_Y);
        let (proj, inv_proj) = ctx.perspective_projection(50.0_f32.to_radians(), 25.0, 20_000.0);
        ctx.update_camera(proj * view, inv_proj, cam_eye);

        let env_lum = env.ambient[0].max(env.ambient[1]).max(env.ambient[2]);
        let amb_scale = (env_lum * 2.2).clamp(0.25, 2.2)
            * if is_dark_room {
                darkness.ambient_scale
            } else {
                1.0
            };
        let spot_pos = player_pos + Vec3::new(0.0, -1350.0, 0.0);
        let yaw = player_yaw_deg.to_radians();
        let spot_dir = Vec3::new(yaw.sin(), 0.05, yaw.cos()).normalize();
        let outer_cos = env.flashlight_outer_rad.cos();

        let mut pool = CharacterLightPool::new();
        for (i, dl) in env.directional_lights.iter().enumerate() {
            let col = Vec3::from_array(env.effective_directional_light_color(i));
            let dir = Vec3::from_array(dl.direction).normalize_or(Vec3::Z);
            if i == 0 || col.max_element() > 1e-4 {
                pool.set_parallel(i, dir, col);
            }
        }
        let fl_rgb = if flashlight_on && is_dark_room {
            evaluate_ps2_flashlight_rgb(Some(env), 1.0, profile)
        } else {
            [0.0; 3]
        };
        if flashlight_on && is_dark_room {
            pool.set_spot(
                8,
                spot_pos,
                spot_dir,
                Vec3::from_array(fl_rgb),
                outer_cos,
                (PS2_DEFAULT_FLASHLIGHT_NEAR_MM, darkness.flashlight_reach_mm),
            );
        }
        let mut aux = [ParallelLightParams::default(); 3];
        for i in 1..3 {
            let col = env.effective_directional_light_color(i);
            if col[0].max(col[1]).max(col[2]) > 1e-4 {
                aux[i] = ParallelLightParams {
                    direction: env.directional_lights[i].direction,
                    color: col,
                    enabled: true,
                };
            }
        }
        let mut spot = if is_dark_room {
            let mut u = SpotlightUniforms {
                position: [spot_pos.x, spot_pos.y, spot_pos.z, 1.0],
                direction_inner: [spot_dir.x, spot_dir.y, spot_dir.z, PS2_FLASHLIGHT_INNER_COS],
                color_outer: [fl_rgb[0], fl_rgb[1], fl_rgb[2], outer_cos],
                ambient_tint: [1.0, 1.0, 1.0, amb_scale],
                fill_and_range: [
                    darkness.camera_fill_k,
                    darkness.flashlight_reach_mm,
                    darkness.flash_level,
                    0.0,
                ],
                ..Default::default()
            };
            u.set_ps2_falloff(
                PS2_DEFAULT_FLASHLIGHT_NEAR_MM,
                darkness.flashlight_reach_mm,
                false,
            );
            u.set_primary_spot_prescaled_2x(flashlight_on);
            u
        } else {
            let d = Vec3::from_array(env.directional_lights[0].direction).normalize_or(Vec3::Y);
            let c = env.effective_directional_light_color(0);
            let far_pos = spot_pos - d * 50_000.0;
            SpotlightUniforms {
                position: [far_pos.x, far_pos.y, far_pos.z, 0.0],
                direction_inner: [d.x, d.y, d.z, -1.0],
                color_outer: [c[0], c[1], c[2], -1.0],
                ambient_tint: [1.0, 1.0, 1.0, amb_scale],
                fill_and_range: [0.0, 1_000_000.0, 0.0, 0.0],
                ..Default::default()
            }
        };
        spot.set_parallel_lights(&aux);
        spot.set_gun_and_dark_trim(0.0, darkness.flash_level, is_dark_room);
        spot.set_draw_env_constants(env, 0.0, darkness.flash_level, is_dark_room, profile);

        ctx.update_gameplay_character_light_pool(Some((pool, is_dark_room, false)));
        ctx.update_jms_gun_light(sh2_renderer::light::GUN_LIGHT_JMS_BASE_OFFSET);
        ctx.update_spotlight(&spot);
        configure_proof_mode(ctx, enhanced);
        ctx.set_shadow_composite_mode(if is_dark_room {
            ShadowCompositeMode::Multiplicative
        } else {
            ShadowCompositeMode::Subtractive
        });
        if enhanced && is_dark_room {
            let cl_lights = build_clustered_light_inputs(
                &spot,
                Some(env),
                None,
                flashlight_on,
                flashlight_on,
                true,
                0.5,
                false,
            );
            if flashlight_on {
                assert_eq!(
                    cl_lights.len(),
                    1,
                    "{room_code} must not double-upload BG spotlight when FL is ON"
                );
            }
            ctx.update_clustered_lights(&cl_lights);
        } else {
            ctx.update_clustered_lights(&[]);
        }
        if with_kg2 {
            upload_room_kg2_shadow_volume(
                ctx,
                data_dir,
                room_code,
                env.stage_id as i16,
                env.room_no as i16,
                flashlight_on,
                spot_dir.to_array(),
                spot_pos.to_array(),
                outer_cos,
                cam_eye.to_array(),
                player_pos.z,
                0.625,
            );
            ctx.update_shadow_config(
                if enhanced {
                    ShadowQualityMode::EnhancedEditionSoft
                } else {
                    ShadowQualityMode::ClassicPs2Stencil
                },
                0.625,
                if enhanced { 0.5 } else { 1.0 },
            );
            ctx.set_shadow_blur_opacity(0.625);
        } else {
            ctx.update_shadow_volumes(&[], &[], 0.5);
        }
        ctx.set_room_clear_color(
            is_dark_room,
            Some(env.effective_clear_color_rgba(is_dark_room, false, false)),
        );
        upload_room_fog(ctx, room_code, cam_eye.y, player_pos.y, enhanced);

        let skel: [SkeletalDrawItem<'_>; 1] =
            [(&james_gpu, &james_skin, Some(james_bgs.as_slice()))];
        ctx.render_scene(
            Some(&map_assets.gpu_map),
            Some(&map_assets.texture_bind_groups),
            &skel,
        );
        let rgba = readback_ldr(ctx, out_prefix);
        let tag = if enhanced { "enhanced" } else { "vanilla" };
        let luma = mean_luma(&rgba);
        assert!(
            luma > 0.5,
            "{out_prefix}_{tag} rendered black (luma={luma})"
        );
        save_preview_png_in_env_dir(
            "SH2_442_VISUAL_PROOF_DIR",
            &format!("{out_prefix}_{tag}.png"),
            &rgba,
            PROOF_W,
            PROOF_H,
        );
    }
}

#[test]
fn sh2_442_lighting_p4_visual_proof() {
    let resolver = AssetPathResolver::resolve();
    let data_dir = resolver.data_dir;
    if !data_dir.is_dir() {
        return;
    }
    let mut ctx = RenderContext::new_headless(RendererConfig {
        width: PROOF_W,
        height: PROOF_H,
        enable_hdr: true,
        enable_fog: true,
        enable_post: true,
    })
    .expect("headless GPU context");

    // 1. ru25 (`red_taiketsu`, demo 84) — hair cap vs cards cohesion
    render_cutscene_proof(
        &mut ctx,
        "red_taiketsu",
        "bg/ru/ru25.map",
        "ru25",
        "RU",
        25,
        538.0,
        "ru25_red_taiketsu",
    );
    // 2. bw01 (`bp_edi_1`, demo 25) — hair check
    render_cutscene_proof(
        &mut ctx,
        "bp_edi_1",
        "bg/bw/bw01.map",
        "bw01",
        "BW",
        1,
        253.5,
        "bw01_bp_edi_1",
    );
    // 3. ps85 (`ikiteruka_1`, frame 328.4) — soft shadow blur edge bleed check (`ClassicPs2Stencil` vs `EnhancedEditionSoft` bilateral)
    render_cutscene_proof(
        &mut ctx,
        "ikiteruka_1",
        "bg/ps/ps85.map",
        "ps85",
        "PS",
        85,
        328.4,
        "ps85_shadow_blur",
    );
    // 4. ap30 — single BG spotlight + no double-spot when FL is ON
    render_gameplay_proof(
        &ctx,
        &data_dir,
        "bg/ap/ap30.map",
        "ap30",
        "AP",
        30,
        true,
        true,
        Vec3::new(-20_100.0, 0.0, 21_200.0),
        180.0,
        Vec3::new(-20_550.0, -1_200.0, 22_400.0),
        Vec3::new(-20_000.0, -900.0, 20_000.0),
        true,
        "ap30_single_spot",
    );
    // 5. ru49 — FL-OFF actor-to-BG consistency in Vanilla PS2 vs `NativeEnhanced`
    render_gameplay_proof(
        &ctx,
        &data_dir,
        "bg/ru/ru49.map",
        "ru49",
        "RU",
        49,
        true,
        false,
        Vec3::new(98_273.95, 0.0, -19_938.2),
        93.5,
        Vec3::new(96_900.0, -1550.0, -20_020.0),
        Vec3::new(98_273.95, -1150.0, -19_938.2),
        false,
        "ru49_fl_off",
    );
    // 6. ob01 — dense-fog hair regression check
    let ob_player = Vec3::new(2_925.87, 431.67, -867.89);
    render_gameplay_proof(
        &ctx,
        &data_dir,
        "bg/ob/ob01.map",
        "ob01",
        "OB",
        1,
        false,
        false,
        ob_player,
        0.0,
        ob_player + Vec3::new(0.0, -880.0, -520.0),
        ob_player + Vec3::new(0.0, -840.0, 0.0),
        false,
        "ob01_dense_fog_hair",
    );
}
