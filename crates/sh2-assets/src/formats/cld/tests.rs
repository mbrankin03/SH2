use super::*;

#[test]
fn test_synthetic_room_collision() {
    let room = CldFile::create_synthetic_room(8000.0, 12000.0, 3000.0, 600.0, 600.0);
    assert_eq!(room.floors.len(), 2);
    // 4 outer walls + 4 pillar walls = 8 walls
    assert_eq!(room.walls.len(), 8);
    assert_eq!(room.raw_walls.len(), 8);
    assert!(!room.is_disabled());

    // Test floor height sampling at origin
    let y0 = room.floors[0].sample_height(100.0, -100.0);
    assert!(y0.is_some());
    assert!((y0.unwrap() - 0.0).abs() < 1e-4);

    // Outside room should be None
    let y_outside = room.floors[0].sample_height(10000.0, 10000.0);
    assert!(y_outside.is_none());
}

#[test]
fn test_floor_triangle_height_interpolation() {
    let tri = FloorTriangle::new([[0.0, 0.0, 0.0], [100.0, 10.0, 0.0], [0.0, 20.0, 100.0]], 0);

    // Test at vertex 0
    let y0 = tri.sample_height(0.0, 0.0).expect("vertex 0 inside");
    assert!((y0 - 0.0).abs() < 1e-3);

    // Test at centroid
    let y_mid = tri.sample_height(33.333, 33.333).expect("midpoint inside");
    assert!((y_mid - 10.0).abs() < 0.1);
}

#[test]
fn test_plane_equation_inward_normal() {
    let room = CldFile::create_synthetic_room(2000.0, 2000.0, 3000.0, 0.0, 0.0);
    // North wall at Z = -1000 should have normal pointing +Z (into room)
    let n_north = room.raw_walls[0].plane_equation();
    assert!(
        n_north[2] > 0.0,
        "North wall normal must point +Z: {:?}",
        n_north
    );
    // East wall at X = +1000 should have normal pointing -X (into room)
    let n_east = room.raw_walls[1].plane_equation();
    assert!(
        n_east[0] < 0.0,
        "East wall normal must point -X: {:?}",
        n_east
    );
}
