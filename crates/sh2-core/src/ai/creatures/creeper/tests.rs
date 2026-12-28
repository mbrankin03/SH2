use super::*;
use crate::ai::sensory::AiWallSource;
use sh2_assets::formats::cld::WallSegment;

#[test]
fn creeper_respects_hp_and_down_recovery_from_en_tyu() {
    let mut tyu =
        CreeperController::new_with_difficulty(1, Vec3::ZERO, 0.0, DifficultyLevel::Normal);
    assert_eq!(tyu.stats.health, 400.0);
    assert_eq!(tyu.stats.endurance, 150.0);
    assert_eq!(tyu.state, TyuState::Straight);

    // Non-lethal hit enters Down (sub_state = 1, stop timer = 30 ticks) — NOT instant death!
    tyu.receive_damage(100.0, 50.0, false);
    assert_eq!(tyu.state, TyuState::Down);
    assert_eq!(tyu.sub_state, 1);
    assert_eq!(tyu.stats.health, 300.0);
    assert_eq!(tyu.timer_ticks, 30.0);

    // After 30 ticks with endurance > 0, recovers to Chase
    let target = PerceivableTarget::new(Vec3::new(0.0, 0.0, 400.0), 0.0, false, false);
    for _ in 0..31 {
        tyu.update(&target, 1.0 / 60.0);
    }
    assert_eq!(tyu.state, TyuState::Chase);

    // Knockdown (endurance <= 0) uses 400-tick down timer and recovers +100 HP into Escape
    tyu.receive_damage(150.0, 200.0, false);
    assert_eq!(tyu.state, TyuState::Down);
    assert_eq!(tyu.timer_ticks, 400.0);
    for _ in 0..401 {
        tyu.update(&target, 1.0 / 60.0);
    }
    assert_eq!(tyu.state, TyuState::Escape);
    assert_eq!(tyu.stats.health, 250.0);
}

#[test]
fn creeper_attack_and_escape_match_en_tyu_can_see_player() {
    let mut tyu =
        CreeperController::new_with_difficulty(2, Vec3::ZERO, 0.0, DifficultyLevel::Normal);
    // Within 150mm & forward cone -> Attack
    let close = PerceivableTarget::new(Vec3::new(0.0, 0.0, 120.0), 0.0, false, false);
    assert_eq!(tyu.can_see_player(&close), 2);
    tyu.update(&close, 1.0 / 60.0);
    assert_eq!(tyu.state, TyuState::Attack);
    // Attack lasts 30 ticks on Normal, then transitions to Escape (repeat_roll 0.5 >= 0.1)
    for _ in 0..32 {
        tyu.update(&close, 1.0 / 60.0);
    }
    assert_eq!(tyu.state, TyuState::Escape);
}

#[test]
fn creeper_lethal_wall_hit_falls_before_dying_countdown() {
    let mut tyu = CreeperController::new_with_difficulty(
        3,
        Vec3::new(0.0, -500.0, 0.0),
        0.0,
        DifficultyLevel::Normal,
    );
    tyu.state = TyuState::OnWall;
    tyu.receive_damage(1000.0, 100.0, false);
    assert_eq!(tyu.state, TyuState::Down);
    assert_eq!(tyu.sub_state, -1);

    let floor_target = PerceivableTarget::new(Vec3::ZERO, 0.0, false, false);
    // Falls at 1500 mm/s from y = -500 to y = 0 -> lands into sub_state == 2 (dying countdown)
    for _ in 0..30 {
        tyu.update(&floor_target, 1.0 / 60.0);
    }
    assert_eq!(tyu.position.y, 0.0);
    assert_eq!(tyu.sub_state, 2);
}

#[test]
fn creeper_en_tyu_check_near_wall_sets_exact_rot_z_and_50mm_standoff() {
    // Wall along X = 200.0 mm (facing -X toward the bug at X = 0.0, normal = [-1, 0]).
    // `enTYUCheckNearWall` (`0x00167090:1383-1385`): `rot_z = normalize(PI - atan2(-1, 0)) = -PI/2`,
    // standoff `50.0` mm -> `position.x = 150.0`.
    let wall = WallSegment {
        start: [200.0, -1000.0],
        end: [200.0, 1000.0],
        y_top: -2000.0,
        y_bottom: 100.0,
        group: 1,
        material: 0,
    };
    let mut tyu = CreeperController::new_with_subtype(
        4,
        Vec3::new(0.0, -500.0, 0.0),
        0.0,
        DifficultyLevel::Normal,
        1,
    );
    let target = PerceivableTarget::new(Vec3::ZERO, 0.0, false, false);
    tyu.update_with_wall_source(&target, AiWallSource::Slice(&[wall]), 1.0 / 60.0);

    assert_eq!(tyu.sub_state, 1);
    assert!((tyu.position.x - 150.0).abs() < 1e-2);
    let (rot_x, rot_z) = tyu.orientation_xz();
    assert!((rot_x - FRAC_PI_2).abs() < 1e-5);
    assert!(
        (rot_z - (-FRAC_PI_2)).abs() < 1e-4,
        "expected rot_z = -PI/2 for -X wall normal, got {rot_z}"
    );
    // Verify `sceVu0RotMatrix` (`EulerRot::XYZ`: `R_x(rot_x) * R_y(yaw) * R_z(rot_z)`) maps local
    // belly `(0, +1, 0)` directly into the wall `(+1, 0, 0)` (`-wall_normal`).
    let m = glam::Mat4::from_euler(glam::EulerRot::XYZ, rot_x, tyu.yaw, rot_z);
    let belly = m.transform_vector3(Vec3::Y);
    assert!(
        (belly - Vec3::X).length() < 1e-4,
        "Creeper belly must press into +X wall, got {belly:?}"
    );
}
