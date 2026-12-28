use super::*;
use crate::collision::character::{CharacterCylinder, CharacterId};
use crate::collision::raycast::EyeHitKind;
use sh2_assets::formats::cld::{parse_cld, FloorTriangle, HitPolyColumn, HitPolyPlane};

fn make_floor_quad(y: f32, half: f32, material: u32) -> HitPolyPlane {
    // Retail `.cld` floor winding: `(p[2] - p[0]) × (p[1] - p[0])` points upward (`-Y`).
    HitPolyPlane {
        kind: 0,
        shape: 1,
        wall_id: 0,
        weight: 0,
        material,
        flg: 0,
        p: [
            [-half, y, -half, 1.0],
            [-half, y, half, 1.0],
            [half, y, half, 1.0],
            [half, y, -half, 1.0],
        ],
    }
}

fn make_wall_quad(z: f32, half_x: f32, y_top: f32, y_bottom: f32, material: u32) -> HitPolyPlane {
    HitPolyPlane {
        kind: 1,
        shape: 1,
        wall_id: 0,
        weight: 0,
        material,
        flg: 0,
        p: [
            [-half_x, y_top, z, 1.0],
            [half_x, y_top, z, 1.0],
            [half_x, y_bottom, z, 1.0],
            [-half_x, y_bottom, z, 1.0],
        ],
    }
}

#[test]
fn test_player_set_height_normal_stage_0e_step_snap_freefall_and_fall() {
    let mut world = CollisionWorld::new();
    // Floor at Y = 0.0
    world.raw_floors.push(make_floor_quad(0.0, 1000.0, 0));
    let dt = 1.0 / 60.0;
    let mut state = PlayerHeightState::default();

    // 1. Step-snap within <= 100 mm drop (pos.y = -80.0, floor = 0.0 -> snap to 0.0, no freefall)
    let res = player_set_height(
        &world,
        Vec3::new(0.0, -80.0, 0.0),
        Vec3::new(0.0, -80.0, -10.0),
        0.0,
        dt,
        0x01,
        false,
        &mut state,
    );
    assert!(res.floor_hit);
    assert_eq!(res.new_y, 0.0);
    assert!(!res.is_freefall);
    assert!(!res.trigger_fall_state);
    assert_eq!(state.fall_velocity, 0.0);

    // 2. Drop > 100 mm and <= 250 mm (pos.y = -150.0, floor = 0.0 -> freefall 9.8*dt^2, no Fall state)
    let res_ff = player_set_height(
        &world,
        Vec3::new(0.0, -150.0, 0.0),
        Vec3::new(0.0, -150.0, -10.0),
        0.0,
        dt,
        0x01,
        false,
        &mut state,
    );
    assert!(res_ff.is_freefall);
    assert!(!res_ff.trigger_fall_state);
    assert!((state.fall_velocity - (9.8 * dt * dt)).abs() < 1e-6);

    // 3. Drop > 250 mm (pos.y = -300.0, floor = 0.0 -> freefall + Fall state triggered)
    let res_fall = player_set_height(
        &world,
        Vec3::new(0.0, -300.0, 0.0),
        Vec3::new(0.0, -300.0, -10.0),
        0.0,
        dt,
        0x01,
        false,
        &mut state,
    );
    assert!(res_fall.is_freefall);
    assert!(res_fall.trigger_fall_state);

    // 4. Stage 0x0e extended ±2100 mm ray reaches floor at +1800 mm below feet, while normal +1500 mm does not
    let mut deep_world = CollisionWorld::new();
    deep_world
        .raw_floors
        .push(make_floor_quad(1800.0, 1000.0, 0));
    let mut st_norm = PlayerHeightState::default();
    let res_norm = player_set_height(
        &deep_world,
        Vec3::ZERO,
        Vec3::ZERO,
        0.0,
        dt,
        0x01,
        false,
        &mut st_norm,
    );
    assert!(!res_norm.floor_hit);

    let mut st_0e = PlayerHeightState::default();
    let res_0e = player_set_height(
        &deep_world,
        Vec3::ZERO,
        Vec3::ZERO,
        0.0,
        dt,
        STAGE_ID_EXTENDED_HEIGHT_RAY,
        false,
        &mut st_0e,
    );
    assert!(res_0e.floor_hit);
    assert_eq!(st_0e.floor_y, 1800.0);
}

#[test]
fn test_cl_collect_chara_position_y_halving() {
    // At 60 fps, threshold is 600.0 / 60.0 = 10.0 mm/frame
    // Delta = 4.0 mm (<= 10.0) -> no halving
    assert_eq!(
        cl_collect_chara_position_y_smooth(0.0, -4.0, 60.0, false),
        -4.0
    );
    // Delta = 20.0 mm (> 10.0) and NOT freefalling -> halved halfway back to prev_y (-10.0)
    assert_eq!(
        cl_collect_chara_position_y_smooth(0.0, -20.0, 60.0, false),
        -10.0
    );
    // Same delta while freefalling (0x10000 set) -> NO halving
    assert_eq!(
        cl_collect_chara_position_y_smooth(0.0, -20.0, 60.0, true),
        -20.0
    );
}

#[test]
fn test_player_probes_and_cl_check_hit_eyes_modes() {
    let mut world = CollisionWorld::new();
    // Solid wall at Z = 200 (within 250 mm wall_ahead threshold)
    world
        .raw_walls
        .push(make_wall_quad(200.0, 1000.0, -2000.0, 100.0, 0));
    // Chainlink fence (material 9 = Thru) at Z = 100
    world
        .raw_walls
        .push(make_wall_quad(100.0, 1000.0, -2000.0, 100.0, 9));
    // Invisible boundary (material 12 = Thru) at Z = 50
    world
        .raw_walls
        .push(make_wall_quad(50.0, 1000.0, -2000.0, 100.0, 12));
    // Side wall (swd) at Z = 30
    world
        .raw_side_walls
        .push(make_wall_quad(30.0, 1000.0, -2000.0, 100.0, 0));
    // Floor at Y = 0
    world.raw_floors.push(make_floor_quad(0.0, 1000.0, 0));
    // Static BG column at X = 400, Z = 0, radius = 50
    world.columns.push(HitPolyColumn {
        kind: 0,
        shape: 0,
        wall_id: 0,
        weight: 0,
        material: 0,
        flg: 0,
        center_x: 400.0,
        y_bottom: 100.0,
        center_z: 0.0,
        y_top: -2000.0,
        radius: 50.0,
    });

    let origin = Vec3::new(0.0, -500.0, 0.0);
    let target = Vec3::new(0.0, -500.0, 500.0);

    // Mode Thru (1): skips material 9, 11, 12 and swd -> hits solid wall at Z = 200
    let h_thru = world
        .check_hit_eyes(origin, target, EyeRayMode::Thru, None, &[])
        .expect("Thru must hit solid wall");
    assert_eq!(h_thru.kind, EyeHitKind::Plane);
    assert!((h_thru.point.z - 200.0).abs() < 1e-2);

    // Mode NoThru (0): skips only material 12 and swd -> hits chainlink fence at Z = 100
    let h_nothru = world
        .check_hit_eyes(origin, target, EyeRayMode::NoThru, None, &[])
        .expect("NoThru must hit material 9 fence");
    assert!((h_nothru.point.z - 100.0).abs() < 1e-2);

    // Mode AllNoThru (2): hits swd at Z = 30
    let h_all = world
        .check_hit_eyes(origin, target, EyeRayMode::AllNoThru, None, &[])
        .expect("AllNoThru must hit swd");
    assert!((h_all.point.z - 30.0).abs() < 1e-2);

    // BG column raycast along +X (yaw + PI/2) via PlayerCheckSideLine
    let side = player_check_side_line(&world, Vec3::ZERO, 0.0, None);
    let rhit = side
        .right_hit
        .expect("Right side ray must hit BG column at X=400");
    assert_eq!(rhit.kind, EyeHitKind::BgColumn);
    assert!((rhit.point.x - 350.0).abs() < 1e-2);

    // PlayerCheckStraightLine along +Z: hits Z=100 (< 250 mm -> wall_ahead = true)
    let straight = player_check_straight_line(&world, Vec3::ZERO, -800.0, 0.0, 0.0, false, None);
    assert!(straight.head_hit.is_some());
    assert!(straight.wall_ahead);
    assert!((straight.hit_xz_dist - 100.0).abs() < 1.0);

    // PlayerCheckFootLine hits floor at Y=0 with normalized normal
    let feet = player_check_foot_line(
        &world,
        Vec3::new(-20.0, -5.0, 0.0),
        Vec3::new(20.0, -5.0, 0.0),
    );
    let lf = feet.left_foot_hit.expect("Left foot must hit floor");
    assert!((lf.point.y - 0.0).abs() < 1e-2);
    assert!((lf.normal.length() - 1.0).abs() < 1e-3);

    // Character cylinder hit test (excluding self)
    let enemy = CharacterCylinder::james(CharacterId(2), Vec3::new(-300.0, 0.0, 0.0));
    let h_char = world
        .check_hit_eyes(
            Vec3::new(0.0, -500.0, 0.0),
            Vec3::new(-600.0, -500.0, 0.0),
            EyeRayMode::Thru,
            Some(CharacterId(1)),
            &[enemy],
        )
        .expect("Ray must hit enemy character hit_col");
    assert_eq!(h_char.kind, EyeHitKind::Character);
    assert_eq!(h_char.character_id, Some(CharacterId(2)));
    let _ = FloorTriangle::new([[0.0; 3]; 3], 0);
}

#[test]
fn test_retail_er01_cld_player_set_height_and_eye_rays() {
    let cld_path = std::path::Path::new(
        "../../Silent-Hill-2-Restless-Dreams_Win_EN_Full-Rip/Silent Hill 2/data/bg/er/er01.cld",
    );
    if !cld_path.exists() {
        return;
    }
    let bytes = std::fs::read(cld_path).expect("read er01.cld");
    let cld = parse_cld(&bytes).expect("parse er01.cld");
    let world = CollisionWorld::from_cld(&cld);
    let spawn = world
        .find_safe_spawn_point(0.0, 0.0)
        .expect("er01 spawn point");

    let mut hstate = PlayerHeightState::default();
    let res = player_set_height(
        &world,
        Vec3::new(spawn.x, spawn.y - 50.0, spawn.z),
        spawn,
        0.0,
        1.0 / 60.0,
        0x01,
        false,
        &mut hstate,
    );
    assert!(
        res.floor_hit,
        "PlayerSetHeight must hit retail er01.cld floor"
    );
    assert!(!res.is_freefall);
    assert!((res.new_y - spawn.y).abs() < 5.0);
}
