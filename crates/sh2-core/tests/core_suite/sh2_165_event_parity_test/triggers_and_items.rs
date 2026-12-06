use super::*;

#[test]
fn event_check_triggers_0_through_10_first_match_wins_and_consume_item() {
    // ev_pos:
    //   offset 0:  Point at (0, 0, 200) (10 bytes)
    //   offset 10: Rectangle at (-100, 0, -100), w=200, d=200 (14 bytes)
    let mut ev_pos = Vec::new();
    push_f32(&mut ev_pos, 0.0);
    push_f16(&mut ev_pos, 0.0);
    push_f32(&mut ev_pos, 200.0);
    push_f32(&mut ev_pos, -100.0);
    push_f16(&mut ev_pos, 0.0);
    push_f32(&mut ev_pos, -100.0);
    push_f16(&mut ev_pos, 200.0);
    push_f16(&mut ev_pos, 200.0);

    let make_entry = |trg: u32, off: u32, shape: u32, item: u32, consume: bool, flag_out: u32| {
        EventListEntry {
            flag: 0,
            cond: (trg << 28)
                | (off << 16)
                | (shape << 12)
                | (item << 4)
                | (u32::from(consume) << 3),
            rslt0: 1 << 28, // FlagSet
            rslt1: flag_out,
        }
    };

    let flags = EventFlags::new();
    let mut inv = InventoryManager::new();
    let key_id: u8 = 44;

    let idle = EventEvalInput {
        player_pos: [0.0, 0.0, 0.0],
        player_rot_y: 0.0,
        action_pressed: false,
        used_item_id: None,
        is_dark_room: false,
        flashlight_on: true,
        action_difficulty: ActionDifficulty::Normal,
        player_can_search: true,
        ..EventEvalInput::default()
    };
    let action = EventEvalInput {
        action_pressed: true,
        ..idle
    };
    let use_key = EventEvalInput {
        used_item_id: Some(key_id),
        ..idle
    };

    // 0 & 1: Unconditional
    assert!(evaluate_event_entry(
        &make_entry(0, 0, 0, 0, false, 1),
        &ev_pos,
        &flags,
        &inv,
        &idle
    ));
    assert!(evaluate_event_entry(
        &make_entry(1, 0, 0, 0, false, 1),
        &ev_pos,
        &flags,
        &inv,
        &idle
    ));

    // 2: Action + Look (Point) and Action + In (Rectangle)
    let e2_look = make_entry(2, 0, EventShapeKind::Point as u32, 0, false, 1);
    let e2_in = make_entry(2, 10, EventShapeKind::Rectangle as u32, 0, false, 1);
    assert!(!evaluate_event_entry(
        &e2_look, &ev_pos, &flags, &inv, &idle
    ));
    assert!(evaluate_event_entry(
        &e2_look, &ev_pos, &flags, &inv, &action
    ));
    assert!(evaluate_event_entry(&e2_in, &ev_pos, &flags, &inv, &action));

    // 3: PassiveLook (Point), 4: PassiveIn (Rectangle)
    assert!(evaluate_event_entry(
        &make_entry(3, 0, EventShapeKind::Point as u32, 0, false, 1),
        &ev_pos,
        &flags,
        &inv,
        &idle
    ));
    assert!(evaluate_event_entry(
        &make_entry(4, 10, EventShapeKind::Rectangle as u32, 0, false, 1),
        &ev_pos,
        &flags,
        &inv,
        &idle
    ));

    // 5: UseItemLook, 6: UseItemIn
    let e5 = make_entry(5, 0, EventShapeKind::Point as u32, key_id as u32, true, 10);
    let e6 = make_entry(
        6,
        10,
        EventShapeKind::Rectangle as u32,
        key_id as u32,
        true,
        11,
    );
    assert!(!evaluate_event_entry(&e5, &ev_pos, &flags, &inv, &action));
    assert!(evaluate_event_entry(&e5, &ev_pos, &flags, &inv, &use_key));
    assert!(!evaluate_event_entry(&e6, &ev_pos, &flags, &inv, &idle));
    assert!(evaluate_event_entry(&e6, &ev_pos, &flags, &inv, &use_key));

    // 7..=10: carried-item triggers
    let e7 = make_entry(7, 0, EventShapeKind::Point as u32, key_id as u32, true, 12);
    let e8 = make_entry(8, 0, EventShapeKind::Point as u32, key_id as u32, true, 13);
    let e9 = make_entry(
        9,
        10,
        EventShapeKind::Rectangle as u32,
        key_id as u32,
        true,
        14,
    );
    let e10 = make_entry(10, 0, EventShapeKind::Point as u32, key_id as u32, true, 15);
    // Without carrying key, 7/8/9/10 fail on idle/action (10 still succeeds on explicit use_key)
    assert!(!evaluate_event_entry(&e7, &ev_pos, &flags, &inv, &action));
    assert!(!evaluate_event_entry(&e8, &ev_pos, &flags, &inv, &idle));
    assert!(!evaluate_event_entry(&e9, &ev_pos, &flags, &inv, &idle));
    assert!(!evaluate_event_entry(&e10, &ev_pos, &flags, &inv, &action));
    assert!(evaluate_event_entry(&e10, &ev_pos, &flags, &inv, &use_key));

    // With key in inventory, 7/8/9/10 match
    inv.give_raw(key_id, 1);
    assert!(evaluate_event_entry(&e7, &ev_pos, &flags, &inv, &action));
    assert!(evaluate_event_entry(&e8, &ev_pos, &flags, &inv, &idle));
    assert!(evaluate_event_entry(&e9, &ev_pos, &flags, &inv, &idle));
    assert!(evaluate_event_entry(&e10, &ev_pos, &flags, &inv, &action));

    // First-match-wins: entry 0 (PassiveLook) precedes entry 1 (Unconditional0) -> returns Some(0)
    let list = [
        make_entry(3, 0, EventShapeKind::Point as u32, 0, false, 20),
        make_entry(0, 0, 0, 0, false, 21),
        EventListEntry::default(),
    ];
    assert_eq!(
        event_check(&list, &[], &ev_pos, &flags, &inv, &idle),
        Some(0)
    );

    // consume_item applies to triggers 5..=10 in EventEngine (`0x001a8330` / `0x0048e2d8`)
    for trg in 5u32..=10 {
        let mut f = EventFlags::new();
        let mut i = InventoryManager::new();
        i.give_raw(key_id, 1);
        let shape = if matches!(trg, 6 | 9) {
            EventShapeKind::Rectangle as u32
        } else {
            EventShapeKind::Point as u32
        };
        let off = if matches!(trg, 6 | 9) { 10 } else { 0 };
        let entry = make_entry(trg, off, shape, key_id as u32, true, 50);
        let inp = match trg {
            5 | 6 => use_key,
            7 | 10 => action,
            _ => idle,
        };
        let _ = evaluate_retail_stage_events(
            &[entry, EventListEntry::default()],
            &ev_pos,
            41,
            &inp,
            &mut f,
            &mut i,
        );
        assert!(f.get(50), "trg {trg} should execute FlagSet");
        assert!(
            !i.has_item(key_id),
            "trg {trg} with consume_item=1 must consume key {key_id}"
        );
    }
}

#[test]
fn event_result_kind_3_to_6_sentinel_and_dark_room_gating_match_binaries() {
    // EventResultKind 3..=6 (`SLUS_202.28` `0x001a7b50`, `sh2pc.exe` `0x0048e610`)
    assert_eq!(EventResultKind::from_raw(3), Some(EventResultKind::Program));
    assert_eq!(EventResultKind::from_raw(4), Some(EventResultKind::Move));
    assert_eq!(
        EventResultKind::from_raw(5),
        Some(EventResultKind::MovePlusProgram)
    );
    assert_eq!(EventResultKind::from_raw(6), Some(EventResultKind::Message));

    // EventListEntry::is_sentinel() (`cond == 0 && rslt0 == 0` at `0x001a8020` / `0x0048e1a2`)
    let zero_sentinel = EventListEntry {
        flag: 0,
        cond: 0,
        rslt0: 0,
        rslt1: 0,
    };
    assert!(zero_sentinel.is_sentinel());
    let non_sentinel_with_3fff_flag = EventListEntry {
        flag: 0x3fff,
        cond: 0,
        rslt0: 1 << 28,
        rslt1: 5,
    };
    assert!(!non_sentinel_with_3fff_flag.is_sentinel());

    // Dark-room `(cond >> 2) & 1` gating (`SLUS_202.28` `0x001a80ec`)
    let light_gated = EventListEntry {
        flag: 0,
        cond: 1 << 2, // Unconditional0 + requires_light
        rslt0: 1 << 28,
        rslt1: 77,
    };
    assert!(light_gated.requires_light());
    let flags = EventFlags::new();
    let inv = InventoryManager::new();
    let dark_no_flash = EventEvalInput {
        is_dark_room: true,
        flashlight_on: false,
        ..EventEvalInput::default()
    };
    let dark_with_flash = EventEvalInput {
        is_dark_room: true,
        flashlight_on: true,
        ..EventEvalInput::default()
    };
    assert!(!evaluate_event_entry(
        &light_gated,
        &[],
        &flags,
        &inv,
        &dark_no_flash
    ));
    assert!(evaluate_event_entry(
        &light_gated,
        &[],
        &flags,
        &inv,
        &dark_with_flash
    ));
}

#[test]
fn item_list_f16_bitfields_and_room_pickups_extra_condition() {
    let y_f16 = u16::from_le_bytes(float_to_char2(-500.0));
    let rot_f16 = u16::from_le_bytes(float_to_char2(1.5));
    // kind=4 (Health drink), diff=2, extra_cond=2 (requires flag 108), flag_id=300
    let packed = (4u32 << 29) | (2u32 << 26) | (2u32 << 20) | 300u32;
    let spawn = RetailItemSpawn {
        pos_x_bits: 1200.0f32.to_bits(),
        pos_z_bits: (-3400.0f32).to_bits(),
        pos_y_hi16: y_f16,
        rot_y_hi16: rot_f16,
        flags_packed: packed,
    };
    assert!((spawn.pos_y() - char_to_float2(y_f16.to_le_bytes())).abs() < 1e-4);
    assert!((spawn.pos_y() - (-500.0)).abs() < 1.0);
    assert!((spawn.rot_y() - 1.5).abs() < 0.01);
    assert_eq!(spawn.item_kind_index(), 4);
    assert_eq!(spawn.difficulty_condition(), 2);
    assert_eq!(spawn.extra_condition(), 2);
    assert_eq!(spawn.flag_id(), 300);

    // Verify `resolve_active_room_pickups` enforces `extra_condition` (`EventItemConditionCheck` `0x001ab1a0`)
    let pickup = CampaignPickupSpawn {
        position_mm: [100.0, -500.0, 100.0],
        rot_y_raw: rot_f16 as i16,
        item_kind_index: 4,
        difficulty_condition: 0,
        extra_condition: 2, // requires flag(108)
        flag_id: 300,
    };
    let mut flags = EventFlags::new();
    assert!(resolve_active_room_pickups(
        &[pickup],
        &flags,
        ActionDifficulty::Normal,
        false,
        [0.0; 3]
    )
    .is_empty());
    flags.set(108, true);
    let active =
        resolve_active_room_pickups(&[pickup], &flags, ActionDifficulty::Normal, false, [0.0; 3]);
    assert_eq!(active.len(), 1);
    assert_eq!(active[0].flag_id, 300);

    // Stage manifest (Act 1 & Act 2) decodes Y via f16, not raw integer or bfloat16
    let m_act2 = resolve_stage_manifest(31, None, false, false);
    for p in &m_act2.room_pickups {
        assert!(p.position_mm[1].is_finite() && p.position_mm[1].abs() < 50_000.0);
    }
}

#[test]
fn clear_data_ending_bitmask_matches_clear_end_kind_and_sh2pc_0048d330() {
    assert_eq!(ClearData::ENDING_LEAVE, ClearEndKind::LEAVE);
    assert_eq!(ClearData::ENDING_MARIA, ClearEndKind::MARIA);
    assert_eq!(ClearData::ENDING_MARIA, 0x02);
    assert_eq!(ClearData::ENDING_IN_WATER, ClearEndKind::IN_WATER);
    assert_eq!(ClearData::ENDING_IN_WATER, 0x04);
    assert_eq!(ClearData::ENDING_REBIRTH, ClearEndKind::REBIRTH);
    assert_eq!(ClearData::ENDING_DOG, ClearEndKind::DOG);
    assert_eq!(ClearData::ENDING_DOG, 0x10);
    assert_eq!(ClearData::ENDING_UFO, ClearEndKind::UFO);
    assert_eq!(ClearData::ENDING_UFO, 0x20);
    assert_eq!(
        ClearData::ENDING_BORN_FROM_A_WISH,
        ClearEndKind::BORN_FROM_A_WISH
    );
}
