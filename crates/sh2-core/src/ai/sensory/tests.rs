use super::*;

#[test]
fn test_flashlight_beam_detection() {
    let player_pos = Vec3::new(0.0, 0.0, 0.0);
    let player_yaw = 0.0;
    let enemy_pos_ahead = Vec3::new(0.0, 0.0, 2000.0);
    let enemy_pos_behind = Vec3::new(0.0, 0.0, -2000.0);

    assert!(is_lit_by_flashlight(
        enemy_pos_ahead,
        player_pos,
        player_yaw,
        true
    ));
    assert!(!is_lit_by_flashlight(
        enemy_pos_ahead,
        player_pos,
        player_yaw,
        false
    ));
    assert!(!is_lit_by_flashlight(
        enemy_pos_behind,
        player_pos,
        player_yaw,
        true
    ));
}

#[test]
fn test_world_condition_4_states() {
    assert_eq!(
        RoomLighting::from_world_condition(false, true, false),
        RoomLighting::Day
    );
    assert_eq!(
        RoomLighting::from_world_condition(true, true, true),
        RoomLighting::NightOutdoorLightOn
    );
    assert_eq!(
        RoomLighting::from_world_condition(true, false, true),
        RoomLighting::NightIndoorLightOn
    );
    assert_eq!(
        RoomLighting::from_world_condition(true, false, false),
        RoomLighting::NightLightOff
    );
}

#[test]
fn test_sensory_scu_dark_vs_lit() {
    let profile = SensoryProfile::lying_figure();
    let enemy_pos = Vec3::ZERO;
    let enemy_yaw = 0.0;
    let target = PerceivableTarget::new(Vec3::new(0.0, 0.0, 2500.0), PI, false, false);

    let (notice_lit, _) = evaluate_sensory(
        &profile,
        enemy_pos,
        enemy_yaw,
        0.0,
        &target,
        RoomLighting::Lit,
        DifficultyLevel::Normal,
        0.016,
    );
    assert_eq!(notice_lit, SensoryNotice::VisualContact);

    // NightLightOff: sight 1000mm, feel_range override 500mm -> 2500mm is undetected
    let (notice_dark, _) = evaluate_sensory(
        &profile,
        enemy_pos,
        enemy_yaw,
        0.0,
        &target,
        RoomLighting::NightLightOff,
        DifficultyLevel::Normal,
        0.016,
    );
    assert_eq!(notice_dark, SensoryNotice::None);
}

#[test]
fn test_sensory_hearing_difficulty_indexed_no_run_hack() {
    let profile = SensoryProfile::mannequin();
    let enemy_pos = Vec3::ZERO;
    let enemy_yaw = 0.0;
    // Behind enemy at 1200mm: Normal feel range is 1000mm (no *1.5 run hack), Hard is 1500mm.
    let running_target = PerceivableTarget::new(Vec3::new(0.0, 0.0, -1200.0), 0.0, false, true);

    let (notice_normal, _) = evaluate_sensory(
        &profile,
        enemy_pos,
        enemy_yaw,
        0.0,
        &running_target,
        RoomLighting::Day,
        DifficultyLevel::Normal,
        0.016,
    );
    assert_eq!(notice_normal, SensoryNotice::None);

    let (notice_hard, _) = evaluate_sensory(
        &profile,
        enemy_pos,
        enemy_yaw,
        0.0,
        &running_target,
        RoomLighting::Day,
        DifficultyLevel::Hard,
        0.016,
    );
    assert_eq!(notice_hard, SensoryNotice::AuditoryContact);
}

#[test]
fn test_nurse_dual_attack_cones() {
    let profile = SensoryProfile::nurse();
    // 1300mm straight ahead (0 deg < 5 deg) in lit room -> InLungeRange (code 3)
    let lunge_target = PerceivableTarget::new(Vec3::new(0.0, 0.0, 1300.0), PI, false, false);
    let (notice_lunge, _) = evaluate_sensory(
        &profile,
        Vec3::ZERO,
        0.0,
        0.0,
        &lunge_target,
        RoomLighting::NightIndoorLightOn,
        DifficultyLevel::Normal,
        0.016,
    );
    assert_eq!(notice_lunge, SensoryNotice::InLungeRange);

    // Same lunge target in NightLightOff -> lunge disabled, > 1000mm sight -> None
    let (notice_dark, _) = evaluate_sensory(
        &profile,
        Vec3::ZERO,
        0.0,
        0.0,
        &lunge_target,
        RoomLighting::NightLightOff,
        DifficultyLevel::Normal,
        0.016,
    );
    assert_eq!(notice_dark, SensoryNotice::None);

    // 700mm at 20 deg (< 30 deg, < 900mm) -> InAttackRange (code 2)
    let angle = 20.0_f32.to_radians();
    let close_target = PerceivableTarget::new(
        Vec3::new(700.0 * angle.sin(), 0.0, 700.0 * angle.cos()),
        PI,
        false,
        false,
    );
    let (notice_close, _) = evaluate_sensory(
        &profile,
        Vec3::ZERO,
        0.0,
        0.0,
        &close_target,
        RoomLighting::NightLightOff,
        DifficultyLevel::Normal,
        0.016,
    );
    assert_eq!(notice_close, SensoryNotice::InAttackRange);
}

#[test]
fn test_check_hit_eyes_cld_los() {
    let wall = WallSegment {
        start: [-500.0, 1000.0],
        end: [500.0, 1000.0],
        y_top: -2000.0,
        y_bottom: 200.0,
        group: 1,
        material: 0,
    };
    let eye_from = Vec3::new(0.0, -750.0, 0.0);
    let eye_to = Vec3::new(0.0, -750.0, 2000.0);

    // Clear LOS returns -2000.0
    assert!((check_hit_eyes(eye_from, eye_to, &[]) + 2000.0).abs() < 1e-3);
    // Wall at Z=1000 returns +1000.0
    assert!((check_hit_eyes(eye_from, eye_to, &[wall]) - 1000.0).abs() < 1e-3);
}
