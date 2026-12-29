//! Headless `wgpu` parity tests for PS2 2D post-process filters inside `post/hdr_output.wgsl`
//! (`SH2-469`). Zero retail-asset dependency so all tests execute on GitHub CI.
//!
//! Covers:
//! 1. Dual-plane `Toilet_Dof_Filter` (`sh2pc.exe` `0x005a1f30` / `SLUS_202.28` `0x001785e0`)
//!    blurs foreground (`view_z < 450 mm`) and leaves background (`view_z >= 450 mm`) sharp
//!    with zero cross-plane halo bleed in `Rgba16Float` scRGB.
//! 2. `Swap_GlowSoft` (`0x00178d60`) lifts `>= glow_threshold` pixels into `> paper_white_scrgb`
//!    HDR headroom while leaving distant dark pixels untouched at `0.000 nit`.
//! 3. `Filter_Blur` (`0x00177440`) and `Filter_Dark_Blur` (`0x00177680`) blend
//!    `prev_frame_hdr_in` in scRGB linear without clipping `> 1.0` highlights or lifting
//!    `0.000 nit` OLED black, gating `DARK_BLUR` on pre-EOTF PS2 display-space luminance.
//! 4. `POST_FLAG_FILTER_RETAIN` (`0x00179b10`) freezes exact `Rgba16Float` scRGB values and
//!    applies `fade_rgba` in linear scRGB space (also checking `frame_count == 0` guard).

use super::{
    nits_to_scrgb, HdrOutputUniforms, PostUniforms, POST_FLAG_DARK_BLUR, POST_FLAG_FILTER_RETAIN,
    RR91_GLOW_SOFT_PARAMS,
};
use crate::{perspective_rh_reverse_z, RenderContext, RendererConfig};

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

fn f16_bits_to_f32(bits: u16) -> f32 {
    let sign = ((bits & 0x8000) as u32) << 16;
    let exp = ((bits >> 10) & 0x1f) as i32;
    let mant = (bits & 0x03ff) as u32;
    if exp == 0 {
        if mant == 0 {
            return f32::from_bits(sign);
        }
        let val = (mant as f32) * 2.0f32.powi(-24);
        return if sign != 0 { -val } else { val };
    }
    if exp == 31 {
        return f32::from_bits(sign | 0x7f80_0000 | (mant << 13));
    }
    let f_exp = ((exp - 15 + 127) as u32) << 23;
    f32::from_bits(sign | f_exp | (mant << 13))
}

fn make_ctx(w: u32, h: u32) -> Option<RenderContext> {
    let ctx = RenderContext::new_headless(RendererConfig {
        width: w,
        height: h,
        enable_hdr: true,
        enable_fog: false,
        enable_post: true,
    })?;
    ctx.set_hdr_output_enabled(true);
    ctx.update_hdr_output(&HdrOutputUniforms::new(1000.0, 200.0));
    Some(ctx)
}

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

fn dispatch_and_read_hdr(ctx: &RenderContext) -> Vec<[f32; 4]> {
    let w = ctx.config.width;
    let h = ctx.config.height;
    let unpadded = w * 8;
    let align = wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
    let padded = unpadded.div_ceil(align) * align;

    let readback = ctx.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("SH2-469 HDR Readback"),
        size: u64::from(padded) * u64::from(h),
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut encoder = ctx
        .device
        .create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("SH2-469 Post + Readback"),
        });
    ctx.dispatch_post_passes(&mut encoder);
    ctx.with_hdr_output_resources(|hdr| {
        encoder.copy_texture_to_buffer(
            wgpu::ImageCopyTexture {
                texture: &hdr.output_texture,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::ImageCopyBuffer {
                buffer: &readback,
                layout: wgpu::ImageDataLayout {
                    offset: 0,
                    bytes_per_row: Some(padded),
                    rows_per_image: Some(h),
                },
            },
            wgpu::Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: 1,
            },
        );
    })
    .expect("hdr resources allocated");
    ctx.queue.submit(std::iter::once(encoder.finish()));

    let slice = readback.slice(..);
    let (tx, rx) = std::sync::mpsc::channel();
    slice.map_async(wgpu::MapMode::Read, move |res| {
        let _ = tx.send(res);
    });
    ctx.device.poll(wgpu::Maintain::Wait);
    rx.recv().expect("map channel").expect("map ok");

    let mapped = slice.get_mapped_range();
    let mut out = Vec::with_capacity((w * h) as usize);
    for y in 0..h {
        let row = &mapped[(y * padded) as usize..(y * padded + unpadded) as usize];
        for px in row.as_chunks::<8>().0 {
            out.push([
                f16_bits_to_f32(u16::from_le_bytes([px[0], px[1]])),
                f16_bits_to_f32(u16::from_le_bytes([px[2], px[3]])),
                f16_bits_to_f32(u16::from_le_bytes([px[4], px[5]])),
                f16_bits_to_f32(u16::from_le_bytes([px[6], px[7]])),
            ]);
        }
    }
    drop(mapped);
    readback.unmap();
    out
}

/// Writes two exact Reverse-Z depth planes using a tiny fullscreen-free vertex-less pass.
fn upload_split_depth_texture(ctx: &RenderContext, near_z: f32, far_z: f32, split_x: u32) {
    let shader = ctx
        .device
        .create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("SH2-469 Split Depth Shader"),
            source: wgpu::ShaderSource::Wgsl(
                format!(
                    r#"
@vertex
fn vs(@builtin(vertex_index) idx: u32) -> @builtin(position) vec4<f32> {{
    let p = array<vec2<f32>, 3>(
        vec2<f32>(-1.0, -3.0),
        vec2<f32>(-1.0,  1.0),
        vec2<f32>( 3.0,  1.0),
    );
    return vec4<f32>(p[idx], 0.0, 1.0);
}}

@fragment
fn fs(@builtin(position) pos: vec4<f32>) -> @builtin(frag_depth) f32 {{
    return select({far_z:?}, {near_z:?}, pos.x < {split_x:?}.0);
}}
"#
                )
                .into(),
            ),
        });
    let pipeline = ctx
        .device
        .create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("SH2-469 Split Depth Pipeline"),
            layout: None,
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs"),
                buffers: &[],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs"),
                targets: &[],
                compilation_options: Default::default(),
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: Some(wgpu::DepthStencilState {
                format: ctx.depth_format,
                depth_write_enabled: true,
                depth_compare: wgpu::CompareFunction::Always,
                stencil: wgpu::StencilState::default(),
                bias: wgpu::DepthBiasState::default(),
            }),
            multisample: wgpu::MultisampleState::default(),
            multiview: None,
            cache: None,
        });
    let mut encoder = ctx
        .device
        .create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("SH2-469 Write Split Depth"),
        });
    {
        let mut rpass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("SH2-469 Split Depth Pass"),
            color_attachments: &[],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: &ctx.depth_view,
                depth_ops: Some(wgpu::Operations {
                    load: wgpu::LoadOp::Clear(far_z),
                    store: wgpu::StoreOp::Store,
                }),
                stencil_ops: None,
            }),
            timestamp_writes: None,
            occlusion_query_set: None,
        });
        rpass.set_pipeline(&pipeline);
        rpass.draw(0..3, 0..1);
    }
    ctx.queue.submit(std::iter::once(encoder.finish()));
}

#[test]
fn hdr_toilet_dof_dual_plane_isolation_without_halo_bleed() {
    let (w, h) = (64u32, 64u32);
    let Some(ctx) = make_ctx(w, h) else {
        return;
    };

    let proj = perspective_rh_reverse_z(55.0_f32.to_radians(), 1.0, 25.0, 50_000.0);
    ctx.update_camera(proj, proj.inverse(), glam::Vec3::ZERO);

    // Project view_z = 250 mm (foreground < 450 mm) and view_z = 2000 mm (background >= 450 mm).
    let near_p = proj * glam::Vec4::new(0.0, 0.0, -250.0, 1.0);
    let far_p = proj * glam::Vec4::new(0.0, 0.0, -2000.0, 1.0);
    upload_split_depth_texture(&ctx, near_p.z / near_p.w, far_p.z / far_p.w, 32);

    // Left half (near plane): dark background with a bright vertical stripe at x = 30..32
    // Right half (far plane): exact 0.000 nit black (must NOT receive halo bleed from x = 30..32)
    let mut scene = vec![[0.0f32, 0.0, 0.0, 1.0]; (w * h) as usize];
    for y in 0..h {
        scene[(y * w + 30) as usize] = [2.0, 2.0, 2.0, 1.0];
        scene[(y * w + 31) as usize] = [2.0, 2.0, 2.0, 1.0];
    }
    write_hdr_rgba16f(&ctx, &scene);

    ctx.update_post(&PostUniforms {
        grain_intensity: 0.0,
        flags: 0,
        dof_focus_params: [450.0, 0.75, 0.0, 2.0],
        ..Default::default()
    });
    let out = dispatch_and_read_hdr(&ctx);

    // Foreground pixel at x=28 (2 px left of stripe) must receive blurred energy from the stripe.
    let near_bleed = out[(32 * w + 28) as usize][0];
    assert!(
        near_bleed > 0.1,
        "Near plane must blur foreground stripe across near pixels (got {near_bleed})"
    );
    // Background pixel at x=32 (immediately across Z split) and x=34 must remain exact 0.000 nit black!
    let far_edge = out[(32 * w + 32) as usize][0];
    let far_neighbor = out[(32 * w + 34) as usize][0];
    assert_eq!(
        far_edge, 0.0,
        "Far plane must receive zero cross-plane halo bleed (got {far_edge})"
    );
    assert_eq!(
        far_neighbor, 0.0,
        "Far plane must stay sharp 0.000 nit black (got {far_neighbor})"
    );
}

#[test]
fn hdr_swap_glow_soft_lifts_bright_pixels_above_paper_white_and_leaves_dark_untouched() {
    let (w, h) = (64u32, 64u32);
    let Some(ctx) = make_ctx(w, h) else {
        return;
    };

    // Left half: exact 0.000 nit black; right half: diffuse white (1.0) above RR91 threshold (0.847)
    let mut scene = vec![[0.0f32, 0.0, 0.0, 1.0]; (w * h) as usize];
    for y in 0..h {
        for x in 32..w {
            scene[(y * w + x) as usize] = [1.0, 1.0, 1.0, 1.0];
        }
    }
    write_hdr_rgba16f(&ctx, &scene);

    // Baseline without glow
    ctx.update_post(&PostUniforms {
        grain_intensity: 0.0,
        flags: 0,
        ..Default::default()
    });
    let base = dispatch_and_read_hdr(&ctx);

    // With retail `RR91_GLOW_SOFT_PARAMS` (`aref = 0xd8`, `alpha = 0x19`, `step = 0x0c`)
    let p = RR91_GLOW_SOFT_PARAMS;
    ctx.update_post(&PostUniforms {
        grain_intensity: 0.0,
        flags: 0,
        glow_threshold: f32::from(p.aref) / 255.0,
        glow_strength: f32::from(p.blend_alpha) / 128.0,
        glow_step_px: p.step_param as f32 * 0.25,
        ..Default::default()
    });
    let glow = dispatch_and_read_hdr(&ctx);

    let paper_white_scrgb = nits_to_scrgb(200.0);
    let base_bright = base[(32 * w + 48) as usize][0];
    let glow_bright = glow[(32 * w + 48) as usize][0];
    assert!(
        glow_bright > base_bright && glow_bright > paper_white_scrgb,
        "Swap_GlowSoft must lift >= threshold pixels above baseline & paper white (base={base_bright:.3}, glow={glow_bright:.3}, pw={paper_white_scrgb:.3})"
    );
    // Dark pixel far from bright half stays untouched at exact 0.000 nit black
    assert_eq!(glow[(32 * w + 8) as usize][0], 0.0);
}

#[test]
fn hdr_filter_blur_and_dark_blur_preserve_highlights_and_oled_black() {
    let (w, h) = (64u32, 64u32);
    let Some(ctx) = make_ctx(w, h) else {
        return;
    };

    // Frame 1: x=0..16 true black (0.0), x=16..48 bright HDR spark (4.0), x=48..64 diffuse white (1.0)
    let mut f1 = vec![[0.0f32, 0.0, 0.0, 1.0]; (w * h) as usize];
    for y in 0..h {
        for x in 16..48 {
            f1[(y * w + x) as usize] = [4.0, 4.0, 4.0, 1.0];
        }
        for x in 48..w {
            f1[(y * w + x) as usize] = [1.0, 1.0, 1.0, 1.0];
        }
    }
    write_hdr_rgba16f(&ctx, &f1);
    ctx.update_post(&PostUniforms {
        grain_intensity: 0.0,
        frame_count: 1,
        motion_blur_strength: 0.5,
        flags: 0,
        ..Default::default()
    });
    let out_f1 = dispatch_and_read_hdr(&ctx);
    let prev_spark = out_f1[(32 * w + 24) as usize][0];
    let prev_white = out_f1[(32 * w + 56) as usize][0];
    assert!(
        prev_spark > nits_to_scrgb(500.0),
        "spark must exceed 500 nits"
    );

    // Frame 2 (`Filter_Blur`, full): clear scene to 0.0 -> spark decays linearly in scRGB without clipping!
    let f2_black = vec![[0.0f32, 0.0, 0.0, 1.0]; (w * h) as usize];
    write_hdr_rgba16f(&ctx, &f2_black);
    ctx.update_post(&PostUniforms {
        grain_intensity: 0.0,
        frame_count: 2,
        motion_blur_strength: 0.5,
        flags: 0,
        ..Default::default()
    });
    let out_f2 = dispatch_and_read_hdr(&ctx);
    assert_eq!(
        out_f2[(32 * w + 8) as usize][0],
        0.0,
        "Filter_Blur must preserve exact 0.000 nit OLED black"
    );
    let decayed_spark = out_f2[(32 * w + 24) as usize][0];
    assert!(
        (decayed_spark - prev_spark * 0.5).abs() < 0.08,
        "Filter_Blur must blend >1.0 HDR spark linearly (got {decayed_spark:.3}, expected ~{:.3})",
        prev_spark * 0.5
    );

    // Frame 3: re-seed `prev_frame_hdr_in` with bright spark (4.0), then run `DARK_BLUR` (`aref=0.5`)
    // where x=16..32 is dark (0.0 <= 0.5 -> trails!) and x=32..48 is bright (0.9 > 0.5 -> masked!).
    write_hdr_rgba16f(&ctx, &f1);
    ctx.update_post(&PostUniforms {
        grain_intensity: 0.0,
        frame_count: 3,
        motion_blur_strength: 0.5,
        flags: POST_FLAG_DARK_BLUR,
        photo_params: [0.0, 0.5, 0.0, 0.0],
        ..Default::default()
    });
    let _ = dispatch_and_read_hdr(&ctx);

    let mut f4 = vec![[0.0f32, 0.0, 0.0, 1.0]; (w * h) as usize];
    for y in 0..h {
        for x in 32..48 {
            f4[(y * w + x) as usize] = [0.9, 0.9, 0.9, 1.0];
        }
    }
    write_hdr_rgba16f(&ctx, &f4);
    ctx.update_post(&PostUniforms {
        grain_intensity: 0.0,
        frame_count: 4,
        motion_blur_strength: 0.5,
        flags: POST_FLAG_DARK_BLUR,
        photo_params: [0.0, 0.5, 0.0, 0.0],
        ..Default::default()
    });
    let out_f4 = dispatch_and_read_hdr(&ctx);
    let dark_trail = out_f4[(32 * w + 24) as usize][0];
    let bright_masked = out_f4[(32 * w + 40) as usize][0];
    assert!(
        dark_trail > prev_white,
        "DARK_BLUR must keep linear HDR trail on dark pixel (got {dark_trail:.3})"
    );
    assert!(
        bright_masked < prev_white,
        "DARK_BLUR must mask bright pixel (ps2_luma 0.9 > 0.5) without mixing spark trail (got {bright_masked:.3}, prev_white={prev_white:.3})"
    );
}

#[test]
fn hdr_filter_retain_freezes_scrgb_and_applies_linear_fade() {
    let (w, h) = (64u32, 64u32);
    let Some(ctx) = make_ctx(w, h) else {
        return;
    };

    // Frame 0 (`frame_count == 0` guard): even with RETAIN set, renders live scene and captures it.
    let f0 = vec![[3.5f32, 2.0, 1.0, 1.0]; (w * h) as usize];
    write_hdr_rgba16f(&ctx, &f0);
    ctx.update_post(&PostUniforms {
        grain_intensity: 0.0,
        frame_count: 0,
        flags: POST_FLAG_FILTER_RETAIN,
        ..Default::default()
    });
    let captured = dispatch_and_read_hdr(&ctx);
    let captured_px = captured[(16 * w + 16) as usize];
    assert!(captured_px[0] > nits_to_scrgb(300.0));

    // Frame 1: change input to pitch black; RETAIN must output exact frozen `Rgba16Float` scRGB!
    let black = vec![[0.0f32, 0.0, 0.0, 1.0]; (w * h) as usize];
    write_hdr_rgba16f(&ctx, &black);
    ctx.update_post(&PostUniforms {
        grain_intensity: 0.0,
        frame_count: 1,
        flags: POST_FLAG_FILTER_RETAIN,
        ..Default::default()
    });
    let frozen = dispatch_and_read_hdr(&ctx);
    assert_eq!(
        frozen[(16 * w + 16) as usize],
        captured_px,
        "POST_FLAG_FILTER_RETAIN must preserve bit-exact Rgba16Float scRGB frame"
    );

    // Frame 2: RETAIN + 50% black fade scales linear scRGB exactly by 0.5
    ctx.update_post(&PostUniforms {
        grain_intensity: 0.0,
        frame_count: 2,
        flags: POST_FLAG_FILTER_RETAIN,
        fade_rgba: [0.0, 0.0, 0.0, 0.5],
        ..Default::default()
    });
    let faded = dispatch_and_read_hdr(&ctx);
    let faded_px = faded[(16 * w + 16) as usize];
    assert!(
        (faded_px[0] - captured_px[0] * 0.5).abs() < 0.02
            && (faded_px[1] - captured_px[1] * 0.5).abs() < 0.02,
        "RETAIN + fade_rgba must fade in linear scRGB space (got {faded_px:?} vs half of {captured_px:?})"
    );
}
