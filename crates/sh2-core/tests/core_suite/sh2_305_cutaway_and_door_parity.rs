//! Deterministic 1:1 parity tests for SH2-305:
//! 1. Cutaway fade-out message guard (`SLUS_202.28` `EvSubPictureDisplay` `0x001aca00` / `sh2pc.exe`
//!    `FUN_004a3600` `0x004a3600`) and 2-step cutaway-before-text sequencing for Wood Side 2F
//!    Grandfather Clock `(7, 3)` (`0x0059bff0`), 2F Trash Chute `(7, 10)` (`0x0059ade0`),
//!    Blue Creek Coin Desk `(10, 1)` (`0x005986a0`), Courtyard Trash Chute `(13, 2)` (`0x00595810`),
//!    Town East Swamp Monument `(5, 8)` (`0x0059dc80`), and Hospital Carbon Paper `(19, 2)` (`0x0058faf0`).
//! 2. Wood Side 2F `ap42` locked door (`ACT1_APART_E2F_EVENT_LIST[69]`, `EventExecDoor`
//!    `SLUS_202.28` `0x001a9f20` / `sh2pc.exe` `FUN_0048bd10` `0x0048bd10`) immediate unlock and
//!    absence of lingering `DialogueHold` camera override.

use glam::Vec3;
use sh2_core::campaign::{CampaignOrchestrator, CampaignPhase, CampaignTickInput, ScreenFadeState};
use sh2_core::config::{OutdoorStreamingMode, RiddleDifficulty};
use sh2_core::cutaway::CutawayOverlayEngine;
use sh2_core::events::engine::EventExecMode;
use sh2_core::events::stages_act1::ACT1_FLAG_CANNED_JUICE_DROPPED;
use sh2_core::events::{EventFlags, PuzzleState, StageProgramRunner, PROG_KEY_A, PZ_CLOCK};
use sh2_core::inventory::InventoryManager;
use sh2_core::scenario::ScenarioKind;
use sh2_core::simulation::SimulationCore;

const DT_60HZ: f32 = 1.0 / 60.0;

fn setup_active_stage7(
    room: &str,
    pos: [f32; 3],
    yaw: f32,
) -> (SimulationCore, CampaignOrchestrator) {
    let mut sim = SimulationCore::new(ScenarioKind::LetterFromSilentHeaven);
    sim.scenario.current_stage = 7;
    sim.scenario.set_current_room(room);
    sim.scenario.player_position = Vec3::from_array(pos);
    sim.scenario.player_yaw = yaw;
    sim.scenario.health = 100.0;
    sim.scenario.max_health = 100.0;
    sim.scenario.puzzle_state.write_u16(PZ_CLOCK, 0x7800); // 8:00:15

    let mut orch = CampaignOrchestrator::from_saved_stage(
        7,
        Some(room.to_owned()),
        pos,
        yaw,
        OutdoorStreamingMode::default(),
        false,
    );
    orch.phase = CampaignPhase::ActiveGameplay;
    orch.fade = ScreenFadeState::default();
    (sim, orch)
}

#[test]
fn sh2_305_ap42_grandfather_clock_cutaway_opens_before_message_renders() {
    let (mut sim, mut orch) = setup_active_stage7("ap42", [-60_200.0, 0.0, 17_900.0], 0.0);
    sim.scenario.prog_runner.start(7, 3, 0);

    // 1. Trigger tick: enters `FadingOutToCutaway`, hides picture until black, emits NO message.
    let eff0 = orch.step(&mut sim, &CampaignTickInput::default(), DT_60HZ);
    assert_eq!(
        eff0.stage_message, None,
        "step 0 must not leak stage_message"
    );
    assert_eq!(eff0.common_message, None);
    assert!(eff0.clear_message);
    assert_eq!(sim.scenario.cutaway_overlay.active_picture(), None);
    assert!(orch.player_locked);

    // 2. Step through black fade-out until cutaway still is revealed (`EvSubPictureDisplay` step 4 -> 7).
    let mut revealed = false;
    for _ in 0..120 {
        let eff = orch.step(&mut sim, &CampaignTickInput::default(), DT_60HZ);
        assert_eq!(
            eff.stage_message, None,
            "no message may render while fading out to cutaway"
        );
        if sim.scenario.cutaway_overlay.active_picture() == Some("apt_clock_close") {
            revealed = true;
            break;
        }
    }
    assert!(revealed, "apt_clock_close cutaway must open after fade-out");

    // 3. During fade-in, Confirm must be gated by `fade_blocks_input` and no message may appear
    //    while `fade` is still fading in.
    let mut cleared = false;
    let mut blocked_frames = 0usize;
    for _ in 0..120 {
        // Press Confirm only while fade is clearly still in progress (alpha > 0.1) so we verify
        // `fade_blocks_input` suppresses it before the final frame clears to 0.0.
        let try_confirm = orch.fade.black_alpha() > 0.1;
        let input = CampaignTickInput {
            action_pressed: try_confirm,
            ..CampaignTickInput::default()
        };
        let eff = orch.step(&mut sim, &input, DT_60HZ);
        if try_confirm {
            blocked_frames += 1;
        }
        assert_eq!(
            eff.stage_message, None,
            "fade-in must gate Confirm so text never appears before cutaway is clear"
        );
        if orch.fade.is_fully_clear() {
            cleared = true;
            break;
        }
    }
    assert!(cleared, "cutaway fade-in must complete");
    assert!(
        blocked_frames > 0,
        "must have tested blocked Confirm frames during fade-in"
    );
    assert_eq!(
        sim.scenario.cutaway_overlay.active_picture(),
        Some("apt_clock_close")
    );

    // 4. Unobstructed cutaway is now fully visible (`sh2pc.exe` `0x0059c0dc` step 8); pressing
    //    Confirm displays `msg 11` with interpolated `8:00` (`0x0059c124` step `0xa`).
    let eff_msg = orch.step(
        &mut sim,
        &CampaignTickInput {
            action_pressed: true,
            ..CampaignTickInput::default()
        },
        DT_60HZ,
    );
    assert_eq!(eff_msg.stage_message, Some(11));
    assert_eq!(eff_msg.message_var_slots[0].as_deref(), Some("8"));
    assert_eq!(eff_msg.message_var_slots[1].as_deref(), Some("00"));

    // 5. Pressing Confirm again dismisses text and fades back to 3D gameplay.
    let eff_close = orch.step(
        &mut sim,
        &CampaignTickInput {
            action_pressed: true,
            ..CampaignTickInput::default()
        },
        DT_60HZ,
    );
    assert!(eff_close.clear_message);
    for _ in 0..120 {
        let _ = orch.step(&mut sim, &CampaignTickInput::default(), DT_60HZ);
        if sim.scenario.cutaway_overlay.active_picture().is_none() && !orch.player_locked {
            let eff_resume = orch.step(&mut sim, &CampaignTickInput::default(), DT_60HZ);
            assert!(eff_resume.allow_gameplay_sim);
            return;
        }
    }
    panic!("cutaway failed to close and unlock player after dismissal");
}

#[test]
fn sh2_305_ap50_trash_chute_cutaway_opens_before_message_normal_and_easy() {
    for riddle in [RiddleDifficulty::Normal, RiddleDifficulty::Easy] {
        let (mut sim, mut orch) = setup_active_stage7("ap50", [-99_000.0, 0.0, 20_000.0], 0.0);
        sim.scenario.riddle_difficulty = riddle;
        sim.scenario.prog_runner.start(7, 10, 0);

        // Fade out to black -> reveal `apt_p_dust_in` -> fade in to clear with zero text.
        for _ in 0..180 {
            let eff = orch.step(&mut sim, &CampaignTickInput::default(), DT_60HZ);
            assert_eq!(
                eff.stage_message, None,
                "trash chute must never emit text before Confirm on clear cutaway ({riddle:?})"
            );
            if sim.scenario.cutaway_overlay.active_picture() == Some("apt_p_dust_in")
                && orch.fade.is_fully_clear()
            {
                break;
            }
        }
        assert_eq!(
            sim.scenario.cutaway_overlay.active_picture(),
            Some("apt_p_dust_in")
        );

        // Confirm 1 -> `EvSubMessage(15)` (`sh2pc.exe` `0x0059aed6`).
        let eff15 = orch.step(
            &mut sim,
            &CampaignTickInput {
                action_pressed: true,
                ..CampaignTickInput::default()
            },
            DT_60HZ,
        );
        assert_eq!(eff15.stage_message, Some(15));

        // Confirm 2 -> Easy shows `EvSubMessage(16)` (`0x0059af1c`), Normal closes.
        let eff_next = orch.step(
            &mut sim,
            &CampaignTickInput {
                action_pressed: true,
                ..CampaignTickInput::default()
            },
            DT_60HZ,
        );
        if riddle == RiddleDifficulty::Easy {
            assert_eq!(eff_next.stage_message, Some(16));
            let eff_end = orch.step(
                &mut sim,
                &CampaignTickInput {
                    action_pressed: true,
                    ..CampaignTickInput::default()
                },
                DT_60HZ,
            );
            assert!(eff_end.clear_message);
        } else {
            assert!(eff_next.clear_message);
        }
    }
}

#[test]
fn sh2_305_other_bespoke_cutaways_follow_two_step_ev_sub_picture_display() {
    // Stage 10 #1 (`0x005986a0`): Room 105 Coin Desk inspect
    // Stage 13 #2 (`0x00595810`): Courtyard Trash Chute
    // Stage 5 #8 (`0x0059dc80`): Swamp Monument
    // Stage 19 #2 (`0x0058faf0`): Brookhaven Hospital Carbon Paper
    let cases: &[(u8, u8, &str, i32)] = &[
        (10, 1, "apt_p_desk_coin", 2),
        (13, 2, "apt_p_dust_out_coin", 7),
        (5, 8, "out_p_swamp", 4),
        (19, 2, "hsp_p_carbon", 23),
    ];

    for &(stage, prog_no, expected_pic, expected_msg) in cases {
        let mut runner = StageProgramRunner::new();
        let mut flags = EventFlags::new();
        if stage == 13 {
            flags.set(ACT1_FLAG_CANNED_JUICE_DROPPED, true);
        }
        let mut puzzle = PuzzleState::new();
        let mut inv = InventoryManager::new();
        let mut overlay = CutawayOverlayEngine::new();

        runner.start(stage, prog_no, 0);
        // Step 0: cutaway only, NO message.
        assert!(runner.tick(
            0,
            0,
            DT_60HZ,
            &mut flags,
            &mut puzzle,
            &mut inv,
            &mut overlay,
            RiddleDifficulty::Normal,
        ));
        assert_eq!(overlay.active_picture(), Some(expected_pic));
        assert_eq!(
            runner.active_message_id(),
            None,
            "({stage}, {prog_no}) must not emit message on step 0"
        );

        // Step 1 Confirm: emits message while cutaway stays active.
        assert!(runner.tick(
            PROG_KEY_A,
            0,
            DT_60HZ,
            &mut flags,
            &mut puzzle,
            &mut inv,
            &mut overlay,
            RiddleDifficulty::Normal,
        ));
        assert_eq!(overlay.active_picture(), Some(expected_pic));
        assert_eq!(runner.active_message_id(), Some(expected_msg));

        // Step 2 Confirm: dismisses message and closes cutaway.
        assert!(!runner.tick(
            PROG_KEY_A,
            0,
            DT_60HZ,
            &mut flags,
            &mut puzzle,
            &mut inv,
            &mut overlay,
            RiddleDifficulty::Normal,
        ));
        assert_eq!(overlay.active_picture(), None);
        assert_eq!(runner.active_message_id(), None);
    }
}

#[test]
fn sh2_305_ap42_locked_door_never_engages_dialogue_hold_and_unlocks_immediately() {
    // Room `ap42` locked door `ACT1_APART_E2F_EVENT_LIST[69]` (`LinePosX` from `x0 = -59835.0` to
    // `-59415.2` at `z = 18831.5`, `note_20261209_120136`), with James standing directly in front
    // of the door center at `(-59625.0, 0.0, 19100.0)` facing `-Z` (`PI` rad).
    let (mut sim, mut orch) =
        setup_active_stage7("ap42", [-59_625.0, 0.0, 19_100.0], std::f32::consts::PI);

    // 1. Trigger locked door with Action (`EventExecDoor` `0x001a9f20` / `FUN_0048bd10`).
    let eff_trig = orch.step(
        &mut sim,
        &CampaignTickInput {
            action_pressed: true,
            ..CampaignTickInput::default()
        },
        DT_60HZ,
    );
    assert_eq!(eff_trig.common_message, Some(6));
    assert!(orch.player_locked);
    assert!(!eff_trig.allow_gameplay_sim);
    assert_eq!(orch.event_engine.step_state.ev_m_step, EventExecMode::Door);
    assert!(orch.is_waiting_for_standalone_message());
    assert!(
        !orch.event_camera.script_camera.is_overriding(),
        "EventExecDoor must never engage DialogueHold camera override"
    );

    // 2. While waiting for dismissal, player remains locked with no camera override.
    let eff_wait = orch.step(&mut sim, &CampaignTickInput::default(), DT_60HZ);
    assert!(orch.player_locked);
    assert!(!eff_wait.allow_gameplay_sim);
    assert!(orch.is_waiting_for_standalone_message());
    assert!(!orch.event_camera.script_camera.is_overriding());

    // 3. Dismiss message (`fontGetStatus() == -2`) -> unlocks on the exact same frame.
    let eff_done = orch.step(
        &mut sim,
        &CampaignTickInput {
            message_dismissed: true,
            ..CampaignTickInput::default()
        },
        DT_60HZ,
    );
    assert!(eff_done.clear_message);
    assert!(!orch.player_locked);
    assert!(eff_done.allow_gameplay_sim);
    assert_eq!(orch.event_engine.step_state.ev_m_step, EventExecMode::Idle);
    assert!(!orch.is_waiting_for_standalone_message());
    assert!(!orch.event_camera.script_camera.is_overriding());

    // 4. Defensive check: if `DialogueHold` were ever left active while `Idle && !player_locked`,
    //    the next tick automatically releases it so `camera_wiring` cannot stay stuck.
    orch.event_camera
        .script_camera
        .begin_mes_dialogue_camera(6, &mut sim.camera, None);
    assert!(orch.event_camera.script_camera.is_overriding());
    let eff_recover = orch.step(&mut sim, &CampaignTickInput::default(), DT_60HZ);
    assert!(eff_recover.allow_gameplay_sim);
    assert!(
        !orch.event_camera.script_camera.is_overriding(),
        "stale DialogueHold must auto-release when EventEngine is Idle and unlocked"
    );
}
