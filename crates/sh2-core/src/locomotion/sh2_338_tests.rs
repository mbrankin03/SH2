//! Deterministic 1:1 PS2/PC parity tests for `SH2-338`:
//! 1. Radial deadzone + 16-compass-direction 2D movement (zero cardinal snapping, no double deadzone).
//! 2. Exact `sh2pc.exe` `FUN_0052e4c0` (`0x0052e4c0`) 3D/Tank cross-axis filter boundary vectors.
//! 3. `PlayerSpeedDownToStand` (`0x0021c560` / `FUN_00556b60` `0x00556b60`) `20.0 m/s^2` post-run
//!    deceleration preservation across `Run3 -> Stand -> TurnLeft` and `Run3 -> Walk -> Stand`,
//!    plus `direction_offset == 0.0` reset on stop in Tank mode.

use std::f32::consts::PI;

use super::{
    filter_tank_stick_3d, wrap_angle, LocomotionInput, LocomotionState, PlayerLocomotionController,
};
use crate::input::{ControllerConfig, GamepadSnapshot, InputManager};

#[test]
fn sh2_338_16_compass_directions_preserve_angle_without_cardinal_snapping() {
    let mut input_mgr = InputManager::new(ControllerConfig {
        stick_deadzone: 0.15,
        ..ControllerConfig::default()
    });

    for &radius in &[0.5_f32, 1.0_f32] {
        for k in 0..16 {
            let expected_angle = (k as f32) * (22.5_f32).to_radians();
            let raw_x = expected_angle.sin() * radius;
            let raw_y = expected_angle.cos() * radius;

            input_mgr.set_host_gamepad_state(GamepadSnapshot {
                connected: true,
                raw_left_stick_x: raw_x,
                raw_left_stick_y: raw_y,
                ..GamepadSnapshot::default()
            });
            input_mgr.update();

            let mut ctrl = PlayerLocomotionController::new();
            let mut yaw = 0.0_f32;
            let loco_in = LocomotionInput {
                stick_x: input_mgr.state.left_stick_x,
                stick_y: input_mgr.state.left_stick_y,
                camera_yaw: 0.0,
                camera_move_smooth: true,
                ..Default::default()
            };
            ctrl.update(&loco_in, &mut yaw, 1.0 / 60.0, false);

            let err_deg = wrap_angle(ctrl.control_2d.move_world_angle - expected_angle)
                .abs()
                .to_degrees();
            assert!(
                err_deg < 0.5,
                "r={radius}, k={k} ({:.1} deg): expected angle {:.2} deg, got {:.2} deg (err={err_deg:.3} deg)",
                expected_angle.to_degrees(),
                expected_angle.to_degrees(),
                ctrl.control_2d.move_world_angle.to_degrees(),
            );
            assert!(
                ctrl.state == LocomotionState::Walk,
                "r={radius}, k={k}: stick outside deadzone must produce active 2D movement, got {:?}",
                ctrl.state
            );
        }
    }
}

#[test]
fn sh2_338_2d_mode_does_not_stack_second_deadzone_above_stick_deadzone() {
    let mut input_mgr = InputManager::new(ControllerConfig {
        stick_deadzone: 0.15,
        ..ControllerConfig::default()
    });
    // r = 0.17 is past user stick_deadzone (0.15) but below old stacked STICK_2D_DEADZONE (0.20).
    let angle = 22.5_f32.to_radians();
    input_mgr.set_host_gamepad_state(GamepadSnapshot {
        connected: true,
        raw_left_stick_x: angle.sin() * 0.17,
        raw_left_stick_y: angle.cos() * 0.17,
        ..GamepadSnapshot::default()
    });
    input_mgr.update();

    let mut ctrl = PlayerLocomotionController::new();
    let mut yaw = 0.0_f32;
    let loco_in = LocomotionInput {
        stick_x: input_mgr.state.left_stick_x,
        stick_y: input_mgr.state.left_stick_y,
        camera_yaw: 0.0,
        camera_move_smooth: true,
        ..Default::default()
    };
    ctrl.update(&loco_in, &mut yaw, 1.0 / 60.0, false);
    assert_eq!(ctrl.state, LocomotionState::Walk);
    let err_deg = wrap_angle(ctrl.control_2d.move_world_angle - angle)
        .abs()
        .to_degrees();
    assert!(err_deg < 0.5, "angle error {err_deg:.3} deg");
}

#[test]
fn sh2_338_tank_3d_cross_filter_matches_sh2pc_0052e4c0_golden_vectors() {
    // 1. Pure cardinals
    let (tx, ty) = filter_tank_stick_3d(0.0, 1.0);
    assert_eq!(tx, 0.0);
    assert!((ty - 1.0).abs() < 1e-6);

    let (tx, ty) = filter_tank_stick_3d(1.0, 0.0);
    assert!((tx - 1.0).abs() < 1e-6);
    assert_eq!(ty, 0.0);

    // 2. Hard X cutoff while pushing full forward: raw_y = 127 => c_x = 63; raw_x = 60 < 63 => lx = 0
    let (tx, ty) = filter_tank_stick_3d(60.0 / 127.0, 1.0);
    assert_eq!(tx, 0.0);
    assert!((ty - 1.0).abs() < 1e-6);

    // 3. X survival above c_x = 63: raw_x = 74, f_x = 63.0 => (74 - 63) / (85 - 63) = 11 / 22 = 0.5
    let (tx, ty) = filter_tank_stick_3d(74.5 / 127.0, 1.0);
    assert!((tx - 0.5).abs() < 1e-6, "expected 0.5, got {tx}");
    assert!((ty - 1.0).abs() < 1e-6);

    // 4. 45-degree diagonal (0.7071, 0.7071): raw_x = 89, raw_y = 89, c_x = 44, c_y = 44.
    //    tx = clamp((89 - 44) / (85 - 44), 0, 1) = 1.0;
    //    ty = 89 / 100 = 0.89 (NO dzy subtraction on Y!).
    let d = std::f32::consts::FRAC_1_SQRT_2;
    let (tx, ty) = filter_tank_stick_3d(d, d);
    assert!((tx - 1.0).abs() < 1e-6, "expected tx=1.0, got {tx}");
    assert!((ty - 0.89).abs() < 1e-6, "expected ty=0.89, got {ty}");

    // 5. Gentle diagonal below f_x threshold (c_x < 32 => f_x = 0.0):
    //    raw_x = 50, raw_y = 50 => c_x = 25 < 32 => f_x = 0.0, tx = 50/85, ty = 50/100 = 0.50.
    let (tx, ty) = filter_tank_stick_3d(50.5 / 127.0, 50.5 / 127.0);
    assert!(
        (tx - (50.0 / 85.0)).abs() < 1e-6,
        "expected 50/85, got {tx}"
    );
    assert!((ty - 0.50).abs() < 1e-6, "expected 0.50, got {ty}");

    // 6. Negative signs preserved
    let (tx, ty) = filter_tank_stick_3d(-50.5 / 127.0, -50.5 / 127.0);
    assert!((tx + (50.0 / 85.0)).abs() < 1e-6);
    assert!((ty + 0.50).abs() < 1e-6);

    // 7. Exact c_x == 32 boundary (`abs_y == 64` -> `f_x = 32.0`): raw_x == 0 stays 0.0;
    //    raw_x == 32 yields 0.0; raw_x == 58 -> (58 - 32) / (85 - 32) = 26 / 53.
    assert_eq!(filter_tank_stick_3d(0.0, 64.5 / 127.0).0, 0.0);
    assert_eq!(filter_tank_stick_3d(32.5 / 127.0, 64.5 / 127.0).0, 0.0);
    let (tx_b, ty_b) = filter_tank_stick_3d(58.5 / 127.0, 64.5 / 127.0);
    assert!((tx_b - (26.0 / 53.0)).abs() < 1e-6);
    assert!((ty_b - 0.64).abs() < 1e-6);

    // 8. Non-finite (`NaN`/`Inf`) and out-of-range (`> 1.0`) safety
    assert_eq!(filter_tank_stick_3d(f32::NAN, 1.0), (0.0, 0.0));
    assert_eq!(filter_tank_stick_3d(0.5, f32::INFINITY), (0.0, 0.0));
    assert_eq!(filter_tank_stick_3d(2.0, 0.0), (1.0, 0.0));
}

#[test]
fn sh2_338_run3_stand_1tick_turn_preserves_20_mps2_decel_and_zeroes_offset() {
    let mut ctrl = PlayerLocomotionController::new();
    let mut yaw = 0.0_f32;
    let dt = 1.0 / 60.0;

    // Sprint up to Run3 (~4.47 m/s) in Tank mode
    let run_in = LocomotionInput {
        stick_y: 1.0,
        run_held: true,
        ..Default::default()
    };
    for _ in 0..120 {
        ctrl.update(&run_in, &mut yaw, dt, true);
    }
    assert_eq!(ctrl.state, LocomotionState::Run3);
    assert!(
        ctrl.speed_mps >= 4.4,
        "expected Run3 top speed ~4.47 m/s, got {}",
        ctrl.speed_mps
    );
    // Give non-zero direction_offset to verify PlayerSpeedDownToStand zeroes it on stop
    ctrl.direction_offset = PI * 0.25;

    // 1 tick neutral -> Stand (enters decelerating_from_run)
    let mut total_slide_mm = 0.0_f32;
    let out_stand = ctrl.update(&LocomotionInput::default(), &mut yaw, dt, true);
    assert_eq!(ctrl.state, LocomotionState::Stand);
    total_slide_mm += out_stand.delta_position.length();

    // Immediately push left -> TurnLeft; must keep 20.0 m/s^2 decel instead of dropping to 10.0 m/s^2
    let turn_in = LocomotionInput {
        stick_x: -1.0,
        ..Default::default()
    };
    let mut ticks_to_stop = 1_u32;
    for _ in 0..30 {
        let out = ctrl.update(&turn_in, &mut yaw, dt, true);
        assert_eq!(ctrl.state, LocomotionState::TurnLeft);
        total_slide_mm += out.delta_position.length();
        ticks_to_stop += 1;
        if ctrl.speed_mps == 0.0 {
            break;
        }
    }

    // `Run3` max speed is `4.8 m/s`; at `20.0 m/s^2`, `4.8 / 20.0 = 0.240s` = `14.4` ticks -> 15 ticks (`0.250s`),
    // vs `0.48s` (29 ticks, ~576+ mm) if decel erroneously dropped to `10.0 m/s^2`.
    let stop_time_s = ticks_to_stop as f32 * dt;
    assert_eq!(ctrl.speed_mps, 0.0, "must reach full stop");
    assert!(
        stop_time_s <= 0.255,
        "Run3->Stand->TurnLeft must stop within 15 ticks (0.25s) at 20 m/s^2, took {stop_time_s:.3}s"
    );
    assert!(
        total_slide_mm <= 295.0,
        "total slide must be <= 295 mm (not ~1000 mm ice slide), got {total_slide_mm:.1} mm"
    );
    assert_eq!(
        ctrl.direction_offset, 0.0,
        "PlayerSpeedDownToStand must zero direction_offset on stop in Tank mode"
    );
}

#[test]
fn sh2_338_run3_walk_1tick_stand_preserves_20_mps2_decel_while_normal_walk_uses_10() {
    let mut ctrl = PlayerLocomotionController::new();
    let mut yaw = 0.0_f32;
    let dt = 1.0 / 60.0;

    // Sprint to Run3 with digital input
    let run_in = LocomotionInput {
        stick_y: 1.0,
        run_held: true,
        is_digital_input: true,
        ..Default::default()
    };
    for _ in 0..120 {
        ctrl.update(&run_in, &mut yaw, dt, true);
    }
    assert_eq!(ctrl.state, LocomotionState::Run3);

    // 1 tick digital Walk (still > 4.0 m/s) -> then release to Stand
    let walk_in = LocomotionInput {
        stick_y: 1.0,
        run_held: false,
        is_digital_input: true,
        ..Default::default()
    };
    ctrl.update(&walk_in, &mut yaw, dt, true);
    assert_eq!(ctrl.state, LocomotionState::Walk);
    let speed_before_stand = ctrl.speed_mps;
    assert!(speed_before_stand > 4.0);

    ctrl.update(&LocomotionInput::default(), &mut yaw, dt, true);
    assert_eq!(ctrl.state, LocomotionState::Stand);
    let actual_decel = (speed_before_stand - ctrl.speed_mps) / dt;
    assert!(
        (actual_decel - 20.0).abs() < 0.1,
        "Run3->Walk(1 tick)->Stand must decelerate at 20.0 m/s^2, got {actual_decel:.2}"
    );

    // Contrast: normal steady Walk (1.5 m/s) -> Stand uses 10.0 m/s^2
    let mut walk_ctrl = PlayerLocomotionController::new();
    for _ in 0..60 {
        walk_ctrl.update(&walk_in, &mut yaw, dt, true);
    }
    assert_eq!(walk_ctrl.state, LocomotionState::Walk);
    let walk_speed = walk_ctrl.speed_mps;
    walk_ctrl.update(&LocomotionInput::default(), &mut yaw, dt, true);
    let walk_decel = (walk_speed - walk_ctrl.speed_mps) / dt;
    assert!(
        (walk_decel - 10.0).abs() < 0.1,
        "Normal Walk->Stand must decelerate at 10.0 m/s^2, got {walk_decel:.2}"
    );
}

#[test]
fn sh2_338_run_to_back_or_strafe_clears_run_decel_and_run_to_fall_preserves_20_mps2() {
    let dt = 1.0 / 60.0;
    let mut yaw = 0.0_f32;

    // 1. Run3 -> Back -> Stand must NOT leak 20 m/s^2 (must clear latch and use 10 m/s^2)
    let mut back_ctrl = PlayerLocomotionController::new();
    back_ctrl.enter_state(LocomotionState::Run3);
    back_ctrl.speed_mps = 4.4;
    back_ctrl.enter_state(LocomotionState::Back);
    assert!(
        !back_ctrl.decelerating_from_run,
        "Run -> Back must clear decelerating_from_run"
    );
    back_ctrl.speed_mps = 1.2;
    back_ctrl.update(&LocomotionInput::default(), &mut yaw, dt, true);
    assert_eq!(back_ctrl.state, LocomotionState::Stand);
    let back_decel = (1.2 - back_ctrl.speed_mps) / dt;
    assert!(
        (back_decel - 10.0).abs() < 0.1,
        "Back -> Stand must decelerate at 10.0 m/s^2, got {back_decel:.2}"
    );

    // 2. Run3 -> StrafeLeftWalk -> Stand must clear latch and use 10 m/s^2
    let mut strafe_ctrl = PlayerLocomotionController::new();
    strafe_ctrl.enter_state(LocomotionState::Run3);
    strafe_ctrl.speed_mps = 4.4;
    strafe_ctrl.enter_state(LocomotionState::StrafeLeftWalk);
    assert!(
        !strafe_ctrl.decelerating_from_run,
        "Run -> StrafeLeftWalk must clear decelerating_from_run"
    );

    // 3. Run3 -> Fall preserves 20 m/s^2 post-run decel and zeroes direction_offset on stop in Tank mode
    let mut fall_ctrl = PlayerLocomotionController::new();
    fall_ctrl.enter_state(LocomotionState::Run3);
    fall_ctrl.speed_mps = 4.0;
    fall_ctrl.direction_offset = PI * 0.25;
    fall_ctrl.enter_state(LocomotionState::Fall);
    assert!(fall_ctrl.decelerating_from_run);
    fall_ctrl.fall_frame = 22.0; // past frame 21 into full PlayerSpeedDownToStand
    let before = fall_ctrl.speed_mps;
    fall_ctrl.update(&LocomotionInput::default(), &mut yaw, dt, true);
    let fall_decel = (before - fall_ctrl.speed_mps) / dt;
    assert!(
        (fall_decel - 20.0).abs() < 0.1,
        "Run3 -> Fall must decelerate at 20.0 m/s^2, got {fall_decel:.2}"
    );
    for _ in 0..20 {
        fall_ctrl.update(&LocomotionInput::default(), &mut yaw, dt, true);
    }
    assert_eq!(fall_ctrl.speed_mps, 0.0);
    assert_eq!(fall_ctrl.direction_offset, 0.0);
    assert!(!fall_ctrl.decelerating_from_run);
}
