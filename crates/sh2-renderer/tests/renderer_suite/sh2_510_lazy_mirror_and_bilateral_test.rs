//! Integration tests for `SH2-510`:
//! 1. Lazy Pass 0d planar mirror `Depth24PlusStencil8` target (`None` in non-mirror rooms,
//!    lazily allocated on `er01` mirror pass, dropped on `resize()`, released on non-mirror
//!    frame / `set_planar_mirror(None)` / `clear_mirror_targets()`).
//! 2. Immediate `bilateral_temp` VRAM release when `ShadowQualityMode` switches away from
//!    `EnhancedEditionSoft` to `ClassicPs2Stencil` or `NativePcss`.

use sh2_core::config::ShadowQualityMode;
use sh2_renderer::mirror::PlanarMirrorSpec;
use sh2_renderer::shadow::ShadowVolumeVertex;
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

fn setup_camera(ctx: &RenderContext) {
    let view = glam::Mat4::look_at_rh(
        glam::Vec3::new(0.0, -1500.0, -3000.0),
        glam::Vec3::new(0.0, -1500.0, 0.0),
        glam::Vec3::NEG_Y,
    );
    let proj =
        sh2_renderer::perspective_rh_reverse_z(45.0_f32.to_radians(), 128.0 / 96.0, 10.0, 50_000.0);
    ctx.update_camera(
        proj * view,
        proj.inverse(),
        glam::Vec3::new(0.0, -1500.0, -3000.0),
    );
}

fn render_empty_frame(ctx: &RenderContext) {
    ctx.render_scene_multi_map(&[], &[]);
    let _ = ctx.device.poll(wgpu::PollType::wait_indefinitely());
}

#[test]
fn mirror_stencil_depth_is_lazy_in_er01_and_none_in_non_mirror_rooms() {
    let Some(mut ctx) = create_test_context() else {
        return;
    };
    setup_camera(&ctx);

    // Non-mirror startup & render: must never allocate `Depth24PlusStencil8`.
    assert!(
        !ctx.is_mirror_stencil_depth_allocated(),
        "mirror stencil_depth must start unallocated"
    );
    render_empty_frame(&ctx);
    assert!(
        !ctx.is_mirror_stencil_depth_allocated(),
        "non-mirror room frame must keep mirror stencil_depth unallocated"
    );
    ctx.resize(160, 120);
    render_empty_frame(&ctx);
    assert!(
        !ctx.is_mirror_stencil_depth_allocated(),
        "resize in non-mirror room must keep mirror stencil_depth unallocated"
    );

    // Activate `er01` restroom planar mirror (`room_id = 0x01`): stays unallocated until Pass 0d renders.
    let er01_mirror = PlanarMirrorSpec::for_room(0x01)
        .expect("er01 restroom (0x01) must have a registered PlanarMirrorSpec");
    ctx.set_planar_mirror(Some(er01_mirror));
    assert!(
        !ctx.is_mirror_stencil_depth_allocated(),
        "set_planar_mirror(Some) alone must defer allocation until encode_planar_mirror_pass"
    );

    // Rendering an `er01` mirror frame lazily allocates `mirror_stencil_depth`.
    render_empty_frame(&ctx);
    assert!(
        ctx.is_mirror_stencil_depth_allocated(),
        "er01 planar mirror pass must lazily allocate mirror stencil_depth"
    );

    // Resizing drops `mirror_stencil_depth`; next `er01` frame reallocates at new size cleanly.
    ctx.resize(144, 108);
    assert!(
        !ctx.is_mirror_stencil_depth_allocated(),
        "resize() must drop lazy mirror stencil_depth"
    );
    render_empty_frame(&ctx);
    assert!(
        ctx.is_mirror_stencil_depth_allocated(),
        "next er01 mirror frame after resize must reallocate mirror stencil_depth"
    );

    // Explicit `clear_mirror_targets()` releases VRAM immediately.
    ctx.clear_mirror_targets();
    assert!(!ctx.is_mirror_stencil_depth_allocated());

    // Re-allocate via render, then leaving mirror room (`set_planar_mirror(None)`) releases VRAM.
    render_empty_frame(&ctx);
    assert!(ctx.is_mirror_stencil_depth_allocated());
    ctx.set_planar_mirror(None);
    assert!(
        !ctx.is_mirror_stencil_depth_allocated(),
        "set_planar_mirror(None) must release lazy mirror stencil_depth"
    );
    render_empty_frame(&ctx);
    assert!(!ctx.is_mirror_stencil_depth_allocated());
}

#[test]
fn bilateral_temp_is_released_when_switching_away_from_enhanced_edition_soft() {
    let Some(ctx) = create_test_context() else {
        return;
    };
    setup_camera(&ctx);

    let dummy_stencil_tri = [
        ShadowVolumeVertex {
            position: [-200.0, -500.0, 0.0],
            alpha: 1.0,
        },
        ShadowVolumeVertex {
            position: [200.0, -500.0, 0.0],
            alpha: 1.0,
        },
        ShadowVolumeVertex {
            position: [0.0, -2000.0, 0.0],
            alpha: 1.0,
        },
    ];
    ctx.set_soft_shadow_blur_enabled(true);
    ctx.update_shadow_volumes(&dummy_stencil_tri, &[], 0.5);

    // Starts unallocated before `EnhancedEditionSoft` runs.
    assert!(!ctx.is_bilateral_temp_allocated());

    // `ClassicPs2Stencil` (Ps2Authentic) never allocates `bilateral_temp`.
    ctx.update_shadow_config(ShadowQualityMode::ClassicPs2Stencil, 0.5, 1.0);
    render_empty_frame(&ctx);
    assert!(
        !ctx.is_bilateral_temp_allocated(),
        "ClassicPs2Stencil must never allocate bilateral_temp"
    );

    // `EnhancedEditionSoft` lazily allocates `bilateral_temp` during Pass 1.5.
    ctx.update_shadow_config(ShadowQualityMode::EnhancedEditionSoft, 0.5, 0.5);
    render_empty_frame(&ctx);
    assert!(
        ctx.is_bilateral_temp_allocated(),
        "EnhancedEditionSoft stencil blur must lazily allocate bilateral_temp"
    );

    // Switching to `ClassicPs2Stencil` releases `bilateral_temp` immediately.
    ctx.update_shadow_config(ShadowQualityMode::ClassicPs2Stencil, 0.5, 1.0);
    assert!(
        !ctx.is_bilateral_temp_allocated(),
        "switching to ClassicPs2Stencil must release bilateral_temp immediately"
    );
    render_empty_frame(&ctx);
    assert!(!ctx.is_bilateral_temp_allocated());

    // Re-allocate under `EnhancedEditionSoft`, then switch to `NativePcss`.
    ctx.update_shadow_config(ShadowQualityMode::EnhancedEditionSoft, 0.5, 0.5);
    render_empty_frame(&ctx);
    assert!(ctx.is_bilateral_temp_allocated());

    ctx.update_shadow_config(ShadowQualityMode::NativePcss, 0.5, 0.5);
    assert!(
        !ctx.is_bilateral_temp_allocated(),
        "switching to NativePcss must release bilateral_temp immediately"
    );
    render_empty_frame(&ctx);
    assert!(!ctx.is_bilateral_temp_allocated());

    // Re-allocate under `EnhancedEditionSoft`, then disable soft shadow blur.
    ctx.update_shadow_config(ShadowQualityMode::EnhancedEditionSoft, 0.5, 0.5);
    render_empty_frame(&ctx);
    assert!(ctx.is_bilateral_temp_allocated());

    ctx.set_soft_shadow_blur_enabled(false);
    assert!(
        !ctx.is_bilateral_temp_allocated(),
        "set_soft_shadow_blur_enabled(false) must release bilateral_temp immediately"
    );
}
