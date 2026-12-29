//! Stop-warp transient reset tests for Cutaways & Puzzles QA Tour (`SH2-457`).

use sh2_core::events::{PZ_BOX_CODE, PZ_CLOCK, PZ_SAFE_CODE};
use sh2_core::scenario::{player_base_max_hp, PlayableCharacter, ScenarioKind, ScenarioState};
use sh2_core::world::{ElevatorFloor, ElevatorKind, MultiFloorElevatorPanel};

use super::super::reset_scenario_for_qa_tour_stop;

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
