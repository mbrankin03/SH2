//! Layer 4 offscreen visual proof test (`SH2-247`): Wood Side Apartments Room 205 (`ap30.map`)
//! glowing mannequin flashlight beam (`AP_DrawEnvData[3]` `0x003641d0 + 3 * 0x1f0`,
//! `sh2pc.exe` `0x0059bae0`) BEFORE vs AFTER picking up the Flashlight (`item 18`).

use sh2_assets::AssetPathResolver;
use sh2_core::campaign::evaluate_room_fake_spot;
use sh2_core::config::WorldTextureQuality;
use sh2_core::lighting::{lookup_draw_env, PS2_FLASHLIGHT_COLOR_SCALE};
use sh2_renderer::light::SpotlightUniforms;
use sh2_renderer::{RenderContext, RendererConfig};

use super::harness::{
    count_diff_pixels_gt, readback_ldr, save_preview_png_in_env_dir, setup_classic_ps2_fog,
};

/// Computes mean RGB luma across an RGBA8 framebuffer.
fn mean_luma(rgba: &[u8]) -> f32 {
    let mut sum = 0.0f64;
    let count = (rgba.len() / 4).max(1) as f64;
    let (chunks, _) = rgba.as_chunks::<4>();
    for px in chunks {
        sum += 0.2126 * f64::from(px[0]) + 0.7152 * f64::from(px[1]) + 0.0722 * f64::from(px[2]);
    }
    (sum / count) as f32
}

#[test]
fn test_sh2_247_room205_ap30_fake_spot_before_and_after_flashlight_pickup() {
    use crate::assets::{load_map_for_quality_from_roots, MapTierAssets};

    let resolver = AssetPathResolver::resolve();
    if !resolver.data_dir.join("bg/ap/ap30.map").exists() {
        eprintln!("[SH2-247] Skipping Room 205 visual test: retail ap30.map not available");
        return;
    }

    let Some(ctx) = RenderContext::new_headless(RendererConfig {
        width: 640,
        height: 360,
        enable_hdr: true,
        enable_fog: true,
        enable_post: true,
    }) else {
        eprintln!("[SH2-247] Skipping headless GPU test (no adapter)");
        return;
    };

    let map =
        load_map_for_quality_from_roots("bg/ap/ap30.map", "ap30", WorldTextureQuality::OriginalPs2)
            .expect("load ap30.map");
    let map_assets = MapTierAssets::from_map(&ctx, map);

    // Camera inside Room 205 (`ap30`) looking toward Mary's dress / mannequin (`[-20000, -720, 20000]`)
    // and the wall illuminated by the `AP_DrawEnvData[3]` BG spotlight (`dir = [0, 0.1788, 0.9839]`).
    let eye = glam::Vec3::new(-18_600.0, -1_250.0, 20_200.0);
    let target = glam::Vec3::new(-20_000.0, -650.0, 22_000.0);
    let view = glam::Mat4::look_at_rh(eye, target, glam::Vec3::NEG_Y);
    let (proj, inv_proj) = ctx.perspective_projection(45.0_f32.to_radians(), 50.0, 10_000.0);
    ctx.update_camera(proj * view, inv_proj, eye);
    setup_classic_ps2_fog(&ctx, 0x17);

    let draw_env = lookup_draw_env("AP", 30).expect("AP_DrawEnvData[3]");
    let modulated_ambient = (draw_env.ambient[0] * 2.2).clamp(0.25, 2.2) * 0.5;

    // 1. BEFORE flashlight pickup (`!has_flashlight`): `AP_DrawEnvData[3]` BG spotlight ON.
    let bg_before = evaluate_room_fake_spot(7, "ap30", 0x17, false)
        .expect("ap30 BG spotlight active before pickup");
    let bg_outer = bg_before.cos_outer.clamp(0.45, 0.96);
    let bg_inner = (bg_outer + 0.12).min(0.98);
    let mut u_before = SpotlightUniforms {
        position: [
            bg_before.position[0],
            bg_before.position[1],
            bg_before.position[2],
            1.0,
        ],
        direction_inner: [
            bg_before.direction[0],
            bg_before.direction[1],
            bg_before.direction[2],
            bg_inner,
        ],
        color_outer: [
            bg_before.color[0] * PS2_FLASHLIGHT_COLOR_SCALE,
            bg_before.color[1] * PS2_FLASHLIGHT_COLOR_SCALE,
            bg_before.color[2] * PS2_FLASHLIGHT_COLOR_SCALE,
            bg_outer,
        ],
        ambient_tint: [1.0, 1.0, 1.0, modulated_ambient],
        fill_and_range: [0.25, bg_before.far_dist, 0.5, 0.0],
        ..Default::default()
    };
    u_before.set_ps2_falloff(bg_before.near_dist, bg_before.far_dist, false);
    ctx.update_spotlight(&u_before);

    ctx.render_scene(
        Some(&map_assets.gpu_map),
        Some(&map_assets.texture_bind_groups),
        &[],
    );
    let rgba_before = readback_ldr(&ctx, "ap30_before");
    save_preview_png_in_env_dir(
        "SH2_PREVIEW_OUT",
        "ap30_before_pickup.png",
        &rgba_before,
        640,
        360,
    );

    // 2. AFTER flashlight pickup (`has_flashlight == true`, flashlight still OFF): BG spotlight OFF.
    assert!(evaluate_room_fake_spot(7, "ap30", 0x17, true).is_none());
    let u_after = SpotlightUniforms {
        position: [eye.x, eye.y, eye.z, 1.0],
        direction_inner: [0.0, 0.0, 1.0, 0.90],
        color_outer: [0.0, 0.0, 0.0, bg_outer],
        ambient_tint: [1.0, 1.0, 1.0, modulated_ambient],
        fill_and_range: [0.25, 6000.0, 0.3, 0.0],
        ..Default::default()
    };
    ctx.update_spotlight(&u_after);
    ctx.render_scene(
        Some(&map_assets.gpu_map),
        Some(&map_assets.texture_bind_groups),
        &[],
    );
    let rgba_after = readback_ldr(&ctx, "ap30_after");
    save_preview_png_in_env_dir(
        "SH2_PREVIEW_OUT",
        "ap30_after_pickup.png",
        &rgba_after,
        640,
        360,
    );

    let luma_before = mean_luma(&rgba_before);
    let luma_after = mean_luma(&rgba_after);
    let diff_px = count_diff_pixels_gt(&rgba_before, &rgba_after, 10);
    assert!(
        luma_before > luma_after + 1.0,
        "Room 205 before pickup (luma={luma_before:.2}) must be visibly brighter than after pickup (luma={luma_after:.2})"
    );
    assert!(
        diff_px > 500,
        "Room 205 BG spotlight toggle must visibly change >500 pixels (got {diff_px})"
    );
}
