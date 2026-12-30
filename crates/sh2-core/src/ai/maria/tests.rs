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

    // Friendly fire 0.1x (`MariaCheckDamage` 0x002270d0 / `FUN_0052d630` 0x0052d630).
    // `invuln_timer` stays 0.0 during the damage animation; `main_state == Damaged` blocks hits.
    maria.health = 80.0;
    maria.receive_damage(100.0, true);
    assert_eq!(maria.health, 70.0);
    assert_eq!(maria.main_state, MariaMainState::Damaged);
    assert_eq!(maria.sub_state, MariaSubState::Damage);
    assert_eq!(maria.invuln_timer, 0.0);

    // Hit while `main_state == Damaged` (`DAT_011b6e35` / `DAT_01fb0f4b`) is ignored.
    maria.receive_damage(100.0, false);
    assert_eq!(maria.health, 70.0);

    // Advance until damage animation finishes (`mar_sub_damage` 0x00225690 / 0x0052cc66);
    // exiting `Damaged` -> `Stand` arms `invuln_timer = 2.0s` (`mar_muteki_set` 0x002249c0 / 0x0052a60c).
    let james_pos = Vec3::new(0.0, 0.0, 800.0);
    for _ in 0..180 {
        maria.update(james_pos, 0.0, &[], 1.0 / 60.0);
        if maria.main_state != MariaMainState::Damaged {
            break;
        }
    }
    assert_eq!(maria.main_state, MariaMainState::Stand);
    assert_eq!(maria.sub_state, MariaSubState::Stand);
    assert!((maria.invuln_timer - MARIA_INVULN_SECS).abs() < 1e-4);

    // Hit while post-damage `invuln_timer > 0.0` is also ignored.
    let hp_before_invuln_hit = maria.health;
    maria.receive_damage(100.0, false);
    assert_eq!(maria.health, hp_before_invuln_hit);

    // Once invulnerability expires, fatal enemy damage latches `fatal_damage_latched`
    // (`DAT_011b6e36` / `DAT_01fb0f4c`), plays `Downed` until clip finish, and then sets
    // `death_anim_finished` + `MariaState::Dead` without arming `invuln_timer`.
    maria.invuln_timer = 0.0;
    maria.receive_damage(100.0, false);
    assert_eq!(maria.health, 0.0);
    assert!(maria.is_fatal_latched());
    assert!(!maria.is_death_anim_finished());
    assert_eq!(maria.state, MariaState::Downed);
    assert!(maria.is_dead());
    for _ in 0..180 {
        maria.update(james_pos, 0.0, &[], 1.0 / 60.0);
        if maria.is_death_anim_finished() {
            break;
        }
    }
    assert!(maria.is_death_anim_finished());
    assert_eq!(maria.state, MariaState::Dead);
    assert_eq!(maria.main_state, MariaMainState::Damaged);
    assert_eq!(maria.invuln_timer, 0.0);
}

#[test]
fn sh2_501_fatal_latch_survives_passive_regen_and_completes_without_invuln() {
    let mut maria = MariaCompanionController::default();
    maria.spawn(Vec3::ZERO, 0.0);
    maria.health = 20.0;
    let james_pos = Vec3::new(0.0, 0.0, 800.0);

    // Lethal enemy hit drops HP to 0.0 and latches `DAT_011b6e36` / `DAT_01fb0f4c`.
    maria.receive_damage_with_attack_id(25.0, 0x2a);
    assert!(maria.is_fatal_latched());
    assert!(!maria.is_death_anim_finished());
    assert!(maria.is_dead());
    assert_eq!(maria.state, MariaState::Downed);
    assert_eq!(maria.main_state, MariaMainState::Damaged);

    // First update tick applies `+1.0 HP/s` passive regen (`MariaCheckDamage` `0x002270d0:2051`),
    // pushing `health > 0.0`, yet `fatal_damage_latched` stays latched and Maria remains `Downed`.
    maria.update(james_pos, 0.0, &[], 1.0 / 60.0);
    assert!(maria.health > 0.0);
    assert!(maria.is_fatal_latched());
    assert!(!maria.is_death_anim_finished());
    assert_eq!(maria.state, MariaState::Downed);

    // Step until the fatal damage clip finishes (`mar_sub_damage` `0x00225690:1132`).
    for _ in 0..180 {
        maria.update(james_pos, 0.0, &[], 1.0 / 60.0);
        if maria.is_death_anim_finished() {
            break;
        }
    }
    assert!(maria.is_death_anim_finished());
    assert_eq!(maria.state, MariaState::Dead);
    assert_eq!(maria.main_state, MariaMainState::Damaged);
    assert_eq!(
        maria.invuln_timer, 0.0,
        "fatal completion must not arm mar_muteki_set 2.0s invuln_timer"
    );
}

#[test]
fn sh2_501_instant_fatal_attack_ids_latch_at_full_hp_and_stomp_is_ignored() {
    // Stomp ID `0x20` (`0x1f..=0x29` in `FUN_0052d630:7286`) is ignored completely.
    let mut maria = MariaCompanionController::default();
    maria.spawn(Vec3::ZERO, 0.0);
    let initial_hp = maria.health;
    maria.receive_damage_with_attack_id(50.0, 0x20);
    assert_eq!(maria.health, initial_hp);
    assert!(!maria.is_fatal_latched());
    assert_eq!(maria.main_state, MariaMainState::Stand);

    // Every instant-fatal retail PC attack ID (`FUN_0052d630:7300-7315`) latches at full HP.
    for attack_id in [1u16, 2, 4, 6, 0x13, 0x14, 0x15, 0x16, 0x32, 0x33] {
        let mut m = MariaCompanionController::default();
        m.spawn(Vec3::ZERO, 0.0);
        m.receive_damage_with_attack_id(1.0, attack_id);
        assert!(
            m.health > 0.0,
            "attack_id 0x{attack_id:x} should leave HP > 0.0"
        );
        assert!(
            m.is_fatal_latched(),
            "attack_id 0x{attack_id:x} must latch fatal_damage_latched at full HP"
        );
        assert!(!m.is_death_anim_finished());
        assert_eq!(m.state, MariaState::Downed);
        assert_eq!(m.main_state, MariaMainState::Damaged);
    }
}

#[test]
fn test_maria_relax_phase_resets_on_boredom_exit() {
    let mut maria = MariaCompanionController::default();
    maria.spawn(Vec3::new(0.0, 0.0, 0.0), 0.0);
    let close_james = Vec3::new(0.0, 0.0, 800.0);
    maria.idle_timer = MARIA_IDLE_THRESHOLD_SECS;

    // Enter Boredom/Relax and advance to relax_phase 1 (and accumulate relax_timer).
    maria.update(close_james, 0.0, &[], 1.0 / 60.0);
    assert_eq!(maria.main_state, MariaMainState::Boredom);
    assert_eq!(maria.relax_phase, 1);
    assert!(maria.relax_timer > 0.0);

    // Leaving Boredom via CloseTo resets relax_phase and relax_timer (`mar_sub_relax` 0x00224f70).
    maria.update(Vec3::new(0.0, 0.0, 1500.0), 0.0, &[], 1.0 / 60.0);
    assert_eq!(maria.main_state, MariaMainState::CloseTo);
    assert_eq!(maria.relax_phase, 0);
    assert_eq!(maria.relax_timer, 0.0);

    // Re-enter Boredom and verify Alert also resets relax_phase.
    maria.idle_timer = MARIA_IDLE_THRESHOLD_SECS;
    maria.update(close_james, 0.0, &[], 1.0 / 60.0);
    assert_eq!(maria.main_state, MariaMainState::Boredom);
    assert_eq!(maria.relax_phase, 1);
    maria.update(
        close_james,
        0.0,
        &[Vec3::new(500.0, 0.0, 500.0)],
        1.0 / 60.0,
    );
    assert_eq!(maria.main_state, MariaMainState::Alert);
    assert_eq!(maria.relax_phase, 0);
    assert_eq!(maria.relax_timer, 0.0);

    // Re-enter Boredom and verify taking damage resets relax_phase and relax_timer.
    maria.idle_timer = MARIA_IDLE_THRESHOLD_SECS;
    maria.update(close_james, 0.0, &[], 1.0 / 60.0);
    assert_eq!(maria.main_state, MariaMainState::Boredom);
    assert_eq!(maria.relax_phase, 1);
    maria.receive_damage(10.0, false);
    assert_eq!(maria.main_state, MariaMainState::Damaged);
    assert_eq!(maria.relax_phase, 0);
    assert_eq!(maria.relax_timer, 0.0);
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

#[test]
fn sh2_501_live_combat_arena_handgun_shot_latches_instant_fatal_and_finishes_clip() {
    use crate::combat::{CombatArena, CombatMode, WeaponGrip};

    let mut arena = CombatArena::new();
    arena.player_position = Vec3::ZERO;
    arena.player_yaw = 0.0;
    arena.player.equip_weapon(WeaponGrip::Handgun);
    arena.player.mode = CombatMode::Ready;
    // Place Maria directly ahead (+Z) with high HP so we prove Handgun (`atk.id = 1`/`2`)
    // flows through `hit_dispatch.rs` -> `receive_damage_with_attack_id` and latches fatal
    // even while `health > 0.0` (`FUN_0052d630:7300-7315`).
    arena
        .ai
        .maria
        .spawn(Vec3::new(0.0, 0.0, 900.0), std::f32::consts::PI);
    arena.ai.maria.max_health = 500.0;
    arena.ai.maria.health = 500.0;

    let dt = 1.0 / 60.0;
    for tick in 0..60 {
        arena.tick(true, tick == 0, false, dt);
        if arena.ai.maria.is_fatal_latched() {
            break;
        }
    }
    assert!(
        arena.ai.maria.is_fatal_latched(),
        "live Handgun shot in CombatArena must latch fatal_damage_latched via atk.id"
    );
    assert!(
        arena.ai.maria.health > 0.0,
        "instant-fatal Handgun latch must trigger even with HP > 0.0"
    );
    assert!(!arena.ai.maria.is_death_anim_finished());
    assert_eq!(arena.ai.maria.state, MariaState::Downed);

    // Step live `CombatArena::tick` until Maria's fatal damage clip completes (`DAT_003c8410 = 2`).
    for _ in 0..180 {
        arena.tick(false, false, false, dt);
        if arena.ai.maria.is_death_anim_finished() {
            break;
        }
    }
    assert!(arena.ai.maria.is_death_anim_finished());
    assert_eq!(arena.ai.maria.state, MariaState::Dead);
    assert_eq!(arena.ai.maria.invuln_timer, 0.0);
}
