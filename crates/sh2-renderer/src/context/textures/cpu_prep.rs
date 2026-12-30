use sh2_assets::formats::texture::generate_mipmap_chain_rgba;

use super::layout::{PreparedGpuTexture, TextureCompressionLayout};

/// Native PS2/PC `.map` cutout atlas resolution ceiling (`512x512`).
///
/// 4K AI Master cutout atlases (`2048x2048`, e.g. `4660.dds` power lines and `4656.dds` pine
/// boughs) are exact 4x upscales of native `512x512` atlases: downsampling down to `512x512`
/// (`2048 -> 1024 -> 512`) never crosses a native zero-gutter sub-rect boundary while preventing
/// 4x minification aliasing from dropping thin 4-texel features such as `ob01` power lines.
pub(crate) const MAP_CUTOUT_NATIVE_MIP_FLOOR: u32 = 512;

/// Mipmap generation policy for `.map` alpha-cutout textures (`SH2-470`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum MapCutoutMipPolicy {
    /// Strict 1:1 PS2/PC behavior (`SLUS_202.28` `shGs_InitDefaultRegsEnv` `0x001909e0` `TEX1_1 = 0x60`
    /// -> `MXL = 0`; `sh2pc.exe` `FUN_00457200` `0x00457200` dispatching `FUN_004590c0` `0x004590c0`
    /// `CreateTexture` `+0x50`, `FUN_0045aaa0` `0x0045aaa0` `CreateVolumeTexture` `+0x54`, and
    /// `FUN_0045abb0` `0x0045abb0` `CreateCubeTexture` `+0x58` with `Levels = 1`): native cutouts stay
    /// 1 mip, 4K packed atlases cap at `512`, and all use 1x bilinear filtering.
    #[default]
    VanillaPs2,
    /// `native-upgrade` Enhanced mode (`SH2-470`, `SH2-486`):
    /// - **Wrapping cutouts** (`has_cutout && !is_packed_atlas`): full Castano coverage-preserving
    ///   mip chain down to `4x4` with 16x anisotropic filtering (`use_bilinear_1x = false`).
    /// - **Opaque packed atlases** (`!has_cutout && is_packed_atlas`): full **albedo-only** mip
    ///   chain with 16x anisotropic filtering (`use_bilinear_1x = false`), while 4K PBR normal
    ///   maps remain strictly suppressed (`prepare_4k_map_normal_cpu`, `SH2-361`).
    /// - **Cutout packed atlases** (`has_cutout && is_packed_atlas`, e.g. `ca11` `tid=4656` pine
    ///   boughs, `ob01` `tid=4660` power lines): keep the `MAP_CUTOUT_NATIVE_MIP_FLOOR` (`512`)
    ///   mip cap to prevent zero-gutter foliage cross-tile seam bleed, while enabling 16x
    ///   anisotropic filtering (`use_bilinear_1x = false`).
    /// - Strict [`Self::VanillaPs2`] remains 100% untouched (`Levels = 1` / `512` cap, 1x bilinear).
    ///
    /// Note on alpha thresholds: `generate_mipmap_chain_rgba` preserves coverage at
    /// `ALPHA_CUTOUT_MIP_REF_THRESHOLD = 128` (`0.50`, `SH2-92`), whereas `fs_opaque` tests
    /// `AREF = 0` (`< 0.5/255.0`) and `fs_opaque_a2c` sharpens around `0.10`; when `mip0_coverage == 0.0`
    /// (all-transparent), Castano scaling is skipped cleanly. Uncompressed (`!supports_bc`)
    /// wrapping cutouts stop at `4x4` (always retaining level 0 even if `< 4px` on an axis) so
    /// fine grates do not collapse into a single solid `1x1` texel, unlike opaque
    /// `prepare_mipmapped_texture_cpu_owned` which continues to `1x1`.
    EnhancedCoveragePreserving,
}

impl MapCutoutMipPolicy {
    /// Selects [`Self::EnhancedCoveragePreserving`] when 4K AI Master albedo overrides are active,
    /// otherwise strict [`Self::VanillaPs2`].
    #[must_use]
    pub const fn for_4k_albedo(uses_4k_albedo: bool) -> Self {
        if uses_4k_albedo {
            Self::EnhancedCoveragePreserving
        } else {
            Self::VanillaPs2
        }
    }
}

/// Runs pure CPU preparation for a `.map` world texture with 1:1 PS2/PC mipmap parity (`SH2-161`):
///
/// - **Native cutout `.map` textures** (`<= 512x512` containing transparent texels `alpha < 4`,
///   such as packed zero-gutter foliage/sign atlases like `ob.map` `tid=4656`, `ob01.map`
///   `tid=4650`/`4660`): uploaded with **1 mip level (level 0 only)**, matching `SLUS_202.28`
///   `shGs_InitDefaultRegsEnv` (`0x001909e0`, `TEX1_1 (0x14) = 0x60` -> `MXL = 0`) and `sh2pc.exe`
///   `FUN_00457200` (`0x00457200`) / `FUN_004590c0` (`0x004590c0`, `CreateTexture` `+0x50`) where
///   `.map` texture header byte `+0x15` (`mip_flag == 0`) passes `Levels = 1` (likewise
///   `FUN_0045aaa0` `0x0045aaa0` `CreateVolumeTexture` `+0x54` and `FUN_0045abb0` `0x0045abb0`
///   `CreateCubeTexture` `+0x58`).
/// - **4K AI Master cutout `.map` textures** (`> 512x512`): capped mipmap chain down to
///   `MAP_CUTOUT_NATIVE_MIP_FLOOR` (`512x512`, e.g. `2048 -> 1024 -> 512`) with 1x bilinear
///   sampling (`use_bilinear_1x = true`), preserving zero-gutter sub-rect isolation while preventing
///   thin features like `ob01.map` `tid=4660` power lines from aliasing out between texel rows.
/// - **Opaque `.map` textures** (no cutout alpha): full mipmap pyramid + 16x anisotropic filtering.
#[must_use]
pub fn prepare_map_texture_cpu(
    width: u32,
    height: u32,
    rgba: &[u8],
    supports_bc: bool,
) -> PreparedGpuTexture {
    prepare_map_texture_cpu_owned(width, height, rgba.to_vec(), supports_bc)
}

/// Owned-buffer counterpart of [`prepare_map_texture_cpu`] that moves `rgba` directly into
/// level-0 mipmap generation without cloning a 16 MB 4K surface (`SH2-181`).
#[must_use]
pub fn prepare_map_texture_cpu_owned(
    width: u32,
    height: u32,
    rgba: Vec<u8>,
    supports_bc: bool,
) -> PreparedGpuTexture {
    prepare_map_texture_cpu_with_atlas_mode(width, height, rgba, supports_bc, false)
}

/// Runs pure CPU preparation for a `.map` world texture, capping mipmaps at
/// `MAP_CUTOUT_NATIVE_MIP_FLOOR` (`512`) and using 1x bilinear filtering (`use_bilinear_1x = true`)
/// whenever the texture has cutout alpha OR is a non-wrapping packed `.map` atlas
/// (`is_packed_atlas == true`, i.e. `!wrap_u && !wrap_v`), matching `SLUS_202.28`
/// `shGs_InitDefaultRegsEnv` (`0x001909e0`, `MXL = 0`) and `sh2pc.exe` `FUN_00457200` /
/// `FUN_004590c0` / `FUN_0045aaa0` (`Levels = 1` when `mip_flag == 0`) (`SH2-161`, `SH2-257`).
#[must_use]
pub fn prepare_map_texture_cpu_with_atlas_mode(
    width: u32,
    height: u32,
    rgba: Vec<u8>,
    supports_bc: bool,
    is_packed_atlas: bool,
) -> PreparedGpuTexture {
    prepare_map_texture_cpu_with_policy(
        width,
        height,
        rgba,
        supports_bc,
        is_packed_atlas,
        MapCutoutMipPolicy::VanillaPs2,
    )
}

/// Runs pure CPU preparation for a `.map` world texture with explicit [`MapCutoutMipPolicy`]
/// separating wrapping cutouts (`has_cutout && !is_packed_atlas`) from packed zero-gutter atlases
/// (`is_packed_atlas == true`, i.e. `!wrap_u && !wrap_v`) (`SH2-161`, `SH2-257`, `SH2-470`).
#[must_use]
pub fn prepare_map_texture_cpu_with_policy(
    width: u32,
    height: u32,
    mut rgba: Vec<u8>,
    supports_bc: bool,
    is_packed_atlas: bool,
    cutout_policy: MapCutoutMipPolicy,
) -> PreparedGpuTexture {
    let w0 = width.max(1);
    let h0 = height.max(1);
    let expected0 = (w0 as usize) * (h0 as usize) * 4;
    let has_cutout = rgba.len() >= expected0
        && rgba[..expected0]
            .as_chunks::<4>()
            .0
            .iter()
            .any(|px| px[3] < 4);
    let has_alpha = has_cutout
        || (rgba.len() >= expected0
            && rgba[..expected0]
                .as_chunks::<4>()
                .0
                .iter()
                .any(|px| px[3] < 255));

    let enhanced_mode = cutout_policy == MapCutoutMipPolicy::EnhancedCoveragePreserving;
    if !has_cutout && (!is_packed_atlas || enhanced_mode) {
        return prepare_mipmapped_texture_cpu_owned(width, height, rgba, supports_bc);
    }

    let enhanced_wrapping_cutout = has_cutout && !is_packed_atlas && enhanced_mode;
    let use_bilinear_1x = !enhanced_mode;

    rgba.truncate(expected0);
    let raw_mips: Vec<(u32, u32, Vec<u8>)> = if enhanced_wrapping_cutout {
        // Always retain level 0 (`i == 0`) so `< 4x4` or thin rectangular cutouts never yield an
        // empty `mip_levels` vec (`mip_level_count == 0` panics in `wgpu::Device::create_texture`).
        generate_mipmap_chain_rgba(rgba, w0, h0)
            .into_iter()
            .enumerate()
            .take_while(|&(i, (mw, mh, _))| i == 0 || (mw >= 4 && mh >= 4))
            .map(|(_, level)| level)
            .collect()
    } else if w0 > MAP_CUTOUT_NATIVE_MIP_FLOOR || h0 > MAP_CUTOUT_NATIVE_MIP_FLOOR {
        generate_mipmap_chain_rgba(rgba, w0, h0)
            .into_iter()
            .take_while(|&(mw, mh, _)| {
                mw >= MAP_CUTOUT_NATIVE_MIP_FLOOR || mh >= MAP_CUTOUT_NATIVE_MIP_FLOOR
            })
            .collect()
    } else {
        vec![(w0, h0, rgba)]
    };

    let can_use_bc =
        supports_bc && w0 >= 16 && h0 >= 16 && w0.is_multiple_of(4) && h0.is_multiple_of(4);
    if can_use_bc {
        let (compression, dxt_kind) = if has_alpha {
            (TextureCompressionLayout::Bc3, 5u8)
        } else {
            (TextureCompressionLayout::Bc1, 1u8)
        };
        let mip_levels = raw_mips
            .into_iter()
            .take_while(|&(mw, mh, _)| {
                mw >= 4 && mh >= 4 && mw.is_multiple_of(4) && mh.is_multiple_of(4)
            })
            .map(|(mw, mh, mip_rgba)| {
                let bc_bytes = sh2_assets::formats::dxt::encode_dxt_rgba(
                    &mip_rgba,
                    mw as usize,
                    mh as usize,
                    dxt_kind,
                );
                (mw, mh, bc_bytes)
            })
            .collect();
        return PreparedGpuTexture {
            width: w0,
            height: h0,
            format: compression.texture_format(),
            compression,
            use_bilinear_1x,
            mip_levels,
        };
    }

    PreparedGpuTexture {
        width: w0,
        height: h0,
        format: TextureCompressionLayout::Uncompressed.texture_format(),
        compression: TextureCompressionLayout::Uncompressed,
        use_bilinear_1x,
        mip_levels: raw_mips,
    }
}

/// Runs pure CPU mipmap pyramid generation and optional BC1/BC3 (`DXT1`/`DXT5`) block compression
/// so callers can parallelize texture preparation across CPU cores before uploading to `wgpu`.
#[must_use]
pub fn prepare_mipmapped_texture_cpu(
    width: u32,
    height: u32,
    rgba: &[u8],
    supports_bc: bool,
) -> PreparedGpuTexture {
    prepare_mipmapped_texture_cpu_owned(width, height, rgba.to_vec(), supports_bc)
}

/// Owned-buffer counterpart of [`prepare_mipmapped_texture_cpu`] that avoids cloning `rgba` into
/// mip level 0 (`SH2-181`).
#[must_use]
pub fn prepare_mipmapped_texture_cpu_owned(
    width: u32,
    height: u32,
    rgba: Vec<u8>,
    supports_bc: bool,
) -> PreparedGpuTexture {
    let w0 = width.max(1);
    let h0 = height.max(1);
    let has_alpha = rgba.as_chunks::<4>().0.iter().any(|px| px[3] < 255);
    let mips = generate_mipmap_chain_rgba(rgba, w0, h0);

    let can_use_bc =
        supports_bc && w0 >= 16 && h0 >= 16 && w0.is_multiple_of(4) && h0.is_multiple_of(4);
    if can_use_bc {
        let valid_bc_mips: Vec<&(u32, u32, Vec<u8>)> = mips
            .iter()
            .take_while(|(mw, mh, _)| {
                *mw >= 4 && *mh >= 4 && mw.is_multiple_of(4) && mh.is_multiple_of(4)
            })
            .collect();

        if !valid_bc_mips.is_empty() {
            let (compression, dxt_kind) = if has_alpha {
                (TextureCompressionLayout::Bc3, 5u8)
            } else {
                (TextureCompressionLayout::Bc1, 1u8)
            };
            let mip_levels = valid_bc_mips
                .into_iter()
                .map(|(mip_w, mip_h, mip_rgba)| {
                    let bc_bytes = sh2_assets::formats::dxt::encode_dxt_rgba(
                        mip_rgba,
                        *mip_w as usize,
                        *mip_h as usize,
                        dxt_kind,
                    );
                    (*mip_w, *mip_h, bc_bytes)
                })
                .collect();
            return PreparedGpuTexture {
                width: w0,
                height: h0,
                format: compression.texture_format(),
                compression,
                use_bilinear_1x: false,
                mip_levels,
            };
        }
    }

    PreparedGpuTexture {
        width: w0,
        height: h0,
        format: TextureCompressionLayout::Uncompressed.texture_format(),
        compression: TextureCompressionLayout::Uncompressed,
        use_bilinear_1x: false,
        mip_levels: mips,
    }
}

/// Generates a tangent-space normal (RGB) + linear roughness (Alpha) mipmap chain without
/// alpha-weighted RGB downsampling or Castano cutout coverage scaling.
///
/// Each 2x2 downsample step averages decoded tangent-space vectors `(rgb / 127.5 - 1.0)`
/// unweighted by alpha, re-normalizes to unit length with `z >= 0.05`, and averages roughness
/// linearly with a floor of `1` so BC3 block encoding never treats `alpha == 0` as a cutout gutter.
#[must_use]
pub fn generate_normal_roughness_mipmap_chain_rgba(
    mut level0_rgba: Vec<u8>,
    width: u32,
    height: u32,
) -> Vec<(u32, u32, Vec<u8>)> {
    let w0 = width.max(1);
    let h0 = height.max(1);
    let expected0 = (w0 as usize) * (h0 as usize) * 4;
    if level0_rgba.len() < expected0 {
        level0_rgba.resize(expected0, 255);
    } else {
        level0_rgba.truncate(expected0);
    }
    // Clamp roughness alpha >= 1 so BC3 encoder (`dxt.rs`) never discards RGB at `alpha == 0`.
    for px in level0_rgba.as_chunks_mut::<4>().0 {
        if px[3] == 0 {
            px[3] = 1;
        }
    }

    let mut chain = vec![(w0, h0, level0_rgba)];
    loop {
        let (pw, ph, prev) = chain.last().expect("chain non-empty");
        let (pw, ph) = (*pw, *ph);
        if pw == 1 && ph == 1 {
            break;
        }
        let nw = (pw / 2).max(1);
        let nh = (ph / 2).max(1);
        let mut next = vec![0u8; (nw as usize) * (nh as usize) * 4];
        for y in 0..nh {
            let sy0 = (y * 2).min(ph - 1) as usize;
            let sy1 = (y * 2 + 1).min(ph - 1) as usize;
            for x in 0..nw {
                let sx0 = (x * 2).min(pw - 1) as usize;
                let sx1 = (x * 2 + 1).min(pw - 1) as usize;
                let coords = [(sx0, sy0), (sx1, sy0), (sx0, sy1), (sx1, sy1)];
                let mut nx = 0.0f32;
                let mut ny = 0.0f32;
                let mut nz = 0.0f32;
                let mut r_sum = 0.0f32;
                for (sx, sy) in coords {
                    let i = (sy * (pw as usize) + sx) * 4;
                    nx += (prev[i] as f32) * (1.0 / 127.5) - 1.0;
                    ny += (prev[i + 1] as f32) * (1.0 / 127.5) - 1.0;
                    nz += ((prev[i + 2] as f32) * (1.0 / 127.5) - 1.0).max(0.05);
                    r_sum += prev[i + 3] as f32;
                }
                let len = (nx * nx + ny * ny + nz * nz).sqrt().max(1e-6);
                let dst = ((y as usize) * (nw as usize) + (x as usize)) * 4;
                next[dst] = ((nx / len * 0.5 + 0.5) * 255.0).round().clamp(0.0, 255.0) as u8;
                next[dst + 1] = ((ny / len * 0.5 + 0.5) * 255.0).round().clamp(0.0, 255.0) as u8;
                next[dst + 2] = ((nz / len * 0.5 + 0.5) * 255.0).round().clamp(0.0, 255.0) as u8;
                next[dst + 3] = (r_sum * 0.25).round().clamp(1.0, 255.0) as u8;
            }
        }
        chain.push((nw, nh, next));
    }
    chain
}

/// Runs pure CPU preparation (normal-renormalized mipmap pyramid + BC3 encoding when supported)
/// for a tangent-space normal (RGB) + linear roughness (Alpha) map.
#[must_use]
pub fn prepare_normal_roughness_texture_cpu(
    width: u32,
    height: u32,
    rgba: &[u8],
    supports_bc: bool,
) -> PreparedGpuTexture {
    prepare_normal_roughness_texture_cpu_owned(width, height, rgba.to_vec(), supports_bc)
}

/// Owned-buffer counterpart of [`prepare_normal_roughness_texture_cpu`].
#[must_use]
pub fn prepare_normal_roughness_texture_cpu_owned(
    width: u32,
    height: u32,
    rgba: Vec<u8>,
    supports_bc: bool,
) -> PreparedGpuTexture {
    prepare_normal_roughness_texture_cpu_with_atlas_mode(width, height, rgba, supports_bc, false)
}

/// Owned-buffer normal+roughness CPU preparation that caps mipmaps at
/// `MAP_CUTOUT_NATIVE_MIP_FLOOR` (`512`) and enables 1x bilinear sampling when `is_packed_atlas`
/// is `true` so zero-gutter `.map` atlases never bleed tangent-space normals across sub-tile seams
/// (`SH2-257`).
#[must_use]
pub fn prepare_normal_roughness_texture_cpu_with_atlas_mode(
    width: u32,
    height: u32,
    mut rgba: Vec<u8>,
    supports_bc: bool,
    is_packed_atlas: bool,
) -> PreparedGpuTexture {
    let w0 = width.max(1);
    let h0 = height.max(1);
    let expected0 = (w0 as usize) * (h0 as usize) * 4;
    let mips = if is_packed_atlas {
        if w0 > MAP_CUTOUT_NATIVE_MIP_FLOOR || h0 > MAP_CUTOUT_NATIVE_MIP_FLOOR {
            generate_normal_roughness_mipmap_chain_rgba(rgba, w0, h0)
                .into_iter()
                .take_while(|&(mw, mh, _)| {
                    mw >= MAP_CUTOUT_NATIVE_MIP_FLOOR || mh >= MAP_CUTOUT_NATIVE_MIP_FLOOR
                })
                .collect()
        } else {
            if rgba.len() < expected0 {
                rgba.resize(expected0, 255);
            } else {
                rgba.truncate(expected0);
            }
            for px in rgba.as_chunks_mut::<4>().0 {
                if px[3] == 0 {
                    px[3] = 1;
                }
            }
            vec![(w0, h0, rgba)]
        }
    } else {
        generate_normal_roughness_mipmap_chain_rgba(rgba, w0, h0)
    };

    let can_use_bc =
        supports_bc && w0 >= 16 && h0 >= 16 && w0.is_multiple_of(4) && h0.is_multiple_of(4);
    if can_use_bc {
        let valid_bc_mips: Vec<&(u32, u32, Vec<u8>)> = mips
            .iter()
            .take_while(|(mw, mh, _)| {
                *mw >= 4 && *mh >= 4 && mw.is_multiple_of(4) && mh.is_multiple_of(4)
            })
            .collect();
        if !valid_bc_mips.is_empty() {
            let mip_levels = valid_bc_mips
                .into_iter()
                .map(|(mip_w, mip_h, mip_rgba)| {
                    let bc_bytes = sh2_assets::formats::dxt::encode_dxt_rgba(
                        mip_rgba,
                        *mip_w as usize,
                        *mip_h as usize,
                        5u8,
                    );
                    (*mip_w, *mip_h, bc_bytes)
                })
                .collect();
            return PreparedGpuTexture {
                width: w0,
                height: h0,
                format: TextureCompressionLayout::Bc3.texture_format(),
                compression: TextureCompressionLayout::Bc3,
                use_bilinear_1x: is_packed_atlas,
                mip_levels,
            };
        }
    }

    PreparedGpuTexture {
        width: w0,
        height: h0,
        format: TextureCompressionLayout::Uncompressed.texture_format(),
        compression: TextureCompressionLayout::Uncompressed,
        use_bilinear_1x: is_packed_atlas,
        mip_levels: mips,
    }
}

#[cfg(test)]
#[path = "cpu_prep_tests.rs"]
mod tests;
