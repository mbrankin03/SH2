//! Headless GPU integration & retail-asset visual verification tests for `SH2-11`:
//! Clustered Forward+ 3D light grid, `4096x4096` multi-light shadow atlas, and
//! cluster-indexed multi-light volumetric fog god rays.

use std::path::PathBuf;

use sh2_assets::{AssetPathResolver, TextureLoader};
use sh2_core::config::{AppConfig, EnhancedPreset, FogQuality, LightingProfile, ShadowQualityMode};
use sh2_core::lighting::{apply_draw_env_fixes, lookup_draw_env, PS2_FLASHLIGHT_COLOR_SCALE};
use sh2_renderer::fog::FogUniforms;
use sh2_renderer::light::{
    ClusterLightKind, ClusteredLightInput, SpotlightUniforms, PS2_DEFAULT_FLASHLIGHT_NEAR_MM,
};
use sh2_renderer::shadow::ShadowTileSize;
use sh2_renderer::{RenderContext, RendererConfig};

use super::harness::{mean_luma, readback_ldr_rgba8, save_png_rgba, upload_map_for_tier};

fn mean_abs_diff(a: &[u8], b: &[u8]) -> f32 {
    assert_eq!(a.len(), b.len());
    let sum: f64 = a
        .iter()
        .zip(b.iter())
        .map(|(&x, &y)| f64::from(x.abs_diff(y)))
        .sum();
    (sum / (a.len().max(1) as f64)) as f32
}

#[test]
fn sh2_11_presets_gate_clustered_lighting_strictly_out_of_vanilla_and_sh2ee() {
    let mut cfg = AppConfig::default();
    assert!(
        !cfg.video.clustered_lighting,
        "clustered_lighting must default to false"
    );

    cfg.apply_enhanced_preset(EnhancedPreset::Ps2Authentic);
    assert!(!cfg.video.clustered_lighting);
    assert_eq!(cfg.detect_enhanced_preset(), EnhancedPreset::Ps2Authentic);

    cfg.apply_enhanced_preset(EnhancedPreset::Sh2ee);
    assert!(!cfg.video.clustered_lighting);
    assert_eq!(cfg.detect_enhanced_preset(), EnhancedPreset::Sh2ee);

    cfg.apply_enhanced_preset(EnhancedPreset::NativeEnhanced);
    assert!(cfg.video.clustered_lighting);
    assert_eq!(cfg.detect_enhanced_preset(), EnhancedPreset::NativeEnhanced);
}

#[test]
fn sh2_11_ap30_room205_vanilla_parity_and_clustered_atlas_god_rays() {
    let resolver = AssetPathResolver::resolve();
    if !resolver.data_dir.exists() {
        return;
    }
    let Some(ctx) = RenderContext::new_headless(RendererConfig {
        width: 960,
        height: 540,
        enable_fog: true,
        enable_post: true,
        ..RendererConfig::default()
    }) else {
        return;
    };

    let loader = TextureLoader::new(&resolver.data_dir, resolver.sh2e_dir.as_deref());
    let (gpu_map, tex_bgs) = upload_map_for_tier(&ctx, &loader, "bg/ap/ap30.map", "ap30", false);

    // Camera positioned inside Wood Side Apartments Room 205 at eye level looking slightly down
    // toward the mannequin dress & shelves (`ap30` BG spotlight at `[-20000, -720, 20000]`).
    let cam_eye = glam::Vec3::new(-18_100.0, -1_220.0, 18_250.0);
    let cam_target = glam::Vec3::new(-20_100.0, -680.0, 20_000.0);
    let view = glam::Mat4::look_at_rh(cam_eye, cam_target, glam::Vec3::NEG_Y);
    let (proj, inv_proj) = ctx.perspective_projection(46.0_f32.to_radians(), 25.0, 25_000.0);
    ctx.update_camera(proj * view, inv_proj, cam_eye);

    let raw_env = lookup_draw_env("AP", 30).expect("AP room 30 DrawEnvData");
    let env_ps2 = apply_draw_env_fixes(raw_env, "ap30", LightingProfile::Ps2Authentic);
    let bg_spot = env_ps2
        .bg_spotlight
        .expect("ap30 verbatim SLUS_202.28 BG spotlight");

    // Primary flashlight aimed into Room 205 toward the mannequin & rear wall
    let fl_pos = glam::Vec3::new(-18_300.0, -1_180.0, 18_350.0);
    let fl_dir = (glam::Vec3::new(-19_900.0, -740.0, 20_000.0) - fl_pos).normalize();
    let mut spot_u = SpotlightUniforms {
        position: [fl_pos.x, fl_pos.y, fl_pos.z, 1.0],
        direction_inner: [fl_dir.x, fl_dir.y, fl_dir.z, 0.90],
        color_outer: [1.18, 1.12, 0.96, 0.72],
        ambient_tint: [1.0, 1.0, 1.0, 0.55],
        fill_and_range: [0.075, 8500.0, 1.0, 0.0],
        ..SpotlightUniforms::default()
    };
    spot_u.set_ps2_falloff(PS2_DEFAULT_FLASHLIGHT_NEAR_MM, 8500.0, false);
    spot_u.set_draw_env_constants(
        &env_ps2,
        0.0,
        0.0,
        true,
        sh2_core::config::LightingProfile::Ps2Authentic,
    );
    ctx.update_spotlight(&spot_u);

    // 1. Strict 1:1 Vanilla PS2 baseline (`clustered_lighting = false`, ClassicPs2 fog, no volumetric god rays)
    let fog_vanilla = FogUniforms {
        fog_color: [0.04, 0.045, 0.055, 1.0],
        fog_near: 1200.0,
        fog_far: 11_000.0,
        density: 0.45,
        depth_fog_params: [0.0, 0.0, 0.02, 0.85],
        layer_transparencies: [0.0, 0.44, 0.0, 0.0], // ClassicPs2, volumetric_light = false
        step_count: 1,
        ..FogUniforms::default()
    };
    ctx.update_fog(&fog_vanilla);
    ctx.update_shadow_config(ShadowQualityMode::ClassicPs2Stencil, 170.0 / 255.0, 1.0);
    ctx.set_clustered_lighting_enabled(false);

    ctx.render_scene(Some(&gpu_map), Some(&tex_bgs), &[]);
    let vanilla_rgba = readback_ldr_rgba8(&ctx);
    let vanilla_luma = mean_luma(&vanilla_rgba);
    assert!(
        vanilla_luma > 3.0 && vanilla_luma < 220.0,
        "Vanilla ap30 render should be visibly lit and non-blown-out (luma={vanilla_luma})"
    );

    // 2. Native Enhanced: Clustered Forward+ ON + 4096x4096 Multi-Light Shadow Atlas + Multi-Light Volumetric God Rays
    let mut fog_vol = fog_vanilla;
    fog_vol.layer_transparencies = [0.0, 0.44, 1.0, 1.0]; // ModernVolumetric + volumetric_light ON
    fog_vol.step_count = 32;
    let _ = FogQuality::ModernVolumetric;
    ctx.update_fog(&fog_vol);
    ctx.update_shadow_config(ShadowQualityMode::NativePcss, 170.0 / 255.0, 0.5);
    ctx.set_clustered_lighting_enabled(true);

    let bg_outer_cos = bg_spot.cos_outer.clamp(0.45, 0.96);
    let clustered_lights = [
        // Hero Slot 0 (2048x2048): James flashlight
        ClusteredLightInput {
            kind: ClusterLightKind::Spot,
            position_mm: fl_pos.to_array(),
            direction: fl_dir.to_array(),
            color: [1.18, 1.12, 0.96],
            near_mm: PS2_DEFAULT_FLASHLIGHT_NEAR_MM,
            far_mm: 8500.0,
            inner_cos: 0.90,
            outer_cos: 0.72,
            casts_shadow: true,
            shadow_tile_size: ShadowTileSize::Hero2048,
            shadow_near_mm: 240.0,
            shadow_opacity: 170.0 / 255.0,
            include_skeletal_shadows: true,
            skip_skeletal_index: None,
            casts_volumetric: true,
            volumetric_gain: 1.0,
            is_primary_flashlight: true,
            character_only: false,
        },
        // Secondary Slot 1 (1024x1024): verbatim `ap30` BG spotlight (Mary's dress flashlight beam)
        ClusteredLightInput {
            kind: ClusterLightKind::Spot,
            position_mm: bg_spot.position,
            direction: bg_spot.direction,
            color: [
                bg_spot.color[0] * PS2_FLASHLIGHT_COLOR_SCALE,
                bg_spot.color[1] * PS2_FLASHLIGHT_COLOR_SCALE,
                bg_spot.color[2] * PS2_FLASHLIGHT_COLOR_SCALE,
            ],
            near_mm: bg_spot.near_dist,
            far_mm: bg_spot.far_dist,
            inner_cos: (bg_outer_cos + 0.08).min(0.99),
            outer_cos: bg_outer_cos,
            casts_shadow: true,
            shadow_tile_size: ShadowTileSize::Medium1024,
            shadow_near_mm: 100.0,
            shadow_opacity: 170.0 / 255.0,
            include_skeletal_shadows: true,
            skip_skeletal_index: None,
            casts_volumetric: true,
            volumetric_gain: 1.0,
            is_primary_flashlight: false,
            character_only: false,
        },
        // Unshadowed warm room point light (demonstrating clustered point light evaluation)
        ClusteredLightInput {
            kind: ClusterLightKind::Point,
            position_mm: [-19_500.0, -1_800.0, 19_200.0],
            color: [0.65, 0.52, 0.38],
            near_mm: 400.0,
            far_mm: 4500.0,
            casts_shadow: false,
            ..Default::default()
        },
    ];
    ctx.update_clustered_lights(&clustered_lights);
    ctx.render_scene(Some(&gpu_map), Some(&tex_bgs), &[]);
    let enhanced_rgba = readback_ldr_rgba8(&ctx);
    let enhanced_luma = mean_luma(&enhanced_rgba);

    let delta = mean_abs_diff(&vanilla_rgba, &enhanced_rgba);
    assert!(
        delta > 1.5,
        "Clustered Forward+ multi-light shadow atlas & volumetric god rays must visibly differ from Vanilla PS2 (delta={delta})"
    );
    assert!(
        enhanced_luma > 3.0 && enhanced_luma < 235.0,
        "Enhanced ap30 render should stay well-exposed (luma={enhanced_luma})"
    );

    // 3. Disabling Clustered Forward+ must restore exact bit-identical Vanilla PS2 output
    ctx.set_clustered_lighting_enabled(false);
    ctx.update_fog(&fog_vanilla);
    ctx.update_shadow_config(ShadowQualityMode::ClassicPs2Stencil, 170.0 / 255.0, 1.0);
    ctx.render_scene(Some(&gpu_map), Some(&tex_bgs), &[]);
    let restored_rgba = readback_ldr_rgba8(&ctx);
    let restore_diff = mean_abs_diff(&vanilla_rgba, &restored_rgba);
    assert!(
        restore_diff < 1e-4,
        "Disabling clustered_lighting must restore bit-identical Vanilla PS2 output (diff={restore_diff})"
    );

    if let Ok(dir) = std::env::var("SH2_11_PROOF_DIR") {
        let out = PathBuf::from(dir);
        save_png_rgba(
            &out.join("sh2_11_ap30_vanilla_ps2.png"),
            960,
            540,
            &vanilla_rgba,
        );
        save_png_rgba(
            &out.join("sh2_11_ap30_clustered_atlas_godrays.png"),
            960,
            540,
            &enhanced_rgba,
        );
    }
}
