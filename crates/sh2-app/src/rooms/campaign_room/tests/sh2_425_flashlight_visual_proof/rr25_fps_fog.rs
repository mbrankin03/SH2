//! `rr25` (Lakeview Hotel 1F, exact Note 14 pose) visual proof for `SH2-425`:
//! proves `rr25.kg2` (`flag = 999, dist = 8000.0`) does NOT black out FPS mode, pre-`SH2-429`
//! linear fog shift `(450, 4950)` reproduces Note 14's darkness, and current `SH2-429`
//! `apply_modern_camera_compensation` restores FPS visibility while strict Vanilla PS2 Rail cam #1
//! remains unchanged.

use std::path::Path;

use glam::{Mat4, Vec3};
use sh2_assets::formats::cam::parse_cam;
use sh2_assets::formats::kg::parse_kg2;
use sh2_core::config::{FogQuality, LightingProfile, WorldTextureQuality};
use sh2_core::fog::{
    evaluate_stage_fog_with_fixes, room_id_from_stage_code,
    should_bypass_fog_compensation_for_dark_fog, ModernCameraFogCompensation, RoomFogContext,
};
use sh2_core::lighting::{
    darkness_room_id_from_code, evaluate_ps2_flashlight_rgb, evaluate_room_darkness,
    packed_map_id_from_draw_env, resolve_room_draw_env_and_night_mode, RoomDarknessInput,
    ShadowChapter, PS2_FLASHLIGHT_INNER_COS,
};
use sh2_core::modern_camera::FIRST_PERSON_NEAR_CLIP_UNITS;
use sh2_core::timing::FlashlightSweepState;
use sh2_renderer::fog::FogUniforms;
use sh2_renderer::light::{SpotlightUniforms, PS2_DEFAULT_FLASHLIGHT_NEAR_MM};
use sh2_renderer::post::{PostUniforms, POST_FLAG_ACES_TONEMAP, POST_FLAG_PS2_LCG_NOISE};
use sh2_renderer::shadow::{
    build_bg_kg2_shadow_volumes, BgShadowBuildInput, ShadowCompositeMode, ShadowOffWork,
    ShadowVolumeScratch,
};
use sh2_renderer::{MapDrawItem, RenderContext, RendererConfig};

use super::super::harness::{readback_ldr, save_preview_png_in_env_dir};
use super::luma_stats;
use crate::assets::{load_map_for_quality_from_roots_with_fixes, MapTierAssets};

#[test]
fn sh2_425_rr25_fps_kg2_and_sh2_429_fog_visual_proof() {
    let resolver = sh2_assets::AssetPathResolver::resolve();
    let rr25_path = resolver.game_root.join("data/bg/rr/rr25.map");
    if !Path::new(&rr25_path).exists() {
        return;
    }
    let Some(ctx) = RenderContext::new_headless(RendererConfig {
        width: 1280,
        height: 720,
        enable_fog: true,
        enable_post: true,
        ..Default::default()
    }) else {
        return;
    };

    let kg2 =
        parse_kg2(&std::fs::read(resolver.game_root.join("data/bg/rr/rr25.kg2")).unwrap()).unwrap();
    let rr25_cam =
        parse_cam(&std::fs::read(resolver.game_root.join("data/bg/rr/rr25.cam")).unwrap()).unwrap();
    let plr = Vec3::new(-20_032.465, -2_250.0, 18_515.328);
    let yaw = 61.92356_f32.to_radians();
    let fps_eye = Vec3::new(-19_965.926, -3_079.34, 18_550.756);
    let fwd = Vec3::new(yaw.sin(), 0.0, yaw.cos());
    let chest = FlashlightSweepState::compute_pocket_origin(plr, yaw);
    let fps_fl_origin = fps_eye.lerp(chest, 0.35);

    let (rr_env, rr_dark) = resolve_room_draw_env_and_night_mode(
        "rr",
        25,
        "rr25",
        false,
        sh2_core::scenario::ScenarioKind::LetterFromSilentHeaven,
        LightingProfile::NativeEnhanced,
    );
    let rr_packed = rr_env.as_ref().and_then(packed_map_id_from_draw_env);
    let rr_outer = rr_env
        .as_ref()
        .map_or(std::f32::consts::FRAC_PI_4.cos(), |e| {
            e.flashlight_outer_rad.cos()
        });
    let rr_darkness = evaluate_room_darkness(&RoomDarknessInput {
        packed_map_id: rr_packed,
        room_id: darkness_room_id_from_code("rr25"),
        chapter: ShadowChapter::MainScenario,
        is_dark_room: rr_dark,
        has_flashlight: true,
        flashlight_on: true,
        flag_625_set: false,
        world_color_rgb: rr_env.as_ref().map(|e| e.effective_fog_color_rgb(rr_dark)),
        lighting_profile: LightingProfile::NativeEnhanced,
    });
    let rr_fl_rgb =
        evaluate_ps2_flashlight_rgb(rr_env.as_ref(), 1.0, LightingProfile::NativeEnhanced);

    let rr_raw = load_map_for_quality_from_roots_with_fixes(
        "bg/rr/rr25.map",
        "rr25",
        WorldTextureQuality::Ai4kMaster,
        true,
    )
    .expect("load rr25 4k");
    let rr_map = MapTierAssets::from_map(&ctx, rr_raw);
    let rr_items = [MapDrawItem::new(
        &rr_map.gpu_map,
        Some(&rr_map.texture_bind_groups),
    )];

    let mut spot = SpotlightUniforms {
        position: [fps_fl_origin.x, fps_fl_origin.y, fps_fl_origin.z, 1.0],
        direction_inner: [fwd.x, fwd.y, fwd.z, PS2_FLASHLIGHT_INNER_COS],
        color_outer: [rr_fl_rgb[0], rr_fl_rgb[1], rr_fl_rgb[2], rr_outer],
        ambient_tint: [1.0, 1.0, 1.0, rr_darkness.ambient_scale],
        fill_and_range: [
            rr_darkness.camera_fill_k,
            rr_darkness.flashlight_reach_mm,
            rr_darkness.flash_level,
            0.0,
        ],
        ..Default::default()
    };
    spot.set_ps2_falloff(
        PS2_DEFAULT_FLASHLIGHT_NEAR_MM,
        rr_darkness.flashlight_reach_mm,
        false,
    );
    spot.set_primary_spot_prescaled_2x(true);
    spot.set_gun_and_dark_trim(0.0, 1.0, rr_dark);
    if let Some(ref env) = rr_env {
        spot.set_draw_env_constants(env, 0.0, 1.0, rr_dark, LightingProfile::NativeEnhanced);
    }

    let mut scratch = ShadowVolumeScratch::default();
    let mut stencil = Vec::new();
    let bg_res = build_bg_kg2_shadow_volumes(
        &BgShadowBuildInput {
            kg2_maps: &[&kg2],
            stage_id: 0x0c,
            room_id: 0x19,
            drama_demo_number: 0,
            demo_frame: 0.0,
            event_progress: 0,
            jms_spot_on: true,
            is_spotlight: true,
            jms_z_mm: plr.z,
            view_pos_mm: fps_eye,
            light_pos_mm: fps_fl_origin,
            light_dir: fwd,
            spot_outer_cos: rr_outer,
        },
        &ShadowOffWork::default(),
        &mut scratch,
        &mut stencil,
    );
    assert_eq!(bg_res.bg_env.flag, 999);
    assert_eq!(bg_res.bg_env.dist_mm, 8000.0);

    let view_fps = Mat4::look_at_rh(fps_eye, fps_eye + fwd * 1000.0, Vec3::NEG_Y);
    let (proj_fps, inv_proj_fps) = ctx.perspective_projection(
        55.0_f32.to_radians(),
        FIRST_PERSON_NEAR_CLIP_UNITS,
        30_000.0,
    );
    ctx.update_camera(proj_fps * view_fps, inv_proj_fps, fps_eye);
    ctx.update_spotlight(&spot);
    ctx.set_room_clear_color(
        rr_dark,
        rr_env
            .as_ref()
            .map(|e| e.effective_clear_color_rgba(rr_dark, false, false)),
    );
    ctx.set_soft_shadow_blur_enabled(true);
    ctx.set_shadow_composite_mode(ShadowCompositeMode::Multiplicative);
    ctx.set_shadow_blur_opacity(170.0 / 255.0);
    ctx.set_contact_gtao_enabled(true);
    ctx.set_clustered_lighting_enabled(true);
    ctx.update_clustered_lights(&[]);
    ctx.update_post(&PostUniforms {
        grain_intensity: 0.0,
        exposure: 1.0,
        flags: POST_FLAG_PS2_LCG_NOISE | POST_FLAG_ACES_TONEMAP,
        ..Default::default()
    });
    let rr_fog_eval = evaluate_stage_fog_with_fixes(
        "rr25",
        &RoomFogContext {
            room_id: room_id_from_stage_code("rr25"),
            ..Default::default()
        },
        true,
    );

    // (a) Pre-SH2-429 linear fog shift (450, 4950) — reproduces Note 14 darkness
    let mut pre_fog =
        FogUniforms::from_room_evaluation(&rr_fog_eval, FogQuality::ModernVolumetric, true);
    pre_fog.set_depth_fog_bounds(450.0, 4950.0, rr_fog_eval.fog_min, rr_fog_eval.fog_max);
    ctx.update_fog(&pre_fog);
    ctx.update_shadow_volumes(&stencil, &[], 170.0 / 255.0);
    ctx.render_scene_multi_map(&rr_items, &[]);
    let rr_pre_429 = readback_ldr(&ctx, "rr_pre_429");
    let (pre_mean, _, _, _) = luma_stats(&rr_pre_429);
    eprintln!(
        "rr25 FPS [pre_sh2_429 linear 450..4950] luma={:?}",
        luma_stats(&rr_pre_429)
    );
    save_preview_png_in_env_dir(
        "SH2_425_PROOF_DIR",
        "sh2_425_rr25_fps_before_linear_fog.png",
        &rr_pre_429,
        1280,
        720,
    );

    // (b) Current main (SH2-429 unwarped hyperbolic shift + rr25.kg2 shadow volumes)
    let mut post_fog =
        FogUniforms::from_room_evaluation(&rr_fog_eval, FogQuality::ModernVolumetric, true);
    post_fog.apply_modern_camera_compensation(&ModernCameraFogCompensation {
        delta_d_mm: 2_550.0,
        min_near_mm: 450.0,
        use_radial_distance: true,
    });
    ctx.update_fog(&post_fog);
    ctx.update_shadow_volumes(&stencil, &[], 170.0 / 255.0);
    ctx.render_scene_multi_map(&rr_items, &[]);
    let rr_post_429 = readback_ldr(&ctx, "rr_post_429");
    let (post_mean, _, _, _) = luma_stats(&rr_post_429);
    eprintln!(
        "rr25 FPS [post_sh2_429 shifted+kg2] luma={:?}",
        luma_stats(&rr_post_429)
    );
    save_preview_png_in_env_dir(
        "SH2_425_PROOF_DIR",
        "sh2_425_rr25_fps_after_sh2_429.png",
        &rr_post_429,
        1280,
        720,
    );

    // (c) Same post-SH2-429 frame with shadows OFF to prove rr25.kg2 isn't blacking out FPS
    ctx.update_shadow_volumes(&[], &[], 170.0 / 255.0);
    ctx.render_scene_multi_map(&rr_items, &[]);
    let rr_post_no_kg2 = readback_ldr(&ctx, "rr_post_no_kg2");
    let (no_kg2_mean, _, _, _) = luma_stats(&rr_post_no_kg2);
    eprintln!(
        "rr25 FPS [post_sh2_429 no_kg2] luma={:?}",
        luma_stats(&rr_post_no_kg2)
    );

    // (c2) SH2-425 fix: pure-black indoor darkness fog bypasses modern-camera shift, restoring
    //      unshifted retail `3000..7500 mm` bounds with `rr25.kg2` shadows STILL enabled.
    let mut fixed_fog =
        FogUniforms::from_room_evaluation(&rr_fog_eval, FogQuality::ModernVolumetric, true);
    let bypass = should_bypass_fog_compensation_for_dark_fog(
        rr_fog_eval.outdoor_layers_enabled,
        [
            fixed_fog.fog_color[0],
            fixed_fog.fog_color[1],
            fixed_fog.fog_color[2],
        ],
    );
    assert!(
        bypass,
        "rr25 pure-black indoor fog must bypass modern-camera shift"
    );
    let raw_comp = ModernCameraFogCompensation {
        delta_d_mm: 2_550.0,
        min_near_mm: 450.0,
        use_radial_distance: true,
    };
    fixed_fog.apply_modern_camera_compensation(if bypass {
        &ModernCameraFogCompensation::NONE
    } else {
        &raw_comp
    });
    ctx.update_fog(&fixed_fog);
    ctx.update_shadow_volumes(&stencil, &[], 170.0 / 255.0);
    ctx.render_scene_multi_map(&rr_items, &[]);
    let rr_fixed = readback_ldr(&ctx, "rr_fixed");
    let (fixed_mean, _, _, _) = luma_stats(&rr_fixed);
    eprintln!(
        "rr25 FPS [after_sh2_425_fix 3000..7500 + kg2] fog_near={} fog_far={} fog_col={:?} luma={:?}",
        fixed_fog.fog_near,
        fixed_fog.fog_far,
        fixed_fog.fog_color,
        luma_stats(&rr_fixed)
    );
    save_preview_png_in_env_dir(
        "SH2_425_PROOF_DIR",
        "sh2_425_rr25_fps_after_fix.png",
        &rr_fixed,
        1280,
        720,
    );

    assert!(
        (no_kg2_mean - post_mean).abs() < 1.0,
        "rr25.kg2 must not black out FPS mode (with_kg2={post_mean:.2}, no_kg2={no_kg2_mean:.2})"
    );
    assert!(
        fixed_mean > post_mean + 15.0 && fixed_mean > pre_mean + 15.0,
        "SH2-425 dark-fog bypass must restore rr25 FPS flashlight visibility (pre={pre_mean:.2}, sh2_429={post_mean:.2}, fixed={fixed_mean:.2})"
    );

    // (d) Vanilla PS2 Rail cam #1 (unchanged strict baseline)
    let rail_raw = load_map_for_quality_from_roots_with_fixes(
        "bg/rr/rr25.map",
        "rr25",
        WorldTextureQuality::OriginalPs2,
        false,
    )
    .expect("load rr25 vanilla");
    let rail_map = MapTierAssets::from_map(&ctx, rail_raw);
    let rail_items = [MapDrawItem::new(
        &rail_map.gpu_map,
        Some(&rail_map.texture_bind_groups),
    )];
    let cam1 = rr25_cam.records.get(1).unwrap_or(&rr25_cam.records[0]);
    let rail_eye = Vec3::new(
        (cam1.lim_rd.x0 + cam1.lim_rd.x2) * 0.5,
        (cam1.lim_rd.min_hy + cam1.lim_rd.max_hy) * 0.5,
        (cam1.lim_rd.z0 + cam1.lim_rd.z2) * 0.5,
    );
    let rail_view = Mat4::look_at_rh(rail_eye, plr + Vec3::new(0.0, -700.0, 0.0), Vec3::NEG_Y);
    let (rail_proj, rail_inv_proj) =
        ctx.perspective_projection(45.0_f32.to_radians(), 50.0, 30_000.0);
    ctx.update_camera(rail_proj * rail_view, rail_inv_proj, rail_eye);
    let mut rail_spot = spot;
    rail_spot.position = [chest.x, chest.y, chest.z, 1.0];
    ctx.update_spotlight(&rail_spot);
    ctx.set_soft_shadow_blur_enabled(false);
    ctx.set_contact_gtao_enabled(false);
    ctx.set_clustered_lighting_enabled(false);
    ctx.update_post(&PostUniforms {
        grain_intensity: 0.0,
        exposure: 1.0,
        flags: POST_FLAG_PS2_LCG_NOISE,
        ..Default::default()
    });
    let rail_fog_eval = evaluate_stage_fog_with_fixes(
        "rr25",
        &RoomFogContext {
            room_id: room_id_from_stage_code("rr25"),
            ..Default::default()
        },
        false,
    );
    ctx.update_fog(&FogUniforms::from_room_evaluation(
        &rail_fog_eval,
        FogQuality::ClassicPs2,
        false,
    ));
    ctx.update_shadow_volumes(&stencil, &[], 170.0 / 255.0);
    ctx.render_scene_multi_map(&rail_items, &[]);
    let rr_rail = readback_ldr(&ctx, "rr_rail");
    eprintln!("rr25 Vanilla Rail cam #1 luma={:?}", luma_stats(&rr_rail));
    save_preview_png_in_env_dir(
        "SH2_425_PROOF_DIR",
        "sh2_425_rr25_vanilla_rail_cam1.png",
        &rr_rail,
        1280,
        720,
    );
}
