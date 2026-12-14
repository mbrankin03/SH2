//! Edge-case & regression tests for `SH2-312` Tech Lead review items:
//! - Open-space `.cld` convergence (`FIRST_PERSON_MAX_CONVERGENCE_DISTANCE = 12_000.0`) &
//!   close-wall behind-muzzle fallback guard (`MIN_MUZZLE_CONVERGENCE_FORWARD_UNITS = 10.0`).
//! - `BothArmsPitchTracker` melee exclusion (`weapon_id = 5..=8`) & `manual_pitch_override = None`
//!   classic auto-aim preservation.
//! - `step_first_person_head_follow_while_locked` guards (`camera_mode != FirstPerson`,
//!   `event_anim == None`, `dt_sec <= 0.0`) and zero-lag `prev_frame == curr_frame` snap.
//! - `remap_gamepad_for_modern_fps_aiming` weapon-equip while holding `R2` (no spurious rising
//!   edge) and `ControllerPreset::Type3` `strafe_left`/`strafe_right` suppression.
//! - Pure-forward FPS sprint vs ADS forward+run vs diagonal forward+run yaw-lock behavior.

use glam::Vec3;
use sh2_core::animation::head_tracking::BothArmsPitchTracker;
use sh2_core::animation::{JamesStageClips, PlayerEventAnimState};
use sh2_core::collision::CollisionWorld;
use sh2_core::config::{ControlOptions, GameplayCameraMode};
use sh2_core::input::GamepadSnapshot;
use sh2_core::locomotion::LocomotionState;
use sh2_core::modern_camera::sim_bridge::remap_gamepad_for_modern_fps_aiming;
use sh2_core::modern_camera::{FirstPersonCameraRig, FIRST_PERSON_MAX_CONVERGENCE_DISTANCE};
use sh2_core::scenario::ScenarioKind;
use sh2_core::SimulationCore;

#[test]
fn fps_convergence_open_space_and_close_wall_guard() {
    // 1. Open space (empty `.cld` world): center ray converges at `FIRST_PERSON_MAX_CONVERGENCE_DISTANCE` (12_000.0)
    let empty_world = CollisionWorld::new();
    let eye = Vec3::new(0.0, -845.0, 0.0);
    let forward = Vec3::Z;
    let conv_open =
        FirstPersonCameraRig::compute_center_ray_convergence_point(eye, forward, &empty_world);
    assert!(
        (conv_open - (eye + forward * FIRST_PERSON_MAX_CONVERGENCE_DISTANCE)).length() < 1e-2,
        "Open-space convergence must land at 12_000.0 units along forward, got {conv_open:?}"
    );

    // 2. Very close `.cld` wall (depth = 200 -> front wall at z = +100.0, behind muzzle at z = 200.0):
    //    must fall back cleanly to `forward` with zero backward ray.
    let tight_room = CollisionWorld::create_synthetic_room(2000.0, 200.0, 2000.0, 0.0, 0.0);
    let conv_close =
        FirstPersonCameraRig::compute_center_ray_convergence_point(eye, forward, &tight_room);
    assert!(
        conv_close.z < 110.0,
        "Tight room front wall should be hit near z=100, got {conv_close:?}"
    );
    let muzzle_pos = Vec3::new(40.0, -680.0, 200.0);
    let dir = FirstPersonCameraRig::converged_muzzle_direction(muzzle_pos, conv_close, forward);
    assert!(
        (dir - forward).length() < 1e-5,
        "Close wall behind muzzle must fall back to forward, got {dir:?}"
    );
    assert!(dir.z > 0.99, "Must never produce a backward ray");
}

#[test]
fn both_arms_pitch_melee_exclusion_and_classic_auto_aim_preserved() {
    let feet = Vec3::ZERO;

    // Melee weapons (`5..=8`: Wooden Plank, Steel Pipe, Chainsaw, Great Knife) are ineligible in
    // `PlayerCheckBothArmsAngle` (`DAT_003c8408 < 5`) and must stay at `0.0` even with override.
    for melee_id in 5u8..=8 {
        let mut tracker = BothArmsPitchTracker {
            manual_pitch_override: Some(1.0),
            ..Default::default()
        };
        tracker.step(feet, None, melee_id, true, 1.0);
        assert!(
            tracker.pitch_rad.abs() < 1e-6,
            "Melee weapon {melee_id} must remain at 0.0 rad, got {}",
            tracker.pitch_rad
        );
    }

    // `manual_pitch_override = None` preserves classic enemy-target auto-aim pitch calculation.
    let mut classic = BothArmsPitchTracker::default();
    let high_enemy = Vec3::new(0.0, -1800.0, 1000.0); // +45 deg above shoulder (-800 mm)
    classic.step(feet, Some(high_enemy), 2, true, 1.0);
    assert!(
        (classic.pitch_rad - std::f32::consts::FRAC_PI_4).abs() < 1e-4,
        "Classic auto-aim pitch must remain FRAC_PI_4 when override is None, got {}",
        classic.pitch_rad
    );
}

#[test]
fn head_follow_guards_and_zero_interpolation_lag() {
    let mut sim = SimulationCore::new(ScenarioKind::LetterFromSilentHeaven);
    sim.collision = CollisionWorld::create_synthetic_room(8000.0, 8000.0, 2400.0, 0.0, 0.0);

    let mut opts = ControlOptions {
        default_camera_mode: GameplayCameraMode::OverTheShoulder,
        first_person_track_event_anim_head: true,
        ..Default::default()
    };
    sim.apply_control_options(&opts);
    sim.start_event_anim(JamesStageClips::ITEM_PICKUP_CROUCH_ANIM_ID);

    // 1. Not in FirstPerson -> false
    assert!(!sim.step_first_person_head_follow_while_locked(1.0 / 60.0));

    // Switch to FirstPerson
    opts.default_camera_mode = GameplayCameraMode::FirstPerson;
    sim.apply_control_options(&opts);
    for _ in 0..25 {
        sim.tick();
    }

    // 2. Paused (`dt_sec <= 0.0`) -> false
    assert!(!sim.step_first_person_head_follow_while_locked(0.0));
    assert!(!sim.step_first_person_head_follow_while_locked(-0.016));

    // 3. No active event animation (`PlayerEventAnimState::None`) -> false
    sim.event_anim = PlayerEventAnimState::None;
    assert!(!sim.step_first_person_head_follow_while_locked(1.0 / 60.0));

    // 4. Active crouch event animation + `dt_sec > 0.0`: returns true and snaps
    //    `prev_frame == curr_frame` so `active_camera_eye(0.0) == active_camera_eye(1.0)`.
    sim.start_event_anim(JamesStageClips::ITEM_PICKUP_CROUCH_ANIM_ID);
    sim.modern_camera.first_person.external_model_head = Some(Vec3::new(0.0, -520.0, 0.0));
    assert!(sim.step_first_person_head_follow_while_locked(1.0 / 60.0));
    assert_eq!(
        sim.active_camera_eye(0.0),
        sim.active_camera_eye(1.0),
        "prev_frame must match curr_frame after display-rate head-follow step (zero 1-frame lag)"
    );
}

#[test]
fn gamepad_remap_weapon_equip_no_spurious_fire_and_type3_strafe_clear() {
    let mut prev_r2 = false;

    // 1. Hold R2 while unarmed -> `prev_r2` tracks held state, no fire triggered
    let mut unarmed = GamepadSnapshot {
        connected: true,
        ready_weapon_pressed: true,
        r2_analog_pressure: 0.9,
        ..Default::default()
    };
    remap_gamepad_for_modern_fps_aiming(
        &mut unarmed,
        &mut prev_r2,
        true,
        GameplayCameraMode::FirstPerson,
        false,
    );
    assert!(prev_r2);
    assert!(!unarmed.action_triggered);

    // 2. Next frame: weapon equipped while R2 is STILL held -> `action_triggered` MUST be false
    let mut just_equipped = GamepadSnapshot {
        connected: true,
        ready_weapon_pressed: true,
        r2_analog_pressure: 0.9,
        ..Default::default()
    };
    remap_gamepad_for_modern_fps_aiming(
        &mut just_equipped,
        &mut prev_r2,
        true,
        GameplayCameraMode::FirstPerson,
        true,
    );
    assert!(
        !just_equipped.action_triggered,
        "Holding R2 across unarmed->armed equip must NOT fire a spurious rising edge"
    );
    assert!(just_equipped.action_pressed);

    // 3. ControllerPreset::Type3 (`key_type3` `0x00213750`): L2/R2 also set `strafe_left`/`strafe_right`.
    //    When analog L2 drives ADS, `strafe_left`/`strafe_right` must be cleared.
    prev_r2 = false;
    let mut type3_l2 = GamepadSnapshot {
        connected: true,
        l2_analog_pressure: 0.85,
        strafe_left: true,
        strafe_right: true,
        ..Default::default()
    };
    remap_gamepad_for_modern_fps_aiming(
        &mut type3_l2,
        &mut prev_r2,
        true,
        GameplayCameraMode::FirstPerson,
        true,
    );
    assert!(type3_l2.ready_weapon_pressed);
    assert!(!type3_l2.strafe_left);
    assert!(!type3_l2.strafe_right);
}

#[test]
fn modern_fps_forward_sprint_vs_ads_and_diagonal_run() {
    let mut sim = SimulationCore::new(ScenarioKind::LetterFromSilentHeaven);
    sim.collision = CollisionWorld::create_synthetic_room(20_000.0, 20_000.0, 2400.0, 0.0, 0.0);
    let opts = ControlOptions {
        default_camera_mode: GameplayCameraMode::FirstPerson,
        enable_modern_fps_aiming: true,
        ..Default::default()
    };
    sim.apply_control_options(&opts);
    sim.modern_camera.first_person.look_yaw = 0.0;

    // 1. Pure-forward sprint (not ADS): unlocks full Run1..3 (> 2.25 m/s = 1125 units/s)
    sim.input
        .set_host_keyboard_state(0.0, 1.0, 0.0, 0.0, true, false);
    for _ in 0..30 {
        sim.tick();
    }
    assert!(
        matches!(
            sim.last_locomotion.state,
            LocomotionState::Run1 | LocomotionState::Run2 | LocomotionState::Run3
        ),
        "Pure-forward sprint in modern FPS must enter Run state, got {:?}",
        sim.last_locomotion.state
    );
    assert!(sim.last_locomotion.linear_speed > 1125.0);

    // 2. Armed ADS + forward + run: stays in Walk (Aim+Run cap <= 1125 units/s)
    sim.locomotion.reset();
    sim.input
        .set_host_keyboard_state(0.0, 1.0, 0.0, 0.0, true, true);
    for _ in 0..20 {
        sim.tick();
    }
    assert_eq!(sim.last_locomotion.state, LocomotionState::Walk);
    assert!(sim.last_locomotion.linear_speed <= 1125.5);

    // 3. Diagonal forward + run: stays yaw-locked to `look_yaw` without torso twist
    sim.locomotion.reset();
    sim.input
        .set_host_keyboard_state(0.7, 0.7, 0.0, 0.0, true, false);
    for _ in 0..10 {
        sim.tick();
        assert!(
            (sim.scenario.player_yaw - sim.modern_camera.first_person.look_yaw).abs() < 1e-5,
            "Diagonal forward+run must keep player_yaw locked to look_yaw"
        );
    }
}
