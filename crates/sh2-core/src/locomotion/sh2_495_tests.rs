//! Deterministic 1:1 retail PC parity tests for `SH2-495`:
//! - `WallF` Hard-difficulty gate (`sh2pc.exe` `FUN_00547fa0` `0x00547fa0` / `FUN_0054e4a0`
//!   `0x0054e4a0`, `DAT_01dbbff4 >= 3` = [`ActionDifficulty::Hard`]).
//! - `WallF` 3.0 s continuous-run duration timer (`SLUS_202.28` `PlayerUpdateStatus` `0x0021c050`
//!   `_DAT_003c83d4` / `sh2pc.exe` `FUN_00556840` `0x00556840` `DAT_01fb80d8 >= 3.0f` `0x0062ede0`).
//! - `wall_normal_dot <= -0.85` excluding `NaN` (`0x005484da..0x005484eb`) and `0x20000`
//!   (`can_transition_to(WallF)`) permission bitmask.
//! - Live [`SimulationCore::tick`] integration and `demo_event_active` reset (`m3_play.c:4304`).

use glam::Vec3;
use sh2_assets::formats::cld::HitPolyPlane;

use super::*;
use crate::collision::CollisionWorld;
use crate::config::ActionDifficulty;
use crate::input::ControlScheme;
use crate::modern_camera::GameplayCameraMode;
use crate::scenario::ScenarioKind;
use crate::simulation::SimulationCore;

fn make_wall_world_z(wall_z: f32) -> CollisionWorld {
    let mut world = CollisionWorld::new();
    world.raw_walls.push(HitPolyPlane {
        kind: 1,
        shape: 1,
        wall_id: 0,
        weight: 0,
        material: 0,
        flg: 0,
        p: [
            [-5000.0, -2500.0, wall_z, 1.0],
            [5000.0, -2500.0, wall_z, 1.0],
            [5000.0, 200.0, wall_z, 1.0],
            [-5000.0, 200.0, wall_z, 1.0],
        ],
    });
    world
}

#[test]
fn sh2_495_wall_f_difficulty_gate_allows_only_hard_in_both_3d_and_2d() {
    let dt = 1.0 / 60.0;
    for is_tank in [true, false] {
        for difficulty in [
            ActionDifficulty::Beginner,
            ActionDifficulty::Easy,
            ActionDifficulty::Normal,
            ActionDifficulty::Hard,
        ] {
            let mut ctrl = PlayerLocomotionController::new();
            let mut yaw = 0.0f32;
            ctrl.enter_state(LocomotionState::Run2);
            ctrl.continuous_run_duration = WALL_F_MIN_RUN_DURATION_SECS;

            let input = LocomotionInput {
                stick_y: 1.0,
                run_held: true,
                wall_head_hit: true,
                wall_normal_dot: -0.95,
                action_difficulty: difficulty,
                ..Default::default()
            };
            let out = ctrl.update(&input, &mut yaw, dt, is_tank);
            let expected = if difficulty.to_retail_code() >= WALL_F_MIN_ACTION_DIFFICULTY_CODE {
                LocomotionState::WallF
            } else {
                LocomotionState::Run2
            };
            assert_eq!(
                out.state,
                expected,
                "is_tank={is_tank} difficulty={difficulty:?} (code={})",
                difficulty.to_retail_code()
            );
        }
    }
}

#[test]
fn sh2_495_wall_f_continuous_run_timer_boundary_2_9833_vs_3_0000_and_low_speed() {
    let dt = 1.0 / 60.0;

    // 1. Just below 3.0 s (`2.9833 s` after adding `dt = 1/60`): must NOT trigger `WallF`.
    let mut ctrl_short = PlayerLocomotionController::new();
    let mut yaw = 0.0f32;
    ctrl_short.enter_state(LocomotionState::Run2);
    ctrl_short.continuous_run_duration = 2.9833 - dt;
    let wall_hit_hard = LocomotionInput {
        stick_y: 1.0,
        run_held: true,
        wall_head_hit: true,
        wall_normal_dot: -0.95,
        action_difficulty: ActionDifficulty::Hard,
        ..Default::default()
    };
    let out_short = ctrl_short.update(&wall_hit_hard, &mut yaw, dt, true);
    assert_eq!(
        out_short.state,
        LocomotionState::Run2,
        "2.9833 s continuous run must remain below 3.0 s threshold"
    );
    assert!(ctrl_short.continuous_run_duration < WALL_F_MIN_RUN_DURATION_SECS);

    // 2. At exact `3.0000 s` (even with `speed_mps < 3.0`, proving duration replaced speed):
    //    MUST trigger `WallF`.
    let mut ctrl_exact = PlayerLocomotionController::new();
    ctrl_exact.enter_state(LocomotionState::Run2);
    ctrl_exact.speed_mps = 2.5;
    ctrl_exact.continuous_run_duration = WALL_F_MIN_RUN_DURATION_SECS - dt;
    let out_exact = ctrl_exact.update(&wall_hit_hard, &mut yaw, dt, true);
    assert!(ctrl_exact.continuous_run_duration >= WALL_F_MIN_RUN_DURATION_SECS);
    assert_eq!(
        out_exact.state,
        LocomotionState::WallF,
        "3.0000 s continuous run on Hard must trigger WallF regardless of speed_mps"
    );

    // 3. Natural 60 Hz `f32` accumulation (`DAT_01fb80d8 += 1.0_f32 / 60.0_f32`):
    //    IEEE-754 `f32` sum after 180 ticks is `2.999998 < 3.0`, crossing `>= 3.0` on tick 181.
    let mut ctrl_nat = PlayerLocomotionController::new();
    ctrl_nat.enter_state(LocomotionState::Run2);
    for tick in 1..=180 {
        let out = ctrl_nat.update(&wall_hit_hard, &mut yaw, dt, true);
        assert_ne!(
            out.state,
            LocomotionState::WallF,
            "tick {tick} ({:.6}s) must not trigger WallF while < 3.0 s",
            ctrl_nat.continuous_run_duration
        );
    }
    let out_181 = ctrl_nat.update(&wall_hit_hard, &mut yaw, dt, true);
    assert_eq!(
        out_181.state,
        LocomotionState::WallF,
        "tick 181 ({:.6}s) must trigger WallF once >= 3.0 s",
        ctrl_nat.continuous_run_duration
    );
}

#[test]
fn sh2_495_continuous_run_timer_accumulates_in_0x0c_to_0x10_and_resets_otherwise() {
    let dt = 1.0 / 60.0;
    let mut yaw = 0.0f32;

    // All 5 running states (`0x0c..=0x10`) accumulate `continuous_run_duration` by `dt`.
    for run_state in [
        LocomotionState::Run1,
        LocomotionState::Run2,
        LocomotionState::Run3,
        LocomotionState::StrafeLeftRun,
        LocomotionState::StrafeRightRun,
    ] {
        let mut ctrl = PlayerLocomotionController::new();
        ctrl.enter_state(run_state);
        ctrl.update(
            &LocomotionInput {
                stick_y: 1.0,
                run_held: true,
                strafe_left: run_state == LocomotionState::StrafeLeftRun,
                strafe_right: run_state == LocomotionState::StrafeRightRun,
                ..Default::default()
            },
            &mut yaw,
            dt,
            true,
        );
        assert!(
            (ctrl.continuous_run_duration - dt).abs() < 1e-6,
            "{run_state:?} must increment continuous_run_duration by dt"
        );
    }

    // `Run1` accumulates the timer, does NOT allow `WallF` (`can_transition_to(WallF) == false`),
    // and carries the accumulated timer into `Run2`.
    let mut ctrl_r1 = PlayerLocomotionController::new();
    ctrl_r1.enter_state(LocomotionState::Run1);
    assert!(!ctrl_r1.can_transition_to(LocomotionState::WallF));
    ctrl_r1.continuous_run_duration = WALL_F_MIN_RUN_DURATION_SECS;
    let out_r1 = ctrl_r1.update(
        &LocomotionInput {
            stick_y: 1.0,
            run_held: true,
            wall_head_hit: true,
            wall_normal_dot: -1.0,
            action_difficulty: ActionDifficulty::Hard,
            ..Default::default()
        },
        &mut yaw,
        dt,
        true,
    );
    assert_eq!(out_r1.state, LocomotionState::Run1);
    assert!(ctrl_r1.continuous_run_duration > WALL_F_MIN_RUN_DURATION_SECS);

    // Non-running states reset `continuous_run_duration` to `0.0`.
    for non_run in [
        LocomotionState::Stand,
        LocomotionState::Walk,
        LocomotionState::Back,
        LocomotionState::TurnLeft,
        LocomotionState::StrafeLeftWalk,
    ] {
        let mut ctrl = PlayerLocomotionController::new();
        ctrl.enter_state(non_run);
        ctrl.continuous_run_duration = 4.0;
        ctrl.update(&LocomotionInput::default(), &mut yaw, dt, true);
        assert_eq!(
            ctrl.continuous_run_duration, 0.0,
            "{non_run:?} must reset continuous_run_duration"
        );
    }

    // `reset_to_stand()` and `sync_external_state()` non-running zero the timer;
    // `sync_external_state()` with a running state preserves it.
    let mut ctrl = PlayerLocomotionController::new();
    ctrl.enter_state(LocomotionState::Run2);
    ctrl.continuous_run_duration = 2.5;
    ctrl.sync_external_state(LocomotionState::Run3, 4.2);
    assert_eq!(ctrl.continuous_run_duration, 2.5);
    ctrl.sync_external_state(LocomotionState::Walk, 1.5);
    assert_eq!(ctrl.continuous_run_duration, 0.0);
    ctrl.enter_state(LocomotionState::Run2);
    ctrl.continuous_run_duration = 3.5;
    ctrl.reset_to_stand();
    assert_eq!(ctrl.continuous_run_duration, 0.0);
}

#[test]
fn sh2_495_wall_normal_dot_threshold_exact_minus_0_85_minus_0_8499_and_nan() {
    let dt = 1.0 / 60.0;
    let mut yaw = 0.0f32;

    for (dot, expect_wall_f) in [(-0.85f32, true), (-0.8499f32, false), (f32::NAN, false)] {
        let mut ctrl = PlayerLocomotionController::new();
        ctrl.enter_state(LocomotionState::Run2);
        ctrl.continuous_run_duration = WALL_F_MIN_RUN_DURATION_SECS;
        let out = ctrl.update(
            &LocomotionInput {
                stick_y: 1.0,
                run_held: true,
                wall_head_hit: true,
                wall_normal_dot: dot,
                action_difficulty: ActionDifficulty::Hard,
                ..Default::default()
            },
            &mut yaw,
            dt,
            true,
        );
        assert_eq!(
            out.state == LocomotionState::WallF,
            expect_wall_f,
            "wall_normal_dot={dot:?} expected wall_f={expect_wall_f}"
        );
    }
}

#[test]
fn sh2_495_simulation_tick_enforces_difficulty_timer_and_demo_event_reset() {
    // 1. Live `SimulationCore::tick()`: Normal difficulty never triggers `WallF` even after 3.5 s.
    let mut sim_normal = SimulationCore::new(ScenarioKind::LetterFromSilentHeaven);
    sim_normal.collision = make_wall_world_z(600.0);
    sim_normal.modern_camera.active_mode = GameplayCameraMode::ClassicPs2Rail;
    sim_normal.input.set_control_scheme(ControlScheme::Tank);
    sim_normal.snap_player_transform(Vec3::ZERO, 0.0);
    sim_normal.scenario.action_difficulty = ActionDifficulty::Normal;
    sim_normal.input.state.left_stick_y = 1.0;
    sim_normal.input.state.is_running = true;
    sim_normal.locomotion.enter_state(LocomotionState::Run2);
    sim_normal.locomotion.continuous_run_duration = 3.5;
    sim_normal.tick();
    assert_ne!(
        sim_normal.locomotion.state,
        LocomotionState::WallF,
        "Normal difficulty must not enter WallF in SimulationCore::tick()"
    );

    // 2. Live `SimulationCore::tick()`: Hard difficulty blocks before 3.0 s, triggers at >= 3.0 s.
    let mut sim_hard = SimulationCore::new(ScenarioKind::LetterFromSilentHeaven);
    sim_hard.collision = make_wall_world_z(600.0);
    sim_hard.modern_camera.active_mode = GameplayCameraMode::ClassicPs2Rail;
    sim_hard.input.set_control_scheme(ControlScheme::Tank);
    sim_hard.snap_player_transform(Vec3::ZERO, 0.0);
    sim_hard.scenario.action_difficulty = ActionDifficulty::Hard;
    sim_hard.input.state.left_stick_y = 1.0;
    sim_hard.input.state.is_running = true;
    sim_hard.locomotion.enter_state(LocomotionState::Run2);
    sim_hard.locomotion.continuous_run_duration = 2.0;
    sim_hard.tick();
    assert_ne!(
        sim_hard.locomotion.state,
        LocomotionState::WallF,
        "Hard difficulty with < 3.0 s continuous run must not enter WallF"
    );

    // 3. `demo_event_active` zeroes `continuous_run_duration` (`m3_play.c:4304`).
    sim_hard.demo_event_active = true;
    sim_hard.tick();
    assert_eq!(sim_hard.locomotion.continuous_run_duration, 0.0);

    // 4. After demo ends, reaching >= 3.0 s on Hard facing the wall triggers `WallF`.
    sim_hard.demo_event_active = false;
    sim_hard.snap_player_transform(Vec3::ZERO, 0.0);
    sim_hard.locomotion.enter_state(LocomotionState::Run2);
    sim_hard.locomotion.continuous_run_duration = WALL_F_MIN_RUN_DURATION_SECS;
    sim_hard.tick();
    assert_eq!(
        sim_hard.locomotion.state,
        LocomotionState::WallF,
        "Hard difficulty with >= 3.0 s continuous run must trigger WallF"
    );
}
