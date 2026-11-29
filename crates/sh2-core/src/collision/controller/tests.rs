use super::*;
use crate::collision::{DynamicWall, RaycastFilter};
use sh2_assets::formats::cld::FloorTriangle;

#[test]
fn test_wall_pushback_and_sliding() {
    // Enclosed square room 2000x2000 (X: -1000..1000, Z: -1000..1000)
    let world = CollisionWorld::create_synthetic_room(2000.0, 2000.0, 3000.0, 0.0, 0.0);
    let config = CollisionConfig::default(); // radius = 175.0 (`PlayerSetColumn_SetTarget` 0x00107d40)

    // Move player towards east wall (X = 1000.0) beyond the boundary
    let current_pos = Vec3::new(800.0, 0.0, 0.0);
    let desired_pos = Vec3::new(980.0, 0.0, 100.0); // should be pushed back to X <= 1000 - 175 = 825

    let final_pos = world.resolve_character_movement(current_pos, desired_pos, &config);

    assert!(
        final_pos.x <= 1000.0 - config.radius + 0.1,
        "Player X ({}) must be clamped by wall radius boundary {}",
        final_pos.x,
        1000.0 - config.radius
    );
    // Z motion should slide freely
    assert_eq!(final_pos.z, 100.0);
    assert_eq!(final_pos.y, 0.0);
}

#[test]
fn test_center_pillar_collision() {
    // 4000x4000 room with center pillar 600x600 (-300..300, -300..300)
    let world = CollisionWorld::create_synthetic_room(4000.0, 4000.0, 3000.0, 600.0, 600.0);
    let config = CollisionConfig::default(); // radius = 175.0

    // Try walking into the pillar from the west
    let current_pos = Vec3::new(-500.0, 0.0, 0.0);
    let desired_pos = Vec3::new(-200.0, 0.0, 0.0); // Inside the pillar's west wall (-300)

    let final_pos = world.resolve_character_movement(current_pos, desired_pos, &config);

    // West wall of pillar is at X = -300, so cylinder center should be pushed to <= -300 - 175 = -475
    assert!(
        final_pos.x <= -300.0 - config.radius + 0.1,
        "Player should be pushed outside pillar boundary: pos.x={}",
        final_pos.x
    );
}

#[test]
fn test_stair_stepping_and_gravity() {
    let mut world = CollisionWorld::new();
    world.floors.push(FloorTriangle::new(
        [[0.0, 0.0, 0.0], [1000.0, 0.0, 0.0], [1000.0, 0.0, 1000.0]],
        0,
    ));
    world.floors.push(FloorTriangle::new(
        [[0.0, 0.0, 0.0], [1000.0, 0.0, 1000.0], [0.0, 0.0, 1000.0]],
        0,
    ));
    world.floors.push(FloorTriangle::new(
        [
            [1000.0, -150.0, 0.0],
            [2000.0, -150.0, 0.0],
            [2000.0, -150.0, 1000.0],
        ],
        0,
    ));
    world.floors.push(FloorTriangle::new(
        [
            [1000.0, -150.0, 0.0],
            [2000.0, -150.0, 1000.0],
            [1000.0, -150.0, 1000.0],
        ],
        0,
    ));

    let config = CollisionConfig::default();

    let current_pos = Vec3::new(900.0, 0.0, 500.0);
    let desired_pos = Vec3::new(1100.0, 0.0, 500.0);

    let final_pos = world.resolve_character_movement(current_pos, desired_pos, &config);
    assert_eq!(
        final_pos.y, -150.0,
        "Player must step up onto platform at -150.0"
    );
}

#[test]
fn test_camera_wall_clamping_cl_check_hit_eyes() {
    let world = CollisionWorld::create_synthetic_room(2000.0, 2000.0, 3000.0, 0.0, 0.0);
    let filter = RaycastFilter::default();

    let player_eye = Vec3::new(0.0, -1200.0, 0.0);
    let desired_camera = Vec3::new(0.0, -1200.0, -1500.0);

    let clamped = world.clamp_camera(player_eye, desired_camera, &filter);

    // Exact 1:1 `clCheckHitEyes` (`0x00138ea0`): stops directly at the wall plane `z = -1000.0`
    // with zero guessed pullback margin (`safety_margin = 0.0`).
    assert!(
        (clamped.z - (-1000.0)).abs() < 1e-3,
        "Camera ray must stop at wall plane z = -1000.0: clamped.z={}",
        clamped.z
    );
}

#[test]
fn test_character_to_character_separation_cl_check_column2_column_hit() {
    let world = CollisionWorld::new();
    let config = CollisionConfig::default();
    let mut controller = CollisionController::new(world, config);

    // James at (0, 0, 0) with radius 175
    let james = CharacterCylinder::james(CharacterId(1), Vec3::new(0.0, 0.0, 0.0));
    // Nurse at (200, 0, 0) with radius 150. Combined radius = 325 > 200 (overlapping!)
    let nurse = CharacterCylinder::new(
        CharacterId(2),
        Vec3::new(200.0, 0.0, 0.0),
        150.0,
        800.0,
        1.0,
    );

    controller.register_character(james);
    controller.register_character(nurse);

    controller.resolve_character_separations();

    let new_james = controller
        .characters
        .iter()
        .find(|c| c.id == CharacterId(1))
        .unwrap();
    let new_nurse = controller
        .characters
        .iter()
        .find(|c| c.id == CharacterId(2))
        .unwrap();

    let dist = (new_nurse.position.x - new_james.position.x).abs();
    assert!(
        dist >= 324.9,
        "Cylinders must be pushed apart to at least combined radius 325.0; got {}",
        dist
    );
}

#[test]
fn test_col_spawn_centroid_snapping() {
    let world = CollisionWorld::create_synthetic_room(4000.0, 4000.0, 3000.0, 0.0, 0.0);
    let spawn = world
        .find_safe_spawn_point(500.0, 500.0)
        .expect("Must find floor centroid");

    assert_eq!(spawn.y, 0.0);
    assert!(spawn.x.abs() <= 2000.0);
    assert!(spawn.z.abs() <= 2000.0);
}

#[test]
fn test_dynamic_wall_pushback() {
    let mut world = CollisionWorld::new();
    let config = CollisionConfig::default();

    // Add a closed dynamic door wall at X = 500 across Z: -500..500 (normal points -X)
    world.add_dynamic_wall(DynamicWall::new(
        500.0, -500.0, 500.0, 500.0, -3000.0, 100.0, 0,
    ));

    let current_pos = Vec3::new(300.0, 0.0, 0.0);
    let desired_pos = Vec3::new(400.0, 0.0, 0.0);

    let resolved = world.resolve_character_movement(current_pos, desired_pos, &config);
    assert!(
        resolved.x <= 500.0 - config.radius + 0.1,
        "Dynamic wall must push character back: pos.x={}",
        resolved.x
    );
}

#[test]
fn test_col_merge_rooms() {
    let room_a = CollisionWorld::create_synthetic_room(2000.0, 2000.0, 3000.0, 0.0, 0.0);
    let room_b = CollisionWorld::create_synthetic_room(4000.0, 4000.0, 3000.0, 0.0, 0.0);

    let merged = CollisionWorld::merge(&[&room_a, &room_b]);
    assert_eq!(
        merged.floors.len(),
        room_a.floors.len() + room_b.floors.len()
    );
    assert_eq!(merged.walls.len(), room_a.walls.len() + room_b.walls.len());
}
