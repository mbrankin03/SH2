//! Headless GPU regression tests for `SH2-330`:
//! Tile-based GPU pass optimization (pre-pass `queue.write_buffer` upload hoisting for
//! `cluster_uniform_buffer`, `water_camera_buffer`, `mirror_camera_buffer`, and
//! `mirror_decal_camera_buffer`, plus transient depth/stencil `StoreOp::Discard`).

use std::sync::atomic::Ordering;

use glam::{Mat4, Vec3};
use sh2_assets::{AssetPathResolver, TextureLoader};
use sh2_core::config::{LightingProfile, ShadowQualityMode};
use sh2_core::lighting::{apply_draw_env_fixes, lookup_draw_env};
use sh2_renderer::fog::FogUniforms;
use sh2_renderer::light::{
    ClusterLightKind, ClusteredLightInput, SpotlightUniforms, PS2_DEFAULT_FLASHLIGHT_NEAR_MM,
};
use sh2_renderer::mirror::PlanarMirrorSpec;
use sh2_renderer::shadow::{ShadowDrawOrder, ShadowTileSize, ShadowVolumeVertex};
use sh2_renderer::water::{WaterRippleBuffer, WaterUniforms};
use sh2_renderer::{RenderContext, RendererConfig};

use super::harness::{mean_luma, readback_ldr_rgba8, upload_map_for_tier};

#[test]
fn sh2_330_hoisted_mirror_and_cluster_uploads_deterministic_ps2_and_native() {
    let resolver = AssetPathResolver::resolve();
    if !resolver.data_dir.exists() {
        return;
    }
    let Some(ctx) = RenderContext::new_headless(RendererConfig {
        width: 320,
        height: 240,
        enable_hdr: true,
        enable_fog: true,
        enable_post: true,
    }) else {
        return;
    };

    let loader = TextureLoader::new(&resolver.data_dir, resolver.sh2e_dir.as_deref());
    let (gpu_map, tex_bgs) = upload_map_for_tier(&ctx, &loader, "bg/er/er01.map", "er01", false);

    let eye = Vec3::new(-18_600.0, -1_400.0, 21_500.0);
    let target = Vec3::new(-20_000.0, -1_350.0, 21_500.0);
    let view = Mat4::look_at_rh(eye, target, Vec3::NEG_Y);
    let (proj, inv_proj) = ctx.perspective_projection(45.0_f32.to_radians(), 25.0, 25_000.0);
    ctx.update_camera(proj * view, inv_proj, eye);

    let raw_env = lookup_draw_env("ER", 1).expect("ER room 1 DrawEnvData");
    let env_ps2 = apply_draw_env_fixes(raw_env, "er01", LightingProfile::Ps2Authentic);
    let mut spot_u = SpotlightUniforms::default();
    spot_u.set_ps2_falloff(PS2_DEFAULT_FLASHLIGHT_NEAR_MM, 8500.0, false);
    spot_u.set_draw_env_constants(&env_ps2, 0.0, 0.0, false, LightingProfile::Ps2Authentic);
    ctx.update_spotlight(&spot_u);
    ctx.update_fog(&FogUniforms {
        fog_color: [0.05, 0.055, 0.06, 1.0],
        fog_near: 1500.0,
        fog_far: 12_000.0,
        density: 0.35,
        depth_fog_params: [0.0, 0.0, 0.02, 0.85],
        layer_transparencies: [0.0, 0.44, 0.0, 0.0],
        step_count: 1,
        ..FogUniforms::default()
    });
    ctx.set_planar_mirror(PlanarMirrorSpec::for_room_and_gpu_map(
        0x0002_0001,
        &gpu_map,
    ));

    // 1. Ps2Authentic: 1x main pass + hoisted mirror camera & decal camera buffers + Discard stencil
    ctx.set_clustered_lighting_enabled(false);
    ctx.update_shadow_config(ShadowQualityMode::ClassicPs2Stencil, 170.0 / 255.0, 1.0);
    ctx.render_scene(Some(&gpu_map), Some(&tex_bgs), &[]);
    let ps2_frame1 = readback_ldr_rgba8(&ctx);
    ctx.render_scene(Some(&gpu_map), Some(&tex_bgs), &[]);
    let ps2_frame2 = readback_ldr_rgba8(&ctx);
    assert_eq!(
        ps2_frame1, ps2_frame2,
        "Ps2Authentic er01 mirror render must be deterministic across consecutive frames"
    );
    assert!(
        mean_luma(&ps2_frame1) > 2.0,
        "Ps2Authentic er01 mirror frame must render non-black geometry"
    );

    // 2. NativeEnhanced: 4x MSAA + hoisted cluster_uniform_buffer + hoisted mirror buffers
    ctx.set_msaa_sample_count(4);
    ctx.set_clustered_lighting_enabled(true);
    ctx.update_clustered_lights(&[ClusteredLightInput {
        kind: ClusterLightKind::Point,
        position_mm: [-19_200.0, -1_600.0, 21_500.0],
        direction: [0.0, 1.0, 0.0],
        color: [0.85, 0.88, 0.78],
        near_mm: 50.0,
        far_mm: 5_000.0,
        inner_cos: 1.0,
        outer_cos: 0.0,
        casts_shadow: false,
        shadow_tile_size: ShadowTileSize::Small512,
        shadow_near_mm: 100.0,
        shadow_opacity: 0.0,
        include_skeletal_shadows: false,
        skip_skeletal_index: None,
        casts_volumetric: false,
        volumetric_gain: 0.0,
        is_primary_flashlight: false,
        character_only: false,
    }]);
    ctx.render_scene(Some(&gpu_map), Some(&tex_bgs), &[]);
    let native_frame1 = readback_ldr_rgba8(&ctx);
    ctx.render_scene(Some(&gpu_map), Some(&tex_bgs), &[]);
    let native_frame2 = readback_ldr_rgba8(&ctx);
    assert_eq!(
        native_frame1, native_frame2,
        "NativeEnhanced MSAA + clustered + mirror render must be deterministic across frames"
    );
    assert!(
        mean_luma(&native_frame1) > 2.0,
        "NativeEnhanced er01 mirror frame must render non-black geometry"
    );
}

#[test]
fn sh2_330_hoisted_water_reflection_and_stencil_discard_smoke() {
    let Some(ctx) = RenderContext::new_headless(RendererConfig {
        width: 256,
        height: 192,
        enable_hdr: true,
        enable_fog: false,
        enable_post: true,
    }) else {
        return;
    };

    // 1. Hoisted water_camera_buffer + reflection_depth_view StoreOp::Discard
    let eye = Vec3::new(0.0, 2580.0, -6000.0);
    let target = Vec3::new(0.0, 3690.0, 0.0);
    let view = Mat4::look_at_rh(eye, target, Vec3::NEG_Y);
    let proj = sh2_renderer::perspective_rh_reverse_z(
        45.0_f32.to_radians(),
        256.0 / 192.0,
        100.0,
        200_000.0,
    );
    let vp = proj * view;
    ctx.update_camera(vp, proj.inverse(), eye);
    ctx.lake_water_enabled.store(true, Ordering::Relaxed);
    ctx.water_reflection_pass_enabled
        .store(true, Ordering::Relaxed);
    let water_u = WaterUniforms {
        view_proj: vp.to_cols_array_2d(),
        inv_proj: proj.inverse().to_cols_array_2d(),
        cam_pos: [eye.x, eye.y, eye.z, 1.0],
        light_dir: [0.2, -0.9, 0.3, 0.0],
        params: [3690.0, 0.0, 1.0, 1.0],
        ..Default::default()
    };
    ctx.water_pipeline
        .update(&ctx.queue, &water_u, &WaterRippleBuffer::default());
    ctx.render_scene(None, None, &[]);
    let water_frame1 = readback_ldr_rgba8(&ctx);
    ctx.render_scene(None, None, &[]);
    let water_frame2 = readback_ldr_rgba8(&ctx);
    assert_eq!(
        water_frame1, water_frame2,
        "Hoisted water reflection pass must be deterministic across frames"
    );

    // 2. Stencil shadow Pass A StoreOp::Store preserved & Pass B / drop-shadow StoreOp::Discard
    ctx.lake_water_enabled.store(false, Ordering::Relaxed);
    ctx.water_reflection_pass_enabled
        .store(false, Ordering::Relaxed);
    let shadow_tri = [
        ShadowVolumeVertex {
            position: [-1000.0, 3690.0, -500.0],
            alpha: 1.0,
        },
        ShadowVolumeVertex {
            position: [1000.0, 3690.0, -500.0],
            alpha: 1.0,
        },
        ShadowVolumeVertex {
            position: [0.0, 3690.0, 1000.0],
            alpha: 1.0,
        },
    ];
    ctx.update_shadow_volumes(&shadow_tri, &shadow_tri, 170.0 / 255.0);
    ctx.set_shadow_draw_order(ShadowDrawOrder::ShadowBeforeCharacter);
    ctx.update_shadow_config(ShadowQualityMode::ClassicPs2Stencil, 170.0 / 255.0, 1.0);
    ctx.render_scene(None, None, &[]);
    let stencil_hard = readback_ldr_rgba8(&ctx);
    ctx.render_scene(None, None, &[]);
    let stencil_hard_2 = readback_ldr_rgba8(&ctx);
    assert_eq!(
        stencil_hard, stencil_hard_2,
        "Stencil + drop-shadow Discard passes must be deterministic"
    );
}
