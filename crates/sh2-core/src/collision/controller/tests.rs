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

    // First tick: `clCollectCharaPosition` (`0x001321d0`) halves vertical step > 600/60 = 10 mm
    // (`0.0 -> -150.0` becomes `-75.0`).
    let mut pos = world.resolve_character_movement(current_pos, desired_pos, &config);
    assert_eq!(
        pos.y, -75.0,
        "First tick must halve 150 mm step-up to -75.0 (clCollectCharaPosition 0x001321d0)"
    );
    // Subsequent ticks converge onto `-150.0`.
    for _ in 0..8 {
        pos = world.resolve_character_movement(pos, pos, &config);
    }
    assert_eq!(
        pos.y, -150.0,
        "Player must converge onto platform at -150.0"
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

    // Add a closed dynamic door wall at X = 500 across Z: 500..-500 (normal points -X)
    world.add_dynamic_wall(DynamicWall::new(
        500.0, 500.0, 500.0, -500.0, -3000.0, 100.0, 0,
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

#[test]
fn test_post_flag_timer_clamps_multi_hit_pushback_and_decrements() {
    use crate::collision::solver::{
        cl_make_wall_hit_collect_vector, WallCollectContext, WallHitKind, WallHitRecord,
        CL_NO_MOVE_ANGLE, CL_POST_FLAG_CLAMP_SPEED,
    };

    // Two orthogonal front-facing wall hits pushing back along -X (60 mm) and -Z (60 mm) with
    // stationary `CL_NO_MOVE_ANGLE` -> `hits.len() == 2` skips Pass 1 trailing-normal suppression
    // and enters Pass 3 of `clMakeWallHitCollectVector` (`SLUS_202.28` `0x001341a0` / `sh2pc.exe`
    // `0x005254f0`).
    let mut hits_clamped = [
        WallHitRecord {
            kind: WallHitKind::Face,
            collect_vec: Vec3::new(-60.0, 0.0, 0.0),
            plane_eq: Some([-1.0, 0.0, 0.0, 0.0]),
            normal_angle: 0.0,
        },
        WallHitRecord {
            kind: WallHitKind::Face,
            collect_vec: Vec3::new(0.0, 0.0, -60.0),
            plane_eq: Some([0.0, 0.0, -1.0, 0.0]),
            normal_angle: 0.0,
        },
    ];
    let mut ctx_clamped = WallCollectContext {
        move_angle: CL_NO_MOVE_ANGLE,
        cur_pos: Vec3::ZERO,
        prev_pos: Vec3::ZERO,
        chara_type: 1,
        post_flag_timer: 60,
        fps: 60.0,
    };
    let (clamped_vec, clamped_count) =
        cl_make_wall_hit_collect_vector(&mut hits_clamped, &mut ctx_clamped);
    let expected_cap = CL_POST_FLAG_CLAMP_SPEED / 60.0;
    assert_eq!(clamped_count, 2);
    assert_eq!(ctx_clamped.post_flag_timer, 59);
    assert!(
        (clamped_vec.x - (-expected_cap)).abs() < 1e-4
            && (clamped_vec.z - (-expected_cap)).abs() < 1e-4,
        "expected clamp to -500/60 ({expected_cap}), got {clamped_vec:?}"
    );

    // Identical hits with `post_flag_timer = 0` must apply full 60 mm pushback unchanged.
    let mut hits_full = [
        WallHitRecord {
            kind: WallHitKind::Face,
            collect_vec: Vec3::new(-60.0, 0.0, 0.0),
            plane_eq: Some([-1.0, 0.0, 0.0, 0.0]),
            normal_angle: 0.0,
        },
        WallHitRecord {
            kind: WallHitKind::Face,
            collect_vec: Vec3::new(0.0, 0.0, -60.0),
            plane_eq: Some([0.0, 0.0, -1.0, 0.0]),
            normal_angle: 0.0,
        },
    ];
    let mut ctx_full = WallCollectContext {
        post_flag_timer: 0,
        ..ctx_clamped
    };
    let (full_vec, full_count) = cl_make_wall_hit_collect_vector(&mut hits_full, &mut ctx_full);
    assert_eq!(full_count, 2);
    assert_eq!(ctx_full.post_flag_timer, 0);
    assert!((full_vec.x - (-60.0)).abs() < 1e-4 && (full_vec.z - (-60.0)).abs() < 1e-4);
}

#[test]
fn test_resolve_wall_pushback_with_timer_threads_and_decrements_per_call() {
    // 2000x2000 enclosed room: place cylinder deep into east+south corner (`hits.len() == 2`).
    let world = CollisionWorld::create_synthetic_room(2000.0, 2000.0, 3000.0, 0.0, 0.0);
    let config = CollisionConfig {
        max_iterations: 1,
        ..CollisionConfig::default()
    };

    let mut pos_clamped = Vec3::new(925.0, 0.0, 925.0);
    let mut timer = 60;
    assert!(world.resolve_wall_pushback_with_timer(&mut pos_clamped, &config, &mut timer));
    assert_eq!(timer, 59);

    let mut pos_unclamped = Vec3::new(925.0, 0.0, 925.0);
    assert!(world.resolve_wall_pushback(&mut pos_unclamped, &config));
    // With `timer = 60`, each axis moves at most `floor((500/60) * 16) / 16 = 8.3125` mm,
    // strictly smaller than the full 100 mm pushback to `825.0`.
    assert!(
        (pos_clamped.x - (925.0 - 8.3125)).abs() < 1e-3,
        "pos_clamped={pos_clamped:?}"
    );
    assert!(
        (pos_clamped.z - (925.0 - 8.3125)).abs() < 1e-3,
        "pos_clamped={pos_clamped:?}"
    );
    assert!(
        pos_unclamped.x <= 825.1 && pos_unclamped.z <= 825.1,
        "pos_unclamped={pos_unclamped:?}"
    );
}

#[test]
fn test_resolve_character_movement_arms_post_flag_timer_only_above_freefall_threshold() {
    let mut world = CollisionWorld::new();
    // Floor at Y = +100.0 (exact threshold: must NOT arm `SCFreefallSwitch`).
    world.floors.push(FloorTriangle::new(
        [
            [-1000.0, 100.0, -1000.0],
            [1000.0, 100.0, -1000.0],
            [1000.0, 100.0, 1000.0],
        ],
        0,
    ));
    world.floors.push(FloorTriangle::new(
        [
            [-1000.0, 100.0, -1000.0],
            [1000.0, 100.0, 1000.0],
            [-1000.0, 100.0, 1000.0],
        ],
        0,
    ));
    let config = CollisionConfig::default();
    let mut timer = 0;
    let p_edge =
        world.resolve_character_movement_with_timer(Vec3::ZERO, Vec3::ZERO, &config, &mut timer);
    // Non-freefall drop (`100.0 <= CL_FREEFALL_THRESHOLD_MM`) is halved to `50.0` on tick 1
    // (`clCollectCharaPosition` `0x001321d0`), without arming `post_flag_timer`.
    assert_eq!(p_edge.y, 50.0);
    assert_eq!(timer, 0);

    // Floor drop of +250.0 mm (> 100.0 mm threshold): MUST arm `timer = 60`.
    let mut world_drop = CollisionWorld::new();
    world_drop.floors.push(FloorTriangle::new(
        [
            [-1000.0, 250.0, -1000.0],
            [1000.0, 250.0, -1000.0],
            [1000.0, 250.0, 1000.0],
        ],
        0,
    ));
    world_drop.floors.push(FloorTriangle::new(
        [
            [-1000.0, 250.0, -1000.0],
            [1000.0, 250.0, 1000.0],
            [-1000.0, 250.0, 1000.0],
        ],
        0,
    ));
    let p_drop = world_drop.resolve_character_movement_with_timer(
        Vec3::ZERO,
        Vec3::ZERO,
        &config,
        &mut timer,
    );
    assert_eq!(p_drop.y, 250.0);
    assert_eq!(timer, 60);

    // Grounded enemies never call `SCFreefallSwitch` (`0x0011e870` / `0x00538ab0`) in
    // `SLUS_202.28`, `SLPM_123.45`, or `sh2pc.exe`, so dropping > 100.0 mm must NOT arm `60`.
    let mut enemy_timer = 0;
    let p_enemy = world_drop.resolve_enemy_movement_with_timer(
        Vec3::ZERO,
        Vec3::ZERO,
        &config,
        &mut enemy_timer,
    );
    // Because enemies never set `0x10000` (`is_freefall == false`), `clCollectCharaPosition`
    // (`0x001321d0`) halves the first tick's vertical step (`0.0 -> 250.0` becomes `125.0`).
    assert_eq!(p_enemy.y, 125.0);
    assert_eq!(enemy_timer, 0);
}

#[test]
fn test_snap_player_transform_clears_stale_post_flag_timer() {
    let mut sim = crate::simulation::SimulationCore::default();
    sim.player_column.post_flag_timer = 45;
    sim.snap_player_transform(Vec3::new(100.0, 0.0, 200.0), 0.5);
    assert_eq!(sim.player_column.post_flag_timer, 0);
}

#[test]
fn test_combat_arena_separation_threads_and_writes_back_post_flag_timer() {
    let world = CollisionWorld::create_synthetic_room(2000.0, 2000.0, 3000.0, 0.0, 0.0);
    let mut arena = crate::combat::CombatArena::new();
    arena.ai.enemies.clear();
    arena.player_position = Vec3::new(925.0, 0.0, 925.0);
    arena.player_post_flag_timer = 60;
    arena.ai.maria.is_present = true;
    arena.ai.maria.position = Vec3::new(-925.0, 0.0, 925.0);
    arena.ai.maria.post_flag_timer = 30;
    arena.ai.spawn_enemy(
        crate::ai::creatures::EnemySpecies::LyingFigure,
        1,
        Vec3::new(925.0, 0.0, -925.0),
        0.0,
    );
    arena.ai.enemies[0].post_flag_timer = 20;

    arena.resolve_character_separations_with_collision(Some(&world));

    // Each actor in a corner (`hits.len() == 2`) hits `check_bg_to_chara` twice per
    // `cl_collect_chara_all` iteration (1 iteration when no char-char overlap occurs).
    assert_eq!(arena.player_post_flag_timer, 58);
    assert_eq!(arena.ai.maria.post_flag_timer, 28);
    assert_eq!(arena.ai.enemies[0].post_flag_timer, 18);
}

#[test]
fn test_classic_ps2_rail_aim_origin_uses_unified_chest_offset() {
    use crate::camera::CameraSnapshot;
    use crate::modern_camera::{GameplayCameraMode, ModernCameraRig, ModernCameraTickInput};

    let mut rig = ModernCameraRig::new();
    rig.active_mode = GameplayCameraMode::ClassicPs2Rail;
    let world = CollisionWorld::new();
    let timing = crate::timing::TimingConstants::default();
    let input = ModernCameraTickInput {
        character: crate::scenario::PlayableCharacter::James,
        player_pos: Vec3::new(100.0, 200.0, 300.0),
        player_yaw: 0.0,
        linear_speed: 0.0,
        right_stick_x: 0.0,
        right_stick_y: 0.0,
        extra_yaw_delta_rad: 0.0,
        extra_pitch_delta_rad: 0.0,
        sensitivity: 1.0,
        ready_weapon: false,
        quick_turn_pressed: false,
        shoulder_swap_pressed: false,
        in_bug_room: false,
    };
    let snap = CameraSnapshot {
        eye: Vec3::new(100.0, -1000.0, -2000.0),
        target: Vec3::new(100.0, -500.0, 300.0),
        up: Vec3::NEG_Y,
        fov_y: 45.0_f32.to_radians(),
    };
    let frame = rig.tick(&input, &snap, &world, &timing);
    assert_eq!(
        frame.aim_origin.y,
        200.0 + crate::combat::FALLBACK_WEAPON_CHEST_Y_OFFSET_MM
    );
}
