use super::{CldFile, FloorTriangle, HitPolyColumn, HitPolyPlane, WallSegment};
use crate::error::AssetError;

#[inline]
fn read_f32_le(data: &[u8], offset: usize) -> Result<f32, AssetError> {
    let bytes: [u8; 4] = data
        .get(offset..offset + 4)
        .ok_or(AssetError::BufferUnderflow {
            required: offset + 4,
            available: data.len(),
        })?
        .try_into()
        .map_err(|_| AssetError::BufferUnderflow {
            required: offset + 4,
            available: data.len(),
        })?;
    Ok(f32::from_le_bytes(bytes))
}

#[inline]
fn read_i32_le(data: &[u8], offset: usize) -> Result<i32, AssetError> {
    let bytes: [u8; 4] = data
        .get(offset..offset + 4)
        .ok_or(AssetError::BufferUnderflow {
            required: offset + 4,
            available: data.len(),
        })?
        .try_into()
        .map_err(|_| AssetError::BufferUnderflow {
            required: offset + 4,
            available: data.len(),
        })?;
    Ok(i32::from_le_bytes(bytes))
}

#[inline]
fn read_u16_le(data: &[u8], offset: usize) -> Result<u16, AssetError> {
    let bytes: [u8; 2] = data
        .get(offset..offset + 2)
        .ok_or(AssetError::BufferUnderflow {
            required: offset + 2,
            available: data.len(),
        })?
        .try_into()
        .map_err(|_| AssetError::BufferUnderflow {
            required: offset + 2,
            available: data.len(),
        })?;
    Ok(u16::from_le_bytes(bytes))
}

#[inline]
fn read_u32_le(data: &[u8], offset: usize) -> Result<u32, AssetError> {
    let bytes: [u8; 4] = data
        .get(offset..offset + 4)
        .ok_or(AssetError::BufferUnderflow {
            required: offset + 4,
            available: data.len(),
        })?
        .try_into()
        .map_err(|_| AssetError::BufferUnderflow {
            required: offset + 4,
            available: data.len(),
        })?;
    Ok(u32::from_le_bytes(bytes))
}

/// Parses a 16-cell `-1`-terminated index table (`b0ofs`/`b1ofs`/`b2ofs`/`b3ofs`/`clofs`).
fn parse_cell_table(
    data: &[u8],
    header_table_offset: usize,
) -> Result<[Vec<usize>; 16], AssetError> {
    let mut cells: [Vec<usize>; 16] = Default::default();
    for (cell, cell_indices) in cells.iter_mut().enumerate() {
        let ofs_pos = header_table_offset + cell * 4;
        let table_ofs_raw = read_i32_le(data, ofs_pos)?;
        if table_ofs_raw <= 0 {
            continue;
        }
        let mut cur = table_ofs_raw as usize;
        while cur + 4 <= data.len() {
            let idx = read_i32_le(data, cur)?;
            cur += 4;
            if idx == -1 {
                break;
            }
            if idx >= 0 {
                cell_indices.push(idx as usize);
            }
        }
    }
    Ok(cells)
}

/// Parses an array of 80-byte `_CL_HITPOLY_PLANE` records preserving 1:1 raw indices.
fn parse_plane_array(
    data: &[u8],
    ofs: usize,
    size: usize,
) -> Result<Vec<HitPolyPlane>, AssetError> {
    if size == 0 {
        return Ok(Vec::new());
    }
    let end = ofs.checked_add(size).ok_or(AssetError::BufferUnderflow {
        required: usize::MAX,
        available: data.len(),
    })?;
    if end > data.len() {
        return Err(AssetError::BufferUnderflow {
            required: end,
            available: data.len(),
        });
    }

    let num_polys = size / HitPolyPlane::BYTE_SIZE;
    let mut planes = Vec::with_capacity(num_polys);
    for i in 0..num_polys {
        let p_ofs = ofs + i * HitPolyPlane::BYTE_SIZE;
        let kind = data[p_ofs];
        let shape = data[p_ofs + 1];
        let wall_id = read_u16_le(data, p_ofs + 2)?;
        let weight = read_u32_le(data, p_ofs + 4)?;
        let material = read_u32_le(data, p_ofs + 8)?;
        let flg = read_i32_le(data, p_ofs + 12)?;
        let mut p = [[0.0f32; 4]; 4];
        for (v_idx, pt) in p.iter_mut().enumerate() {
            let v_ofs = p_ofs + 16 + v_idx * 16;
            pt[0] = read_f32_le(data, v_ofs)?;
            pt[1] = read_f32_le(data, v_ofs + 4)?;
            pt[2] = read_f32_le(data, v_ofs + 8)?;
            pt[3] = read_f32_le(data, v_ofs + 12)?;
        }
        planes.push(HitPolyPlane {
            kind,
            shape,
            wall_id,
            weight,
            material,
            flg,
            p,
        });
    }
    Ok(planes)
}

/// Parses an array of 48-byte `_CL_HITPOLY_COLUMN` records (`cldofs`/`csize`) preserving 1:1 raw indices.
fn parse_column_array(
    data: &[u8],
    ofs: usize,
    size: usize,
) -> Result<Vec<HitPolyColumn>, AssetError> {
    if size == 0 {
        return Ok(Vec::new());
    }
    let end = ofs.checked_add(size).ok_or(AssetError::BufferUnderflow {
        required: usize::MAX,
        available: data.len(),
    })?;
    if end > data.len() {
        return Err(AssetError::BufferUnderflow {
            required: end,
            available: data.len(),
        });
    }

    let num_cols = size / HitPolyColumn::BYTE_SIZE;
    let mut columns = Vec::with_capacity(num_cols);
    for i in 0..num_cols {
        let c_ofs = ofs + i * HitPolyColumn::BYTE_SIZE;
        let kind = data[c_ofs];
        let shape = data[c_ofs + 1];
        let wall_id = read_u16_le(data, c_ofs + 2)?;
        let weight = read_u32_le(data, c_ofs + 4)?;
        let material = read_u32_le(data, c_ofs + 8)?;
        let flg = read_i32_le(data, c_ofs + 12)?;
        let center_x = read_f32_le(data, c_ofs + 16)?;
        let y_bottom = read_f32_le(data, c_ofs + 20)?;
        let center_z = read_f32_le(data, c_ofs + 24)?;
        let y_top = read_f32_le(data, c_ofs + 36)?;
        let radius = read_f32_le(data, c_ofs + 44)?;
        columns.push(HitPolyColumn {
            kind,
            shape,
            wall_id,
            weight,
            material,
            flg,
            center_x,
            y_bottom,
            center_z,
            y_top,
            radius,
        });
    }
    Ok(columns)
}

/// Extracts a 2D [`WallSegment`] from an active [`HitPolyPlane`] for legacy raycast/audio consumers.
fn plane_to_wall_segment(plane: &HitPolyPlane, group: u32) -> Option<WallSegment> {
    if plane.kind == 0 {
        return None;
    }
    let vertex_count = if plane.shape == 0 { 3 } else { 4 };
    let pts = [
        [plane.p[0][0], plane.p[0][1], plane.p[0][2]],
        [plane.p[1][0], plane.p[1][1], plane.p[1][2]],
        [plane.p[2][0], plane.p[2][1], plane.p[2][2]],
        [plane.p[3][0], plane.p[3][1], plane.p[3][2]],
    ];

    let eq = plane.plane_equation();
    let norm_len = (eq[0] * eq[0] + eq[1] * eq[1] + eq[2] * eq[2]).sqrt();
    if norm_len < 1e-6 || (eq[1].abs() / norm_len) > 0.5 {
        return None;
    }

    let mut best_dist_sq = -1.0f32;
    let mut best_pair = (0, 1);
    for a in 0..vertex_count {
        for b in (a + 1)..vertex_count {
            let dx = pts[a][0] - pts[b][0];
            let dz = pts[a][2] - pts[b][2];
            let d2 = dx * dx + dz * dz;
            if d2 > best_dist_sq {
                best_dist_sq = d2;
                best_pair = (a, b);
            }
        }
    }
    if best_dist_sq < 1.0 {
        return None;
    }

    let mut y_min = pts[0][1];
    let mut y_max = pts[0][1];
    for pt in &pts[1..vertex_count] {
        y_min = y_min.min(pt[1]);
        y_max = y_max.max(pt[1]);
    }

    let p_a = pts[best_pair.0];
    let p_b = pts[best_pair.1];
    Some(WallSegment::new(
        [p_a[0], p_a[2]],
        [p_b[0], p_b[2]],
        y_min,
        y_max,
        group,
        plane.material,
    ))
}

/// Parse a `.cld` binary buffer into structured [`CldFile`] collision geometry.
pub fn parse_cld(data: &[u8]) -> Result<CldFile, AssetError> {
    const MIN_HEADER_SIZE: usize = 32 + 64 * 5 + 20; // 372 bytes (0x174)
    if data.len() < MIN_HEADER_SIZE {
        return Err(AssetError::BufferUnderflow {
            required: MIN_HEADER_SIZE,
            available: data.len(),
        });
    }

    let sx = read_f32_le(data, 0)?;
    let sz = read_f32_le(data, 4)?;

    let b0size = read_i32_le(data, 8)?.max(0) as usize;
    let b1size = read_i32_le(data, 12)?.max(0) as usize;
    let b2size = read_i32_le(data, 16)?.max(0) as usize;
    let b3size = read_i32_le(data, 20)?.max(0) as usize;
    let csize = read_i32_le(data, 24)?.max(0) as usize;
    let disable = read_i32_le(data, 28)?;

    // Polygon & column array offsets at byte 0x160 (352 = 32 + 64 * 5)
    let fldofs = read_u32_le(data, 0x160)? as usize;
    let wldofs = read_u32_le(data, 0x164)? as usize;
    let cedofs = read_u32_le(data, 0x168)? as usize;
    let swdofs = read_u32_le(data, 0x16c)? as usize;
    let cldofs = read_u32_le(data, 0x170)? as usize;

    let raw_floors = parse_plane_array(data, fldofs, b0size)?;
    let raw_walls = parse_plane_array(data, wldofs, b1size)?;
    let raw_ceilings = parse_plane_array(data, cedofs, b2size)?;
    let raw_side_walls = parse_plane_array(data, swdofs, b3size)?;
    let columns = parse_column_array(data, cldofs, csize)?;

    // Derive FloorTriangle list from raw_floors
    let mut floors = Vec::with_capacity(raw_floors.len() * 2);
    for plane in &raw_floors {
        if plane.kind == 0 {
            continue;
        }
        let p0 = [plane.p[0][0], plane.p[0][1], plane.p[0][2]];
        let p1 = [plane.p[1][0], plane.p[1][1], plane.p[1][2]];
        let p2 = [plane.p[2][0], plane.p[2][1], plane.p[2][2]];
        floors.push(FloorTriangle::new([p0, p1, p2], plane.material));
        if plane.shape != 0 {
            let p3 = [plane.p[3][0], plane.p[3][1], plane.p[3][2]];
            floors.push(FloorTriangle::new([p0, p2, p3], plane.material));
        }
    }

    // Derive legacy WallSegment list from groups 1, 2, 3
    let mut walls = Vec::with_capacity(raw_walls.len() + raw_side_walls.len());
    for (group, planes) in [
        (1u32, &raw_walls),
        (2u32, &raw_ceilings),
        (3u32, &raw_side_walls),
    ] {
        for plane in planes {
            if let Some(seg) = plane_to_wall_segment(plane, group) {
                walls.push(seg);
            }
        }
    }

    // Parse all five 4x4 spatial grid cell index tables (-1 terminated)
    let b0_cells = parse_cell_table(data, 0x20)?;
    let b1_cells = parse_cell_table(data, 0x60)?;
    let b2_cells = parse_cell_table(data, 0xa0)?;
    let b3_cells = parse_cell_table(data, 0xe0)?;
    let cl_cells = parse_cell_table(data, 0x120)?;

    Ok(CldFile {
        origin: [sx, sz],
        disable,
        floors,
        walls,
        raw_floors,
        raw_walls,
        raw_ceilings,
        raw_side_walls,
        columns,
        b0_cells,
        b1_cells,
        b2_cells,
        b3_cells,
        cl_cells,
    })
}
