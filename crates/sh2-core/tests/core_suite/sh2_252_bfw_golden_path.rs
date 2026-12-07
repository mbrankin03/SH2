//! Automated headless golden-path & binary-parity verification for *Born from a Wish*
//! (`Stages 53..=58`, Jira `SH2-252`).
//!
//! Walks Maria from Stage 53 (`Heaven's Night`) through Stage 58 (`Blue Creek Apartments`) to
//! `GameEnding::BornFromAWish` (`0x40`), verifying:
//! - Zero softlocks and zero swallowed `demo_no` triggers (`99..=105`)
//! - Exact retail `sh2pc.exe` flags (`674, 675, 704, 705, 709, 710, 711, 722, 728, 1698, 2436`)
//! - Exact retail SE IDs (`0x2b17`, `0x2b21`, `0x428d`, `0x428e`, `0x428f`, `0x4291`, `0x4292`,
//!   `0x4293`, `0x4a3b`, `0x4a3c`, `0x03f4`) and voice IDs (`0xeaf1..=0xeaf3`)
//! - Consolidated `WishGravestonePuzzle` (`flags 672..=703`, 4-rotation win check `0x0057328e`)
//! - All 7 `data/demo2/` cutscenes (`BFW_DRAMA_DEMO_CATALOG`), Stage 53/56/58 `stage_hooks`,
//!   Maria `chr2/` weapon asset specs, and `CampaignSaveSnapshot` roundtrip.

use std::path::Path;

use sh2_core::animation::{
    maria_weapon_anm_rel_path, maria_weapon_asset_spec, player_weapon_asset_spec,
    MARIA_WEAPON_ASSET_SPECS,
};
use sh2_core::campaign::{
    eval_room_init_hook, validate_save_data, wish_room_init_door_override, CampaignSaveSnapshot,
    SAVE_FORMAT_VERSION,
};
use sh2_core::combat::WeaponGrip;
use sh2_core::config::{ActionDifficulty, RiddleDifficulty};
use sh2_core::cutscene::{
    find_drama_demo_by_id, find_drama_demo_by_no, sequence_chain_for_demo_no, CutsceneSequenceStep,
    BFW_DRAMA_DEMO_CATALOG,
};
use sh2_core::events::horror_triggers::StageEventDispatcher;
use sh2_core::events::stages_act2::{
    BoardRotation, GravestoneBoard, WishGravestonePuzzle, FLAG_WISH_ACACIA_DOOR_UNLOCKED,
    FLAG_WISH_BIRTHDAY_CARD_FOUND, FLAG_WISH_CANDLE_LIT, FLAG_WISH_ERNEST_LIQUID_DELIVERED,
    FLAG_WISH_GRAVESTONE_SOLVED, ITEM_ACACIA_KEY, ITEM_BIRTHDAY_CARD, ITEM_BLACK_BOARD,
    ITEM_CHINESE_CLEAVER, ITEM_MATCHES, ITEM_RED_BOARD, ITEM_WHITE_BOARD, ITEM_WHITE_LIQUID,
    SE_GRAVESTONE_PLACE_BOARD, SE_GRAVESTONE_SOLVED,
};
use sh2_core::events::sub::{SE_ID_ITEM_GET, SE_ID_MAP_GET};
use sh2_core::events::{Sh2Rng, PROG_KEY_A, PROG_KEY_DOWN, PROG_KEY_RIGHT};
use sh2_core::{PlayableCharacter, ScenarioKind, ScenarioState};

fn tick_prog(state: &mut ScenarioState, down: u32, dt: f32) -> bool {
    state.prog_runner.tick(
        down,
        0,
        dt,
        &mut state.flags,
        &mut state.puzzle_state,
        &mut state.inventory_mgr,
        &mut state.cutaway_overlay,
        RiddleDifficulty::Normal,
    )
}

fn run_to_completion(
    state: &mut ScenarioState,
    stage: u8,
    prog_no: u8,
    completion_flag: u16,
) -> Vec<u32> {
    let mut all_ses = Vec::new();
    state.prog_runner.start(stage, prog_no, completion_flag);
    for step in 0..32 {
        let down = if step == 0 { 0 } else { PROG_KEY_A };
        let running = tick_prog(state, down, 0.016);
        all_ses.extend_from_slice(state.prog_runner.sound_effects());
        if !running {
            return all_ses;
        }
    }
    panic!("Stage {stage} #{prog_no} did not finish within 32 steps (softlock!)");
}

#[test]
fn bfw_golden_path_stage_53_to_58_to_ending() {
    let mut state = ScenarioState::new(ScenarioKind::BornFromAWish);
    assert_eq!(state.character, PlayableCharacter::Maria);
    assert_eq!(state.current_stage, 53);
    assert!(
        state.inventory_mgr.has_item(10),
        "Maria starts with Revolver"
    );
    assert!(
        state.inventory_mgr.has_item(11),
        "Maria starts with Revolver Bullets"
    );
    assert!(
        state.inventory_mgr.has_item(2),
        "Maria starts with First-Aid Kit"
    );

    // 1. Stage 53 #1 (`0x00573ef0`): Heaven's Night intro -> `demo_no 99` (`geki.dds`)
    state.prog_runner.start(53, 1, 668);
    assert!(!tick_prog(&mut state, 0, 0.016));
    assert_eq!(state.prog_runner.take_requested_demo(), Some(99));
    assert!(state.flags.get(668));

    // Stage 53 #2 (`0x005743c0`): Chinese Cleaver pickup (`item 17`)
    let ses = run_to_completion(&mut state, 53, 2, 669);
    assert!(state.inventory_mgr.has_item(ITEM_CHINESE_CLEAVER));
    assert!(ses.contains(&SE_ID_ITEM_GET));
    assert_eq!(
        wish_room_init_door_override(53, 0x0d, &state.flags),
        Some((1, 1))
    );

    // 2. Stage 54 (`Town West / Rosewater Park`, `cc51`)
    assert!(state.progress_wish_stage(54).is_ok());
    assert_eq!(state.stage_name, "Town West / Rosewater Park");

    // 3. Stage 55 (`Baldwin Mansion 1F`, `ma01`)
    assert!(state.progress_wish_stage(55).is_ok());
    assert_eq!(state.stage_name, "Baldwin Mansion 1F");

    // S55 #1: Mansion Map (`add_mapboldwin`, SE `0x2b17`)
    let ses = run_to_completion(&mut state, 55, 1, 670);
    assert!(ses.contains(&SE_ID_MAP_GET));
    // S55 #2/#3: Chimney cutaway (`flag 674`) & question (`flag 675`)
    run_to_completion(&mut state, 55, 2, 0);
    assert!(state.flags.get(674));
    run_to_completion(&mut state, 55, 3, 0);
    assert!(state.flags.get(675));
    // S55 #4/#5: Black Board (`80`) & Red Board (`81`)
    run_to_completion(&mut state, 55, 4, 0);
    run_to_completion(&mut state, 55, 5, 0);
    assert!(state.inventory_mgr.has_item(ITEM_BLACK_BOARD));
    assert!(state.inventory_mgr.has_item(ITEM_RED_BOARD));
    // S55 #7: Lost Book (`add_p_lostbook`, SE `0x428f`)
    let ses = run_to_completion(&mut state, 55, 7, 0);
    assert!(ses.contains(&0x428f));

    // 4. Stage 56 (`Baldwin Mansion 2F / Attic`, `ma61`)
    assert!(state.progress_wish_stage(56).is_ok());
    assert_eq!(state.stage_name, "Baldwin Mansion 2F / Attic");

    // S56 #1/#2: Ernest 2F closed-door dialogues (`demos 100, 101`)
    state.prog_runner.start(56, 1, 671);
    assert!(!tick_prog(&mut state, 0, 0.016));
    assert_eq!(state.prog_runner.take_requested_demo(), Some(100));
    assert!(state.flags.get(2436));

    state.prog_runner.start(56, 2, 0);
    assert!(!tick_prog(&mut state, 0, 0.016));
    assert_eq!(state.prog_runner.take_requested_demo(), Some(101));

    // S56 #3: White Board (`79`) & S56 #8: Encyclopedia (`0x428f`)
    run_to_completion(&mut state, 56, 3, 0);
    assert!(state.inventory_mgr.has_item(ITEM_WHITE_BOARD));
    let ses = run_to_completion(&mut state, 56, 8, 0);
    assert!(ses.contains(&0x428f));

    // S56 #9..#13: Ambient positional SEs (`0x428d`, `0x428e`) & Ernest voices (`0xeaf1..=0xeaf3`)
    state.prog_runner.start(56, 9, 0);
    assert!(!tick_prog(&mut state, 0, 0.016));
    assert_eq!(state.prog_runner.positional_sound_effects()[0].0, 0x428d);
    state.prog_runner.start(56, 10, 0);
    assert!(!tick_prog(&mut state, 0, 0.016));
    assert_eq!(state.prog_runner.positional_sound_effects()[0].0, 0x428e);
    let ses = run_to_completion(&mut state, 56, 11, 0);
    assert!(ses.contains(&0xeaf1));
    state.prog_runner.start(56, 12, 0);
    assert!(!tick_prog(&mut state, 0, 0.016));
    assert!(state.prog_runner.sound_effects().contains(&0xeaf2));
    assert_eq!(state.prog_runner.active_message_id(), Some(56));
    let ses = run_to_completion(&mut state, 56, 13, 0);
    assert!(ses.contains(&0x03f4));
    assert!(ses.contains(&0xeaf3));

    // 5. Return to Stage 55 #6 (`0x00572d40`): Solve Gravestone 3-Board puzzle -> Acacia Key (`82`)
    assert!(state.progress_wish_stage(55).is_ok());
    state.prog_runner.start(55, 6, 0);
    assert!(tick_prog(&mut state, 0, 0.016));
    assert_eq!(state.cutaway_overlay.active_picture(), Some("add_p_teien"));
    // Place White @ Deg0, Black @ Deg0, Red @ Left90 (`0x0057328e` Case 0)
    assert!(tick_prog(&mut state, PROG_KEY_A, 0.016));
    assert!(state
        .prog_runner
        .sound_effects()
        .contains(&SE_GRAVESTONE_PLACE_BOARD));
    assert!(tick_prog(&mut state, PROG_KEY_RIGHT, 0.016));
    assert!(tick_prog(&mut state, PROG_KEY_A, 0.016));
    assert!(tick_prog(&mut state, PROG_KEY_RIGHT | PROG_KEY_DOWN, 0.016));
    assert!(!tick_prog(&mut state, PROG_KEY_A, 0.016));
    assert!(state
        .prog_runner
        .sound_effects()
        .contains(&SE_GRAVESTONE_SOLVED));
    assert!(state.flags.get(FLAG_WISH_GRAVESTONE_SOLVED)); // flag 704
    assert!(state.inventory_mgr.has_item(ITEM_ACACIA_KEY)); // item 82
    assert!(
        state.flags.get(674) && state.flags.get(675),
        "Gravestone word sync must preserve sibling Stage 55 flags 674 (#2) and 675 (#3)"
    );

    // 6. Return to Stage 56: Acacia Key door (`0x4a3b`), Matches, Attic Candle (`0x4293`, `flag 710`), Birthday Card (`84`)
    assert!(state.progress_wish_stage(56).is_ok());
    let ses = run_to_completion(&mut state, 56, 4, FLAG_WISH_ACACIA_DOOR_UNLOCKED as u16);
    assert!(ses.contains(&0x4a3b), "S56 #4 must play SE 0x4a3b (19003)");
    assert!(state.flags.get(705));
    assert!(!state.inventory_mgr.has_item(ITEM_ACACIA_KEY));

    run_to_completion(&mut state, 56, 5, 0);
    assert!(state.inventory_mgr.has_item(ITEM_MATCHES));

    state.prog_runner.start(56, 6, FLAG_WISH_CANDLE_LIT as u16);
    assert!(!tick_prog(&mut state, 0, 0.016));
    assert!(
        state.prog_runner.sound_effects().contains(&0x4293),
        "S56 #6 must play SE 0x4293"
    );
    assert!(state.flags.get(709));
    assert!(state.flags.get(FLAG_WISH_BIRTHDAY_CARD_FOUND)); // flag 710

    let ses = run_to_completion(&mut state, 56, 7, 711);
    assert!(ses.contains(&SE_ID_ITEM_GET));
    assert!(state.flags.get(711));
    assert!(state.inventory_mgr.has_item(ITEM_BIRTHDAY_CARD));

    // Verify Stage 56 `room_init_fn` (`0x00571860`) clears flag 710 once flag 711 is set.
    let mut ht = StageEventDispatcher::new();
    let mut rng = Sh2Rng::new(1);
    eval_room_init_hook(56, 0xcd, &mut state.flags, &mut ht, &mut rng);
    assert!(
        !state.flags.get(710),
        "0x00571860 must clear flag 710 when flag 711 is set"
    );

    // 7. Return to Stage 55 #8/#9: Deliver Birthday Card (`demo 102`, `demo 103`)
    assert!(state.progress_wish_stage(55).is_ok());
    state.prog_runner.start(55, 8, 0);
    assert!(!tick_prog(&mut state, 0, 0.016));
    assert_eq!(state.prog_runner.take_requested_demo(), Some(102));
    assert!(!state.inventory_mgr.has_item(ITEM_BIRTHDAY_CARD));

    state.prog_runner.start(55, 9, 0);
    assert!(!tick_prog(&mut state, 0, 0.016));
    assert_eq!(state.prog_runner.take_requested_demo(), Some(103));

    // 8. Stage 57 (`Baldwin Mansion Basement`, `ma65`)
    assert!(state.progress_wish_stage(57).is_ok());
    assert_eq!(state.stage_name, "Baldwin Mansion Basement");
    run_to_completion(&mut state, 57, 1, 0);

    // 9. Stage 58 (`Blue Creek Apartments`, `ap108`): Map, Gate (`0x4a3c`), White Liquid (`85`)
    assert!(state.progress_wish_stage(58).is_ok());
    assert_eq!(state.stage_name, "Blue Creek Apartments");
    assert_eq!(
        wish_room_init_door_override(58, 0x22, &state.flags),
        Some((0x4e, 1))
    );
    assert_eq!(
        wish_room_init_door_override(58, 0x27, &state.flags),
        Some((0x43, 1))
    );
    assert_eq!(
        wish_room_init_door_override(58, 0x20, &state.flags),
        Some((0x6e, 0))
    );

    let ses = run_to_completion(&mut state, 58, 1, 0);
    assert!(ses.contains(&SE_ID_MAP_GET));
    state.prog_runner.start(58, 2, 0);
    assert!(tick_prog(&mut state, 0, 0.016));
    assert_eq!(state.prog_runner.positional_sound_effects()[0].0, 0x4a3c);
    assert!(!tick_prog(&mut state, PROG_KEY_A, 0.016));
    assert!(state.flags.get(1698));

    run_to_completion(&mut state, 58, 3, 0);
    assert!(state.inventory_mgr.has_item(ITEM_WHITE_LIQUID));

    // 10. Return to Stage 55 #10: Empty Study (`demo 104` `inai.dds`, `flag 722`)
    assert!(state.progress_wish_stage(55).is_ok());
    state.prog_runner.start(55, 10, 0);
    assert!(!tick_prog(&mut state, 0, 0.016));
    assert_eq!(state.prog_runner.take_requested_demo(), Some(104));
    assert!(state.flags.get(FLAG_WISH_ERNEST_LIQUID_DELIVERED)); // flag 722
    assert!(!state.inventory_mgr.has_item(ITEM_WHITE_LIQUID));

    // 11. Final Stage 54 #1: Rosewater Park Ending (`demo 105` -> `end_wish.bik` -> `0x40`)
    assert!(state.progress_wish_stage(54).is_ok());
    state.prog_runner.start(54, 1, 0);
    assert!(!tick_prog(&mut state, 0, 0.016));
    assert_eq!(state.prog_runner.take_requested_demo(), Some(105));
    assert_eq!(state.prog_runner.triggered_ending(), Some(0x40));
    assert!(state.flags.get(728));
    assert_eq!(
        sequence_chain_for_demo_no(105),
        &[
            CutsceneSequenceStep::InEngineDemo { demo_no: 105 },
            CutsceneSequenceStep::FmvMovie {
                movie_id: "end_wish"
            },
            CutsceneSequenceStep::FmvMovie {
                movie_id: "credits"
            },
        ]
    );
}

#[test]
fn bfw_cutscene_catalog_all_seven_demo2_verified() {
    assert_eq!(BFW_DRAMA_DEMO_CATALOG.len(), 7);
    let expected = [
        (
            99u16,
            "geki",
            "data/demo2/geki/geki.dds",
            "bg/th/th09.map",
            60148,
            10usize,
        ),
        (
            100,
            "henjee",
            "data/demo2/henjee/henjee.dds",
            "bg2/ma/ma61.map",
            60149,
            30,
        ),
        (
            101,
            "no_answer",
            "data/demo2/henjee/no_answer.dds",
            "bg2/ma/ma61.map",
            60150,
            2,
        ),
        (
            102,
            "what_amy",
            "data/demo2/what_amy/what_amy.dds",
            "bg2/ma/ma01.map",
            60157,
            43,
        ),
        (
            103,
            "what_amy_ato",
            "data/demo2/what_amy/what_amy_ato.dds",
            "bg2/ma/ma01.map",
            60158,
            4,
        ),
        (
            104,
            "inai",
            "data/demo2/inai/inai.dds",
            "bg2/ma/ma01.map",
            60151,
            25,
        ),
        (
            105,
            "nageru",
            "data/demo2/nageru/nageru.dds",
            "bg/cc/cc51.map",
            60153,
            1,
        ),
    ];

    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../Silent-Hill-2-Restless-Dreams_Win_EN_Full-Rip/Silent Hill 2");
    for (demo_no, id, dds, map, stream_no, sub_len) in expected {
        let info = find_drama_demo_by_no(demo_no).expect("demo_no in catalog");
        assert_eq!(info.id, id);
        assert_eq!(info.dds_path, dds);
        assert_eq!(info.stage_map_path, map);
        assert_eq!(info.stream_no, stream_no);
        assert_eq!(info.subtitle_windows.len(), sub_len);
        assert_eq!(find_drama_demo_by_id(id).map(|d| d.demo_no), Some(demo_no));
        if root.is_dir() {
            assert!(root.join(dds).is_file(), "missing retail {dds}");
            assert!(
                root.join(info.mes_path).is_file(),
                "missing retail {}",
                info.mes_path
            );
        }
    }
    // Backwards-compatible alias for old id `"gekijou_a"` -> `102` (`what_amy`).
    assert_eq!(
        find_drama_demo_by_id("gekijou_a").map(|d| d.demo_no),
        Some(102)
    );
}

#[test]
fn bfw_gravestone_all_four_rotations_and_maria_assets_and_savepack() {
    // Verify all 4 rotationally-equivalent gravestone solutions (`sh2pc.exe` `0x0057328e`).
    let cases = [
        (
            BoardRotation::Deg0,
            BoardRotation::Deg0,
            BoardRotation::Left90,
        ),
        (
            BoardRotation::Right90,
            BoardRotation::Right90,
            BoardRotation::Deg0,
        ),
        (
            BoardRotation::Deg180,
            BoardRotation::Deg180,
            BoardRotation::Right90,
        ),
        (
            BoardRotation::Left90,
            BoardRotation::Left90,
            BoardRotation::Deg180,
        ),
    ];
    for (w, b, r) in cases {
        let mut s = ScenarioState::new(ScenarioKind::BornFromAWish);
        s.inventory_mgr.item_get_now(ITEM_WHITE_BOARD);
        s.inventory_mgr.item_get_now(ITEM_BLACK_BOARD);
        s.inventory_mgr.item_get_now(ITEM_RED_BOARD);
        let mut p = WishGravestonePuzzle::new();
        assert_eq!(
            p.place_board(
                GravestoneBoard::White,
                w,
                &mut s.flags,
                &mut s.inventory_mgr
            ),
            Some((false, SE_GRAVESTONE_PLACE_BOARD))
        );
        assert_eq!(
            p.place_board(
                GravestoneBoard::Black,
                b,
                &mut s.flags,
                &mut s.inventory_mgr
            ),
            Some((false, SE_GRAVESTONE_PLACE_BOARD))
        );
        assert_eq!(
            p.place_board(GravestoneBoard::Red, r, &mut s.flags, &mut s.inventory_mgr),
            Some((true, SE_GRAVESTONE_SOLVED))
        );
        assert_eq!(WishGravestonePuzzle::from_flags(&s.flags), p);
        assert!(s.flags.get(FLAG_WISH_GRAVESTONE_SOLVED));
        assert!(s.inventory_mgr.has_item(ITEM_ACACIA_KEY));
    }

    // Verify Maria `chr2/` weapon asset descriptors & retail files on disk.
    assert_eq!(MARIA_WEAPON_ASSET_SPECS.len(), 2);
    assert_eq!(
        maria_weapon_anm_rel_path(WeaponGrip::None),
        "data/chr2/mar/xmar_wpnone.anm"
    );
    assert_eq!(
        maria_weapon_anm_rel_path(WeaponGrip::MariaRevolver),
        "data/chr2/mar/xmar_wpcolt.anm"
    );
    assert_eq!(
        maria_weapon_anm_rel_path(WeaponGrip::MariaChineseCleaver),
        "data/chr2/mar/xmar_wpknif.anm"
    );
    assert_eq!(
        maria_weapon_asset_spec(WeaponGrip::MariaRevolver).map(|s| s.model_id),
        Some(0x809)
    );
    assert_eq!(
        player_weapon_asset_spec(WeaponGrip::MariaChineseCleaver).map(|s| s.model_id),
        Some(0x80a)
    );

    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../Silent-Hill-2-Restless-Dreams_Win_EN_Full-Rip/Silent Hill 2");
    if root.is_dir() {
        for rel in [
            "data/chr2/mar/hhh_mar.mdl",
            "data/chr2/mar/xmar_wpnone.anm",
            "data/chr2/mar/xmar_wpcolt.anm",
            "data/chr2/mar/xmar_wpknif.anm",
            "data/chr2/wp/wp_colt.mdl",
            "data/chr2/wp/wp_chinanife.mdl",
        ] {
            assert!(root.join(rel).is_file(), "missing retail Maria asset {rel}");
        }
    }

    // Verify BFaW `savepack` checkpoint binary roundtrip.
    let mut state = ScenarioState::new(ScenarioKind::BornFromAWish);
    assert!(state.progress_wish_stage(55).is_ok());
    state.flags.set(704, true);
    state.flags.set(705, true);
    state.inventory_mgr.item_get_now(ITEM_CHINESE_CLEAVER);
    let snap = CampaignSaveSnapshot {
        scenario: state.scenario,
        stage_id: state.current_stage,
        room_id: state.current_room.clone(),
        player_position: state.player_position.to_array(),
        player_yaw: state.player_yaw,
        action_difficulty: ActionDifficulty::Normal,
        riddle_difficulty: RiddleDifficulty::Normal,
        play_time_secs: 123.5,
        save_count: 1,
        save_version: SAVE_FORMAT_VERSION,
        save_point_name_id: 2,
        secondary_timer_secs: 0.0,
        player_hp: 100.0,
        player_max_hp: 100.0,
        clear_data: Default::default(),
        previous_total_rank: 0,
        spray_pow: 0,
        event_flags_words: state.flags.to_words().to_vec(),
        inventory_items: vec![(10, 1), (ITEM_CHINESE_CLEAVER, 1)],
        thumbnail_rgba: None,
        ending_tracker: sh2_core::endings::EndingPointTracker::default(),
        jms_damage_total: 0.0,
        mar_damage_by_enemy: 0.0,
        mar_damage_by_jms: 0.0,
    };
    let bytes = snap.to_binary_bytes().expect("encode BFaW savepack");
    let decoded = CampaignSaveSnapshot::from_binary_bytes(&bytes).expect("decode BFaW savepack");
    assert!(validate_save_data(&decoded).is_ok());
    assert_eq!(decoded.stage_id, 55);
    assert_eq!(decoded.scenario, ScenarioKind::BornFromAWish);
    assert_eq!(decoded.event_flags_words, state.flags.to_words());
}
