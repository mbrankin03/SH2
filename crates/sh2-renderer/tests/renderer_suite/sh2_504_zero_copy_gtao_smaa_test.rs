//! Integration & parity tests for `SH2-504`:
//! 1. Zero-copy Contact GTAO -> `FogComputePipeline` wiring (eliminating the full-resolution
//!    `Rgba16Float` `gtao.color_texture -> hdr_color_texture` copy, ~132 MB/frame saved at 4K).
//! 2. Zero-copy Pre-Grain SMAA 1x -> `PostProcessPipeline` & `HdrOutputPipeline` wiring
//!    (eliminating the full-resolution `Rgba16Float` `smaa.output_texture -> fog/hdr_color_texture`
//!    copy, ~132 MB/frame saved at 4K) across all toggle orders, resizes, and `prev_frame` feedback.
//! 3. Post-fog stencil `StoreOp::Discard` across merged, pre-water, post-water, and fog-disabled
//!    depth-attached render passes.

use std::path::PathBuf;

use glam::Vec3;
use sh2_assets::formats::texture::TextureLoader;
use sh2_renderer::light::{build_cutscene_light_uniforms, CharacterLightPool, CutsceneLightInput};
use sh2_renderer::post::{HdrOutputUniforms, PostUniforms, SmaaQuality, POST_FLAG_PS2_LCG_NOISE};
use sh2_renderer::{RenderContext, RendererConfig};

use super::harness::{
    mean_luma, readback_hdr_scrgb, readback_ldr_rgba8, upload_map_for_tier, write_hdr_rgba16f,
};

fn dispatch_post_only(ctx: &RenderContext) {
    let mut encoder = ctx
        .device
        .create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("SH2-504 Post Dispatch Encoder"),
        });
    ctx.dispatch_post_passes(&mut encoder);
    ctx.queue.submit(std::iter::once(encoder.finish()));
}

fn build_diagonal_scene(w: u32, h: u32) -> Vec<[f32; 4]> {
    let mut scene = vec![[0.08f32, 0.10, 0.12, 1.0]; (w * h) as usize];
    for y in 0..h {
        for x in 0..w {
            let on_diag = (y as i32) * 4 < (x as i32) + (w as i32);
            let on_fence = x > (w / 2) && (((x as i32 + y as i32 * 3) % 24).abs() < 2);
            if on_diag || on_fence {
                scene[(y * w + x) as usize] = [0.85, 0.88, 0.90, 1.0];
            }
        }
    }
    scene
}

fn count_sdr_intermediate_grays(buf: &[u8]) -> usize {
    buf.as_chunks::<4>()
        .0
        .iter()
        .filter(|px| px[0] > 40 && px[0] < 195)
        .count()
}

fn count_hdr_intermediate_luma(buf: &[[f32; 4]]) -> usize {
    buf.iter()
        .filter(|px| {
            let luma = 0.2126 * px[0] + 0.7152 * px[1] + 0.0722 * px[2];
            luma > 0.06 && luma < 1.4
        })
        .count()
}

#[test]
fn sh2_504_zero_copy_smaa_sdr_and_hdr_toggle_and_resize_parity() {
    let (w, h) = (192u32, 128u32);
    let Some(mut ctx) = RenderContext::new_headless(RendererConfig {
        width: w,
        height: h,
        enable_hdr: true,
        enable_fog: false,
        enable_post: true,
    }) else {
        return;
    };

    let scene = build_diagonal_scene(w, h);
    ctx.update_hdr_output(&HdrOutputUniforms::new(1000.0, 200.0));
    ctx.update_post(&PostUniforms {
        grain_intensity: 0.0,
        flags: POST_FLAG_PS2_LCG_NOISE,
        ..PostUniforms::default()
    });

    // Order A: Enable SMAA first, then HDR scRGB.
    ctx.set_smaa_quality(SmaaQuality::High);
    ctx.set_hdr_output_enabled(true);
    write_hdr_rgba16f(&ctx, &scene);
    dispatch_post_only(&ctx);
    let sdr_a = readback_ldr_rgba8(&ctx);
    let hdr_a = readback_hdr_scrgb(&ctx);

    let sdr_mid_a = count_sdr_intermediate_grays(&sdr_a);
    let hdr_mid_a = count_hdr_intermediate_luma(&hdr_a);
    assert!(
        sdr_mid_a > 80,
        "Zero-copy SMAA -> SDR Post must smooth diagonal edges (got {sdr_mid_a} intermediate pixels)"
    );
    assert!(
        hdr_mid_a > 80,
        "Zero-copy SMAA -> HDR scRGB must smooth diagonal edges (got {hdr_mid_a} intermediate pixels)"
    );

    // Order B: Disable both, then enable HDR first and SMAA second. Output must be bit-identical!
    ctx.set_smaa_quality(SmaaQuality::Off);
    ctx.set_hdr_output_enabled(false);
    ctx.set_hdr_output_enabled(true);
    ctx.set_smaa_quality(SmaaQuality::High);
    write_hdr_rgba16f(&ctx, &scene);
    dispatch_post_only(&ctx);
    let sdr_b = readback_ldr_rgba8(&ctx);
    let hdr_b = readback_hdr_scrgb(&ctx);

    assert_eq!(
        sdr_a, sdr_b,
        "Zero-copy SMAA -> SDR output must be bit-identical regardless of SMAA/HDR enable order"
    );
    assert_eq!(
        hdr_a, hdr_b,
        "Zero-copy SMAA -> HDR scRGB output must be bit-identical regardless of SMAA/HDR enable order"
    );

    // Order C: Disable SMAA while keeping HDR ON -> must immediately revert to un-antialiased binary edges
    // (proving `hdr_color_texture` was NOT mutated by SMAA and `hdr.smaa_bind_group` was cleared!).
    ctx.set_smaa_quality(SmaaQuality::Off);
    dispatch_post_only(&ctx);
    let sdr_off = readback_ldr_rgba8(&ctx);
    let hdr_off = readback_hdr_scrgb(&ctx);
    assert_eq!(
        count_sdr_intermediate_grays(&sdr_off),
        0,
        "After disabling SMAA without rewriting hdr_color_texture, SDR output must have 0 intermediate grays (zero-copy proof)"
    );
    assert_eq!(
        count_hdr_intermediate_luma(&hdr_off),
        0,
        "After disabling SMAA without rewriting hdr_color_texture, HDR output must have 0 intermediate grays (zero-copy proof)"
    );

    // Order D: Re-enable SMAA + resize while both SMAA and HDR are active -> zero validation errors
    // and valid smoothed output at the new resolution.
    ctx.set_smaa_quality(SmaaQuality::High);
    ctx.resize(256, 160);
    let resized_scene = build_diagonal_scene(256, 160);
    write_hdr_rgba16f(&ctx, &resized_scene);
    dispatch_post_only(&ctx);
    let sdr_resized = readback_ldr_rgba8(&ctx);
    let hdr_resized = readback_hdr_scrgb(&ctx);
    assert!(
        count_sdr_intermediate_grays(&sdr_resized) > 100,
        "Resized zero-copy SMAA -> SDR must remain active"
    );
    assert!(
        count_hdr_intermediate_luma(&hdr_resized) > 100,
        "Resized zero-copy SMAA -> HDR scRGB must remain active"
    );
}

#[test]
fn sh2_504_zero_copy_gtao_fog_smaa_hdr_and_stencil_discard_retail_parity() {
    let root = PathBuf::from("../../Silent-Hill-2-Restless-Dreams_Win_EN_Full-Rip/Silent Hill 2");
    if !root.exists() {
        return;
    }

    let loader = TextureLoader::new(root.join("data"), Some(root.join("sh2e")));
    let Some(mut ctx) = RenderContext::new_headless(RendererConfig {
        width: 320,
        height: 180,
        enable_hdr: true,
        enable_fog: true,
        enable_post: true,
    }) else {
        return;
    };
    ctx.set_room_clear_color(false, None);

    let (gpu_map, map_tex_bgs) =
        upload_map_for_tier(&ctx, &loader, "bg/er/er01.map", "er01", false);
    let er01_env = sh2_core::lighting::lookup_draw_env("ER", 1).expect("er01 draw env");
    let mut pool = CharacterLightPool::new();

    let cam_eye = Vec3::new(-19_350.0, -1_420.0, 20_250.0);
    let cam_target = Vec3::new(-18_250.0, -1_020.0, 18_350.0);
    let view = glam::Mat4::look_at_rh(cam_eye, cam_target, Vec3::NEG_Y);
    let proj = sh2_renderer::perspective_rh_reverse_z(
        48.0_f32.to_radians(),
        320.0 / 180.0,
        25.0,
        50_000.0,
    );
    ctx.update_camera(proj * view, proj.inverse(), cam_eye);
    let spot = build_cutscene_light_uniforms(
        &mut pool,
        &CutsceneLightInput {
            draw_env: Some(er01_env),
            demo_lights: &[],
            ambient_tint: [1.0, 1.0, 1.0, 1.0],
            base_amb_scale: 1.1,
            is_dark_room: false,
            cam_eye,
            actor_pos: cam_target,
            flashlight_suppressed: false,
            dark_trim: 0.0,
        },
    );
    ctx.update_spotlight(&spot);

    // 1. Baseline Vanilla (GTAO OFF, SMAA OFF)
    ctx.render_scene(Some(&gpu_map), Some(&map_tex_bgs), &[]);
    let vanilla_luma = mean_luma(&readback_ldr_rgba8(&ctx));
    assert!(vanilla_luma > 15.0);

    // 2. Native Enhanced (Zero-copy GTAO ON -> Fog -> Zero-copy SMAA High -> SDR + HDR scRGB)
    ctx.set_contact_gtao_enabled(true);
    ctx.set_smaa_quality(SmaaQuality::High);
    ctx.set_hdr_output_enabled(true);
    ctx.render_scene(Some(&gpu_map), Some(&map_tex_bgs), &[]);
    let enhanced_luma = mean_luma(&readback_ldr_rgba8(&ctx));
    let hdr_pixels = readback_hdr_scrgb(&ctx);
    assert!(
        enhanced_luma < vanilla_luma,
        "Zero-copy GTAO -> Fog must visibly darken crevices (vanilla={vanilla_luma:.2}, enhanced={enhanced_luma:.2})"
    );
    assert!(
        hdr_pixels
            .iter()
            .all(|px| px.iter().all(|c| c.is_finite() && *c >= 0.0)),
        "HDR scRGB output must contain only finite non-negative values"
    );

    // 3. Rebind paths while GTAO + SMAA + HDR are active:
    //    - Toggle Clustered Forward+ shadow atlas (rebuilds `gtao.fog_bind_group`)
    //    - Enable water surface pass (exercises pre-water & post-water `StoreOp::Discard` stencil)
    //    - Resize offscreen targets (rebuilds GTAO, SMAA, and HDR zero-copy bind groups)
    ctx.set_clustered_lighting_enabled(true);
    ctx.set_lake_water_enabled(true);
    ctx.render_scene(Some(&gpu_map), Some(&map_tex_bgs), &[]);
    ctx.resize(256, 144);
    ctx.render_scene(Some(&gpu_map), Some(&map_tex_bgs), &[]);
    let resized_luma = mean_luma(&readback_ldr_rgba8(&ctx));
    assert!(
        resized_luma > 10.0,
        "Resized zero-copy GTAO+Fog+Water+SMAA+HDR frame must render cleanly (luma={resized_luma:.2})"
    );
    ctx.set_lake_water_enabled(false);
    ctx.set_clustered_lighting_enabled(false);
}
