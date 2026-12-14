//! Single-tier character/enemy GPU texture decoding, SH2:EE / 4K refinement, and upscaling (`SH2-181`).

use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;

use sh2_assets::formats::mdls::{companion_texture_mdl_path, parse_mdl, ModelTexture};
use sh2_assets::formats::TextureLoader;
use sh2_core::config::WorldTextureQuality;
use sh2_renderer::{PreparedGpuTexture, RenderContext};

/// Pure-CPU prepared character/enemy texture slot ready for fast main-thread GPU upload (`SH2-219`).
pub(crate) enum PreparedCharacterTextureSlot {
    /// Fallback to [`RenderContext::default_texture_bind_group`].
    Default,
    /// Single-mip uncompressed RGBA8 texture (vanilla PS2, SH2:EE HD, or procedural 2x preview).
    Raw2d {
        width: u32,
        height: u32,
        rgba: Vec<u8>,
        label: String,
    },
    /// Mipmapped BC1/BC3/RGBA8 diffuse texture + optional PBR normal/roughness texture.
    MipmappedPbr {
        diffuse: PreparedGpuTexture,
        normal: Option<PreparedGpuTexture>,
        label: String,
    },
}

/// Generates a high-resolution procedural HD inspection variation from an RGBA8 texture
/// when an external SH2:EE `.dds`/`.png` replacement texture is not found on disk,
/// allowing side-by-side filtering & detail comparison in the Model Viewer.
pub(crate) fn upscale_hd_preview_rgba(
    rgba: &[u8],
    width: usize,
    height: usize,
) -> (u32, u32, Vec<u8>) {
    if width == 0 || height == 0 || rgba.len() < width * height * 4 {
        return (1, 1, vec![255, 255, 255, 255]);
    }
    let out_w = width * 2;
    let out_h = height * 2;
    let mut out = vec![0u8; out_w * out_h * 4];

    for y in 0..out_h {
        let sy = (y / 2).min(height - 1);
        let sy_next = (sy + 1).min(height - 1);
        let fy = if y % 2 == 1 { 0.5f32 } else { 0.0f32 };

        for x in 0..out_w {
            let sx = (x / 2).min(width - 1);
            let sx_next = (sx + 1).min(width - 1);
            let fx = if x % 2 == 1 { 0.5f32 } else { 0.0f32 };

            let p00 = (sy * width + sx) * 4;
            let p10 = (sy * width + sx_next) * 4;
            let p01 = (sy_next * width + sx) * 4;
            let p11 = (sy_next * width + sx_next) * 4;

            let dst = (y * out_w + x) * 4;
            let a00 = rgba[p00 + 3] as f32;
            let a10 = rgba[p10 + 3] as f32;
            let a01 = rgba[p01 + 3] as f32;
            let a11 = rgba[p11 + 3] as f32;

            let w00 = (1.0 - fx) * (1.0 - fy);
            let w10 = fx * (1.0 - fy);
            let w01 = (1.0 - fx) * fy;
            let w11 = fx * fy;

            let out_a = a00 * w00 + a10 * w10 + a01 * w01 + a11 * w11;
            out[dst + 3] = out_a.clamp(0.0, 255.0) as u8;

            // Weight RGB interpolation by alpha when mixing cutout (a == 0) and visible texels
            // so transparent cutout texels never darken or fringe adjacent hair/alpha edges.
            let aw00 = w00 * a00.max(1.0);
            let aw10 = w10 * a10.max(1.0);
            let aw01 = w01 * a01.max(1.0);
            let aw11 = w11 * a11.max(1.0);
            let aw_sum = (aw00 + aw10 + aw01 + aw11).max(1e-5);

            for c in 0..3 {
                let v00 = rgba[p00 + c] as f32;
                let v10 = rgba[p10 + c] as f32;
                let v01 = rgba[p01 + c] as f32;
                let v11 = rgba[p11 + c] as f32;
                let mut val = (v00 * aw00 + v10 * aw10 + v01 * aw01 + v11 * aw11) / aw_sum;
                // Subtle micro-contrast sharpening on RGB channels only when all 4 neighbors are non-transparent
                if a00 > 0.0 && a10 > 0.0 && a01 > 0.0 && a11 > 0.0 {
                    let lap = v00 * 4.0 - (v10 + v01 + v11 + v00);
                    val = (val + lap * 0.15).clamp(0.0, 255.0);
                }
                out[dst + c] = val.clamp(0.0, 255.0) as u8;
            }
        }
    }

    (out_w as u32, out_h as u32, out)
}

/// Reloads embedded vanilla textures from disk (plus companion `.mdl` textures for `no_tex = 1`
/// variants) for on-demand character texture tier switching (`SH2-181`).
pub(super) fn load_vanilla_model_textures(
    base_root: &Path,
    mdl_rel: &str,
) -> HashMap<u32, ModelTexture> {
    let van_rel = mdl_rel
        .strip_prefix("sh2e/")
        .map(|s| format!("data/{s}"))
        .unwrap_or_else(|| mdl_rel.to_string());
    let primary_path = base_root.join(&van_rel);
    let bytes = std::fs::read(&primary_path)
        .or_else(|_| std::fs::read(base_root.join(mdl_rel)))
        .ok();
    let Some(mut model) = bytes.and_then(|b| parse_mdl(&b).ok()) else {
        return HashMap::new();
    };
    if model.textures.is_empty() {
        if let Some(comp_rel) = companion_texture_mdl_path(mdl_rel) {
            if let Ok(comp_bytes) = std::fs::read(base_root.join(comp_rel)) {
                if let Ok(comp_mdl) = parse_mdl(&comp_bytes) {
                    model.textures = comp_mdl.textures;
                }
            }
        }
    }
    model.textures
}

/// Loads optional `sh2e/` override textures for `mdl_rel` (or its companion `.mdl`), returning
/// `None` when `quality == WorldTextureQuality::OriginalPs2` or no `sh2e/` override exists.
pub(super) fn load_sh2e_model_textures(
    base_root: &Path,
    mdl_rel: &str,
) -> Option<HashMap<u32, ModelTexture>> {
    let sh2e_cand = if let Some(stripped) = mdl_rel.strip_prefix("data/") {
        Some(base_root.join("sh2e").join(stripped))
    } else if mdl_rel.starts_with("sh2e/") {
        Some(base_root.join(mdl_rel))
    } else {
        None
    };

    if let Some(p) = sh2e_cand {
        if let Ok(bytes) = std::fs::read(&p) {
            if let Ok(mdl) = parse_mdl(&bytes) {
                if !mdl.textures.is_empty() {
                    return Some(mdl.textures);
                }
            }
        }
    }

    if let Some(comp_rel) = companion_texture_mdl_path(mdl_rel) {
        if let Some(stripped) = comp_rel.strip_prefix("data/") {
            let sh2e_comp = base_root.join("sh2e").join(stripped);
            if let Ok(bytes) = std::fs::read(&sh2e_comp) {
                if let Ok(mdl) = parse_mdl(&bytes) {
                    if !mdl.textures.is_empty() {
                        return Some(mdl.textures);
                    }
                }
            }
        }
    }

    None
}

/// Prepares ONLY the single active [`WorldTextureQuality`] tier of character/enemy textures on
/// CPU in parallel across `unique_tex_ids` (bounded to 4 workers), avoiding 16–64 MB RGBA clones
/// and using the pre-compressed DDS fast path for 4K PBR normals (`SH2-181`, `SH2-219`).
#[allow(clippy::too_many_arguments)]
pub(crate) fn prepare_character_textures_cpu(
    character_name: &'static str,
    chara_id: u32,
    base_root: &Path,
    mdl_rel: &str,
    unique_tex_ids: &[u16],
    van_textures: &HashMap<u32, ModelTexture>,
    quality: WorldTextureQuality,
    supports_bc: bool,
) -> Vec<PreparedCharacterTextureSlot> {
    if unique_tex_ids.is_empty() {
        return Vec::new();
    }

    let sh2e_textures = if quality != WorldTextureQuality::OriginalPs2 {
        load_sh2e_model_textures(base_root, mdl_rel)
    } else {
        None
    };
    let tex_loader = if quality.uses_4k_albedo() {
        Some(TextureLoader::new(
            base_root.join("data"),
            Some(base_root.join("sh2e")),
        ))
    } else {
        None
    };

    const MAX_CHR_TEX_PREP_WORKERS: usize = 4;
    let worker_count = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(1)
        .min(MAX_CHR_TEX_PREP_WORKERS)
        .min(unique_tex_ids.len());

    let next_idx = std::sync::atomic::AtomicUsize::new(0);
    let slots: Vec<std::sync::Mutex<Option<PreparedCharacterTextureSlot>>> = (0..unique_tex_ids
        .len())
        .map(|_| std::sync::Mutex::new(None))
        .collect();

    let sh2e_ref = sh2e_textures.as_ref();
    let tex_loader_ref = tex_loader.as_ref();

    std::thread::scope(|scope| {
        for _ in 0..worker_count {
            scope.spawn(|| loop {
                let idx = next_idx.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                if idx >= unique_tex_ids.len() {
                    break;
                }
                let tidx = u32::from(unique_tex_ids[idx]);
                let prepared = prepare_single_character_texture_slot(
                    character_name,
                    chara_id,
                    tidx,
                    van_textures,
                    sh2e_ref,
                    tex_loader_ref,
                    quality,
                    supports_bc,
                );
                if let Ok(mut guard) = slots[idx].lock() {
                    *guard = Some(prepared);
                }
            });
        }
    });

    slots
        .into_iter()
        .map(|m| {
            m.into_inner()
                .ok()
                .flatten()
                .unwrap_or(PreparedCharacterTextureSlot::Default)
        })
        .collect()
}

#[allow(clippy::too_many_arguments)]
fn prepare_single_character_texture_slot(
    character_name: &'static str,
    chara_id: u32,
    tidx: u32,
    van_textures: &HashMap<u32, ModelTexture>,
    sh2e_textures: Option<&HashMap<u32, ModelTexture>>,
    tex_loader: Option<&TextureLoader>,
    quality: WorldTextureQuality,
    supports_bc: bool,
) -> PreparedCharacterTextureSlot {
    let Some(tex) = van_textures.get(&tidx) else {
        return PreparedCharacterTextureSlot::Default;
    };
    let Ok(mut rgba) = tex.to_rgba() else {
        return PreparedCharacterTextureSlot::Default;
    };

    // Models in `sh2pc.exe` `FUN_004ffde0` (`0x004ffde0`, `sh2pc_004f0000.c:11157-11160`) disable
    // `D3DRS_ALPHATESTENABLE` (`0x0403` `i_radio`, `0x0426` `b_do4`, `0x0712` `x_ringcopper`,
    // `0x0722` `x_keygate`), so their `alpha == 0` texels are solid opaque surfaces whose RGB
    // must NOT be overwritten by cutout border dilation or 4K cutout refinement (`SH2-306`).
    let alpha_test_disabled = sh2_renderer::is_alpha_test_disabled_chara(chara_id);

    // Non-cutout character textures (such as Pyramid Head's helmet `1303`/`1307`, Great Knife `1305`,
    // Lying Figure `1282`, and Abstract Daddy `1293`) store PS2 specular/gloss intensity in the DXT5
    // alpha channel with `van_min_alpha > 0` across 100% of texels. Preserve that non-zero alpha floor
    // on any HD / 4K override so bicubic ringing or compression artifacts never punch cutout holes.
    let van_min_alpha = rgba
        .as_chunks::<4>()
        .0
        .iter()
        .map(|px| px[3])
        .min()
        .unwrap_or(255);

    match quality {
        WorldTextureQuality::OriginalPs2 => {
            if !alpha_test_disabled {
                sh2_renderer::dilate_transparent_border_rgb(
                    tex.width as u32,
                    tex.height as u32,
                    &mut rgba,
                    2,
                );
            }
            PreparedCharacterTextureSlot::Raw2d {
                width: tex.width as u32,
                height: tex.height as u32,
                rgba,
                label: format!("{character_name} Vanilla Texture {tidx}"),
            }
        }
        WorldTextureQuality::Sh2eeHd => {
            if let Some(hd_tex) = sh2e_textures.and_then(|m| m.get(&tidx)) {
                if let Ok(mut hd_rgba) = hd_tex.to_rgba() {
                    if van_min_alpha > 0 {
                        for px in hd_rgba.as_chunks_mut::<4>().0 {
                            px[3] = px[3].max(van_min_alpha);
                        }
                    }
                    if !alpha_test_disabled {
                        let sh2e_passes = sh2_renderer::scaled_border_dilation_passes(
                            tex.width as u32,
                            tex.height as u32,
                            hd_tex.width as u32,
                            hd_tex.height as u32,
                            2,
                        );
                        sh2_renderer::dilate_transparent_border_rgb(
                            hd_tex.width as u32,
                            hd_tex.height as u32,
                            &mut hd_rgba,
                            sh2e_passes,
                        );
                    }
                    return PreparedCharacterTextureSlot::Raw2d {
                        width: hd_tex.width as u32,
                        height: hd_tex.height as u32,
                        rgba: hd_rgba,
                        label: format!("{character_name} SH2:EE HD Texture {tidx}"),
                    };
                }
                if !alpha_test_disabled {
                    sh2_renderer::dilate_transparent_border_rgb(
                        tex.width as u32,
                        tex.height as u32,
                        &mut rgba,
                        2,
                    );
                }
                return PreparedCharacterTextureSlot::Raw2d {
                    width: tex.width as u32,
                    height: tex.height as u32,
                    rgba,
                    label: format!("{character_name} Vanilla Texture {tidx}"),
                };
            }
            if !alpha_test_disabled {
                sh2_renderer::dilate_transparent_border_rgb(
                    tex.width as u32,
                    tex.height as u32,
                    &mut rgba,
                    2,
                );
            }
            let (hw, hh, mut hd_rgba) = upscale_hd_preview_rgba(&rgba, tex.width, tex.height);
            if !alpha_test_disabled {
                sh2_renderer::dilate_transparent_border_rgb(hw, hh, &mut hd_rgba, 2);
            }
            PreparedCharacterTextureSlot::Raw2d {
                width: hw,
                height: hh,
                rgba: hd_rgba,
                label: format!("{character_name} Enhanced Texture {tidx}"),
            }
        }
        WorldTextureQuality::Ai4kMaster | WorldTextureQuality::Ai4kNeuralPbr => {
            let prefer_neural = quality.prefers_neural_pbr();
            let sh2e_raw: Option<(u32, u32, Vec<u8>)> =
                sh2e_textures.and_then(|m| m.get(&tidx)).and_then(|hd_tex| {
                    hd_tex.to_rgba().ok().map(|mut hd_rgba| {
                        if van_min_alpha > 0 {
                            for px in hd_rgba.as_chunks_mut::<4>().0 {
                                px[3] = px[3].max(van_min_alpha);
                            }
                        }
                        (hd_tex.width as u32, hd_tex.height as u32, hd_rgba)
                    })
                });

            if let Some(mut dec) = tex_loader.and_then(|tl| tl.load_4k_chr_texture_override(tidx)) {
                if van_min_alpha > 0 {
                    for px in dec.rgba.as_chunks_mut::<4>().0 {
                        px[3] = px[3].max(van_min_alpha);
                    }
                }
                if !alpha_test_disabled {
                    if van_min_alpha == 0 || sh2e_raw.is_some() {
                        sh2_renderer::refine_4k_chr_texture_from_sources(
                            tex.width as u32,
                            tex.height as u32,
                            &rgba,
                            sh2e_raw.as_ref().map(|(w, h, b)| (*w, *h, b.as_slice())),
                            dec.width as u32,
                            dec.height as u32,
                            &mut dec.rgba,
                        );
                    }
                    let hd_passes = sh2_renderer::scaled_border_dilation_passes(
                        tex.width as u32,
                        tex.height as u32,
                        dec.width as u32,
                        dec.height as u32,
                        2,
                    );
                    sh2_renderer::dilate_transparent_border_rgb(
                        dec.width as u32,
                        dec.height as u32,
                        &mut dec.rgba,
                        hd_passes,
                    );
                }
                let normal_prepared = tex_loader.and_then(|tl| {
                    tl.load_4k_normal_dds_for_mode(tidx, prefer_neural)
                        .and_then(|dds| {
                            sh2_renderer::prepare_precompressed_dds_cpu(dds, true, supports_bc)
                        })
                        .or_else(|| {
                            tl.load_4k_normal_map_for_mode(tidx, prefer_neural)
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
                tracing::info!(
                    "Loaded 4K AI Master character texture override for '{}' tex_id={} ({}x{}, pbr_normal={})",
                    character_name,
                    tidx,
                    dec.width,
                    dec.height,
                    normal_prepared.is_some(),
                );
                let diffuse = sh2_renderer::prepare_mipmapped_texture_cpu_owned(
                    dec.width as u32,
                    dec.height as u32,
                    dec.rgba,
                    supports_bc,
                );
                return PreparedCharacterTextureSlot::MipmappedPbr {
                    diffuse,
                    normal: normal_prepared,
                    label: format!("{character_name} 4K AI Texture {tidx}"),
                };
            }
            if let Some((sw, sh, mut hd_rgba)) = sh2e_raw {
                if !alpha_test_disabled {
                    let sh2e_passes = sh2_renderer::scaled_border_dilation_passes(
                        tex.width as u32,
                        tex.height as u32,
                        sw,
                        sh,
                        2,
                    );
                    sh2_renderer::dilate_transparent_border_rgb(sw, sh, &mut hd_rgba, sh2e_passes);
                }
                return PreparedCharacterTextureSlot::Raw2d {
                    width: sw,
                    height: sh,
                    rgba: hd_rgba,
                    label: format!("{character_name} SH2:EE HD Texture {tidx}"),
                };
            }
            if !alpha_test_disabled {
                sh2_renderer::dilate_transparent_border_rgb(
                    tex.width as u32,
                    tex.height as u32,
                    &mut rgba,
                    2,
                );
            }
            let (hw, hh, mut hd_rgba) = upscale_hd_preview_rgba(&rgba, tex.width, tex.height);
            if !alpha_test_disabled {
                sh2_renderer::dilate_transparent_border_rgb(hw, hh, &mut hd_rgba, 2);
            }
            PreparedCharacterTextureSlot::Raw2d {
                width: hw,
                height: hh,
                rgba: hd_rgba,
                label: format!("{character_name} Enhanced Texture {tidx}"),
            }
        }
    }
}

/// Uploads CPU-prepared character/enemy texture slots into GPU bind groups on the main thread (`SH2-219`).
pub(crate) fn upload_prepared_character_textures(
    ctx: &RenderContext,
    slots: &[PreparedCharacterTextureSlot],
) -> Vec<Arc<wgpu::BindGroup>> {
    slots
        .iter()
        .map(|slot| match slot {
            PreparedCharacterTextureSlot::Default => Arc::clone(&ctx.default_texture_bind_group),
            PreparedCharacterTextureSlot::Raw2d {
                width,
                height,
                rgba,
                label,
            } => ctx.create_texture_bind_group(*width, *height, rgba, Some(label)),
            PreparedCharacterTextureSlot::MipmappedPbr {
                diffuse,
                normal,
                label,
            } => ctx.upload_prepared_texture_bind_group_with_normal(
                diffuse,
                normal.as_ref(),
                true,
                true,
                Some(label),
            ),
        })
        .collect()
}

/// Builds ONLY the single active [`WorldTextureQuality`] tier of GPU diffuse texture bind groups
/// for a character/enemy model (`SH2-181`, `SH2-219`).
#[allow(clippy::too_many_arguments)]
pub(super) fn build_character_texture_bind_groups_for_quality(
    ctx: &RenderContext,
    character_name: &'static str,
    chara_id: u32,
    base_root: &Path,
    mdl_rel: &str,
    unique_tex_ids: &[u16],
    van_textures: &HashMap<u32, ModelTexture>,
    quality: WorldTextureQuality,
) -> Vec<Arc<wgpu::BindGroup>> {
    let slots = prepare_character_textures_cpu(
        character_name,
        chara_id,
        base_root,
        mdl_rel,
        unique_tex_ids,
        van_textures,
        quality,
        ctx.supports_bc_compression(),
    );
    upload_prepared_character_textures(ctx, &slots)
}
