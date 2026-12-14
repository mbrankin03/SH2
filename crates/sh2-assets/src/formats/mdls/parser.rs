use super::{ModelFile, ModelPrimitive, ModelTexture, ModelVertices, MDL_MAGIC};
use crate::error::AssetError;
use crate::formats::binary::{read_f32, read_i16, read_u16, read_u32};
use std::collections::HashMap;

/// Parses a Silent Hill 2 character model file (`.mdl` / `.mdls`) from raw bytes.
///
/// # Errors
/// Returns [`AssetError::InvalidMagic`] if model header magic `0x03 0x00 0xFF 0xFF` is not found,
/// or [`AssetError::BufferUnderflow`] if byte slices exceed the buffer length.
pub fn parse_mdl(data: &[u8]) -> Result<ModelFile, AssetError> {
    if data.len() < 68 {
        return Err(AssetError::BufferUnderflow {
            required: 68,
            available: data.len(),
        });
    }

    let no_tex = data[0];
    let chara_id = read_u32(data, 4)?;
    let tex_ofs_w3 = read_u32(data, 12)? as usize;
    let tex_ofs_w2 = read_u32(data, 8)? as usize;
    let tex_ofs = if tex_ofs_w3 + 4 <= data.len()
        && data[tex_ofs_w3..tex_ofs_w3 + 4] == crate::formats::texture::TEX_MAGIC_BYTES
    {
        tex_ofs_w3
    } else if tex_ofs_w2 + 4 <= data.len()
        && data[tex_ofs_w2..tex_ofs_w2 + 4] == crate::formats::texture::TEX_MAGIC_BYTES
    {
        tex_ofs_w2
    } else if tex_ofs_w3 > 0 && tex_ofs_w3 < data.len() {
        tex_ofs_w3
    } else {
        tex_ofs_w2
    };
    let mdl_ofs = read_u32(data, 16)? as usize;

    let base = if mdl_ofs != 0 { mdl_ofs } else { 64 };
    if base + 56 > data.len() {
        return Err(AssetError::BufferUnderflow {
            required: base + 56,
            available: data.len(),
        });
    }

    if data[base..base + 4] != MDL_MAGIC {
        return Err(AssetError::InvalidMagic {
            expected: &MDL_MAGIC,
            found: data[base..base + 4].to_vec(),
        });
    }

    // Read header offsets
    let bone_count = read_u32(data, base + 12)? as usize;
    let pairs_count = read_u32(data, base + 20)? as usize;
    let pairs_ofs = read_u32(data, base + 24)? as usize;
    let prim_count = read_u32(data, base + 32)? as usize;
    let prim_ofs = read_u32(data, base + 36)? as usize;
    let vertex_count = read_u32(data, base + 128)? as usize;
    let vertex_ofs = read_u32(data, base + 132)? as usize;
    let tri_ofs = read_u32(data, base + 144)? as usize;

    // 1. Bone hierarchy (parents)
    let skel_ofs = read_u32(data, base + 16)? as usize;
    let mut parents = Vec::with_capacity(bone_count);
    let s_start = base + skel_ofs;
    if s_start + bone_count <= data.len() {
        parents.extend_from_slice(&data[s_start..s_start + bone_count]);
    } else {
        parents.resize(bone_count, 255);
    }

    // 2. Initial bind matrices (stored column-major on disk, transposed to row-major in memory)
    let init_ofs = read_u32(data, base + 8)? as usize;
    let mat_ofs = base + init_ofs;
    let mut initial_matrices = Vec::with_capacity(bone_count);
    for b in 0..bone_count {
        let mo = mat_ofs + b * 64;
        if mo + 64 <= data.len() {
            let mut m = [[0.0f32; 4]; 4];
            #[allow(clippy::needless_range_loop)]
            for col in 0..4 {
                for row in 0..4 {
                    m[row][col] = read_f32(data, mo + (col * 4 + row) * 4)?;
                }
            }
            initial_matrices.push(m);
        } else {
            // Identity fallback if truncated
            let mut id = [[0.0f32; 4]; 4];
            id[0][0] = 1.0;
            id[1][1] = 1.0;
            id[2][2] = 1.0;
            id[3][3] = 1.0;
            initial_matrices.push(id);
        }
    }

    // 3. Bone pairs for blending
    let mut pairs = Vec::with_capacity(pairs_count);
    let po = base + pairs_ofs;
    for i in 0..pairs_count {
        let entry = po + i * 2;
        if entry + 2 <= data.len() {
            pairs.push((data[entry], data[entry + 1]));
        }
    }

    // 3b. Pre-computed bone-pair offset matrices (`pcms_ofs` at `base + 0x1C`, `pairs_count * 64`
    // bytes; `SLUS_202.28` `model3_vu0_n.c` `0x001297a0:330-335`) & texture mapping metadata.
    let pcms_ofs = read_u32(data, base + 28)? as usize;
    let tex_blocks_count = read_u32(data, base + 48)? as usize;
    let tex_id_count = read_u32(data, base + 56)? as usize;

    let mut pair_matrices = Vec::with_capacity(pairs_count);
    for i in 0..pairs_count {
        let mo = base + pcms_ofs + i * 64;
        if mo + 64 <= data.len() {
            let mut m = [[0.0f32; 4]; 4];
            #[allow(clippy::needless_range_loop)]
            for col in 0..4 {
                for row in 0..4 {
                    m[row][col] = read_f32(data, mo + (col * 4 + row) * 4)?;
                }
            }
            pair_matrices.push(m);
        }
    }

    let mut meta = base + pcms_ofs + 64 * pairs_count;
    let mut main_texture_ids = Vec::with_capacity(tex_blocks_count);
    if meta + 4 * tex_blocks_count <= data.len() {
        for _ in 0..tex_blocks_count {
            main_texture_ids.push(read_u32(data, meta)?);
            meta += 4;
        }
    }
    if !tex_blocks_count.is_multiple_of(4) {
        meta += 16 - (4 * tex_blocks_count) % 16;
    }
    let mut texture_pairs: Vec<(u32, u32)> = Vec::with_capacity(tex_id_count);
    if meta + 8 * tex_id_count <= data.len() {
        for _ in 0..tex_id_count {
            let block_idx = read_u32(data, meta)?;
            let sprite_id = read_u32(data, meta + 4)?;
            texture_pairs.push((block_idx, sprite_id));
            meta += 8;
        }
    }

    // 4. Primitive descriptors
    let mut primitives = Vec::with_capacity(prim_count);
    let mut p = base + prim_ofs;
    for _ in 0..prim_count {
        if p + 4 > data.len() {
            break;
        }
        let size = read_u32(data, p)? as usize;
        let h = p + 4;
        if h + 124 > data.len() {
            break;
        }

        let bcount = read_u32(data, h + 4)? as usize;
        let pcount = read_u32(data, h + 12)? as usize;
        let pofs = read_u32(data, h + 16)? as usize;
        let tcount = read_u32(data, h + 20)? as usize;
        let tofs = read_u32(data, h + 24)? as usize;

        let mtype = data[h + 32];
        let pose = data[h + 34];
        // `MakeSpecularPacket` (`0x0012d090` line 532) reads `*(char *)(part + 0x44)` (`u8`) for
        // backface culling; `h + 37` (`+0x45`) is the separate `envmap_coeff` byte.
        let cull = u32::from(data[h + 36]);
        let envmap_coeff = data[h + 37];
        let specular_scale = read_f32(data, h + 48)?;

        let diffuse = [
            read_f32(data, h + 64)?,
            read_f32(data, h + 68)?,
            read_f32(data, h + 72)?,
        ];
        let ambient = [
            read_f32(data, h + 80)?,
            read_f32(data, h + 84)?,
            read_f32(data, h + 88)?,
        ];
        let specular = [
            read_f32(data, h + 96)?,
            read_f32(data, h + 100)?,
            read_f32(data, h + 104)?,
        ];
        let start = read_u32(data, h + 112)? as usize;
        let length = read_u32(data, h + 116)? as usize;

        let mut bones = Vec::with_capacity(bcount);
        for b in 0..bcount {
            bones.push(read_u16(data, h + 124 + b * 2)?);
        }

        let mut pidx = Vec::with_capacity(pcount);
        if pcount > 0 && p + pofs + pcount * 2 <= data.len() {
            for k in 0..pcount {
                pidx.push(read_u16(data, p + pofs + k * 2)?);
            }
        }

        let tidx = if tcount > 0 && p + tofs + 2 <= data.len() {
            let raw_idx = read_u16(data, p + tofs)? as usize;
            if raw_idx < texture_pairs.len() {
                let (block_idx, _sid) = texture_pairs[raw_idx];
                if (block_idx as usize) < main_texture_ids.len() {
                    main_texture_ids[block_idx as usize] as u16
                } else {
                    raw_idx as u16
                }
            } else {
                raw_idx as u16
            }
        } else {
            0
        };

        primitives.push(ModelPrimitive {
            bone_indices: bones,
            pair_indices: pidx,
            texture_index: tidx,
            start,
            length,
            pose_index: pose,
            material_type: mtype,
            backface_culling: cull,
            diffuse,
            ambient,
            specular,
            specular_scale,
            envmap_coeff,
            is_transparent: false,
        });

        p += size;
    }

    // 5. Shared triangle strip index list
    let tprim_count = read_u32(data, base + 40)? as usize;
    let tprim_ofs = read_u32(data, base + 44)? as usize;
    let mut end_idx = if vertex_ofs > tri_ofs {
        vertex_ofs
    } else {
        data.len() - base
    };
    if tprim_count > 0 && tprim_ofs > tri_ofs && tprim_ofs < end_idx {
        end_idx = tprim_ofs;
    }
    let strip_len_bytes = end_idx.saturating_sub(tri_ofs);
    let num_strips = strip_len_bytes / 2;
    let mut strip_indices = Vec::with_capacity(num_strips);
    let s_start = base + tri_ofs;
    for i in 0..num_strips {
        if s_start + (i + 1) * 2 <= data.len() {
            strip_indices.push(read_u16(data, s_start + i * 2)?);
        }
    }

    // 6. Opaque vertices (0x30 bytes per vertex)
    let mut vertices = ModelVertices::default();
    let v_start = base + vertex_ofs;
    let stride = 0x30;
    if v_start + vertex_count * stride <= data.len() {
        vertices.positions.reserve(vertex_count);
        vertices.uvs.reserve(vertex_count);
        vertices.normals.reserve(vertex_count);
        vertices.bone_indices.reserve(vertex_count);
        vertices.weights.reserve(vertex_count);

        for i in 0..vertex_count {
            let vo = v_start + i * stride;
            let px = read_f32(data, vo)?;
            let py = read_f32(data, vo + 4)?;
            let pz = read_f32(data, vo + 8)?;
            vertices.positions.push([px, py, pz]);

            let w0 = read_f32(data, vo + 12)?;
            let w1 = read_f32(data, vo + 16)?;
            let w2 = read_f32(data, vo + 20)?;
            let w3 = read_f32(data, vo + 24)?;
            vertices.weights.push([w0, w1, w2, w3]);

            let nx = (read_i16(data, vo + 28)? as f32) / -32768.0;
            let ny = (read_i16(data, vo + 30)? as f32) / -32768.0;
            let nz = (read_i16(data, vo + 32)? as f32) / -32768.0;
            vertices.normals.push([nx, ny, nz]);

            let u = read_f32(data, vo + 36)?;
            let v = read_f32(data, vo + 40)?;
            vertices.uvs.push([u, v]);

            let b0 = data[vo + 44] as u16;
            let b1 = data[vo + 45] as u16;
            let b2 = data[vo + 46] as u16;
            let b3 = data[vo + 47] as u16;
            vertices.bone_indices.push([b0, b1, b2, b3]);
        }
    }

    // 7. Map vertices to owning primitives using non-degenerate triangle indices
    // to resolve global skeleton bone indices and model-space bind positions
    if !strip_indices.is_empty() && !primitives.is_empty() && !vertices.positions.is_empty() {
        let mut owner = vec![usize::MAX; vertex_count];

        for (k, pr) in primitives.iter().enumerate() {
            let start = pr.start;
            let end = (pr.start + pr.length).min(strip_indices.len());
            if start + 2 < end {
                let slice = &strip_indices[start..end];
                for i in 0..slice.len().saturating_sub(2) {
                    let x = slice[i] as usize;
                    let y = slice[i + 1] as usize;
                    let z = slice[i + 2] as usize;
                    if x == y || y == z || x == z {
                        continue;
                    }
                    for v in [x, y, z] {
                        if v < vertex_count {
                            owner[v] = k;
                        }
                    }
                }
            }
        }

        // Fallback for any vertex referenced only by degenerate strip connectors
        for (k, pr) in primitives.iter().enumerate() {
            let start = pr.start;
            let end = (pr.start + pr.length).min(strip_indices.len());
            if start < end {
                for &idx in &strip_indices[start..end] {
                    let v = idx as usize;
                    if v < vertex_count && owner[v] == usize::MAX {
                        owner[v] = k;
                    }
                }
            }
        }

        // Resolve local bone indices to global skeleton bone indices and normalize weights
        for (i, &k) in owner.iter().enumerate().take(vertex_count) {
            if k == usize::MAX {
                continue;
            }
            let pr = &primitives[k];
            let raw_b = vertices.bone_indices[i];
            let mut resolved_b = [0u16; 4];

            // Primary bone
            let b0_local = raw_b[0] as usize;
            let b0 = if b0_local < pr.bone_indices.len() {
                pr.bone_indices[b0_local]
            } else {
                0
            };
            resolved_b[0] = b0;

            // Secondary bones from bone pairs
            for j in 1..4 {
                let x = raw_b[j] as usize;
                let mut valid_pair = false;
                if x != 0 && x != 255 && vertices.weights[i][j] > 0.0 && x >= pr.bone_indices.len()
                {
                    let pi = x - pr.bone_indices.len();
                    if pi < pr.pair_indices.len() {
                        let pair_idx = pr.pair_indices[pi] as usize;
                        if pair_idx < pairs.len() {
                            resolved_b[j] = pairs[pair_idx].1 as u16;
                            valid_pair = true;
                        }
                    }
                }
                if !valid_pair {
                    vertices.weights[i][j] = 0.0;
                    resolved_b[j] = b0;
                }
            }

            vertices.bone_indices[i] = resolved_b;

            // Transform raw vertex position and normal from bone-local space into model bind space (M @ p)
            if (b0 as usize) < initial_matrices.len() {
                let m = &initial_matrices[b0 as usize];
                let p = vertices.positions[i];
                let mx = m[0][0] * p[0] + m[0][1] * p[1] + m[0][2] * p[2] + m[0][3];
                let my = m[1][0] * p[0] + m[1][1] * p[1] + m[1][2] * p[2] + m[1][3];
                let mz = m[2][0] * p[0] + m[2][1] * p[1] + m[2][2] * p[2] + m[2][3];
                vertices.positions[i] = [mx, my, mz];

                let n = vertices.normals[i];
                let nx = m[0][0] * n[0] + m[0][1] * n[1] + m[0][2] * n[2];
                let ny = m[1][0] * n[0] + m[1][1] * n[1] + m[1][2] * n[2];
                let nz = m[2][0] * n[0] + m[2][1] * n[1] + m[2][2] * n[2];
                let len = (nx * nx + ny * ny + nz * nz).sqrt();
                if len > 0.0001 {
                    vertices.normals[i] = [nx / len, ny / len, nz / len];
                }
            }

            // Normalize weights
            let w = vertices.weights[i];
            let sum = w[0] + w[1] + w[2] + w[3];
            if sum > 0.0 {
                let inv = 1.0 / sum;
                vertices.weights[i] = [w[0] * inv, w[1] * inv, w[2] * inv, w[3] * inv];
            } else {
                vertices.weights[i] = [1.0, 0.0, 0.0, 0.0];
            }
        }
    }

    // 7b. Transparent primitives (`tprim_count`) and transparent vertices (`tvertex_count`, stride 0x48)
    super::transparent::parse_transparent_geometry(
        data,
        base,
        bone_count,
        vertex_count,
        tprim_count,
        tprim_ofs,
        &pairs,
        &initial_matrices,
        &main_texture_ids,
        &texture_pairs,
        &mut primitives,
        &mut strip_indices,
        &mut vertices,
    )?;

    // 8. Facial morph cluster targets (`model3_cluster_n.c`: `base + 0x44..0x54`, `base + 0x98..0xA4`)
    let clusters = super::transparent::parse_facial_clusters(
        data,
        base,
        vertex_count,
        &initial_matrices,
        &vertices,
    )?;

    // 9. Embedded textures (parse 0x19990901 container if present at tex_ofs)
    let mut textures = HashMap::new();
    if no_tex == 0 && tex_ofs != 0 && tex_ofs + 16 <= data.len() {
        if let Ok(container_texs) = crate::formats::texture::parse_texture_container(data, tex_ofs)
        {
            for ctex in container_texs {
                let kind = if !ctex.is_compressed {
                    if ctex.format == 8 {
                        8 // Uncompressed 8-bit paletted
                    } else {
                        0 // Uncompressed 32-bit BGRA8 (`fmt == 0x20`)
                    }
                } else {
                    match ctex.format {
                        0 => 1,
                        1 | 2 => 3,
                        3 => ModelTexture::KIND_DXT4,
                        4 => 5,
                        _ => 3,
                    }
                };
                textures.entry(ctex.id).or_insert(ModelTexture {
                    id: ctex.id,
                    width: ctex.width,
                    height: ctex.height,
                    kind,
                    data: ctex.data,
                });
            }
        }
    }

    let dxt4_texture_ids: std::collections::HashSet<u32> = textures
        .iter()
        .filter_map(|(&tid, tex)| tex.is_dxt4().then_some(tid))
        .collect();

    let inv_initial_matrices = initial_matrices
        .iter()
        .map(|m| crate::formats::anm::mat4_inverse(*m))
        .collect();

    Ok(ModelFile {
        chara_id,
        bone_count,
        parents,
        initial_matrices,
        inv_initial_matrices,
        pairs,
        pair_matrices,
        primitives,
        strip_indices,
        vertices,
        textures,
        dxt4_texture_ids,
        clusters,
    })
}
