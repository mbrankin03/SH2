//! Synthetic test room geometry and procedural debug mesh builders.

mod rooms;
mod surface_sfx_room;

pub use rooms::{
    create_fallback_room_geometry, create_model_viewer_pedestal_geometry,
    create_synthetic_fog_runway_geometry,
};
pub use surface_sfx_room::{
    create_surface_sfx_test_room_cld, create_surface_sfx_test_room_geometry,
    surface_sfx_test_pad_zones, SurfacePadZone,
};

/// Helper closure for appending quad geometry into vertex attribute buffers.
#[allow(clippy::too_many_arguments)]
pub fn append_quad(
    positions: &mut Vec<[f32; 3]>,
    normals: &mut Vec<[f32; 3]>,
    uvs: &mut Vec<[f32; 2]>,
    colors: &mut Vec<[u8; 4]>,
    indices: &mut Vec<u32>,
    p0: [f32; 3],
    p1: [f32; 3],
    p2: [f32; 3],
    p3: [f32; 3],
    normal: [f32; 3],
    col: [u8; 4],
) {
    let base_idx = positions.len() as u32;
    positions.extend_from_slice(&[p0, p1, p2, p3]);
    normals.extend_from_slice(&[normal, normal, normal, normal]);
    uvs.extend_from_slice(&[[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]]);
    colors.extend_from_slice(&[col, col, col, col]);
    indices.extend_from_slice(&[
        base_idx,
        base_idx + 1,
        base_idx + 2,
        base_idx,
        base_idx + 2,
        base_idx + 3,
    ]);
}
