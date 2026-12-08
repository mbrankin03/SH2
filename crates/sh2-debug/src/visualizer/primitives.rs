//! E3 2001 (`SLPM_123.45`) collision wireframe primitives (`Collision/cl_main.c`).
//!
//! # Ground Truth References (`SLPM_123.45` `Collision/cl_main.c`)
//! - `clDbgSetMaterialColor` (`0x00145ec0`, lines 4578-4655): 12-entry material ID -> RGB table.
//! - `clDbgDrawScissorHitPolygon` (`0x00143610`, lines 3218-3260): 3-vertex triangle (`type == 0`)
//!   and 4-vertex quad (`type == 1`) hit polygon wireframe dispatch.
//! - `clDbgDrawPolySPHERE` (`0x00143a80`, lines 3400-3550): 15-degree latitude/longitude UV sphere
//!   (`lat ∈ [90°, -90°)` step `-15°` = 12 bands; `lon ∈ [0°, 360°)` step `+15°` = 24 segments).
//! - `clDbgDrawPolyFAN` (`0x00145af0`, lines 4510-4573): convex polygon fan up to `11` (`0xb`)
//!   vertices (`PRIM = 0x25`, `TRIANGLE_FAN`).

use super::DebugLineVertex;

/// Degree-to-radian multiplier from `SLPM_123.45` `clDbgDrawPolySPHERE` (`0x00143a80:3463`).
pub const CL_DBG_DEG_TO_RAD: f32 = 0.017453292;

/// Angular step in degrees (`0xf = 15°`) for `SLPM_123.45` `clDbgDrawPolySPHERE` (`0x00143a80:3461-3462`).
pub const CL_DBG_SPHERE_STEP_DEG: i32 = 15;

/// Latitude start/end bounds in degrees (`+0x5a = +90°` down to `> -0x5a = -90°`) for
/// `SLPM_123.45` `clDbgDrawPolySPHERE` (`0x00143a80:3461`).
pub const CL_DBG_SPHERE_LAT_LIMIT_DEG: i32 = 90;

/// Full longitude sweep in degrees (`0x168 = 360°`) for `SLPM_123.45` `clDbgDrawPolySPHERE`
/// (`0x00143a80:3462`).
pub const CL_DBG_SPHERE_LON_LIMIT_DEG: i32 = 360;

/// Maximum vertex count (`0xb = 11`) accepted by `SLPM_123.45` `clDbgDrawPolyFAN`
/// (`0x00145af0:4529`).
pub const CL_DBG_POLY_FAN_MAX_VERTS: usize = 11;

/// Exact 12-entry material ID -> linear RGBA table from `SLPM_123.45` `clDbgSetMaterialColor`
/// (`0x00145ec0`, `Collision/cl_main.c:4578-4655`), with `0xff` opaque alpha matching
/// `clDbgDrawPolyFAN` (`0x00145af0:4561`, `| 0xff000000`).
#[must_use]
pub fn cl_dbg_material_color(material_id: u8) -> [f32; 4] {
    let rgb: [u8; 3] = match material_id {
        0 => [0x00, 0x00, 0xff],  // Blue
        1 => [0xff, 0x00, 0x00],  // Red
        2 => [0x00, 0xff, 0x00],  // Green
        3 => [0xd0, 0xff, 0x00],  // Yellow-Green
        4 => [0xff, 0xff, 0x00],  // Yellow
        5 => [0x40, 0x40, 0x40],  // Dark Grey
        6 => [0x80, 0xff, 0x00],  // Chartreuse
        7 => [0x80, 0x80, 0x00],  // Olive
        8 => [0x80, 0x80, 0x80],  // Mid Grey
        9 => [0x30, 0x30, 0x30],  // Very Dark Grey
        10 => [0xd0, 0xd0, 0xd0], // Light Grey
        11 => [0xd0, 0xd0, 0xd0], // Light Grey
        _ => [0xd0, 0xd0, 0xd0],  // Fallback to light grey for unknown material IDs
    };
    [
        f32::from(rgb[0]) / 255.0,
        f32::from(rgb[1]) / 255.0,
        f32::from(rgb[2]) / 255.0,
        1.0,
    ]
}

/// Polygon kind tag (`*(char*)(param_1 + 1)`) for `SLPM_123.45` `clDbgDrawScissorHitPolygon`
/// (`0x00143610`, `Collision/cl_main.c:3231, 3245`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ScissorHitPolygon {
    /// `type == 0` (`clDbgScissorDrawF3`): 3-vertex triangle.
    Triangle([[f32; 3]; 3]),
    /// `type == 1` (`clDbgScissorDrawF4`): 4-vertex quad.
    Quad([[f32; 3]; 4]),
}

/// Evaluates a single sphere vertex matching `SLPM_123.45` `clDbgDrawPolySPHERE` (`0x00143a80:3463-3483`):
/// base vector `(radius, 0, 0)` rotated by `shRotMatrixZ(lat_rad)` then `shRotMatrixY(lon_rad)`,
/// translated by `center` in PS2 world mm.
#[inline]
fn sphere_vertex_mm(center: [f32; 3], radius: f32, lat_deg: i32, lon_deg: i32) -> [f32; 3] {
    let lat = (lat_deg as f32) * CL_DBG_DEG_TO_RAD;
    let lon = (lon_deg as f32) * CL_DBG_DEG_TO_RAD;
    let r_cos_lat = radius * lat.cos();
    let x = center[0] + r_cos_lat * lon.cos();
    let y = center[1] + radius * lat.sin();
    let z = center[2] - r_cos_lat * lon.sin();
    [x, y, z]
}

/// 1:1 port of `SLPM_123.45` `clDbgDrawPolySPHERE` (`0x00143a80`, `Collision/cl_main.c:3400-3550`).
///
/// Emits `12 × 24 = 288` latitude/longitude wireframe quads (`1152` line segments / `2304`
/// [`DebugLineVertex`] entries) at `15°` (`0xf`) intervals around `center` with `radius` in PS2
/// world mm, using either an explicit `color_override` or [`cl_dbg_material_color`]`(material_id)`.
pub fn build_poly_sphere_debug_lines(
    center: [f32; 3],
    radius: f32,
    material_id: u8,
    color_override: Option<[f32; 4]>,
    out: &mut Vec<DebugLineVertex>,
) {
    if radius <= 0.0 {
        return;
    }
    let color = color_override.unwrap_or_else(|| cl_dbg_material_color(material_id));
    // 12 latitude bands × 24 longitude segments × 4 quad edges × 2 vertices = 2304 vertices.
    out.reserve(12 * 24 * 8);

    let mut lat_deg = CL_DBG_SPHERE_LAT_LIMIT_DEG;
    while lat_deg > -CL_DBG_SPHERE_LAT_LIMIT_DEG {
        let next_lat = lat_deg - CL_DBG_SPHERE_STEP_DEG;
        let mut lon_deg = 0;
        while lon_deg < CL_DBG_SPHERE_LON_LIMIT_DEG {
            let next_lon = lon_deg + CL_DBG_SPHERE_STEP_DEG;
            let v0 = sphere_vertex_mm(center, radius, lat_deg, lon_deg);
            let v1 = sphere_vertex_mm(center, radius, lat_deg, next_lon);
            let v2 = sphere_vertex_mm(center, radius, next_lat, next_lon);
            let v3 = sphere_vertex_mm(center, radius, next_lat, lon_deg);

            // Quad perimeter matching `clDbgDrawPolyF4(&fStack_f0)` (`0x00143a80:3547`).
            out.push(DebugLineVertex::new(v0, color));
            out.push(DebugLineVertex::new(v1, color));
            out.push(DebugLineVertex::new(v1, color));
            out.push(DebugLineVertex::new(v2, color));
            out.push(DebugLineVertex::new(v2, color));
            out.push(DebugLineVertex::new(v3, color));
            out.push(DebugLineVertex::new(v3, color));
            out.push(DebugLineVertex::new(v0, color));

            lon_deg = next_lon;
        }
        lat_deg = next_lat;
    }
}

/// 1:1 port of `SLPM_123.45` `clDbgDrawPolyFAN` (`0x00145af0`, `Collision/cl_main.c:4510-4573`).
///
/// Renders a convex polygon fan of `3..=11` (`0xb`) world-space vertices (PS2 mm) as wireframe
/// perimeter edges plus internal fan spokes from `vertices[0]` (matching PS2 GS `PRIM = 0x25`
/// `TRIANGLE_FAN` tessellation). Vertices beyond `11` are ignored, matching the `iVar5 < 0xb`
/// loop bound at `cl_main.c:4529`.
pub fn build_poly_fan_debug_lines(
    vertices: &[[f32; 3]],
    color: [f32; 4],
    out: &mut Vec<DebugLineVertex>,
) {
    let count = vertices.len().min(CL_DBG_POLY_FAN_MAX_VERTS);
    if count < 3 {
        return;
    }
    // `count` perimeter edges + `(count - 3)` internal fan diagonals from `vertices[0]`.
    let edge_count = count + (count - 3);
    out.reserve(edge_count * 2);

    // Perimeter loop `v[i] -> v[(i + 1) % count]`
    for i in 0..count {
        let next = (i + 1) % count;
        out.push(DebugLineVertex::new(vertices[i], color));
        out.push(DebugLineVertex::new(vertices[next], color));
    }
    // Internal fan spokes `v[0] -> v[i]` for `i = 2..count-1`
    for v in &vertices[2..(count - 1)] {
        out.push(DebugLineVertex::new(vertices[0], color));
        out.push(DebugLineVertex::new(*v, color));
    }
}

/// 1:1 port of `SLPM_123.45` `clDbgDrawScissorHitPolygon` (`0x00143610`,
/// `Collision/cl_main.c:3218-3260`).
///
/// Dispatches 3-vertex triangles (`type == 0`, `clDbgScissorDrawF3`) and 4-vertex quads
/// (`type == 1`, `clDbgScissorDrawF4`) using [`cl_dbg_material_color`]`(material_id)` (or an
/// explicit `color_override`).
pub fn build_scissor_hit_polygon_debug_lines(
    poly: ScissorHitPolygon,
    material_id: u8,
    color_override: Option<[f32; 4]>,
    out: &mut Vec<DebugLineVertex>,
) {
    let color = color_override.unwrap_or_else(|| cl_dbg_material_color(material_id));
    match poly {
        ScissorHitPolygon::Triangle([v0, v1, v2]) => {
            out.reserve(6);
            out.push(DebugLineVertex::new(v0, color));
            out.push(DebugLineVertex::new(v1, color));
            out.push(DebugLineVertex::new(v1, color));
            out.push(DebugLineVertex::new(v2, color));
            out.push(DebugLineVertex::new(v2, color));
            out.push(DebugLineVertex::new(v0, color));
        }
        ScissorHitPolygon::Quad([v0, v1, v2, v3]) => {
            out.reserve(8);
            out.push(DebugLineVertex::new(v0, color));
            out.push(DebugLineVertex::new(v1, color));
            out.push(DebugLineVertex::new(v1, color));
            out.push(DebugLineVertex::new(v2, color));
            out.push(DebugLineVertex::new(v2, color));
            out.push(DebugLineVertex::new(v3, color));
            out.push(DebugLineVertex::new(v3, color));
            out.push(DebugLineVertex::new(v0, color));
        }
    }
}
