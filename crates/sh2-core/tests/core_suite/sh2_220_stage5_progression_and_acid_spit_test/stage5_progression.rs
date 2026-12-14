use super::*;

#[test]
fn sh2_220_saisho_dds_and_concatenated_anm_cls_offsets_match_retail() {
    let Some(data_dir) = retail_data_dir() else {
        return;
    };

    type ActorOffset = (&'static str, u16, u16);
    type SaishoCase = (u32, &'static str, u32, &'static [ActorOffset]);
    let cases: &[SaishoCase] = &[
        (
            STG5_FIRST_BATTLE_DEMO_NO,
            "data/demo/saisho/saisho.dds",
            1434,
            &[
                ("hhh_jms_pos", 0, 0),
                ("i_kakuzai_pos", 0, 0),
                ("i_radio_pos", 0, 0),
                ("scu_pos", 0, 0),
            ],
        ),
        (
            STG5_FIRST_BATTLE_AFTER_DEMO_NO,
            "data/demo/saisho/saisho_c.dds",
            343,
            &[
                ("hhh_jms_pos", 1434, 1434),
                ("i_kakuzai_pos", 1434, 1434),
                ("scu_pos", 1434, 1434),
            ],
        ),
        (
            STG5_FIRST_BATTLE_EXIT_DEMO_NO,
            "data/demo/saisho/saisho_d.dds",
            1102,
            &[("hhh_jms_pos", 1777, 1777), ("i_radio_pos", 1434, 1434)],
        ),
    ];

    for &(demo_no, expected_path, expected_frames, expected_offsets) in cases {
        let info = find_drama_demo_by_no(demo_no as u16).expect("demo in catalog");
        assert_eq!(info.dds_path, expected_path);
        let rel = expected_path.strip_prefix("data/").unwrap();
        let bytes = std::fs::read(data_dir.join(rel)).expect("read retail saisho .dds");
        let parsed = sh2_assets::parse_demo_dds(&bytes).expect("parse saisho .dds");
        assert_eq!(parsed.header.total_frames, expected_frames);
        let player = DramaDemoPlayer::new(*info, parsed, false);
        for &(actor_name, exp_anm, exp_cls) in expected_offsets {
            let actor = player
                .actors
                .iter()
                .find(|a| a.actor_name.eq_ignore_ascii_case(actor_name))
                .unwrap_or_else(|| panic!("missing actor {actor_name} in {expected_path}"));
            assert_eq!(
                actor.anm_frame_offset, exp_anm,
                "{expected_path} {actor_name} anm offset"
            );
            assert_eq!(
                actor.cls_frame_offset, exp_cls,
                "{expected_path} {actor_name} cls offset"
            );
        }
    }
}

#[test]
fn sh2_220_stage5_ev_prog_8_swamp_cutaway_default_and_alt() {
    let mut runner = StageProgramRunner::new();
    let mut flags = EventFlags::new();
    let mut puzzle = PuzzleState::new();
    let mut inv = InventoryManager::new();
    let mut overlay = CutawayOverlayEngine::new();

    // Default state (`!flag(251)`, `!flag(44)`): step 0 opens `out_p_swamp` unobstructed (no msg),
    // step 1 Confirm shows `msg 4`, step 2 Confirm dismisses & closes (`EvSubPictureDisplay` `0x004a3600`).
    runner.start(5, 8, STG5_FLAG_SWAMP_MONUMENT_SEEN as u16);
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
    assert_eq!(overlay.active_picture(), Some(STG5_PIC_SWAMP_DEFAULT));
    assert_eq!(runner.active_message_id(), None);
    assert!(runner.tick(
        PROG_KEY_A,
        0,
        1.0 / 60.0,
        &mut flags,
        &mut puzzle,
        &mut inv,
        &mut overlay,
        RiddleDifficulty::Normal,
    ));
    assert_eq!(runner.active_message_id(), Some(4));
    assert!(!runner.tick(
        PROG_KEY_A,
        0,
        1.0 / 60.0,
        &mut flags,
        &mut puzzle,
        &mut inv,
        &mut overlay,
        RiddleDifficulty::Normal,
    ));
    assert_eq!(overlay.active_picture(), None);
    assert!(flags.get(STG5_FLAG_SWAMP_MONUMENT_SEEN));

    // Alternate state (`flag(251)`, `flag(44)`): `out_p_swamp2` unobstructed -> Confirm shows msg 5 + sets `flag(628)`.
    flags.set(STG5_FLAG_SWAMP_ALT_CONDITION, true);
    runner.start(5, 8, STG5_FLAG_SWAMP_MONUMENT_SEEN as u16);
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
    assert_eq!(overlay.active_picture(), Some(STG5_PIC_SWAMP_ALT));
    assert_eq!(runner.active_message_id(), None);
    assert!(flags.get(STG5_FLAG_SWAMP_ALT_SEEN));
    assert!(runner.tick(
        PROG_KEY_A,
        0,
        1.0 / 60.0,
        &mut flags,
        &mut puzzle,
        &mut inv,
        &mut overlay,
        RiddleDifficulty::Normal,
    ));
    assert_eq!(runner.active_message_id(), Some(5));
}

#[test]
fn sh2_220_stage5_ev_prog_9_and_10_apartment_gate_key_and_unlock() {
    let mut runner = StageProgramRunner::new();
    let mut flags = EventFlags::new();
    let mut puzzle = PuzzleState::new();
    let mut inv = InventoryManager::new();
    let mut overlay = CutawayOverlayEngine::new();

    // Pre-check locked Wood Side gate so `ev_prog[9]` sets the map update bit (`flag(1511)`).
    flags.set(STG5_FLAG_APARTMENT_GATE_CHECKED, true);
    runner.start(5, 9, 45);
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
    assert!(inv.has_item(STG5_ITEM_APARTMENT_GATE_KEY));
    assert!(flags.get(STG5_FLAG_APARTMENT_KEY_MAP_MARK));
    assert_eq!(
        runner.active_message_id(),
        Some(STG5_MSG_APARTMENT_GATE_KEY_GET)
    );
    assert!(runner.sound_effects().contains(&SE_ID_ITEM_GET));
    assert!(!runner.tick(
        PROG_KEY_A,
        0,
        1.0 / 60.0,
        &mut flags,
        &mut puzzle,
        &mut inv,
        &mut overlay,
        RiddleDifficulty::Normal,
    ));
    assert!(flags.get(45));

    // `ev_prog[10]`: consume Apartment Gate Key, emit 3D unlock SE `0x4076`, display msg `0x13`.
    runner.start(5, 10, 46);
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
    assert!(!inv.has_item(STG5_ITEM_APARTMENT_GATE_KEY));
    assert_eq!(
        runner.active_message_id(),
        Some(STG5_MSG_APARTMENT_GATE_UNLOCK)
    );
    assert_eq!(
        runner.positional_sound_effects(),
        &[(STG5_SE_APARTMENT_GATE_UNLOCK, STG5_APARTMENT_GATE_SE_POS)]
    );
    assert!(!runner.tick(
        PROG_KEY_A,
        0,
        1.0 / 60.0,
        &mut flags,
        &mut puzzle,
        &mut inv,
        &mut overlay,
        RiddleDifficulty::Normal,
    ));
    assert!(flags.get(46));
}

#[test]
fn sh2_220_stage5_ev_prog_11_corpse_memos_and_flag_cleanup() {
    let mut runner = StageProgramRunner::new();
    let mut flags = EventFlags::new();
    let mut puzzle = PuzzleState::new();
    let mut inv = InventoryManager::new();
    let mut overlay = CutawayOverlayEngine::new();

    // First corpse memo (`flag(51)`, unread `flag(50) == false`) shows intro `0x1a` then `0x14`.
    flags.set(51, true);
    runner.start(5, 11, 50);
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
    assert_eq!(runner.active_message_id(), Some(0x1a));
    assert!(runner.tick(
        PROG_KEY_A,
        0,
        1.0 / 60.0,
        &mut flags,
        &mut puzzle,
        &mut inv,
        &mut overlay,
        RiddleDifficulty::Normal,
    ));
    assert_eq!(runner.active_message_id(), Some(0x14));
    assert!(!runner.tick(
        PROG_KEY_A,
        0,
        1.0 / 60.0,
        &mut flags,
        &mut puzzle,
        &mut inv,
        &mut overlay,
        RiddleDifficulty::Normal,
    ));
    assert!(!flags.get(51), "ev_prog[11] cleanup must clear flag(51)");
    assert!(flags.get(50));

    // Second branch (`!flag(51)`, `flag(53)` set, none of flags 52/54/56/58/610 set):
    // shows intro `0x1b`, then memo `0x15`, then clears `flag(53)`.
    flags.set(53, true);
    runner.start(5, 11, 52);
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
    assert_eq!(runner.active_message_id(), Some(0x1b));
    assert!(runner.tick(
        PROG_KEY_A,
        0,
        1.0 / 60.0,
        &mut flags,
        &mut puzzle,
        &mut inv,
        &mut overlay,
        RiddleDifficulty::Normal,
    ));
    assert_eq!(runner.active_message_id(), Some(0x15));
    assert!(!runner.tick(
        PROG_KEY_A,
        0,
        1.0 / 60.0,
        &mut flags,
        &mut puzzle,
        &mut inv,
        &mut overlay,
        RiddleDifficulty::Normal,
    ));
    assert!(!flags.get(53), "ev_prog[11] cleanup must clear flag(53)");
    assert!(flags.get(52));

    // Repeat-read branch (`!flag(51)`, `flag(52)` already set): skips `0x1b` and shows `0x15` directly.
    flags.set(53, true);
    runner.start(5, 11, 52);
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
    assert_eq!(runner.active_message_id(), Some(0x15));
    assert!(!runner.tick(
        PROG_KEY_A,
        0,
        1.0 / 60.0,
        &mut flags,
        &mut puzzle,
        &mut inv,
        &mut overlay,
        RiddleDifficulty::Normal,
    ));
    assert!(!flags.get(53));
}
