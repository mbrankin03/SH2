//! Regression tests for `SH2-340`: `tenbou` cutscene skip BGM routing (`out_p_incar` cutaway),
//! gamepad button-edge scrubbing on skip, async `DramaDemo` load input lock, and hotkey
//! suppression during `DoorTransition` / `RoomLoading`.

use sh2_audio::{eval_stage_ev_bgm_control, evaluate_sound_areas, BgmEventFlags};
use sh2_core::campaign::{
    CampaignPhase, CampaignTickInput, ConnectStep, FmvExitState, RoomLoadTarget,
};
use sh2_core::event_camera::PostSequenceRestorePolicy;
use sh2_core::events::StageTransitionCommand;
use sh2_core::GamepadSnapshot;

use super::super::{apply_campaign_gamepad_snapshot, messages::CampaignMessageState};
use crate::gamepad_routing::suppresses_gameplay_hotkeys_for_phase;
use crate::rooms::combat_arena::input::is_cutscene_input_locked;
use crate::state::compute_campaign_event_mode_active;

fn stage3_flag_bytes(tenbou_done: bool, flag_517: bool) -> [u8; 2048] {
    let mut buf = [0u8; 2048];
    let set_flag = |b: &mut [u8; 2048], idx: usize| {
        b[idx >> 3] |= 1u8 << (idx & 7);
    };
    if tenbou_done {
        set_flag(&mut buf, 33);
    }
    if flag_517 {
        set_flag(&mut buf, 517);
    }
    buf
}

fn sample_door_transition(stage_id: u8) -> CampaignPhase {
    CampaignPhase::DoorTransition {
        command: StageTransitionCommand {
            dest_stage: stage_id,
            stage_change_mode: 0,
            is_connected_stage: false,
            observation_mode: false,
            dest_pos: [0.0; 3],
            dest_rot_y: 0.0,
        },
        resolved_room: "ob01".to_string(),
        connect_step: ConnectStep::StageOverlay,
        fade_out_complete: false,
        assets_ready: false,
        loading_screen_active: false,
    }
}

#[test]
fn test_sh2_340_stage3_out_p_incar_cutaway_never_asserts_event_mode_active() {
    // `sh2pc.exe` `EventMain` (`0x0048e800`, `sh2pc_00480000.c:9027`) clears `0x932194 & 0x40`
    // every frame and only `EvSubDemo` (`0x004a2110`, `sh2pc_004a0000.c:1411`) sets it.
    // Non-demo `ev_prog`s like `out_p_incar` (`ev_prog[2]` `0x005a09b0`) run under
    // `CampaignPhase::ActiveGameplay` with `drama_demo_active == false` and must keep
    // `event_mode_active == false` regardless of whether `tenbou` was skipped early (`flag(517)==0`)
    // or watched past frame 1400 (`flag(517)==1`).
    for flag_517 in [false, true] {
        let event_mode = compute_campaign_event_mode_active(
            3,
            Some(&CampaignPhase::ActiveGameplay),
            true,
            false,
        );
        assert!(
            !event_mode,
            "ActiveGameplay (including out_p_incar ev_prog) must never assert event_mode_active"
        );
        let bytes = stage3_flag_bytes(true, flag_517);
        let flags = BgmEventFlags::from_event_flag_bytes(&bytes, false, event_mode, false);
        assert_eq!(
            eval_stage_ev_bgm_control(3, 0, &flags),
            0,
            "Stage 3 ob01 out_p_incar with flag(517)={flag_517} must stay on Situation 0 (Calm)"
        );
        let eval = evaluate_sound_areas(3, glam::Vec3::new(15_411.0, -32.0, -4_630.0), 0);
        assert_eq!(
            eval.track_fades[1],
            (0, 0),
            "tenbou Track 1 must remain Off during out_p_incar cutaway"
        );
    }

    // Active `DramaDemo` (`tenbou`) MUST still assert `event_mode_active == true`.
    let demo_phase = CampaignPhase::DramaDemo {
        demo_no: 2,
        post_pos: None,
        post_yaw: None,
        restore_policy: PostSequenceRestorePolicy::ReevaluateAtPlayerPose,
        chain_cursor: 0,
    };
    assert!(compute_campaign_event_mode_active(
        3,
        Some(&demo_phase),
        false,
        false
    ));
    // Pre-`tenbou` `DoorTransition` into Stage 3 still holds `event_mode_active == true` (`SH2-160`).
    let door_phase = sample_door_transition(3);
    assert!(compute_campaign_event_mode_active(
        3,
        Some(&door_phase),
        false,
        false
    ));
    assert!(
        !compute_campaign_event_mode_active(3, Some(&door_phase), true, false),
        "DoorTransition after tenbou is completed must not assert event_mode_active"
    );
}

#[test]
fn test_sh2_340_drama_demo_skip_scrubs_all_gamepad_button_edges() {
    let mut hud = CampaignMessageState::default();

    // 1. Pressing START during `DramaDemo` sets `skip_pressed`, `inventory_pressed`, `start_triggered`.
    let mut pending = CampaignTickInput::default();
    let mut gp_start = GamepadSnapshot {
        connected: true,
        skip_pressed: true,
        inventory_pressed: true,
        start_triggered: true,
        pause_pressed: true,
        map_pressed: true,
        action_pressed: true,
        action_triggered: true,
        cancel_pressed: true,
        cancel_triggered: false,
        quick_turn_pressed: true,
        light_toggle_pressed: true,
        camera_mode_cycle_pressed: true,
        shoulder_swap_pressed: true,
        guard_pressed: true,
        dpad_triggered_mask: 0x0F,
        l1_triggered: true,
        r1_triggered: true,
        raw_ps2_bit_triggered: 0x0004,
        ..Default::default()
    };
    let consumed =
        apply_campaign_gamepad_snapshot(&mut hud, &mut pending, false, true, &mut gp_start);
    assert!(consumed, "START skip during DramaDemo must be consumed");
    assert!(
        pending.cancel_pressed,
        "START skip must queue cancel_pressed"
    );
    assert!(!gp_start.skip_pressed);
    assert!(!gp_start.inventory_pressed);
    assert!(!gp_start.start_triggered);
    assert!(!gp_start.pause_pressed);
    assert!(!gp_start.map_pressed);
    assert!(!gp_start.action_pressed && !gp_start.action_triggered);
    assert!(!gp_start.cancel_pressed && !gp_start.cancel_triggered);
    assert!(!gp_start.quick_turn_pressed);
    assert!(!gp_start.light_toggle_pressed);
    assert!(!gp_start.camera_mode_cycle_pressed);
    assert!(!gp_start.shoulder_swap_pressed);
    assert!(!gp_start.guard_pressed);
    assert_eq!(gp_start.dpad_triggered_mask, 0);
    assert!(!gp_start.l1_triggered && !gp_start.r1_triggered);
    assert_eq!(gp_start.raw_ps2_bit_triggered, 0);

    // 2. Pressing B / Circle (`cancel_triggered`) during `DramaDemo` skips and scrubs edges.
    let mut pending_b = CampaignTickInput::default();
    let mut gp_b = GamepadSnapshot {
        connected: true,
        cancel_pressed: true,
        cancel_triggered: true,
        ..Default::default()
    };
    let consumed_b =
        apply_campaign_gamepad_snapshot(&mut hud, &mut pending_b, false, true, &mut gp_b);
    assert!(consumed_b);
    assert!(pending_b.cancel_pressed);
    assert!(!gp_b.cancel_pressed && !gp_b.cancel_triggered);

    // 3. Pressing A / Cross (`action_triggered`) during `DramaDemo` does NOT skip, but still
    //    scrubs edges; during `FmvPlayback` it DOES skip.
    let mut pending_a_demo = CampaignTickInput::default();
    let mut gp_a_demo = GamepadSnapshot {
        connected: true,
        action_pressed: true,
        action_triggered: true,
        ..Default::default()
    };
    assert!(!apply_campaign_gamepad_snapshot(
        &mut hud,
        &mut pending_a_demo,
        false,
        true,
        &mut gp_a_demo,
    ));
    assert!(!pending_a_demo.cancel_pressed);
    assert!(!gp_a_demo.action_pressed && !gp_a_demo.action_triggered);

    let mut pending_a_fmv = CampaignTickInput::default();
    let mut gp_a_fmv = GamepadSnapshot {
        connected: true,
        action_pressed: true,
        action_triggered: true,
        ..Default::default()
    };
    assert!(apply_campaign_gamepad_snapshot(
        &mut hud,
        &mut pending_a_fmv,
        true,
        false,
        &mut gp_a_fmv,
    ));
    assert!(pending_a_fmv.cancel_pressed);
    assert!(!gp_a_fmv.action_pressed && !gp_a_fmv.action_triggered);
}

#[test]
fn test_sh2_340_async_drama_demo_load_locks_cutscene_input_and_suppresses_pause() {
    let demo_phase = CampaignPhase::DramaDemo {
        demo_no: 2,
        post_pos: None,
        post_yaw: None,
        restore_policy: PostSequenceRestorePolicy::ReevaluateAtPlayerPose,
        chain_cursor: 0,
    };
    // Even when `drama_demo_session` is `None` (`drama_demo_locks_input == false`, i.e., while
    // `pending_cutscene.is_some()`), `CampaignPhase::DramaDemo` locks cutscene input so
    // Escape/Backspace queues skip rather than opening Pause.
    assert!(is_cutscene_input_locked(false, Some(&demo_phase)));
    assert!(is_cutscene_input_locked(
        true,
        Some(&CampaignPhase::ActiveGameplay)
    ));
    assert!(!is_cutscene_input_locked(
        false,
        Some(&CampaignPhase::ActiveGameplay)
    ));
    assert!(!is_cutscene_input_locked(false, None));
}

#[test]
fn test_sh2_340_start_and_select_suppressed_during_door_transition_and_room_loading() {
    let door_phase = sample_door_transition(3);
    let loading_phase = CampaignPhase::RoomLoading {
        target: RoomLoadTarget {
            stage_id: 3,
            room_override: None,
            spawn_pos: [0.0; 3],
            spawn_yaw: 0.0,
            is_connected_stage: false,
            show_loading_screen: false,
        },
        connect_step: ConnectStep::StageOverlay,
        assets_ready: false,
    };
    let fmv_phase = CampaignPhase::FmvPlayback {
        movie_id: "toilet",
        post_stage: Some(2),
        post_pos: Some([0.0; 3]),
        post_yaw: Some(0.0),
        post_demo: None,
        post_fmv: None,
        post_ending_stage: None,
        completion_flag: None,
        chain_cursor: 0,
        exit_state: FmvExitState::Playing,
    };
    let demo_phase = CampaignPhase::DramaDemo {
        demo_no: 2,
        post_pos: None,
        post_yaw: None,
        restore_policy: PostSequenceRestorePolicy::ReevaluateAtPlayerPose,
        chain_cursor: 0,
    };

    assert!(suppresses_gameplay_hotkeys_for_phase(Some(&door_phase)));
    assert!(suppresses_gameplay_hotkeys_for_phase(Some(&loading_phase)));
    assert!(suppresses_gameplay_hotkeys_for_phase(Some(&fmv_phase)));
    assert!(suppresses_gameplay_hotkeys_for_phase(Some(&demo_phase)));
    assert!(suppresses_gameplay_hotkeys_for_phase(Some(
        &CampaignPhase::GameOver
    )));
    assert!(suppresses_gameplay_hotkeys_for_phase(Some(
        &CampaignPhase::SaveMenuFadeOut
    )));
    assert!(!suppresses_gameplay_hotkeys_for_phase(Some(
        &CampaignPhase::ActiveGameplay
    )));
    assert!(!suppresses_gameplay_hotkeys_for_phase(None));
}
