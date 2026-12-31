//! Shared offscreen readback, triangle projection, and outdoor tile wait helpers for `SH2-208`.

use std::path::Path;
use std::time::{Duration, Instant};

use sh2_assets::formats::map::{BatchGroup, MapFile};
use sh2_core::world::OutdoorTileStreamer;
use sh2_renderer::{GpuOutdoorTilePool, RenderContext};

pub(super) fn readback_ldr_rgba8(ctx: &RenderContext) -> Vec<u8> {
    let w = ctx.config.width;
    let h = ctx.config.height;
    let unpadded = w * 4;
    let align = wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
    let padded = unpadded.div_ceil(align) * align;

    let staging = ctx.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("SH2-208 Readback Buffer"),
        size: u64::from(padded) * u64::from(h),
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });

    let mut enc = ctx
        .device
        .create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("SH2-208 Readback Encoder"),
        });
    enc.copy_texture_to_buffer(
        wgpu::TexelCopyTextureInfo {
            texture: &ctx.ldr_output_texture,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        wgpu::TexelCopyBufferInfo {
            buffer: &staging,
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
    ctx.queue.submit(std::iter::once(enc.finish()));

    let slice = staging.slice(..);
    let (tx, rx) = std::sync::mpsc::channel();
    slice.map_async(wgpu::MapMode::Read, move |res| {
        let _ = tx.send(res);
    });
    let _ = ctx.device.poll(wgpu::PollType::wait_indefinitely());
    rx.recv().expect("map channel").expect("map ok");

    let data = slice.get_mapped_range().expect("mapped range");
    let mut out = Vec::with_capacity((w * h * 4) as usize);
    for row in 0..h {
        let start = (row * padded) as usize;
        out.extend_from_slice(&data[start..start + unpadded as usize]);
    }
    drop(data);
    staging.unmap();
    out
}

pub(super) fn write_ppm_rgb(path: &Path, w: u32, h: u32, rgba: &[u8]) {
    let mut buf = Vec::with_capacity((w * h * 3) as usize + 32);
    buf.extend_from_slice(format!("P6\n{w} {h}\n255\n").as_bytes());
    for px in rgba.as_chunks::<4>().0 {
        buf.extend_from_slice(&px[..3]);
    }
    std::fs::write(path, buf).expect("write ppm");
}

/// Projects all triangles of `ca25.map` batches matching `target_tex_id`, `target_group`, and
/// vertex Y-elevation range (`y_min..=y_max`, PS2 Y-down mm) into `width x height` pixel
/// coordinates using `vp`, returning the deduplicated list of covered `(x, y)` pixels.
pub(super) fn project_map_texture_pixels(
    map: &MapFile,
    target_tex_id: u16,
    target_group: BatchGroup,
    y_range: std::ops::RangeInclusive<f32>,
    vp: glam::Mat4,
    width: u32,
    height: u32,
) -> Vec<(usize, usize)> {
    let mut covered = vec![false; (width * height) as usize];
    let wf = width as f32;
    let hf = height as f32;

    let to_screen = |p: [f32; 3]| -> Option<glam::Vec2> {
        let clip = vp * glam::Vec4::new(p[0], p[1], p[2], 1.0);
        if clip.w <= 1e-4 {
            return None;
        }
        let ndc = clip.truncate() / clip.w;
        if !(0.0..=1.0).contains(&ndc.z) {
            return None;
        }
        Some(glam::Vec2::new(
            (ndc.x * 0.5 + 0.5) * wf,
            (0.5 - ndc.y * 0.5) * hf,
        ))
    };

    let edge = |a: glam::Vec2, b: glam::Vec2, p: glam::Vec2| -> f32 {
        (p.x - a.x) * (b.y - a.y) - (p.y - a.y) * (b.x - a.x)
    };

    for batch in &map.batches {
        if batch.group != target_group {
            continue;
        }
        let Some(mat) = map.materials.get(batch.material_index) else {
            continue;
        };
        if mat.texture_id != target_tex_id {
            continue;
        }
        for tri in batch.indices.as_chunks::<3>().0 {
            let p0 = batch.positions[tri[0] as usize];
            let p1 = batch.positions[tri[1] as usize];
            let p2 = batch.positions[tri[2] as usize];
            if !y_range.contains(&p0[1]) || !y_range.contains(&p1[1]) || !y_range.contains(&p2[1]) {
                continue;
            }
            let Some(a) = to_screen(p0) else {
                continue;
            };
            let Some(b) = to_screen(p1) else {
                continue;
            };
            let Some(c) = to_screen(p2) else {
                continue;
            };
            let area = edge(a, b, c);
            if area.abs() < 1e-4 {
                continue;
            }
            let min_x = a.x.min(b.x).min(c.x).floor().max(0.0) as usize;
            let max_x = a.x.max(b.x).max(c.x).ceil().min(wf - 1.0) as usize;
            let min_y = a.y.min(b.y).min(c.y).floor().max(0.0) as usize;
            let max_y = a.y.max(b.y).max(c.y).ceil().min(hf - 1.0) as usize;
            for y in min_y..=max_y {
                for x in min_x..=max_x {
                    let p = glam::Vec2::new(x as f32 + 0.5, y as f32 + 0.5);
                    let w0 = edge(b, c, p);
                    let w1 = edge(c, a, p);
                    let w2 = edge(a, b, p);
                    let inside = if area > 0.0 {
                        w0 >= 0.0 && w1 >= 0.0 && w2 >= 0.0
                    } else {
                        w0 <= 0.0 && w1 <= 0.0 && w2 <= 0.0
                    };
                    if inside {
                        covered[y * width as usize + x] = true;
                    }
                }
            }
        }
    }

    let mut out = Vec::new();
    for y in 0..height as usize {
        for x in 0..width as usize {
            if covered[y * width as usize + x] {
                out.push((x, y));
            }
        }
    }
    out
}

pub(super) fn pixel_luma(rgba: &[u8], width: usize, x: usize, y: usize) -> u16 {
    let i = (y * width + x) * 4;
    (u16::from(rgba[i]) + u16::from(rgba[i + 1]) + u16::from(rgba[i + 2])) / 3
}

pub(super) fn wait_until_resident(
    pool: &mut GpuOutdoorTilePool,
    streamer: &mut OutdoorTileStreamer,
    ctx: &RenderContext,
    expected_blocks: &[u16],
    timeout_secs: u64,
) {
    let deadline = Instant::now() + Duration::from_secs(timeout_secs);
    while Instant::now() < deadline {
        for block_no in pool.poll_uploads(ctx, 4) {
            streamer.mark_resident(block_no);
        }
        if expected_blocks.iter().all(|&b| pool.get(b).is_some()) {
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
}
