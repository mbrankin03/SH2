use super::*;
use crate::collision::CollisionWorld;
use sh2_assets::formats::cld::{FloorTriangle, WallSegment};

#[test]
fn test_maria_following_hysteresis_matches_mar_main_close_to() {
    let mut maria = MariaCompanionController::default();
    maria.spawn(Vec3::new(0.0, 0.0, 0.0), 0.0);

    // < 1000mm: Stand
    maria.update(Vec3::new(0.0, 0.0, 800.0), 0.0, &[], 0.016);
    assert_eq!(maria.main_state, MariaMainState::Stand);
    assert_eq!(maria.sub_state, MariaSubState::Stand);
    assert_eq!(maria.state, MariaState::Stand);

    // 1500mm (> 1000mm walk threshold, < 2000mm run threshold): CloseTo -> Walk
    maria.update(Vec3::new(0.0, 0.0, 1500.0), 0.0, &[], 0.016);
    assert_eq!(maria.main_state, MariaMainState::CloseTo);
    assert_eq!(maria.sub_state, MariaSubState::Walk);
    assert_eq!(maria.state, MariaState::Walk);

    // 2200mm (>= 2000mm run threshold): CloseTo -> Run
    maria.update(Vec3::new(0.0, 0.0, 2200.0), 0.0, &[], 0.016);
    assert_eq!(maria.main_state, MariaMainState::CloseTo);
    assert_eq!(maria.sub_state, MariaSubState::Run);
    assert_eq!(maria.state, MariaState::Run);
}

#[test]
fn test_maria_panic_boredom_fatigue_and_damage() {
    let mut maria = MariaCompanionController::default();
    maria.spawn(Vec3::new(0.0, 0.0, 0.0), 0.0);

    // Enemy within 1500mm with `idle_timer < 6.0` stays `Stand` (`MariaUpdateStatusExecPhase1` `0x00226e40`).
    let enemies = [Vec3::new(500.0, 0.0, 500.0)];
    maria.update(Vec3::new(0.0, 0.0, 800.0), 0.0, &enemies, 0.016);
    assert_eq!(maria.main_state, MariaMainState::Stand);
    assert_eq!(maria.sub_state, MariaSubState::Stand);
    assert_eq!(maria.state, MariaState::Stand);

    // No enemy with `idle_timer >= 6.0` -> Boredom / Relax
    maria.idle_timer = MARIA_IDLE_THRESHOLD_SECS;
    maria.update(Vec3::new(0.0, 0.0, 800.0), 0.0, &[], 0.016);
    assert_eq!(maria.main_state, MariaMainState::Boredom);
    assert_eq!(maria.sub_state, MariaSubState::Relax);

    // Enemy within 1500mm with `idle_timer >= 6.0` -> Alert / Afraid (Panic)
    maria.idle_timer = MARIA_IDLE_THRESHOLD_SECS;
    maria.update(Vec3::new(0.0, 0.0, 800.0), 0.0, &enemies, 0.016);
    assert_eq!(maria.main_state, MariaMainState::Alert);
    assert_eq!(maria.sub_state, MariaSubState::Afraid);
    assert_eq!(maria.state, MariaState::Panic);

    // Completing the non-looping `COWER_PANIC` clip (after the `8/60s` Mode 4 crossfade hold from
    // `SH2-487` / `0x00101f30`) resets `idle_timer` (`mar_sub_afraid` `0x002251a0`).
    let cower_dur = maria.anim.current_clip().duration_seconds();
    let blend_dur = maria.anim.transition_duration();
    maria.update(
        Vec3::new(0.0, 0.0, 800.0),
        0.0,
        &enemies,
        blend_dur + cower_dur + 0.016,
    );
    // Next tick observes `is_clip_finished()` and resets `idle_timer = 0.0`.
    maria.update(Vec3::new(0.0, 0.0, 800.0), 0.0, &enemies, 0.016);
    assert_eq!(maria.idle_timer, 0.0);
    // Following tick sees `idle_timer < 6.0` in Phase 1 and returns to `Stand`.
    maria.update(Vec3::new(0.0, 0.0, 800.0), 0.0, &enemies, 0.016);
    assert_eq!(maria.main_state, MariaMainState::Stand);

    // Priority: `Recover` (`fatigue >= 400`) overrides `Alert` and `Boredom`
    maria.idle_timer = MARIA_IDLE_THRESHOLD_SECS;
    maria.fatigue_ticks = 450;
    maria.update(Vec3::new(0.0, 0.0, 800.0), 0.0, &enemies, 0.016);
    assert_eq!(maria.main_state, MariaMainState::Recover);
    assert_eq!(maria.sub_state, MariaSubState::Tired);

    // Priority: `CloseTo` (`dist > 1000mm`) overrides `Recover` and `Alert`
    maria.update(Vec3::new(0.0, 0.0, 1500.0), 0.0, &enemies, 0.016);
    assert_eq!(maria.main_state, MariaMainState::CloseTo);
    assert_eq!(maria.sub_state, MariaSubState::Walk);

    // Friendly fire 0.1x (`MariaCheckDamage` 0x002270d0)
    maria.health = 80.0;
    maria.receive_damage(100.0, true);
    assert_eq!(maria.health, 70.0);
    assert_eq!(maria.main_state, MariaMainState::Damaged);
    assert_eq!(maria.sub_state, MariaSubState::Damage);

    // Hit while `invuln_timer > 0.0` (`mar_muteki_set`) is ignored
    maria.receive_damage(100.0, false);
    assert_eq!(maria.health, 70.0);

    // Once invulnerability expires, fatal enemy damage kills Maria
    maria.invuln_timer = 0.0;
    maria.receive_damage(100.0, false);
    assert_eq!(maria.health, 0.0);
    assert_eq!(maria.state, MariaState::Dead);
    assert!(maria.is_dead());
}

#[test]
fn test_enemy_target_arbitration() {
    let mut maria = MariaCompanionController::default();
    maria.spawn(Vec3::new(0.0, 0.0, 1000.0), 0.0);
    assert!(maria.should_enemy_target_maria(Vec3::new(0.0, 0.0, 800.0), Vec3::ZERO));
    maria.state = MariaState::Dead;
    assert!(!maria.should_enemy_target_maria(Vec3::new(0.0, 0.0, 800.0), Vec3::ZERO));
}

#[test]
fn test_maria_init_on_connect_500mm_offset() {
    let mut maria = MariaCompanionController::default();
    let james_pos = Vec3::new(1000.0, -250.0, 2000.0);
    let james_yaw = std::f32::consts::FRAC_PI_2; // +X
    maria.teleport_on_room_connect(james_pos, james_yaw);
    assert!(maria.is_present);
    assert!((maria.position.x - 1500.0).abs() < 1e-3);
    assert!((maria.position.y - (-250.0)).abs() < 1e-3);
    assert!((maria.position.z - 2000.0).abs() < 1e-3);
    assert!((maria.yaw - (-std::f32::consts::FRAC_PI_2)).abs() < 1e-3);
}

#[test]
fn test_maria_cld_wall_slide_and_floor_probe() {
    let mut world = CollisionWorld::new();
    // Solid wall across Z = 500.0 blocking forward movement along +Z (normal -Z)
    world.walls.push(WallSegment {
        start: [-2000.0, 500.0],
        end: [2000.0, 500.0],
        y_top: -2000.0,
        y_bottom: 1000.0,
        group: 1,
        material: 0,
    });
    // Flat floor at Y = -120.0 (two triangles covering [-2000..2000]^2)
    world.floors.push(FloorTriangle::new(
        [
            [-2000.0, -120.0, -2000.0],
            [2000.0, -120.0, -2000.0],
            [2000.0, -120.0, 2000.0],
        ],
        0,
    ));
    world.floors.push(FloorTriangle::new(
        [
            [-2000.0, -120.0, -2000.0],
            [2000.0, -120.0, 2000.0],
            [-2000.0, -120.0, 2000.0],
        ],
        0,
    ));

    let mut maria = MariaCompanionController::default();
    maria.spawn(Vec3::new(0.0, 0.0, 200.0), 0.0);
    for _ in 0..30 {
        maria.update_with_collision(
            Vec3::new(0.0, -120.0, 2500.0),
            0.0,
            &[],
            Some(&world),
            1.0 / 60.0,
        );
    }
    // Maria should be blocked before Z = 500.0 - 150.0 (350.0) and snapped to floor Y = -120.0.
    assert!(
        maria.position.z <= 360.0,
        "Maria should not penetrate .cld wall at Z=500, got z={}",
        maria.position.z
    );
    assert!(
        (maria.position.y - (-120.0)).abs() < 1.0,
        "MariaSetHeight should snap Y to floor -120.0, got y={}",
        maria.position.y
    );
}
