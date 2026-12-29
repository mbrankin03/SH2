//! Single-tier character/enemy GPU texture decoding, SH2:EE / 4K refinement, and upscaling (`SH2-181`).

mod sources;

use sources::upscale_hd_preview_rgba;
pub(super) use sources::{load_sh2e_model_textures, load_vanilla_model_textures};

use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;

use sh2_assets::formats::mdls::ModelTexture;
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
                    tl.load_4k_chr_normal_dds_for_mode(tidx, prefer_neural)
                        .and_then(|dds| {
                            sh2_renderer::prepare_precompressed_dds_cpu(dds, true, supports_bc)
                        })
                        .or_else(|| {
                            tl.load_4k_chr_normal_map_for_mode(tidx, prefer_neural)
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
///
/// Uses `AddressMode::ClampToEdge` (`wrap_u = false, wrap_v = false`) for both Vanilla/SH2:EE
/// `Raw2d` and 4K `MipmappedPbr` uploads, matching `2,040 / 2,042` retail `.mdl` primitives per
/// `sh2pc.exe` `FUN_00501540` (`0x005016ea..0x00501741`: `D3DTSS_ADDRESSU = 0x0d`,
/// `D3DTSS_ADDRESSV = 0x0e`, value `3 = D3DTADDRESS_CLAMP`; only `ate_01.mdl` and `ate_05.mdl`
/// opaque prim 0 encode `(1, 1)` `D3DTADDRESS_WRAP`). This eliminates U-wrap edge bleed along the
/// back-of-head seam on `hhh_jms.mdl` and other character sheets in BOTH Vanilla and Enhanced modes.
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
            } => ctx.create_mipmapped_texture_bind_group_with_wrap(
                *width,
                *height,
                rgba,
                false,
                false,
                Some(label),
            ),
            PreparedCharacterTextureSlot::MipmappedPbr {
                diffuse,
                normal,
                label,
            } => ctx.upload_prepared_texture_bind_group_with_normal(
                diffuse,
                normal.as_ref(),
                false,
                false,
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
