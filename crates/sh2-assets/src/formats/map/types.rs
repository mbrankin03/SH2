//! Material, texture, vertex section, and mesh batch data structures for `.map` files.

use crate::error::AssetError;
use crate::formats::dxt::decode_dxt;

/// Surface material definition applied to geometry batches.
///
/// Corresponds to the 16-byte material records at the end of PC `.map` (`0x20010510`) geometry
/// subfiles, parsed by `sh2pc.exe` `FUN_005b3e50` (`0x005b3e50`) into 20-byte runtime material
/// records.
///
/// ### PS2 Prototype vs PC Retail Format Note
/// On PS2 (`SLUS_202.28` `sh2gfw_parse_HEAD` `0x00180800` / `sh2gfw_Geom_MakePacket` `0x0017f980`),
/// `.map` files store pre-compiled GS/VU1 GIF packets where untextured primitives set `PRIM.TME = 0`
/// and carry flat/vertex RGBA directly. For the PC port (`sh2pc.exe`), Creature Labs converted this
/// into an explicit 16-byte `MapMaterial` table where `texture_id == 0` binds `NULL` (`SetTexture(0, 0)`
/// in `FUN_005b4940` `0x005b4940`) and `color` (`D3DCOLOR` `0xAARRGGBB`) is uploaded via `FUN_005b2190`
/// (`0x005b2190`) into vertex shader constant `c26`.
#[derive(Debug, Clone, PartialEq)]
pub struct MapMaterial {
    /// Rendering mode / shader flag (`u8` low byte indexes `DAT_008f0338` via `sh2pc.exe` `FUN_005b2d40` `0x005b2d40`).
    pub mode: u16,
    /// Texture ID looked up via `sh2pc.exe` `FUN_0045a2f0`; `0` denotes an untextured material (`IDirect3DTexture8* == NULL`).
    pub texture_id: u16,
    /// Diffuse tint stored in `D3DCOLOR` `0xAARRGGBB` layout (`sh2pc.exe` `FUN_005b2190` `0x005b2190`).
    pub color: u32,
    /// Specular/overlay tint stored in `D3DCOLOR` `0xAARRGGBB` layout (`sh2pc.exe` `FUN_005b2240` `0x005b2240`).
    pub overlay: u32,
    /// Specular reflection power exponent (`sh2pc.exe` `FUN_005b6300` LUT when non-zero).
    pub specularity: f32,
}

impl MapMaterial {
    /// Returns `true` when this material has no diffuse texture (`texture_id == 0`).
    ///
    /// Verified 1:1 against `sh2pc.exe` `FUN_005b3e50` (`0x005b3e50`) + `FUN_005b4940` (`0x005b4940`),
    /// where `texture_id == 0` yields `puVar1[2] = NULL` (`SetTexture(0, NULL)`).
    #[inline]
    #[must_use]
    pub const fn is_untextured(&self) -> bool {
        self.texture_id == 0
    }

    /// Returns `true` when this material's shader mode multiplies lit diffuse color by vertex
    /// shader constant `c26` ([`Self::color`]).
    ///
    /// Verified 1:1 against `sh2pc.exe` `FUN_005b2d40` (`0x005b2d40`) and the mode-to-shader table
    /// `DAT_008f0338` → `DAT_008f0280`:
    /// - `mode & 0xff` in `{1, 2, 6}` → `VS[5]` (`0x008ef230`) / `VS[7]` (`0x008efa10`):
    ///   `mul r3.xyz, r3.xyzz, c26.xyzz` + `add oD0.xyz, r3.xyzz, r3.xyzz` (**uses `c26`**).
    /// - `mode & 0xff == 0` → `VS[1]` (`0x008ef700`) / `VS[3]` (`0x008ef880`): `mov oD0, c14.wwww`
    ///   (`1.0`, **ignores `c26`**).
    /// - `mode & 0xff == 3` → `VS[2]` (`0x008ef7c0`) / `VS[4]` (`0x008ef940`): `mov oD0, v5`
    ///   (**ignores `c26`**).
    /// - `mode & 0xff` in `{4, 5, 7}` → `VS[6]` (`0x008ef490`) / `VS[8]` (`0x008efb68`):
    ///   `mul r4.xyz, v5.xyzz, c22.xyzz` (**ignores `c26`**, uses per-vertex color `v5`).
    #[inline]
    #[must_use]
    pub const fn uses_diffuse_color_constant(&self) -> bool {
        matches!(self.mode & 0xff, 1 | 2 | 6)
    }

    /// Unpacks [`Self::color`] (`D3DCOLOR` `0xAARRGGBB`) into `[R, G, B, 255]` bytes.
    ///
    /// Verified 1:1 against `sh2pc.exe` `FUN_005b2190` (`0x005b2190`), which extracts
    /// `R = (color >> 16) & 0xff`, `G = (color >> 8) & 0xff`, `B = color & 0xff` and forces `A = 1.0`.
    #[inline]
    #[must_use]
    pub const fn diffuse_rgba_u8(&self) -> [u8; 4] {
        [
            ((self.color >> 16) & 0xff) as u8,
            ((self.color >> 8) & 0xff) as u8,
            (self.color & 0xff) as u8,
            0xff,
        ]
    }

    /// Unpacks [`Self::color`] (`D3DCOLOR` `0xAARRGGBB`) into normalized `[R, G, B, 1.0]` floats.
    ///
    /// Exact 1:1 parity with `sh2pc.exe` `FUN_005b2190` (`0x005b2190`), which populates vertex
    /// shader constant `c26` (`_DAT_01db8880..0x01db888c`) using `* (1.0 / 255.0)` (`0.003921569`)
    /// for RGB and `1.0` (`0x3f800000`) for alpha.
    #[inline]
    #[must_use]
    pub fn diffuse_rgba_f32(&self) -> [f32; 4] {
        let [r, g, b, _] = self.diffuse_rgba_u8();
        [r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0, 1.0]
    }
}

/// An embedded texture stored inside a `.map` sub-file.
#[derive(Debug, Clone)]
pub struct MapTexture {
    /// Unique texture identifier referenced by material records.
    pub id: u32,
    /// Texture width in pixels.
    pub width: usize,
    /// Texture height in pixels.
    pub height: usize,
    /// Compression/pixel layout kind:
    /// - [`Self::KIND_BGRA8`] (`0`): Uncompressed 32-bit BGRA8
    /// - [`Self::KIND_DXT1`] (`1`): DXT1 (BC1)
    /// - [`Self::KIND_RGBA8`] (`2`): Uncompressed 32-bit RGBA8 (zero-swizzle path for 4K AI overrides)
    /// - [`Self::KIND_DXT3`] (`3`): DXT3 (BC2)
    /// - [`Self::KIND_DXT4`] (`4`): DXT4 (BC3; SH2:EE `FlashlightReflection.cpp:96-98` grime-glass marker)
    /// - [`Self::KIND_DXT5`] (`5`): DXT5 (BC3)
    pub kind: u8,
    /// Raw or compressed texture payload data.
    pub data: Vec<u8>,
}

impl MapTexture {
    /// Uncompressed 32-bit BGRA8 pixel layout (retail PC `.map` uncompressed sprite).
    pub const KIND_BGRA8: u8 = 0;
    /// DXT1 (BC1) 4x4 block-compressed format.
    pub const KIND_DXT1: u8 = 1;
    /// Uncompressed 32-bit RGBA8 pixel layout (zero-swizzle path for decoded 4K overrides, `SH2-181`).
    pub const KIND_RGBA8: u8 = 2;
    /// DXT3 (BC2) 4x4 block-compressed format.
    pub const KIND_DXT3: u8 = 3;
    /// DXT4 (BC3) 4x4 block-compressed format used by SH2:EE (`FlashlightReflection.cpp:96-98`)
    /// to tag grimy window glass textures whose alpha channel stores the specular roughness mask (`1 - a`).
    pub const KIND_DXT4: u8 = 4;
    /// DXT5 (BC3) 4x4 block-compressed format.
    pub const KIND_DXT5: u8 = 5;

    /// Returns `true` when this texture is tagged as `DXT4` (`fmt == 3` in `.map` headers),
    /// matching `D3DFMT_DXT4` in SH2:EE `FlashlightReflection.cpp:98` (`SH2-103`).
    #[inline]
    #[must_use]
    pub const fn is_dxt4(&self) -> bool {
        self.kind == Self::KIND_DXT4
    }

    /// Decodes the texture payload into an uncompressed RGBA8 byte buffer.
    pub fn to_rgba(&self) -> Result<Vec<u8>, AssetError> {
        if self.kind == Self::KIND_RGBA8 {
            let exp_len = self.width * self.height * 4;
            if self.data.len() < exp_len {
                return Err(AssetError::BufferUnderflow {
                    required: exp_len,
                    available: self.data.len(),
                });
            }
            return Ok(self.data[..exp_len].to_vec());
        }
        if self.kind == Self::KIND_BGRA8 {
            let exp_len = self.width * self.height * 4;
            if self.data.len() < exp_len {
                return Err(AssetError::BufferUnderflow {
                    required: exp_len,
                    available: self.data.len(),
                });
            }
            let mut rgba = vec![0u8; exp_len];
            let (src_chunks, _) = self.data[..exp_len].as_chunks::<4>();
            let (dst_chunks, _) = rgba.as_chunks_mut::<4>();
            for (src, dst) in src_chunks.iter().zip(dst_chunks.iter_mut()) {
                dst[0] = src[2]; // R
                dst[1] = src[1]; // G
                dst[2] = src[0]; // B
                dst[3] = src[3]; // A
            }
            return Ok(rgba);
        }
        decode_dxt(&self.data, self.width, self.height, self.kind)
    }

    /// Returns `true` when every texel in this texture has `alpha == 255` (100% opaque, zero
    /// cutout or semi-transparent pixels) (`SH2-243`).
    #[must_use]
    pub fn is_fully_opaque(&self) -> bool {
        if self.width == 0 || self.height == 0 {
            return false;
        }
        match self.kind {
            Self::KIND_DXT1 => {
                if crate::formats::dxt::is_opaque_bc1_blocks(&self.data) {
                    return true;
                }
                self.to_rgba()
                    .is_ok_and(|rgba| rgba.as_chunks::<4>().0.iter().all(|px| px[3] == 255))
            }
            Self::KIND_RGBA8 | Self::KIND_BGRA8 => {
                let exp_len = self.width.saturating_mul(self.height).saturating_mul(4);
                self.data.len() >= exp_len
                    && self.data[..exp_len]
                        .as_chunks::<4>()
                        .0
                        .iter()
                        .all(|px| px[3] == 255)
            }
            _ => self
                .to_rgba()
                .is_ok_and(|rgba| rgba.as_chunks::<4>().0.iter().all(|px| px[3] == 255)),
        }
    }

    /// Sanitizes every texel's alpha channel to `255` (opaque) in-place without degrading RGB
    /// (`SH2-243`).
    ///
    /// Used when an HD override (`sh2e/` or `Ai4kMaster`) replaces a base retail `.map` texture
    /// that is strictly opaque (`is_fully_opaque() == true`), preventing DXT5 re-encode or AI
    /// upscale noise (`alpha == 0`) from tripping `sh2pc.exe`'s `D3DRS_ALPHATESTENABLE = 1,
    /// D3DCMP_GREATER, D3DRS_ALPHAREF = 0` (`FUN_005b4cc0` `0x005b4cc0`) and punching holes in
    /// solid geometry (such as `ap22.map` door `tid=1998`/`1999`).
    pub fn force_opaque_alpha(&mut self) {
        match self.kind {
            Self::KIND_DXT1 => {
                if !crate::formats::dxt::is_opaque_bc1_blocks(&self.data) {
                    if let Ok(mut rgba) = self.to_rgba() {
                        for px in rgba.as_chunks_mut::<4>().0 {
                            px[3] = 255;
                        }
                        self.kind = Self::KIND_RGBA8;
                        self.data = rgba;
                    }
                }
            }
            Self::KIND_DXT3 => {
                for chunk in self.data.as_chunks_mut::<16>().0 {
                    chunk[0..8].fill(0xFF);
                }
            }
            Self::KIND_DXT5 => {
                crate::formats::dxt::force_opaque_bc3_blocks(&mut self.data);
            }
            Self::KIND_DXT4 => {
                crate::formats::dxt::clamp_nonzero_bc3_alpha(&mut self.data);
            }
            Self::KIND_RGBA8 | Self::KIND_BGRA8 => {
                let exp_len = self
                    .width
                    .saturating_mul(self.height)
                    .saturating_mul(4)
                    .min(self.data.len());
                for px in self.data[..exp_len].as_chunks_mut::<4>().0 {
                    px[3] = 255;
                }
            }
            _ => {}
        }
    }

    /// Borrows the RGBA8 buffer directly when `kind == Self::KIND_RGBA8` (zero allocation and
    /// zero swizzle), or decodes into an owned `Vec<u8>` for BGRA8/DXT formats (`SH2-181`).
    pub fn to_rgba_cow(&self) -> Result<std::borrow::Cow<'_, [u8]>, AssetError> {
        if self.kind == Self::KIND_RGBA8 {
            let exp_len = self.width * self.height * 4;
            if self.data.len() < exp_len {
                return Err(AssetError::BufferUnderflow {
                    required: exp_len,
                    available: self.data.len(),
                });
            }
            return Ok(std::borrow::Cow::Borrowed(&self.data[..exp_len]));
        }
        self.to_rgba().map(std::borrow::Cow::Owned)
    }

    /// Consumes this [`MapTexture`] into an owned RGBA8 buffer without extra allocation for
    /// uncompressed RGBA8/BGRA8 payloads (`SH2-181`).
    pub fn into_rgba(mut self) -> Result<Vec<u8>, AssetError> {
        if self.kind == Self::KIND_RGBA8 {
            let exp_len = self.width * self.height * 4;
            if self.data.len() < exp_len {
                return Err(AssetError::BufferUnderflow {
                    required: exp_len,
                    available: self.data.len(),
                });
            }
            self.data.truncate(exp_len);
            return Ok(self.data);
        }
        if self.kind == Self::KIND_BGRA8 {
            let exp_len = self.width * self.height * 4;
            if self.data.len() < exp_len {
                return Err(AssetError::BufferUnderflow {
                    required: exp_len,
                    available: self.data.len(),
                });
            }
            self.data.truncate(exp_len);
            let (chunks, _) = self.data.as_chunks_mut::<4>();
            for px in chunks {
                px.swap(0, 2);
            }
            return Ok(self.data);
        }
        decode_dxt(&self.data, self.width, self.height, self.kind)
    }
}

/// Category of geometry determining render queue, depth writing, and sorting.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BatchGroup {
    /// Standard opaque geometry drawn with full depth testing and writing.
    Opaque,
    /// Alpha-blended geometry sorted back-to-front.
    Transparent,
    /// Coplanar decal surfaces (blood splatters, posters, floor markings).
    Decal,
}

/// A parsed section of vertex attributes before batching and draw call assembly.
#[derive(Debug, Clone, Default)]
pub struct VertexSection {
    /// Model-space vertex positions (X, Y, Z).
    pub positions: Vec<[f32; 3]>,
    /// Texture mapping coordinates (U, V).
    pub uvs: Vec<[f32; 2]>,
    /// Per-vertex RGBA colors (BGRA byte order remapped to RGBA).
    pub colors: Vec<[u8; 4]>,
    /// Surface normal vectors (X, Y, Z).
    pub normals: Vec<[f32; 3]>,
}

/// A pre-assembled GPU draw call containing vertices and triangle list indices.
///
/// All triangle strips, fans, and vertex sections have been converted into indexed
/// triangle lists ready for direct binding into a GPU pipeline (`wgpu::RenderPass`).
#[derive(Debug, Clone)]
pub struct MapBatch {
    /// Draw queue type (Opaque, Transparent, or Decal).
    pub group: BatchGroup,
    /// Index into `MapFile::materials`.
    pub material_index: usize,
    /// Sub-geometry identifier (part group in bits 8..15, variant in bits 0..7).
    pub geo_id: u16,
    /// Chunk culling AABB minimum corner `[min_x, min_y, min_z]` in world mm
    /// (`m + 0x00..0x0C` / `g + 0x00..0x0C`, passed to `sh2pc.exe` `FUN_005b65f0` via `FUN_005b4870` `0x005b4870`).
    pub bounds_min: [f32; 3],
    /// Chunk culling AABB maximum corner `[max_x, max_y, max_z]` in world mm
    /// (`m + 0x10..0x1C` / `g + 0x10..0x1C`, passed to `sh2pc.exe` `FUN_005b65f0` via `FUN_005b4870` `0x005b4870`).
    pub bounds_max: [f32; 3],
    /// Vertex positions (X, Y, Z).
    pub positions: Vec<[f32; 3]>,
    /// Texture coordinates (U, V).
    pub uvs: Vec<[f32; 2]>,
    /// Vertex colors in RGBA8 order.
    pub colors: Vec<[u8; 4]>,
    /// Vertex surface normals.
    pub normals: Vec<[f32; 3]>,
    /// Triangle list index buffer indexing into `positions`, `uvs`, `colors`, and `normals`.
    pub indices: Vec<u32>,
}

/// Interleaved vertex format matching modern GPU vertex layout (`MapVertex`, 52 bytes).
#[derive(Debug, Clone, Copy, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
#[repr(C)]
pub struct MapVertex {
    pub position: [f32; 3],
    pub normal: [f32; 3],
    pub uv: [f32; 2],
    pub color: [f32; 4],
    /// Low byte of [`MapMaterial::mode`] (`mode & 0xff`, `sh2pc.exe` `FUN_005b2d40` `0x005b2d40` /
    /// `DAT_008f0338`) selecting the exact `VS[1..8]` (`0x008ef230..0x008efb68`) lighting equation:
    /// - `0`: unlit fullbright (`VS[1]`/`VS[3]`: `oD0 = 1.0`)
    /// - `3`: unlit vertex color (`VS[2]`/`VS[4]`: `oD0 = v5`)
    /// - `1, 2, 6`: lit diffuse + `c19` room ambient (`VS[5]`/`VS[7]`)
    /// - `4, 5, 7`: lit diffuse + `c21`/`c20` + additive baked vertex radiance `v5 * c22` (`VS[6]`/`VS[8]`)
    pub shader_mode: u32,
}

impl MapBatch {
    /// Returns the sub-room / part-group offset encoded in the upper byte of `geo_id` (`geo_id >> 8`).
    ///
    /// Verified 1:1 against `sh2pc.exe` `0x5b47a0` (`movzx ecx, byte ptr [eax + 0x2]`), where
    /// multi-room indoor `.map` containers (e.g. `ap42.map`, `rr91.map`) store `0..=3` to match
    /// `target_room_id - loaded_map_base_room_id`.
    #[inline]
    #[must_use]
    pub const fn part_group(&self) -> u8 {
        (self.geo_id >> 8) as u8
    }

    /// Returns the 1-based switchable variant index encoded in the low byte of `geo_id` (`geo_id & 0xff`).
    ///
    /// - `0`: Base static room geometry (always visible regardless of display control bitmask).
    /// - `1..=16`: Switchable variant controlled by bit `1u16 << (variant - 1)` from
    ///   `EvDispControlModelEntry` (`SLUS_202.28` `0x001ad560` / `sh2pc.exe` `0x4a2f10`).
    #[inline]
    #[must_use]
    pub const fn variant_index(&self) -> u8 {
        (self.geo_id & 0xff) as u8
    }

    /// Evaluates whether this batch is visible under the given 16-bit display control `bitmask`
    /// for its [`Self::part_group`].
    ///
    /// Exact 1:1 parity with `sh2pc.exe` `0x5b47a8..0x5b47c8`:
    /// - `variant_index == 0` is always visible.
    /// - `variant_index in 1..=16` is visible iff `(bitmask & (1u16 << (variant_index - 1))) != 0`.
    #[inline]
    #[must_use]
    pub const fn is_visible_for_mask(&self, bitmask: u16) -> bool {
        let variant = self.variant_index();
        if variant == 0 {
            return true;
        }
        let bit = variant - 1;
        if bit >= 16 {
            return false;
        }
        (bitmask & (1u16 << bit)) != 0
    }

    /// Converts parallel vertex attributes (`positions`, `normals`, `uvs`, `colors`) into interleaved [`MapVertex`] structs for direct GPU consumption.
    pub fn interleaved_vertices(&self) -> Vec<MapVertex> {
        self.interleaved_vertices_for_material(None)
    }

    /// Converts parallel vertex attributes into interleaved [`MapVertex`] structs, modulating vertex
    /// RGB by [`MapMaterial::diffuse_rgba_f32`] whenever `material`'s shader mode consumes constant
    /// `c26` ([`MapMaterial::uses_diffuse_color_constant`], `mode & 0xff` in `{1, 2, 6}`).
    ///
    /// Verified 1:1 against `sh2pc.exe` `FUN_005b4940` (`0x005b4940`, `sh2pc_005b0000.c:2243`),
    /// `FUN_005b2190` (`0x005b2190`), `FUN_005b2d40` (`0x005b2d40`), and `VS[1..8]`
    /// (`0x008ef230..0x008efb68`):
    /// - `FUN_005b4940` unconditionally uploads `material.color` (`D3DCOLOR` `0xAARRGGBB`) into `c26`
    ///   for both textured and untextured materials (`c26.w = 1.0`, preserving vertex alpha).
    /// - `VS[5]` (`0x008ef230`) / `VS[7]` (`0x008efa10`, `mode & 0xff` in `{1, 2, 6}`) compute
    ///   `mul r3.xyz, r3.xyzz, c26.xyzz` + `add oD0.xyz, r3.xyzz, r3.xyzz` (`2.0 * r3`), matching
    ///   `sh2-renderer`'s `geometry.wgsl` `VS[5]`/`VS[7]` path (`r3 * in.color.rgb` followed by
    ///   `clamp(r3 * 2.0, 0.0, 1.0)`).
    /// - Modes `0, 3, 4, 5, 7` (`VS[1..4, 6, 8]`) ignore `c26` (many retail `.map` files store
    ///   `color = 0xff000000` on `mode 0` fullbright and `mode 4` vertex-colored batches).
    pub fn interleaved_vertices_for_material(
        &self,
        material: Option<&MapMaterial>,
    ) -> Vec<MapVertex> {
        let mat_rgb = material
            .filter(|m| m.uses_diffuse_color_constant())
            .map(|m| {
                let [r, g, b, _] = m.diffuse_rgba_f32();
                [r, g, b]
            })
            .unwrap_or([1.0, 1.0, 1.0]);

        let shader_mode = material.map_or(1u32, |m| u32::from(m.mode & 0xff));
        let count = self.positions.len();
        let mut out = Vec::with_capacity(count);
        for i in 0..count {
            let pos = self.positions[i];
            let norm = self.normals.get(i).copied().unwrap_or([0.0, 1.0, 0.0]);
            let uv = self.uvs.get(i).copied().unwrap_or([0.0, 0.0]);
            let c = self.colors.get(i).copied().unwrap_or([255, 255, 255, 255]);
            let col = [
                (c[0] as f32 / 255.0) * mat_rgb[0],
                (c[1] as f32 / 255.0) * mat_rgb[1],
                (c[2] as f32 / 255.0) * mat_rgb[2],
                c[3] as f32 / 255.0,
            ];
            out.push(MapVertex {
                position: pos,
                normal: norm,
                uv,
                color: col,
                shader_mode,
            });
        }
        out
    }
}
