//! DDS and DXT (Block Compression BC1, BC2, BC3) software decoders.
//!
//! # Format Architecture & Compression Algorithms
//! DirectDraw Surface (`.dds`) and embedded `.map` / `.mdl` textures utilize fixed 4x4 pixel block compression:
//!
//! ### BC1 (DXT1) - 8 bytes per 4x4 block
//! - `color0` (16-bit RGB565) and `color1` (16-bit RGB565).
//! - 4-color palette generated:
//!   - If $c_0 > c_1$: 4 opaque colors ($c_0$, $c_1$, $\frac{2}{3} c_0 + \frac{1}{3} c_1$, $\frac{1}{3} c_0 + \frac{2}{3} c_1$).
//!   - If $c_0 \le c_1$: 3 opaque colors plus 1 transparent black pixel.
//! - 32-bit index table: 2 bits per pixel choosing from the 4 palette colors.
//!
//! ### BC2 (DXT3) - 16 bytes per 4x4 block
//! - 8 bytes explicit 4-bit alpha values per pixel (16 pixels $\times$ 4 bits = 64 bits).
//! - 8 bytes color block (identical to BC1 in 4-color mode).
//!
//! ### BC3 (DXT5) - 16 bytes per 4x4 block
//! - 8 bytes interpolated alpha:
//!   - 2 reference bytes $\alpha_0$, $\alpha_1$.
//!   - If $\alpha_0 > \alpha_1$: 6 interpolated alpha levels (8-level ramp).
//!   - If $\alpha_0 \le \alpha_1$: 4 interpolated alpha levels + 0 and 255 extremes.
//!   - 48-bit index table (3 bits per pixel).
//! - 8 bytes color block (identical to BC1 in 4-color mode).

use crate::error::AssetError;

/// Decodes raw DXT compressed pixel blocks into 32-bit RGBA8 pixels.
///
/// # Arguments
/// - `data`: Compressed block byte stream.
/// - `width`: Target width in pixels.
/// - `height`: Target height in pixels.
/// - `kind`: Compression kind:
///   - `1`: DXT1 / BC1 (8 bytes per 4x4 block)
///   - `3`: DXT3 / BC2 (16 bytes per 4x4 block, explicit 4-bit alpha)
///   - `5`: DXT5 / BC3 (16 bytes per 4x4 block, interpolated 8-step alpha)
///
/// # Returns
/// Uncompressed vector of length `width * height * 4` in RGBA byte order.
pub fn decode_dxt(
    data: &[u8],
    width: usize,
    height: usize,
    kind: u8,
) -> Result<Vec<u8>, AssetError> {
    if width == 0 || height == 0 {
        return Ok(Vec::new());
    }

    let bw = width.div_ceil(4);
    let bh = height.div_ceil(4);
    let block_size = if kind == 1 { 8 } else { 16 };
    let required_len = bw * bh * block_size;

    if data.len() < required_len {
        return Err(AssetError::BufferUnderflow {
            required: required_len,
            available: data.len(),
        });
    }

    let mut rgba = vec![0u8; width * height * 4];

    for by in 0..bh {
        for bx in 0..bw {
            let block_idx = (by * bw + bx) * block_size;
            let block = &data[block_idx..block_idx + block_size];

            let mut block_pixels = [[0u8; 4]; 16];

            if kind == 1 {
                // BC1 / DXT1: 8 bytes (uses c0 <= c1 3-color + transparent black mode)
                decode_bc1_block(block, &mut block_pixels, true);
            } else if kind == 3 {
                // BC2 / DXT3: 8 bytes alpha, 8 bytes color (always 4-color interpolation)
                decode_bc1_block(&block[8..16], &mut block_pixels, false);
                // 4 bits per pixel alpha (scaled by 17: 0..15 -> 0..255)
                for i in 0..8 {
                    let a_byte = block[i];
                    let a0 = (a_byte & 0x0F) * 17;
                    let a1 = ((a_byte >> 4) & 0x0F) * 17;
                    block_pixels[i * 2][3] = a0;
                    block_pixels[i * 2 + 1][3] = a1;
                }
            } else if kind == 5 {
                // BC3 / DXT5: 8 bytes alpha, 8 bytes color (always 4-color interpolation)
                decode_bc1_block(&block[8..16], &mut block_pixels, false);
                decode_bc3_alpha(block, &mut block_pixels);
            } else {
                return Err(AssetError::UnsupportedFormat(format!(
                    "Unsupported DXT kind: {kind}"
                )));
            }

            // Scatter 4x4 block into target row-major RGBA buffer
            for py in 0..4 {
                let y = by * 4 + py;
                if y >= height {
                    continue;
                }
                for px in 0..4 {
                    let x = bx * 4 + px;
                    if x >= width {
                        continue;
                    }
                    let src_px = block_pixels[py * 4 + px];
                    let dst_idx = (y * width + x) * 4;
                    rgba[dst_idx..dst_idx + 4].copy_from_slice(&src_px);
                }
            }
        }
    }

    // Dilate RGB colors from non-transparent pixels into adjacent alpha == 0 cutout pixels
    // so bilinear texture filtering and 2x upscaling do not bleed black (0, 0, 0, 0) fringes
    // onto hair strand tips and cutout alpha boundaries.
    bleed_transparent_cutout_rgb(&mut rgba, width, height);

    Ok(rgba)
}

/// Propagates RGB values from visible (`alpha > 0`) pixels into neighboring transparent cutout
/// (`alpha == 0` with `RGB == (0, 0, 0)`) pixels while keeping their alpha channel at `0`.
///
/// Many PS2/PC Silent Hill 2 DXT textures store `(0, 0, 0, 0)` in masked cutout regions
/// (such as Maria's dyed pink hair tips and strand cards). Without RGB dilation, hardware
/// `FilterMode::Linear` sampling and bilinear upscaling interpolate between hair color and
/// `(0, 0, 0)`, creating dark/black outlines around cutout hair strands.
///
/// Uses double-buffering (`std::mem::swap`) with sparse frontier synchronization so large 4K
/// cutout textures avoid 4 full-buffer `copy_from_slice` passes (`SH2-181`).
fn bleed_transparent_cutout_rgb(rgba: &mut Vec<u8>, width: usize, height: usize) {
    if width == 0 || height == 0 || rgba.len() < width * height * 4 {
        return;
    }

    // Quick check: only run if the texture actually contains both alpha == 0 and alpha > 0 pixels
    let total_px = width * height;
    let mut has_zero_alpha = false;
    let mut has_nonzero_alpha = false;
    for i in 0..total_px {
        if rgba[i * 4 + 3] == 0 {
            has_zero_alpha = true;
        } else {
            has_nonzero_alpha = true;
        }
        if has_zero_alpha && has_nonzero_alpha {
            break;
        }
    }
    if !has_zero_alpha || !has_nonzero_alpha {
        return;
    }

    // Perform 4 passes of 8-connected RGB dilation into alpha == 0 pixels
    let mut filled = vec![false; total_px];
    for (i, slot) in filled.iter_mut().enumerate() {
        *slot = rgba[i * 4 + 3] > 0;
    }

    let mut next_rgba = rgba.clone();
    let mut next_filled = filled.clone();
    let mut newly_filled: Vec<usize> = Vec::new();

    for pass in 0..4 {
        newly_filled.clear();
        for y in 0..height {
            let y_min = y.saturating_sub(1);
            let y_max = (y + 1).min(height - 1);
            for x in 0..width {
                let idx = y * width + x;
                if filled[idx] {
                    continue;
                }

                let x_min = x.saturating_sub(1);
                let x_max = (x + 1).min(width - 1);

                let mut sum_r = 0u32;
                let mut sum_g = 0u32;
                let mut sum_b = 0u32;
                let mut count = 0u32;

                for ny in y_min..=y_max {
                    for nx in x_min..=x_max {
                        let n_idx = ny * width + nx;
                        if filled[n_idx] {
                            let n_ofs = n_idx * 4;
                            sum_r += rgba[n_ofs] as u32;
                            sum_g += rgba[n_ofs + 1] as u32;
                            sum_b += rgba[n_ofs + 2] as u32;
                            count += 1;
                        }
                    }
                }

                if let (Some(r), Some(g), Some(b)) = (
                    sum_r.checked_div(count),
                    sum_g.checked_div(count),
                    sum_b.checked_div(count),
                ) {
                    let ofs = idx * 4;
                    next_rgba[ofs] = r as u8;
                    next_rgba[ofs + 1] = g as u8;
                    next_rgba[ofs + 2] = b as u8;
                    // Keep alpha == 0 so cutout discard still treats this texel as transparent
                    next_filled[idx] = true;
                    newly_filled.push(idx);
                }
            }
        }
        if newly_filled.is_empty() {
            break;
        }
        std::mem::swap(rgba, &mut next_rgba);
        std::mem::swap(&mut filled, &mut next_filled);
        if pass < 3 {
            for &idx in &newly_filled {
                let ofs = idx * 4;
                next_rgba[ofs..ofs + 4].copy_from_slice(&rgba[ofs..ofs + 4]);
                next_filled[idx] = true;
            }
        }
    }
}

/// Converts a 16-bit RGB565 word into 24-bit RGB8 components.
fn rgb565_to_rgb8(c: u16) -> [u8; 3] {
    let r = (((c >> 11) & 31) * 255 + 15) / 31;
    let g = (((c >> 5) & 63) * 255 + 31) / 63;
    let b = ((c & 31) * 255 + 15) / 31;
    [r as u8, g as u8, b as u8]
}

/// Decodes an 8-byte BC1 color block into sixteen RGBA pixels.
///
/// When `allow_punchthrough` is `true` (BC1 / DXT1), blocks with `c0 <= c1` use the 3-color
/// palette with transparent black at index 3. When `false` (BC2 / DXT3 and BC3 / DXT5), all
/// blocks use the 4-color interpolated palette because alpha is encoded in the preceding 8 bytes.
fn decode_bc1_block(block: &[u8], out: &mut [[u8; 4]; 16], allow_punchthrough: bool) {
    let c0 = u16::from_le_bytes([block[0], block[1]]);
    let c1 = u16::from_le_bytes([block[2], block[3]]);
    let p0 = rgb565_to_rgb8(c0);
    let p1 = rgb565_to_rgb8(c1);

    let mut pal = [[0u8; 4]; 4];
    pal[0] = [p0[0], p0[1], p0[2], 255];
    pal[1] = [p1[0], p1[1], p1[2], 255];

    if c0 > c1 || !allow_punchthrough {
        // 4-color opaque palette
        pal[2] = [
            ((2 * p0[0] as u32 + p1[0] as u32) / 3) as u8,
            ((2 * p0[1] as u32 + p1[1] as u32) / 3) as u8,
            ((2 * p0[2] as u32 + p1[2] as u32) / 3) as u8,
            255,
        ];
        pal[3] = [
            ((p0[0] as u32 + 2 * p1[0] as u32) / 3) as u8,
            ((p0[1] as u32 + 2 * p1[1] as u32) / 3) as u8,
            ((p0[2] as u32 + 2 * p1[2] as u32) / 3) as u8,
            255,
        ];
    } else {
        // 3-color palette + 1 transparent pixel (BC1/DXT1 only)
        pal[2] = [
            ((p0[0] as u32 + p1[0] as u32) / 2) as u8,
            ((p0[1] as u32 + p1[1] as u32) / 2) as u8,
            ((p0[2] as u32 + p1[2] as u32) / 2) as u8,
            255,
        ];
        pal[3] = [0, 0, 0, 0];
    }

    let indices = u32::from_le_bytes([block[4], block[5], block[6], block[7]]);
    for (i, pixel) in out.iter_mut().enumerate() {
        let sel = ((indices >> (2 * i)) & 3) as usize;
        *pixel = pal[sel];
    }
}

/// Decodes an 8-byte BC3 interpolated alpha block into the alpha channel of sixteen pixels.
fn decode_bc3_alpha(block: &[u8], out: &mut [[u8; 4]; 16]) {
    let a0 = block[0] as u32;
    let a1 = block[1] as u32;

    let mut alpha_pal = [0u8; 8];
    alpha_pal[0] = a0 as u8;
    alpha_pal[1] = a1 as u8;

    if a0 > a1 {
        // 8-step linear ramp
        for i in 1..7 {
            alpha_pal[i + 1] = (((7 - i as u32) * a0 + i as u32 * a1) / 7) as u8;
        }
    } else {
        // 6-step ramp with 0 and 255 clamping
        for i in 1..5 {
            alpha_pal[i + 1] = (((5 - i as u32) * a0 + i as u32 * a1) / 5) as u8;
        }
        alpha_pal[6] = 0;
        alpha_pal[7] = 255;
    }

    let mut bits = 0u64;
    for i in 0..6 {
        bits |= (block[2 + i] as u64) << (8 * i);
    }

    for (i, pixel) in out.iter_mut().enumerate() {
        let sel = ((bits >> (3 * i)) & 7) as usize;
        pixel[3] = alpha_pal[sel];
    }
}

/// Decodes standard DirectDraw Surface (`.dds`) file bytes into `(width, height, rgba)`.
///
/// Supports FourCC tags `DXT1`, `DXT3`, and `DXT5`.
pub fn decode_dds_file(data: &[u8]) -> Result<(usize, usize, Vec<u8>), AssetError> {
    if data.len() < 128 {
        return Err(AssetError::BufferUnderflow {
            required: 128,
            available: data.len(),
        });
    }

    if &data[0..4] != b"DDS " {
        return Err(AssetError::InvalidMagic {
            expected: b"DDS ",
            found: data[0..4].to_vec(),
        });
    }

    let height = u32::from_le_bytes([data[12], data[13], data[14], data[15]]) as usize;
    let width = u32::from_le_bytes([data[16], data[17], data[18], data[19]]) as usize;
    let fourcc = &data[84..88];

    let kind = match fourcc {
        b"DXT1" => 1,
        b"DXT3" => 3,
        b"DXT5" => 5,
        _ => {
            return Err(AssetError::UnsupportedFormat(format!(
                "Unsupported DDS FourCC: {:?}",
                String::from_utf8_lossy(fourcc)
            )))
        }
    };

    let rgba = decode_dxt(&data[128..], width, height, kind)?;
    Ok((width, height, rgba))
}

/// Block-compressed DDS pixel format supported for direct GPU upload without CPU re-encoding (`SH2-219`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DdsBcFormat {
    /// DXT1 / BC1 (`8` bytes per 4x4 block).
    Bc1,
    /// DXT5 / BC3 (`16` bytes per 4x4 block).
    Bc3,
    /// DX10 `DXGI_FORMAT_BC7_UNORM` (`98`) / `DXGI_FORMAT_BC7_UNORM_SRGB` (`99`) (`16` bytes per 4x4 block).
    Bc7,
}

impl DdsBcFormat {
    /// Bytes per 4x4 block (`8` for BC1, `16` for BC3/BC7).
    #[inline]
    #[must_use]
    pub const fn block_bytes(self) -> usize {
        match self {
            Self::Bc1 => 8,
            Self::Bc3 | Self::Bc7 => 16,
        }
    }

    /// Matching `decode_dxt` / `MapTexture` kind byte for BC1 (`1`) or BC3 (`5`), or `None` for BC7.
    #[inline]
    #[must_use]
    pub const fn dxt_kind(self) -> Option<u8> {
        match self {
            Self::Bc1 => Some(1),
            Self::Bc3 => Some(5),
            Self::Bc7 => None,
        }
    }
}

/// Parsed pre-compressed block-compressed `.dds` surface retaining its raw BC mipmap chain (`SH2-219`).
#[derive(Debug, Clone)]
pub struct PrecompressedDds {
    /// Base mip width in texels.
    pub width: u32,
    /// Base mip height in texels.
    pub height: u32,
    /// Block-compression format (`Bc1`, `Bc3`, or `Bc7`).
    pub format: DdsBcFormat,
    /// Raw BC block payloads `(mip_width, mip_height, bytes)` starting at mip level 0.
    pub mip_levels: Vec<(u32, u32, Vec<u8>)>,
}

impl PrecompressedDds {
    /// Decodes mip level 0 to uncompressed RGBA8 (supported for BC1 and BC3).
    pub fn decode_level0_rgba(&self) -> Result<Vec<u8>, AssetError> {
        let kind = self.format.dxt_kind().ok_or_else(|| {
            AssetError::UnsupportedFormat("CPU RGBA decode is not supported for BC7 DDS".into())
        })?;
        let Some((w, h, bytes)) = self.mip_levels.first() else {
            return Err(AssetError::BufferUnderflow {
                required: self.format.block_bytes(),
                available: 0,
            });
        };
        decode_dxt(bytes, *w as usize, *h as usize, kind)
    }
}

/// Returns `true` when every 4x4 BC1 block in `blocks` uses 4-color opaque mode (`c0 > c1`)
/// and therefore contains zero 1-bit punchthrough transparent pixels (`SH2-219`).
#[must_use]
pub fn is_opaque_bc1_blocks(blocks: &[u8]) -> bool {
    for chunk in blocks.as_chunks::<8>().0 {
        let c0 = u16::from_le_bytes([chunk[0], chunk[1]]);
        let c1 = u16::from_le_bytes([chunk[2], chunk[3]]);
        if c0 <= c1 {
            return false;
        }
    }
    true
}

/// Parses a pre-compressed `.dds` file (`DXT1`, `DXT5`, or `DX10` BC1/BC3/BC7) without decoding
/// to RGBA8, extracting all valid 4x4-aligned mip levels for direct GPU upload (`SH2-219`).
pub fn parse_dds_precompressed(data: &[u8]) -> Result<PrecompressedDds, AssetError> {
    if data.len() < 128 {
        return Err(AssetError::BufferUnderflow {
            required: 128,
            available: data.len(),
        });
    }
    if &data[0..4] != b"DDS " {
        return Err(AssetError::InvalidMagic {
            expected: b"DDS ",
            found: data[0..4].to_vec(),
        });
    }

    let height = u32::from_le_bytes([data[12], data[13], data[14], data[15]]);
    let width = u32::from_le_bytes([data[16], data[17], data[18], data[19]]);
    let declared_mips = u32::from_le_bytes([data[28], data[29], data[30], data[31]]).max(1);
    let fourcc = &data[84..88];

    let (format, payload_offset) = match fourcc {
        b"DXT1" => (DdsBcFormat::Bc1, 128usize),
        b"DXT5" => (DdsBcFormat::Bc3, 128usize),
        b"DX10" => {
            if data.len() < 148 {
                return Err(AssetError::BufferUnderflow {
                    required: 148,
                    available: data.len(),
                });
            }
            let dxgi = u32::from_le_bytes([data[128], data[129], data[130], data[131]]);
            let fmt = match dxgi {
                71 | 72 => DdsBcFormat::Bc1,
                77 | 78 => DdsBcFormat::Bc3,
                98 | 99 => DdsBcFormat::Bc7,
                other => {
                    return Err(AssetError::UnsupportedFormat(format!(
                        "Unsupported DDS DX10 DXGI format: {other}"
                    )))
                }
            };
            (fmt, 148usize)
        }
        _ => {
            return Err(AssetError::UnsupportedFormat(format!(
                "Unsupported pre-compressed DDS FourCC: {:?}",
                String::from_utf8_lossy(fourcc)
            )))
        }
    };

    if width == 0 || height == 0 {
        return Err(AssetError::InvalidData(
            "DDS dimensions must be non-zero".into(),
        ));
    }

    let block_bytes = format.block_bytes();
    let mut mip_levels = Vec::with_capacity(declared_mips.min(16) as usize);
    let mut ofs = payload_offset;
    let mut mw = width;
    let mut mh = height;

    for level in 0..declared_mips {
        if level > 0 && (mw < 4 || mh < 4 || !mw.is_multiple_of(4) || !mh.is_multiple_of(4)) {
            break;
        }
        let bw = (mw as usize).div_ceil(4);
        let bh = (mh as usize).div_ceil(4);
        let level_len = bw
            .checked_mul(bh)
            .and_then(|n| n.checked_mul(block_bytes))
            .ok_or_else(|| AssetError::InvalidData("DDS mip size overflow".into()))?;
        let Some(end) = ofs.checked_add(level_len) else {
            break;
        };
        if end > data.len() {
            if level == 0 {
                return Err(AssetError::BufferUnderflow {
                    required: end,
                    available: data.len(),
                });
            }
            break;
        }
        mip_levels.push((mw, mh, data[ofs..end].to_vec()));
        ofs = end;
        if mw == 1 && mh == 1 {
            break;
        }
        mw = (mw / 2).max(1);
        mh = (mh / 2).max(1);
    }

    Ok(PrecompressedDds {
        width,
        height,
        format,
        mip_levels,
    })
}

/// Encodes an uncompressed 32-bit RGBA8 buffer (`width * height * 4` bytes) into a standard
/// DirectDraw Surface (`.dds`) file byte stream using DXT5 (BC3) if any pixel has `alpha < 255`,
/// or DXT1 (BC1) when all pixels are opaque (`alpha == 255`).
pub fn encode_dds_rgba(rgba: &[u8], width: usize, height: usize) -> Vec<u8> {
    let has_alpha = rgba.as_chunks::<4>().0.iter().any(|px| px[3] < 255);
    let kind = if has_alpha { 5 } else { 1 };
    let dxt_payload = encode_dxt_rgba(rgba, width, height, kind);
    let fourcc = if kind == 5 { b"DXT5" } else { b"DXT1" };

    let mut out = Vec::with_capacity(128 + dxt_payload.len());
    out.extend_from_slice(b"DDS ");
    let mut hdr = [0u8; 124];
    hdr[0..4].copy_from_slice(&124u32.to_le_bytes());
    hdr[4..8].copy_from_slice(&0x0008_1007u32.to_le_bytes());
    hdr[8..12].copy_from_slice(&(height as u32).to_le_bytes());
    hdr[12..16].copy_from_slice(&(width as u32).to_le_bytes());
    hdr[16..20].copy_from_slice(&(dxt_payload.len() as u32).to_le_bytes());
    hdr[72..76].copy_from_slice(&32u32.to_le_bytes());
    hdr[76..80].copy_from_slice(&0x4u32.to_le_bytes());
    hdr[80..84].copy_from_slice(fourcc);
    hdr[104..108].copy_from_slice(&0x1000u32.to_le_bytes());

    out.extend_from_slice(&hdr);
    out.extend_from_slice(&dxt_payload);
    out
}

/// Encodes an uncompressed 32-bit RGBA8 buffer (`width * height * 4` bytes) into DXT1 (`kind == 1`)
/// or DXT5 (`kind == 5`) 4x4 block-compressed bytes.
pub fn encode_dxt_rgba(rgba: &[u8], width: usize, height: usize, kind: u8) -> Vec<u8> {
    if width == 0 || height == 0 || rgba.len() < width * height * 4 {
        return Vec::new();
    }
    let bw = width.div_ceil(4);
    let bh = height.div_ceil(4);
    let block_size = if kind == 1 { 8 } else { 16 };
    let mut out = vec![0u8; bw * bh * block_size];

    for by in 0..bh {
        for bx in 0..bw {
            let mut block_px = [[0u8; 4]; 16];
            for py in 0..4 {
                let y = (by * 4 + py).min(height - 1);
                for px in 0..4 {
                    let x = (bx * 4 + px).min(width - 1);
                    let ofs = (y * width + x) * 4;
                    block_px[py * 4 + px] =
                        [rgba[ofs], rgba[ofs + 1], rgba[ofs + 2], rgba[ofs + 3]];
                }
            }

            let dst_ofs = (by * bw + bx) * block_size;
            if kind == 1 {
                let cblock = encode_bc1_color_block(&block_px, false);
                out[dst_ofs..dst_ofs + 8].copy_from_slice(&cblock);
            } else {
                let ablock = encode_bc3_alpha_block(&block_px);
                let cblock = encode_bc1_color_block(&block_px, true);
                out[dst_ofs..dst_ofs + 8].copy_from_slice(&ablock);
                out[dst_ofs + 8..dst_ofs + 16].copy_from_slice(&cblock);
            }
        }
    }
    out
}

fn rgb8_to_rgb565(r: u8, g: u8, b: u8) -> u16 {
    let r5 = ((r as u16 * 31 + 127) / 255) & 31;
    let g6 = ((g as u16 * 63 + 127) / 255) & 63;
    let b5 = ((b as u16 * 31 + 127) / 255) & 31;
    (r5 << 11) | (g6 << 5) | b5
}

fn encode_bc1_color_block(pixels: &[[u8; 4]; 16], ignore_zero_alpha: bool) -> [u8; 8] {
    let mut min_rgb = [255u8; 3];
    let mut max_rgb = [0u8; 3];
    let mut used_visible = false;
    if ignore_zero_alpha {
        for px in pixels {
            if px[3] > 0 {
                used_visible = true;
                for c in 0..3 {
                    min_rgb[c] = min_rgb[c].min(px[c]);
                    max_rgb[c] = max_rgb[c].max(px[c]);
                }
            }
        }
    }
    if !used_visible {
        for px in pixels {
            for c in 0..3 {
                min_rgb[c] = min_rgb[c].min(px[c]);
                max_rgb[c] = max_rgb[c].max(px[c]);
            }
        }
    }

    let mut c0 = rgb8_to_rgb565(max_rgb[0], max_rgb[1], max_rgb[2]);
    let mut c1 = rgb8_to_rgb565(min_rgb[0], min_rgb[1], min_rgb[2]);

    if c0 < c1 {
        std::mem::swap(&mut c0, &mut c1);
    } else if c0 == c1 {
        let mut out = [0u8; 8];
        out[0..2].copy_from_slice(&c0.to_le_bytes());
        out[2..4].copy_from_slice(&c1.to_le_bytes());
        return out;
    }

    let p0 = rgb565_to_rgb8(c0);
    let p1 = rgb565_to_rgb8(c1);
    let pal = [
        p0,
        p1,
        [
            ((2 * p0[0] as u32 + p1[0] as u32) / 3) as u8,
            ((2 * p0[1] as u32 + p1[1] as u32) / 3) as u8,
            ((2 * p0[2] as u32 + p1[2] as u32) / 3) as u8,
        ],
        [
            ((p0[0] as u32 + 2 * p1[0] as u32) / 3) as u8,
            ((p0[1] as u32 + 2 * p1[1] as u32) / 3) as u8,
            ((p0[2] as u32 + 2 * p1[2] as u32) / 3) as u8,
        ],
    ];

    let mut indices = 0u32;
    for (i, px) in pixels.iter().enumerate() {
        let mut best_idx = 0u32;
        let mut best_err = u32::MAX;
        for (p_idx, p_col) in pal.iter().enumerate() {
            let dr = px[0] as i32 - p_col[0] as i32;
            let dg = px[1] as i32 - p_col[1] as i32;
            let db = px[2] as i32 - p_col[2] as i32;
            let err = (dr * dr + dg * dg + db * db) as u32;
            if err < best_err {
                best_err = err;
                best_idx = p_idx as u32;
            }
        }
        indices |= best_idx << (2 * i);
    }

    let mut out = [0u8; 8];
    out[0..2].copy_from_slice(&c0.to_le_bytes());
    out[2..4].copy_from_slice(&c1.to_le_bytes());
    out[4..8].copy_from_slice(&indices.to_le_bytes());
    out
}

fn encode_bc3_alpha_block(pixels: &[[u8; 4]; 16]) -> [u8; 8] {
    let mut min_a = 255u8;
    let mut max_a = 0u8;
    for px in pixels {
        min_a = min_a.min(px[3]);
        max_a = max_a.max(px[3]);
    }

    let a0 = max_a;
    let a1 = min_a;
    let mut pal = [0u8; 8];
    pal[0] = a0;
    pal[1] = a1;

    if a0 > a1 {
        for i in 1..7 {
            pal[i + 1] = (((7 - i as u32) * a0 as u32 + i as u32 * a1 as u32 + 3) / 7) as u8;
        }
    } else {
        for i in 1..5 {
            pal[i + 1] = (((5 - i as u32) * a0 as u32 + i as u32 * a1 as u32 + 2) / 5) as u8;
        }
        pal[6] = 0;
        pal[7] = 255;
    }

    let mut bits = 0u64;
    for (i, px) in pixels.iter().enumerate() {
        let a = px[3];
        let mut best_idx = 0u64;
        let mut best_err = u32::MAX;
        for (p_idx, &pa) in pal.iter().enumerate() {
            let err = (a as i32 - pa as i32).unsigned_abs();
            if err < best_err {
                best_err = err;
                best_idx = p_idx as u64;
            }
        }
        bits |= best_idx << (3 * i);
    }

    let mut out = [0u8; 8];
    out[0] = a0;
    out[1] = a1;
    for i in 0..6 {
        out[2 + i] = ((bits >> (8 * i)) & 0xFF) as u8;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_bc3_dxt5_c0_le_c1_uses_four_color_interpolation_and_dilates_cutout_rgb() {
        // Construct a 4x4 DXT5 block where:
        // - Alpha block has a0 = 0, a1 = 255 (c0 <= c1 ramp with code 6 = 0, code 7 = 255)
        //   First 8 pixels use alpha code 1 (255), next 8 pixels use alpha code 6 (0).
        // - Color block has c0 <= c1 (e.g. c0 = 0x7BEF mid-gray/pinkish, c1 = 0xFFFF white)
        //   and pixel 0 uses color code 3 (`(p0 + 2*p1)/3`), while pixel 8 (alpha=0) has black RGB.
        let mut block = [0u8; 16];
        block[0] = 0; // a0
        block[1] = 255; // a1
                        // 16 pixels x 3 bits = 48 bits:
                        // pixels 0..8 -> code 1 (alpha = 255)
                        // pixels 8..16 -> code 6 (alpha = 0)
        let mut abits = 0u64;
        for i in 0..8 {
            abits |= 1u64 << (3 * i);
        }
        for i in 8..16 {
            abits |= 6u64 << (3 * i);
        }
        for i in 0..6 {
            block[2 + i] = ((abits >> (8 * i)) & 0xFF) as u8;
        }

        // Color block: c0 = 0xF810 (pink/magenta-ish), c1 = 0xFFFF (white), so c0 <= c1!
        let c0: u16 = 0xF810;
        let c1: u16 = 0xFFFF;
        block[8..10].copy_from_slice(&c0.to_le_bytes());
        block[10..12].copy_from_slice(&c1.to_le_bytes());
        // All 16 pixels select palette index 3 (0b11 per pixel = 0xFFFFFFFF)
        block[12..16].copy_from_slice(&0xFFFF_FFFFu32.to_le_bytes());

        let rgba = decode_dxt(&block, 4, 4, 5).expect("DXT5 decode should succeed");
        // In DXT5, even when c0 <= c1, palette index 3 MUST be (p0 + 2*p1)/3 (bright pink/white), NOT black (0,0,0)!
        assert!(
            rgba[0] > 200 && rgba[1] > 150 && rgba[2] > 180 && rgba[3] == 255,
            "DXT5 c0<=c1 code 3 pixel should be 4-color interpolated, got {:?}",
            &rgba[0..4]
        );
        // Cutout pixel 8 should preserve alpha == 0 while having dilated non-black RGB
        let px8 = &rgba[8 * 4..9 * 4];
        assert_eq!(px8[3], 0);
        assert!(
            px8[0] > 200 && px8[1] > 150 && px8[2] > 180,
            "Cutout alpha==0 pixel should have dilated RGB from neighbor, got {:?}",
            px8
        );
    }

    #[test]
    fn test_encode_and_decode_dds_rgba_roundtrip() {
        let width = 16usize;
        let height = 16usize;
        let mut rgba = vec![0u8; width * height * 4];
        for i in 0..(width * height) {
            rgba[i * 4] = 120;
            rgba[i * 4 + 1] = 160;
            rgba[i * 4 + 2] = 200;
            rgba[i * 4 + 3] = if i % 2 == 0 { 255 } else { 64 };
        }
        let dds = encode_dds_rgba(&rgba, width, height);
        assert_eq!(&dds[0..4], b"DDS ");
        assert_eq!(&dds[84..88], b"DXT5");
        let (dec_w, dec_h, dec_rgba) = decode_dds_file(&dds).expect("decode encoded DDS");
        assert_eq!((dec_w, dec_h), (width, height));
        assert_eq!(dec_rgba.len(), rgba.len());
        assert!((dec_rgba[0] as i32 - 120).abs() <= 8);
        assert_eq!(dec_rgba[3], 255);
        assert_eq!(dec_rgba[7], 64);
    }

    #[test]
    fn test_bc3_encoder_ignores_zero_alpha_gutter_rgb_while_preserving_bc1_and_all_transparent() {
        // 4x4 block with 8 bright blonde-pink hair pixels (`a == 255`) and 8 black cutout gutter
        // pixels (`(0, 0, 0, 0)`). BC3 (`kind == 5`) must ignore `a == 0` pixels when fitting
        // RGB endpoints so visible hair texels stay bright and undarkened.
        let mut mixed_rgba = Vec::with_capacity(4 * 4 * 4);
        for i in 0..16 {
            if i < 8 {
                let shade = if i % 2 == 0 {
                    [184u8, 140, 112, 255]
                } else {
                    [168u8, 120, 96, 255]
                };
                mixed_rgba.extend_from_slice(&shade);
            } else {
                mixed_rgba.extend_from_slice(&[0, 0, 0, 0]);
            }
        }

        let bc3 = encode_dxt_rgba(&mixed_rgba, 4, 4, 5);
        assert_eq!(bc3.len(), 16);
        let c0 = u16::from_le_bytes([bc3[8], bc3[9]]);
        let c1 = u16::from_le_bytes([bc3[10], bc3[11]]);
        assert_ne!(
            c1, 0,
            "BC3 min endpoint must not be dragged to black (0x0000) by alpha == 0 gutter texels"
        );
        assert!(
            c0 >= c1,
            "BC3 color endpoints must stay ordered c0 >= c1 ({c0:#06x} vs {c1:#06x})"
        );

        let dec_bc3 = decode_dxt(&bc3, 4, 4, 5).expect("BC3 decode should succeed");
        for i in 0..8 {
            let px = &dec_bc3[i * 4..(i + 1) * 4];
            assert_eq!(px[3], 255);
            assert!(
                px[0] >= 155 && px[1] >= 110 && px[2] >= 85,
                "Visible pixel {i} darkened by alpha==0 gutter: {px:?}"
            );
        }
        for i in 8..16 {
            assert_eq!(dec_bc3[i * 4 + 3], 0);
        }

        // All-transparent 4x4 BC3 block must fall back safely without panicking.
        let all_zero = vec![0u8; 4 * 4 * 4];
        let bc3_zero = encode_dxt_rgba(&all_zero, 4, 4, 5);
        let dec_zero = decode_dxt(&bc3_zero, 4, 4, 5).expect("all-zero BC3 decode");
        assert!(dec_zero.as_chunks::<4>().0.iter().all(|px| px[3] == 0));

        // BC1 (`kind == 1`) continues to fit all 16 pixels (including dark texels) without panicking.
        let bc1 = encode_dxt_rgba(&mixed_rgba, 4, 4, 1);
        assert_eq!(bc1.len(), 8);
        let dec_bc1 = decode_dxt(&bc1, 4, 4, 1).expect("BC1 decode should succeed");
        assert_eq!(dec_bc1.len(), 4 * 4 * 4);
    }

    #[test]
    fn test_bleed_transparent_cutout_rgb_double_buffer_matches_reference() {
        // 12x12 image with two colored islands at opposite corners surrounded by (0,0,0,0)
        // so all 4 dilation passes actively propagate and merge frontiers.
        let (w, h) = (12usize, 12usize);
        let mut initial = vec![0u8; w * h * 4];
        let set_px = |buf: &mut [u8], x: usize, y: usize, rgba: [u8; 4]| {
            let ofs = (y * w + x) * 4;
            buf[ofs..ofs + 4].copy_from_slice(&rgba);
        };
        set_px(&mut initial, 2, 2, [240, 80, 120, 255]);
        set_px(&mut initial, 3, 2, [200, 100, 140, 255]);
        set_px(&mut initial, 9, 9, [40, 180, 60, 255]);
        set_px(&mut initial, 8, 9, [60, 220, 80, 128]);

        // Reference 4-pass full-copy implementation
        let mut reference = initial.clone();
        let mut ref_filled: Vec<bool> = (0..w * h).map(|i| reference[i * 4 + 3] > 0).collect();
        let mut ref_next_rgba = reference.clone();
        let mut ref_next_filled = ref_filled.clone();
        for _ in 0..4 {
            for y in 0..h {
                for x in 0..w {
                    let idx = y * w + x;
                    if ref_filled[idx] {
                        continue;
                    }
                    let (mut sr, mut sg, mut sb, mut cnt) = (0u32, 0u32, 0u32, 0u32);
                    for ny in y.saturating_sub(1)..=(y + 1).min(h - 1) {
                        for nx in x.saturating_sub(1)..=(x + 1).min(w - 1) {
                            let ni = ny * w + nx;
                            if ref_filled[ni] {
                                sr += reference[ni * 4] as u32;
                                sg += reference[ni * 4 + 1] as u32;
                                sb += reference[ni * 4 + 2] as u32;
                                cnt += 1;
                            }
                        }
                    }
                    if let (Some(r), Some(g), Some(b)) = (
                        sr.checked_div(cnt),
                        sg.checked_div(cnt),
                        sb.checked_div(cnt),
                    ) {
                        ref_next_rgba[idx * 4] = r as u8;
                        ref_next_rgba[idx * 4 + 1] = g as u8;
                        ref_next_rgba[idx * 4 + 2] = b as u8;
                        ref_next_filled[idx] = true;
                    }
                }
            }
            reference.copy_from_slice(&ref_next_rgba);
            ref_filled.copy_from_slice(&ref_next_filled);
        }

        let mut actual = initial;
        bleed_transparent_cutout_rgb(&mut actual, w, h);
        assert_eq!(actual, reference);
    }

    #[test]
    fn parse_dds_precompressed_extracts_dxt1_and_dx10_bc7_mips() {
        let rgba = [180u8, 90, 45, 255].repeat(8 * 8);
        let dds_bytes = encode_dds_rgba(&rgba, 8, 8);
        let parsed = parse_dds_precompressed(&dds_bytes).expect("DXT1 DDS should parse");
        assert_eq!((parsed.width, parsed.height), (8, 8));
        assert_eq!(parsed.format, DdsBcFormat::Bc1);
        assert_eq!(parsed.mip_levels.len(), 1);

        // Construct a minimal 2-mip DX10 BC7 DDS (8x8 -> 4x4)
        let mut dx10 = vec![0u8; 148 + (2 * 2 * 16) + 16];
        dx10[0..4].copy_from_slice(b"DDS ");
        dx10[4..8].copy_from_slice(&124u32.to_le_bytes());
        dx10[12..16].copy_from_slice(&8u32.to_le_bytes());
        dx10[16..20].copy_from_slice(&8u32.to_le_bytes());
        dx10[28..32].copy_from_slice(&2u32.to_le_bytes());
        dx10[84..88].copy_from_slice(b"DX10");
        dx10[128..132].copy_from_slice(&98u32.to_le_bytes()); // DXGI_FORMAT_BC7_UNORM
        let bc7 = parse_dds_precompressed(&dx10).expect("DX10 BC7 DDS should parse");
        assert_eq!(bc7.format, DdsBcFormat::Bc7);
        assert_eq!(bc7.mip_levels.len(), 2);
        assert_eq!((bc7.mip_levels[0].0, bc7.mip_levels[0].1), (8, 8));
        assert_eq!((bc7.mip_levels[1].0, bc7.mip_levels[1].1), (4, 4));
    }

    #[test]
    fn is_opaque_bc1_blocks_distinguishes_opaque_from_punchthrough() {
        // c0 = 0xFFFF > c1 = 0x0000 => 4-color opaque mode
        let opaque_block = [0xFF, 0xFF, 0x00, 0x00, 0, 0, 0, 0];
        assert!(is_opaque_bc1_blocks(&opaque_block));
        // c0 = 0x0000 <= c1 = 0xFFFF => 3-color + transparent punchthrough mode
        let punchthrough_block = [0x00, 0x00, 0xFF, 0xFF, 0, 0, 0, 0];
        assert!(!is_opaque_bc1_blocks(&punchthrough_block));
    }
}
