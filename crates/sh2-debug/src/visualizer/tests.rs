//! Unit tests for `sh2_debug::visualizer` and E3 2001 (`SLPM_123.45`) collision primitives.

use super::*;

#[test]
fn test_hitbox_cylinder_debug_lines_exact_y_bounds() {
    let mut out = Vec::new();
    build_hitbox_cylinder_debug_lines(
        100.0,
        200.0,
        -1700.0,
        -200.0,
        300.0,
        16,
        [1.0, 0.2, 0.8, 1.0],
        &mut out,
    );
    // 16 bottom edges (32) + 16 top edges (32) + 4 vertical pillars (8) = 72 vertices
    assert_eq!(out.len(), 72);
    assert!(out.iter().all(
        |v| (v.position[1] - (-1700.0)).abs() < 1e-3 || (v.position[1] - (-200.0)).abs() < 1e-3
    ));
}

#[test]
fn test_debug_segment_lines_emits_segment_and_endpoint_crosses() {
    let mut out = Vec::new();
    build_debug_segment_lines(
        [0.0, -900.0, 0.0],
        [0.0, -900.0, 500.0],
        [0.1, 1.0, 0.2, 1.0],
        &mut out,
    );
    assert_eq!(out.len(), 14);
    assert_eq!(out[0].position, [0.0, -900.0, 0.0]);
    assert_eq!(out[1].position, [0.0, -900.0, 500.0]);
}

#[test]
fn test_cl_dbg_material_color_matches_slpm_123_45_table() {
    // `SLPM_123.45` `clDbgSetMaterialColor` (`0x00145ec0`)
    assert_eq!(cl_dbg_material_color(0), [0.0, 0.0, 1.0, 1.0]);
    assert_eq!(cl_dbg_material_color(1), [1.0, 0.0, 0.0, 1.0]);
    assert_eq!(cl_dbg_material_color(2), [0.0, 1.0, 0.0, 1.0]);
    assert_eq!(cl_dbg_material_color(4), [1.0, 1.0, 0.0, 1.0]);
    assert!((cl_dbg_material_color(5)[0] - (0x40 as f32 / 255.0)).abs() < 1e-6);
    assert!((cl_dbg_material_color(10)[0] - (0xd0 as f32 / 255.0)).abs() < 1e-6);
    assert_eq!(cl_dbg_material_color(10), cl_dbg_material_color(11));
}

#[test]
fn test_poly_sphere_exact_segment_count_and_radius() {
    let center = [100.0, -900.0, 250.0];
    let radius = 350.0;
    let mut out = Vec::new();
    build_poly_sphere_debug_lines(center, radius, 1, None, &mut out);

    // 12 latitude bands × 24 longitude segments × 4 edges × 2 vertices = 2304
    assert_eq!(out.len(), 12 * 24 * 8);
    // Every vertex must lie on the sphere surface at distance `radius` from `center`.
    for v in &out {
        let dx = v.position[0] - center[0];
        let dy = v.position[1] - center[1];
        let dz = v.position[2] - center[2];
        let dist = (dx * dx + dy * dy + dz * dz).sqrt();
        assert!(
            (dist - radius).abs() < 1e-2,
            "vertex distance {dist} != radius {radius}"
        );
        assert_eq!(v.color, cl_dbg_material_color(1));
    }

    // Zero or negative radius emits nothing.
    let mut empty = Vec::new();
    build_poly_sphere_debug_lines(center, 0.0, 1, None, &mut empty);
    assert!(empty.is_empty());
}

#[test]
fn test_poly_fan_clamps_to_11_verts_and_emits_perimeter_plus_spokes() {
    let color = [0.2, 0.9, 1.0, 1.0];
    // < 3 vertices emits nothing
    let mut out = Vec::new();
    build_poly_fan_debug_lines(&[[0.0, 0.0, 0.0], [10.0, 0.0, 0.0]], color, &mut out);
    assert!(out.is_empty());

    // 5-vertex convex pentagon: 5 perimeter edges + 2 internal fan spokes = 7 edges = 14 vertices.
    let pentagon = [
        [0.0, 0.0, 0.0],
        [100.0, 0.0, 0.0],
        [130.0, 0.0, 90.0],
        [50.0, 0.0, 150.0],
        [-30.0, 0.0, 90.0],
    ];
    build_poly_fan_debug_lines(&pentagon, color, &mut out);
    assert_eq!(out.len(), 14);

    // 14 vertices clamped to `CL_DBG_POLY_FAN_MAX_VERTS = 11`: 11 + 8 = 19 edges = 38 vertices.
    let many: Vec<[f32; 3]> = (0..14)
        .map(|i| {
            let a = (i as f32) * std::f32::consts::TAU / 14.0;
            [a.cos() * 200.0, 0.0, a.sin() * 200.0]
        })
        .collect();
    let mut clamped = Vec::new();
    build_poly_fan_debug_lines(&many, color, &mut clamped);
    assert_eq!(clamped.len(), (11 + 8) * 2);
}

#[test]
fn test_scissor_hit_polygon_triangle_and_quad_dispatch() {
    let mut tri_out = Vec::new();
    build_scissor_hit_polygon_debug_lines(
        ScissorHitPolygon::Triangle([[0.0, 0.0, 0.0], [100.0, 0.0, 0.0], [50.0, 0.0, 100.0]]),
        2,
        None,
        &mut tri_out,
    );
    assert_eq!(tri_out.len(), 6);
    assert_eq!(tri_out[0].color, cl_dbg_material_color(2));

    let mut quad_out = Vec::new();
    build_scissor_hit_polygon_debug_lines(
        ScissorHitPolygon::Quad([
            [0.0, 0.0, 0.0],
            [100.0, 0.0, 0.0],
            [100.0, 0.0, 100.0],
            [0.0, 0.0, 100.0],
        ]),
        4,
        None,
        &mut quad_out,
    );
    assert_eq!(quad_out.len(), 8);
    assert_eq!(quad_out[0].color, cl_dbg_material_color(4));
}
