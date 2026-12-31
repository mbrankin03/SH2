//! Direct-upload and level-0 passthrough CPU preparation for pre-compressed BC1/BC3/BC7 `.dds`
//! textures and embedded `.map` DXT textures (`SH2-219`).

use sh2_assets::formats::dxt::{
    decode_dxt, encode_dxt_rgba, is_opaque_bc1_blocks, DdsBcFormat, PrecompressedDds,
};
use sh2_assets::formats::map::MapTexture;
use sh2_assets::formats::texture::{generate_mipmap_chain_rgba, TextureLoader};

use super::textures::{
    downsample_rgba8_to_max_dim, generate_normal_roughness_mipmap_chain_rgba,
    prepare_map_texture_cpu_with_atlas_mode, prepare_map_texture_cpu_with_policy,
    prepare_mipmapped_texture_cpu_owned, prepare_normal_roughness_texture_cpu_owned,
    prepare_normal_roughness_texture_cpu_with_atlas_mode, MapCutoutMipPolicy, PreparedGpuTexture,
    TextureCompressionLayout, MAP_CUTOUT_NATIVE_MIP_FLOOR, RGBA8_FALLBACK_MAX_DIM,
};

/// Loads and prepares an optional 4K PBR normal+roughness map for a `.map` texture ID (`SH2-361`).
///
/// Suppresses whole-atlas 4K PBR normal maps when `is_packed_atlas` is `true` (`!wrap_u && !wrap_v`)
/// or when `tid` is on the 4K exclusion list: zero-gutter packed `.map` atlases (such as `cb05`
/// `tid=2497` and `ap92` `tid=2290`) produce border normal spikes that turn into lit bevel seams
/// under `PBR_WORLD_NORMAL_XY_SCALE` (`1.5`) + rotated cotangent frames. Wrapping `.map` surfaces
/// (`is_packed_atlas == false`) continue to load DDS-first / RGBA-fallback PBR normals normally.
#[must_use]
pub fn prepare_4k_map_normal_cpu(
    loader: &TextureLoader,
    tid: u32,
    prefer_neural: bool,
    supports_bc: bool,
    is_packed_atlas: bool,
) -> Option<PreparedGpuTexture> {
    if is_packed_atlas || loader.is_4k_map_tid_excluded(tid) {
        return None;
    }
    loader
        .load_4k_normal_dds_for_mode(tid, prefer_neural)
        .and_then(|dds| prepare_precompressed_dds_cpu(dds, true, supports_bc))
        .or_else(|| {
            loader
                .load_4k_normal_map_for_mode(tid, prefer_neural)
                .map(|n| {
                    prepare_normal_roughness_texture_cpu_owned(
                        n.width as u32,
                        n.height as u32,
                        n.rgba,
                        supports_bc,
                    )
                })
        })
}

/// UV-island-aware variant of [`prepare_4k_map_normal_cpu`] (`SH2-511`).
///
/// Unblocks 4K PBR normal+roughness maps on contiguous single-rect `[0, 1]` `.map` surfaces
/// ([`crate::pbr::MapUvAtlasLayout::SingleRect`]) and wrapping surfaces
/// ([`crate::pbr::MapUvAtlasLayout::Wrapping`]), while continuing to suppress whole-atlas 4K
/// normals on true multi-sub-rect packed atlases
/// ([`crate::pbr::MapUvAtlasLayout::MultiSubRectPacked`]) to prevent `SH2-361` bevel seams.
#[must_use]
pub fn prepare_4k_map_normal_cpu_for_layout(
    loader: &TextureLoader,
    tid: u32,
    prefer_neural: bool,
    supports_bc: bool,
    uv_layout: crate::pbr::MapUvAtlasLayout,
) -> Option<PreparedGpuTexture> {
    prepare_4k_map_normal_cpu(
        loader,
        tid,
        prefer_neural,
        supports_bc,
        uv_layout.suppresses_whole_atlas_normal(),
    )
}

/// Prepares a pre-compressed `.dds` surface (`BC1`, `BC3`, or `BC7`) for GPU upload (`SH2-219`):
///
/// - **Tier 1 (`mip_levels.len() > 1 && supports_bc`)**: Direct passthrough of all pre-baked
///   4x4-aligned compressed mip levels (zero RGBA decode, zero CPU mipmap, zero CPU DXT encode).
/// - **Tier 2 (`mip_levels.len() == 1 && supports_bc`, BC1/BC3)**: Preserves the raw level-0 BC
///   blocks untouched (skipping ~75% of all CPU DXT encoding) and generates/encodes only mips `1..N`.
/// - **Fallback (`!supports_bc`)**: Decodes level 0 to RGBA8 and generates uncompressed mips.
#[must_use]
pub fn prepare_precompressed_dds_cpu(
    dds: PrecompressedDds,
    is_normal_roughness: bool,
    supports_bc: bool,
) -> Option<PreparedGpuTexture> {
    prepare_precompressed_dds_cpu_with_atlas_mode(dds, is_normal_roughness, supports_bc, false)
}

/// Pre-compressed `.dds` CPU preparation that caps mipmaps at `MAP_CUTOUT_NATIVE_MIP_FLOOR`
/// (`512`) and uses 1x bilinear filtering when `is_packed_atlas` is `true` (`!wrap_u && !wrap_v`),
/// matching `SLUS_202.28` `shGs_InitDefaultRegsEnv` (`0x001909e0`, `MXL = 0`) and `sh2pc.exe`
/// `FUN_00457200` / `FUN_004590c0` / `FUN_0045aaa0` (`Levels = 1` when `mip_flag == 0`) (`SH2-257`).
#[must_use]
pub fn prepare_precompressed_dds_cpu_with_atlas_mode(
    mut dds: PrecompressedDds,
    is_normal_roughness: bool,
    supports_bc: bool,
    is_packed_atlas: bool,
) -> Option<PreparedGpuTexture> {
    if dds.mip_levels.is_empty() {
        return None;
    }
    let w0 = dds.width.max(1);
    let h0 = dds.height.max(1);
    let can_use_bc =
        supports_bc && w0 >= 4 && h0 >= 4 && w0.is_multiple_of(4) && h0.is_multiple_of(4);

    if can_use_bc && dds.mip_levels.len() > 1 {
        let compression = match dds.format {
            DdsBcFormat::Bc1 => TextureCompressionLayout::Bc1,
            DdsBcFormat::Bc3 => TextureCompressionLayout::Bc3,
            DdsBcFormat::Bc7 => TextureCompressionLayout::Bc7,
        };
        let mip_levels: Vec<(u32, u32, Vec<u8>)> = dds
            .mip_levels
            .into_iter()
            .enumerate()
            .take_while(|(idx, (mw, mh, _))| {
                let bc_ok = *mw >= 4 && *mh >= 4 && mw.is_multiple_of(4) && mh.is_multiple_of(4);
                let atlas_ok = !is_packed_atlas
                    || *idx == 0
                    || *mw >= MAP_CUTOUT_NATIVE_MIP_FLOOR
                    || *mh >= MAP_CUTOUT_NATIVE_MIP_FLOOR;
                bc_ok && atlas_ok
            })
            .map(|(_, level)| level)
            .collect();
        if !mip_levels.is_empty() {
            return Some(PreparedGpuTexture {
                width: w0,
                height: h0,
                format: compression.texture_format(),
                compression,
                use_bilinear_1x: is_packed_atlas,
                mip_levels,
            });
        }
        return None;
    }

    if can_use_bc && dds.format == DdsBcFormat::Bc7 {
        let mip_levels: Vec<(u32, u32, Vec<u8>)> = dds.mip_levels.drain(..1).collect();
        return Some(PreparedGpuTexture {
            width: w0,
            height: h0,
            format: TextureCompressionLayout::Bc7.texture_format(),
            compression: TextureCompressionLayout::Bc7,
            use_bilinear_1x: is_packed_atlas,
            mip_levels,
        });
    }

    let rgba0 = dds.decode_level0_rgba().ok()?;
    if can_use_bc && w0 >= 16 && h0 >= 16 {
        let (compression, dxt_kind) = match dds.format {
            DdsBcFormat::Bc1 => (TextureCompressionLayout::Bc1, 1u8),
            DdsBcFormat::Bc3 => (TextureCompressionLayout::Bc3, 5u8),
            DdsBcFormat::Bc7 => unreachable!("handled above"),
        };
        if let Some((_, _, level0_bc)) = dds.mip_levels.into_iter().next() {
            if is_packed_atlas
                && w0 <= MAP_CUTOUT_NATIVE_MIP_FLOOR
                && h0 <= MAP_CUTOUT_NATIVE_MIP_FLOOR
            {
                return Some(PreparedGpuTexture {
                    width: w0,
                    height: h0,
                    format: compression.texture_format(),
                    compression,
                    use_bilinear_1x: true,
                    mip_levels: vec![(w0, h0, level0_bc)],
                });
            }
            let chain = if is_normal_roughness {
                generate_normal_roughness_mipmap_chain_rgba(rgba0, w0, h0)
            } else {
                generate_mipmap_chain_rgba(rgba0, w0, h0)
            };
            let mut mip_levels = Vec::with_capacity(chain.len());
            mip_levels.push((w0, h0, level0_bc));
            for (mw, mh, mip_rgba) in chain.into_iter().skip(1) {
                if is_packed_atlas
                    && mw < MAP_CUTOUT_NATIVE_MIP_FLOOR
                    && mh < MAP_CUTOUT_NATIVE_MIP_FLOOR
                {
                    break;
                }
                if mw < 4 || mh < 4 || !mw.is_multiple_of(4) || !mh.is_multiple_of(4) {
                    break;
                }
                let bc_bytes = encode_dxt_rgba(&mip_rgba, mw as usize, mh as usize, dxt_kind);
                mip_levels.push((mw, mh, bc_bytes));
            }
            return Some(PreparedGpuTexture {
                width: w0,
                height: h0,
                format: compression.texture_format(),
                compression,
                use_bilinear_1x: is_packed_atlas,
                mip_levels,
            });
        }
    }

    // Cap uncompressed RGBA8 fallback surfaces on `!supports_bc` GPUs (e.g. ASTC-only mobile GPUs)
    // to `1024` px via box-filter downsampling before mip generation to avoid 4x–8x VRAM OOM spikes (`SH2-298`).
    let (fb_w, fb_h, fb_rgba) = if !supports_bc {
        downsample_rgba8_to_max_dim(w0, h0, rgba0, RGBA8_FALLBACK_MAX_DIM, is_normal_roughness)
    } else {
        (w0, h0, rgba0)
    };

    if is_normal_roughness {
        Some(prepare_normal_roughness_texture_cpu_with_atlas_mode(
            fb_w,
            fb_h,
            fb_rgba,
            supports_bc,
            is_packed_atlas,
        ))
    } else if is_packed_atlas {
        Some(prepare_map_texture_cpu_with_atlas_mode(
            fb_w,
            fb_h,
            fb_rgba,
            supports_bc,
            true,
        ))
    } else {
        Some(prepare_mipmapped_texture_cpu_owned(
            fb_w,
            fb_h,
            fb_rgba,
            supports_bc,
        ))
    }
}

/// Runs pure CPU preparation for a [`MapTexture`], preserving raw level-0 BC1/BC3 blocks whenever
/// possible to skip ~75% of CPU DXT re-encoding (`SH2-219`).
#[must_use]
pub fn prepare_map_texture_from_map_tex(
    tex: MapTexture,
    supports_bc: bool,
) -> Option<PreparedGpuTexture> {
    prepare_map_texture_from_map_tex_with_atlas_mode(tex, supports_bc, false)
}

/// Runs pure CPU preparation for a [`MapTexture`] with packed-atlas mipmap capping and 1x bilinear
/// filtering when `is_packed_atlas` is `true` (`!wrap_u && !wrap_v`), preventing zero-gutter sub-tile
/// seam bleed on `.map` floors/walls such as `ap50` carpet (`SH2-257`).
#[must_use]
pub fn prepare_map_texture_from_map_tex_with_atlas_mode(
    tex: MapTexture,
    supports_bc: bool,
    is_packed_atlas: bool,
) -> Option<PreparedGpuTexture> {
    prepare_map_texture_from_map_tex_with_policy(
        tex,
        supports_bc,
        is_packed_atlas,
        MapCutoutMipPolicy::VanillaPs2,
    )
}

/// Runs pure CPU preparation for a [`MapTexture`] honoring [`MapCutoutMipPolicy`] (`SH2-257`,
/// `SH2-470`, `SH2-486`): strict `VanillaPs2` keeps `Levels = 1` / `512` cap + `use_bilinear_1x =
/// true` on both cutouts and packed atlases (`!wrap_u && !wrap_v`), while
/// [`MapCutoutMipPolicy::EnhancedCoveragePreserving`] enables 16x anisotropic filtering
/// (`use_bilinear_1x = false`) across all `.map` textures, generates full albedo-only mip chains
/// on opaque packed atlases and wrapping cutouts, and preserves the `512` mip floor on cutout
/// packed atlases (`has_cutout && is_packed_atlas`) to prevent zero-gutter foliage seam bleed
/// while keeping 4K PBR normal maps suppressed on packed atlases via [`prepare_4k_map_normal_cpu`].
#[must_use]
pub fn prepare_map_texture_from_map_tex_with_policy(
    tex: MapTexture,
    supports_bc: bool,
    is_packed_atlas: bool,
    cutout_policy: MapCutoutMipPolicy,
) -> Option<PreparedGpuTexture> {
    let w0 = (tex.width as u32).max(1);
    let h0 = (tex.height as u32).max(1);
    let can_use_bc =
        supports_bc && w0 >= 16 && h0 >= 16 && w0.is_multiple_of(4) && h0.is_multiple_of(4);
    let cap_packed_atlas = is_packed_atlas && cutout_policy == MapCutoutMipPolicy::VanillaPs2;

    if can_use_bc && tex.kind == MapTexture::KIND_DXT1 && is_opaque_bc1_blocks(&tex.data) {
        let bw = (w0 as usize).div_ceil(4);
        let bh = (h0 as usize).div_ceil(4);
        let level0_len = bw * bh * 8;
        if tex.data.len() >= level0_len {
            if cap_packed_atlas
                && w0 <= MAP_CUTOUT_NATIVE_MIP_FLOOR
                && h0 <= MAP_CUTOUT_NATIVE_MIP_FLOOR
            {
                let mut level0_bc = tex.data;
                level0_bc.truncate(level0_len);
                return Some(PreparedGpuTexture {
                    width: w0,
                    height: h0,
                    format: TextureCompressionLayout::Bc1.texture_format(),
                    compression: TextureCompressionLayout::Bc1,
                    use_bilinear_1x: true,
                    mip_levels: vec![(w0, h0, level0_bc)],
                });
            }
            if let Ok(rgba0) = decode_dxt(&tex.data[..level0_len], w0 as usize, h0 as usize, 1) {
                let mut level0_bc = tex.data;
                level0_bc.truncate(level0_len);
                let chain = generate_mipmap_chain_rgba(rgba0, w0, h0);
                let mut mip_levels = Vec::with_capacity(chain.len());
                mip_levels.push((w0, h0, level0_bc));
                for (mw, mh, mip_rgba) in chain.into_iter().skip(1) {
                    if cap_packed_atlas
                        && mw < MAP_CUTOUT_NATIVE_MIP_FLOOR
                        && mh < MAP_CUTOUT_NATIVE_MIP_FLOOR
                    {
                        break;
                    }
                    if mw < 4 || mh < 4 || !mw.is_multiple_of(4) || !mh.is_multiple_of(4) {
                        break;
                    }
                    let bc_bytes = encode_dxt_rgba(&mip_rgba, mw as usize, mh as usize, 1u8);
                    mip_levels.push((mw, mh, bc_bytes));
                }
                return Some(PreparedGpuTexture {
                    width: w0,
                    height: h0,
                    format: TextureCompressionLayout::Bc1.texture_format(),
                    compression: TextureCompressionLayout::Bc1,
                    use_bilinear_1x: cap_packed_atlas,
                    mip_levels,
                });
            }
        }
    }

    if can_use_bc && (tex.kind == MapTexture::KIND_DXT4 || tex.kind == MapTexture::KIND_DXT5) {
        let bw = (w0 as usize).div_ceil(4);
        let bh = (h0 as usize).div_ceil(4);
        let level0_len = bw * bh * 16;
        if tex.data.len() >= level0_len {
            if let Ok(rgba0) = decode_dxt(&tex.data[..level0_len], w0 as usize, h0 as usize, 5) {
                let expected0 = (w0 as usize) * (h0 as usize) * 4;
                // `tex.kind != MapTexture::KIND_DXT4` only prevents the `512` cutout-atlas cap
                // (SH2:EE grimy glass stores roughness in alpha, `SH2-103`); the fallback
                // `generate_mipmap_chain_rgba(rgba0, w0, h0)` call below still runs its own
                // `px[3] < 4` Castano check in `sh2-assets/src/formats/texture/mipmap.rs:121`.
                let has_cutout = tex.kind != MapTexture::KIND_DXT4
                    && rgba0.len() >= expected0
                    && rgba0[..expected0]
                        .as_chunks::<4>()
                        .0
                        .iter()
                        .any(|px| px[3] < 4);
                let mut level0_bc = tex.data;
                level0_bc.truncate(level0_len);

                let cap_at_512 = (has_cutout && is_packed_atlas)
                    || (cutout_policy == MapCutoutMipPolicy::VanillaPs2
                        && (is_packed_atlas || has_cutout));
                if cap_at_512 {
                    let use_bilinear_1x = cutout_policy == MapCutoutMipPolicy::VanillaPs2;
                    if w0 <= MAP_CUTOUT_NATIVE_MIP_FLOOR && h0 <= MAP_CUTOUT_NATIVE_MIP_FLOOR {
                        return Some(PreparedGpuTexture {
                            width: w0,
                            height: h0,
                            format: TextureCompressionLayout::Bc3.texture_format(),
                            compression: TextureCompressionLayout::Bc3,
                            use_bilinear_1x,
                            mip_levels: vec![(w0, h0, level0_bc)],
                        });
                    }
                    let chain = generate_mipmap_chain_rgba(rgba0, w0, h0);
                    let mut mip_levels = vec![(w0, h0, level0_bc)];
                    for (mw, mh, mip_rgba) in chain.into_iter().skip(1) {
                        if mw < MAP_CUTOUT_NATIVE_MIP_FLOOR && mh < MAP_CUTOUT_NATIVE_MIP_FLOOR {
                            break;
                        }
                        if mw < 4 || mh < 4 || !mw.is_multiple_of(4) || !mh.is_multiple_of(4) {
                            break;
                        }
                        let bc_bytes = encode_dxt_rgba(&mip_rgba, mw as usize, mh as usize, 5u8);
                        mip_levels.push((mw, mh, bc_bytes));
                    }
                    return Some(PreparedGpuTexture {
                        width: w0,
                        height: h0,
                        format: TextureCompressionLayout::Bc3.texture_format(),
                        compression: TextureCompressionLayout::Bc3,
                        use_bilinear_1x,
                        mip_levels,
                    });
                }

                let chain = generate_mipmap_chain_rgba(rgba0, w0, h0);
                let mut mip_levels = Vec::with_capacity(chain.len());
                mip_levels.push((w0, h0, level0_bc));
                for (mw, mh, mip_rgba) in chain.into_iter().skip(1) {
                    if mw < 4 || mh < 4 || !mw.is_multiple_of(4) || !mh.is_multiple_of(4) {
                        break;
                    }
                    let bc_bytes = encode_dxt_rgba(&mip_rgba, mw as usize, mh as usize, 5u8);
                    mip_levels.push((mw, mh, bc_bytes));
                }
                return Some(PreparedGpuTexture {
                    width: w0,
                    height: h0,
                    format: TextureCompressionLayout::Bc3.texture_format(),
                    compression: TextureCompressionLayout::Bc3,
                    use_bilinear_1x: false,
                    mip_levels,
                });
            }
        }
    }

    let rgba = tex.into_rgba().ok()?;
    let (fb_w, fb_h, fb_rgba) = if !supports_bc {
        downsample_rgba8_to_max_dim(w0, h0, rgba, RGBA8_FALLBACK_MAX_DIM, false)
    } else {
        (w0, h0, rgba)
    };
    Some(prepare_map_texture_cpu_with_policy(
        fb_w,
        fb_h,
        fb_rgba,
        supports_bc,
        is_packed_atlas,
        cutout_policy,
    ))
}

#[cfg(test)]
#[path = "dds_fast_path_tests.rs"]
mod tests;
