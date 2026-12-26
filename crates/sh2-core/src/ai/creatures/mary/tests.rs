use super::*;
use std::f32::consts::PI;

#[test]
fn test_mary_boss_obstacle_fallback_hover_sway_and_pity_timer() {
    let mut mary = MaryBossController::new(
        1,
        Vec3::new(58_800.0, BOS_HOVER_CENTER_Y_MM, 58_700.0),
        0.0,
        false,
        DifficultyLevel::Normal,
    );
    assert!(mary.over_floor_obstacle());
    let player = PerceivableTarget::new(
        Vec3::new(58_800.0, BOS_HOVER_CENTER_Y_MM, 59_250.0),
        PI,
        true,
        false,
    );
    // Hover sway (`hover_mode == 0`) applies sway_y_sample (`-100.0`) to `vel_y_hover`.
    let far_player = PerceivableTarget::new(
        Vec3::new(58_800.0, BOS_HOVER_CENTER_Y_MM, 59_700.0),
        PI,
        true,
        false,
    );
    mary.update(
        &far_player,
        false,
        -100.0,
        DifficultyLevel::Normal,
        1.0 / 60.0,
    );
    assert!(mary.vel_y_hover < 0.0);

    mary.update(&player, false, 0.0, DifficultyLevel::Normal, 1.0 / 60.0);
    assert_eq!(mary.state, BosState::Attack2);

    mary.last_bullet_timer_ticks = 1.0;
    mary.update(&player, true, 0.0, DifficultyLevel::Normal, 1.0 / 60.0);
    assert!(mary.phase1_cleared_event);
    assert_eq!(mary.state, BosState::Dead);
}
