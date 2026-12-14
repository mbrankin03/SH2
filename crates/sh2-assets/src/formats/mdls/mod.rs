//! Safe binary parser for Silent Hill 2 Character Models (`.mdls` / `.mdl`).
//!
//! # Format Architecture & Memory Layout
//! Character models in Silent Hill 2 store skeletal hierarchies, bind pose matrices,
//! bone pairs for dual-bone vertex blending, triangle primitives, and vertex buffers.
//!
//! ### Binary File Header (64 bytes)
//! | Offset | Type | Description |
//! |--------|------|-------------|
//! | `0x00` | `u8`  | `no_tex` flag (non-zero when textures are externalized) |
//! | `0x04` | `u32` | Character/item model ID (`chara_id`, e.g. `0x0403` `i_radio`, `0x0722` `x_keygate`; `sh2pc.exe` `FUN_004ffde0` `0x004ffde0`) |
//! | `0x08` | `u32` | Byte offset to texture table (`tex_ofs`) |
//! | `0x10` | `u32` | Byte offset to main model header (`mdl_ofs`, typically `0x40`) |
//!
//! ### Model Header (Magic `0x03 0x00 0xFF 0xFF` at base offset `0x40`)
//! Offsets inside the model header are relative to the model base offset (`0x40`).
//! | Relative Offset | Field | Description |
//! |-----------------|-------|-------------|
//! | `+0x00` | Magic | `0x03, 0x00, 0xFF, 0xFF` identifier |
//! | `+0x08` | `init_ofs` | Bind pose transformation matrices (4x4 floats per bone) |
//! | `+0x0C` | `bone_count` | Number of bones in the skeleton hierarchy |
//! | `+0x10` | `skel_ofs` | Skeleton parent bone array (parent index, 255 for root) |
//! | `+0x14` | `pairs_count` | Number of bone blending pairs |
//! | `+0x18` | `pairs_ofs` | Offset to bone pair indices `(parent, child)` |
//! | `+0x20` | `prim_count` | Number of primitive mesh draw commands |
//! | `+0x24` | `prim_ofs` | Offset to primitive headers |
//! | `+0x80` | `vertex_count` | Total opaque vertices in buffer (at byte 128) |
//! | `+0x84` | `vertex_ofs` | Byte offset to vertex array (at byte 132) |
//! | `+0x90` | `tri_ofs` | Byte offset to shared `u16` triangle strip list (at byte 144) |
//!
//! ### Vertex Layout (0x30 bytes per vertex)
//! Vertices are initially stored in the local coordinate space of their primary bone.
//! | Offset | Type | Field | Description |
//! |--------|------|-------|-------------|
//! | `+0x00` | `[f32; 3]` | `positions` | Local coordinate position $(X, Y, Z)$ |
//! | `+0x0C` | `[f32; 4]` | `weights` | Blend weights ($w_0, w_1, w_2, w_3$) |
//! | `+0x1C` | `[i16; 3]` | `normals` | Compressed fixed-point normal vectors |
//! | `+0x22` | `u16` | `pad` | Alignment padding |
//! | `+0x24` | `[f32; 2]` | `uvs` | Texture mapping coordinates $(U, V)$ |
//! | `+0x2C` | `[u8; 4]`  | `bones` | Bone indices ($b_0$ primary bone, $b_{1..3}$ pair indices) |

mod parser;
mod transparent;

pub use parser::parse_mdl;

use crate::error::AssetError;
use crate::formats::dxt::decode_dxt;
use std::collections::HashMap;

/// Model header magic identifier (`0x03, 0x00, 0xFF, 0xFF`).
pub const MDL_MAGIC: [u8; 4] = [0x03, 0x00, 0xFF, 0xFF];

/// Mesh primitive partition within a character model.
///
/// Primitives define the material properties, active bones, backface culling,
/// and the sub-range of indices in the model's shared triangle strip buffer.
#[derive(Debug, Clone)]
pub struct ModelPrimitive {
    /// Bone indices from the skeleton hierarchy active for this primitive.
    pub bone_indices: Vec<u16>,
    /// Bone pair indices into [`ModelFile::pairs`] used for multi-bone weighting.
    pub pair_indices: Vec<u16>,
    /// Index into the model's texture list.
    pub texture_index: u16,
    /// Starting offset into the shared strip index buffer.
    pub start: usize,
    /// Number of strip indices spanned by this primitive.
    pub length: usize,
    /// Target pose identifier.
    pub pose_index: u8,
    /// Material shader configuration code.
    pub material_type: u8,
    /// Backface culling flags (0 = double sided, 1 = cull backfaces).
    pub backface_culling: u32,
    /// Diffuse surface color reflection $(R, G, B)$, modulated by `2.0` (`MODULATE2X`) in PS2/PC shaders.
    pub diffuse: [f32; 3],
    /// Ambient lighting color $(R, G, B)$, modulated by `2.0` (`MODULATE2X`) in PS2/PC shaders.
    pub ambient: [f32; 3],
    /// Specular reflection color $(R, G, B)$ in PS2 GS `[0..128]` fixed-point scale (`128.0 == 1.0`,
    /// scaled by `1.0 / 128.0 = 0.0078125` in `sh2pc.exe` `ActorOpaqueDraw` `0x501a50`).
    pub specular: [f32; 3],
    /// Specular highlight lobe sharpness scale (`ModelMaterial::specularHighlightScale` at `h + 48`,
    /// PS2 `SLUS_202.28` `DrawPart1` `+0x50` / `sh2pc.exe` `ActorOpaqueDraw` `[ebp + 0x34]`, typically `1.67..5.00`).
    pub specular_scale: f32,
    /// Environment reflection map coefficient (`SLUS_202.28` `DrawPart1` / `MakeDrawPacket`
    /// `0x0012d5a0` line 672 `*(char *)(part + 0x45)` -> `.mdl` header byte `h + 37`).
    pub envmap_coeff: u8,
    /// Indicates whether primitive is rendered in the alpha transparency pass (`tprim`).
    pub is_transparent: bool,
}

/// Embedded character model texture.
#[derive(Debug, Clone)]
pub struct ModelTexture {
    /// Texture identification number.
    pub id: u32,
    /// Width in pixels.
    pub width: usize,
    /// Height in pixels.
    pub height: usize,
    /// Pixel format / compression kind:
    /// `0` = Uncompressed 32-bit BGRA8 (`fmt == 0x20`),
    /// `1` = DXT1 (BC1), `3` = DXT3 (BC2),
    /// `4` = DXT4 (BC3; SH2:EE `FlashlightReflection.cpp:150` hospital-door glass marker),
    /// `5` = DXT5 (BC3),
    /// `8` = Uncompressed 8-bit paletted (`fmt == 8`).
    pub kind: u8,
    /// Raw or compressed texture payload data.
    pub data: Vec<u8>,
}

impl ModelTexture {
    /// DXT4 (BC3) format kind used by SH2:EE (`FlashlightReflection.cpp:150`) to tag hospital
    /// glass door `.mdl` textures (`b_d01.mdl`, `b_do4.mdl`, `b_dor.mdl`).
    pub const KIND_DXT4: u8 = 4;

    /// Returns `true` when this texture is tagged as `DXT4` (`fmt == 3` in `0x19990901` container).
    #[inline]
    #[must_use]
    pub const fn is_dxt4(&self) -> bool {
        self.kind == Self::KIND_DXT4
    }
    /// Decodes the embedded texture payload into an uncompressed RGBA8 byte buffer.
    pub fn to_rgba(&self) -> Result<Vec<u8>, AssetError> {
        if self.width == 0 || self.height == 0 {
            return Err(AssetError::InvalidData(
                "Model texture dimensions must be non-zero".to_string(),
            ));
        }
        match self.kind {
            0 => {
                // Uncompressed 32-bit BGRA8 (`fmt == 0x20`) -> RGBA8
                let expected_len = self.width * self.height * 4;
                if self.data.len() < expected_len {
                    return Err(AssetError::BufferUnderflow {
                        required: expected_len,
                        available: self.data.len(),
                    });
                }
                let mut rgba = vec![0u8; expected_len];
                let (src_chunks, _) = self.data[..expected_len].as_chunks::<4>();
                let (dst_chunks, _) = rgba.as_chunks_mut::<4>();
                for (src, dst) in src_chunks.iter().zip(dst_chunks.iter_mut()) {
                    dst[0] = src[2]; // R
                    dst[1] = src[1]; // G
                    dst[2] = src[0]; // B
                    dst[3] = src[3]; // A
                }
                Ok(rgba)
            }
            8 => {
                // Uncompressed 8-bit paletted (`fmt == 8`): indices + 32-byte palette header + 1024-byte RGBA CLUT
                let pixel_count = self.width * self.height;
                let required = pixel_count + 32 + 1024;
                if self.data.len() < required {
                    return Err(AssetError::BufferUnderflow {
                        required,
                        available: self.data.len(),
                    });
                }
                let pal = &self.data[pixel_count + 32..pixel_count + 32 + 1024];
                let mut rgba = vec![0u8; pixel_count * 4];
                for (i, &idx) in self.data[..pixel_count].iter().enumerate() {
                    let p_ofs = (idx as usize) * 4;
                    let d_ofs = i * 4;
                    rgba[d_ofs] = pal[p_ofs];
                    rgba[d_ofs + 1] = pal[p_ofs + 1];
                    rgba[d_ofs + 2] = pal[p_ofs + 2];
                    rgba[d_ofs + 3] = pal[p_ofs + 3];
                }
                Ok(rgba)
            }
            _ => decode_dxt(&self.data, self.width, self.height, self.kind),
        }
    }
}

impl ModelFile {
    /// Converts a primitive's triangle strip index range into a list of triangle index triples `(i0, i1, i2)`.
    ///
    /// Strips are separated by degenerate triangles (`i0 == i1` or `i1 == i2` or `i0 == i2`).
    /// Triangle winding alternates every triangle to maintain consistent front-facing orientation.
    pub fn primitive_triangles(&self, prim_index: usize) -> Vec<[u16; 3]> {
        if prim_index >= self.primitives.len() {
            return Vec::new();
        }
        let pr = &self.primitives[prim_index];
        let start = pr.start;
        let end = (pr.start + pr.length).min(self.strip_indices.len());
        if start + 2 >= end {
            return Vec::new();
        }

        let slice = &self.strip_indices[start..end];
        let mut tris = Vec::new();

        for i in 0..slice.len().saturating_sub(2) {
            let x = slice[i];
            let y = slice[i + 1];
            let z = slice[i + 2];

            // Ignore degenerate restart triangles
            if x == y || y == z || x == z {
                continue;
            }

            if i % 2 == 0 {
                tris.push([x, y, z]);
            } else {
                tris.push([y, x, z]);
            }
        }

        tris
    }
}

/// Vertex attributes for all vertices in the character model.
///
/// Follows the native 0x30-byte vertex stride layout unpacked into contiguous vectors.
#[derive(Debug, Clone, Default)]
pub struct ModelVertices {
    /// Local vertex positions $(X, Y, Z)$ before bone transform skinning.
    pub positions: Vec<[f32; 3]>,
    /// Texture coordinates $(U, V)$.
    pub uvs: Vec<[f32; 2]>,
    /// Normalized surface normal vectors $(X, Y, Z)$.
    pub normals: Vec<[f32; 3]>,
    /// Bone indices assigned to each vertex (up to 4 bones).
    pub bone_indices: Vec<[u16; 4]>,
    /// Blending weights corresponding to the bone indices (sum to 1.0).
    pub weights: Vec<[f32; 4]>,
}

/// Vertex displacement delta for a single vertex inside a facial morph cluster (`model3_cluster_n.c`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ModelClusterDelta {
    /// Target vertex index in [`ModelVertices::positions`] (covering both opaque and transparent vertices).
    pub vertex_index: u16,
    /// Model-bind-space displacement `[dx, dy, dz]` when the cluster weight is `1.0`
    /// ($R_{\text{initial}\[b_0\]} \cdot (\text{raw\_delta} \times \frac{1}{16})$).
    pub delta_bind: [f32; 3],
}

/// A single facial morph cluster target stored in a high-LOD character `.mdl` (`hhh_jms`, `hhh_mar`, `agl`, `lau`, `hhh_edi`, `mry`, `mxx`).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ModelClusterTarget {
    /// Sparse list of vertex displacements applied when this cluster's weight is non-zero.
    pub deltas: Vec<ModelClusterDelta>,
}

/// Ingested representation of a complete character model (`.mdls` / `.mdl`).
#[derive(Debug, Clone)]
pub struct ModelFile {
    /// Character/item model ID from MDL file header offset `0x04` (`sh2pc.exe` `FUN_00501f40`
    /// `0x00501f40` / `FUN_004ffde0` `0x004ffde0`, e.g. `0x0403` = `i_radio.mdl`,
    /// `0x0426` = `b_do4.mdl`, `0x0712` = `x_ringcopper.mdl`, `0x0722` = `x_keygate.mdl`).
    pub chara_id: u32,
    /// Total number of bones in the skeleton.
    pub bone_count: usize,
    /// Parent bone index array (`parents[bone_idx] == 255` for root bones).
    pub parents: Vec<u8>,
    /// Bind pose model-space transform matrices per bone (row-major $4 \times 4$).
    pub initial_matrices: Vec<[[f32; 4]; 4]>,
    /// Pre-computed inverted bind pose matrices per bone ($M_{initial}^{-1}$) for zero-allocation skinning.
    pub inv_initial_matrices: Vec<[[f32; 4]; 4]>,
    /// Bone pairing table `(parent, child)` referenced by primitive blend weights.
    pub pairs: Vec<(u8, u8)>,
    /// Pre-computed $4 \times 4$ row-major bone-pair offset matrices (`pcms_ofs` at `base + 0x1C`,
    /// `pairs_count * 64` bytes; `SLUS_202.28` `model3_vu0_n.c` `0x001297a0` lines 330-335).
    pub pair_matrices: Vec<[[f32; 4]; 4]>,
    /// Sub-mesh primitives defining draw ranges and material settings.
    pub primitives: Vec<ModelPrimitive>,
    /// Shared triangle strip index list indexing into `vertices`.
    pub strip_indices: Vec<u16>,
    /// Contiguous vertex buffers.
    pub vertices: ModelVertices,
    /// Embedded textures keyed by texture ID.
    pub textures: HashMap<u32, ModelTexture>,
    /// Texture IDs tagged as `DXT4` (`fmt == 3`, `ModelTexture::KIND_DXT4`), preserved even after
    /// CPU texture payloads are dropped post-GPU-upload (`SH2-103`, `SH2-181`).
    pub dxt4_texture_ids: std::collections::HashSet<u32>,
    /// Facial morph cluster targets (`n_clusters` at `base + 0x4C`, `12..=16` on high-LOD cutscene models).
    pub clusters: Vec<ModelClusterTarget>,
}

impl ModelFile {
    /// Returns `true` when `tex_id` is tagged as a `DXT4` grime-glass texture (`SH2-103`).
    #[inline]
    #[must_use]
    pub fn is_dxt4_texture(&self, tex_id: u32) -> bool {
        self.dxt4_texture_ids.contains(&tex_id)
            || self
                .textures
                .get(&tex_id)
                .is_some_and(ModelTexture::is_dxt4)
    }
    /// Applies facial morph cluster weights (`clani.c` / `model3_cluster_n.c::ApplyCluster`) into
    /// `out_positions` with zero heap allocations.
    ///
    /// First copies the base bind-pose [`ModelVertices::positions`] into `out_positions`, then
    /// accumulates `weight * delta_bind` for every active cluster.
    pub fn apply_cluster_weights_into(&self, weights: &[f32], out_positions: &mut Vec<[f32; 3]>) {
        let base_pos = &self.vertices.positions;
        out_positions.clear();
        out_positions.extend_from_slice(base_pos);

        if self.clusters.is_empty() || weights.is_empty() {
            return;
        }

        for (cluster, &w) in self.clusters.iter().zip(weights.iter()) {
            if w.abs() < 1e-6 {
                continue;
            }
            for d in &cluster.deltas {
                let vi = d.vertex_index as usize;
                if let Some(p) = out_positions.get_mut(vi) {
                    p[0] += w * d.delta_bind[0];
                    p[1] += w * d.delta_bind[1];
                    p[2] += w * d.delta_bind[2];
                }
            }
        }
    }
}

/// Returns the canonical companion `.mdl` path that provides the embedded texture container
/// for `no_tex = 1` mirror/reflection or untextured character model variants.
///
/// On the PS2 (`SLUS_202.28`), reflection models (`ragl.mdl`, `rhhh_edi.mdl`, `rlau.mdl`, `rmry.mdl`)
/// and untextured cutscene variants (`hhh_edi_notex.mdl`) set `no_tex = 1` in their 64-byte file header
/// and bind the already-resident GS VRAM textures uploaded by their primary character `.mdl`.
pub fn companion_texture_mdl_path(mdl_rel_path: &str) -> Option<&'static str> {
    let normalized = mdl_rel_path.replace('\\', "/");
    let file_name = normalized.rsplit('/').next().unwrap_or(mdl_rel_path);
    match file_name {
        "ragl.mdl" => Some("data/chr/agl/agl.mdl"),
        "rhhh_edi.mdl" | "hhh_edi_notex.mdl" => Some("data/chr/edi/hhh_edi.mdl"),
        "rlau.mdl" => Some("data/chr/lau/lau.mdl"),
        "rmry.mdl" => Some("data/chr/mry/mry.mdl"),
        "rmxx.mdl" => Some("data/chr/mxx/mxx.mdl"),
        "rhhh_jms.mdl" | "hhh_jms_notex.mdl" => Some("data/chr/jms/hhh_jms.mdl"),
        "rhhl_jms.mdl" | "hhl_jms_notex.mdl" => Some("data/chr/jms/hhl_jms.mdl"),
        "rhll_jms.mdl" | "hll_jms_notex.mdl" => Some("data/chr/jms/hll_jms.mdl"),
        "rlll_jms.mdl" | "lll_jms_notex.mdl" => Some("data/chr/jms/lll_jms.mdl"),
        "rhhh_mar.mdl" | "hhh_mar_notex.mdl" | "rhhh_mar_notex.mdl" => {
            Some("data/chr/mar/hhh_mar.mdl")
        }
        "rlll_mar.mdl" => Some("data/chr/mar/lll_mar.mdl"),
        "rlxx_mar.mdl" | "rlxx_mar_notex.mdl" => Some("data/chr2/mar/lxx_mar.mdl"),
        _ => None,
    }
}

#[cfg(test)]
mod tests;
