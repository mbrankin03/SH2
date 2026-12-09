//! Geometry sub-file (type 1) binary parser: mesh groups, decals, vertex sections, and batches.

use super::types::{BatchGroup, MapBatch, MapMaterial, VertexSection};
use super::MapFile;
use crate::error::AssetError;
use crate::formats::binary::{read_f32, read_u16, read_u32};
use std::collections::HashMap;

/// Parses sub-file type 1: geometry headers, mesh groups, vertex sections, and material records.
pub(super) fn parse_geometry_subfile(
    data: &[u8],
    body: usize,
    map: &mut MapFile,
) -> Result<(), AssetError> {
    if body + 16 > data.len() {
        return Err(AssetError::BufferUnderflow {
            required: body + 16,
            available: data.len(),
        });
    }

    let geo_count = read_u32(data, body + 4)? as usize;
    let geo_size = read_u32(data, body + 8)? as usize;
    let mat_count = read_u32(data, body + 12)? as usize;

    let mut g = body + 16;
    for _ in 0..geo_count {
        if g + 20 > data.len() {
            return Err(AssetError::BufferUnderflow {
                required: g + 20,
                available: data.len(),
            });
        }

        let geo_id = read_u32(data, g)? as u16;
        let size = read_u32(data, g + 4)? as usize;
        let o_ofs = read_u32(data, g + 8)? as usize;
        let t_ofs = read_u32(data, g + 12)? as usize;
        let d_ofs = read_u32(data, g + 16)? as usize;

        let first_batch_idx = map.batches.len();

        if o_ofs != 0 {
            parse_mesh_group(data, g + o_ofs, BatchGroup::Opaque, map)?;
        }
        if t_ofs != 0 {
            parse_mesh_group(data, g + t_ofs, BatchGroup::Transparent, map)?;
        }
        if d_ofs != 0 {
            parse_decals(data, g + d_ofs, map)?;
        }

        // Tag all batches generated from this geometry node with its geo_id
        for batch in &mut map.batches[first_batch_idx..] {
            batch.geo_id = geo_id;
        }

        g += size;
    }

    let mp = body + geo_size;
    if mp + mat_count * 16 > data.len() {
        return Err(AssetError::BufferUnderflow {
            required: mp + mat_count * 16,
            available: data.len(),
        });
    }

    for i in 0..mat_count {
        let ofs = mp + 16 * i;
        let mode = read_u16(data, ofs)?;
        let texture_id = read_u16(data, ofs + 2)?;
        let color = read_u32(data, ofs + 4)?;
        let overlay = read_u32(data, ofs + 8)?;
        let specularity = read_f32(data, ofs + 12)?;

        map.materials.push(MapMaterial {
            mode,
            texture_id,
            color,
            overlay,
            specularity,
        });
    }

    Ok(())
}

/// Parses mesh chunks (opaque or transparent) and converts triangle strip primitives to triangle lists.
pub(super) fn parse_mesh_group(
    data: &[u8],
    base: usize,
    group: BatchGroup,
    map: &mut MapFile,
) -> Result<(), AssetError> {
    if base + 4 > data.len() {
        return Err(AssetError::BufferUnderflow {
            required: base + 4,
            available: data.len(),
        });
    }

    let count = read_u32(data, base)? as usize;
    for i in 0..count {
        let ofs = read_u32(data, base + 4 + i * 4)? as usize;
        let m = base + ofs;
        if m + 52 > data.len() {
            continue;
        }

        // Exact 32-byte chunk culling AABB (`m + 0x00..0x10` min vec4, `m + 0x10..0x20` max vec4;
        // `sh2pc.exe` `FUN_005b4870` `0x005b4870` -> `FUN_005b65f0` `0x005b65f0`).
        let bounds_min = [
            read_f32(data, m)?,
            read_f32(data, m + 4)?,
            read_f32(data, m + 8)?,
        ];
        let bounds_max = [
            read_f32(data, m + 16)?,
            read_f32(data, m + 20)?,
            read_f32(data, m + 24)?,
        ];

        let vtx_ofs = read_u32(data, m + 32)? as usize;
        let idx_ofs = read_u32(data, m + 36)? as usize;
        let idx_len = read_u32(data, m + 40)? as usize;
        let pg_count = read_u32(data, m + 48)? as usize;

        let num_indices = idx_len / 2;
        let idx_start = m + idx_ofs;
        if idx_start + idx_len > data.len() {
            continue;
        }

        let mut indices = Vec::with_capacity(num_indices);
        for k in 0..num_indices {
            indices.push(read_u16(data, idx_start + k * 2)? as u32);
        }

        let sections = parse_vertex_sections(data, m + vtx_ofs)?;

        let mut p = m + 52;
        let mut cursor = 0usize;

        let mut acc: HashMap<(usize, usize), Vec<u32>> = HashMap::new();

        for _ in 0..pg_count {
            if p + 12 > data.len() {
                break;
            }
            let material = read_u32(data, p)? as usize;
            let section = read_u32(data, p + 4)? as usize;
            let part_count = read_u32(data, p + 8)? as usize;
            p += 12;

            for _ in 0..part_count {
                if p + 8 > data.len() {
                    break;
                }
                // Exact `sh2pc.exe` `FUN_005b4940` (`0x005b4940`) 8-byte part entry layout:
                // - `+0..+2`: `u16` base count (`*puVar8`)
                // - `+2`: `u8` primitive-type index into `DAT_008f0378`
                //   (`0 => D3DPT_TRIANGLESTRIP [5]`, `1 => D3DPT_TRIANGLELIST [4]`)
                // - `+3`: `u8` index multiplier (`1` for strip, `3` for list)
                let strip_len = read_u16(data, p)? as usize;
                let prim_type_idx = data[p + 2];
                let index_mult = data[p + 3] as usize;
                p += 8;

                // `sh2pc.exe` `FUN_005b4940` (`0x005b4940`, `sh2pc_005b0000.c:2256-2261`) computes
                // `index_count = (uint)index_mult * (uint)strip_len` directly with no lower clamp.
                let n = strip_len * index_mult;
                let prim = match prim_type_idx {
                    1 => 3u8,
                    _ => 1u8,
                };

                if cursor + n <= indices.len() {
                    let sub_indices = &indices[cursor..cursor + n];
                    let target = acc.entry((material, section)).or_default();
                    strip_to_list_into(sub_indices, prim, target);
                }
                cursor += n;
            }
        }

        for ((material, section), tris) in acc {
            if !tris.is_empty() && section < sections.len() {
                collect_batch(
                    map,
                    group,
                    &sections[section],
                    material,
                    &tris,
                    bounds_min,
                    bounds_max,
                );
            }
        }
    }

    Ok(())
}

/// Parses decal geometry sections (billboards, splatters, and signs).
fn parse_decals(data: &[u8], base: usize, map: &mut MapFile) -> Result<(), AssetError> {
    if base + 4 > data.len() {
        return Err(AssetError::BufferUnderflow {
            required: base + 4,
            available: data.len(),
        });
    }

    let count = read_u32(data, base)? as usize;
    for i in 0..count {
        let ofs = read_u32(data, base + 4 + i * 4)? as usize;
        let g = base + ofs;
        if g + 48 > data.len() {
            continue;
        }

        // Exact 32-byte decal chunk culling AABB (`g + 0x00..0x10` min vec4, `g + 0x10..0x20` max vec4;
        // `sh2pc.exe` `FUN_005b4870` `0x005b4870` -> `FUN_005b65f0` `0x005b65f0`).
        let bounds_min = [
            read_f32(data, g)?,
            read_f32(data, g + 4)?,
            read_f32(data, g + 8)?,
        ];
        let bounds_max = [
            read_f32(data, g + 16)?,
            read_f32(data, g + 20)?,
            read_f32(data, g + 24)?,
        ];

        let vtx_ofs = read_u32(data, g + 32)? as usize;
        let idx_ofs = read_u32(data, g + 36)? as usize;
        let idx_len = read_u32(data, g + 40)? as usize;
        let decal_count = read_u32(data, g + 44)? as usize;

        let num_indices = idx_len / 2;
        let idx_start = g + idx_ofs;
        if idx_start + idx_len > data.len() {
            continue;
        }

        let mut indices = Vec::with_capacity(num_indices);
        for k in 0..num_indices {
            indices.push(read_u16(data, idx_start + k * 2)? as u32);
        }

        let sections = parse_vertex_sections(data, g + vtx_ofs)?;

        let mut p = g + 48;
        let mut cursor = 0usize;

        for _ in 0..decal_count {
            if p + 16 > data.len() {
                break;
            }
            let material = read_u32(data, p)? as usize;
            let section = read_u32(data, p + 4)? as usize;
            let strip_len = read_u32(data, p + 8)? as usize;
            let strip_count = read_u32(data, p + 12)? as usize;
            p += 16;

            let est_tris = strip_count
                .saturating_mul(strip_len.saturating_sub(2))
                .saturating_mul(3)
                .min(indices.len().saturating_mul(3));
            let mut tris = Vec::with_capacity(est_tris);
            for _ in 0..strip_count {
                if cursor + strip_len <= indices.len() {
                    let sub_indices = &indices[cursor..cursor + strip_len];
                    strip_to_list_into(sub_indices, 1, &mut tris);
                    cursor += strip_len;
                }
            }

            if !tris.is_empty() && section < sections.len() {
                collect_batch(
                    map,
                    BatchGroup::Decal,
                    &sections[section],
                    material,
                    &tris,
                    bounds_min,
                    bounds_max,
                );
            }
        }
    }

    Ok(())
}

/// Parses vertex sections by inspecting stride indicators (0x14, 0x18, 0x20, 0x24).
fn parse_vertex_sections(data: &[u8], base: usize) -> Result<Vec<VertexSection>, AssetError> {
    if base + 8 > data.len() {
        return Ok(Vec::new());
    }

    let count = read_u32(data, base + 4)? as usize;
    let mut info = Vec::with_capacity(count);
    for j in 0..count {
        let entry_ofs = base + 8 + 12 * j;
        if entry_ofs + 12 > data.len() {
            break;
        }
        let ofs = read_u32(data, entry_ofs)? as usize;
        let stride = read_u32(data, entry_ofs + 4)? as usize;
        let length = read_u32(data, entry_ofs + 8)? as usize;
        info.push((ofs, stride, length));
    }

    let start = base + 8 + 12 * count;
    let mut sections = Vec::with_capacity(count);

    for (ofs, stride, length) in info {
        let sec_start = start + ofs;
        if stride == 0 || sec_start + length > data.len() {
            sections.push(VertexSection::default());
            continue;
        }

        let n = length / stride;
        let mut pos = Vec::with_capacity(n);
        let mut uv = Vec::with_capacity(n);
        let mut col = Vec::with_capacity(n);
        let mut nrm = Vec::with_capacity(n);

        for i in 0..n {
            let vo = sec_start + i * stride;
            let p_x = read_f32(data, vo)?;
            let p_y = read_f32(data, vo + 4)?;
            let p_z = read_f32(data, vo + 8)?;
            pos.push([p_x, p_y, p_z]);

            let mut normal = [0.0f32; 3];
            let mut tex_coord = [0.0f32; 2];
            let mut color = [255u8; 4];

            if stride == 0x14 {
                // Pos (0x0..0xC), UV (0xC..0x14)
                tex_coord = [read_f32(data, vo + 12)?, read_f32(data, vo + 16)?];
            } else if stride == 0x18 {
                // Pos (0x0..0xC), BGRA Color (0xC..0x10), UV (0x10..0x18)
                color = [data[vo + 14], data[vo + 13], data[vo + 12], data[vo + 15]];
                tex_coord = [read_f32(data, vo + 16)?, read_f32(data, vo + 20)?];
            } else if stride == 0x20 {
                // Pos (0x0..0xC), Normal (0xC..0x18), UV (0x18..0x20)
                normal = [
                    read_f32(data, vo + 12)?,
                    read_f32(data, vo + 16)?,
                    read_f32(data, vo + 20)?,
                ];
                tex_coord = [read_f32(data, vo + 24)?, read_f32(data, vo + 28)?];
            } else if stride >= 0x24 {
                // Pos (0x0..0xC), Normal (0xC..0x18), BGRA Color (0x18..0x1C), UV (0x1C..0x24)
                normal = [
                    read_f32(data, vo + 12)?,
                    read_f32(data, vo + 16)?,
                    read_f32(data, vo + 20)?,
                ];
                color = [data[vo + 26], data[vo + 25], data[vo + 24], data[vo + 27]];
                tex_coord = [read_f32(data, vo + 28)?, read_f32(data, vo + 32)?];
            }

            nrm.push(normal);
            uv.push(tex_coord);
            col.push(color);
        }

        sections.push(VertexSection {
            positions: pos,
            uvs: uv,
            colors: col,
            normals: nrm,
        });
    }

    Ok(sections)
}

/// Unrolls triangle strip, triangle fan, or raw triangle lists directly into `out` without
/// intermediate heap allocations (`SH2-179`).
///
/// - `prim == 1`: Triangle Strip (alternating winding order handled to avoid flipped normals).
/// - `prim == 2`: Triangle Fan (anchored at first vertex index).
/// - `prim == 3`: Triangle List (direct triplets).
fn strip_to_list_into(idx: &[u32], prim: u8, out: &mut Vec<u32>) {
    if prim == 3 {
        let len = (idx.len() / 3) * 3;
        out.extend_from_slice(&idx[..len]);
        return;
    }

    if prim == 1 {
        // Triangle strip
        let tri_count = idx.len().saturating_sub(2);
        out.reserve(tri_count * 3);
        for i in 0..tri_count {
            let a = idx[i];
            let b = idx[i + 1];
            let c = idx[i + 2];
            // Discard degenerate triangle separators
            if a == b || b == c || a == c {
                continue;
            }
            if i % 2 == 0 {
                out.push(a);
                out.push(b);
                out.push(c);
            } else {
                out.push(b);
                out.push(a);
                out.push(c);
            }
        }
    } else if prim == 2 {
        // Triangle fan
        let tri_count = idx.len().saturating_sub(2);
        out.reserve(tri_count * 3);
        for i in 1..idx.len().saturating_sub(1) {
            out.push(idx[0]);
            out.push(idx[i]);
            out.push(idx[i + 1]);
        }
    }
}

/// Deduplicates vertex references and builds a [`MapBatch`] draw call for a material group.
fn collect_batch(
    map: &mut MapFile,
    group: BatchGroup,
    sec: &VertexSection,
    material: usize,
    tris: &[u32],
    bounds_min: [f32; 3],
    bounds_max: [f32; 3],
) {
    let est_verts = tris.len().min(sec.positions.len());
    let mut used_map = HashMap::with_capacity(est_verts);
    let mut batch_pos = Vec::with_capacity(est_verts);
    let mut batch_uv = Vec::with_capacity(est_verts);
    let mut batch_col = Vec::with_capacity(est_verts);
    let mut batch_nrm = Vec::with_capacity(est_verts);
    let mut batch_indices = Vec::with_capacity(tris.len());

    for &idx in tris {
        let u_idx = idx as usize;
        if u_idx >= sec.positions.len() {
            continue;
        }

        let new_idx = *used_map.entry(u_idx).or_insert_with(|| {
            let cur = batch_pos.len() as u32;
            batch_pos.push(sec.positions[u_idx]);
            batch_uv.push(sec.uvs[u_idx]);
            batch_col.push(sec.colors[u_idx]);
            batch_nrm.push(sec.normals[u_idx]);
            cur
        });

        batch_indices.push(new_idx);
    }

    if !batch_indices.is_empty() {
        map.batches.push(MapBatch {
            group,
            material_index: material,
            geo_id: 0,
            bounds_min,
            bounds_max,
            positions: batch_pos,
            uvs: batch_uv,
            colors: batch_col,
            normals: batch_nrm,
            indices: batch_indices,
        });
    }
}
