//! Golden-vector and live `SimulationCore` wiring tests for playable Maria (`0x10e`, *Born From a Wish*).
//!
//! Ground truth:
//! - `sh2pc.exe` `FUN_00548fa0` (`PlayerUpdatePosition2D`, `0x00548fa0`, `sh2pc_00540000.c:5403-5404`)
//! - `sh2pc.exe` `FUN_0054f2c0` (`PlayerUpdatePosition3D`, `0x0054f2c0`, `sh2pc_00540000.c:8188-8189`)
//! - `sh2pc.exe` `FUN_00547eb0` (`0x00547eb0`, `sh2pc_00540000.c:4791-4823`)
//! - `sh2pc.exe` `FUN_0054e310` (`0x0054e310`, `sh2pc_00540000.c:7614-7656`)

use super::*;
use crate::modern_camera::GameplayCameraMode;
use crate::scenario::{PlayableCharacter, ScenarioKind};
use crate::simulation::SimulationCore;

#[test]
fn sh2_462_maria_speed_multiplier_3d_2d_and_water() {
    let dt = 1.0 / 60.0;

    for is_tank in [true, false] {
        // Walk: James 1.5 m/s * 500 = 750 u/s, Maria 0.8x = 600 u/s.
        let mut james = PlayerLocomotionController::new();
        let mut maria = PlayerLocomotionController::new();
        let mut j_yaw = 0.0f32;
        let mut m_yaw = 0.0f32;

        let j_in = LocomotionInput {
            stick_y: 1.0,
            is_playable_maria: false,
            ..Default::default()
        };
        let m_in = LocomotionInput {
            is_playable_maria: true,
            ..j_in
        };

        let j_out = james.update(&j_in, &mut j_yaw, dt, is_tank);
        let m_out = maria.update(&m_in, &mut m_yaw, dt, is_tank);
        assert_eq!(j_out.state, LocomotionState::Walk);
        assert_eq!(m_out.state, LocomotionState::Walk);
        assert!(
            (m_out.linear_speed - j_out.linear_speed * MARIA_PLAYABLE_SPEED_MULTIPLIER).abs()
                < 1e-3,
            "is_tank={is_tank}: Walk Maria {} != 0.8 * James {}",
            m_out.linear_speed,
            j_out.linear_speed
        );
        // `speed_mps` (`+0xa8`) stays unscaled; only `effective_speed_mps` (`+0xac`) and displacement scale.
        assert!((maria.speed_mps - james.speed_mps).abs() < 1e-6);
        assert!(
            (m_out.delta_position - j_out.delta_position * MARIA_PLAYABLE_SPEED_MULTIPLIER)
                .length()
                < 1e-3
        );

        // Water wading (`FUN_005348e0` `0.65x` applied before `0x10e` `0.8x` => `0.52x`).
        let j_water = LocomotionInput {
            in_water: true,
            ..j_in
        };
        let m_water = LocomotionInput {
            in_water: true,
            ..m_in
        };
        james.reset();
        maria.reset();
        j_yaw = 0.0;
        m_yaw = 0.0;
        let jw_out = james.update(&j_water, &mut j_yaw, dt, is_tank);
        let mw_out = maria.update(&m_water, &mut m_yaw, dt, is_tank);
        assert!(
            (jw_out.linear_speed - 750.0 * WATER_SPEED_MULTIPLIER).abs() < 1e-3,
            "is_tank={is_tank}: James water Walk expected 487.5, got {}",
            jw_out.linear_speed
        );
        assert!(
            (mw_out.linear_speed
                - 750.0 * WATER_SPEED_MULTIPLIER * MARIA_PLAYABLE_SPEED_MULTIPLIER)
                .abs()
                < 1e-3,
            "is_tank={is_tank}: Maria water Walk expected 390.0, got {}",
            mw_out.linear_speed
        );

        // Run1: verify exact 0.8x ratio after ramping speed up in Run1.
        james.reset();
        maria.reset();
        j_yaw = 0.0;
        m_yaw = 0.0;
        let j_run = LocomotionInput {
            stick_y: 1.0,
            run_held: true,
            is_playable_maria: false,
            ..Default::default()
        };
        let m_run = LocomotionInput {
            is_playable_maria: true,
            ..j_run
        };
        let mut jr_out = j_out;
        let mut mr_out = m_out;
        for _ in 0..30 {
            jr_out = james.update(&j_run, &mut j_yaw, dt, is_tank);
            mr_out = maria.update(&m_run, &mut m_yaw, dt, is_tank);
        }
        assert!(jr_out.state.is_running());
        assert!(mr_out.state.is_running());
        assert!(
            (mr_out.linear_speed - jr_out.linear_speed * MARIA_PLAYABLE_SPEED_MULTIPLIER).abs()
                < 1e-3,
            "is_tank={is_tank}: Run Maria {} != 0.8 * James {}",
            mr_out.linear_speed,
            jr_out.linear_speed
        );
    }
}

#[test]
fn sh2_462_wall_f_maria_skips_recoil_and_zeroes_from_frame_4() {
    let dt = 1.0 / 60.0;

    for is_tank in [true, false] {
        for prev in [
            LocomotionState::Run2,
            LocomotionState::Run3,
            LocomotionState::StrafeLeftRun,
            LocomotionState::StrafeRightRun,
        ] {
            let mut james = PlayerLocomotionController::new();
            let mut maria = PlayerLocomotionController::new();
            james.state = prev;
            maria.state = prev;
            james.enter_state(LocomotionState::WallF);
            maria.enter_state(LocomotionState::WallF);
            james.speed_mps = 3.2;
            maria.speed_mps = 3.2;
            james.direction_offset = 0.25;
            maria.direction_offset = 0.25;

            let mut j_yaw = 0.0f32;
            let mut m_yaw = 0.0f32;
            let j_in = LocomotionInput {
                is_playable_maria: false,
                ..Default::default()
            };
            let m_in = LocomotionInput {
                is_playable_maria: true,
                ..Default::default()
            };

            // Frames 0..=3 (at 30 Hz = 8 ticks at 60 Hz): both preserve initial speed_mps.
            for tick in 0..8 {
                james.update(&j_in, &mut j_yaw, dt, is_tank);
                maria.update(&m_in, &mut m_yaw, dt, is_tank);
                assert!(
                    (james.speed_mps - 3.2).abs() < 1e-4,
                    "is_tank={is_tank} prev={prev:?} tick={tick}: James frame < 4 speed changed"
                );
                assert!(
                    (maria.speed_mps - 3.2).abs() < 1e-4,
                    "is_tank={is_tank} prev={prev:?} tick={tick}: Maria frame < 4 speed changed"
                );
            }

            // Frame 4 (2 ticks): both zero speed_mps.
            for _ in 0..2 {
                james.update(&j_in, &mut j_yaw, dt, is_tank);
                maria.update(&m_in, &mut m_yaw, dt, is_tank);
                assert_eq!(james.speed_mps, 0.0);
                assert_eq!(maria.speed_mps, 0.0);
            }

            // Frames 5..=9 (10 ticks): James recoils at +5.0 m/s^2 (capped 1.2 m/s);
            // playable Maria (`0x10e`) remains at 0.0 m/s with unchanged direction_offset.
            for _ in 0..10 {
                james.update(&j_in, &mut j_yaw, dt, is_tank);
                maria.update(&m_in, &mut m_yaw, dt, is_tank);
                assert_eq!(
                    maria.speed_mps, 0.0,
                    "is_tank={is_tank} prev={prev:?}: Maria must stay at 0.0 during WallF frames 5..=9"
                );
                assert!(
                    (maria.direction_offset - 0.25).abs() < 1e-4,
                    "is_tank={is_tank} prev={prev:?}: Maria direction_offset must not flip during WallF"
                );
            }

            let expected_james_offset = if is_tank {
                match prev {
                    LocomotionState::StrafeLeftRun => PI * 0.5,
                    LocomotionState::StrafeRightRun => -PI * 0.5,
                    _ => -PI,
                }
            } else {
                // `SLUS_202.28` `lower_wall_f_2d` (`0x001132c0`) / `sh2pc.exe` `FUN_00547eb0` (`0x00547eb0`):
                // 2D WallF never flips `direction_offset` (`+0xb4`).
                0.25
            };
            assert!(
                james.speed_mps > 0.7 && james.speed_mps <= 1.2 + 1e-4,
                "is_tank={is_tank} prev={prev:?}: James must recoil during WallF frames 5..=9, got {}",
                james.speed_mps
            );
            assert!(
                (james.direction_offset - expected_james_offset).abs() < 1e-4,
                "is_tank={is_tank} prev={prev:?}: James offset expected {expected_james_offset}, got {}",
                james.direction_offset
            );

            // Frame >= 10 (ticks 20..24): both zero speed_mps; `lower_anim_finished` exits to Stand.
            for _ in 0..4 {
                james.update(&j_in, &mut j_yaw, dt, is_tank);
                maria.update(&m_in, &mut m_yaw, dt, is_tank);
                assert_eq!(james.speed_mps, 0.0);
                assert_eq!(maria.speed_mps, 0.0);
            }
            let done_j = LocomotionInput {
                lower_anim_finished: true,
                ..j_in
            };
            let done_m = LocomotionInput {
                lower_anim_finished: true,
                ..m_in
            };
            james.update(&done_j, &mut j_yaw, dt, is_tank);
            maria.update(&done_m, &mut m_yaw, dt, is_tank);
            assert_eq!(james.state, LocomotionState::Stand);
            assert_eq!(maria.state, LocomotionState::Stand);
        }
    }

    // Natural `wall_head_hit` + `wall_normal_dot <= -0.85` entry into `WallF` for playable Maria.
    // Step 1 tick in Walk first so `DAT_006cf690[9]` transitions directly into `Run2`.
    let mut maria = PlayerLocomotionController::new();
    let mut yaw = 0.0f32;
    let walk_in = LocomotionInput {
        stick_y: 1.0,
        is_playable_maria: true,
        ..Default::default()
    };
    maria.update(&walk_in, &mut yaw, dt, true);
    let run_in = LocomotionInput {
        run_held: true,
        ..walk_in
    };
    for _ in 0..30 {
        maria.update(&run_in, &mut yaw, dt, true);
    }
    assert_eq!(maria.state, LocomotionState::Run2);
    maria.continuous_run_duration = WALL_F_MIN_RUN_DURATION_SECS;
    let hit_in = LocomotionInput {
        wall_head_hit: true,
        wall_normal_dot: WALL_F_NORMAL_DOT_THRESHOLD - 0.05,
        action_difficulty: crate::config::ActionDifficulty::Hard,
        ..run_in
    };
    let out = maria.update(&hit_in, &mut yaw, dt, true);
    assert_eq!(out.state, LocomotionState::WallF);
}

#[test]
fn sh2_462_simulation_wires_playable_maria_across_all_camera_builders() {
    for (mode, ready_weapon, enable_modern_fps) in [
        (GameplayCameraMode::ClassicPs2Rail, false, false),
        (GameplayCameraMode::OverTheShoulder, false, false),
        (GameplayCameraMode::OverTheShoulder, true, false), // body_locked_strafe builder
        (GameplayCameraMode::FirstPerson, false, true),     // modern_fps_strafe builder
        (GameplayCameraMode::FirstPerson, false, false),    // body_locked_strafe FPS builder
    ] {
        let mut sim_james = SimulationCore::new(ScenarioKind::LetterFromSilentHeaven);
        sim_james.modern_camera.active_mode = mode;
        sim_james.modern_camera.enable_modern_fps_aiming = enable_modern_fps;
        sim_james.input.state.ready_weapon_pressed = ready_weapon;
        assert_eq!(sim_james.scenario.character, PlayableCharacter::James);
        let (j_in, _) = sim_james.prepare_locomotion_for_camera();
        assert!(
            !j_in.is_playable_maria,
            "LetterFromSilentHeaven must have is_playable_maria=false for mode={mode:?} ready={ready_weapon} modern_fps={enable_modern_fps}"
        );

        let mut sim_maria = SimulationCore::new(ScenarioKind::BornFromAWish);
        sim_maria.modern_camera.active_mode = mode;
        sim_maria.modern_camera.enable_modern_fps_aiming = enable_modern_fps;
        sim_maria.input.state.ready_weapon_pressed = ready_weapon;
        assert_eq!(sim_maria.scenario.character, PlayableCharacter::Maria);
        let (m_in, _) = sim_maria.prepare_locomotion_for_camera();
        assert!(
            m_in.is_playable_maria,
            "BornFromAWish must set is_playable_maria=true for mode={mode:?} ready={ready_weapon} modern_fps={enable_modern_fps}"
        );
    }

    // End-to-end live tick displacement check: BFaW Maria moves at exactly 0.8x James speed.
    let mut sim_james = SimulationCore::new(ScenarioKind::LetterFromSilentHeaven);
    sim_james.modern_camera.active_mode = GameplayCameraMode::ClassicPs2Rail;
    sim_james.input.state.left_stick_y = 1.0;
    let (j_loc, j_tank) = sim_james.prepare_locomotion_for_camera();
    let j_out = sim_james.locomotion.update(
        &j_loc,
        &mut sim_james.scenario.player_yaw,
        1.0 / 60.0,
        j_tank,
    );

    let mut sim_maria = SimulationCore::new(ScenarioKind::BornFromAWish);
    sim_maria.modern_camera.active_mode = GameplayCameraMode::ClassicPs2Rail;
    sim_maria.input.state.left_stick_y = 1.0;
    let (m_loc, m_tank) = sim_maria.prepare_locomotion_for_camera();
    let m_out = sim_maria.locomotion.update(
        &m_loc,
        &mut sim_maria.scenario.player_yaw,
        1.0 / 60.0,
        m_tank,
    );

    assert!(
        (m_out.linear_speed - j_out.linear_speed * MARIA_PLAYABLE_SPEED_MULTIPLIER).abs() < 1e-3,
        "Live BFaW Maria linear_speed {} != 0.8 * James {}",
        m_out.linear_speed,
        j_out.linear_speed
    );
}
