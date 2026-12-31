//! Typed GPU texture compression layouts (Uncompressed, BC1/BC3/BC7, ASTC 4x4/6x6/8x8),
//! [`PreparedGpuTexture`], ASTC upload validation, and capped RGBA8 fallback downsampling (`SH2-298`).

/// Maximum width/height in texels for uncompressed `Rgba8Unorm` fallback surfaces when hardware
/// BC1/BC3/BC7 compression is unavailable (e.g. ASTC-only mobile GPUs) (`SH2-298`).
///
/// Capping decoded 2K/4K `.dds` fallbacks to `1024` px prevents 4x–8x VRAM OOM spikes on
/// unified-memory handhelds.
pub const RGBA8_FALLBACK_MAX_DIM: u32 = 1024;

/// Block-compression layout describing how CPU-prepared texture bytes map onto `wgpu` uploads
/// (`SH2-298`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TextureCompressionLayout {
    /// Uncompressed 32-bit RGBA8 pixels (`1x1` texel, `4` bytes/texel).
    Uncompressed,
    /// Desktop BC1 / DXT1 (`4x4` block, `8` bytes/block).
    Bc1,
    /// Desktop BC3 / DXT5 (`4x4` block, `16` bytes/block).
    Bc3,
    /// Desktop BC7 (`4x4` block, `16` bytes/block).
    Bc7,
    /// Mobile/ARM ASTC 4x4 LDR (`4x4` block, `16` bytes/block).
    Astc4x4,
    /// Mobile/ARM ASTC 6x6 LDR (`6x6` block, `16` bytes/block).
    Astc6x6,
    /// Mobile/ARM ASTC 8x8 LDR (`8x8` block, `16` bytes/block).
    Astc8x8,
}

impl TextureCompressionLayout {
    /// Block width in texels (`1` for uncompressed RGBA8, `4`/`6`/`8` for BC/ASTC).
    #[must_use]
    pub const fn block_width(self) -> u32 {
        match self {
            Self::Uncompressed => 1,
            Self::Bc1 | Self::Bc3 | Self::Bc7 | Self::Astc4x4 => 4,
            Self::Astc6x6 => 6,
            Self::Astc8x8 => 8,
        }
    }

    /// Block height in texels (`1` for uncompressed RGBA8, `4`/`6`/`8` for BC/ASTC).
    #[must_use]
    pub const fn block_height(self) -> u32 {
        match self {
            Self::Uncompressed => 1,
            Self::Bc1 | Self::Bc3 | Self::Bc7 | Self::Astc4x4 => 4,
            Self::Astc6x6 => 6,
            Self::Astc8x8 => 8,
        }
    }

    /// Byte size of one texel (`4`) or one compressed block (`8` for BC1, `16` for BC3/BC7/ASTC).
    #[must_use]
    pub const fn block_bytes(self) -> u32 {
        match self {
            Self::Uncompressed => 4,
            Self::Bc1 => 8,
            Self::Bc3 | Self::Bc7 | Self::Astc4x4 | Self::Astc6x6 | Self::Astc8x8 => 16,
        }
    }

    /// Matching `wgpu::TextureFormat` for GPU texture creation.
    #[must_use]
    pub const fn texture_format(self) -> wgpu::TextureFormat {
        match self {
            Self::Uncompressed => wgpu::TextureFormat::Rgba8Unorm,
            Self::Bc1 => wgpu::TextureFormat::Bc1RgbaUnorm,
            Self::Bc3 => wgpu::TextureFormat::Bc3RgbaUnorm,
            Self::Bc7 => wgpu::TextureFormat::Bc7RgbaUnorm,
            Self::Astc4x4 => wgpu::TextureFormat::Astc {
                block: wgpu::AstcBlock::B4x4,
                channel: wgpu::AstcChannel::Unorm,
            },
            Self::Astc6x6 => wgpu::TextureFormat::Astc {
                block: wgpu::AstcBlock::B6x6,
                channel: wgpu::AstcChannel::Unorm,
            },
            Self::Astc8x8 => wgpu::TextureFormat::Astc {
                block: wgpu::AstcBlock::B8x8,
                channel: wgpu::AstcChannel::Unorm,
            },
        }
    }

    /// Returns `true` for any block-compressed layout (`BC` or `ASTC`).
    #[must_use]
    pub const fn is_compressed(self) -> bool {
        !matches!(self, Self::Uncompressed)
    }

    /// Returns `true` for desktop BC (`BC1`/`BC3`/`BC7`) layouts.
    #[must_use]
    pub const fn is_bc(self) -> bool {
        matches!(self, Self::Bc1 | Self::Bc3 | Self::Bc7)
    }

    /// Returns `true` for mobile/ARM ASTC (`4x4`/`6x6`/`8x8`) layouts.
    #[must_use]
    pub const fn is_astc(self) -> bool {
        matches!(self, Self::Astc4x4 | Self::Astc6x6 | Self::Astc8x8)
    }

    /// Computes `(bytes_per_row, rows_per_image)` in block units for `wgpu::TexelCopyBufferLayout`.
    #[must_use]
    pub const fn upload_layout(self, mip_width: u32, mip_height: u32) -> (u32, u32) {
        let w = if mip_width == 0 { 1 } else { mip_width };
        let h = if mip_height == 0 { 1 } else { mip_height };
        let blocks_x = w.div_ceil(self.block_width());
        let blocks_y = h.div_ceil(self.block_height());
        (blocks_x * self.block_bytes(), blocks_y)
    }

    /// Computes the block-aligned physical `(width, height)` required by `wgpu::Queue::write_texture`
    /// `Extent3d` for a mip level of logical dimensions `(mip_width, mip_height)`.
    #[must_use]
    pub const fn upload_extent(self, mip_width: u32, mip_height: u32) -> (u32, u32) {
        let w = if mip_width == 0 { 1 } else { mip_width };
        let h = if mip_height == 0 { 1 } else { mip_height };
        let bw = self.block_width();
        let bh = self.block_height();
        (w.div_ceil(bw) * bw, h.div_ceil(bh) * bh)
    }
}

/// CPU-prepared mipmap pyramid (BC1/BC3/BC7, ASTC 4x4/6x6/8x8, or raw RGBA8) ready for fast GPU upload.
pub struct PreparedGpuTexture {
    /// Base mip width in texels (`>= 1`).
    pub width: u32,
    /// Base mip height in texels (`>= 1`).
    pub height: u32,
    /// Target `wgpu::TextureFormat` matching [`Self::compression`].
    pub format: wgpu::TextureFormat,
    /// Typed compression layout describing block dimensions, byte stride, and upload math (`SH2-298`).
    pub compression: TextureCompressionLayout,
    /// When `true`, sample with 1x bilinear/trilinear filtering (`anisotropy_clamp = 1`) instead of
    /// 16x anisotropic filtering so zero-gutter cutout `.map` atlases never bleed across sub-rects.
    pub use_bilinear_1x: bool,
    /// Pre-encoded `(mip_width, mip_height, bytes)` tuples from level `0` down to the smallest valid mip.
    pub mip_levels: Vec<(u32, u32, Vec<u8>)>,
}

impl PreparedGpuTexture {
    /// Total estimated VRAM bytes occupied across all mip levels (`BC1`/`BC3`/`RGBA8` exact sum).
    #[must_use]
    pub fn estimated_bytes(&self) -> usize {
        self.mip_levels
            .iter()
            .map(|(_, _, bytes)| bytes.len())
            .sum()
    }
}

/// Validates and packages pre-compressed ASTC (`4x4`, `6x6`, or `8x8`) mip levels into a
/// [`PreparedGpuTexture`] ready for direct `wgpu::Queue::write_texture` upload (`SH2-298`).
///
/// Returns `None` if `compression` is not an ASTC layout, `mip_levels` is empty, `width`/`height`
/// are zero or not multiples of the ASTC block dimensions (`wgpu` compressed texture requirement),
/// any mip level's dimensions do not match `((width >> level).max(1), (height >> level).max(1))`,
/// or any mip payload is shorter than `bytes_per_row * rows_per_image` in ASTC block units.
#[must_use]
pub fn prepare_astc_texture_cpu(
    width: u32,
    height: u32,
    compression: TextureCompressionLayout,
    mip_levels: Vec<(u32, u32, Vec<u8>)>,
    use_bilinear_1x: bool,
) -> Option<PreparedGpuTexture> {
    if !compression.is_astc() || mip_levels.is_empty() {
        return None;
    }
    let bw = compression.block_width();
    let bh = compression.block_height();
    if width < bw || height < bh || !width.is_multiple_of(bw) || !height.is_multiple_of(bh) {
        return None;
    }
    if mip_levels[0].0 != width || mip_levels[0].1 != height {
        return None;
    }
    for (level, (mw, mh, bytes)) in mip_levels.iter().enumerate() {
        let shift = u32::try_from(level).ok()?;
        let expected_w = width.checked_shr(shift).unwrap_or(0).max(1);
        let expected_h = height.checked_shr(shift).unwrap_or(0).max(1);
        if *mw != expected_w || *mh != expected_h {
            return None;
        }
        let (bytes_per_row, rows_per_image) = compression.upload_layout(*mw, *mh);
        let required = (bytes_per_row as usize).checked_mul(rows_per_image as usize)?;
        if bytes.len() < required {
            return None;
        }
    }
    Some(PreparedGpuTexture {
        width,
        height,
        format: compression.texture_format(),
        compression,
        use_bilinear_1x,
        mip_levels,
    })
}

/// Downsamples an RGBA8 surface via repeated 2x2 box-filter passes until
/// `max(width, height) <= max_dim` (`SH2-298`).
///
/// When `is_normal_roughness` is `true`, averages decoded tangent-space normals unweighted by
/// alpha, re-normalizes with `z >= 0.05`, and averages linear roughness with a floor of `1`.
/// Surfaces already within `max_dim` are returned untouched without reallocation.
#[must_use]
pub fn downsample_rgba8_to_max_dim(
    width: u32,
    height: u32,
    mut rgba: Vec<u8>,
    max_dim: u32,
    is_normal_roughness: bool,
) -> (u32, u32, Vec<u8>) {
    let mut w = width.max(1);
    let mut h = height.max(1);
    let cap = max_dim.max(1);
    if w <= cap && h <= cap {
        return (w, h, rgba);
    }
    let Some(expected) = (w as usize)
        .checked_mul(h as usize)
        .and_then(|px| px.checked_mul(4))
    else {
        return (w, h, rgba);
    };
    if rgba.len() < expected {
        rgba.resize(expected, 255);
    } else {
        rgba.truncate(expected);
    }
    while w > cap || h > cap {
        let nw = (w / 2).max(1);
        let nh = (h / 2).max(1);
        let Some(next_len) = (nw as usize)
            .checked_mul(nh as usize)
            .and_then(|px| px.checked_mul(4))
        else {
            break;
        };
        let mut next = vec![0u8; next_len];
        for y in 0..nh {
            let sy0 = (y * 2).min(h - 1) as usize;
            let sy1 = (y * 2 + 1).min(h - 1) as usize;
            for x in 0..nw {
                let sx0 = (x * 2).min(w - 1) as usize;
                let sx1 = (x * 2 + 1).min(w - 1) as usize;
                let coords = [(sx0, sy0), (sx1, sy0), (sx0, sy1), (sx1, sy1)];
                let dst = ((y as usize) * (nw as usize) + (x as usize)) * 4;
                if is_normal_roughness {
                    let (mut nx, mut ny, mut nz, mut r_sum) = (0.0f32, 0.0f32, 0.0f32, 0.0f32);
                    for (sx, sy) in coords {
                        let i = (sy * (w as usize) + sx) * 4;
                        nx += (rgba[i] as f32) * (1.0 / 127.5) - 1.0;
                        ny += (rgba[i + 1] as f32) * (1.0 / 127.5) - 1.0;
                        nz += ((rgba[i + 2] as f32) * (1.0 / 127.5) - 1.0).max(0.05);
                        r_sum += rgba[i + 3] as f32;
                    }
                    let len = (nx * nx + ny * ny + nz * nz).sqrt().max(1e-6);
                    next[dst] = ((nx / len * 0.5 + 0.5) * 255.0).round().clamp(0.0, 255.0) as u8;
                    next[dst + 1] =
                        ((ny / len * 0.5 + 0.5) * 255.0).round().clamp(0.0, 255.0) as u8;
                    next[dst + 2] =
                        ((nz / len * 0.5 + 0.5) * 255.0).round().clamp(0.0, 255.0) as u8;
                    next[dst + 3] = (r_sum * 0.25).round().clamp(1.0, 255.0) as u8;
                } else {
                    let (mut r, mut g, mut b, mut a) = (0u32, 0u32, 0u32, 0u32);
                    for (sx, sy) in coords {
                        let i = (sy * (w as usize) + sx) * 4;
                        r += rgba[i] as u32;
                        g += rgba[i + 1] as u32;
                        b += rgba[i + 2] as u32;
                        a += rgba[i + 3] as u32;
                    }
                    next[dst] = ((r + 2) / 4) as u8;
                    next[dst + 1] = ((g + 2) / 4) as u8;
                    next[dst + 2] = ((b + 2) / 4) as u8;
                    next[dst + 3] = ((a + 2) / 4) as u8;
                }
            }
        }
        w = nw;
        h = nh;
        rgba = next;
    }
    (w, h, rgba)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compression_layout_block_dimensions_formats_and_upload_math() {
        assert_eq!(TextureCompressionLayout::Uncompressed.block_width(), 1);
        assert_eq!(TextureCompressionLayout::Uncompressed.block_height(), 1);
        assert_eq!(TextureCompressionLayout::Uncompressed.block_bytes(), 4);
        assert_eq!(
            TextureCompressionLayout::Uncompressed.upload_layout(256, 128),
            (1024, 128)
        );
        assert!(!TextureCompressionLayout::Uncompressed.is_compressed());

        assert_eq!(TextureCompressionLayout::Bc1.block_bytes(), 8);
        assert_eq!(
            TextureCompressionLayout::Bc1.upload_layout(64, 32),
            (128, 8)
        );
        assert_eq!(
            TextureCompressionLayout::Bc3.upload_layout(64, 32),
            (256, 8)
        );
        assert_eq!(
            TextureCompressionLayout::Bc7.texture_format(),
            wgpu::TextureFormat::Bc7RgbaUnorm
        );

        // ASTC 4x4, 6x6, 8x8 exact block math including non-multiple mip dimensions.
        assert_eq!(TextureCompressionLayout::Astc4x4.block_width(), 4);
        assert_eq!(TextureCompressionLayout::Astc4x4.block_height(), 4);
        assert_eq!(TextureCompressionLayout::Astc4x4.block_bytes(), 16);
        assert_eq!(
            TextureCompressionLayout::Astc4x4.texture_format(),
            wgpu::TextureFormat::Astc {
                block: wgpu::AstcBlock::B4x4,
                channel: wgpu::AstcChannel::Unorm,
            }
        );
        assert_eq!(
            TextureCompressionLayout::Astc4x4.upload_layout(64, 64),
            (16 * 16, 16)
        );
        assert_eq!(
            TextureCompressionLayout::Astc4x4.upload_extent(2, 2),
            (4, 4)
        );

        // 16x16 in ASTC 6x6 -> ceil(16/6) = 3 blocks per axis -> 48 bytes/row, 3 rows, 18x18 extent.
        assert_eq!(TextureCompressionLayout::Astc6x6.block_width(), 6);
        assert_eq!(TextureCompressionLayout::Astc6x6.block_height(), 6);
        assert_eq!(
            TextureCompressionLayout::Astc6x6.upload_layout(16, 16),
            (3 * 16, 3)
        );
        assert_eq!(
            TextureCompressionLayout::Astc6x6.upload_extent(16, 16),
            (18, 18)
        );

        // 1024x512 in ASTC 8x8 -> 128x64 blocks -> 2048 bytes/row, 64 rows.
        assert_eq!(TextureCompressionLayout::Astc8x8.block_width(), 8);
        assert_eq!(TextureCompressionLayout::Astc8x8.block_height(), 8);
        assert_eq!(
            TextureCompressionLayout::Astc8x8.upload_layout(1024, 512),
            (128 * 16, 64)
        );
        assert_eq!(
            TextureCompressionLayout::Astc8x8.upload_extent(4, 4),
            (8, 8)
        );
    }

    #[test]
    fn prepare_astc_texture_cpu_validates_layout_and_block_sizes() {
        let (bpr0, rows0) = TextureCompressionLayout::Astc6x6.upload_layout(24, 24);
        let (bpr1, rows1) = TextureCompressionLayout::Astc6x6.upload_layout(12, 12);
        let valid = prepare_astc_texture_cpu(
            24,
            24,
            TextureCompressionLayout::Astc6x6,
            vec![
                (24, 24, vec![0x55; (bpr0 * rows0) as usize]),
                (12, 12, vec![0xAA; (bpr1 * rows1) as usize]),
            ],
            false,
        )
        .expect("valid ASTC 6x6 texture");
        assert_eq!(valid.compression, TextureCompressionLayout::Astc6x6);
        assert_eq!(
            valid.format,
            wgpu::TextureFormat::Astc {
                block: wgpu::AstcBlock::B6x6,
                channel: wgpu::AstcChannel::Unorm,
            }
        );
        assert_eq!(valid.mip_levels.len(), 2);

        // Non-ASTC layout rejected.
        assert!(prepare_astc_texture_cpu(
            16,
            16,
            TextureCompressionLayout::Bc3,
            vec![(16, 16, vec![0; 256])],
            false,
        )
        .is_none());

        // Truncated ASTC payload rejected.
        assert!(prepare_astc_texture_cpu(
            24,
            24,
            TextureCompressionLayout::Astc6x6,
            vec![(24, 24, vec![0; (bpr0 * rows0) as usize - 1])],
            false,
        )
        .is_none());

        // Zero base dimensions rejected.
        assert!(prepare_astc_texture_cpu(
            0,
            24,
            TextureCompressionLayout::Astc6x6,
            vec![(0, 24, vec![0; 64])],
            false,
        )
        .is_none());
        assert!(prepare_astc_texture_cpu(
            24,
            0,
            TextureCompressionLayout::Astc6x6,
            vec![(24, 0, vec![0; 64])],
            false,
        )
        .is_none());

        // Non-block-aligned base dimensions rejected (16x16 is not a multiple of 6x6; 12x12 not 8x8).
        let (bpr16, rows16) = TextureCompressionLayout::Astc6x6.upload_layout(16, 16);
        assert!(prepare_astc_texture_cpu(
            16,
            16,
            TextureCompressionLayout::Astc6x6,
            vec![(16, 16, vec![0; (bpr16 * rows16) as usize])],
            false,
        )
        .is_none());
        let (bpr12, rows12) = TextureCompressionLayout::Astc8x8.upload_layout(12, 12);
        assert!(prepare_astc_texture_cpu(
            12,
            12,
            TextureCompressionLayout::Astc8x8,
            vec![(12, 12, vec![0; (bpr12 * rows12) as usize])],
            false,
        )
        .is_none());

        // Mismatched mip0 dimensions rejected.
        assert!(prepare_astc_texture_cpu(
            24,
            24,
            TextureCompressionLayout::Astc6x6,
            vec![(12, 12, vec![0; (bpr1 * rows1) as usize])],
            false,
        )
        .is_none());
    }

    #[test]
    fn downsample_rgba8_to_max_dim_caps_2k_and_4k_preserving_aspect_and_color() {
        // 2048x1024 solid (100, 150, 200, 255) -> 1024x512 with identical color.
        let src = [100u8, 150, 200, 255].repeat(2048 * 1024);
        let (w, h, out) =
            downsample_rgba8_to_max_dim(2048, 1024, src, RGBA8_FALLBACK_MAX_DIM, false);
        assert_eq!((w, h), (1024, 512));
        assert_eq!(out.len(), 1024 * 512 * 4);
        assert_eq!(&out[0..4], &[100, 150, 200, 255]);

        // Already <= 1024 passes through untouched.
        let small = [10u8, 20, 30, 40].repeat(512 * 512);
        let (sw, sh, sout) =
            downsample_rgba8_to_max_dim(512, 512, small, RGBA8_FALLBACK_MAX_DIM, false);
        assert_eq!((sw, sh), (512, 512));
        assert_eq!(&sout[0..4], &[10, 20, 30, 40]);
    }
}
