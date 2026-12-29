//! Unit tests for `qa_tour_hud` routing, fade-in latching, and stop-warp lifecycle cleanup
//! (`SH2-379`, `SH2-411`, `SH2-427`, `SH2-457`).

use sh2_core::campaign::{
    CampaignEffects, CampaignOrchestrator, DramaDemoTrigger, ScreenFadeState,
};
use sh2_core::config::OutdoorStreamingMode;
use sh2_core::event_camera::PostSequenceRestorePolicy;
use sh2_core::events::{PZ_BOX_CODE, PZ_CLOCK, PZ_SAFE_CODE};
use sh2_core::scenario::{player_base_max_hp, PlayableCharacter, ScenarioKind, ScenarioState};
use sh2_core::world::{ElevatorFloor, ElevatorKind, MultiFloorElevatorPanel};

use super::{
    release_cutscene_fade_in_on_skip, reset_pending_cutscene_fade_in,
    reset_scenario_for_qa_tour_stop, resolve_qa_tour_room_override, should_accept_qa_tour_input,
    start_cutscene_with_held_fade_in, trigger_pending_cutscene_fade_in,
};

#[test]
fn qa_tour_room_override_defaults_to_cutscene_stage_name_when_room_id_is_none() {
    let stop_without_room = sh2_debug::QaTourStop {
        id: "test-cs-default",
        title: "Test",
        what_to_check: "Test",
        stage_id: 5,
        room_id: None,
        spawn_pos_override: None,
        cutscene_id: Some("first_battle"),
        drop_into_gameplay_after_cutscene: true,
        pre_grant_items: &[],
        pre_set_flags: &[],
        flashlight_on: None,
        weapon_equip: None,
        scripted_boss_spawns: &[],
    };
    assert_eq!(
        resolve_qa_tour_room_override(&stop_without_room).as_deref(),
        Some("cb54")
    );

    let stop_with_explicit_room = sh2_debug::QaTourStop {
        room_id: Some("ap30"),
        ..stop_without_room
    };
    assert_eq!(
        resolve_qa_tour_room_override(&stop_with_explicit_room).as_deref(),
        Some("ap30")
    );
}

#[test]
fn qa_tour_input_gate_blocks_all_menus_and_overlays() {
    assert!(should_accept_qa_tour_input(
        true, false, false, false, false, false
    ));
    assert!(!should_accept_qa_tour_input(
        false, false, false, false, false, false
    ));
    assert!(!should_accept_qa_tour_input(
        true, true, false, false, false, false
    ));
    assert!(!should_accept_qa_tour_input(
        true, false, true, false, false, false
    ));
    assert!(!should_accept_qa_tour_input(
        true, false, false, true, false, false
    ));
    assert!(!should_accept_qa_tour_input(
        true, false, false, false, true, false
    ));
    assert!(!should_accept_qa_tour_input(
        true, false, false, false, false, true
    ));
}

#[test]
fn qa_tour_cutscene_launch_holds_black_fade_until_media_attaches() {
    let mut orch = CampaignOrchestrator::from_saved_stage(
        3,
        Some("ob01".to_string()),
        [0.0, 0.0, 0.0],
        0.0,
        OutdoorStreamingMode::default(),
        false,
    );
    assert_eq!(orch.fade.black_alpha(), 1.0);

    let mut effects = CampaignEffects::default();
    let mut pending_fade_in = false;
    start_cutscene_with_held_fade_in(
        &mut orch,
        DramaDemoTrigger {
            demo_no: 2,
            demo_id: Some("tenbou"),
            post_pos: Some([0.0, 0.0, 0.0]),
            post_yaw: Some(0.0),
            restore_policy: PostSequenceRestorePolicy::ReevaluateAtPlayerPose,
        },
        &mut effects,
        &mut pending_fade_in,
    );
    assert!(pending_fade_in);
    assert_eq!(orch.fade, ScreenFadeState::new_black());
    // Even if async cutscene loading takes > 1s, fade stays black until frame 0 attaches.
    orch.fade.tick(1.0);
    assert_eq!(orch.fade.black_alpha(), 1.0);

    trigger_pending_cutscene_fade_in(&mut orch, &mut pending_fade_in);
    assert!(!pending_fade_in);
    assert_ne!(orch.fade, ScreenFadeState::new_black());
    orch.fade.tick(1.0);
    assert_eq!(orch.fade.black_alpha(), 0.0);
}

#[test]
fn qa_tour_skip_cutscene_and_room_exit_clear_pending_fade_in() {
    let mut orch = CampaignOrchestrator::from_saved_stage(
        35,
        Some("ps97".to_string()),
        [0.0, 0.0, 0.0],
        0.0,
        OutdoorStreamingMode::default(),
        false,
    );
    let mut effects = CampaignEffects::default();
    let mut pending_fade_in = false;
    start_cutscene_with_held_fade_in(
        &mut orch,
        DramaDemoTrigger {
            demo_no: 67,
            demo_id: Some("papa_agl_a"),
            post_pos: None,
            post_yaw: None,
            restore_policy: PostSequenceRestorePolicy::ReevaluateAtPlayerPose,
        },
        &mut effects,
        &mut pending_fade_in,
    );
    assert!(pending_fade_in);
    assert_eq!(orch.fade.black_alpha(), 1.0);

    // `DevCommand::SkipCutscene` (`F9`) must clear the latch and release black fade.
    release_cutscene_fade_in_on_skip(Some(&mut orch), &mut pending_fade_in);
    assert!(!pending_fade_in);
    orch.fade.tick(1.0);
    assert_eq!(orch.fade.black_alpha(), 0.0);

    // Skipping without an active orchestrator still clears the latch safely.
    pending_fade_in = true;
    release_cutscene_fade_in_on_skip(None, &mut pending_fade_in);
    assert!(!pending_fade_in);

    // Returning to menu (`exit_room_to_menu_with_sfx`) clears any stale pending latch.
    pending_fade_in = true;
    reset_pending_cutscene_fade_in(&mut pending_fade_in);
    assert!(!pending_fade_in);
}

#[test]
fn qa_tour_stop_warp_clears_transient_elevator_prog_puzzle_cutaway_and_switches_character() {
    let mut scenario = ScenarioState::new(ScenarioKind::LetterFromSilentHeaven);
    // Simulate dirty in-progress elevator/puzzle/cutaway state before pressing PgDn/PgUp.
    scenario.active_elevator = Some(MultiFloorElevatorPanel::new(
        ElevatorKind::HospitalNormal,
        ElevatorFloor::Floor2,
        false,
    ));
    scenario.prog_runner.start(21, 1, 0);
    scenario
        .cutaway_overlay
        .set_picture(Some("hsp_p_h_elevator"), &scenario.flags);
    scenario.puzzle_state.write_u16(PZ_CLOCK, 0);
    scenario.puzzle_state.raw_mut()[PZ_SAFE_CODE] = 0x7f;
    scenario.puzzle_state.write_u16(PZ_BOX_CODE, 0x9999);
    scenario.event_main_sys_flags = 0x1234;
    scenario.set_flag(415);
    scenario.boss_events.eddie_room1_escaped = true;
    scenario.can_quicksave = false;
    scenario.flashlight_on = true;
    scenario.radio_on = true;

    let ma57 = sh2_debug::STOPS_CUTAWAYS
        .iter()
        .find(|s| s.id == "cut-ma57-tombstone")
        .expect("cut-ma57-tombstone stop");
    let kind_ma57 = reset_scenario_for_qa_tour_stop(&mut scenario, ma57);
    assert_eq!(kind_ma57, ScenarioKind::BornFromAWish);
    assert_eq!(scenario.scenario, ScenarioKind::BornFromAWish);
    assert_eq!(scenario.character, PlayableCharacter::Maria);
    let maria_max_hp = player_base_max_hp(ScenarioKind::BornFromAWish, scenario.action_difficulty);
    assert!((scenario.max_health - maria_max_hp).abs() < 1e-4);
    assert!((scenario.health - maria_max_hp).abs() < 1e-4);
    assert!(!scenario.flashlight_on);
    assert!(!scenario.radio_on);
    assert!(scenario.active_elevator.is_none());
    assert!(!scenario.prog_runner.is_running());
    assert_eq!(scenario.cutaway_overlay.active_picture(), None);
    assert_eq!(scenario.event_main_sys_flags, 0);
    assert!(!scenario.has_flag(415));
    assert!(!scenario.boss_events.eddie_room1_escaped);
    assert!(scenario.can_quicksave);
    assert!(scenario.inventory_mgr.has_item(79));
    assert!(scenario.inventory_mgr.has_item(80));
    assert!(scenario.inventory_mgr.has_item(81));
    assert!(scenario.inventory.iter().any(|it| it.id == 79));

    // Stepping onward to a James puzzle stop must restore James HP, clear stale toggles, and re-seed puzzles.
    scenario.flashlight_on = true;
    scenario.radio_on = true;
    let ap42 = sh2_debug::STOPS_CUTAWAYS
        .iter()
        .find(|s| s.id == "cut-ap42-clock")
        .expect("cut-ap42-clock stop");
    let kind_ap42 = reset_scenario_for_qa_tour_stop(&mut scenario, ap42);
    assert_eq!(kind_ap42, ScenarioKind::LetterFromSilentHeaven);
    assert_eq!(scenario.scenario, ScenarioKind::LetterFromSilentHeaven);
    assert_eq!(scenario.character, PlayableCharacter::James);
    let james_max_hp = player_base_max_hp(
        ScenarioKind::LetterFromSilentHeaven,
        scenario.action_difficulty,
    );
    assert!((scenario.max_health - james_max_hp).abs() < 1e-4);
    assert!((scenario.health - james_max_hp).abs() < 1e-4);
    assert!(!scenario.flashlight_on);
    assert!(!scenario.radio_on);
    assert!(scenario.inventory_mgr.has_item(18));
    assert!(scenario.inventory_mgr.has_item(28));
    assert!(!scenario.inventory_mgr.has_item(79));
    assert!(!scenario.inventory.iter().any(|it| it.id == 79));
    assert!(scenario.flags.get(625));
    assert!(scenario.flags.get(80));
    assert_ne!(
        scenario.puzzle_state.read_u16(PZ_CLOCK),
        0,
        "init_new_game must re-seed PZ_CLOCK on stop warp"
    );
    assert_ne!(scenario.puzzle_state.raw()[PZ_SAFE_CODE], 0x7f);
    assert_ne!(scenario.puzzle_state.read_u16(PZ_BOX_CODE), 0x9999);
}
