use super::decode_dxt;
use crate::error::AssetError;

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

/// Forces every 4x4 BC3 (DXT5) block in `blocks` to decode with `alpha = 255` across all 16
/// texels while leaving the 8-byte RGB color payload (bytes `8..16`) untouched (`SH2-243`).
///
/// Each BC3 block begins with an 8-byte BC4 alpha block (`[alpha0, alpha1, idx_bits_0..6]`).
/// Setting `alpha0 = 255`, `alpha1 = 255`, and all sixteen 3-bit indices to `0` maps every
/// texel to `alpha0 = 255` without decompressing or re-encoding RGB data.
pub fn force_opaque_bc3_blocks(blocks: &mut [u8]) {
    for chunk in blocks.as_chunks_mut::<16>().0 {
        chunk[0] = 0xFF;
        chunk[1] = 0xFF;
        chunk[2..8].fill(0x00);
    }
}

/// Ensures every 4x4 BC3 (DXT4/DXT5) block in `blocks` decodes with `alpha >= 1` (preventing
/// stray `alpha == 0` pixels from tripping `D3DCMP_GREATER / AREF = 0` alpha-test discard) while
/// preserving all non-zero grime/roughness alpha values and RGB color payloads (`SH2-103`, `SH2-243`).
pub fn clamp_nonzero_bc3_alpha(blocks: &mut [u8]) {
    for chunk in blocks.as_chunks_mut::<16>().0 {
        let a0 = chunk[0];
        let a1 = chunk[1];
        if a0 > a1 {
            // 8-step linear ramp: minimum decoded alpha is `a1`.
            // Keep `a0 > a1` strictly true (e.g. `(1, 0) -> (2, 1)`) so the block never flips
            // into `a0 <= a1` 6-step mode where index 6 decodes to 0 and index 7 to 255.
            if a1 == 0 {
                chunk[1] = 1;
                if a0 == 1 {
                    chunk[0] = 2;
                }
            }
        } else {
            // 6-step ramp + explicit `0` at index 6 and `255` at index 7
            let new_a0 = a0.max(1);
            let new_a1 = a1.max(1);
            chunk[0] = new_a0;
            chunk[1] = new_a1;
            let mut bits = 0u64;
            for i in 0..6 {
                bits |= u64::from(chunk[2 + i]) << (8 * i);
            }
            let mut patched = bits;
            for i in 0..16 {
                let shift = 3 * i;
                if ((bits >> shift) & 7) == 6 {
                    // Remap explicit-0 index 6 -> index 0 (`new_a0 >= 1`)
                    patched &= !(7u64 << shift);
                }
            }
            if patched != bits {
                for i in 0..6 {
                    chunk[2 + i] = ((patched >> (8 * i)) & 0xFF) as u8;
                }
            }
        }
    }
}

/// Parses a pre-compressed `.dds` file (`DXT1`, `DXT5`, or `DX10` BC1/BC3/BC7) without decoding
/// to RGBA8, extracting all valid 4x4-aligned mip levels for direct GPU upload (`SH2-219`).
pub fn parse_dds_precompressed(data: &[u8]) -> Result<PrecompressedDds, AssetError> {
    parse_dds_precompressed_inner(data, None)
}

/// Parses only mip level 0 of a pre-compressed `.dds` file (`DXT1`, `DXT5`, or `DX10` BC1/BC3/BC7)
/// without allocating or copying lower mip levels `1..N` (`SH2-295`).
///
/// Used by 4K `.map` albedo override paths that only retain level 0 (`MapTexture::data`) before
/// generating alpha-coverage-preserving mipmaps on upload, while keeping [`parse_dds_precompressed`]
/// intact for Tier-1 zero-reencode BC normal-map mip chains.
pub fn parse_dds_precompressed_level0(data: &[u8]) -> Result<PrecompressedDds, AssetError> {
    parse_dds_precompressed_inner(data, Some(1))
}

fn parse_dds_precompressed_inner(
    data: &[u8],
    max_mip_levels: Option<u32>,
) -> Result<PrecompressedDds, AssetError> {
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

    let target_mips = match max_mip_levels {
        Some(limit) => declared_mips.min(limit.max(1)),
        None => declared_mips,
    };
    let block_bytes = format.block_bytes();
    let mut mip_levels = Vec::with_capacity(target_mips.min(16) as usize);
    let mut ofs = payload_offset;
    let mut mw = width;
    let mut mh = height;

    for level in 0..target_mips {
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
