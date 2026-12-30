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
    // Retail PC `FUN_004b0c60` (`0x004b0c74..0x004b0cd5`) calls `enReduceHP` (`FUN_004a6160`)
    // before branching on spray power, then writes `0x3dcccccd = 0.1f` (`0x004b0cc7`) and
    // returns `0` without staggering, killing, or overwriting `speed_scale` with `0.5`.
    // Use `ap = 1.0` matching `SH2_ATTACK_LIST[8..=9]` (`ATK_HYPER_SPRAY_1` / `ATK_HYPER_SPRAY_2`).
    let mut edb = EddieController::new(1, Vec3::ZERO, 0.0, true, DifficultyLevel::Normal);
    let end_0 = edb.stats.endurance;
    edb.receive_hit(1.0, 0, true, 1, DifficultyLevel::Normal);
    assert_eq!(edb.speed_scale, 0.1);
    assert_eq!(edb.state, EdbState::Search);
    assert_eq!(edb.stats.health, 4999.0);
    assert_eq!(edb.stats.endurance, end_0 - 1.0);
    assert!((edb.stats.hp_rate - (4999.0 / 5000.0) * 100.0).abs() < 1e-4);
    assert!(!edb.non_stagger_hit_pending);

    // Spray power `0` (White / remapped Yellow) still calls `enReduceHP`, leaves `speed_scale`
    // unchanged (`0x004b0cbf..0x004b0cc1: je 0x004b0e2b`), and returns `0` without staggering.
    edb.speed_scale = 1.0;
    edb.receive_hit(1.0, 0, true, 0, DifficultyLevel::Normal);
    assert_eq!(edb.speed_scale, 1.0);
    assert_eq!(edb.state, EdbState::Search);
    assert_eq!(edb.stats.health, 4998.0);
    assert_eq!(edb.stats.endurance, end_0 - 2.0);
    assert!((edb.stats.hp_rate - (4998.0 / 5000.0) * 100.0).abs() < 1e-4);

    // Spray power `>= 2` (Green) calls `enReduceHP` then zeroes HP and `hp_rate` (`0x004b0c9b`).
    edb.receive_hit(1.0, 0, true, 2, DifficultyLevel::Normal);
    assert_eq!(edb.state, EdbState::Dead);
    assert_eq!(edb.stats.health, 0.0);
    assert_eq!(edb.stats.hp_rate, 0.0);
    assert_eq!(edb.stats.endurance, end_0 - 3.0);
}
