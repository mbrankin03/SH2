//! Standalone Layer 3 & Layer 4 parity tests and visual proof generator for `SH2-415`.
//!
//! Covers all three Wave 2 playtest sub-fixes without modifying shared test registries:
//! 1. `SecondaryBonePhysics` (`for_james`, `for_maria`, non-James/Maria explicit match) &
//!    retail running-with-shotgun/rifle arm pose parity (`ps09` `#25`, `rr29` `#29`).
//! 2. `hhh_jms.mdl` hair seam in BOTH Vanilla & Enhanced modes (`ClampToEdge`, opaque
//!    strip-seam normal weld preserving `red.mdl` helmet & `tprim` hair cards, `.cls` morph
//!    retention, mirrored-UV cotangent guard; `ru25` `#39`).
//! 3. `cc74..cc77` fog-matched abyss floor at `Y = +2750.0 mm` (`MAP_SHADER_FLAG_FOG_MATCHED_ABYSS`,
//!    Day/Sunset/Night + PS2 Rail + FPS downward; `cc77` `#18`).

mod abyss_proof;
mod hair_and_abyss;
mod weapon_grip;

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use sh2_assets::formats::mdls::ModelFile;
use sh2_assets::formats::TextureLoader;
use sh2_core::config::WorldTextureQuality;
use sh2_renderer::{
    dilate_transparent_border_rgb, refine_4k_chr_texture_from_sources,
    scaled_border_dilation_passes, RenderContext,
};

pub(crate) fn proof_out_dir() -> Option<PathBuf> {
    std::env::var("SH2_VISUAL_PROOF_DIR")
        .ok()
        .map(PathBuf::from)
        .inspect(|p| {
            let _ = std::fs::create_dir_all(p);
        })
}

pub(crate) fn save_png(dir: &Path, name: &str, width: u32, height: u32, rgba: &[u8]) {
    let img = image::RgbaImage::from_raw(width, height, rgba.to_vec()).expect("valid RGBA image");
    img.save(dir.join(name)).expect("save proof PNG");
}

pub(crate) fn readback_ldr_rgba(ctx: &RenderContext) -> Vec<u8> {
    let (w, h) = (ctx.config.width, ctx.config.height);
    let bpr = (w * 4).div_ceil(256) * 256;
    let buf = ctx.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("SH2-415 Proof Readback"),
        size: u64::from(bpr) * u64::from(h),
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut enc = ctx
        .device
        .create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("SH2-415 Proof Readback Encoder"),
        });
    enc.copy_texture_to_buffer(
        wgpu::ImageCopyTexture {
            texture: &ctx.ldr_output_texture,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        wgpu::ImageCopyBuffer {
            buffer: &buf,
            layout: wgpu::ImageDataLayout {
                offset: 0,
                bytes_per_row: Some(bpr),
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
    let slice = buf.slice(..);
    let (tx, rx) = std::sync::mpsc::channel();
    slice.map_async(wgpu::MapMode::Read, move |res| {
        let _ = tx.send(res);
    });
    ctx.device.poll(wgpu::Maintain::Wait);
    rx.recv().expect("readback recv").expect("map readback");
    let data = slice.get_mapped_range();
    let mut out = Vec::with_capacity((w * h * 4) as usize);
    for y in 0..h as usize {
        let start = y * bpr as usize;
        out.extend_from_slice(&data[start..start + (w * 4) as usize]);
    }
    drop(data);
    buf.unmap();
    out
}

pub(crate) fn build_model_texture_bgs(
    ctx: &RenderContext,
    model: &ModelFile,
    data_dir: &Path,
    quality: WorldTextureQuality,
    wrap_uv: bool,
) -> (Vec<Arc<wgpu::BindGroup>>, HashMap<u16, u16>) {
    let mut unique_ids: Vec<u16> = model.primitives.iter().map(|p| p.texture_index).collect();
    unique_ids.sort_unstable();
    unique_ids.dedup();
    let loader = if quality.uses_4k_albedo() {
        Some(TextureLoader::new(
            data_dir,
            data_dir.parent().map(|r| r.join("sh2e")),
        ))
    } else {
        None
    };
    let mut bgs = Vec::with_capacity(unique_ids.len());
    let mut map = HashMap::with_capacity(unique_ids.len());
    let supports_bc = ctx.supports_bc_compression();
    for (slot, tid) in unique_ids.iter().copied().enumerate() {
        map.insert(tid, slot as u16);
        let Some(tex) = model.textures.get(&u32::from(tid)) else {
            bgs.push(Arc::clone(&ctx.default_texture_bind_group));
            continue;
        };
        let Ok(mut van_rgba) = tex.to_rgba() else {
            bgs.push(Arc::clone(&ctx.default_texture_bind_group));
            continue;
        };
        let bg = if quality.uses_4k_albedo() {
            if let Some(mut dec) = loader
                .as_ref()
                .and_then(|tl| tl.load_4k_chr_texture_override(u32::from(tid)))
            {
                refine_4k_chr_texture_from_sources(
                    tex.width as u32,
                    tex.height as u32,
                    &van_rgba,
                    None,
                    dec.width as u32,
                    dec.height as u32,
                    &mut dec.rgba,
                );
                let passes = scaled_border_dilation_passes(
                    tex.width as u32,
                    tex.height as u32,
                    dec.width as u32,
                    dec.height as u32,
                    2,
                );
                dilate_transparent_border_rgb(
                    dec.width as u32,
                    dec.height as u32,
                    &mut dec.rgba,
                    passes,
                );
                let normal_prep = loader.as_ref().and_then(|tl| {
                    tl.load_4k_normal_dds_for_mode(u32::from(tid), false)
                        .and_then(|dds| {
                            sh2_renderer::prepare_precompressed_dds_cpu(dds, true, supports_bc)
                        })
                        .or_else(|| {
                            tl.load_4k_normal_map_for_mode(u32::from(tid), false)
                                .map(|n| {
                                    sh2_renderer::prepare_normal_roughness_texture_cpu_owned(
                                        n.width as u32,
                                        n.height as u32,
                                        n.rgba,
                                        supports_bc,
                                    )
                                })
                        })
                });
                let diff_prep = sh2_renderer::prepare_mipmapped_texture_cpu_owned(
                    dec.width as u32,
                    dec.height as u32,
                    dec.rgba,
                    supports_bc,
                );
                ctx.upload_prepared_texture_bind_group_with_normal(
                    &diff_prep,
                    normal_prep.as_ref(),
                    wrap_uv,
                    wrap_uv,
                    None,
                )
            } else {
                dilate_transparent_border_rgb(
                    tex.width as u32,
                    tex.height as u32,
                    &mut van_rgba,
                    2,
                );
                ctx.create_mipmapped_texture_bind_group_with_wrap(
                    tex.width as u32,
                    tex.height as u32,
                    &van_rgba,
                    wrap_uv,
                    wrap_uv,
                    None,
                )
            }
        } else {
            dilate_transparent_border_rgb(tex.width as u32, tex.height as u32, &mut van_rgba, 2);
            ctx.create_mipmapped_texture_bind_group_with_wrap(
                tex.width as u32,
                tex.height as u32,
                &van_rgba,
                wrap_uv,
                wrap_uv,
                None,
            )
        };
        bgs.push(bg);
    }
    (bgs, map)
}
