use super::*;

#[test]
fn test_controller_config_and_deadzone() {
    let config = ControllerConfig::default();
    let mut mgr = InputManager::new(config);
    assert_eq!(mgr.config.scheme, ControlScheme::Tank);

    mgr.set_control_scheme(ControlScheme::AnalogDirectional);
    assert_eq!(mgr.config.scheme, ControlScheme::AnalogDirectional);

    mgr.trigger_speaker_cue(ControllerSpeakerCue::FlashlightClick);
    assert_eq!(
        mgr.state.pending_speaker_cue,
        Some(ControllerSpeakerCue::FlashlightClick)
    );

    mgr.trigger_haptics(HapticFeedback {
        heavy_rumble: 0.8,
        light_rumble: 0.5,
        heartbeat_pulse: 1.0,
        duration_ticks: 10,
    });
    assert_eq!(mgr.state.active_haptic.duration_ticks, 10);
    assert!((mgr.state.active_haptic.heavy_rumble - 0.8).abs() < f32::EPSILON);

    mgr.press_camera_mode_cycle();
    mgr.press_shoulder_swap();
    mgr.accumulate_mouse_look(0.15, -0.05);
    mgr.accumulate_gyro_look(0.02, 0.01);
    mgr.update();
    assert!(mgr.state.camera_mode_cycle_pressed);
    assert!(mgr.state.shoulder_swap_pressed);
    assert!((mgr.state.mouse_look_delta_x - 0.15).abs() < 1e-6);
    assert!((mgr.state.gyro_look_delta_yaw - 0.02).abs() < 1e-6);

    // Next update clears single-tick pulses and look deltas
    mgr.update();
    assert!(!mgr.state.camera_mode_cycle_pressed);
    assert!(!mgr.state.shoulder_swap_pressed);
    assert!(mgr.state.mouse_look_delta_x.abs() < 1e-6);
}

#[test]
fn test_filter_deadzone_and_run_threshold() {
    assert_eq!(filter_radial_deadzone(0.10, 0.0, 0.15), (0.0, 0.0));
    assert_eq!(filter_radial_deadzone(-0.14, 0.0, 0.15), (0.0, 0.0));
    assert_eq!(filter_radial_deadzone(1.0, 0.0, 0.15), (1.0, 0.0));
    assert_eq!(filter_radial_deadzone(-1.0, 0.0, 0.15), (-1.0, 0.0));

    let (mid_x, mid_y) = filter_radial_deadzone(0.575, 0.0, 0.15);
    assert!((mid_x - 0.575).abs() < 1e-6);
    assert!(mid_y.abs() < f32::EPSILON);

    let mut mgr = InputManager::new(ControllerConfig {
        walk_run_control: crate::config::WalkRunControlMode::Analog,
        ..Default::default()
    });
    // Inside radial deadzone (r = sqrt(0.08^2 + 0.10^2) = 0.128 <= 0.15) -> both axes zeroed
    mgr.set_host_gamepad_state(GamepadSnapshot {
        connected: true,
        raw_left_stick_x: 0.08,
        raw_left_stick_y: 0.10,
        ..Default::default()
    });
    mgr.update();
    assert!(mgr.state.left_stick_x.abs() < f32::EPSILON);
    assert!(mgr.state.left_stick_y.abs() < f32::EPSILON);
    assert!(!mgr.state.is_running);

    // Outside radial deadzone (`sh2pc.exe` `FUN_00457db0`): small X is preserved (no cardinal snap)
    mgr.set_host_gamepad_state(GamepadSnapshot {
        connected: true,
        raw_left_stick_x: 0.10,
        raw_left_stick_y: 0.575,
        ..Default::default()
    });
    mgr.update();
    assert!((mgr.state.left_stick_x - 0.10).abs() < 1e-6);
    assert!((mgr.state.left_stick_y - 0.575).abs() < 1e-6);
    assert!(!mgr.state.is_running);

    mgr.set_host_gamepad_state(GamepadSnapshot {
        connected: true,
        raw_left_stick_y: 0.90,
        ..Default::default()
    });
    mgr.update();
    assert!(mgr.state.is_running);
}

#[test]
fn test_gamepad_snapshot_buttons_and_keyboard_merge() {
    let mut mgr = InputManager::new(ControllerConfig {
        walk_run_control: crate::config::WalkRunControlMode::Analog,
        ..Default::default()
    });
    mgr.set_host_keyboard_state(0.5, 0.0, 0.0, 0.0, false, true);
    mgr.set_host_gamepad_state(GamepadSnapshot {
        connected: true,
        raw_left_stick_x: 1.0,
        raw_left_stick_y: 0.0,
        action_pressed: true,
        cancel_pressed: true,
        strafe_left: true,
        strafe_right: false,
        ready_weapon_pressed: false,
        light_toggle_pressed: true,
        map_pressed: true,
        inventory_pressed: true,
        quick_turn_pressed: true,
        camera_mode_cycle_pressed: true,
        shoulder_swap_pressed: true,
        guard_pressed: true,
        guard_held: true,
        ..Default::default()
    });

    mgr.update();
    assert!((mgr.state.left_stick_x - 1.0).abs() < 1e-6);
    assert!(mgr.state.action_pressed);
    assert!(mgr.state.cancel_pressed);
    assert!(mgr.state.strafe_left);
    assert!(!mgr.state.strafe_right);
    assert!(mgr.state.ready_weapon_pressed);
    assert!(mgr.state.light_toggle_pressed);
    assert!(mgr.state.map_pressed);
    assert!(mgr.state.inventory_pressed);
    assert!(mgr.state.quick_turn_pressed);
    assert!(mgr.state.camera_mode_cycle_pressed);
    assert!(mgr.state.shoulder_swap_pressed);
    assert!(mgr.state.guard_pressed);
    assert!(mgr.state.guard_held);
    assert_eq!(
        mgr.state.pending_speaker_cue,
        Some(ControllerSpeakerCue::FlashlightClick)
    );

    // Next poll with no edge presses clears single-tick pulses
    mgr.set_host_gamepad_state(GamepadSnapshot {
        connected: true,
        guard_held: true,
        ..Default::default()
    });
    mgr.update();
    assert!(!mgr.state.light_toggle_pressed);
    assert!(!mgr.state.map_pressed);
    assert!(!mgr.state.inventory_pressed);
    assert!(!mgr.state.quick_turn_pressed);
    assert!(!mgr.state.camera_mode_cycle_pressed);
    assert!(!mgr.state.shoulder_swap_pressed);
    assert!(!mgr.state.guard_pressed);
    assert!(mgr.state.guard_held);
    assert_eq!(mgr.state.pending_speaker_cue, None);
}

#[test]
fn test_multi_tick_preserves_gamepad_combat_edge_triggers() {
    let mut mgr = InputManager::new(ControllerConfig {
        walk_run_control: crate::config::WalkRunControlMode::Analog,
        ..Default::default()
    });
    mgr.set_host_gamepad_state(GamepadSnapshot {
        connected: true,
        action_triggered: true,
        action_pressed: true,
        guard_pressed: true,
        guard_held: true,
        ..Default::default()
    });
    mgr.press_native_light_attack();
    mgr.press_native_heavy_attack();

    // Simulate a 2-tick catch-up frame (`ticks_processed == 2`):
    // tick 0 consumes pending_* into state.*; tick 1 overwrites state.* with false.
    mgr.update();
    assert!(mgr.state.action_triggered);
    assert!(mgr.state.guard_pressed);
    assert!(mgr.state.native_light_attack_pressed);
    assert!(mgr.state.native_heavy_attack_pressed);

    mgr.update();
    assert!(!mgr.state.action_triggered);
    assert!(!mgr.state.guard_pressed);
    assert!(!mgr.state.native_light_attack_pressed);
    assert!(!mgr.state.native_heavy_attack_pressed);

    // Latched combat edge triggers must preserve all 4 rising edges until drained!
    let edges = mgr.take_combat_edge_triggers();
    assert!(edges.action_triggered);
    assert!(edges.guard_pressed);
    assert!(edges.native_light_attack_pressed);
    assert!(edges.native_heavy_attack_pressed);

    // Second drain is clean.
    assert_eq!(
        mgr.take_combat_edge_triggers(),
        CombatEdgeTriggers::default()
    );
}

#[test]
fn test_run_disabled_blocks_keyboard_and_gamepad_running() {
    let mut mgr = InputManager::new(ControllerConfig {
        walk_run_control: crate::config::WalkRunControlMode::Analog,
        ..Default::default()
    });
    mgr.set_run_disabled(true);
    mgr.set_host_keyboard_state(0.0, 1.0, 0.0, 0.0, true, false);
    mgr.set_host_gamepad_state(GamepadSnapshot {
        connected: true,
        raw_left_stick_y: 0.95,
        ..Default::default()
    });
    mgr.update();
    assert!(!mgr.state.is_running, "run_disabled must block running");

    mgr.set_run_disabled(false);
    mgr.update();
    assert!(
        mgr.state.is_running,
        "clearing run_disabled must restore running"
    );
}

#[test]
fn test_sh2_253_walk_run_control_modes_on_gamepad_full_stick_deflection() {
    use crate::config::WalkRunControlMode;

    // 1. Normal (`PlayerCheckKeyInputDash` 0x00106c60, DAT_0122b392 == 0):
    // Full stick deflection without Run/Square (`guard_held = false`) MUST walk, NOT run.
    let mut mgr = InputManager::new(ControllerConfig {
        walk_run_control: WalkRunControlMode::Normal,
        ..Default::default()
    });
    mgr.set_host_gamepad_state(GamepadSnapshot {
        connected: true,
        raw_left_stick_y: 1.0,
        guard_held: false,
        ..Default::default()
    });
    mgr.update();
    assert!(
        !mgr.state.is_running,
        "Normal mode must not run on full stick deflection without guard_held"
    );

    mgr.set_host_gamepad_state(GamepadSnapshot {
        connected: true,
        raw_left_stick_y: 1.0,
        guard_held: true,
        ..Default::default()
    });
    mgr.update();
    assert!(
        mgr.state.is_running,
        "Normal mode must run when guard_held (Run/Square) is held"
    );

    // 2. Reverse (`PlayerCheckKeyInputDash` 0x00106c60, DAT_0122b392 == 1):
    // Auto-runs when `guard_held = false`, walks when `guard_held = true` (independent of stick magnitude!).
    mgr.config.walk_run_control = WalkRunControlMode::Reverse;
    mgr.set_host_gamepad_state(GamepadSnapshot {
        connected: true,
        raw_left_stick_y: 1.0,
        guard_held: false,
        ..Default::default()
    });
    mgr.update();
    assert!(
        mgr.state.is_running,
        "Reverse mode must auto-run at full stick deflection when guard_held is false"
    );

    mgr.set_host_gamepad_state(GamepadSnapshot {
        connected: true,
        raw_left_stick_y: 1.0,
        guard_held: true,
        ..Default::default()
    });
    mgr.update();
    assert!(
        !mgr.state.is_running,
        "Reverse mode must walk when guard_held (Run/Square) is held"
    );

    // 3. Analog (`sh2pc.exe` 0x01dbc002 == 2): stick magnitude >= run_threshold runs even with guard_held = false.
    mgr.config.walk_run_control = WalkRunControlMode::Analog;
    mgr.set_host_gamepad_state(GamepadSnapshot {
        connected: true,
        raw_left_stick_y: 1.0,
        guard_held: false,
        ..Default::default()
    });
    mgr.update();
    assert!(
        mgr.state.is_running,
        "Analog mode must run at full stick deflection"
    );
}

#[test]
fn test_sh2_253_view_control_search_view_l2_hold_polarity() {
    use crate::config::ViewControlMode;

    // `SLUS_202.28` `PlayerSearchVIewButtonCheck` (`0x00110e10`, `DAT_0122b390`):
    // Normal: Search View active iff L2 (`search_view_pressed`) is held.
    let mut mgr = InputManager::new(ControllerConfig {
        view_control: ViewControlMode::Normal,
        ..Default::default()
    });
    mgr.set_host_gamepad_state(GamepadSnapshot {
        connected: true,
        search_view_pressed: false,
        ..Default::default()
    });
    mgr.update();
    assert!(!mgr.state.search_view_active);

    mgr.set_host_gamepad_state(GamepadSnapshot {
        connected: true,
        search_view_pressed: true,
        ..Default::default()
    });
    mgr.update();
    assert!(mgr.state.search_view_active);

    // Reverse: Search View active when L2 (`search_view_pressed`) is released (`== 0`), inactive when held.
    mgr.config.view_control = ViewControlMode::Reverse;
    mgr.set_host_gamepad_state(GamepadSnapshot {
        connected: true,
        search_view_pressed: false,
        ..Default::default()
    });
    mgr.update();
    assert!(mgr.state.search_view_active);

    mgr.set_host_gamepad_state(GamepadSnapshot {
        connected: true,
        search_view_pressed: true,
        ..Default::default()
    });
    mgr.update();
    assert!(!mgr.state.search_view_active);
}

#[test]
fn sh2_338_filter_radial_deadzone_preserves_polar_angle_and_clamps_magnitude() {
    // Inside or on deadzone -> exact (0, 0)
    assert_eq!(filter_radial_deadzone(0.0, 0.0, 0.15), (0.0, 0.0));
    assert_eq!(filter_radial_deadzone(0.10, 0.10, 0.15), (0.0, 0.0)); // r = 0.1414 <= 0.15
    assert_eq!(filter_radial_deadzone(0.15, 0.0, 0.15), (0.0, 0.0));

    // Outside deadzone: 16 compass angles preserve exact polar angle without cardinal snapping
    for k in 0..16 {
        let theta = (k as f32) * (22.5_f32).to_radians();
        let (ox, oy) = filter_radial_deadzone(theta.cos() * 0.5, theta.sin() * 0.5, 0.15);
        let out_r = (ox * ox + oy * oy).sqrt();
        assert!((out_r - 0.5).abs() < 1e-6);
        let out_theta = oy.atan2(ox).rem_euclid(std::f32::consts::TAU);
        let diff = (out_theta - theta)
            .abs()
            .min(std::f32::consts::TAU - (out_theta - theta).abs());
        assert!(diff < 1e-5, "k={k}: polar angle drifted by {diff} rad");
    }

    // Over-unit diagonal (1.0, 1.0) clamps radial magnitude to 1.0 while keeping 45 deg
    let (ox, oy) = filter_radial_deadzone(1.0, 1.0, 0.15);
    assert!(((ox * ox + oy * oy).sqrt() - 1.0).abs() < 1e-6);
    assert!((ox - oy).abs() < 1e-6);

    // Non-finite (NaN / Inf) inputs must never propagate NaN
    assert_eq!(filter_radial_deadzone(f32::NAN, 0.5, 0.15), (0.0, 0.0));
    assert_eq!(filter_radial_deadzone(0.5, f32::NAN, 0.15), (0.0, 0.0));
    assert_eq!(filter_radial_deadzone(f32::INFINITY, 0.0, 0.15), (0.0, 0.0));
    assert_eq!(filter_radial_deadzone(0.5, 0.0, f32::NAN), (0.5, 0.0));
}
