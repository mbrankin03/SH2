//! Fog-matched opaque abyss floor cap for Silent Hill Town West pier tiles `cc74..cc77` (`SH2-415`).
//!
//! Retail `cc74..cc77.map` / `.cld` omit any solid surface beneath the Rosewater Park metal
//! grating pier (walls terminate at `Y = +2750.0` mm in `cc74..cc77.cld` `wld` records), so
//! looking straight down in First-Person mode exposes the empty clear color void beneath the
//! grate (playtest report `note_20261227_190812_can_see_the_bottom_of_the_level`).
//!
//! Injecting a 4-vertex / 2-triangle `BatchGroup::Opaque` cap at `Y = +2750.0` mm flagged with
//! [`MAP_SHADER_FLAG_FOG_MATCHED_ABYSS`] (`0x200u`) writes real depth at the wall termination
//! plane and shades unconditionally to `coupled_fog_rgb` in `geometry.wgsl`, matching Day,
//! Sunset, and Night fog seamlessly in both Classic PS2 Rail and modern FPS cameras.

use sh2_assets::formats::map::{BatchGroup, MapFile, MapVertex};

use super::GpuMapBatch;

/// Bit 9 flag packed into `MapVertex::shader_mode` (`in.shader_mode & 0x200u != 0u`) instructing
/// `geometry.wgsl` to bypass texture sampling alpha-test discard and lighting, outputting
/// `vec4<f32>(coupled_fog_rgb, 1.0)` while writing real Reverse-Z depth (`SH2-415`,
/// `native-upgrade` fog-matched abyss floor cap; no PS2/PC binary counterpart).
///
/// Bit 8 (`0x100u`) is reserved for [`crate::light::MAP_SHADER_FLAG_DXT4_GRIME_GLASS`].
pub const MAP_SHADER_FLAG_FOG_MATCHED_ABYSS: u32 = 1 << 9;

/// Exact wall bottom elevation (`+Y` down) across `cc74.cld`, `cc75.cld`, `cc76.cld`, and
/// `cc77.cld` (`_CL_HITPOLY_PLANE` `wld` array max `Y = 2750.0` mm).
pub const CC_PIER_ABYSS_FLOOR_Y_MM: f32 = 2750.0;

/// Returns `(x_min, x_max, z_min, z_max)` in PS2 world mm for pier tiles `cc74..cc77`, derived
/// from each tile's `_CL_CLDHEADER` origin (`+0x00`: `sx, sz`) and 20,000 × 20,000 mm tile cell.
/// Returns `None` for all other maps.
#[must_use]
pub fn cc_pier_abyss_tile_xz_bounds(map_name: &str) -> Option<(f32, f32, f32, f32)> {
    let file_name = map_name.rsplit(['/', '\\']).next().unwrap_or(map_name);
    let stem = file_name
        .strip_suffix(".map")
        .or_else(|| file_name.strip_suffix(".MAP"))
        .unwrap_or(file_name);
    // Exact tile origins from retail `data/bg/cc/cc74..cc77.cld` (`_CL_CLDHEADER` `+0x00` `sx, sz`),
    // each spanning 20,000 mm along X and Z (unioned with packed `.map` bounds in the caller).
    match stem.to_ascii_lowercase().as_str() {
        "cc74" => Some((40_000.0, 60_000.0, -80_000.0, -60_000.0)),
        "cc75" => Some((40_000.0, 60_000.0, -60_000.0, -40_000.0)),
        "cc76" => Some((60_000.0, 80_000.0, -80_000.0, -60_000.0)),
        "cc77" => Some((60_000.0, 80_000.0, -60_000.0, -40_000.0)),
        _ => None,
    }
}

/// Appends the 4-vertex / 2-triangle `BatchGroup::Opaque` fog-matched abyss floor cap at
/// [`CC_PIER_ABYSS_FLOOR_Y_MM`] when `map` is one of `cc74..cc77`.
///
/// Must be called after packing all `BatchGroup::Opaque` batches and before packing `Decal` /
/// `Transparent` batches so the injected batch falls inside `opaque_range`.
pub(super) fn maybe_inject_cc_pier_abyss_floor(
    map: &MapFile,
    vertices: &mut Vec<MapVertex>,
    indices: &mut Vec<u32>,
    batches: &mut Vec<GpuMapBatch>,
    total_gpu_bytes: &mut usize,
) -> bool {
    let Some((mut x0, mut x1, mut z0, mut z1)) = cc_pier_abyss_tile_xz_bounds(&map.name) else {
        return false;
    };

    // Union with the tile's full `.map` geometry XZ footprint so overhangs (e.g. `cc76`/`cc77`
    // east pier railings reaching `X = 80,500 mm`) never expose a sliver beyond the tile grid.
    for batch in &map.batches {
        for p in &batch.positions {
            if p[0].is_finite() {
                x0 = x0.min(p[0]);
                x1 = x1.max(p[0]);
            }
            if p[2].is_finite() {
                z0 = z0.min(p[2]);
                z1 = z1.max(p[2]);
            }
        }
    }

    let Ok(base_vertex) = i32::try_from(vertices.len()) else {
        return false;
    };
    let Ok(first_index) = u32::try_from(indices.len()) else {
        return false;
    };
    let quad_indices: [u32; 6] = [0, 2, 1, 0, 3, 2];
    let num_indices = quad_indices.len() as u32;
    if first_index.checked_add(num_indices).is_none() {
        return false;
    }

    let y = CC_PIER_ABYSS_FLOOR_Y_MM;
    let normal = [0.0, -1.0, 0.0];
    let color = [1.0, 1.0, 1.0, 1.0];
    let shader_mode = MAP_SHADER_FLAG_FOG_MATCHED_ABYSS;
    // CCW winding when viewed from above (`-Y`) in right-handed `Mat4::look_at_rh(..., Vec3::NEG_Y)`:
    // Tri 0 `(v0, v2, v1)`: `(v2 - v0) x (v1 - v0) = (dx, 0, dz) x (0, 0, dz) = (0, -dx*dz, 0)`.
    // Tri 1 `(v0, v3, v2)`: `(v3 - v0) x (v2 - v0) = (dx, 0, 0) x (dx, 0, dz) = (0, -dx*dz, 0)`.
    // Both normals point strictly along `-Y` (positive NDC signed area under `perspective_rh_reverse_z`).
    let quad_verts = [
        MapVertex {
            position: [x0, y, z0],
            normal,
            uv: [0.0, 0.0],
            color,
            shader_mode,
        },
        MapVertex {
            position: [x0, y, z1],
            normal,
            uv: [0.0, 1.0],
            color,
            shader_mode,
        },
        MapVertex {
            position: [x1, y, z1],
            normal,
            uv: [1.0, 1.0],
            color,
            shader_mode,
        },
        MapVertex {
            position: [x1, y, z0],
            normal,
            uv: [1.0, 0.0],
            color,
            shader_mode,
        },
    ];

    let gpu_bytes = quad_verts.len() * std::mem::size_of::<MapVertex>() + quad_indices.len() * 4;
    *total_gpu_bytes += gpu_bytes;
    vertices.extend_from_slice(&quad_verts);
    indices.extend_from_slice(&quad_indices);

    batches.push(GpuMapBatch {
        first_index,
        num_indices,
        base_vertex,
        source_batch_index: map.batches.len(),
        gpu_bytes,
        group: BatchGroup::Opaque,
        is_transparent: false,
        material_index: 0,
        geo_id: 0,
        part_group: 0,
        variant_index: 0,
        bounds_min: [x0, y, z0],
        bounds_max: [x1, y, z1],
    });
    true
}
