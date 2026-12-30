//! Deterministic 1:1 retail PC parity tests for `SH2-496`:
//! - Mode-10 lower-body animation sync-blend lock (`_DAT_003c7f6c & 4` / `DAT_01fb7d08 & 4`,
//!   `SLUS_202.28` `PlayerCheckAnimeLower` `0x0010c600`, `Chacter/anime.c:1463-1465`,
//!   `sh2pc.exe` `FUN_00531db0` `0x00531db0`, `0x0054d5cb`, `0x0054d94b`).
//! - Dynamic `input.wall_ahead` toggling of `0x20000` (`LocomotionState::WallF`) across
//!   `Run2`, `Run3`, `StrafeLeftRun`, and `StrafeRightRun` (PR #477 review note #1).
//! - Retail `ob01.cld` curb plane #38 single-plane `clCheckHitEyesOnlyFloor` (`0x00138f10`) +
//!   `clCollectCharaPosition` (`0x001321d0`) Y step-halving (`#6636 -> #6637 -> #6638`).

use glam::Vec3;
use sh2_assets::{formats::cld::parse_cld, AssetPathResolver};

use super::*;
use crate::collision::{CollisionConfig, CollisionWorld};

#[test]
fn sh2_496_run2_blend_lock() {
    let dt = 1.0 / 60.0;
    for is_tank in [true, false] {
        let mut ctrl = PlayerLocomotionController::new();
        let mut yaw = 0.0f32;
        // Start in `Run1` at top speed (`3.5 m/s`) and transition `Run1 -> Run2` (gait-to-gait),
        // arming the 32-tick Mode-10 sync-blend lock (`0x80 * 32 = 0x1000`).
        ctrl.enter_state(LocomotionState::Run1);
        ctrl.speed_mps = 3.5;
        ctrl.enter_state(LocomotionState::Run2);
        assert!(ctrl.blend_lock, "Run1 -> Run2 must arm Mode-10 blend_lock");

        let run_input = LocomotionInput {
            stick_y: 1.0,
            run_held: true,
            is_digital_input: true,
            ..Default::default()
        };

        for tick in 1..=34 {
            let out = ctrl.update(&run_input, &mut yaw, dt, is_tank);
            if (30..=33).contains(&tick) {
                assert_eq!(
                    out.state,
                    LocomotionState::Run2,
                    "is_tank={is_tank} tick={tick} must stay in Run2 during/after 32-tick blend lock"
                );
                assert!(
                    (ctrl.speed_mps - 4.0).abs() < 1e-5,
                    "is_tank={is_tank} tick={tick} expected speed_mps=4.0, got {}",
                    ctrl.speed_mps
                );
            } else if tick == 34 {
                assert_eq!(
                    out.state,
                    LocomotionState::Run3,
                    "is_tank={is_tank} tick=34 must enter Run3 after blend_lock clears on tick 32 and Run2 enables Run3 on tick 33"
                );
                assert!(
                    (ctrl.speed_mps - 4.05).abs() < 1e-4,
                    "is_tank={is_tank} tick=34 expected speed_mps=4.05, got {}",
                    ctrl.speed_mps
                );
                assert!(
                    ctrl.blend_lock,
                    "is_tank={is_tank} Run2 -> Run3 must re-arm Mode-10 blend_lock"
                );
            }
        }
    }
}

#[test]
fn sh2_496_wall_ahead_dynamic_wall_f_bit_toggle() {
    let dt = 1.0 / 60.0;
    for state in [
        LocomotionState::Run2,
        LocomotionState::Run3,
        LocomotionState::StrafeLeftRun,
        LocomotionState::StrafeRightRun,
    ] {
        let mut ctrl = PlayerLocomotionController::new();
        let mut yaw = 0.0f32;
        ctrl.enter_state(state);
        assert!(
            ctrl.can_transition_to(LocomotionState::WallF),
            "{state:?} must initially allow WallF (0x20000)"
        );

        let is_strafe_left = state == LocomotionState::StrafeLeftRun;
        let is_strafe_right = state == LocomotionState::StrafeRightRun;
        let base_input = LocomotionInput {
            stick_y: if is_strafe_left || is_strafe_right {
                0.0
            } else {
                1.0
            },
            strafe_left: is_strafe_left,
            strafe_right: is_strafe_right,
            run_held: true,
            is_digital_input: true,
            ..Default::default()
        };

        // 1. Dynamically setting `wall_ahead = true` clears `0x20000` (`WallF`) inside
        //    `execute_run_dynamics` / `execute_strafe_run_dynamics`.
        ctrl.execute_state_dynamics(
            &LocomotionInput {
                wall_ahead: true,
                ..base_input
            },
            &mut yaw,
            dt,
            0.0,
            1.0,
            true,
            600.0,
            true,
        );
        assert!(
            !ctrl.can_transition_to(LocomotionState::WallF),
            "{state:?} with wall_ahead=true must clear 0x20000 (WallF)"
        );

        // 2. Dynamically clearing `wall_ahead = false` restores `0x20000` (`WallF`).
        ctrl.execute_state_dynamics(
            &LocomotionInput {
                wall_ahead: false,
                ..base_input
            },
            &mut yaw,
            dt,
            0.0,
            1.0,
            true,
            600.0,
            true,
        );
        assert!(
            ctrl.can_transition_to(LocomotionState::WallF),
            "{state:?} with wall_ahead=false must restore 0x20000 (WallF)"
        );
    }
}

#[test]
fn sh2_496_ob01_curb_plane_38_single_plane_raycast_and_y_step_halving() {
    let require_retail = std::env::var("SH2_REQUIRE_RETAIL").as_deref() == Ok("1");
    let resolver = AssetPathResolver::resolve();
    let cld_path = resolver.data_dir.join("bg/ob/ob01.cld");
    if !cld_path.exists() {
        if require_retail {
            panic!(
                "SH2_REQUIRE_RETAIL=1 but retail ob01.cld missing at {}",
                cld_path.display()
            );
        }
        return;
    }

    let bytes = std::fs::read(&cld_path).expect("read ob01.cld");
    let cld = parse_cld(&bytes).expect("parse ob01.cld");
    let world = CollisionWorld::from_cld(&cld);
    let config = CollisionConfig::default();

    // Exact retail `retail_trace.jsonl` 60 Hz steps across `ob01` curb plane #38:
    // `#6636` (t=318152ms): (18560.613, -68.9525, -1535.7651)
    // `#6637` (t=318177ms, 2 ticks at 60 Hz):
    //   - tick 1 (4.40 m/s @ yaw=-2.4592934): (18537.491, ?, -1564.223)
    //   - tick 2 (4.45 m/s @ yaw=-2.4592934): (18514.107, -55.559155, -1593.0038)
    // `#6638` (t=318202ms, 1 tick at 60 Hz):  (18490.46,  -48.93963, -1622.1082)
    let pos_6636 = Vec3::new(18560.613, -68.9525, -1535.7651);
    let desired_6637_t1 = Vec3::new(18_537.49, pos_6636.y, -1564.223);
    let mut timer = 0;
    let resolved_6637_t1 =
        world.resolve_character_movement_with_timer(pos_6636, desired_6637_t1, &config, &mut timer);

    let desired_6637_t2 = Vec3::new(18514.107, resolved_6637_t1.y, -1593.0038);
    let resolved_6637 = world.resolve_character_movement_with_timer(
        resolved_6637_t1,
        desired_6637_t2,
        &config,
        &mut timer,
    );
    assert!(
        (resolved_6637.y - (-55.559)).abs() <= 0.05,
        "#6637 curb height mismatch: expected -55.559 mm (±0.05), got {:.4} mm",
        resolved_6637.y
    );

    let desired_6638 = Vec3::new(18490.46, resolved_6637.y, -1622.1082);
    let resolved_6638 = world.resolve_character_movement_with_timer(
        resolved_6637,
        desired_6638,
        &config,
        &mut timer,
    );
    assert!(
        (resolved_6638.y - (-48.940)).abs() <= 0.05,
        "#6638 curb height mismatch: expected -48.940 mm (±0.05), got {:.4} mm",
        resolved_6638.y
    );
}
