//! Focused GPU regression tests for `SH2-513` Tech Lead follow-up:
//! - Cutscene `spotlight_buffer` zeroes character-only `point_positions`/`point_colors` while
//!   Clustered Forward+ is active (preventing 2× double-counting on `mirror_pass`, `water_pass`,
//!   `glb_model`, and `skeletal_pass` fallback slots), while preserving `last_spotlight_uniforms`
//!   so toggling `clustered_lighting` OFF restores exact `Ps2Authentic`/`Sh2ee` output.
//! - `fog/shader.wgsl` `(l.info.w & 3u) != 0u` produces zero volumetric scatter diff for
//!   `CHARACTER_ONLY` lights with `ModernVolumetric` fog enabled.

use sh2_assets::formats::demo::{DemoLightKind, DemoLightState};
use sh2_core::config::LightingProfile;
use sh2_renderer::fog::FogUniforms;
use sh2_renderer::light::{
    build_cutscene_light_uniforms_with_profile, CharacterLightPool, ClusterLightKind,
    ClusteredLightInput, CutsceneLightInput, SpotlightUniforms,
};
use sh2_renderer::post::PostUniforms;
use sh2_renderer::{RenderContext, RendererConfig, SkeletalDrawItem};

use super::harness::readback_ldr_rgba8;
use super::sh2_513_skeletal_clustered_test::{
    make_lit_quad_map, make_lit_quad_skeletal_mesh, max_abs_rgb_diff_rect, sample_rect_mean_rgb,
};

#[test]
fn sh2_513_gpu_cutscene_spotlight_buffer_zeroes_points_when_clustered() {
    let Some(ctx) = RenderContext::new_headless(RendererConfig {
        width: 128,
        height: 128,
        enable_fog: false,
        enable_post: true,
        ..RendererConfig::default()
    }) else {
        return;
    };

    let skel_mesh = make_lit_quad_skeletal_mesh(&ctx);
    let skel_mat = [glam::Mat4::IDENTITY.to_cols_array_2d()];
    let items: [SkeletalDrawItem<'_>; 1] = [(&skel_mesh, &skel_mat, None)];

    let view = glam::Mat4::look_at_rh(
        glam::Vec3::new(0.0, 0.0, 350.0),
        glam::Vec3::ZERO,
        glam::Vec3::new(0.0, -1.0, 0.0),
    );
    let (proj, inv_proj) = ctx.perspective_projection(45.0_f32.to_radians(), 25.0, 10_000.0);
    ctx.update_camera(proj * view, inv_proj, glam::Vec3::new(0.0, 0.0, 350.0));
    ctx.update_post(&PostUniforms {
        grain_intensity: 0.0,
        ..Default::default()
    });

    // Cutscene `.dds` point light (red 0.4 -> 1× = ~102/255, 2× double-count = ~204/255!).
    let demo_pt = DemoLightState {
        kind: DemoLightKind::Point,
        visible: true,
        position: [0.0, 0.0, 200.0],
        interest: [0.0; 3],
        color: [0.4, 0.0, 0.0],
        decay: [400.0, 2000.0],
        cone: [0.0; 2],
    };
    let mut pool = CharacterLightPool::new();
    let mut spot_u = build_cutscene_light_uniforms_with_profile(
        &mut pool,
        &CutsceneLightInput {
            draw_env: None,
            demo_lights: &[demo_pt],
            ambient_tint: [1.0; 4],
            base_amb_scale: 1.0,
            is_dark_room: true,
            cam_eye: glam::Vec3::new(0.0, 0.0, 350.0),
            actor_pos: glam::Vec3::ZERO,
            flashlight_suppressed: true,
            dark_trim: 0.0,
        },
        None,
        0.0,
        LightingProfile::EnhancedEdition,
    );
    spot_u.char_global_ambient = [0.05, 0.05, 0.05, 1.0];
    assert!(
        spot_u.point_colors[0][0] > 0.35,
        "CPU cutscene uniform must still hold the .dds point light"
    );
    assert_eq!(spot_u.char_global_ambient[3], 1.0);
    assert_eq!(spot_u.char_light_flags[2], 0.0);

    // Clear `gameplay_char_light_pool` so skeletal draw binds `self.spotlight_buffer` directly
    // (mirroring `mirror_pass`, `water_pass`, `glb_model`, and `skeletal_pass` fallback slots).
    ctx.update_gameplay_character_light_pool(None);

    // 1. Vanilla (`clustered_lighting = false`): 1× red from `spotlight_buffer`.
    ctx.set_clustered_lighting_enabled(false);
    ctx.update_spotlight(&spot_u);
    ctx.render_scene(None, None, &items);
    let vanilla_rgba = readback_ldr_rgba8(&ctx);
    let vanilla_rgb = sample_rect_mean_rgb(&vanilla_rgba, 128, 56, 56, 72, 72);

    // 2. Frame-0 transition ordering matching `sh2-app` (`update_spotlight` BEFORE
    //    `set_clustered_lighting_enabled(true)`): `spotlight_buffer` must be re-uploaded with
    //    zeroed `point_positions`/`point_colors`, so lighting stays 1× (no 2× double-count!).
    ctx.update_spotlight(&spot_u);
    ctx.set_clustered_lighting_enabled(true);
    ctx.update_clustered_lights(&[ClusteredLightInput {
        kind: ClusterLightKind::Point,
        position_mm: demo_pt.position,
        color: demo_pt.color,
        near_mm: demo_pt.decay[0],
        far_mm: demo_pt.decay[1],
        character_only: true,
        ..Default::default()
    }]);
    ctx.render_scene(None, None, &items);
    let clustered_rgba = readback_ldr_rgba8(&ctx);
    let clustered_rgb = sample_rect_mean_rgb(&clustered_rgba, 128, 56, 56, 72, 72);

    assert!(
        vanilla_rgb[0] > 70.0 && vanilla_rgb[0] < 150.0,
        "sanity: vanilla 1x cutscene red expected ~102..115, got {vanilla_rgb:?}"
    );
    assert!(
        (clustered_rgb[0] - vanilla_rgb[0]).abs() <= 2.0,
        "clustered cutscene spotlight_buffer must match 1x vanilla (no 2x double-count!): vanilla={vanilla_rgb:?}, clustered={clustered_rgb:?}"
    );

    // 3. Steady-state `update_spotlight` while already clustered must also stay 1×.
    ctx.update_spotlight(&spot_u);
    ctx.render_scene(None, None, &items);
    let steady_rgba = readback_ldr_rgba8(&ctx);
    let steady_rgb = sample_rect_mean_rgb(&steady_rgba, 128, 56, 56, 72, 72);
    assert!(
        (steady_rgb[0] - vanilla_rgb[0]).abs() <= 2.0,
        "steady-state clustered update_spotlight must stay 1x: vanilla={vanilla_rgb:?}, steady={steady_rgb:?}"
    );

    // 4. Toggling `clustered_lighting = false` without re-calling `update_spotlight` must restore
    //    exact `Ps2Authentic`/`Sh2ee` output from `last_spotlight_uniforms`.
    ctx.set_clustered_lighting_enabled(false);
    ctx.render_scene(None, None, &items);
    let restored_rgba = readback_ldr_rgba8(&ctx);
    let restore_diff = max_abs_rgb_diff_rect(&vanilla_rgba, &restored_rgba, 128, 0, 0, 128, 128);
    assert_eq!(
        restore_diff, 0,
        "disabling clustered_lighting must restore exact cutscene spotlight_buffer output"
    );
}

#[test]
fn sh2_513_gpu_volumetric_fog_skips_character_only_spot_lights() {
    let Some(ctx) = RenderContext::new_headless(RendererConfig {
        width: 128,
        height: 128,
        enable_fog: true,
        enable_post: true,
        ..RendererConfig::default()
    }) else {
        return;
    };

    let bg_map = make_lit_quad_map(&ctx, 0.0, 260.0, 260.0);
    let view = glam::Mat4::look_at_rh(
        glam::Vec3::new(0.0, 0.0, 900.0),
        glam::Vec3::ZERO,
        glam::Vec3::new(0.0, -1.0, 0.0),
    );
    let (proj, inv_proj) = ctx.perspective_projection(45.0_f32.to_radians(), 25.0, 10_000.0);
    ctx.update_camera(proj * view, inv_proj, glam::Vec3::new(0.0, 0.0, 900.0));
    ctx.update_spotlight(&SpotlightUniforms {
        position: [0.0, 0.0, 900.0, 0.0],
        direction_inner: [0.0, 0.0, -1.0, -1.0],
        color_outer: [0.0, 0.0, 0.0, -1.0],
        ambient_tint: [1.0, 1.0, 1.0, 1.0],
        map_ambient_c19: [0.04, 0.04, 0.04, 1.0],
        ..Default::default()
    });
    ctx.update_post(&PostUniforms {
        grain_intensity: 0.0,
        ..Default::default()
    });
    ctx.update_fog(&FogUniforms {
        fog_color: [0.05, 0.05, 0.07, 1.0],
        fog_near: 200.0,
        fog_far: 3000.0,
        density: 0.85,
        depth_fog_params: [0.0, 0.0, 0.0, 0.9],
        layer_transparencies: [0.0, 0.44, 1.0, 1.0], // ModernVolumetric + volumetric_light ON
        step_count: 16,
        ..FogUniforms::default()
    });
    ctx.set_clustered_lighting_enabled(true);

    // Baseline volumetric fog with 0 clustered lights.
    ctx.update_clustered_lights(&[]);
    ctx.render_scene(Some(&bg_map), None, &[]);
    let base_rgba = readback_ldr_rgba8(&ctx);

    // Inject a very bright CHARACTER_ONLY spotlight aiming straight through the fog volume.
    ctx.update_clustered_lights(&[ClusteredLightInput {
        kind: ClusterLightKind::Spot,
        position_mm: [0.0, 0.0, 800.0],
        direction: [0.0, 0.0, -1.0],
        color: [8.0, 2.0, 0.5],
        near_mm: 100.0,
        far_mm: 4000.0,
        inner_cos: 0.95,
        outer_cos: 0.65,
        casts_shadow: false,
        casts_volumetric: true,
        volumetric_gain: 4.0,
        is_primary_flashlight: false,
        character_only: true,
        ..Default::default()
    }]);
    ctx.render_scene(Some(&bg_map), None, &[]);
    let char_only_rgba = readback_ldr_rgba8(&ctx);

    let fog_diff = max_abs_rgb_diff_rect(&base_rgba, &char_only_rgba, 128, 0, 0, 128, 128);
    assert_eq!(
        fog_diff, 0,
        "CHARACTER_ONLY spot light must produce ZERO volumetric fog scatter diff (got max_diff={fog_diff})"
    );
}
