//! Direct-upload and level-0 passthrough CPU preparation for pre-compressed BC1/BC3/BC7 `.dds`
//! textures and embedded `.map` DXT textures (`SH2-219`).

use sh2_assets::formats::dxt::{
    decode_dxt, encode_dxt_rgba, is_opaque_bc1_blocks, DdsBcFormat, PrecompressedDds,
};
use sh2_assets::formats::map::MapTexture;
use sh2_assets::formats::texture::generate_mipmap_chain_rgba;

use super::textures::{
    generate_normal_roughness_mipmap_chain_rgba, prepare_map_texture_cpu_owned,
    prepare_mipmapped_texture_cpu_owned, prepare_normal_roughness_texture_cpu_owned,
    PreparedGpuTexture, MAP_CUTOUT_NATIVE_MIP_FLOOR,
};

/// Prepares a pre-compressed `.dds` surface (`BC1`, `BC3`, or `BC7`) for GPU upload (`SH2-219`):
///
/// - **Tier 1 (`mip_levels.len() > 1 && supports_bc`)**: Direct passthrough of all pre-baked
///   4x4-aligned compressed mip levels (zero RGBA decode, zero CPU mipmap, zero CPU DXT encode).
/// - **Tier 2 (`mip_levels.len() == 1 && supports_bc`, BC1/BC3)**: Preserves the raw level-0 BC
///   blocks untouched (skipping ~75% of all CPU DXT encoding) and generates/encodes only mips `1..N`.
/// - **Fallback (`!supports_bc`)**: Decodes level 0 to RGBA8 and generates uncompressed mips.
#[must_use]
pub fn prepare_precompressed_dds_cpu(
    mut dds: PrecompressedDds,
    is_normal_roughness: bool,
    supports_bc: bool,
) -> Option<PreparedGpuTexture> {
    if dds.mip_levels.is_empty() {
        return None;
    }
    let w0 = dds.width.max(1);
    let h0 = dds.height.max(1);
    let can_use_bc =
        supports_bc && w0 >= 4 && h0 >= 4 && w0.is_multiple_of(4) && h0.is_multiple_of(4);

    if can_use_bc && dds.mip_levels.len() > 1 {
        let (format, block_bytes) = match dds.format {
            DdsBcFormat::Bc1 => (wgpu::TextureFormat::Bc1RgbaUnorm, 8u32),
            DdsBcFormat::Bc3 => (wgpu::TextureFormat::Bc3RgbaUnorm, 16u32),
            DdsBcFormat::Bc7 => (wgpu::TextureFormat::Bc7RgbaUnorm, 16u32),
        };
        let mip_levels: Vec<(u32, u32, Vec<u8>)> = dds
            .mip_levels
            .into_iter()
            .take_while(|(mw, mh, _)| {
                *mw >= 4 && *mh >= 4 && mw.is_multiple_of(4) && mh.is_multiple_of(4)
            })
            .collect();
        if !mip_levels.is_empty() {
            return Some(PreparedGpuTexture {
                width: w0,
                height: h0,
                format,
                block_bytes,
                is_bc: true,
                use_bilinear_1x: false,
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
            format: wgpu::TextureFormat::Bc7RgbaUnorm,
            block_bytes: 16,
            is_bc: true,
            use_bilinear_1x: false,
            mip_levels,
        });
    }

    let rgba0 = dds.decode_level0_rgba().ok()?;
    if can_use_bc && w0 >= 16 && h0 >= 16 {
        let (format, dxt_kind, block_bytes) = match dds.format {
            DdsBcFormat::Bc1 => (wgpu::TextureFormat::Bc1RgbaUnorm, 1u8, 8u32),
            DdsBcFormat::Bc3 => (wgpu::TextureFormat::Bc3RgbaUnorm, 5u8, 16u32),
            DdsBcFormat::Bc7 => unreachable!("handled above"),
        };
        if let Some((_, _, level0_bc)) = dds.mip_levels.into_iter().next() {
            let chain = if is_normal_roughness {
                generate_normal_roughness_mipmap_chain_rgba(rgba0, w0, h0)
            } else {
                generate_mipmap_chain_rgba(rgba0, w0, h0)
            };
            let mut mip_levels = Vec::with_capacity(chain.len());
            mip_levels.push((w0, h0, level0_bc));
            for (mw, mh, mip_rgba) in chain.into_iter().skip(1) {
                if mw < 4 || mh < 4 || !mw.is_multiple_of(4) || !mh.is_multiple_of(4) {
                    break;
                }
                let bc_bytes = encode_dxt_rgba(&mip_rgba, mw as usize, mh as usize, dxt_kind);
                mip_levels.push((mw, mh, bc_bytes));
            }
            return Some(PreparedGpuTexture {
                width: w0,
                height: h0,
                format,
                block_bytes,
                is_bc: true,
                use_bilinear_1x: false,
                mip_levels,
            });
        }
    }

    if is_normal_roughness {
        Some(prepare_normal_roughness_texture_cpu_owned(
            w0,
            h0,
            rgba0,
            supports_bc,
        ))
    } else {
        Some(prepare_mipmapped_texture_cpu_owned(
            w0,
            h0,
            rgba0,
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
    let w0 = (tex.width as u32).max(1);
    let h0 = (tex.height as u32).max(1);
    let can_use_bc =
        supports_bc && w0 >= 16 && h0 >= 16 && w0.is_multiple_of(4) && h0.is_multiple_of(4);

    if can_use_bc && tex.kind == MapTexture::KIND_DXT1 && is_opaque_bc1_blocks(&tex.data) {
        let bw = (w0 as usize).div_ceil(4);
        let bh = (h0 as usize).div_ceil(4);
        let level0_len = bw * bh * 8;
        if tex.data.len() >= level0_len {
            if let Ok(rgba0) = decode_dxt(&tex.data[..level0_len], w0 as usize, h0 as usize, 1) {
                let mut level0_bc = tex.data;
                level0_bc.truncate(level0_len);
                let chain = generate_mipmap_chain_rgba(rgba0, w0, h0);
                let mut mip_levels = Vec::with_capacity(chain.len());
                mip_levels.push((w0, h0, level0_bc));
                for (mw, mh, mip_rgba) in chain.into_iter().skip(1) {
                    if mw < 4 || mh < 4 || !mw.is_multiple_of(4) || !mh.is_multiple_of(4) {
                        break;
                    }
                    let bc_bytes = encode_dxt_rgba(&mip_rgba, mw as usize, mh as usize, 1u8);
                    mip_levels.push((mw, mh, bc_bytes));
                }
                return Some(PreparedGpuTexture {
                    width: w0,
                    height: h0,
                    format: wgpu::TextureFormat::Bc1RgbaUnorm,
                    block_bytes: 8,
                    is_bc: true,
                    use_bilinear_1x: false,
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
                let has_cutout = rgba0.len() >= expected0
                    && rgba0[..expected0]
                        .as_chunks::<4>()
                        .0
                        .iter()
                        .any(|px| px[3] < 4);
                let mut level0_bc = tex.data;
                level0_bc.truncate(level0_len);

                if has_cutout {
                    if w0 <= MAP_CUTOUT_NATIVE_MIP_FLOOR && h0 <= MAP_CUTOUT_NATIVE_MIP_FLOOR {
                        return Some(PreparedGpuTexture {
                            width: w0,
                            height: h0,
                            format: wgpu::TextureFormat::Bc3RgbaUnorm,
                            block_bytes: 16,
                            is_bc: true,
                            use_bilinear_1x: true,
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
                        format: wgpu::TextureFormat::Bc3RgbaUnorm,
                        block_bytes: 16,
                        is_bc: true,
                        use_bilinear_1x: true,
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
                    format: wgpu::TextureFormat::Bc3RgbaUnorm,
                    block_bytes: 16,
                    is_bc: true,
                    use_bilinear_1x: false,
                    mip_levels,
                });
            }
        }
    }

    let rgba = tex.into_rgba().ok()?;
    Some(prepare_map_texture_cpu_owned(w0, h0, rgba, supports_bc))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tier1_multi_mip_bc7_passes_through_without_cpu_decode() {
        let mip0 = vec![0xAAu8; 4 * 4 * 16];
        let mip1 = vec![0xBBu8; 2 * 2 * 16];
        let mip2 = vec![0xCCu8; 16];
        let dds = PrecompressedDds {
            width: 16,
            height: 16,
            format: DdsBcFormat::Bc7,
            mip_levels: vec![
                (16, 16, mip0.clone()),
                (8, 8, mip1.clone()),
                (4, 4, mip2.clone()),
            ],
        };
        let prepared = prepare_precompressed_dds_cpu(dds, false, true).expect("BC7 fast path");
        assert_eq!(prepared.format, wgpu::TextureFormat::Bc7RgbaUnorm);
        assert_eq!(prepared.mip_levels.len(), 3);
        assert_eq!(prepared.mip_levels[0].2, mip0);
        assert_eq!(prepared.mip_levels[1].2, mip1);
        assert_eq!(prepared.mip_levels[2].2, mip2);
    }

    #[test]
    fn tier2_single_mip_bc3_preserves_exact_level0_bytes() {
        let rgba = [128u8, 128, 255, 200].repeat(16 * 16);
        let bc3 = encode_dxt_rgba(&rgba, 16, 16, 5);
        let dds = PrecompressedDds {
            width: 16,
            height: 16,
            format: DdsBcFormat::Bc3,
            mip_levels: vec![(16, 16, bc3.clone())],
        };
        let prepared =
            prepare_precompressed_dds_cpu(dds, true, true).expect("BC3 level-0 passthrough");
        assert_eq!(prepared.format, wgpu::TextureFormat::Bc3RgbaUnorm);
        assert_eq!(prepared.mip_levels.len(), 3); // 16x16, 8x8, 4x4
        assert_eq!(
            prepared.mip_levels[0].2, bc3,
            "Level 0 BC3 bytes must pass through untouched without CPU re-encoding"
        );
    }

    #[test]
    fn empty_mip_levels_returns_none_without_panicking() {
        let dds = PrecompressedDds {
            width: 16,
            height: 16,
            format: DdsBcFormat::Bc7,
            mip_levels: Vec::new(),
        };
        assert!(prepare_precompressed_dds_cpu(dds, false, true).is_none());
    }

    #[test]
    fn precompressed_dds_falls_back_to_rgba_when_bc_unsupported() {
        let rgba = [200u8, 100, 50, 255].repeat(16 * 16);
        let bc1 = encode_dxt_rgba(&rgba, 16, 16, 1);
        let dds = PrecompressedDds {
            width: 16,
            height: 16,
            format: DdsBcFormat::Bc1,
            mip_levels: vec![(16, 16, bc1)],
        };
        let prepared = prepare_precompressed_dds_cpu(dds, false, false)
            .expect("RGBA fallback when !supports_bc");
        assert_eq!(prepared.format, wgpu::TextureFormat::Rgba8Unorm);
        assert!(!prepared.is_bc);
    }

    #[test]
    fn map_texture_cutout_preserves_bilinear_1x_and_native_single_mip() {
        let mut rgba = [120u8, 180, 90, 255].repeat(16 * 16);
        rgba[3] = 0; // cutout transparent pixel
        let bc3 = encode_dxt_rgba(&rgba, 16, 16, 5);
        let map_tex = MapTexture {
            id: 4656,
            width: 16,
            height: 16,
            kind: MapTexture::KIND_DXT5,
            data: bc3.clone(),
        };
        let prepared = prepare_map_texture_from_map_tex(map_tex, true).expect("BC3 native cutout");
        assert!(prepared.use_bilinear_1x);
        assert_eq!(prepared.mip_levels.len(), 1);
        assert_eq!(prepared.mip_levels[0].2, bc3);
    }
}
