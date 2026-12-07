//! Embedded texture sub-file (type 2) binary parser.

use super::types::MapTexture;
use super::{MapFile, MAP_MAGIC, MAP_MAGIC_BYTES};
use crate::error::AssetError;
use crate::formats::binary::{read_u16, read_u32};
use std::collections::HashMap;

/// Parses only sub-file type 2 (embedded textures) from a `.map` file, skipping all geometry
/// sub-files (type 1) and optionally filtering to only the requested `tex_id`s (`SH2-181`).
///
/// Used by shared area bank merging (`<area>.map` -> `<room>.map`) and SH2:EE fallback merging
/// so unreferenced textures and geometry buffers are never parsed or allocated.
///
/// # Errors
/// Returns [`AssetError::InvalidMagic`] if the data does not begin with `0x20010510`,
/// or [`AssetError::BufferUnderflow`] if sub-file headers exceed buffer bounds.
pub fn parse_map_textures_only(
    data: &[u8],
    filter_tids: Option<&std::collections::HashSet<u32>>,
) -> Result<HashMap<u32, MapTexture>, AssetError> {
    if data.len() < 16 {
        return Err(AssetError::BufferUnderflow {
            required: 16,
            available: data.len(),
        });
    }

    let magic = read_u32(data, 0)?;
    if magic != MAP_MAGIC {
        return Err(AssetError::InvalidMagic {
            expected: &MAP_MAGIC_BYTES,
            found: data[0..4].to_vec(),
        });
    }

    let sub_count = read_u32(data, 8)? as usize;
    let mut textures = HashMap::new();
    let mut p = 16usize;
    for _ in 0..sub_count {
        if p + 16 > data.len() {
            return Err(AssetError::BufferUnderflow {
                required: p + 16,
                available: data.len(),
            });
        }

        let sub_type = read_u32(data, p)?;
        let sub_len = read_u32(data, p + 4)? as usize;
        let body = p + 16;

        if body + sub_len > data.len() {
            return Err(AssetError::BufferUnderflow {
                required: body + sub_len,
                available: data.len(),
            });
        }

        if sub_type == 2 {
            parse_textures_subfile_into(data, body, &mut textures, filter_tids)?;
        }

        p = body + sub_len;
    }

    Ok(textures)
}

/// Parses sub-file type 2: embedded textures, headers, sprite declarations, and DXT byte streams.
pub(super) fn parse_textures_subfile(
    data: &[u8],
    body: usize,
    map: &mut MapFile,
) -> Result<(), AssetError> {
    parse_textures_subfile_into(data, body, &mut map.textures, None)
}

/// Parses sub-file type 2 into `textures`, optionally skipping payloads whose `tex_id` is not in
/// `filter_tids` (`SH2-181`).
fn parse_textures_subfile_into(
    data: &[u8],
    mut p: usize,
    textures: &mut HashMap<u32, MapTexture>,
    filter_tids: Option<&std::collections::HashSet<u32>>,
) -> Result<(), AssetError> {
    p += 16;
    while data.len().saturating_sub(p) >= 16 {
        let tex_id = read_u32(data, p)?;
        if tex_id == 0 {
            p += 16;
            continue;
        }

        if data.len().saturating_sub(p) < 32 {
            break;
        }

        let sprite_count = read_u32(data, p + 12)? as usize;
        p += 32;

        let want_tex = filter_tids.is_none_or(|f| f.contains(&tex_id));

        for _ in 0..sprite_count {
            if data.len().saturating_sub(p) < 32 {
                return Ok(());
            }

            let w = read_u16(data, p + 8)? as usize;
            let h = read_u16(data, p + 10)? as usize;
            let fmt = data[p + 12];
            let comp = data[p + 13];
            let length = read_u32(data, p + 16)? as usize;
            p += 32;

            if want_tex && w > 0 && h > 0 && length != 0 && p + length <= data.len() {
                let kind = if comp == 0 {
                    MapTexture::KIND_BGRA8 // Uncompressed 32-bit BGRA8
                } else {
                    match fmt {
                        0 => MapTexture::KIND_DXT1,     // BC1 / DXT1
                        1 | 2 => MapTexture::KIND_DXT3, // BC2 / DXT3
                        3 => MapTexture::KIND_DXT4, // BC3 / DXT4 (SH2:EE FlashlightReflection.cpp:98)
                        4 => MapTexture::KIND_DXT5, // BC3 / DXT5
                        _ => MapTexture::KIND_DXT3,
                    }
                };

                // Preserve the first non-empty sprite (base mip / primary sprite) so multi-sprite
                // blocks (`sprite_count > 1`) do not overwrite earlier sprites or wastefully copy
                // discarded payloads (`SH2-179`).
                textures.entry(tex_id).or_insert_with(|| MapTexture {
                    id: tex_id,
                    width: w,
                    height: h,
                    kind,
                    data: data[p..p + length].to_vec(),
                });
            }
            p += length;
        }
    }

    Ok(())
}
