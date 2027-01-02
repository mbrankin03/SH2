//! Deterministic unit & parity tests for `SH2-521`:
//! - Unified `DAT_01f7a958 == 0` overlay menu gate (`sh2pc.exe` `FUN_00401d10` / `FUN_0048e800`).
//! - `EvProgControlCube` (`0x00581c50`): closeup camera (`0x008d1510`/`0x008d1520`, `roll=0.2`,
//!   `fov=400.0`), James pose teleport `(20270.0, y, -22600.0)` yaw `-PI`, and pose/camera restore.
//! - `EvProgOrgel` (`0x0057c2a0`) & `Hangman` (`0x0057f560`/`0x0057f780`): exact retail step-0
//!   messages (`msg 6`, `msg 8`, `msg 13`) and clean `PROG_KEY_B` exit.

use crate::campaign::{CampaignOrchestrator, CampaignPhase, CampaignTickInput, OverlayMenuKind};
use crate::config::OutdoorStreamingMode;
use crate::config::RiddleDifficulty;
use crate::cutaway::CutawayOverlayEngine;
use crate::event_camera::ScriptedCameraShot;
use crate::events::stage_programs::puzzles_act2::hotel::{
    HOTEL_MUSIC_BOX_EMPTY_SEAT_MSG_ID, HOTEL_MUSIC_BOX_PLAY_PROMPT_MSG_ID,
    HOTEL_MUSIC_BOX_WRONG_MELODY_MSG_ID,
};
use crate::events::stage_programs::puzzles_act2::labyrinth::{
    labyrinth_cube_closeup_camera_data, HANGMAN_CORPSE_INTRO_MSG_ID, HANGMAN_NOOSE_PROMPT_MSG_ID,
    LABYRINTH_CUBE_CAM_FOV_SCR_Z, LABYRINTH_CUBE_CAM_POS_MM, LABYRINTH_CUBE_CAM_ROLL_RAD,
    LABYRINTH_CUBE_CAM_WATCH_MM, LABYRINTH_CUBE_JAMES_POS_XZ_MM, LABYRINTH_CUBE_JAMES_YAW_RAD,
};
use crate::events::stage_programs::PickupAnimContext;
use crate::events::{
    CameraOverrideCommand, EventFlags, PuzzleState, StageProgramRunner, PROG_KEY_A, PROG_KEY_B,
    PROG_KEY_LEFT, PROG_KEY_RIGHT,
};
use crate::inventory::InventoryManager;
use crate::scenario::ScenarioKind;
use crate::simulation::SimulationCore;

#[test]
fn sh2_521_labyrinth_cube_emits_retail_closeup_camera_and_restores_james_pose() {
    let mut runner = StageProgramRunner::new();
    let mut flags = EventFlags::new();
    let mut puzzle = PuzzleState::new();
    let mut inv = InventoryManager::new();
    let mut overlay = CutawayOverlayEngine::new();

    let saved_pos = [20_000.0, 0.0, -23_565.0];
    let saved_yaw = std::f32::consts::PI;
    runner.set_pickup_anim_context(PickupAnimContext {
        player_y: saved_pos[1],
        player_pos: saved_pos,
        player_yaw: saved_yaw,
        anim_success_frame: true,
        anim_ended: true,
        live_sim: true,
    });
    runner.start(34, 3, 0);

    // Step 0: enters closeup camera + teleports James to (20270.0, y, -22600.0) yaw -PI.
    assert!(runner.tick(
        0,
        0,
        1.0 / 60.0,
        &mut flags,
        &mut puzzle,
        &mut inv,
        &mut overlay,
        RiddleDifficulty::Normal,
    ));
    assert!(runner.is_player_locked());
    let cam = runner
        .take_camera_override()
        .expect("step 0 must emit closeup CameraOverrideCommand::Lock");
    match cam {
        CameraOverrideCommand::Lock(data) => {
            assert_eq!(
                [data.cam_pos[0], data.cam_pos[1], data.cam_pos[2]],
                LABYRINTH_CUBE_CAM_POS_MM
            );
            assert_eq!(
                [data.cam_watch[0], data.cam_watch[1], data.cam_watch[2]],
                LABYRINTH_CUBE_CAM_WATCH_MM
            );
            assert_eq!(data.roll, LABYRINTH_CUBE_CAM_ROLL_RAD);
            assert_eq!(data.fov, LABYRINTH_CUBE_CAM_FOV_SCR_Z);
            // Verify `from_event_cam_set_data` preserves `scr_z = 400.0` verbatim (not degrees).
            let shot = ScriptedCameraShot::from_event_cam_set_data(&data);
            assert_eq!(shot.projection_scr_z, Some(400.0));
        }
        other => panic!("expected CameraOverrideCommand::Lock, got {other:?}"),
    }
    let tp = runner
        .take_player_teleport()
        .expect("step 0 must teleport James to retail cube closeup pose");
    assert_eq!(
        tp.0,
        [
            LABYRINTH_CUBE_JAMES_POS_XZ_MM[0],
            saved_pos[1],
            LABYRINTH_CUBE_JAMES_POS_XZ_MM[1]
        ]
    );
    assert_eq!(tp.1, LABYRINTH_CUBE_JAMES_YAW_RAD);

    // Step 1 exit via PROG_KEY_B: releases camera and restores James's saved pose.
    assert!(!runner.tick(
        PROG_KEY_B,
        PROG_KEY_B,
        1.0 / 60.0,
        &mut flags,
        &mut puzzle,
        &mut inv,
        &mut overlay,
        RiddleDifficulty::Normal,
    ));
    assert_eq!(
        runner.take_camera_override(),
        Some(CameraOverrideCommand::Release)
    );
    assert_eq!(runner.take_player_teleport(), Some((saved_pos, saved_yaw)));
    assert!(!runner.is_player_locked());
    assert_eq!(labyrinth_cube_closeup_camera_data().fov, 400.0);
}

#[test]
fn sh2_521_hotel_music_box_and_hangman_emit_retail_step0_messages_and_exit() {
    let mut flags = EventFlags::new();
    let mut puzzle = PuzzleState::new();
    let mut inv = InventoryManager::new();
    let mut overlay = CutawayOverlayEngine::new();

    // 1. Stage 40 #5 Hotel Music Box (`EvProgOrgel` `0x0057c2a0`): step 0 -> msg 6.
    let mut runner = StageProgramRunner::new();
    runner.start(40, 5, 0);
    assert!(runner.tick(
        0,
        0,
        1.0 / 60.0,
        &mut flags,
        &mut puzzle,
        &mut inv,
        &mut overlay,
        RiddleDifficulty::Normal,
    ));
    assert_eq!(
        runner.active_message_id(),
        Some(HOTEL_MUSIC_BOX_EMPTY_SEAT_MSG_ID)
    );
    // Left wraps cursor 0 -> 3 (Play switch) -> msg 4 ("Play the music box?").
    assert!(runner.tick(
        PROG_KEY_LEFT,
        PROG_KEY_LEFT,
        1.0 / 60.0,
        &mut flags,
        &mut puzzle,
        &mut inv,
        &mut overlay,
        RiddleDifficulty::Normal,
    ));
    assert_eq!(
        runner.active_message_id(),
        Some(HOTEL_MUSIC_BOX_PLAY_PROMPT_MSG_ID)
    );
    // Pressing A on Play switch with no boxes placed -> msg 5 ("This doesn't sound quite right...").
    assert!(runner.tick(
        PROG_KEY_A,
        PROG_KEY_A,
        1.0 / 60.0,
        &mut flags,
        &mut puzzle,
        &mut inv,
        &mut overlay,
        RiddleDifficulty::Normal,
    ));
    assert_eq!(
        runner.active_message_id(),
        Some(HOTEL_MUSIC_BOX_WRONG_MELODY_MSG_ID)
    );
    // PROG_KEY_B exits cleanly and clears active message.
    assert!(!runner.tick(
        PROG_KEY_B,
        PROG_KEY_B,
        1.0 / 60.0,
        &mut flags,
        &mut puzzle,
        &mut inv,
        &mut overlay,
        RiddleDifficulty::Normal,
    ));
    assert_eq!(runner.active_message_id(), None);

    // 2. Stage 36 #1 Hangman corpse inspection (`0x0057f560`): step 0 -> msg 8.
    let mut runner = StageProgramRunner::new();
    runner.start(36, 1, 0);
    assert!(runner.tick(
        0,
        0,
        1.0 / 60.0,
        &mut flags,
        &mut puzzle,
        &mut inv,
        &mut overlay,
        RiddleDifficulty::Normal,
    ));
    assert_eq!(
        runner.active_message_id(),
        Some(HANGMAN_CORPSE_INTRO_MSG_ID)
    );
    assert!(runner.tick(
        PROG_KEY_RIGHT,
        PROG_KEY_RIGHT,
        1.0 / 60.0,
        &mut flags,
        &mut puzzle,
        &mut inv,
        &mut overlay,
        RiddleDifficulty::Normal,
    ));
    assert!(!runner.tick(
        PROG_KEY_B,
        PROG_KEY_B,
        1.0 / 60.0,
        &mut flags,
        &mut puzzle,
        &mut inv,
        &mut overlay,
        RiddleDifficulty::Normal,
    ));
    assert_eq!(runner.active_message_id(), None);

    // 3. Stage 36 #2 Hangman noose pull (`0x0057f780`): step 0 -> msg 13.
    let mut runner = StageProgramRunner::new();
    runner.start(36, 2, 0);
    assert!(runner.tick(
        0,
        0,
        1.0 / 60.0,
        &mut flags,
        &mut puzzle,
        &mut inv,
        &mut overlay,
        RiddleDifficulty::Normal,
    ));
    assert_eq!(
        runner.active_message_id(),
        Some(HANGMAN_NOOSE_PROMPT_MSG_ID)
    );
    assert!(!runner.tick(
        PROG_KEY_B,
        PROG_KEY_B,
        1.0 / 60.0,
        &mut flags,
        &mut puzzle,
        &mut inv,
        &mut overlay,
        RiddleDifficulty::Normal,
    ));
    assert_eq!(runner.active_message_id(), None);
}

#[test]
fn sh2_521_active_gameplay_blocks_overlay_toggle_during_prog_and_cutaway() {
    let mut sim = SimulationCore::new(ScenarioKind::default());
    let mut orch = CampaignOrchestrator::from_saved_stage(
        10,
        Some("ap76".to_string()),
        [59_271.0, -27.0, -18_197.0],
        0.0,
        OutdoorStreamingMode::default(),
        false,
    );
    orch.phase = CampaignPhase::ActiveGameplay;
    sim.scenario.current_stage = 10;
    sim.scenario.current_room = "ap76".to_string();
    sim.scenario.prog_runner.start(10, 2, 0);

    // While Coin Desk prog is running, Inventory/Map overlay toggle MUST be suppressed (`DAT_01f7a958 != 0`).
    let input = CampaignTickInput {
        overlay_toggle: Some(OverlayMenuKind::Inventory),
        ..Default::default()
    };
    let _ = orch.step(&mut sim, &input, 1.0 / 60.0);
    assert_eq!(orch.phase, CampaignPhase::ActiveGameplay);

    // Let the cutaway entry fade-out -> reveal -> fade-in complete (overlay still blocked!).
    for _ in 0..90 {
        let _ = orch.step(&mut sim, &input, 1.0 / 60.0);
        assert_eq!(orch.phase, CampaignPhase::ActiveGameplay);
    }

    // Once cancelled via PROG_KEY_B after fade-in and cutaway exit fade finishes, overlay toggle works again.
    let mut cancel_in = CampaignTickInput {
        cancel_pressed: true,
        ..Default::default()
    };
    let _ = orch.step(&mut sim, &cancel_in, 1.0 / 60.0);
    cancel_in.cancel_pressed = false;
    for _ in 0..120 {
        let _ = orch.step(&mut sim, &cancel_in, 1.0 / 60.0);
    }
    assert!(!sim.scenario.prog_runner.is_running());
    let _ = orch.step(&mut sim, &input, 1.0 / 60.0);
    assert_eq!(
        orch.phase,
        CampaignPhase::OverlayMenu(OverlayMenuKind::Inventory)
    );
}
