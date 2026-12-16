//! Layer 4 offscreen visual proof tests (`SH2-347`):
//! - Restroom `er01.map` Daytime 3-parallel lighting via `sh2gfw_Get_NightOrDay()` (`shadow_darkness == 0`)
//!   and exact `DrawEnvData` `c19..c22` constants (`base_amb_scale = 1.0`, zero `env_lum * 2.2` heuristic).
//! - Wood Side Apartments Room 205 (`ap30.map`) Nighttime James pocket flashlight via
//!   `evaluate_ps2_flashlight_rgb` (`DrawEnvData.flashlight_color` `[7.0; 3]` -> `[1.05; 3]`,
//!   `PS2_FLASHLIGHT_INNER_COS = 1.0`) in both strict Vanilla PS2 (`6000 mm`) and Enhanced (`8500 mm`) modes.

use sh2_assets::AssetPathResolver;
use sh2_core::config::{LightingProfile, WorldTextureQuality};
use sh2_core::lighting::{
    evaluate_ps2_flashlight_rgb, evaluate_room_darkness, packed_map_id_from_draw_env,
    resolve_base_ambient_scale, resolve_room_draw_env_and_night_mode, RoomDarknessInput,
    ShadowChapter, PS2_FLASHLIGHT_INNER_COS,
};
use sh2_core::scenario::ScenarioKind;
use sh2_renderer::light::{ParallelLightParams, SpotlightUniforms, PS2_DEFAULT_FLASHLIGHT_NEAR_MM};
use sh2_renderer::{RenderContext, RendererConfig};

use super::harness::{readback_ldr, save_preview_png_in_env_dir, setup_classic_ps2_fog};

fn mean_luma(rgba: &[u8]) -> f32 {
    let mut sum = 0.0f64;
    let count = (rgba.len() / 4).max(1) as f64;
    for px in rgba.as_chunks::<4>().0 {
        sum += 0.2126 * f64::from(px[0]) + 0.7152 * f64::from(px[1]) + 0.0722 * f64::from(px[2]);
    }
    (sum / count) as f32
}

#[test]
fn test_sh2_347_er01_daytime_and_ap30_flashlight_parity_visual() {
    use crate::assets::{load_map_for_quality_from_roots, MapTierAssets};

    let resolver = AssetPathResolver::resolve();
    if !resolver.data_dir.join("bg/er/er01.map").exists()
        || !resolver.data_dir.join("bg/ap/ap30.map").exists()
    {
        eprintln!("[SH2-347] Skipping visual proof: retail er01.map or ap30.map not available");
        return;
    }

    let Some(ctx) = RenderContext::new_headless(RendererConfig {
        width: 640,
        height: 360,
        enable_hdr: true,
        enable_fog: true,
        enable_post: true,
    }) else {
        eprintln!("[SH2-347] Skipping headless GPU test (no adapter)");
        return;
    };

    // 1. Restroom `er01.map` — strict Vanilla PS2 Daytime (`sh2gfw_Get_NightOrDay() == 0`).
    let (er01_env, er01_is_night) = resolve_room_draw_env_and_night_mode(
        "ER",
        1,
        "er01",
        false,
        ScenarioKind::LetterFromSilentHeaven,
        LightingProfile::Ps2Authentic,
    );
    let er01_env = er01_env.expect("ER 1 DrawEnvData");
    assert!(!er01_is_night, "er01 must resolve as Daytime");
    let er01_map =
        load_map_for_quality_from_roots("bg/er/er01.map", "er01", WorldTextureQuality::OriginalPs2)
            .expect("load er01.map");
    let er01_assets = MapTierAssets::from_map(&ctx, er01_map);

    let er_eye = glam::Vec3::new(-18_400.0, -1_500.0, 21_400.0);
    let er_target = glam::Vec3::new(-20_000.0, -1_300.0, 20_430.0);
    let er_view = glam::Mat4::look_at_rh(er_eye, er_target, glam::Vec3::NEG_Y);
    let (proj, inv_proj) = ctx.perspective_projection(45.0_f32.to_radians(), 50.0, 10_000.0);
    ctx.update_camera(proj * er_view, inv_proj, er_eye);
    setup_classic_ps2_fog(&ctx, 0x01);

    let p0 = er01_env.directional_lights[0];
    let p0_dir = glam::Vec3::from_array(p0.direction).normalize_or(glam::Vec3::Y);
    let far_pos = er_eye - p0_dir * 50_000.0;
    let mut u_er01 = SpotlightUniforms {
        position: [far_pos.x, far_pos.y, far_pos.z, 0.0],
        direction_inner: [p0_dir.x, p0_dir.y, p0_dir.z, -1.0],
        color_outer: [p0.color[0], p0.color[1], p0.color[2], -1.0],
        ambient_tint: [1.0, 1.0, 1.0, resolve_base_ambient_scale(1.0)],
        fill_and_range: [0.0, 1_000_000.0, 0.0, 0.0],
        ..Default::default()
    };
    let aux = [
        ParallelLightParams::default(),
        ParallelLightParams {
            direction: er01_env.directional_lights[1].direction,
            color: er01_env.directional_lights[1].color,
            enabled: true,
        },
        ParallelLightParams {
            direction: er01_env.directional_lights[2].direction,
            color: er01_env.directional_lights[2].color,
            enabled: true,
        },
    ];
    u_er01.set_parallel_lights(&aux);
    u_er01.set_draw_env_constants(
        &er01_env,
        0.0,
        0.0,
        er01_is_night,
        LightingProfile::Ps2Authentic,
    );
    ctx.update_spotlight(&u_er01);
    ctx.render_scene(
        Some(&er01_assets.gpu_map),
        Some(&er01_assets.texture_bind_groups),
        &[],
    );
    let rgba_er01 = readback_ldr(&ctx, "sh2_347_er01_vanilla");
    save_preview_png_in_env_dir(
        "SH2_PREVIEW_OUT",
        "sh2_347_er01_vanilla.png",
        &rgba_er01,
        640,
        360,
    );
    let luma_er01 = mean_luma(&rgba_er01);
    assert!(
        (15.0..=210.0).contains(&luma_er01),
        "er01 Vanilla daytime luma out of authentic range: {luma_er01:.2}"
    );

    // 2. Dark room `ap30.map` with James's flashlight ON — Vanilla PS2 vs Enhanced.
    let ap30_map =
        load_map_for_quality_from_roots("bg/ap/ap30.map", "ap30", WorldTextureQuality::OriginalPs2)
            .expect("load ap30.map");
    let ap30_assets = MapTierAssets::from_map(&ctx, ap30_map);
    let ap_eye = glam::Vec3::new(-18_600.0, -1_250.0, 20_200.0);
    let ap_target = glam::Vec3::new(-20_000.0, -650.0, 22_000.0);
    let ap_view = glam::Mat4::look_at_rh(ap_eye, ap_target, glam::Vec3::NEG_Y);
    let fl_dir = (ap_target - ap_eye).normalize();
    ctx.update_camera(proj * ap_view, inv_proj, ap_eye);
    setup_classic_ps2_fog(&ctx, 0x17);

    for (profile, filename) in [
        (
            LightingProfile::Ps2Authentic,
            "sh2_347_ap30_flashlight_vanilla.png",
        ),
        (
            LightingProfile::EnhancedEdition,
            "sh2_347_ap30_flashlight_enhanced.png",
        ),
    ] {
        let (ap_env, ap_is_night) = resolve_room_draw_env_and_night_mode(
            "AP",
            30,
            "ap30",
            false,
            ScenarioKind::LetterFromSilentHeaven,
            profile,
        );
        let ap_env = ap_env.expect("AP 30 DrawEnvData");
        assert!(ap_is_night, "ap30 must resolve as Nighttime");

        let darkness = evaluate_room_darkness(&RoomDarknessInput {
            packed_map_id: packed_map_id_from_draw_env(&ap_env),
            room_id: Some(0x17),
            chapter: ShadowChapter::MainScenario,
            is_dark_room: ap_is_night,
            has_flashlight: true,
            flashlight_on: true,
            flag_625_set: true,
            world_color_rgb: Some(ap_env.clear_color_rgb),
            lighting_profile: profile,
        });
        let fl_rgb = evaluate_ps2_flashlight_rgb(Some(&ap_env), 1.0, profile);
        let outer_cos = ap_env.flashlight_outer_rad.cos();
        let mut u_spot = SpotlightUniforms {
            position: [ap_eye.x, ap_eye.y, ap_eye.z, 1.0],
            direction_inner: [fl_dir.x, fl_dir.y, fl_dir.z, PS2_FLASHLIGHT_INNER_COS],
            color_outer: [fl_rgb[0], fl_rgb[1], fl_rgb[2], outer_cos],
            ambient_tint: [
                1.0,
                1.0,
                1.0,
                resolve_base_ambient_scale(1.0) * darkness.ambient_scale,
            ],
            fill_and_range: [
                darkness.camera_fill_k,
                darkness.flashlight_reach_mm,
                darkness.flash_level,
                0.0,
            ],
            ..Default::default()
        };
        u_spot.set_ps2_falloff(
            PS2_DEFAULT_FLASHLIGHT_NEAR_MM,
            darkness.flashlight_reach_mm,
            false,
        );
        u_spot.set_draw_env_constants(&ap_env, 0.0, 0.0, ap_is_night, profile);
        ctx.update_spotlight(&u_spot);
        ctx.render_scene(
            Some(&ap30_assets.gpu_map),
            Some(&ap30_assets.texture_bind_groups),
            &[],
        );
        let rgba = readback_ldr(&ctx, filename);
        save_preview_png_in_env_dir("SH2_PREVIEW_OUT", filename, &rgba, 640, 360);
        let luma = mean_luma(&rgba);
        assert!(
            (8.0..=180.0).contains(&luma),
            "{filename} luma out of authentic dark-room flashlight range: {luma:.2}"
        );
    }
}
