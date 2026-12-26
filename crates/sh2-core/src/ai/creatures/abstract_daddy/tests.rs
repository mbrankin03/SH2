use super::*;
use std::f32::consts::PI;

#[test]
fn test_abstract_daddy_boss_init_and_rush_armor() {
    let mut pap = AbstractDaddyController::new(1, Vec3::ZERO, 0.0, true, DifficultyLevel::Normal);
    assert_eq!(pap.state, PapState::Chase);
    assert_eq!(pap.stats.max_health, 5000.0);
    assert_eq!(pap.stats.max_endurance, 600.0);

    pap.receive_hit(50.0, 1, false, 0, 0.1);
    assert_eq!(pap.state, PapState::Damage);
    let target = PerceivableTarget::new(Vec3::new(0.0, 0.0, 2000.0), 0.0, true, false);
    pap.anim_finished = true;
    pap.update(&target, 200.0, DifficultyLevel::Normal, 1.0 / 60.0);
    assert_eq!(pap.state, PapState::Rush);

    // In Rush, 7 light hits deal 0.4x (40.0) each without interrupting Rush, and the 8th light
    // hit breaks Rush into `PapState::Damage` (`sh2pc.exe 0x004b7411..0x004b7417`).
    let hp_before = pap.stats.health;
    for hit in 1..=7 {
        pap.receive_hit(100.0, 1, false, 0, 0.99);
        assert_eq!(
            pap.state,
            PapState::Rush,
            "Rush armor must hold on light hit #{hit}"
        );
    }
    assert!((pap.stats.health - (hp_before - 280.0)).abs() < 1e-3);
    pap.receive_hit(100.0, 1, false, 0, 0.0);
    assert_eq!(
        pap.state,
        PapState::Damage,
        "8th light hit must break Abstract Daddy out of Rush (`sh2pc 0x004b7415`)"
    );
}

#[test]
fn test_abstract_daddy_sight_rear_grab_and_no_damage_gate() {
    let mut pap = AbstractDaddyController::new(2, Vec3::ZERO, 0.0, false, DifficultyLevel::Normal);
    assert_eq!(pap.can_see_player(Vec3::new(0.0, 0.0, 500.0), 200.0), 2);
    assert_eq!(pap.can_see_player(Vec3::new(0.0, 0.0, 2600.0), 200.0), 0);
    // Invulnerable/held player (`enCheckNoDamageHuman`) cannot be grabbed (returns `1`, not `2`).
    assert_eq!(
        pap.can_see_player_ex(Vec3::new(0.0, 0.0, 500.0), 200.0, true),
        1
    );

    // Front grab (player facing PAP, `yaw = PI`, diff = PI > PI/2) -> `is_rear_grab = false`.
    let close_front = PerceivableTarget::new(Vec3::new(0.0, 0.0, 500.0), PI, true, false);
    pap.update(&close_front, 200.0, DifficultyLevel::Normal, 1.0 / 60.0);
    assert_eq!(pap.state, PapState::Attack);
    pap.update(&close_front, 200.0, DifficultyLevel::Normal, 1.0 / 60.0);
    assert!(!pap.is_rear_grab);
    assert_eq!(pap.radius_mm, 150.0);

    // Rear grab (player facing away, `yaw = 0`, diff = 0 <= PI/2) -> `is_rear_grab = true`.
    let mut rear_pap =
        AbstractDaddyController::new(3, Vec3::ZERO, 0.0, true, DifficultyLevel::Normal);
    let close_rear = PerceivableTarget::new(Vec3::new(0.0, 0.0, 500.0), 0.0, true, false);
    rear_pap.update(&close_rear, 200.0, DifficultyLevel::Normal, 1.0 / 60.0);
    assert_eq!(rear_pap.state, PapState::Attack);
    rear_pap.update(&close_rear, 200.0, DifficultyLevel::Normal, 1.0 / 60.0);
    assert!(rear_pap.is_rear_grab);
}
