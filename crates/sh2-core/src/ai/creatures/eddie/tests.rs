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
    // Retail PC `FUN_004b0c60` (`0x004b0c74..0x004b0cd5`) with signed `FUN_004a67b0`
    // (`0x004a67b0`: Purple `-1`, White/Yellow `0`, Green `2`):
    // Use `ap = 1.0` matching `SH2_ATTACK_LIST[8..=9]` (`ATK_HYPER_SPRAY_1` / `ATK_HYPER_SPRAY_2`).

    // --- Room 2 (`phase == 1`) ---
    let mut edb2 = EddieController::new(1, Vec3::ZERO, 0.0, true, DifficultyLevel::Normal);
    let end_0 = edb2.stats.endurance;

    // Purple (`-1`): calls `enReduceHP`, writes `0x3dcccccd = 0.1f`, does not stagger or kill.
    edb2.receive_hit(1.0, 0, true, -1, DifficultyLevel::Normal);
    assert_eq!(edb2.speed_scale, 0.1);
    assert_eq!(edb2.state, EdbState::Search);
    assert_eq!(edb2.stats.health, 4999.0);
    assert_eq!(edb2.stats.endurance, end_0 - 1.0);
    assert!((edb2.stats.hp_rate - (4999.0 / 5000.0) * 100.0).abs() < 1e-4);
    assert!(!edb2.non_stagger_hit_pending);

    // White / remapped Yellow (`0`): calls `enReduceHP`, leaves `speed_scale` unchanged.
    edb2.speed_scale = 1.0;
    edb2.receive_hit(1.0, 0, true, 0, DifficultyLevel::Normal);
    assert_eq!(edb2.speed_scale, 1.0);
    assert_eq!(edb2.state, EdbState::Search);
    assert_eq!(edb2.stats.health, 4998.0);
    assert_eq!(edb2.stats.endurance, end_0 - 2.0);
    assert!((edb2.stats.hp_rate - (4998.0 / 5000.0) * 100.0).abs() < 1e-4);

    // Green (`2`): calls `enReduceHP`, zeroes HP and `hp_rate`, transitions to `Dead`.
    edb2.receive_hit(1.0, 0, true, 2, DifficultyLevel::Normal);
    assert_eq!(edb2.state, EdbState::Dead);
    assert_eq!(edb2.stats.health, 0.0);
    assert_eq!(edb2.stats.hp_rate, 0.0);
    assert_eq!(edb2.stats.endurance, end_0 - 3.0);

    // --- Room 1 (`phase == 0`) ---
    // White / remapped Yellow (`0`): non-lethal, leaves `speed_scale` unchanged.
    let mut edb1 = EddieController::new(2, Vec3::ZERO, 0.0, false, DifficultyLevel::Normal);
    let r1_hp = edb1.stats.health;
    edb1.receive_hit(1.0, 0, true, 0, DifficultyLevel::Normal);
    assert_eq!(edb1.state, EdbState::Approach);
    assert_eq!(edb1.speed_scale, 1.0);
    assert_eq!(edb1.stats.health, r1_hp - 1.0);

    // Purple (`-1`): Room 1 finishes immediately (`phase == 0 && spray_power != 0` at `0x004b0c81..0x004b0c8c`).
    edb1.receive_hit(1.0, 0, true, -1, DifficultyLevel::Normal);
    assert_eq!(edb1.state, EdbState::Escape2);
    assert_eq!(edb1.stats.health, 0.0);
    assert_eq!(edb1.stats.hp_rate, 0.0);

    // Green (`2`): Room 1 finishes immediately -> `Escape2`.
    let mut edb1_green = EddieController::new(3, Vec3::ZERO, 0.0, false, DifficultyLevel::Normal);
    edb1_green.receive_hit(1.0, 0, true, 2, DifficultyLevel::Normal);
    assert_eq!(edb1_green.state, EdbState::Escape2);
    assert_eq!(edb1_green.stats.health, 0.0);
    assert_eq!(edb1_green.stats.hp_rate, 0.0);
}

#[test]
fn test_live_boss_hyper_spray_pipeline_parity() {
    use crate::ai::creatures::mary::{BosState, MaryBossController};
    use crate::ai::creatures::twin_pyramid_head::{OniState, TwinPyramidHeadController};
    use crate::ai::{ActiveEnemy, EnemyActor};
    use crate::combat::attack_list::{HyperSprayColor, ATK_HYPER_SPRAY_1};

    // 1. Room 1 Eddie (`phase == 0`): White & Yellow rejected by `enCheckDamage`;
    //    Purple and Green both immediately trigger `Escape2` with zeroed HP/hp_rate.
    let mut edb1 = EnemyActor::new(ActiveEnemy::Eddie(EddieController::new(
        10,
        Vec3::ZERO,
        0.0,
        false,
        DifficultyLevel::Normal,
    )));
    assert!(!edb1.receive_hyper_spray_hit(
        &ATK_HYPER_SPRAY_1,
        HyperSprayColor::White,
        DifficultyLevel::Normal,
    ));
    assert!(!edb1.receive_hyper_spray_hit(
        &ATK_HYPER_SPRAY_1,
        HyperSprayColor::Yellow,
        DifficultyLevel::Normal,
    ));
    assert!(edb1.receive_hyper_spray_hit(
        &ATK_HYPER_SPRAY_1,
        HyperSprayColor::Purple,
        DifficultyLevel::Normal,
    ));
    assert!(matches!(
        edb1.controller,
        ActiveEnemy::Eddie(ref e)
            if e.state == EdbState::Escape2 && e.stats.health == 0.0 && e.stats.hp_rate == 0.0
    ));

    let mut edb1_green = EnemyActor::new(ActiveEnemy::Eddie(EddieController::new(
        11,
        Vec3::ZERO,
        0.0,
        false,
        DifficultyLevel::Normal,
    )));
    assert!(edb1_green.receive_hyper_spray_hit(
        &ATK_HYPER_SPRAY_1,
        HyperSprayColor::Green,
        DifficultyLevel::Normal,
    ));
    assert!(matches!(
        edb1_green.controller,
        ActiveEnemy::Eddie(ref e)
            if e.state == EdbState::Escape2 && e.stats.health == 0.0 && e.stats.hp_rate == 0.0
    ));

    // 2. Room 2 Eddie (`phase == 1`): White & Yellow rejected; Purple slows to `0.1` without
    //    killing; Green kills (`Dead`, HP/hp_rate == 0).
    let mut edb2 = EnemyActor::new(ActiveEnemy::Eddie(EddieController::new(
        12,
        Vec3::ZERO,
        0.0,
        true,
        DifficultyLevel::Normal,
    )));
    assert!(!edb2.receive_hyper_spray_hit(
        &ATK_HYPER_SPRAY_1,
        HyperSprayColor::White,
        DifficultyLevel::Normal,
    ));
    assert!(!edb2.receive_hyper_spray_hit(
        &ATK_HYPER_SPRAY_1,
        HyperSprayColor::Yellow,
        DifficultyLevel::Normal,
    ));
    assert!(edb2.receive_hyper_spray_hit(
        &ATK_HYPER_SPRAY_1,
        HyperSprayColor::Purple,
        DifficultyLevel::Normal,
    ));
    assert!(matches!(
        edb2.controller,
        ActiveEnemy::Eddie(ref e)
            if e.state == EdbState::Search && e.speed_scale == 0.1 && e.stats.health > 0.0
    ));
    assert!(edb2.receive_hyper_spray_hit(
        &ATK_HYPER_SPRAY_1,
        HyperSprayColor::Green,
        DifficultyLevel::Normal,
    ));
    assert!(matches!(
        edb2.controller,
        ActiveEnemy::Eddie(ref e)
            if e.state == EdbState::Dead && e.stats.health == 0.0 && e.stats.hp_rate == 0.0
    ));

    // 3. Mary Phase 1: White & Yellow rejected; Purple (`-1`) non-lethal; Green (`2`) kills.
    let mut mary = EnemyActor::new(ActiveEnemy::MaryBoss(MaryBossController::new(
        13,
        Vec3::ZERO,
        0.0,
        false,
        DifficultyLevel::Normal,
    )));
    assert!(!mary.receive_hyper_spray_hit(
        &ATK_HYPER_SPRAY_1,
        HyperSprayColor::White,
        DifficultyLevel::Normal,
    ));
    assert!(!mary.receive_hyper_spray_hit(
        &ATK_HYPER_SPRAY_1,
        HyperSprayColor::Yellow,
        DifficultyLevel::Normal,
    ));
    assert!(mary.receive_hyper_spray_hit(
        &ATK_HYPER_SPRAY_1,
        HyperSprayColor::Purple,
        DifficultyLevel::Normal,
    ));
    assert!(matches!(
        mary.controller,
        ActiveEnemy::MaryBoss(ref m) if m.state != BosState::Dead && m.stats.health > 0.0
    ));
    assert!(mary.receive_hyper_spray_hit(
        &ATK_HYPER_SPRAY_1,
        HyperSprayColor::Green,
        DifficultyLevel::Normal,
    ));
    assert!(matches!(
        mary.controller,
        ActiveEnemy::MaryBoss(ref m) if m.state == BosState::Dead && m.stats.health == 0.0
    ));

    // 4. Twin Pyramid Head: White & Yellow rejected; Purple (`-1`) confuses; Green (`2`) zeroes HP.
    let mut oni = EnemyActor::new(ActiveEnemy::TwinPyramidHead(
        TwinPyramidHeadController::new(14, Vec3::ZERO, 0.0, 0, DifficultyLevel::Normal),
    ));
    assert!(!oni.receive_hyper_spray_hit(
        &ATK_HYPER_SPRAY_1,
        HyperSprayColor::White,
        DifficultyLevel::Normal,
    ));
    assert!(!oni.receive_hyper_spray_hit(
        &ATK_HYPER_SPRAY_1,
        HyperSprayColor::Yellow,
        DifficultyLevel::Normal,
    ));
    assert!(oni.receive_hyper_spray_hit(
        &ATK_HYPER_SPRAY_1,
        HyperSprayColor::Purple,
        DifficultyLevel::Normal,
    ));
    assert!(matches!(
        oni.controller,
        ActiveEnemy::TwinPyramidHead(ref t) if t.state == OniState::Confuse && t.stats.health > 0.0
    ));
    assert!(oni.receive_hyper_spray_hit(
        &ATK_HYPER_SPRAY_1,
        HyperSprayColor::Green,
        DifficultyLevel::Normal,
    ));
    assert!(matches!(
        oni.controller,
        ActiveEnemy::TwinPyramidHead(ref t) if t.stats.health == 0.0
    ));
}
