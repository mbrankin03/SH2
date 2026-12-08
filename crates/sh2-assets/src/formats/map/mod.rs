//! Safe binary parser for Silent Hill 2 Map format (`.map`).
//!
//! # Format Architecture & Memory Layout
//! Silent Hill 2 `.map` files store level geometry, mesh groupings, materials, and embedded textures.
//!
//! ### Binary File Header (16 bytes)
//! | Offset | Type | Description |
//! |--------|------|-------------|
//! | `0x00` | `u32` | Magic number (`0x20010510` in little-endian) |
//! | `0x04` | `u32` | Total file size in bytes |
//! | `0x08` | `u32` | Number of sub-files (`sub_count`, typically 2: geometry and textures) |
//! | `0x0C` | `u32` | Reserved / padding (always 0) |
//!
//! ### Sub-Files (Type 1: Geometry & Materials, Type 2: Embedded Textures)
//! - **Sub-file 1 (Geometry & Materials)**:
//!   - Header: `u32 magic`, `u32 geo_count`, `u32 geo_size`, `u32 material_count`.
//!   - Geometry records: `geo_id` (variant + part group), byte size, and offsets to:
//!     - Opaque mesh group
//!     - Transparent mesh group
//!     - Decals mesh group
//!   - Materials table: array of 16-byte structs containing blend mode, texture index, color tint,
//!     overlay factors, and specular power.
//! - **Mesh Groups & Batches**:
//!   - Meshes index a shared vertex buffer divided into sections (e.g. stride 0x14 for pos+uv,
//!     0x18 for pos+color+uv, 0x20 for pos+normal+uv, 0x24 for pos+normal+color+uv).
//!   - Part groups specify material IDs, section references, and primitive strips/fans/lists.
//!   - `parse_map` de-duplicates and unrolls triangle strips into indexed [`MapBatch`] draw calls.
//! - **Sub-file 2 (Textures)**:
//!   - Sequential embedded DXT compressed texture blocks tagged by texture IDs.

mod geometry;
mod textures;
mod types;

#[cfg(test)]
mod tests;

pub use textures::parse_map_textures_only;
pub use types::{BatchGroup, MapBatch, MapMaterial, MapTexture, MapVertex, VertexSection};

use super::binary::read_u32;
use crate::error::AssetError;
use geometry::parse_geometry_subfile;
use std::collections::HashMap;
use textures::parse_textures_subfile;

/// Magic identifier present at byte 0 of all valid PC .map files (`0x20010510`).
pub const MAP_MAGIC: u32 = 0x20010510;

/// Byte representation of `MAP_MAGIC` in little-endian order.
pub const MAP_MAGIC_BYTES: [u8; 4] = [0x10, 0x05, 0x01, 0x20];

/// Ingested representation of a complete `.map` file.
#[derive(Debug, Clone, Default)]
pub struct MapFile {
    /// Identifying file or stage name (e.g., "rr01" or "ap01").
    pub name: String,
    /// Material definitions indexed by batches.
    pub materials: Vec<MapMaterial>,
    /// Embedded textures keyed by their unique texture ID.
    pub textures: HashMap<u32, MapTexture>,
    /// Render batches prepared for GPU rasterization.
    pub batches: Vec<MapBatch>,
}

/// Tolerance around `[0.0, 1.0]` when classifying whether a `.map` texture's UVs wrap/tile.
///
/// ### Audit Note (`SH2-287`)
/// No binary constant exists in `SLUS_202.28` or `sh2pc.exe`: PS2 sets `CLAMP_1 = 0` (`REPEAT`),
/// while PC D3D8 (`FUN_005b4cc0` `0x005b4cc0`) sets `D3DTADDRESS_CLAMP` globally on `.map` batches.
/// Empirical retail `.map` UV audit shows non-tiling meshes (e.g. `ob01.map` car interior
/// `mat[27..=28]`) exhibit ~`0.0004` float rounding outside `[0.0, 1.0]`, whereas genuinely tiling
/// surfaces (e.g. `er01.map` `mat[4]` `U=[-0.6156, 1.4953]`, `ap01.map` `mat[9]` `U=[-0.0215, 1.0000]`)
/// exceed `0.005`, so `0.005` cleanly separates clamping atlases from tiling walls/floors in `wgpu`.
pub const MAP_UV_CLAMP_EPSILON: f32 = 0.005;

impl MapFile {
    /// Convenience alias to parse a map file without specifying a name.
    pub fn parse(bytes: &[u8]) -> Result<Self, AssetError> {
        parse_map(bytes, "map")
    }

    /// Returns `(wrap_u, wrap_v)` indicating whether any batch referencing `texture_id` has UVs
    /// outside `[0.0 - MAP_UV_CLAMP_EPSILON, 1.0 + MAP_UV_CLAMP_EPSILON]`.
    ///
    /// ### Parity Ground Truth (`SLUS_202.28` & `sh2pc.exe`)
    /// - `sh2pc.exe` `FUN_005b4cc0` (`0x005b4cc0`, `sh2pc_005b0000.c:2330-2332`) and `0x005b1694`
    ///   (`sh2pc_005a0000.c:7579-7581`) set `D3DTSS_ADDRESSU (0xd) = 3 (D3DTADDRESS_CLAMP)` and
    ///   `D3DTSS_ADDRESSV (0xe) = 3 (D3DTADDRESS_CLAMP)` for `.map` geometry, preventing border
    ///   wrap-around bleed on `[0, 1]`-mapped alpha-cutout atlases (such as `ob01.map` pine trees
    ///   `tid=4650` and `tid=4660`).
    /// - `SLUS_202.28` `shGs_InitDefaultRegsEnv` (`0x001909e0`, `shGs/sh2gfw_GsInit.c:658-659`)
    ///   sets `CLAMP_1 (0x08) = 0` (`WMS = 0 [REPEAT]`, `WMT = 0 [REPEAT]`), which tiling
    ///   surfaces with UVs outside `[0, 1]` rely on.
    #[must_use]
    pub fn texture_uv_wrap_axes(&self, texture_id: u32) -> (bool, bool) {
        if texture_id == 0 {
            return (false, false);
        }
        let lo = -MAP_UV_CLAMP_EPSILON;
        let hi = 1.0 + MAP_UV_CLAMP_EPSILON;
        let mut wrap_u = false;
        let mut wrap_v = false;

        for batch in &self.batches {
            let Some(mat) = self.materials.get(batch.material_index) else {
                continue;
            };
            if u32::from(mat.texture_id) != texture_id {
                continue;
            }
            for &[u, v] in &batch.uvs {
                if u < lo || u > hi {
                    wrap_u = true;
                }
                if v < lo || v > hi {
                    wrap_v = true;
                }
                if wrap_u && wrap_v {
                    return (true, true);
                }
            }
        }

        (wrap_u, wrap_v)
    }
}

/// Parses a Silent Hill 2 level geometry map file (`.map`) from raw bytes.
///
/// # Errors
/// Returns [`AssetError::InvalidMagic`] if the data does not begin with `0x20010510`,
/// or [`AssetError::BufferUnderflow`] if byte slices exceed the buffer bounds.
pub fn parse_map(data: &[u8], name: &str) -> Result<MapFile, AssetError> {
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
    let mut map = MapFile {
        name: name.to_string(),
        materials: Vec::new(),
        textures: HashMap::new(),
        batches: Vec::new(),
    };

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

        if sub_type == 1 {
            // Geometry and Materials sub-file
            parse_geometry_subfile(data, body, &mut map)?;
        } else if sub_type == 2 {
            // Textures sub-file
            parse_textures_subfile(data, body, &mut map)?;
        }

        p = body + sub_len;
    }

    Ok(map)
}
