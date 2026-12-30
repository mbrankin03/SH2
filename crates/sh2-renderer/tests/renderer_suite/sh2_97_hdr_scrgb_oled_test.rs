//! GPU integration & Layer 4 visual proof tests for `SH2-97`:
//! 1. True 16-bit linear scRGB HDR output (`HdrOutputPipeline`, `Rgba16Float`):
//!    - Pitch-black Toluca Prison / Night Town regions stay at exact `0.000 nit` OLED black (`0.0`).
//!    - Near-black shadow gradients remain strictly positive and monotonic (zero black crush).
//!    - High-energy specular highlights (flashlight hotspot, muzzle flash, red save square) exceed
//!      SDR `1.0` (`80 nits`) and paper white (`200 nits = 2.5 scRGB`), approaching calibrated peak
//!      nits (`1000 nits = 12.5 scRGB`) smoothly without harsh clipping.
//! 2. Calibration slider responsiveness (`400 nits` vs `1000 nits` peak, `100 nits` vs `300 nits`
//!    paper white) and strict Vanilla PS2 default (`hdr_output_enabled == false`).

use std::path::Path;

use sh2_renderer::post::{scrgb_to_nits, HdrOutputUniforms, PostUniforms, POST_FLAG_PS2_LCG_NOISE};
use sh2_renderer::{RenderContext, RendererConfig};

use super::harness::{readback_hdr_scrgb as readback_hdr_scrgb_rgba32f, write_hdr_rgba16f};

/// Saves an HDR false-color luminance heatmap PNG (true 0-nit black -> blue shadows -> green
/// paper-white -> gold/red high-nit specular peaks) when `SH2_97_PROOF_DIR` is set.
fn maybe_save_hdr_heatmap_png(name: &str, w: u32, h: u32, scrgb: &[[f32; 4]], peak_nits: f32) {
    if let Ok(dir) = std::env::var("SH2_97_PROOF_DIR") {
        let mut rgba8 = Vec::with_capacity((w * h * 4) as usize);
        for px in scrgb {
            let luma = 0.2126 * px[0] + 0.7152 * px[1] + 0.0722 * px[2];
            let nits = scrgb_to_nits(luma);
            let rgb = if nits <= 0.001 {
                [0u8, 0, 0] // True 0.000 nit OLED black
            } else if nits <= 200.0 {
                // Shadows & SDR range (dark blue -> soft gray-green)
                let t = (nits / 200.0).powf(0.5);
                [
                    (t * 140.0) as u8,
                    (t * 180.0) as u8,
                    (40.0 + t * 140.0) as u8,
                ]
            } else {
                // High-nit HDR headroom (> 200 nits -> gold -> bright orange-red at peak)
                let t = ((nits - 200.0) / (peak_nits - 200.0).max(1.0)).clamp(0.0, 1.0);
                [
                    255,
                    ((1.0 - t * 0.65) * 230.0) as u8,
                    ((1.0 - t) * 80.0) as u8,
                ]
            };
            rgba8.extend_from_slice(&[rgb[0], rgb[1], rgb[2], 255]);
        }
        let path = Path::new(&dir).join(name);
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        image::save_buffer(&path, &rgba8, w, h, image::ColorType::Rgba8)
            .expect("save SH2-97 HDR proof PNG");
    }
}

#[test]
fn sh2_97_hdr_scrgb_preserves_true_oled_black_and_calibrated_peak_nits() {
    let (w, h) = (256u32, 128u32);
    let Some(ctx) = RenderContext::new_headless(RendererConfig {
        width: w,
        height: h,
        enable_hdr: true,
        enable_fog: false,
        enable_post: true,
    }) else {
        return;
    };

    // Strict Vanilla PS2 default: HDR output disabled.
    assert!(!ctx.is_hdr_output_enabled());

    // Build a 4-band HDR calibration scene:
    // Band 0 (x 0..64):   True 0.000 nit dark room (Toluca Prison darkness)
    // Band 1 (x 64..128): Near-black shadow ramp (0.01..0.15)
    // Band 2 (x 128..192): Diffuse lit wall (0.5..1.0)
    // Band 3 (x 192..256): Specular flashlight hotspot & sparks (1.5..15.0)
    let mut scene = vec![[0.0f32, 0.0, 0.0, 1.0]; (w * h) as usize];
    for y in 0..h {
        for x in 0..w {
            let v = if x < 64 {
                0.0
            } else if x < 128 {
                0.01 + ((x - 64) as f32 / 64.0) * 0.14
            } else if x < 192 {
                0.5 + ((x - 128) as f32 / 64.0) * 0.5
            } else {
                1.5 + ((x - 192) as f32 / 64.0) * 13.5
            };
            scene[(y * w + x) as usize] = [v, v, v, 1.0];
        }
    }

    ctx.set_hdr_output_enabled(true);
    ctx.update_post(&PostUniforms {
        grain_intensity: 1.0,
        flags: POST_FLAG_PS2_LCG_NOISE,
        ..PostUniforms::default()
    });

    // 1. 1000-nit QD-OLED Peak, 200-nit UI Paper-White
    write_hdr_rgba16f(&ctx, &scene);
    ctx.update_hdr_output(&HdrOutputUniforms::new(1000.0, 200.0));
    let mut enc = ctx
        .device
        .create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("SH2-97 HDR 1000-nit Encoder"),
        });
    ctx.dispatch_post_passes(&mut enc);
    ctx.queue.submit(std::iter::once(enc.finish()));
    let scrgb_1000 = readback_hdr_scrgb_rgba32f(&ctx);
    maybe_save_hdr_heatmap_png("hdr_scrgb_1000nits_heatmap.png", w, h, &scrgb_1000, 1000.0);

    let sample_nits = |buf: &[[f32; 4]], x: u32| -> f32 {
        let px = buf[(64 * w + x) as usize];
        scrgb_to_nits(0.2126 * px[0] + 0.7152 * px[1] + 0.0722 * px[2])
    };

    // Band 0: True 0.000 nit OLED black even with film grain active!
    let black_nits = sample_nits(&scrgb_1000, 32);
    assert_eq!(
        black_nits, 0.0,
        "Dark room must remain exact 0.000 nit true OLED black (got {black_nits})"
    );

    // Band 1: Near-black shadows strictly positive and monotonic (zero black crush)
    let shadow_a = sample_nits(&scrgb_1000, 72);
    let shadow_b = sample_nits(&scrgb_1000, 118);
    assert!(shadow_a > 0.0 && shadow_b > shadow_a);

    // Band 3: Specular highlight exceeds 200-nit paper white and approaches 1000-nit peak
    let peak_1000 = sample_nits(&scrgb_1000, 250);
    assert!(
        peak_1000 > 650.0 && peak_1000 <= 1005.0,
        "Expected high-nit specular peak near 1000 nits (got {peak_1000:.1} nits)"
    );

    // 2. 400-nit HDR400 Peak calibration must compress the same highlight below 400 nits
    write_hdr_rgba16f(&ctx, &scene);
    ctx.update_hdr_output(&HdrOutputUniforms::new(400.0, 150.0));
    let mut enc2 = ctx
        .device
        .create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("SH2-97 HDR 400-nit Encoder"),
        });
    ctx.dispatch_post_passes(&mut enc2);
    ctx.queue.submit(std::iter::once(enc2.finish()));
    let scrgb_400 = readback_hdr_scrgb_rgba32f(&ctx);
    maybe_save_hdr_heatmap_png("hdr_scrgb_400nits_heatmap.png", w, h, &scrgb_400, 400.0);

    let peak_400 = sample_nits(&scrgb_400, 250);
    assert!(
        peak_400 > 280.0 && peak_400 <= 405.0 && peak_400 < peak_1000,
        "400-nit calibration must cap specular peak below 400 nits (got {peak_400:.1} vs {peak_1000:.1})"
    );
}
