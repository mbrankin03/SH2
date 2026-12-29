//! Unit tests for [`ScenarioState`] initialization, Born From a Wish stage progression,
//! flashlight gating, and transient runtime cleanup (`SH2-457`).

use super::*;

#[test]
fn test_main_scenario_initialization() {
    let state = ScenarioState::new(ScenarioKind::LetterFromSilentHeaven);
    assert_eq!(state.character, PlayableCharacter::James);
    assert_eq!(state.current_stage, 1);
    assert_eq!(state.inventory.len(), 2);
}

#[test]
fn test_born_from_a_wish_stages() {
    let mut state = ScenarioState::new(ScenarioKind::BornFromAWish);
    assert_eq!(state.character, PlayableCharacter::Maria);
    assert_eq!(state.current_stage, 53);
    // Maria starts at 80.0 HP on Normal (`shCharacterMariaWorkInitAtGameStart` `0x002205b0`)
    assert!((state.health - 80.0).abs() < 1e-4);
    assert!((state.max_health - 80.0).abs() < 1e-4);

    // Verify all stages 54..=58 decode distinct retail `sh2pc.exe` `ev_pos` spawns
    for stage in 54..=58 {
        assert!(state.progress_wish_stage(stage).is_ok());
        assert_eq!(state.current_stage, stage);
        assert!(state.player_position.is_finite());
        assert!(
            (state.player_position.x - 24500.0).abs() > 1.0,
            "stage {stage} must not use legacy placeholder x=24500.0"
        );
    }

    // Invalid stage check
    assert!(state.progress_wish_stage(99).is_err());
}

#[test]
fn test_flashlight_acquisition_and_toggle_gating() {
    let mut state = ScenarioState::new(ScenarioKind::LetterFromSilentHeaven);
    // Before Room 205 pickup: James does not own item 0x12 and cannot toggle flashlight ON
    assert!(!state.has_flashlight());
    assert!(!state.is_flashlight_active());
    assert!(!state.toggle_flashlight());
    assert!(!state.flashlight_on);

    // Acquire flashlight in Room 205 (item 0x12 + Flag 625)
    state.acquire_flashlight(true);
    assert!(state.has_flashlight());
    assert!(state.has_flag(u32::from(FLAG_WOODSIDE_FLASHLIGHT_PICKUP)));
    assert!(state.is_flashlight_active());

    // Toggle OFF and back ON
    assert!(!state.toggle_flashlight());
    assert!(!state.is_flashlight_active());
    assert!(state.toggle_flashlight());
    assert!(state.is_flashlight_active());

    // Dead battery (Flag 272) suppresses beam and prevents toggle
    state.set_flag(272);
    assert!(!state.is_flashlight_active());
    assert!(!state.toggle_flashlight());

    // Revoking flashlight restores authentic pre-pickup state
    state.clear_flag(272);
    state.revoke_flashlight();
    assert!(!state.has_flashlight());
    assert!(!state.has_flag(u32::from(FLAG_WOODSIDE_FLASHLIGHT_PICKUP)));
    assert!(!state.is_flashlight_active());
}

#[test]
fn reset_transient_runtime_clears_prog_cutaway_and_elevator_preserving_persistent_state() {
    let mut state = ScenarioState::new(ScenarioKind::LetterFromSilentHeaven);
    state.set_flag(80);
    state.inventory_mgr.give_raw(28, 1);
    let saved_puzzle = state.puzzle_state;

    state.prog_runner.start(21, 1, 0);
    state
        .cutaway_overlay
        .set_picture(Some("hsp_p_h_elevator"), &state.flags);
    state.active_elevator = Some(crate::world::MultiFloorElevatorPanel::new(
        crate::world::ElevatorKind::HospitalNormal,
        crate::world::ElevatorFloor::Floor1,
        false,
    ));
    state.event_main_sys_flags = 0x55;
    state.can_quicksave = false;

    state.reset_transient_runtime();

    assert!(!state.prog_runner.is_running());
    assert_eq!(state.cutaway_overlay.active_picture(), None);
    assert!(state.active_elevator.is_none());
    assert_eq!(state.event_main_sys_flags, 0);
    assert!(state.can_quicksave);

    // Persistent progression fields stay intact.
    assert!(state.has_flag(80));
    assert!(state.inventory_mgr.has_item(28));
    assert_eq!(state.puzzle_state, saved_puzzle);
}
