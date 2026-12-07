//! Integration & Layer 4 visual proof tests for `SH2-86`:
//! 1. Pre-Grain SMAA 1x (`SmaaPipeline`) smoothing high-contrast diagonal/foliage edges without
//!    blurring the 30 Hz film-grain overlay composited afterward.
//! 2. Virtual PS2 texel-scaled 4K film grain (`POST_FLAG_SH2EE_NOISE | POST_FLAG_VIRTUAL_PS2_GRAIN`)
//!    preserving `448p` analog clump proportions across resolutions vs native `128px` PC grain.
//! 3. PS2 GS framebuffer accumulation motion trails (`sh2gfw_Filter_Blur` `0x00177440`,
//!    `enSetBlur` `0x00146c30` `0x60 -> 0.75` at 30 Hz).

use std::path::Path;

use sh2_renderer::post::{
    ps2_filter_blur_alpha_for_dt, PostUniforms, SmaaQuality, POST_FLAG_PS2_LCG_NOISE,
    POST_FLAG_SH2EE_NOISE, POST_FLAG_VIRTUAL_PS2_GRAIN, PS2_FILTER_BLUR_EN_ALPHA_U8,
};
use sh2_renderer::{RenderContext, RendererConfig};

use super::harness::readback_ldr_rgba8;

fn write_hdr_rgba16f(ctx: &RenderContext, rgba_f32: &[[f32; 4]]) {
    let mut half_bytes = Vec::with_capacity(rgba_f32.len() * 8);
    for px in rgba_f32 {
        for &c in px {
            half_bytes.extend_from_slice(&f32_to_f16_bits(c).to_le_bytes());
        }
    }
    ctx.queue.write_texture(
        wgpu::ImageCopyTexture {
            texture: &ctx.hdr_color_texture,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        &half_bytes,
        wgpu::ImageDataLayout {
            offset: 0,
            bytes_per_row: Some(ctx.config.width * 8),
            rows_per_image: Some(ctx.config.height),
        },
        wgpu::Extent3d {
            width: ctx.config.width,
            height: ctx.config.height,
            depth_or_array_layers: 1,
        },
    );
}

/// Minimal IEEE-754 binary32 -> binary16 encoder for `[0.0, 65504.0]` test HDR values.
fn f32_to_f16_bits(val: f32) -> u16 {
    let bits = val.to_bits();
    let sign = ((bits >> 16) & 0x8000) as u16;
    let exp = ((bits >> 23) & 0xff) as i32 - 127;
    let mant = bits & 0x007f_ffff;
    if exp <= -15 {
        return sign;
    }
    if exp >= 16 {
        return sign | 0x7c00;
    }
    let h_exp = ((exp + 15) as u16) << 10;
    let h_mant = (mant >> 13) as u16;
    sign | h_exp | h_mant
}

fn dispatch_post_only(ctx: &RenderContext) {
    let mut encoder = ctx
        .device
        .create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("SH2-86 Post Dispatch Encoder"),
        });
    ctx.dispatch_post_passes(&mut encoder);
    ctx.queue.submit(std::iter::once(encoder.finish()));
}

fn maybe_save_png(name: &str, w: u32, h: u32, rgba: &[u8]) {
    if let Ok(dir) = std::env::var("SH2_86_PROOF_DIR") {
        let path = Path::new(&dir).join(name);
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        image::save_buffer(&path, rgba, w, h, image::ColorType::Rgba8)
            .expect("save SH2-86 proof PNG");
    }
}

#[test]
fn sh2_86_pre_grain_smaa_smooths_diagonals_without_blurring_grain() {
    let (w, h) = (256u32, 256u32);
    let Some(ctx) = RenderContext::new_headless(RendererConfig {
        width: w,
        height: h,
        enable_hdr: true,
        enable_fog: false,
        enable_post: true,
    }) else {
        return;
    };

    // Build a high-contrast diagonal staircase + thin fence bars (simulating foliage/chain-link).
    let mut scene = vec![[0.08f32, 0.10, 0.12, 1.0]; (w * h) as usize];
    for y in 0..h {
        for x in 0..w {
            // Shallow 1:4 diagonal silhouette (classic morphological aliasing test case)
            let on_diag = (y as i32) * 4 < (x as i32) + 256;
            // Diagonal thin chain-link lattice on the right half
            let on_fence = x > 140 && (((x as i32 + y as i32 * 3) % 24).abs() < 2);
            if on_diag || on_fence {
                scene[(y * w + x) as usize] = [0.85, 0.88, 0.90, 1.0];
            }
        }
    }

    // 1. Vanilla PS2 (SMAA Off, no grain): strict binary staircase with zero intermediate gray pixels.
    write_hdr_rgba16f(&ctx, &scene);
    ctx.set_smaa_quality(SmaaQuality::Off);
    ctx.update_post(&PostUniforms {
        grain_intensity: 0.0,
        flags: POST_FLAG_PS2_LCG_NOISE,
        ..PostUniforms::default()
    });
    dispatch_post_only(&ctx);
    let off_no_grain = readback_ldr_rgba8(&ctx);
    maybe_save_png("smaa_off_no_grain.png", w, h, &off_no_grain);

    // 2. SMAA High, no grain: must introduce genuine intermediate anti-aliased grays along diagonals.
    write_hdr_rgba16f(&ctx, &scene);
    ctx.set_smaa_quality(SmaaQuality::High);
    ctx.update_post(&PostUniforms {
        grain_intensity: 0.0,
        flags: POST_FLAG_PS2_LCG_NOISE,
        ..PostUniforms::default()
    });
    dispatch_post_only(&ctx);
    let smaa_no_grain = readback_ldr_rgba8(&ctx);
    maybe_save_png("smaa_high_no_grain.png", w, h, &smaa_no_grain);

    let count_intermediate_grays = |buf: &[u8]| -> usize {
        buf.as_chunks::<4>()
            .0
            .iter()
            .filter(|px| px[0] > 40 && px[0] < 195)
            .count()
    };
    let off_mid = count_intermediate_grays(&off_no_grain);
    let smaa_mid = count_intermediate_grays(&smaa_no_grain);
    assert_eq!(
        off_mid, 0,
        "SMAA Off must preserve raw binary edge pixels (0 intermediate grays)"
    );
    assert!(
        smaa_mid > 150,
        "Pre-Grain SMAA High must produce smooth intermediate pixels along diagonal/fence edges (got {smaa_mid})"
    );

    // 3. SMAA High + Virtual PS2 Film Grain: grain runs AFTER SMAA, so flat regions remain textured.
    write_hdr_rgba16f(&ctx, &scene);
    ctx.set_smaa_quality(SmaaQuality::High);
    ctx.update_post(&PostUniforms {
        grain_intensity: 1.0,
        flags: POST_FLAG_PS2_LCG_NOISE | POST_FLAG_SH2EE_NOISE | POST_FLAG_VIRTUAL_PS2_GRAIN,
        ..PostUniforms::default()
    });
    dispatch_post_only(&ctx);
    let smaa_with_grain = readback_ldr_rgba8(&ctx);
    maybe_save_png("smaa_high_with_virtual_grain.png", w, h, &smaa_with_grain);

    // Measure grain variance inside a flat dark patch (x=10..60, y=180..230)
    let mut flat_samples = Vec::new();
    for y in 180..230 {
        for x in 10..60 {
            flat_samples.push(smaa_with_grain[((y * w + x) * 4) as usize]);
        }
    }
    let min_v = *flat_samples.iter().min().unwrap();
    let max_v = *flat_samples.iter().max().unwrap();
    assert!(
        max_v > min_v + 4,
        "Post-SMAA film grain must remain crisp on flat regions (min={min_v}, max={max_v})"
    );
}

#[test]
fn sh2_86_virtual_ps2_grain_is_resolution_cohesive() {
    let (w, h) = (1280u32, 720u32);
    let Some(ctx) = RenderContext::new_headless(RendererConfig {
        width: w,
        height: h,
        enable_hdr: true,
        enable_fog: false,
        enable_post: true,
    }) else {
        return;
    };
    let flat = vec![[0.35f32, 0.35, 0.35, 1.0]; (w * h) as usize];

    // Measure horizontal neighbor delta (smaller delta => larger virtual PS2 clumps; larger delta => 1px dust).
    let mean_abs_dx = |buf: &[u8]| -> f32 {
        let mut sum = 0u64;
        let mut count = 0u64;
        for y in 100..220 {
            for x in 100..300 {
                let a = buf[((y * w + x) * 4) as usize] as i32;
                let b = buf[((y * w + x + 1) * 4) as usize] as i32;
                sum += (a - b).unsigned_abs() as u64;
                count += 1;
            }
        }
        sum as f32 / count as f32
    };

    // Virtual-scaled SH2:EE warm grain (`SH2-86`)
    write_hdr_rgba16f(&ctx, &flat);
    ctx.set_smaa_quality(SmaaQuality::Off);
    ctx.update_post(&PostUniforms {
        grain_intensity: 1.0,
        flags: POST_FLAG_PS2_LCG_NOISE | POST_FLAG_SH2EE_NOISE | POST_FLAG_VIRTUAL_PS2_GRAIN,
        ..PostUniforms::default()
    });
    dispatch_post_only(&ctx);
    let virtual_grain = readback_ldr_rgba8(&ctx);
    maybe_save_png("grain_virtual_ps2_720p.png", w, h, &virtual_grain);

    // Native physical 128px SH2:EE grain
    write_hdr_rgba16f(&ctx, &flat);
    ctx.update_post(&PostUniforms {
        grain_intensity: 1.0,
        flags: POST_FLAG_PS2_LCG_NOISE | POST_FLAG_SH2EE_NOISE,
        ..PostUniforms::default()
    });
    dispatch_post_only(&ctx);
    let native_grain = readback_ldr_rgba8(&ctx);
    maybe_save_png("grain_native_128px_720p.png", w, h, &native_grain);

    let dx_virtual = mean_abs_dx(&virtual_grain);
    let dx_native = mean_abs_dx(&native_grain);
    assert!(
        dx_virtual > 0.25 && dx_virtual < dx_native,
        "Virtual PS2 grain must be cohesive & softer per physical pixel than native 128px grain (dx_virtual={dx_virtual:.3}, dx_native={dx_native:.3})"
    );
}

#[test]
fn sh2_86_gs_framebuffer_accumulation_motion_trails() {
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
    ctx.set_smaa_quality(SmaaQuality::Off);
    let alpha = ps2_filter_blur_alpha_for_dt(PS2_FILTER_BLUR_EN_ALPHA_U8, 1.0 / 30.0);

    // Prime Frame 0 with dark background so `prev_frame_texture` is initialized cleanly,
    // then move a bright vertical bar across Frames 1..=4 (x = 40, 80, 120, 160).
    let bg = vec![[0.02f32, 0.02, 0.03, 1.0]; (w * h) as usize];
    write_hdr_rgba16f(&ctx, &bg);
    ctx.update_post(&PostUniforms {
        grain_intensity: 0.0,
        frame_count: 0,
        motion_blur_strength: alpha,
        flags: POST_FLAG_PS2_LCG_NOISE,
        ..PostUniforms::default()
    });
    dispatch_post_only(&ctx);

    let positions = [40u32, 80, 120, 160];
    let mut final_frame = Vec::new();
    for (idx, &bar_x) in positions.iter().enumerate() {
        let mut scene = bg.clone();
        for y in 24..104 {
            for x in bar_x..(bar_x + 20) {
                scene[(y * w + x) as usize] = [0.95, 0.90, 0.85, 1.0];
            }
        }
        write_hdr_rgba16f(&ctx, &scene);
        ctx.update_post(&PostUniforms {
            grain_intensity: 0.0,
            frame_count: (idx + 1) as u32,
            motion_blur_strength: alpha,
            flags: POST_FLAG_PS2_LCG_NOISE,
            ..PostUniforms::default()
        });
        dispatch_post_only(&ctx);
        final_frame = readback_ldr_rgba8(&ctx);
    }
    maybe_save_png("gs_motion_trails_4frames.png", w, h, &final_frame);

    // Sample the center row at each historical bar position: must show decaying exponential trails.
    let sample_r = |x: u32| final_frame[((64 * w + x) * 4) as usize];
    let r_f0 = sample_r(50);
    let r_f1 = sample_r(90);
    let r_f2 = sample_r(130);
    let r_f3 = sample_r(170);
    assert!(
        r_f0 > 15 && r_f1 > r_f0 && r_f2 > r_f1 && r_f3 > r_f2,
        "Expected monotonic GS motion-trail ghosting across 4 frames (f0={r_f0}, f1={r_f1}, f2={r_f2}, f3={r_f3})"
    );
}
