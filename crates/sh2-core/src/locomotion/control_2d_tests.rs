//! Deterministic 1:1 PS2/PC parity tests for 2D Controls (`Chacter/m3_play_2d.c` / `sh2pc.exe` `0x00547fa0`).

use std::f32::consts::{FRAC_PI_2, FRAC_PI_4, FRAC_PI_6, PI};

use super::control_2d::{
    classify_aim_quadrant_2d, player_change_angle_to_camera_y, step_guard_2d_speed, AimQuadrant2D,
    CAMERA_YAW_TURN_SCALE, GREAT_KNIFE_WALK_2D_SPEEDS, GUARD_2D_PUSHBACK_SPEED_MPS,
    PC_STICK_UNLOCK_ANGLE_RAD, STRAFE_RUN_2D_ANALOG_WATER_MULTIPLIER,
    STRAFE_WALK_2D_AIM_RUN_CAP_MPS,
};
use super::{
    wrap_angle, LocomotionInput, LocomotionState, PlayerLocomotionController, SH2_WORLD_UNIT_SCALE,
    WATER_SPEED_MULTIPLIER,
};

#[test]
fn test_2d_smooth_pan_tracks_live_camera_yaw_continuously() {
    let mut ctrl = PlayerLocomotionController::new();
    let mut yaw = 0.0f32;
    let dt = 1.0 / 60.0;

    // Smooth camera pan from 0.0 -> +0.4 -> +0.8 rad with stick held straight up (+Y):
    // `vcRetCamMvSmoothF() == 1` (`camera_move_smooth = true`) must NOT latch and must update live.
    for &cam_yaw in &[0.0f32, 0.4, 0.8] {
        let input = LocomotionInput {
            stick_y: 1.0,
            camera_yaw: cam_yaw,
            camera_move_smooth: true,
            ..Default::default()
        };
        ctrl.update(&input, &mut yaw, dt, false);
        assert!(
            !ctrl.control_2d.latched,
            "Smooth rail pan must never engage camera-cut latch"
        );
        assert!(
            (ctrl.control_2d.move_world_angle - cam_yaw).abs() < 1e-5,
            "Smooth pan must track live camera yaw {cam_yaw}, got {}",
            ctrl.control_2d.move_world_angle
        );
    }
    assert!(
        yaw > 0.0,
        "Character yaw must converge toward panned camera"
    );
}

#[test]
fn test_2d_hard_camera_cut_latches_pre_cut_yaw_until_neutral_or_30deg() {
    let mut ctrl = PlayerLocomotionController::new();
    let mut yaw = 0.0f32;
    let dt = 1.0 / 60.0;

    // 1. Tick 0: Smooth camera at yaw = 0.0, walking straight up (+Z).
    let pre_cut = LocomotionInput {
        stick_y: 1.0,
        camera_yaw: 0.0,
        camera_move_smooth: true,
        ..Default::default()
    };
    ctrl.update(&pre_cut, &mut yaw, dt, false);
    assert!(!ctrl.control_2d.latched);
    assert!((ctrl.control_2d.active_read_yaw() - 0.0).abs() < 1e-5);

    // 2. Tick 1: Hard 180-degree camera cut (`camera_move_smooth = false`, camera_yaw = PI)
    //    while player keeps holding stick straight up (+Y).
    let hard_cut = LocomotionInput {
        stick_y: 1.0,
        camera_yaw: PI,
        camera_move_smooth: false,
        ..Default::default()
    };
    let out_cut = ctrl.update(&hard_cut, &mut yaw, dt, false);
    assert!(ctrl.control_2d.latched, "Hard cut must engage yaw latch");
    assert!(ctrl.cam_locked, "Public cam_locked mirror must match latch");
    assert!(
        (ctrl.control_2d.active_read_yaw() - 0.0).abs() < 1e-5,
        "Latched pre-cut slot must preserve 0.0 rad, got {}",
        ctrl.control_2d.active_read_yaw()
    );
    assert!(
        out_cut.delta_position.z > 0.0,
        "Player must continue moving +Z across hard 180° camera cut, got {:?}",
        out_cut.delta_position
    );

    // 3. Tick 2: Small stick wiggle (15° < 30° = 0.5235988 rad) must KEEP the pre-cut latch.
    let small_angle = 15.0f32.to_radians();
    let small_wiggle = LocomotionInput {
        stick_x: small_angle.sin(),
        stick_y: small_angle.cos(),
        camera_yaw: PI,
        camera_move_smooth: true,
        ..Default::default()
    };
    ctrl.update(&small_wiggle, &mut yaw, dt, false);
    assert!(
        ctrl.control_2d.latched,
        "Stick change < 30° (0.5235988 rad) must keep camera-cut latch"
    );
    assert!((ctrl.control_2d.active_read_yaw() - 0.0).abs() < 1e-5);

    // 4. Tick 3: Retail PC 30° stick rotation (`>= PC_STICK_UNLOCK_ANGLE_RAD`) unlocks latch
    //    and switches immediately to the new post-cut camera yaw (`PI`).
    let unlock_angle = PC_STICK_UNLOCK_ANGLE_RAD + 0.02;
    let big_turn = LocomotionInput {
        stick_x: unlock_angle.sin(),
        stick_y: unlock_angle.cos(),
        camera_yaw: PI,
        camera_move_smooth: true,
        ..Default::default()
    };
    ctrl.update(&big_turn, &mut yaw, dt, false);
    assert!(
        !ctrl.control_2d.latched,
        "Retail PC >= 30° stick rotation must unlock camera-cut latch"
    );
    assert!(
        (ctrl.control_2d.active_read_yaw() - PI).abs() < 1e-5,
        "Post-unlock active yaw must be new camera yaw PI, got {}",
        ctrl.control_2d.active_read_yaw()
    );

    // 5. Verify stick-neutral unlock (`SLUS_202.28` `0x00113470` & `sh2pc.exe` `0x00547fa0`).
    let second_cut = LocomotionInput {
        stick_y: 1.0,
        camera_yaw: FRAC_PI_2,
        camera_move_smooth: false,
        ..Default::default()
    };
    ctrl.update(&second_cut, &mut yaw, dt, false);
    assert!(ctrl.control_2d.latched);

    let neutral = LocomotionInput {
        stick_x: 0.0,
        stick_y: 0.0,
        camera_yaw: FRAC_PI_2,
        camera_move_smooth: true,
        ..Default::default()
    };
    ctrl.update(&neutral, &mut yaw, dt, false);
    assert!(
        !ctrl.control_2d.latched,
        "Stick neutral must unlock camera-cut latch"
    );
}

#[test]
fn test_2d_search_view_latches_without_overwriting_active_slot() {
    let mut ctrl = PlayerLocomotionController::new();
    let mut yaw = 0.0f32;
    let dt = 1.0 / 60.0;

    // Establish initial camera yaw = 0.0
    ctrl.update(
        &LocomotionInput {
            stick_y: 1.0,
            camera_yaw: 0.0,
            camera_move_smooth: true,
            ..Default::default()
        },
        &mut yaw,
        dt,
        false,
    );

    // Engage Search View (`search_view_active = true`) while camera pans to +PI/2:
    // retail PC (`0x00547fa0` lines 4859-4879) latches pre-search yaw and preserves it.
    ctrl.update(
        &LocomotionInput {
            stick_y: 1.0,
            camera_yaw: FRAC_PI_2,
            camera_move_smooth: true,
            search_view_active: true,
            ..Default::default()
        },
        &mut yaw,
        dt,
        false,
    );
    assert!(ctrl.control_2d.latched);
    assert!((ctrl.control_2d.active_read_yaw() - 0.0).abs() < 1e-5);
}

#[test]
fn test_2d_aiming_quadrants_preserve_yaw_and_translate_along_world_angle() {
    // Golden-vector boundary check for `classify_aim_quadrant_2d` (`0x00113470` / `0x00547fa0`)
    assert_eq!(classify_aim_quadrant_2d(0.0, 0.0), AimQuadrant2D::Forward);
    assert_eq!(
        classify_aim_quadrant_2d(FRAC_PI_4 - 0.01, 0.0),
        AimQuadrant2D::Forward
    );
    assert_eq!(
        classify_aim_quadrant_2d(FRAC_PI_4 + 0.01, 0.0),
        AimQuadrant2D::StrafeRight
    );
    assert_eq!(
        classify_aim_quadrant_2d(-FRAC_PI_4 - 0.01, 0.0),
        AimQuadrant2D::StrafeLeft
    );
    assert_eq!(
        classify_aim_quadrant_2d(3.0 * FRAC_PI_4 + 0.01, 0.0),
        AimQuadrant2D::Back
    );
    assert_eq!(
        classify_aim_quadrant_2d(-3.0 * FRAC_PI_4 - 0.01, 0.0),
        AimQuadrant2D::Back
    );

    let dt = 1.0 / 60.0;
    let initial_yaw = 0.0f32;

    // 1. Aiming + stick right (+X) -> StrafeRightWalk, yaw MUST NOT rotate, displacement along +X
    let mut ctrl = PlayerLocomotionController::new();
    let mut yaw = initial_yaw;
    let out_r = ctrl.update(
        &LocomotionInput {
            stick_x: 1.0,
            stick_y: 0.0,
            is_aiming: true,
            camera_yaw: 0.0,
            ..Default::default()
        },
        &mut yaw,
        dt,
        false,
    );
    assert_eq!(out_r.state, LocomotionState::StrafeRightWalk);
    assert_eq!(ctrl.control_2d.aim_quadrant, AimQuadrant2D::StrafeRight);
    assert!(
        (yaw - initial_yaw).abs() < 1e-6,
        "2D aiming must NOT rotate character yaw"
    );
    assert!(out_r.delta_position.x > 0.0 && out_r.delta_position.z.abs() < 1e-4);

    // 2. Aiming + stick left (-X) -> StrafeLeftWalk, yaw preserved, displacement along -X
    ctrl.reset();
    yaw = initial_yaw;
    let out_l = ctrl.update(
        &LocomotionInput {
            stick_x: -1.0,
            stick_y: 0.0,
            is_aiming: true,
            camera_yaw: 0.0,
            ..Default::default()
        },
        &mut yaw,
        dt,
        false,
    );
    assert_eq!(out_l.state, LocomotionState::StrafeLeftWalk);
    assert_eq!(ctrl.control_2d.aim_quadrant, AimQuadrant2D::StrafeLeft);
    assert!((yaw - initial_yaw).abs() < 1e-6);
    assert!(out_l.delta_position.x < 0.0 && out_l.delta_position.z.abs() < 1e-4);

    // 3. Aiming + stick down (-Y) -> Back, yaw preserved, displacement along -Z
    ctrl.reset();
    yaw = initial_yaw;
    let out_b = ctrl.update(
        &LocomotionInput {
            stick_x: 0.0,
            stick_y: -1.0,
            is_aiming: true,
            camera_yaw: 0.0,
            ..Default::default()
        },
        &mut yaw,
        dt,
        false,
    );
    assert_eq!(out_b.state, LocomotionState::Back);
    assert_eq!(ctrl.control_2d.aim_quadrant, AimQuadrant2D::Back);
    assert!((yaw - initial_yaw).abs() < 1e-6);
    assert!(out_b.delta_position.z < 0.0 && out_b.delta_position.x.abs() < 1e-4);

    // 4. Aiming + diagonal (+X, +Y at 30° = PI/6 -> Forward quadrant, translates directly along 30°!)
    ctrl.reset();
    yaw = initial_yaw;
    let diag = FRAC_PI_6;
    let out_d = ctrl.update(
        &LocomotionInput {
            stick_x: diag.sin(),
            stick_y: diag.cos(),
            is_aiming: true,
            camera_yaw: 0.0,
            ..Default::default()
        },
        &mut yaw,
        dt,
        false,
    );
    assert_eq!(out_d.state, LocomotionState::Walk);
    assert!((yaw - initial_yaw).abs() < 1e-6);
    let move_heading = out_d.delta_position.x.atan2(out_d.delta_position.z);
    assert!(
        (move_heading - diag).abs() < 1e-4,
        "PlayerUpdatePosition2D must translate directly along chara+0xb8 ({diag}), got {move_heading}"
    );
}

#[test]
fn test_2d_locked_states_suppress_player_change_angle_to_camera_y() {
    let dt = 1.0 / 60.0;

    // 1. Fall state must preserve yaw even with stick pushing 90° right
    let mut ctrl = PlayerLocomotionController::new();
    let mut yaw = 0.25f32;
    let out_fall = ctrl.update(
        &LocomotionInput {
            stick_x: 1.0,
            trigger_fall: true,
            camera_yaw: 0.0,
            ..Default::default()
        },
        &mut yaw,
        dt,
        false,
    );
    assert_eq!(out_fall.state, LocomotionState::Fall);
    assert!(
        (yaw - 0.25).abs() < 1e-6,
        "Fall state must not run PlayerChangeAngleToCameraY"
    );

    // 2. WallF state must preserve yaw even with stick pushing 90° right
    ctrl.reset();
    yaw = 0.5f32;
    ctrl.state = LocomotionState::WallF;
    let out_wf = ctrl.update(
        &LocomotionInput {
            stick_x: 1.0,
            camera_yaw: 0.0,
            ..Default::default()
        },
        &mut yaw,
        dt,
        false,
    );
    assert_eq!(out_wf.state, LocomotionState::WallF);
    assert!(
        (yaw - 0.5).abs() < 1e-6,
        "WallF state must not run PlayerChangeAngleToCameraY"
    );
}

#[test]
fn test_2d_specific_dynamics_aim_run_cap_water_strafe_nata_and_guard() {
    let dt = 1.0 / 60.0;

    // 1. `lower_rswalk_2d` Aim + Run cap is `1.9499999 m/s` (975 units/s), NOT 3D's `1.8 m/s`!
    let mut ctrl = PlayerLocomotionController::new();
    let mut yaw = 0.0f32;
    let out_strafe_run_aim = ctrl.update(
        &LocomotionInput {
            stick_x: 1.0,
            is_aiming: true,
            run_held: true,
            camera_yaw: 0.0,
            ..Default::default()
        },
        &mut yaw,
        dt,
        false,
    );
    assert_eq!(out_strafe_run_aim.state, LocomotionState::StrafeRightWalk);
    let expected_units = STRAFE_WALK_2D_AIM_RUN_CAP_MPS * SH2_WORLD_UNIT_SCALE;
    assert!(
        (out_strafe_run_aim.linear_speed - expected_units).abs() < 1e-2,
        "2D StrafeWalk Aim+Run must cap at {expected_units} units/s (1.9499999 m/s), got {}",
        out_strafe_run_aim.linear_speed
    );

    // 2. `lower_walk_2d_nata` (`sh2pc.exe` `0x00546bc0`): frame 3 = 0.25 m/s (vs SLUS 0.045 m/s)
    ctrl.reset();
    yaw = 0.0;
    let out_nata = ctrl.update(
        &LocomotionInput {
            stick_y: 1.0,
            is_great_knife: true,
            anim_frame: 3,
            ..Default::default()
        },
        &mut yaw,
        dt,
        false,
    );
    assert_eq!(out_nata.state, LocomotionState::Walk);
    assert!(
        (ctrl.speed_mps - GREAT_KNIFE_WALK_2D_SPEEDS[3]).abs() < 1e-5,
        "2D Great Knife frame 3 must be 0.25 m/s (sh2pc 0x00546bc0), got {}",
        ctrl.speed_mps
    );

    // 3. `lower_lsrun_2d` analog water 0.9x multiplier * `PlayerUpdatePosition2D` 0.65x water scalar
    ctrl.reset();
    yaw = 0.0;
    ctrl.state = LocomotionState::StrafeLeftRun;
    let dyn_water = ctrl.execute_state_dynamics(
        &LocomotionInput {
            in_water: true,
            is_digital_input: false,
            ..Default::default()
        },
        &mut yaw,
        dt,
        0.0,
        1.0,
        true,
        600.0,
        false,
    );
    let expected_lsrun_water = 3.8 * STRAFE_RUN_2D_ANALOG_WATER_MULTIPLIER;
    assert!(
        (dyn_water.effective_speed_mps - expected_lsrun_water).abs() < 1e-5,
        "2D analog lsrun in water must apply 0.9x ({expected_lsrun_water}), got {}",
        dyn_water.effective_speed_mps
    );
    let total_water_speed = dyn_water.effective_speed_mps * WATER_SPEED_MULTIPLIER;
    assert!((total_water_speed - (3.8 * 0.9 * 0.65)).abs() < 1e-5);

    // 4. `PlayerChangeAngleToCameraY` (`0x00111370` / `0x00546b10`) golden vector & overshoot snap
    let mut test_yaw = 0.0f32;
    player_change_angle_to_camera_y(&mut test_yaw, 1.0, dt);
    let expected_step = 1.0 * CAMERA_YAW_TURN_SCALE * dt;
    assert!((test_yaw - expected_step).abs() < 1e-6);

    let mut snap_yaw = 0.0f32;
    player_change_angle_to_camera_y(&mut snap_yaw, 1.0, 0.5);
    assert!(
        (wrap_angle(snap_yaw - 1.0)).abs() < 1e-6,
        "Overshoot must snap exactly to target_world_angle"
    );

    // 5. `lower_guard_2d` (`SLUS_202.28` `0x00112f40`): 1.75 m/s for frames < 8, 10 m/s^2 decel >= 8
    assert!((step_guard_2d_speed(0.0, 0, dt) - GUARD_2D_PUSHBACK_SPEED_MPS).abs() < 1e-6);
    assert!((step_guard_2d_speed(0.0, 7, dt) - GUARD_2D_PUSHBACK_SPEED_MPS).abs() < 1e-6);
    assert!((step_guard_2d_speed(1.75, 8, dt) - (1.75 - 10.0 * dt)).abs() < 1e-6);
}

#[test]
fn test_2d_sim_bridge_wires_vc_ret_cam_mv_smooth_f_into_locomotion() {
    use crate::input::ControlScheme;
    use crate::scenario::ScenarioKind;
    use crate::simulation::SimulationCore;
    use glam::Vec3;

    let mut sim = SimulationCore::new(ScenarioKind::LetterFromSilentHeaven);
    sim.collision = crate::collision::CollisionWorld::new();
    sim.input
        .set_control_scheme(ControlScheme::AnalogDirectional);
    sim.snap_player_transform(Vec3::ZERO, 0.0);

    // Tick 0: smooth camera looking along +Z (`yaw = 0.0`)
    sim.camera.curr_snapshot.eye = Vec3::new(0.0, -1000.0, -2500.0);
    sim.camera.curr_snapshot.target = Vec3::new(0.0, -1000.0, 0.0);
    sim.camera.last_move_smooth = true;
    sim.input.state.left_stick_x = 0.0;
    sim.input.state.left_stick_y = 1.0;

    let (in0, is_tank0) = sim.prepare_locomotion_for_camera();
    assert!(!is_tank0);
    assert!(in0.camera_move_smooth);
    sim.locomotion
        .update(&in0, &mut sim.scenario.player_yaw, 1.0 / 60.0, is_tank0);
    assert!(!sim.locomotion.control_2d.latched);

    // Tick 1: hard 180-degree camera cut (`last_move_smooth = false`, looking along -Z)
    sim.camera.curr_snapshot.eye = Vec3::new(0.0, -1000.0, 2500.0);
    sim.camera.curr_snapshot.target = Vec3::new(0.0, -1000.0, 0.0);
    sim.camera.last_move_smooth = false;

    let (in1, is_tank1) = sim.prepare_locomotion_for_camera();
    assert!(!is_tank1);
    assert!(!in1.camera_move_smooth);
    let out1 = sim
        .locomotion
        .update(&in1, &mut sim.scenario.player_yaw, 1.0 / 60.0, is_tank1);
    assert!(sim.locomotion.control_2d.latched);
    assert!(
        out1.delta_position.z > 0.0,
        "Hard cut in ClassicPs2Rail 2D mode must preserve +Z movement, got {:?}",
        out1.delta_position
    );
}
