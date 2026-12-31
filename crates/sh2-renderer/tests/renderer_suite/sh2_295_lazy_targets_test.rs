//! Integration tests for `SH2-295`: lazy allocation and immediate VRAM reclamation of
//! disabled `native-upgrade` render targets (`SMAA`, `GTAO`, `HDR`, `water refraction`,
//! `2048x2048 PCSS`, and `4096x4096 Shadow Atlas`).

use sh2_core::config::ShadowQualityMode;
use sh2_renderer::light::{ClusterLightKind, ClusteredLightInput};
use sh2_renderer::post::SmaaQuality;
use sh2_renderer::{RenderContext, RendererConfig};

fn create_test_context() -> Option<RenderContext> {
    RenderContext::new_headless(RendererConfig {
        width: 128,
        height: 96,
        enable_hdr: true,
        enable_fog: true,
        enable_post: true,
    })
}

fn render_empty_frame(ctx: &RenderContext) {
    ctx.render_scene_multi_map(&[], &[]);
    let _ = ctx.device.poll(wgpu::PollType::wait_indefinitely());
}

#[test]
fn vanilla_ps2_default_allocates_zero_lazy_native_upgrade_targets() {
    let Some(mut ctx) = create_test_context() else {
        return;
    };

    assert!(!ctx.is_smaa_allocated(), "SMAA must start unallocated");
    assert!(!ctx.is_gtao_allocated(), "GTAO must start unallocated");
    assert!(
        !ctx.is_hdr_output_allocated(),
        "HDR output must start unallocated"
    );
    assert!(
        !ctx.is_water_refraction_allocated(),
        "water refraction must start unallocated"
    );
    assert!(
        !ctx.is_pcss_shadow_allocated(),
        "PCSS 2048x2048 shadow map must start unallocated"
    );
    assert!(
        !ctx.is_shadow_atlas_allocated(),
        "Shadow Atlas 4096x4096 must start unallocated"
    );

    // Rendering and resizing in strict Vanilla PS2 mode must keep all 6 lazy targets unallocated.
    render_empty_frame(&ctx);
    ctx.resize(160, 120);
    render_empty_frame(&ctx);

    assert!(!ctx.is_smaa_allocated());
    assert!(!ctx.is_gtao_allocated());
    assert!(!ctx.is_hdr_output_allocated());
    assert!(!ctx.is_water_refraction_allocated());
    assert!(!ctx.is_pcss_shadow_allocated());
    assert!(!ctx.is_shadow_atlas_allocated());
}

#[test]
fn all_six_lazy_targets_toggle_on_resize_and_reclaim_without_wgpu_errors() {
    let Some(mut ctx) = create_test_context() else {
        return;
    };

    // 1. SMAA: Off -> Low -> resize -> Off
    assert!(!ctx.is_smaa_allocated());
    ctx.set_smaa_quality(SmaaQuality::Low);
    assert!(ctx.is_smaa_allocated());
    render_empty_frame(&ctx);
    ctx.resize(160, 112);
    assert!(ctx.is_smaa_allocated());
    render_empty_frame(&ctx);
    ctx.set_smaa_quality(SmaaQuality::Off);
    assert!(!ctx.is_smaa_allocated());
    render_empty_frame(&ctx);

    // 2. Contact GTAO: Off -> On -> resize -> Off
    assert!(!ctx.is_gtao_allocated());
    ctx.set_contact_gtao_enabled(true);
    assert!(ctx.is_gtao_allocated());
    render_empty_frame(&ctx);
    ctx.resize(144, 96);
    assert!(ctx.is_gtao_allocated());
    render_empty_frame(&ctx);
    ctx.set_contact_gtao_enabled(false);
    assert!(!ctx.is_gtao_allocated());
    render_empty_frame(&ctx);

    // 3. HDR scRGB output: Off -> On -> resize -> Off
    assert!(!ctx.is_hdr_output_allocated());
    ctx.set_hdr_output_enabled(true);
    assert!(ctx.is_hdr_output_allocated());
    assert!(ctx
        .with_hdr_output_resources(|r| r.output_texture.width())
        .is_some());
    render_empty_frame(&ctx);
    ctx.resize(128, 80);
    assert!(ctx.is_hdr_output_allocated());
    assert_eq!(
        ctx.with_hdr_output_resources(|r| r.output_texture.width()),
        Some(128)
    );
    render_empty_frame(&ctx);
    ctx.set_hdr_output_enabled(false);
    assert!(!ctx.is_hdr_output_allocated());
    assert!(ctx
        .with_hdr_output_resources(|r| r.output_texture.width())
        .is_none());
    render_empty_frame(&ctx);

    // 4. Water refraction: Off -> On -> resize -> Off
    assert!(!ctx.is_water_refraction_allocated());
    ctx.set_lake_water_enabled(true);
    assert!(ctx.is_water_refraction_allocated());
    render_empty_frame(&ctx);
    ctx.resize(160, 96);
    assert!(ctx.is_water_refraction_allocated());
    render_empty_frame(&ctx);
    ctx.set_lake_water_enabled(false);
    assert!(!ctx.is_water_refraction_allocated());
    render_empty_frame(&ctx);

    // 5. Native PCSS 2048x2048 shadow map: Off -> On -> resize -> Off
    assert!(!ctx.is_pcss_shadow_allocated());
    ctx.update_shadow_config(ShadowQualityMode::NativePcss, 0.5, 1.0);
    assert!(ctx.is_pcss_shadow_allocated());
    render_empty_frame(&ctx);
    ctx.resize(128, 96);
    assert!(ctx.is_pcss_shadow_allocated());
    render_empty_frame(&ctx);
    ctx.update_shadow_config(ShadowQualityMode::ClassicPs2Stencil, 0.5, 1.0);
    assert!(!ctx.is_pcss_shadow_allocated());
    render_empty_frame(&ctx);

    // 6. Clustered Forward+ 4096x4096 Shadow Atlas: Off -> On -> resize -> Off
    assert!(!ctx.is_shadow_atlas_allocated());
    ctx.set_clustered_lighting_enabled(true);
    assert!(ctx.is_shadow_atlas_allocated());
    ctx.update_clustered_lights(&[ClusteredLightInput {
        kind: ClusterLightKind::Spot,
        position_mm: [0.0, -1500.0, 0.0],
        direction: [0.0, 0.0, -1.0],
        color: [1.0, 0.9, 0.8],
        far_mm: 4000.0,
        casts_shadow: true,
        ..Default::default()
    }]);
    render_empty_frame(&ctx);
    ctx.resize(144, 112);
    assert!(ctx.is_shadow_atlas_allocated());
    render_empty_frame(&ctx);
    ctx.set_clustered_lighting_enabled(false);
    assert!(!ctx.is_shadow_atlas_allocated());
    render_empty_frame(&ctx);
}
