//! Layer 3 deterministic parity tests for `SH2-356` & `SH2-357`:
//! - `SH2-356` Part 2: `PlayerLocomotionController::reset_to_stand()` and
//!   `sync_external_state()` refresh `allowed_states` (`lower_flg_on` `SLUS_202.28` `0x00106400` /
//!   `sh2pc.exe` `0x005395a0`) so James can immediately turn or back away after skipping `tenbou`
//!   (`ob01`) or exiting locked-door / event flavor text (`SH2-363`).
//! - `SH2-357`: `ModernCameraFogDamper::step` and `evaluate_modern_camera_fog_compensation` use
//!   horizontal XZ distance (`horizontal_camera_distance_mm`), eliminating the `+468 mm` vertical
//!   inflation from elevated overhead PS2 rail cameras (`ca13` cam #1) while keeping
//!   `modern_camera_fog_compensation == false` bit-identical across PS2 Rail, OTS, and FPS.

use glam::Vec3;
use sh2_core::campaign::apply_post_cutscene_handoff;
use sh2_core::config::{AppConfig, EnhancedPreset};
use sh2_core::event_camera::PostSequenceRestorePolicy;
use sh2_core::fog::{
    compensate_fog_bounds_for_modern_camera, horizontal_camera_distance_mm,
    modern_camera_min_near_mm, ModernCameraFogCompensation, ModernCameraFogDamper,
};
use sh2_core::locomotion::{LocomotionInput, LocomotionState};
use sh2_core::modern_camera::GameplayCameraMode;
use sh2_core::scenario::ScenarioKind;
use sh2_core::{EventCameraSystem, SimulationCore};

#[test]
fn sh2_356_post_cutscene_handoff_unlocks_turn_and_back_immediately_from_run() {
    let mut sim = SimulationCore::new(ScenarioKind::LetterFromSilentHeaven);
    let mut event_camera = EventCameraSystem::default();

    // Simulate James sprinting into the `er01 -> ob01` door before `tenbou` starts so
    // `allowed_states` is restricted to `Run1`/`Walk` transitions (which exclude `TurnLeft`,
    // `TurnRight`, and `Back`).
    let mut yaw = 0.0f32;
    let run_input = LocomotionInput {
        stick_x: 0.0,
        stick_y: 1.0,
        run_held: true,
        health_fraction: 1.0,
        ..Default::default()
    };
    for _ in 0..20 {
        sim.locomotion
            .update(&run_input, &mut yaw, 1.0 / 60.0, true);
    }
    assert!(
        sim.locomotion.state.is_running() || sim.locomotion.state == LocomotionState::Walk,
        "precondition: James should be walking/running before cutscene trigger, got {:?}",
        sim.locomotion.state
    );
    assert!(
        !sim.locomotion.can_transition_to(LocomotionState::Back),
        "precondition: Walk/Run allowed_states excludes Back"
    );

    // Skip/finish `tenbou` via `apply_post_cutscene_handoff` -> `reset_locomotion_to_idle`.
    apply_post_cutscene_handoff(
        &mut sim,
        &mut event_camera,
        Some([19_341.055, -69.839, -524.99]),
        Some((-64.29_f32).to_radians()),
        PostSequenceRestorePolicy::ReevaluateAtPlayerPose,
    );

    assert_eq!(sim.locomotion.state, LocomotionState::Stand);
    assert!(
        sim.locomotion.can_transition_to(LocomotionState::TurnLeft),
        "Stand must allow TurnLeft immediately after cutscene skip"
    );
    assert!(
        sim.locomotion.can_transition_to(LocomotionState::TurnRight),
        "Stand must allow TurnRight immediately after cutscene skip"
    );
    assert!(
        sim.locomotion.can_transition_to(LocomotionState::Back),
        "Stand must allow Back immediately after cutscene skip"
    );

    // Very first gameplay frame with Back input must transition immediately (zero delay).
    let back_input = LocomotionInput {
        stick_x: 0.0,
        stick_y: -1.0,
        health_fraction: 1.0,
        ..Default::default()
    };
    let out = sim
        .locomotion
        .update(&back_input, &mut yaw, 1.0 / 60.0, true);
    assert_eq!(
        out.state,
        LocomotionState::Back,
        "James must step back on the very first post-skip frame"
    );
}

#[test]
fn sh2_356_locked_event_idle_and_event_anim_refresh_allowed_states() {
    let mut sim = SimulationCore::new(ScenarioKind::LetterFromSilentHeaven);
    let mut yaw = 0.0f32;
    let run_input = LocomotionInput {
        stick_x: 0.0,
        stick_y: 1.0,
        run_held: true,
        health_fraction: 1.0,
        ..Default::default()
    };
    for _ in 0..15 {
        sim.locomotion
            .update(&run_input, &mut yaw, 1.0 / 60.0, true);
    }

    sim.tick_locked_event_idle(1.0 / 60.0);
    assert_eq!(sim.locomotion.state, LocomotionState::Stand);
    assert!(sim.locomotion.can_transition_to(LocomotionState::TurnLeft));
    assert!(sim.locomotion.can_transition_to(LocomotionState::TurnRight));
    assert!(sim.locomotion.can_transition_to(LocomotionState::Back));

    // Also verify `start_event_anim` resets `allowed_states` to `Stand`.
    for _ in 0..15 {
        sim.locomotion
            .update(&run_input, &mut yaw, 1.0 / 60.0, true);
    }
    sim.start_event_anim(0x0065);
    assert_eq!(sim.locomotion.state, LocomotionState::Stand);
    assert!(sim.locomotion.can_transition_to(LocomotionState::Back));
}

#[test]
fn sh2_357_ca13_horizontal_xz_eliminates_overhead_camera_fog_inflation() {
    // Exact `ca13` playtest telemetry coordinates (`2026-12-16` reports `110710`, `110724`, `110730`):
    let player_pos = Vec3::new(-4203.389, 2998.8164, 2228.2236);
    let rail_eye = Vec3::new(-3042.331, 1111.3175, 2272.4355);
    let ots_eye = Vec3::new(-3573.878, 2215.4395, 2405.5447);
    let fps_eye = Vec3::new(-4250.2856, 2172.6157, 2225.5203);

    let mut damper = ModernCameraFogDamper::default();
    let d_rail_xz = damper.step("ca13", player_pos, rail_eye, 1.0 / 60.0);
    // Horizontal XZ distance is ~1161.90 mm (not 3D 1629.51 mm, eliminating +467.61 mm vertical inflation).
    assert!(
        (d_rail_xz - 1161.90).abs() < 1.0,
        "expected horizontal d_rail_xz ~1161.90 mm, got {d_rail_xz:.2}"
    );

    let head_pos = player_pos + Vec3::new(0.0, sh2_core::fog::MODERN_CAMERA_HEAD_ANCHOR_Y_MM, 0.0);
    let d_ots_xz = horizontal_camera_distance_mm(ots_eye, player_pos);
    let d_fps_xz = horizontal_camera_distance_mm(fps_eye, player_pos);
    let d_ots_3d = (ots_eye - head_pos).length();
    let d_fps_3d = (fps_eye - head_pos).length();
    assert!((d_ots_xz - 654.01).abs() < 1.0);
    assert!((d_fps_xz - 46.97).abs() < 1.0);

    let (ots_near, ots_far) = compensate_fog_bounds_for_modern_camera(
        3000.0,
        5500.0,
        (d_rail_xz - d_ots_xz).max(0.0),
        modern_camera_min_near_mm(d_ots_3d),
    );
    assert!(
        (ots_near - 2492.1).abs() < 2.0 && (ots_far - 4992.1).abs() < 2.0,
        "OTS XZ fog bounds expected ~2492..4992 mm (was 2026..4526 mm), got {ots_near:.1}..{ots_far:.1}"
    );

    let (fps_near, fps_far) = compensate_fog_bounds_for_modern_camera(
        3000.0,
        5500.0,
        (d_rail_xz - d_fps_xz).max(0.0),
        modern_camera_min_near_mm(d_fps_3d),
    );
    assert!(
        (fps_near - 1885.1).abs() < 2.0 && (fps_far - 4385.1).abs() < 2.0,
        "FPS XZ fog bounds expected ~1885..4385 mm (was 1464..3964 mm), got {fps_near:.1}..{fps_far:.1}"
    );

    // Purely overhead camera directly above James (`dx = 0, dz = 0, dy = -2500`) must yield 0 shift.
    let mut overhead_damper = ModernCameraFogDamper::default();
    let d_overhead = overhead_damper.step(
        "ca13",
        player_pos,
        player_pos + Vec3::new(0.0, -2500.0, 0.0),
        1.0 / 60.0,
    );
    assert!(
        d_overhead.abs() < 1e-4,
        "directly overhead rail camera must produce 0.0 horizontal distance, got {d_overhead}"
    );
}

#[test]
fn sh2_357_disabled_toggle_and_preset_defaults() {
    let mut sim = SimulationCore::new(ScenarioKind::LetterFromSilentHeaven);
    sim.scenario.current_room = "ca13".to_string();
    sim.scenario.player_position = Vec3::new(-4203.389, 2998.8164, 2228.2236);
    sim.prev_player_position = sim.scenario.player_position;
    sim.camera.curr_snapshot.eye = Vec3::new(-3042.331, 1111.3175, 2272.4355);
    sim.camera.prev_snapshot.eye = sim.camera.curr_snapshot.eye;

    for mode in [
        GameplayCameraMode::ClassicPs2Rail,
        GameplayCameraMode::OverTheShoulder,
        GameplayCameraMode::FirstPerson,
    ] {
        sim.modern_camera.active_mode = mode;
        let comp = sim.evaluate_modern_camera_fog_compensation(1.0, 1.0 / 60.0, false, false);
        assert_eq!(
            comp,
            ModernCameraFogCompensation::NONE,
            "disabled toggle must return NONE for {mode:?}"
        );
    }

    // Verify preset defaults (NativeEnhanced = true per SH2-357 sign-off, ClassicPs2/EE = false).
    let mut cfg = AppConfig::default();
    cfg.apply_enhanced_preset(EnhancedPreset::Ps2Authentic);
    assert!(!cfg.video.modern_camera_fog_compensation);
    cfg.apply_enhanced_preset(EnhancedPreset::Sh2ee);
    assert!(!cfg.video.modern_camera_fog_compensation);
    cfg.apply_enhanced_preset(EnhancedPreset::NativeEnhanced);
    assert!(cfg.video.modern_camera_fog_compensation);
}
