//! Deterministic unit & retail-asset integration tests for `SH2-312`:
//! - Strict 1:1 Vanilla PS2 preset invariants (`enable_modern_fps_aiming == false`,
//!   `first_person_track_event_anim_head == false`).
//! - Modern FPS gamepad remapping (`L2` -> ADS, `R2` -> Fire when armed in `FirstPerson`,
//!   without disturbing unarmed interact, Vanilla PS2, or other camera modes).
//! - Smooth 2D analog strafe in `look_yaw` basis (`PlayerUpdatePosition2D` `SLUS_202.28`
//!   `0x001153d0`) without `diag_offset` body twist or digital `PlayerSideStep` snapping.
//! - `BothArmsPitchTracker::manual_pitch_override` clamped to exact PS2
//!   `PlayerCheckBothArmsAngle` (`0x00109260`, `Chacter/m3_play.c:1618-1628`) limits
//!   (`±0.8` rad weapon 3, `±1.0` rad default).
//! - Parallax-free center-ray `.cld` convergence (`sweep_ray_against_cld`) from muzzle to
//!   crosshair hit point.
//! - Retail `.mdl`/`.anm` (`lll_jms.mdl` + `jms_stg_town_east.anm`) integration test for
//!   `SimulationCore::step_first_person_head_follow_while_locked` during `ITEM_PICKUP_CROUCH`
//!   (`0x4e21`, frames `0..=19`, pause at frame `9` per `sh2pc.exe` `0x007afc68`).

use glam::Vec3;
use sh2_assets::formats::anm::{compute_bind_locals, evaluate_pose, parse_anm};
use sh2_assets::formats::mdls::parse_mdl;
use sh2_assets::AssetPathResolver;
use sh2_core::animation::head_tracking::{
    BothArmsPitchTracker, ARM_PITCH_CLAMP_DEFAULT_RAD, ARM_PITCH_CLAMP_WEAPON3_RAD,
};
use sh2_core::animation::{JamesStageClips, PlayerEventAnimState};
use sh2_core::collision::CollisionWorld;
use sh2_core::config::{AppConfig, ControlOptions, EnhancedPreset, GameplayCameraMode};
use sh2_core::input::GamepadSnapshot;
use sh2_core::modern_camera::sim_bridge::remap_gamepad_for_modern_fps_aiming;
use sh2_core::modern_camera::FirstPersonCameraRig;
use sh2_core::scenario::ScenarioKind;
use sh2_core::SimulationCore;

#[test]
fn vanilla_ps2_preset_disables_modern_fps_toggles() {
    let default_opts = ControlOptions::default();
    assert!(!default_opts.enable_modern_fps_aiming);
    assert!(!default_opts.first_person_track_event_anim_head);

    let mut ps2_cfg = AppConfig::default();
    ps2_cfg.controls.enable_modern_fps_aiming = true;
    ps2_cfg.controls.first_person_track_event_anim_head = true;
    assert!(ps2_cfg.controls.enable_modern_fps_aiming);
    assert!(ps2_cfg.controls.first_person_track_event_anim_head);

    ps2_cfg.apply_enhanced_preset(EnhancedPreset::Ps2Authentic);
    assert!(
        !ps2_cfg.controls.enable_modern_fps_aiming,
        "Strict Vanilla PS2 preset must disable enable_modern_fps_aiming"
    );
    assert!(
        !ps2_cfg.controls.first_person_track_event_anim_head,
        "Strict Vanilla PS2 preset must disable first_person_track_event_anim_head"
    );

    let mut sh2ee_cfg = AppConfig::default();
    sh2ee_cfg.apply_enhanced_preset(EnhancedPreset::Sh2ee);
    assert!(!sh2ee_cfg.controls.enable_modern_fps_aiming);
    assert!(!sh2ee_cfg.controls.first_person_track_event_anim_head);
}

#[test]
fn modern_fps_gamepad_l2_ads_r2_fire_and_unarmed_safety() {
    let mut prev_r2 = false;

    // 1. Armed + FirstPerson + enabled: L2 -> ADS, R2 -> Fire (rising edge on first press only)
    let mut snap = GamepadSnapshot {
        connected: true,
        search_view_pressed: true,
        l2_analog_pressure: 0.9,
        ready_weapon_pressed: true,
        r2_analog_pressure: 0.95,
        raw_ps2_bit_triggered: 0x80000,
        ..Default::default()
    };
    remap_gamepad_for_modern_fps_aiming(
        &mut snap,
        &mut prev_r2,
        true,
        GameplayCameraMode::FirstPerson,
        true,
    );
    assert!(snap.ready_weapon_pressed, "L2 must drive ADS in modern FPS");
    assert!(
        !snap.search_view_pressed,
        "L2 ADS must suppress PS2 search view"
    );
    assert!(snap.action_pressed, "R2 must drive Fire held");
    assert!(snap.action_triggered, "R2 rising edge must trigger Fire");

    // Second frame holding R2 without L2: ADS drops, Fire held stays true, rising edge clears.
    let mut snap_hold = GamepadSnapshot {
        connected: true,
        ready_weapon_pressed: true,
        r2_analog_pressure: 0.95,
        ..Default::default()
    };
    remap_gamepad_for_modern_fps_aiming(
        &mut snap_hold,
        &mut prev_r2,
        true,
        GameplayCameraMode::FirstPerson,
        true,
    );
    assert!(
        !snap_hold.ready_weapon_pressed,
        "Releasing L2 must drop ADS even if R2 held"
    );
    assert!(snap_hold.action_pressed, "Holding R2 keeps action_pressed");
    assert!(
        !snap_hold.action_triggered,
        "Holding R2 must not re-fire rising edge"
    );

    // 2. Unarmed in FirstPerson: must NOT remap (interact/search view intact)
    prev_r2 = false;
    let mut unarmed = GamepadSnapshot {
        connected: true,
        search_view_pressed: true,
        ready_weapon_pressed: true,
        raw_ps2_bit_triggered: 0x80000,
        ..Default::default()
    };
    remap_gamepad_for_modern_fps_aiming(
        &mut unarmed,
        &mut prev_r2,
        true,
        GameplayCameraMode::FirstPerson,
        false,
    );
    assert!(unarmed.search_view_pressed);
    assert!(!unarmed.action_pressed);
    assert!(!unarmed.action_triggered);

    // 3. Disabled (Vanilla PS2) or OverTheShoulder / ClassicPs2Rail: untouched
    for (enabled, mode) in [
        (false, GameplayCameraMode::FirstPerson),
        (true, GameplayCameraMode::OverTheShoulder),
        (true, GameplayCameraMode::ClassicPs2Rail),
    ] {
        prev_r2 = false;
        let mut s = GamepadSnapshot {
            connected: true,
            search_view_pressed: true,
            ready_weapon_pressed: true,
            raw_ps2_bit_triggered: 0x80000,
            ..Default::default()
        };
        remap_gamepad_for_modern_fps_aiming(&mut s, &mut prev_r2, enabled, mode, true);
        assert!(s.search_view_pressed, "mode={mode:?} enabled={enabled}");
        assert!(s.ready_weapon_pressed, "mode={mode:?} enabled={enabled}");
        assert!(!s.action_pressed, "mode={mode:?} enabled={enabled}");
    }
}

#[test]
fn modern_fps_smooth_look_yaw_strafe_without_diag_offset_twist() {
    let mut sim = SimulationCore::new(ScenarioKind::LetterFromSilentHeaven);
    sim.collision = CollisionWorld::create_synthetic_room(12_000.0, 12_000.0, 2400.0, 0.0, 0.0);
    sim.scenario.player_position = Vec3::ZERO;
    sim.scenario.player_yaw = 0.0;

    let opts = ControlOptions {
        default_camera_mode: GameplayCameraMode::FirstPerson,
        enable_modern_fps_aiming: true,
        ..Default::default()
    };
    sim.apply_control_options(&opts);
    sim.modern_camera.first_person.look_yaw = 0.0;

    // 1. Diagonal stick (+0.7 right, +0.7 forward): moves smoothly diagonally along +X/+Z
    //    while `player_yaw` remains strictly locked to `look_yaw` (ZERO `diag_offset` twist).
    let start_pos = sim.scenario.player_position;
    sim.input
        .set_host_keyboard_state(0.7, 0.7, 0.0, 0.0, false, false);
    for _ in 0..10 {
        sim.tick();
        assert!(
            (sim.scenario.player_yaw - sim.modern_camera.first_person.look_yaw).abs() < 1e-5,
            "player_yaw must stay locked to look_yaw without diag_offset twist"
        );
    }
    let diag_delta = sim.scenario.player_position - start_pos;
    assert!(
        diag_delta.x > 10.0 && diag_delta.z > 10.0,
        "Expected smooth diagonal displacement (+X, +Z), got {diag_delta:?}"
    );

    // 2. Pure lateral stick (+0.6 right, 0.0 forward): smooth analog strafe along +X, yaw locked.
    let lat_start = sim.scenario.player_position;
    sim.input
        .set_host_keyboard_state(0.6, 0.0, 0.0, 0.0, false, false);
    for _ in 0..10 {
        sim.tick();
        assert!(
            (sim.scenario.player_yaw - sim.modern_camera.first_person.look_yaw).abs() < 1e-5,
            "player_yaw must remain locked during lateral strafe"
        );
    }
    let lat_delta = sim.scenario.player_position - lat_start;
    assert!(
        lat_delta.x > 10.0 && lat_delta.z.abs() < 1e-2,
        "Expected pure +X lateral strafe in look_yaw=0 basis, got {lat_delta:?}"
    );
}

#[test]
fn both_arms_pitch_manual_override_clamps_to_ps2_limits() {
    let feet = Vec3::ZERO;

    // Weapon 3 (Shotgun/Rifle `DAT_003c8408 == 3`, `PlayerCheckBothArmsAngle` `0x00109260`): ±0.8 rad
    let mut w3 = BothArmsPitchTracker {
        manual_pitch_override: Some(1.30), // -look_pitch at upper FPS look bound
        ..Default::default()
    };
    w3.step(feet, None, 3, true, 1.0);
    assert!(
        (w3.pitch_rad - ARM_PITCH_CLAMP_WEAPON3_RAD).abs() < 1e-5,
        "Weapon 3 manual override must clamp to +0.8 rad, got {}",
        w3.pitch_rad
    );
    w3.manual_pitch_override = Some(-1.30);
    w3.step(feet, None, 3, true, 1.0);
    assert!(
        (w3.pitch_rad - (-ARM_PITCH_CLAMP_WEAPON3_RAD)).abs() < 1e-5,
        "Weapon 3 manual override must clamp to -0.8 rad, got {}",
        w3.pitch_rad
    );

    // Weapon 2 (Handgun `DAT_003c8408 == 2`): ±1.0 rad + elevation tier updates
    let mut w2 = BothArmsPitchTracker {
        manual_pitch_override: Some(1.30),
        ..Default::default()
    };
    w2.step(feet, None, 2, true, 1.0);
    assert!(
        (w2.pitch_rad - ARM_PITCH_CLAMP_DEFAULT_RAD).abs() < 1e-5,
        "Weapon 2 manual override must clamp to +1.0 rad, got {}",
        w2.pitch_rad
    );
    assert_eq!(w2.elevation_tier, 2);

    w2.manual_pitch_override = Some(-1.30);
    w2.step(feet, None, 2, true, 1.0);
    assert!(
        (w2.pitch_rad - (-ARM_PITCH_CLAMP_DEFAULT_RAD)).abs() < 1e-5,
        "Weapon 2 manual override must clamp to -1.0 rad, got {}",
        w2.pitch_rad
    );
    assert_eq!(w2.elevation_tier, 0);

    // When not aiming/attacking, returns to 0.0 even if override is set
    w2.step(feet, None, 2, false, 1.0);
    assert!(
        w2.pitch_rad.abs() < 1e-5,
        "Must return to 0.0 when not aiming/attacking, got {}",
        w2.pitch_rad
    );
}

#[test]
fn modern_fps_center_ray_cld_convergence_eliminates_parallax() {
    let mut sim = SimulationCore::new(ScenarioKind::LetterFromSilentHeaven);
    // Synthetic room centered at origin, width=8000, depth=4000 -> front wall at z = +2000.0
    sim.collision = CollisionWorld::create_synthetic_room(8000.0, 4000.0, 2400.0, 0.0, 0.0);
    sim.scenario.player_position = Vec3::ZERO;
    sim.scenario.player_yaw = 0.0;

    let opts = ControlOptions {
        default_camera_mode: GameplayCameraMode::FirstPerson,
        enable_modern_fps_aiming: true,
        ..Default::default()
    };
    sim.apply_control_options(&opts);
    sim.modern_camera.first_person.look_yaw = 0.0;
    sim.modern_camera.first_person.look_pitch = 0.0;

    // Step enough ticks for transition crossfade to settle
    for _ in 0..25 {
        sim.tick();
    }

    let eye = sim.modern_camera.curr_frame.snapshot.eye;
    let conv_pt = sim
        .modern_camera
        .curr_frame
        .aim_convergence_point
        .expect("Modern FPS must populate .cld aim_convergence_point");
    assert!(
        (conv_pt.z - 2000.0).abs() < 15.0,
        "Center ray should hit front .cld wall at z=2000, got {conv_pt:?}"
    );
    assert!(
        (conv_pt.y - eye.y).abs() < 15.0,
        "Level center ray should hit wall at eye.y={}, got {}",
        eye.y,
        conv_pt.y
    );

    // Lower muzzle (250 SH2 units = 50 cm below eye in +Y-down world space) must converge upward
    // onto the exact crosshair wall hit point
    let muzzle_pos = Vec3::new(40.0, eye.y + 250.0, 200.0);
    let converged_dir = sim
        .converged_fps_aim_dir(muzzle_pos)
        .expect("converged_fps_aim_dir must return Some in modern FPS");
    let t = (conv_pt.z - muzzle_pos.z) / converged_dir.z;
    let impact = muzzle_pos + converged_dir * t;
    assert!(
        (impact - conv_pt).length() < 1.0,
        "Muzzle ray must converge to crosshair .cld hit point: impact={impact:?}, conv_pt={conv_pt:?}"
    );
    assert!(
        converged_dir.y < -0.1,
        "Muzzle below eye must pitch upward (-Y) toward eye-level wall hit, got {converged_dir:?}"
    );

    // Near-wall guard: if hit point is behind muzzle along forward, fall back to forward
    let behind_muzzle = Vec3::new(0.0, eye.y, 50.0);
    let fallback =
        FirstPersonCameraRig::converged_muzzle_direction(muzzle_pos, behind_muzzle, Vec3::Z);
    assert!((fallback - Vec3::Z).length() < 1e-5);
}

#[test]
fn retail_mdl_anm_fps_item_pickup_crouch_head_follow_while_locked() {
    let resolver = AssetPathResolver::resolve();
    let jms_mdl_path = resolver.game_root.join("data/chr/jms/lll_jms.mdl");
    let stage_anm_path = resolver
        .game_root
        .join(JamesStageClips::STAGE_COMMON_ANM_REL_PATH);
    if !jms_mdl_path.exists() || !stage_anm_path.exists() {
        return;
    }

    let mdl = parse_mdl(&std::fs::read(&jms_mdl_path).expect("read lll_jms.mdl"))
        .expect("parse lll_jms.mdl");
    let anm = parse_anm(
        &std::fs::read(&stage_anm_path).expect("read jms_stg_town_east.anm"),
        mdl.bone_count,
        &mdl.parents,
    )
    .expect("parse jms_stg_town_east.anm");
    let bind_locals = compute_bind_locals(&mdl.parents, &mdl.initial_matrices);
    assert!(anm.frames.len() >= 20);

    let mut sim = SimulationCore::new(ScenarioKind::LetterFromSilentHeaven);
    sim.collision = CollisionWorld::create_synthetic_room(8000.0, 8000.0, 2400.0, 0.0, 0.0);
    sim.scenario.player_position = Vec3::ZERO;
    sim.scenario.player_yaw = 0.0;

    // First verify strict Vanilla PS2 behavior: disabled -> returns false & does not move eye
    let mut opts = ControlOptions {
        default_camera_mode: GameplayCameraMode::FirstPerson,
        first_person_track_event_anim_head: false,
        ..Default::default()
    };
    sim.apply_control_options(&opts);
    for _ in 0..25 {
        sim.tick();
    }
    sim.start_event_anim(JamesStageClips::ITEM_PICKUP_CROUCH_ANIM_ID);
    assert!(matches!(
        sim.event_anim,
        PlayerEventAnimState::Playing {
            anim_id: 0x4e21,
            ..
        }
    ));
    let pose_f9 = evaluate_pose(&mdl.parents, &bind_locals, &anm.frames[9]);
    sim.set_player_skeleton_pose(Some(&pose_f9));
    let eye_before_disabled = sim.active_camera_eye(1.0);
    assert!(
        !sim.step_first_person_head_follow_while_locked(1.0 / 60.0),
        "Must be a no-op when first_person_track_event_anim_head is false"
    );
    assert_eq!(sim.active_camera_eye(1.0), eye_before_disabled);

    // Enable first_person_track_event_anim_head and step real ITEM_PICKUP_CROUCH frames 0..=19
    // while locked (pause at retail PC frame 9 per sh2pc.exe 0x007afc68, then rise to frame 19).
    opts.first_person_track_event_anim_head = true;
    sim.apply_control_options(&opts);

    let pose_f0 = evaluate_pose(&mdl.parents, &bind_locals, &anm.frames[0]);
    sim.set_player_skeleton_pose(Some(&pose_f0));
    for _ in 0..20 {
        assert!(sim.step_first_person_head_follow_while_locked(1.0 / 60.0));
    }
    let eye_standing = sim.active_camera_eye(1.0);

    // Descend frames 0..=9 (4 ticks per 15 fps animation frame @ 60 Hz)
    let crouch_end = JamesStageClips::ITEM_PICKUP_CROUCH_SUCCESS_FRAME_PC as usize;
    for frame in &anm.frames[..=crouch_end] {
        let pose = evaluate_pose(&mdl.parents, &bind_locals, frame);
        sim.set_player_skeleton_pose(Some(&pose));
        for _ in 0..4 {
            assert!(sim.step_first_person_head_follow_while_locked(1.0 / 60.0));
        }
    }
    let eye_crouched = sim.active_camera_eye(1.0);
    let drop_mm = eye_crouched.y - eye_standing.y; // +Y is down in SH2 world coordinates
    assert!(
        drop_mm > 200.0,
        "FPS camera must descend significantly (+Y down) at crouch frame 9: standing={eye_standing:?}, crouched={eye_crouched:?}, drop_mm={drop_mm}"
    );

    // Rise frames 10..=19 back to standing
    for frame in &anm.frames[(crouch_end + 1)..=19] {
        let pose = evaluate_pose(&mdl.parents, &bind_locals, frame);
        sim.set_player_skeleton_pose(Some(&pose));
        for _ in 0..4 {
            assert!(sim.step_first_person_head_follow_while_locked(1.0 / 60.0));
        }
    }
    // Let smoothing settle a few ticks on frame 19
    for _ in 0..10 {
        assert!(sim.step_first_person_head_follow_while_locked(1.0 / 60.0));
    }
    let eye_returned = sim.active_camera_eye(1.0);
    assert!(
        (eye_returned.y - eye_standing.y).abs() < 60.0,
        "FPS camera must return near standing height by frame 19: standing={eye_standing:?}, returned={eye_returned:?}"
    );
}
