//! Shared headless `wgpu` offscreen readback and image-saving helpers for `renderer_suite`.

use std::path::Path;
use std::sync::Arc;

use sh2_assets::TextureLoader;
use sh2_renderer::{
    prepare_4k_map_normal_cpu, prepare_map_texture_from_map_tex_with_atlas_mode, GpuMap,
    RenderContext,
};

/// Uploads RGBA32F pixels encoded as IEEE-754 binary16 into `ctx.hdr_color_texture` (`Rgba16Float`).
pub fn write_hdr_rgba16f(ctx: &RenderContext, rgba_f32: &[[f32; 4]]) {
    let mut half_bytes = Vec::with_capacity(rgba_f32.len() * 8);
    for px in rgba_f32 {
        for &c in px {
            half_bytes.extend_from_slice(&sh2_renderer::post::f32_to_f16_bits(c).to_le_bytes());
        }
    }
    ctx.queue.write_texture(
        wgpu::TexelCopyTextureInfo {
            texture: &ctx.hdr_color_texture,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        &half_bytes,
        wgpu::TexelCopyBufferLayout {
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

/// Reads back the lazily allocated `Rgba16Float` HDR scRGB output texture as `[f32; 4]` pixels.
#[must_use]
pub fn readback_hdr_scrgb(ctx: &RenderContext) -> Vec<[f32; 4]> {
    let w = ctx.config.width;
    let h = ctx.config.height;
    let unpadded = w * 8;
    let align = wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
    let padded = unpadded.div_ceil(align) * align;

    let readback = ctx.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("Renderer Suite HDR Output Readback Buffer"),
        size: u64::from(padded) * u64::from(h),
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut encoder = ctx
        .device
        .create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("Renderer Suite HDR Output Readback Encoder"),
        });
    ctx.with_hdr_output_resources(|hdr| {
        encoder.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo {
                texture: &hdr.output_texture,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::TexelCopyBufferInfo {
                buffer: &readback,
                layout: wgpu::TexelCopyBufferLayout {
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
    .expect("HDR output resources must be allocated when HDR output is enabled");
    ctx.queue.submit(std::iter::once(encoder.finish()));

    let slice = readback.slice(..);
    let (tx, rx) = std::sync::mpsc::channel();
    slice.map_async(wgpu::MapMode::Read, move |res| {
        let _ = tx.send(res);
    });
    let _ = ctx.device.poll(wgpu::PollType::wait_indefinitely());
    rx.recv().expect("map channel").expect("map ok");

    let mapped = slice.get_mapped_range().expect("mapped range");
    let mut out = Vec::with_capacity((w * h) as usize);
    for y in 0..h {
        let row = &mapped[(y * padded) as usize..(y * padded + unpadded) as usize];
        for px in row.as_chunks::<8>().0 {
            out.push([
                sh2_renderer::post::f16_bits_to_f32(u16::from_le_bytes([px[0], px[1]])),
                sh2_renderer::post::f16_bits_to_f32(u16::from_le_bytes([px[2], px[3]])),
                sh2_renderer::post::f16_bits_to_f32(u16::from_le_bytes([px[4], px[5]])),
                sh2_renderer::post::f16_bits_to_f32(u16::from_le_bytes([px[6], px[7]])),
            ]);
        }
    }
    drop(mapped);
    readback.unmap();
    out
}

/// Reads back the offscreen `ldr_output_texture` (`Rgba8Unorm`) into tightly-packed RGBA8 bytes.
#[must_use]
pub fn readback_ldr_rgba8(ctx: &RenderContext) -> Vec<u8> {
    let w = ctx.config.width;
    let h = ctx.config.height;
    let unpadded = w * 4;
    let align = wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
    let padded = unpadded.div_ceil(align) * align;

    let readback = ctx.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("Renderer Suite LDR Readback Buffer"),
        size: u64::from(padded) * u64::from(h),
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut encoder = ctx
        .device
        .create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("Renderer Suite LDR Readback Encoder"),
        });
    encoder.copy_texture_to_buffer(
        wgpu::TexelCopyTextureInfo {
            texture: &ctx.ldr_output_texture,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        wgpu::TexelCopyBufferInfo {
            buffer: &readback,
            layout: wgpu::TexelCopyBufferLayout {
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
    ctx.queue.submit(std::iter::once(encoder.finish()));

    let slice = readback.slice(..);
    let (tx, rx) = std::sync::mpsc::channel();
    slice.map_async(wgpu::MapMode::Read, move |res| {
        let _ = tx.send(res);
    });
    let _ = ctx.device.poll(wgpu::PollType::wait_indefinitely());
    rx.recv().expect("map channel").expect("map ok");

    let mapped = slice.get_mapped_range().expect("mapped range");
    let mut out = Vec::with_capacity((w * h * 4) as usize);
    for row in 0..h {
        let start = (row * padded) as usize;
        out.extend_from_slice(&mapped[start..start + unpadded as usize]);
    }
    drop(mapped);
    readback.unmap();
    out
}

/// Writes tightly-packed RGBA8 bytes as a binary P6 PPM image (dropping alpha).
pub fn write_ppm_rgb(path: &Path, w: u32, h: u32, rgba: &[u8]) {
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let mut buf = Vec::with_capacity((w * h * 3) as usize + 32);
    buf.extend_from_slice(format!("P6\n{w} {h}\n255\n").as_bytes());
    for px in rgba.as_chunks::<4>().0 {
        buf.extend_from_slice(&px[..3]);
    }
    std::fs::write(path, buf).expect("write ppm");
}

/// Writes tightly-packed RGBA8 bytes as a PNG image.
pub fn save_png_rgba(path: &Path, w: u32, h: u32, rgba: &[u8]) {
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    image::save_buffer(path, rgba, w, h, image::ColorType::Rgba8).expect("save png");
}

/// Computes BT.601 mean luminance over tightly-packed RGBA8 pixels.
#[must_use]
pub fn mean_luma(rgba: &[u8]) -> f32 {
    let sum: f64 = rgba
        .as_chunks::<4>()
        .0
        .iter()
        .map(|px| 0.299 * f64::from(px[0]) + 0.587 * f64::from(px[1]) + 0.114 * f64::from(px[2]))
        .sum();
    (sum / (rgba.len() / 4) as f64) as f32
}

/// Uploads an already-parsed retail [`sh2_assets::formats::map::MapFile`] and its material
/// textures onto `ctx` without re-reading `.map` from disk.
#[must_use]
pub fn upload_parsed_map_for_tier(
    ctx: &RenderContext,
    loader: &TextureLoader,
    map: &sh2_assets::formats::map::MapFile,
    room: &str,
    enhanced_4k: bool,
) -> (GpuMap, Vec<Arc<wgpu::BindGroup>>) {
    let gpu_map = GpuMap::from_map(&ctx.device, map);
    let supports_bc = ctx.supports_bc_compression();
    let mut tex_bgs = Vec::with_capacity(map.materials.len());
    for (idx, mat) in map.materials.iter().enumerate() {
        let tid = u32::from(mat.texture_id);
        let (wrap_u, wrap_v) = map.texture_uv_wrap_axes(tid);
        let is_packed_atlas = !wrap_u && !wrap_v;
        let bg = if let Some(tex) = map.textures.get(&tid) {
            if let Some(prepared) = prepare_map_texture_from_map_tex_with_atlas_mode(
                tex.clone(),
                supports_bc,
                is_packed_atlas,
            ) {
                let norm_prep = if enhanced_4k {
                    prepare_4k_map_normal_cpu(loader, tid, false, supports_bc, is_packed_atlas)
                } else {
                    None
                };
                ctx.upload_prepared_texture_bind_group_with_normal(
                    &prepared,
                    norm_prep.as_ref(),
                    wrap_u,
                    wrap_v,
                    Some(&format!("{room}_mat_{idx}")),
                )
            } else if let Ok(rgba) = tex.to_rgba() {
                ctx.create_texture_bind_group(
                    tex.width as u32,
                    tex.height as u32,
                    &rgba,
                    Some(&format!("{room}_mat_{idx}")),
                )
            } else {
                Arc::clone(&ctx.default_texture_bind_group)
            }
        } else {
            Arc::clone(&ctx.default_texture_bind_group)
        };
        tex_bgs.push(bg);
    }
    (gpu_map, tex_bgs)
}

/// Loads a retail `.map` at either original PS2 or 4K AI Master enhancement tier and uploads its
/// geometry + material texture bind groups onto `ctx` (shared across Layer 4 visual proof tests).
#[must_use]
pub fn upload_map_for_tier(
    ctx: &RenderContext,
    loader: &TextureLoader,
    map_rel: &str,
    room: &str,
    enhanced_4k: bool,
) -> (GpuMap, Vec<Arc<wgpu::BindGroup>>) {
    let map = loader
        .load_map_for_enhancement(map_rel, room, enhanced_4k, enhanced_4k)
        .expect("load map");
    upload_parsed_map_for_tier(ctx, loader, &map, room, enhanced_4k)
}
