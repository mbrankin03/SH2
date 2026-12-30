use super::*;

#[test]
fn test_eddie_aiming_radius_and_super_armor() {
    let mut edb = EddieController::new(1, Vec3::ZERO, 0.0, true, DifficultyLevel::Normal);
    assert_eq!(edb.stats.max_health, 5000.0);
    assert_eq!(edb.ammo, 6);

    let target = PerceivableTarget::new(Vec3::new(0.0, 0.0, 2000.0), 0.0, true, false);
    edb.update(&target, DifficultyLevel::Normal, 1.0 / 60.0);
    assert_eq!(edb.state, EdbState::Shoot);
    edb.update(&target, DifficultyLevel::Normal, 1.0 / 60.0);
    edb.update(&target, DifficultyLevel::Normal, 1.0 / 60.0);
    assert_eq!(edb.radius_mm, 250.0);

    let hp_before = edb.stats.health;
    edb.receive_hit(100.0, 1, false, 0, DifficultyLevel::Normal);
    assert_eq!(edb.state, EdbState::Shoot);
    assert!((edb.stats.health - (hp_before - 40.0)).abs() < 1e-3);
}

#[test]
fn test_eddie_hyper_spray_speed_scale_pc_parity() {
    // Retail PC `FUN_004b0c60` (`0x004b0cc7`, `0x3dcccccd = 0.1f`) slows Eddie to `0.1` and
    // returns `0` without staggering, killing, or overwriting `speed_scale` with `0.5`.
    let mut edb = EddieController::new(1, Vec3::ZERO, 0.0, true, DifficultyLevel::Normal);
    edb.receive_hit(0.0, 0, true, 1, DifficultyLevel::Normal);
    assert_eq!(edb.speed_scale, 0.1);
    assert_eq!(edb.state, EdbState::Search);
    assert_eq!(edb.stats.health, 5000.0);
    assert!(!edb.non_stagger_hit_pending);

    // Spray power `0` (White / remapped Yellow) is a no-op returning immediately.
    edb.speed_scale = 1.0;
    edb.receive_hit(0.0, 0, true, 0, DifficultyLevel::Normal);
    assert_eq!(edb.speed_scale, 1.0);
    assert_eq!(edb.state, EdbState::Search);
    assert_eq!(edb.stats.health, 5000.0);

    // Spray power `>= 2` (Green) is lethal in Room 2.
    edb.receive_hit(0.0, 0, true, 2, DifficultyLevel::Normal);
    assert_eq!(edb.state, EdbState::Dead);
    assert_eq!(edb.stats.health, 0.0);
}
