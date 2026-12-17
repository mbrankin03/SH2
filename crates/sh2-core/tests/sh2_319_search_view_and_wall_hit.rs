//! `SH2-319` deterministic unit tests for:
//! 1. Controller Search View (`PlayerSearchVIewButtonCheck` `0x00110e10`, `vcPreSetDataInVC_WORK`
//!    `0x00196ba0`, `PlayerCheckNeckAngle` `0x00108e10` / `sh2pc.exe` `0x00535da6`) + James head look.
//! 2. Digital controller Light vs Heavy melee tap-vs-hold in `NativeZeroLatency` (`attack_pressure: None`).
//! 3. Melee wall-hit rumble (`shBattleGetResult` `0x001233a0` `DAT_003c8379 = 4`), Hard & event-wall
//!    rebound (`m3_play.c:1348-1429`, `sh2pc.exe` `0x005355b6` / `FUN_00545380`), and Maria Cleaver
//!    wall-hit SFX (`0x428b`).

use glam::Vec3;
use sh2_assets::formats::cld::{HitPolyPlane, WallSegment};
use sh2_core::ai::sensory::DifficultyLevel;
use sh2_core::animation::{
    compute_search_view_neck_angles, HeadLookTracker, NECK_PITCH_MAX_RAD, NECK_PITCH_MIN_RAD,
    NECK_YAW_MAX_RAD, NECK_YAW_MIN_RAD,
};
use sh2_core::collision::CollisionWorld;
use sh2_core::combat::{
    CombatArena, CombatController, CombatInputSnapshot, CombatMode, WeaponGrip,
    SE_CHAINSAW_WALL_HIT, SE_CLEAVER_WALL_HIT, SE_GREAT_KNIFE_WALL_HIT, SE_PIPE_WALL_HIT,
    SE_PLANK_WALL_HIT,
};
use sh2_core::config::CombatInputMode;
use sh2_core::modern_camera::GameplayCameraMode;
use sh2_core::scenario::ScenarioKind;
use sh2_core::{GamepadSnapshot, SimulationCore};
use std::time::Duration;

fn build_wall_world(z_wall_mm: f32) -> CollisionWorld {
    let mut world = CollisionWorld::new();
    // Vertical solid wall at z = z_wall_mm spanning x in [-2000, 2000], y in [-2500, 0]
    // (add both windings so ray hit is independent of normal handedness).
    world.add_extra_wall(WallSegment::new(
        [2000.0, z_wall_mm],
        [-2000.0, z_wall_mm],
        -2500.0,
        0.0,
        1,
        0,
    ));
    world.add_extra_wall(WallSegment::new(
        [-2000.0, z_wall_mm],
        [2000.0, z_wall_mm],
        -2500.0,
        0.0,
        1,
        0,
    ));
    world
}

#[test]
fn test_search_view_neck_angles_match_ps2_player_check_neck_angle() {
    let (p_up, y_right) = compute_search_view_neck_angles(1.0, 1.0);
    assert!((p_up - NECK_PITCH_MAX_RAD).abs() < 1e-6);
    assert!((y_right - NECK_YAW_MAX_RAD).abs() < 1e-6);

    let (p_down, y_left) = compute_search_view_neck_angles(-1.0, -1.0);
    assert!((p_down - NECK_PITCH_MIN_RAD).abs() < 1e-6);
    assert!((y_left - NECK_YAW_MIN_RAD).abs() < 1e-6);

    let (p_zero, y_zero) = compute_search_view_neck_angles(0.0, 0.0);
    assert_eq!(p_zero, 0.0);
    assert_eq!(y_zero, 0.0);
}

#[test]
fn test_head_look_tracker_follows_search_view_stick_and_resets_when_released() {
    let mut tracker = HeadLookTracker::default();
    let eye = Vec3::new(0.0, -1500.0, 0.0);

    // Hold Search View + right stick full right & up -> converges to (+0.5, +0.8)
    for _ in 0..10 {
        tracker.step_with_search_view(eye, 0.0, None, Some((1.0, 1.0)), false, 1.0 / 60.0);
    }
    assert!((tracker.pitch_rad - NECK_PITCH_MAX_RAD).abs() < 1e-4);
    assert!((tracker.yaw_rad - NECK_YAW_MAX_RAD).abs() < 1e-4);

    // Release Search View -> returns cleanly to (0.0, 0.0)
    for _ in 0..10 {
        tracker.step_with_search_view(eye, 0.0, None, None, false, 1.0 / 60.0);
    }
    assert!(tracker.pitch_rad.abs() < 1e-4);
    assert!(tracker.yaw_rad.abs() < 1e-4);

    // Suppressed (combat/cutscene) overrides Search View back to (0.0, 0.0)
    tracker.step_with_search_view(eye, 0.0, None, Some((1.0, 1.0)), true, 0.5);
    assert!(tracker.pitch_rad.abs() < 1e-4);
    assert!(tracker.yaw_rad.abs() < 1e-4);
}

#[test]
fn test_simulation_core_wires_search_view_button_and_smoothed_neck_to_ps2_camera() {
    let mut sim = SimulationCore::new(ScenarioKind::LetterFromSilentHeaven);
    sim.modern_camera.active_mode = GameplayCameraMode::ClassicPs2Rail;

    // Hold L2 (search_view_pressed) and deflect right stick right + up
    sim.input.set_host_gamepad_state(GamepadSnapshot {
        connected: true,
        search_view_pressed: true,
        raw_right_stick_x: 1.0,
        raw_right_stick_y: 1.0,
        ..Default::default()
    });
    for _ in 0..15 {
        sim.update(Duration::from_nanos(16_666_667));
    }
    assert!(sim.camera.search_button_pressed);
    // Radial deadzone (`sh2pc.exe` `FUN_00457db0`) clamps `(1.0, 1.0)` onto the unit circle
    // `(0.7071, 0.7071)`, so `yaw_rad` converges to `0.7071 * 0.8 ≈ 0.566 rad` and
    // `pitch_rad` converges to `0.7071 * 0.5 ≈ 0.354 rad`.
    assert!(sim.search_neck_look.yaw_rad > 0.50);
    assert!(sim.search_neck_look.pitch_rad > 0.30);

    // Release L2 -> camera search_button_pressed drops and neck angles return toward 0
    sim.input.set_host_gamepad_state(GamepadSnapshot {
        connected: true,
        search_view_pressed: false,
        raw_right_stick_x: 0.0,
        raw_right_stick_y: 0.0,
        ..Default::default()
    });
    for _ in 0..15 {
        sim.update(Duration::from_nanos(16_666_667));
    }
    assert!(!sim.camera.search_button_pressed);
    assert!(sim.search_neck_look.yaw_rad.abs() < 1e-3);
    assert!(sim.search_neck_look.pitch_rad.abs() < 1e-3);
}

fn enter_ready(
    arena: &mut CombatArena,
    ready: CombatInputSnapshot,
    world: Option<&CollisionWorld>,
) {
    for _ in 0..120 {
        arena.tick_with_collision_input(ready, world, 1.0 / 60.0);
        if arena.player.mode == CombatMode::Ready {
            return;
        }
    }
    assert_eq!(arena.player.mode, CombatMode::Ready);
}

#[test]
fn test_native_zero_latency_digital_controller_tap_is_light_and_hold_is_heavy() {
    let mut arena = CombatArena::new();
    arena.ai.enemies.clear();
    arena.player.weapon = WeaponGrip::WoodenPlank;
    arena.player.combat_input_mode = CombatInputMode::NativeZeroLatency;

    // Ready weapon (R2 held) + tap Cross/A (`attack_pressure: None`, held 50 ms < 200 ms) -> Light!
    let base = CombatInputSnapshot {
        ready_held: true,
        attack_pressure: None,
        ..Default::default()
    };
    enter_ready(&mut arena, base, None);
    arena.tick_with_collision_input(
        CombatInputSnapshot {
            action_pressed: true,
            action_held: true,
            ..base
        },
        None,
        1.0 / 60.0,
    );
    for _ in 0..2 {
        arena.tick_with_collision_input(
            CombatInputSnapshot {
                action_held: true,
                ..base
            },
            None,
            1.0 / 60.0,
        );
    }
    // Release Cross/A -> must dispatch LIGHT melee (`is_heavy_attack == false`)
    arena.tick_with_collision_input(base, None, 1.0 / 60.0);
    assert_eq!(arena.player.mode, CombatMode::Swing);
    assert!(
        !arena.player.is_heavy_attack,
        "tapping Cross/A while holding R2 Aim must dispatch Light melee, not Heavy"
    );

    // Reset and hold Cross/A >= 200 ms -> must dispatch HEAVY melee (`is_heavy_attack == true`)
    let mut arena2 = CombatArena::new();
    arena2.ai.enemies.clear();
    arena2.player.weapon = WeaponGrip::WoodenPlank;
    arena2.player.combat_input_mode = CombatInputMode::NativeZeroLatency;
    enter_ready(&mut arena2, base, None);
    arena2.tick_with_collision_input(
        CombatInputSnapshot {
            action_pressed: true,
            action_held: true,
            ..base
        },
        None,
        1.0 / 60.0,
    );
    for _ in 0..14 {
        arena2.tick_with_collision_input(
            CombatInputSnapshot {
                action_held: true,
                ..base
            },
            None,
            1.0 / 60.0,
        );
    }
    assert_eq!(arena2.player.mode, CombatMode::Swing);
    assert!(
        arena2.player.is_heavy_attack,
        "holding Cross/A >= 200 ms must dispatch Heavy melee"
    );
}

#[test]
fn test_melee_wall_hit_rumble_rebound_and_sfx_across_difficulties_and_weapons() {
    let wall_world = build_wall_world(400.0);

    // 1. Normal difficulty static wall: triggers heavy rumble (`DAT_003c8379 = 4`) WITHOUT rebound
    let mut normal_arena = CombatArena::new();
    normal_arena.ai.enemies.clear();
    normal_arena.ai.difficulty = DifficultyLevel::Normal;
    normal_arena.player.weapon = WeaponGrip::WoodenPlank;
    normal_arena.player.combat_input_mode = CombatInputMode::Ps2Pressure;
    normal_arena.player_position = Vec3::ZERO;
    normal_arena.player_yaw = 0.0; // Facing +Z toward wall at z=500

    let ready = CombatInputSnapshot {
        ready_held: true,
        difficulty: DifficultyLevel::Normal.as_index() as u8,
        ..Default::default()
    };
    enter_ready(&mut normal_arena, ready, Some(&wall_world));
    normal_arena.tick_with_collision_input(
        CombatInputSnapshot {
            action_pressed: true,
            action_held: true,
            ..ready
        },
        Some(&wall_world),
        1.0 / 60.0,
    );
    for _ in 0..60 {
        normal_arena.tick_with_collision_input(ready, Some(&wall_world), 1.0 / 60.0);
    }
    assert!(
        normal_arena.wall_hit_rumble_pending,
        "meleeing a wall on Normal must trigger heavy rumble (DAT_003c8379 = 4)"
    );
    assert_ne!(
        normal_arena.player.mode,
        CombatMode::Rebound,
        "static wall on Normal difficulty must not rebound"
    );

    // 2. Normal difficulty interactive/event wall (`sh2pc.exe` `FUN_00544f90` / `FUN_00545380`,
    //    `_CL_HITPOLY_PLANE` `+0x02` `wall_id != 0`): rebounds + plays SFX
    let mut event_wall_world = CollisionWorld::new();
    event_wall_world.raw_walls.push(HitPolyPlane {
        kind: 1,
        shape: 1,
        wall_id: 1,
        weight: 0,
        material: 0,
        flg: 0,
        p: [
            [-2000.0, 0.0, 400.0, 1.0],
            [-2000.0, -2500.0, 400.0, 1.0],
            [2000.0, -2500.0, 400.0, 1.0],
            [2000.0, 0.0, 400.0, 1.0],
        ],
    });
    let mut event_arena = CombatArena::new();
    event_arena.ai.enemies.clear();
    event_arena.ai.difficulty = DifficultyLevel::Normal;
    event_arena.player.weapon = WeaponGrip::WoodenPlank;
    event_arena.player.combat_input_mode = CombatInputMode::Ps2Pressure;
    enter_ready(&mut event_arena, ready, Some(&event_wall_world));
    event_arena.tick_with_collision_input(
        CombatInputSnapshot {
            action_pressed: true,
            action_held: true,
            ..ready
        },
        Some(&event_wall_world),
        1.0 / 60.0,
    );
    let mut saw_event_rebound = false;
    let mut saw_plank_sfx = false;
    for _ in 0..60 {
        event_arena.tick_with_collision_input(ready, Some(&event_wall_world), 1.0 / 60.0);
        if event_arena.player.mode == CombatMode::Rebound {
            saw_event_rebound = true;
        }
        if event_arena.player.pending_sfx == Some(SE_PLANK_WALL_HIT) {
            saw_plank_sfx = true;
        }
    }
    assert!(saw_event_rebound);
    assert!(saw_plank_sfx);

    // 3. Hard difficulty static wall: ALL 5 melee weapons rebound with their exact wall-hit SFX
    let cases = [
        (WeaponGrip::WoodenPlank, SE_PLANK_WALL_HIT, false),
        (WeaponGrip::SteelPipe, SE_PIPE_WALL_HIT, false),
        (WeaponGrip::Chainsaw, SE_CHAINSAW_WALL_HIT, false),
        (WeaponGrip::GreatKnife, SE_GREAT_KNIFE_WALL_HIT, false),
        (WeaponGrip::MariaChineseCleaver, SE_CLEAVER_WALL_HIT, true),
    ];
    for (weapon, expected_sfx, is_maria) in cases {
        let mut hard_arena = CombatArena::new();
        hard_arena.ai.enemies.clear();
        hard_arena.ai.difficulty = DifficultyLevel::Hard;
        hard_arena.player = CombatController::new(is_maria, false);
        hard_arena.player.weapon = weapon;
        hard_arena.player.combat_input_mode = CombatInputMode::Ps2Pressure;
        let hard_ready = CombatInputSnapshot {
            ready_held: true,
            difficulty: DifficultyLevel::Hard.as_index() as u8,
            ..Default::default()
        };
        enter_ready(&mut hard_arena, hard_ready, Some(&wall_world));
        hard_arena.tick_with_collision_input(
            CombatInputSnapshot {
                action_pressed: true,
                action_held: true,
                ..hard_ready
            },
            Some(&wall_world),
            1.0 / 60.0,
        );
        let mut saw_rebound = false;
        let mut saw_sfx = false;
        for _ in 0..150 {
            hard_arena.tick_with_collision_input(hard_ready, Some(&wall_world), 1.0 / 60.0);
            if hard_arena.player.mode == CombatMode::Rebound {
                saw_rebound = true;
            }
            if hard_arena.player.pending_sfx == Some(expected_sfx) {
                saw_sfx = true;
            }
        }
        assert!(saw_rebound, "{weapon:?} must rebound on Hard static wall");
        assert!(
            saw_sfx,
            "{weapon:?} must emit expected wall-hit SFX {expected_sfx:#x}"
        );
        assert!(hard_arena.wall_hit_rumble_pending);
    }
}
