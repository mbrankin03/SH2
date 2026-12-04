use super::*;

#[test]
fn pushables_and_multi_floor_elevator_panel_work_through_stage_runner() {
    let mut runner = StageProgramRunner::new();
    let mut flags = EventFlags::new();
    let mut puzzle = PuzzleState::new();
    let mut inv = InventoryManager::new();
    let mut overlay = CutawayOverlayEngine::new();
    let mut elevator = None;

    // 1. Stage 7 #7 (`0x0059a840`) is `EvSubItemUse0(0x1e Fire Escape Key, 0x18, 0x4a51, ..., 1)`.
    inv.item_get_now(0x1e);
    runner.start(7, 7, 0);
    runner.tick(
        0,
        0,
        0.016,
        &mut flags,
        &mut puzzle,
        &mut inv,
        &mut overlay,
        RiddleDifficulty::Normal,
    );
    assert!(!inv.has_item(0x1e));
    assert_eq!(runner.active_message_id(), Some(0x18));
    assert_eq!(runner.sound_effects(), &[0x4a51]);
    runner.abort(&mut overlay, &flags);

    // Grandfather Clock push requires flag 81 -> sets flag 82.
    assert!(!sh2_core::PushableObjectKind::Apart208GrandfatherClock.trigger_push(&mut flags));
    assert!(!flags.get(FLAG_APART_CLOCK_PUSHED));
    flags.set(FLAG_APART_CLOCK_SOLVED, true);
    assert!(sh2_core::PushableObjectKind::Apart208GrandfatherClock.trigger_push(&mut flags));
    assert!(flags.get(FLAG_APART_CLOCK_PUSHED));

    // 2. Stage 26 #2 Hospital B1 Storeroom Shelf push (`0x00588220` / `0x00588370`) sets flag 223,
    //    while Stage 24 #2 (`0x0058aa50`) does NOT set flag 223.
    runner.start(24, 2, 0);
    runner.tick(
        0,
        0,
        0.016,
        &mut flags,
        &mut puzzle,
        &mut inv,
        &mut overlay,
        RiddleDifficulty::Normal,
    );
    assert!(!flags.get(FLAG_HOSPITAL_B1_SHELF_PUSHED));

    runner.start(26, 2, 0);
    runner.tick(
        0,
        0,
        0.016,
        &mut flags,
        &mut puzzle,
        &mut inv,
        &mut overlay,
        RiddleDifficulty::Normal,
    );
    assert!(flags.get(FLAG_HOSPITAL_B1_SHELF_PUSHED));

    // 3. Stage 20 #9 Brookhaven Hospital Normal Elevator panel (`0x0058ea25` -> `FUN_004a2a50`)
    runner.start(20, 9, 0);
    let running = runner.tick_with_campaign(
        0,
        0,
        0.016,
        &mut flags,
        &mut puzzle,
        &mut inv,
        &mut overlay,
        RiddleDifficulty::Normal,
        None,
        None,
        Some(&mut elevator),
    );
    assert!(running);
    assert_eq!(
        elevator.as_ref().map(|e| e.kind),
        Some(ElevatorKind::HospitalNormal)
    );
    let running = runner.tick_with_campaign(
        PROG_KEY_DOWN,
        PROG_KEY_DOWN,
        0.016,
        &mut flags,
        &mut puzzle,
        &mut inv,
        &mut overlay,
        RiddleDifficulty::Normal,
        None,
        None,
        Some(&mut elevator),
    );
    assert!(running);
    assert_eq!(elevator.as_ref().map(|e| e.cursor_index), Some(1));
    let running = runner.tick_with_campaign(
        PROG_KEY_A,
        PROG_KEY_A,
        0.016,
        &mut flags,
        &mut puzzle,
        &mut inv,
        &mut overlay,
        RiddleDifficulty::Normal,
        None,
        None,
        Some(&mut elevator),
    );
    assert!(!running);
    assert!(elevator.is_none());

    // 4. All verified `sh2pc.exe` `FUN_004a2a50` MultiFloorElevatorPanel `(stage, prog_no)` entries
    for &(stage, prog_no, expected_kind) in &[
        (20u8, 9u8, ElevatorKind::HospitalNormal),
        (20, 11, ElevatorKind::HospitalNormal),
        (21, 1, ElevatorKind::HospitalNormal),
        (25, 3, ElevatorKind::HospitalOtherworld),
        (26, 5, ElevatorKind::HospitalOtherworld),
        (41, 4, ElevatorKind::HotelEmployee),
        (41, 10, ElevatorKind::HotelEmployee),
        (43, 1, ElevatorKind::HotelEmployee),
    ] {
        elevator = None;
        runner.start(stage, prog_no, 0);
        let running = runner.tick_with_campaign(
            0,
            0,
            0.016,
            &mut flags,
            &mut puzzle,
            &mut inv,
            &mut overlay,
            RiddleDifficulty::Normal,
            None,
            None,
            Some(&mut elevator),
        );
        assert!(
            running,
            "Stage {stage} #{prog_no} should keep running while elevator panel is open"
        );
        assert_eq!(
            elevator.as_ref().map(|e| e.kind),
            Some(expected_kind),
            "Stage {stage} #{prog_no} expected {expected_kind:?}"
        );
    }

    // Non-elevator programs (previously mis-wired) must NOT open `MultiFloorElevatorPanel`
    for &(stage, prog_no) in &[(18u8, 2u8), (22, 2), (40, 3)] {
        elevator = None;
        runner.start(stage, prog_no, 0);
        let _ = runner.tick_with_campaign(
            0,
            0,
            0.016,
            &mut flags,
            &mut puzzle,
            &mut inv,
            &mut overlay,
            RiddleDifficulty::Normal,
            None,
            None,
            Some(&mut elevator),
        );
        assert!(
            elevator.is_none(),
            "Stage {stage} #{prog_no} must NOT open MultiFloorElevatorPanel"
        );
    }
}

#[test]
fn all_58_stages_ev_prog_vas_have_1to1_ported_handlers_and_dog_ending_works() {
    let mut covered_count = 0usize;
    for stage in 1u8..=58 {
        for prog_no in 1u8..=30 {
            if let Some(expected_va) = StageProgramRunner::resolve_ev_prog_va(stage, prog_no) {
                if stage == 3 {
                    assert!((1..=6).contains(&prog_no));
                } else {
                    let spec = find_static_prog_spec(stage, prog_no).unwrap_or_else(|| {
                        panic!(
                            "Missing StaticProgSpec for Stage {stage} prog #{prog_no} (VA {expected_va:#010x})"
                        )
                    });
                    assert_eq!(
                        spec.va, expected_va,
                        "VA mismatch for Stage {stage} prog #{prog_no}"
                    );
                }
                covered_count += 1;
            }
        }
    }
    assert_eq!(
        covered_count, 347,
        "Expected all 347 unique non-null ev_prog VAs across 58 stages"
    );

    // Verify Stage 48 #1 plays pre-boss cutscene demo 88 WITHOUT prematurely triggering ending
    let mut runner = StageProgramRunner::new();
    let mut flags = EventFlags::new();
    let mut puzzle = PuzzleState::new();
    let mut inv = InventoryManager::new();
    let mut overlay = CutawayOverlayEngine::new();
    runner.start(48, 1, 0);
    let running = runner.tick(
        0,
        0,
        0.016,
        &mut flags,
        &mut puzzle,
        &mut inv,
        &mut overlay,
        RiddleDifficulty::Normal,
    );
    assert!(!running);
    assert_eq!(runner.take_requested_demo(), Some(88));
    assert_eq!(runner.take_triggered_ending(), None);

    // Verify Stage 50 #4 (`0x0043ed20` / `0x0043f244`) emits demo 95, SE `0xeab2`, and bit `0x04`
    runner.start(50, 4, 0);
    let running = runner.tick(
        0,
        0,
        0.016,
        &mut flags,
        &mut puzzle,
        &mut inv,
        &mut overlay,
        RiddleDifficulty::Normal,
    );
    assert!(!running);
    assert_eq!(runner.take_requested_demo(), Some(95));
    assert_eq!(runner.sound_effects(), &[0xeab2]);
    assert_eq!(runner.take_triggered_ending(), Some(0x04));

    // Verify Stage 52 #1 Dog Ending lever coroutine (`0x00574430`) emits demo 98 (`0x62`) + bit `0x10`
    runner.start(52, 1, 0);
    let running = runner.tick(
        0,
        0,
        0.016,
        &mut flags,
        &mut puzzle,
        &mut inv,
        &mut overlay,
        RiddleDifficulty::Normal,
    );
    assert!(!running);
    assert_eq!(runner.take_requested_demo(), Some(DOG_ENDING_DEMO_NO));
    assert_eq!(runner.take_triggered_ending(), Some(0x10));
}
