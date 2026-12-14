//! SH2-309 Playtest regression tests:
//! 1. Dialogue dismissal preserves `.cam` rail framing & camera mode (`EventExecMessage` `0x001a9cc0`,
//!    `EventExecItem` `0x001aa260`), and `apply_control_options` preserves a live `R3` camera mode
//!    when `default_camera_mode` did not change.
//! 2. `StageEventPriorityContext` (`vcRetPrioStgEvnt` `0x00294ab0` / `vcRetPrioApEvnt` `0x00294be0`
//!    / `sh2pc.exe` `FUN_005227c0` `0x005227c0`) suppresses `ap30.cam` Record `[4]` (`RoadType::Effect`,
//!    priority `5 -> 0`) once Room 205 (`0x17`) flashlight flag `62` (`game_flag[1] >> 30`) is set,
//!    unblocking `R3` mode cycling.
//! 3. `Ps2CameraController::last_tick_warp_cut` (`vcSetCurNearRoadInVC_WORK` `0x00197af0`) drives
//!    `active_event_road_handoff()` so actual warp-in transitions cut cleanly (`prev_frame == curr_frame`)
//!    while subsequent moving frames inside `ap30.cam` Record `[4]` preserve `prev_frame != curr_frame`
//!    for smooth 120–240 Hz sub-frame interpolation.

use std::path::PathBuf;

use glam::Vec3;
use sh2_assets::formats::cam::parse_cam;
use sh2_core::campaign::{CampaignOrchestrator, CampaignPhase, CampaignTickInput};
use sh2_core::config::{
    ActionDifficulty, ControlOptions, OtsShoulderSide, OutdoorStreamingMode, RiddleDifficulty,
};
use sh2_core::event_camera::ScriptCameraMode;
use sh2_core::modern_camera::{ExternalCameraHandoff, GameplayCameraMode};
use sh2_core::scenario::ScenarioKind;
use sh2_core::SimulationCore;

const DT_60HZ: f32 = 1.0 / 60.0;

fn retail_bg_path(rel: &str) -> PathBuf {
    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    manifest_dir
        .join("../../Silent-Hill-2-Restless-Dreams_Win_EN_Full-Rip/Silent Hill 2/data/bg")
        .join(rel)
}

#[test]
fn sh2_309_apply_control_options_preserves_live_r3_mode_unless_default_changes() {
    let mut sim = SimulationCore::new(ScenarioKind::LetterFromSilentHeaven);
    let mut opts = ControlOptions::default();
    assert_eq!(opts.default_camera_mode, GameplayCameraMode::ClassicPs2Rail);

    // Initial startup sync applies the configured default mode (`ClassicPs2Rail`).
    sim.apply_control_options(&opts);
    assert_eq!(sim.active_camera_mode(), GameplayCameraMode::ClassicPs2Rail);

    // Live R3 toggles to `OverTheShoulder`, then `FirstPerson`.
    sim.input.press_camera_mode_cycle();
    sim.tick();
    assert_eq!(
        sim.active_camera_mode(),
        GameplayCameraMode::OverTheShoulder
    );
    sim.input.press_camera_mode_cycle();
    sim.tick();
    assert_eq!(sim.active_camera_mode(), GameplayCameraMode::FirstPerson);

    // Applying unrelated options (shoulder, FOV, tank controls) while `default_camera_mode`
    // is unchanged must NOT reset `active_mode` back to `ClassicPs2Rail`.
    opts.ots_shoulder = OtsShoulderSide::Left;
    opts.first_person_fov_deg = 85;
    opts.tank_controls = false;
    sim.apply_control_options(&opts);
    assert_eq!(
        sim.active_camera_mode(),
        GameplayCameraMode::FirstPerson,
        "unrelated ControlOptions commits must preserve live R3 camera mode"
    );
    assert_eq!(sim.modern_camera.ots.shoulder_side, OtsShoulderSide::Left);
    assert!((sim.modern_camera.first_person.config.fov_y_degrees - 85.0).abs() < 1e-3);

    // Explicitly changing `default_camera_mode` in Options MUST update `active_mode`.
    opts.default_camera_mode = GameplayCameraMode::OverTheShoulder;
    sim.apply_control_options(&opts);
    assert_eq!(
        sim.active_camera_mode(),
        GameplayCameraMode::OverTheShoulder,
        "explicit default_camera_mode change must switch active_mode"
    );
}

#[test]
fn sh2_309_ap50_dialogue_dismissal_preserves_cam_rail_and_camera_mode() {
    let ap50_path = retail_bg_path("ap/ap50.cam");
    if !ap50_path.exists() {
        return;
    }
    let ap50_bytes = std::fs::read(&ap50_path).expect("read ap50.cam");
    let ap50_cam = parse_cam(&ap50_bytes).expect("parse ap50.cam");

    // Exact playtest coordinates from 2026-12-09 note #14 (`ap50`, Rail `#1`).
    let ap50_pos = Vec3::new(-80_672.0, -5.0, 20_146.0);
    let ap50_yaw = -81.0_f32.to_radians();

    for mode in [
        GameplayCameraMode::ClassicPs2Rail,
        GameplayCameraMode::OverTheShoulder,
        GameplayCameraMode::FirstPerson,
    ] {
        let mut sim = SimulationCore::new(ScenarioKind::LetterFromSilentHeaven);
        sim.camera.set_cam_file(Some(ap50_cam.clone()));
        sim.camera.set_stage_glb_crd(9);
        sim.camera.active_room_id = Some("ap50".to_string());
        sim.scenario.current_stage = 7;
        sim.scenario.current_room = "ap50".to_string();
        sim.snap_player_transform(ap50_pos, ap50_yaw);
        sim.reset_cameras_to_player(ap50_pos, ap50_yaw);
        sim.set_camera_mode(mode);
        for _ in 0..30 {
            sim.tick();
        }

        let road_before = sim.camera.active_road_index;
        let eye_before = sim.camera.curr_snapshot.eye;
        assert!(
            road_before.is_some(),
            "ap50 should select an active .cam rail before interaction"
        );

        let mut orch = CampaignOrchestrator::new_game(
            ScenarioKind::LetterFromSilentHeaven,
            ActionDifficulty::Normal,
            RiddleDifficulty::Normal,
            OutdoorStreamingMode::ClassicPs2LoadBg2x2,
            false,
        );
        orch.phase = CampaignPhase::ActiveGameplay;
        orch.player_locked = false;

        // Simulate `EventExecMessage` (`0x001a9cc0`) holding the camera during a `.mes` prompt,
        // then releasing on `fontClear()` while `EventEngine` is Idle and unlocked.
        orch.event_camera
            .script_camera
            .begin_mes_dialogue_camera(10, &mut sim.camera, None);
        assert!(matches!(
            orch.event_camera.script_camera.mode,
            ScriptCameraMode::DialogueHold { message_id: 10, .. }
        ));

        let eff = orch.step(&mut sim, &CampaignTickInput::default(), DT_60HZ);
        assert!(eff.allow_gameplay_sim);
        assert!(
            !orch.event_camera.script_camera.is_overriding(),
            "DialogueHold must release back to AutoGameplay"
        );
        assert_eq!(
            sim.camera.active_road_index, road_before,
            "mode {mode:?}: dismissing dialogue must not reset active_road_index"
        );
        assert!(
            sim.camera.curr_snapshot.eye.distance(eye_before) < 1.0,
            "mode {mode:?}: dismissing dialogue must not snap Ps2CameraController away from held rail"
        );
        assert_eq!(
            sim.active_camera_mode(),
            mode,
            "dismissing dialogue must preserve active camera mode"
        );
    }
}

#[test]
fn sh2_309_ap30_flag_62_drops_effect_rail_4_and_unblocks_r3_cycling() {
    let ap30_path = retail_bg_path("ap/ap30.cam");
    if !ap30_path.exists() {
        return;
    }
    let ap30_bytes = std::fs::read(&ap30_path).expect("read ap30.cam");
    let ap30_cam = parse_cam(&ap30_bytes).expect("parse ap30.cam");

    // Exact playtest coordinates from 2026-12-09 note #10 (`ap30` Room 205 `0x17`, Rail `#4`).
    let ap30_pos = Vec3::new(-20_493.0, 0.0, 21_464.0);
    let ap30_yaw = -162.0_f32.to_radians();

    let mut sim = SimulationCore::new(ScenarioKind::LetterFromSilentHeaven);
    sim.camera.set_cam_file(Some(ap30_cam));
    sim.camera.set_stage_glb_crd(9);
    sim.camera.active_room_id = Some("ap30".to_string());
    sim.scenario.current_stage = 7;
    sim.scenario.current_room = "ap30".to_string();
    sim.snap_player_transform(ap30_pos, ap30_yaw);
    sim.reset_cameras_to_player(ap30_pos, ap30_yaw);

    // 1. Before Room 205 flashlight pickup (flag 62 = `game_flag[1] >> 30` clear):
    //    `vcRetPrioApEvnt` (`0x00294be0`) returns `0`, so `ap30.cam` Record `[4]` (`RoadType::Effect`,
    //    priority `5`) wins and engages `ScriptedEventLocked`.
    assert!(!sim.scenario.flags.get(62));
    sim.tick();
    assert_eq!(
        sim.camera.active_road_index,
        Some(4),
        "before flag 62, ap30.cam Record [4] (Effect, prio 5) must be active"
    );
    assert!(sim.camera.active_event_road_handoff().is_some());
    assert!(matches!(
        sim.modern_camera.handoff,
        ExternalCameraHandoff::ScriptedEventLocked { .. }
    ));

    // 2. Pick up Room 205 flashlight -> sets flag 62 (`game_flag[1] >> 30`).
    //    `vcRetPrioApEvnt` (`0x00294be0` / `sh2pc.exe` `0x005227c0` `case 0x17`) returns `1`,
    //    dropping `RoadType::Effect` (`#4`) and `RoadType::Event` (`#5`) to priority `0`.
    sim.scenario.flags.set(62, true);
    sim.tick();
    assert_ne!(
        sim.camera.active_road_index,
        Some(4),
        "after flag 62 is set, ap30.cam Record [4] must drop from priority 5 to 0"
    );
    assert_ne!(
        sim.camera.active_road_index,
        Some(5),
        "after flag 62 is set, ap30.cam Record [5] must drop from priority 6 to 0"
    );
    assert!(
        sim.camera.active_event_road_handoff().is_none(),
        "active_event_road_handoff must return None once Record [4] is suppressed"
    );
    assert!(
        !matches!(
            sim.modern_camera.handoff,
            ExternalCameraHandoff::ScriptedEventLocked { .. }
        ),
        "ModernCameraRig must release ScriptedEventLocked after flag 62"
    );

    // 3. R3 cycling must now switch freely: ClassicPs2Rail -> OverTheShoulder -> FirstPerson -> ClassicPs2Rail.
    sim.input.press_camera_mode_cycle();
    sim.tick();
    assert_eq!(
        sim.active_camera_mode(),
        GameplayCameraMode::OverTheShoulder,
        "R3 must cycle ClassicPs2Rail -> OverTheShoulder in ap30 after flag 62"
    );

    sim.input.press_camera_mode_cycle();
    sim.tick();
    assert_eq!(
        sim.active_camera_mode(),
        GameplayCameraMode::FirstPerson,
        "R3 must cycle OverTheShoulder -> FirstPerson in ap30 after flag 62"
    );

    sim.input.press_camera_mode_cycle();
    sim.tick();
    assert_eq!(
        sim.active_camera_mode(),
        GameplayCameraMode::ClassicPs2Rail,
        "R3 must cycle FirstPerson -> ClassicPs2Rail in ap30 after flag 62"
    );
}

#[test]
fn sh2_309_ap30_effect_rail_4_cuts_on_warp_in_and_interpolates_smoothly_on_non_cut_frames() {
    let ap30_path = retail_bg_path("ap/ap30.cam");
    if !ap30_path.exists() {
        return;
    }
    let ap30_bytes = std::fs::read(&ap30_path).expect("read ap30.cam");
    let ap30_cam = parse_cam(&ap30_bytes).expect("parse ap30.cam");

    // Start outside Record [4]'s `lim_sw` on normal `Road` Record [1], then step into Record [4].
    let normal_center = ap30_cam.records[1].lim_sw.center();
    let normal_pos = Vec3::new(normal_center[0], 0.0, normal_center[2]);
    let effect_entry_pos = Vec3::new(-20_493.0, 0.0, 21_464.0);

    let mut sim = SimulationCore::new(ScenarioKind::LetterFromSilentHeaven);
    sim.camera.set_cam_file(Some(ap30_cam));
    sim.camera.set_stage_glb_crd(9);
    sim.camera.active_room_id = Some("ap30".to_string());
    sim.scenario.current_stage = 7;
    sim.scenario.current_room = "ap30".to_string();
    sim.snap_player_transform(normal_pos, 0.0);
    sim.reset_cameras_to_player(normal_pos, 0.0);
    for _ in 0..5 {
        sim.tick();
    }
    assert_ne!(sim.camera.active_road_index, Some(4));

    // 1. Entry tick into `ap30.cam` Record [4] (`VC_RD_WARP_IN_F` set): actual warp cut occurs.
    sim.snap_player_transform(effect_entry_pos, -1.5);
    sim.tick();
    assert_eq!(sim.camera.active_road_index, Some(4));
    assert!(
        sim.camera.last_tick_warp_cut,
        "entering ap30.cam Record [4] (VC_RD_WARP_IN_F) must record last_tick_warp_cut = true"
    );
    assert_eq!(
        sim.camera.active_event_road_handoff(),
        Some(true),
        "entry warp tick must report Some(true)"
    );
    assert_eq!(
        sim.modern_camera.prev_frame.snapshot, sim.modern_camera.curr_frame.snapshot,
        "warp-in entry tick must snap prev_frame = curr_frame to prevent cut smear"
    );

    // 2. Subsequent movement ticks staying inside Record [4]: NO road switch -> NO warp cut!
    //    `prev_frame` must remain distinct from `curr_frame` so 120–240 Hz interpolation is smooth.
    let mut saw_interpolated_motion = false;
    for step in 1..=20 {
        let moved_pos = effect_entry_pos + Vec3::new(step as f32 * 50.0, 0.0, 0.0);
        sim.scenario.player_position = moved_pos;
        sim.tick();
        assert_eq!(sim.camera.active_road_index, Some(4));
        assert!(
            !sim.camera.last_tick_warp_cut,
            "tick {step}: staying on Record [4] must set last_tick_warp_cut = false"
        );
        assert_eq!(
            sim.camera.active_event_road_handoff(),
            Some(false),
            "tick {step}: non-cut frame inside Record [4] must report Some(false)"
        );

        let prev = sim.modern_camera.prev_frame.snapshot;
        let curr = sim.modern_camera.curr_frame.snapshot;
        let moved_dist = prev.eye.distance(curr.eye) + prev.target.distance(curr.target);
        if moved_dist > 0.01 {
            saw_interpolated_motion = true;
            let mid = sim.active_camera_snapshot(0.5);
            let expected_eye = prev.eye.lerp(curr.eye, 0.5);
            let expected_target = prev.target.lerp(curr.target, 0.5);
            assert!(
                mid.eye.distance(expected_eye) < 1e-3
                    && mid.target.distance(expected_target) < 1e-3,
                "tick {step}: active_camera_snapshot(0.5) must smoothly interpolate between prev_frame and curr_frame"
            );
        }
    }
    assert!(
        saw_interpolated_motion,
        "moving across ap30.cam Record [4] must produce smooth sub-frame camera interpolation"
    );
}
