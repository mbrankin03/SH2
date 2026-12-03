use super::*;

#[test]
fn test_stage4_tables_vas_and_model_list_match_sh2pc() {
    let forest = act1_stage_descriptor(4).expect("Stage 4 Forest descriptor");

    // 22 active entries + sentinel (`0x008e6ff8`)
    assert_eq!(forest.event_list.len(), 23);
    assert!(forest.event_list[22].is_sentinel());
    // 368 bytes `ev_pos` (`0x008e6e88`)
    assert_eq!(forest.ev_pos.len(), 368);

    // All 7 `ev_prog` VAs (`0x008e7438`)
    let expected_vas = [
        (1, 0x0059_f2b0),
        (2, 0x005a_0570),
        (3, 0x0059_f4a0),
        (4, 0x0059_f5c0),
        (5, 0x0059_fac0),
        (6, 0x0059_f6e0),
        (7, 0x0059_fb00),
    ];
    assert_eq!(forest.ev_prog_addrs.len(), 8);
    for (prog_no, va) in expected_vas {
        assert_eq!(StageProgramRunner::resolve_ev_prog_va(4, prog_no), Some(va));
    }
    assert_eq!(StageProgramRunner::resolve_ev_prog_va(4, 0), None);
    assert_eq!(StageProgramRunner::resolve_ev_prog_va(4, 8), None);

    // `ACT1_FOREST_MODEL_LIST` (`0x008e7470`): `0x0300`, `0x0303`, `0x0746` (NG+ chainsaw), `0x055d` (log)
    assert_eq!(forest.model_list.len(), 4);
    assert_eq!(forest.model_list[0].kind as u16, 0x0300);
    assert_eq!(forest.model_list[1].kind as u16, 0x0303);
    assert_eq!(forest.model_list[2].kind as u16, 0x0746);
    assert_eq!(forest.model_list[2].flag_1, 12); // NG+ required
    assert_eq!(forest.model_list[2].flag_0, 38); // hidden once taken
    assert_eq!(forest.model_list[3].kind as u16, 0x055d);
    assert_eq!(forest.model_list[3].flag_1, 12); // NG+ required
    assert_eq!(forest.model_list[3].flag_0, 513);

    // Stage transition targets in `ACT1_FOREST_EVENT_LIST`:
    // [0] `rslt0 = 0x400e2060` -> `(0x60 >> 5) = 3` (Stage 3 Observation Deck `ob01`)
    assert_eq!((forest.event_list[0].rslt0 >> 5) & 0x3f, 3);
    // [10] `rslt0 = 0x40a050a0` -> `(0xa0 >> 5) = 5` (Stage 5 Town East `cb54`)
    assert_eq!((forest.event_list[10].rslt0 >> 5) & 0x3f, 5);
}

#[test]
fn test_stage4_ev_prog_1_well_save_point_handoff() {
    let mut state = ScenarioState::new(ScenarioKind::LetterFromSilentHeaven);
    state.prog_runner.start(4, 1, 0);

    // Step 0: opens `out_p_redpaper` (`data/pic/out/p_redpaper.tex`) and locks player
    assert!(state.prog_runner.tick(
        0,
        0,
        0.016,
        &mut state.flags,
        &mut state.puzzle_state,
        &mut state.inventory_mgr,
        &mut state.cutaway_overlay,
        state.riddle_difficulty,
    ));
    assert!(state.prog_runner.is_player_locked());
    assert_eq!(
        state.cutaway_overlay.active_picture(),
        Some(STG4_WELL_PICTURE)
    );

    // Step 1: confirm opens stage message 0
    assert!(state.prog_runner.tick(
        PROG_KEY_A,
        0,
        0.016,
        &mut state.flags,
        &mut state.puzzle_state,
        &mut state.inventory_mgr,
        &mut state.cutaway_overlay,
        state.riddle_difficulty,
    ));
    assert_eq!(
        state.prog_runner.active_message_id(),
        Some(STG4_MSG_WELL_SAVE)
    );

    // Step 2: dismiss message -> SE 0x2743, flag(5), SavePointSet(2), closes picture, finishes
    assert!(!state.prog_runner.tick(
        PROG_KEY_A,
        0,
        0.016,
        &mut state.flags,
        &mut state.puzzle_state,
        &mut state.inventory_mgr,
        &mut state.cutaway_overlay,
        state.riddle_difficulty,
    ));
    assert_eq!(state.prog_runner.sound_effects(), &[STG4_SE_SAVE_CHIME]);
    assert!(state.flags.get(STG4_FLAG_FIRST_SAVE_EXPLAINED));
    assert_eq!(
        state.prog_runner.take_open_save_point_id(),
        Some(STG4_WELL_SAVE_POINT_ID)
    );
    assert_eq!(state.cutaway_overlay.active_picture(), None);
    assert!(!state.prog_runner.is_player_locked());
}

#[test]
fn test_stage4_ev_prog_2_3_4_angela_and_room_init() {
    let mut state = ScenarioState::new(ScenarioKind::LetterFromSilentHeaven);

    // `EvRoomInit` (`0x0059fb60`) before `flag(36)`: Angela at pre-demo pos, anim `0x0f3d`
    let pre_angela = stage4_eval_room_init_angela(&state.flags).expect("Angela spawns");
    assert_eq!(pre_angela.chara_kind, STG4_CHARA_ANGELA);
    assert_eq!(pre_angela.anim_id, STG4_ANGELA_ANIM_BEFORE_DEMO);
    assert_eq!(pre_angela.position_mm, STG4_ANGELA_POS_BEFORE_DEMO);
    assert!((pre_angela.yaw_rad - STG4_ANGELA_YAW).abs() < 1e-6);

    // `ev_prog[2]` (`0x005a0570`): requests `demo_no = 3` + post-pose, WITHOUT setting `flag(36)`
    // prematurely (so `forest/bgm_114_b.aix` remains active during `haka_agl.dds` playback).
    state.prog_runner.start(4, 2, STG4_FLAG_ANGELA_MET as u16);
    assert!(!state.prog_runner.tick(
        0,
        0,
        0.016,
        &mut state.flags,
        &mut state.puzzle_state,
        &mut state.inventory_mgr,
        &mut state.cutaway_overlay,
        state.riddle_difficulty,
    ));
    assert_eq!(
        state.prog_runner.take_requested_demo(),
        Some(STG4_ANGELA_GRAVE_DEMO_NO)
    );
    assert_eq!(
        state.prog_runner.take_requested_demo_post_pose(),
        Some((STG4_JAMES_POST_DEMO3_POS, STG4_JAMES_DEMO3_YAW))
    );
    assert!(
        !state.flags.get(STG4_FLAG_ANGELA_MET),
        "flag(36) must not be set until demo_no=3 completes"
    );

    // Completing `demo_no = 3` sets `flag(36)` (`0x005a07fe`) and coin-flips `flag(37)` (`0x005a07a0`)
    let mut rng = Sh2Rng::new(0x0000_0001);
    apply_post_demo_stage_flags_with_rng(STG4_ANGELA_GRAVE_DEMO_NO, &mut state.flags, &mut rng);
    assert!(state.flags.get(STG4_FLAG_ANGELA_MET));

    // `EvRoomInit` after `flag(36)`: Angela at post-demo pos, anim `0x0f3e`
    let post_angela = stage4_eval_room_init_angela(&state.flags).expect("Angela spawns");
    assert_eq!(post_angela.anim_id, STG4_ANGELA_ANIM_AFTER_DEMO);
    assert_eq!(post_angela.position_mm, STG4_ANGELA_POS_AFTER_DEMO);

    // `ev_prog[3]` (`0x0059f4a0`) & `ev_prog[4]` (`0x0059f5c0`): `demo_no = 4` + authentic post-poses,
    // and completion re-rolls `flag(37)` via `shRand() & 1` (`0x0059f52e` / `0x0059f64e`).
    state.prog_runner.start(4, 3, 0);
    assert!(!state.prog_runner.tick(
        0,
        0,
        0.016,
        &mut state.flags,
        &mut state.puzzle_state,
        &mut state.inventory_mgr,
        &mut state.cutaway_overlay,
        state.riddle_difficulty,
    ));
    assert_eq!(
        state.prog_runner.take_requested_demo(),
        Some(STG4_ANGELA_TALK_DEMO_NO)
    );
    assert_eq!(
        state.prog_runner.take_requested_demo_post_pose(),
        Some((STG4_JAMES_POST_PROG3_POS, STG4_JAMES_POST_PROG3_YAW))
    );

    state.prog_runner.start(4, 4, 0);
    assert!(!state.prog_runner.tick(
        0,
        0,
        0.016,
        &mut state.flags,
        &mut state.puzzle_state,
        &mut state.inventory_mgr,
        &mut state.cutaway_overlay,
        state.riddle_difficulty,
    ));
    assert_eq!(
        state.prog_runner.take_requested_demo(),
        Some(STG4_ANGELA_TALK_DEMO_NO)
    );
    assert_eq!(
        state.prog_runner.take_requested_demo_post_pose(),
        Some((STG4_JAMES_POST_PROG4_POS, STG4_JAMES_POST_PROG4_YAW))
    );

    // Verify `shRand() & 1` re-roll on `demo_no = 4` completion produces both true & false across seeds
    let mut saw_true = false;
    let mut saw_false = false;
    for _ in 0..32 {
        apply_post_demo_stage_flags_with_rng(STG4_ANGELA_TALK_DEMO_NO, &mut state.flags, &mut rng);
        if state.flags.get(STG4_FLAG_ANGELA_TALK_VARIANT) {
            saw_true = true;
        } else {
            saw_false = true;
        }
    }
    assert!(
        saw_true && saw_false,
        "demo_no=4 must re-roll flag(37) via RNG"
    );

    // Leave Ending mode (`flag(512)`): Angela does not spawn
    state.flags.set(STG4_FLAG_LEAVE_ENDING_REQ, true);
    assert_eq!(stage4_eval_room_init_angela(&state.flags), None);
}

#[test]
fn test_stage4_ev_prog_5_ng_plus_chainsaw_and_sound_after_load() {
    let mut state = ScenarioState::new(ScenarioKind::LetterFromSilentHeaven);

    // Regular New Game (`!flag(12)`): only wind loop `0x2742`, no chainsaw idle `0x4268`
    let (se_2d, se_pos) = stage4_eval_sound_call_after_load(&state.flags);
    assert_eq!(se_2d, vec![STG4_SE_FOREST_WIND]);
    assert!(se_pos.is_empty());

    // NG+ (`flag(12) && !flag(38)`): wind loop `0x2742` + positional chainsaw idle `0x4268`
    state.flags.set(STG4_FLAG_NG_PLUS, true);
    let (se_2d_ng, se_pos_ng) = stage4_eval_sound_call_after_load(&state.flags);
    assert_eq!(se_2d_ng, vec![STG4_SE_FOREST_WIND]);
    assert_eq!(
        se_pos_ng,
        vec![(STG4_SE_CHAINSAW_IDLE, STG4_CHAINSAW_SE_POS)]
    );

    let snap = act1_eval_alltime_and_room(
        Act1StageId::Forest,
        0,
        [0.0; 3],
        0,
        false,
        false,
        Act1VanillaFixesConfig::default(),
        &mut state.flags,
        &state.puzzle_state,
    );
    assert_eq!(
        snap.triggered_sound_effects,
        vec![STG4_SE_FOREST_WIND, STG4_SE_CHAINSAW_IDLE]
    );

    // `ev_prog[5]` (`0x0059fac0`): grants Chainsaw (`0x10`), msg `4`, stops `0x4268`, plays `0x426b`
    state
        .prog_runner
        .start(4, 5, STG4_FLAG_CHAINSAW_TAKEN as u16);
    assert!(state.prog_runner.tick(
        0,
        0,
        0.016,
        &mut state.flags,
        &mut state.puzzle_state,
        &mut state.inventory_mgr,
        &mut state.cutaway_overlay,
        state.riddle_difficulty,
    ));
    assert_eq!(state.inventory_mgr.count(STG4_ITEM_CHAINSAW), 1);
    assert_eq!(
        state.prog_runner.active_message_id(),
        Some(STG4_MSG_GET_CHAINSAW)
    );
    assert_eq!(
        state.prog_runner.stop_sound_effects(),
        &[STG4_SE_CHAINSAW_IDLE]
    );
    assert_eq!(
        state.prog_runner.positional_sound_effects(),
        &[(STG4_SE_CHAINSAW_PICKUP, STG4_CHAINSAW_SE_POS)]
    );

    assert!(!state.prog_runner.tick(
        PROG_KEY_A,
        0,
        0.016,
        &mut state.flags,
        &mut state.puzzle_state,
        &mut state.inventory_mgr,
        &mut state.cutaway_overlay,
        state.riddle_difficulty,
    ));
    assert!(state.flags.get(STG4_FLAG_CHAINSAW_TAKEN));

    // After pickup (`flag(38)`), `EvSoundCallAfterLoad` no longer starts `0x4268`;
    // when `flag(618)` muted, neither `0x2742` nor `0x4268` starts.
    let (se_2d_after, se_pos_after) = stage4_eval_sound_call_after_load(&state.flags);
    assert_eq!(se_2d_after, vec![STG4_SE_FOREST_WIND]);
    assert!(se_pos_after.is_empty());

    state.flags.set(STG4_FLAG_AMBIENT_MUTE, true);
    let (se_2d_muted, se_pos_muted) = stage4_eval_sound_call_after_load(&state.flags);
    assert!(se_2d_muted.is_empty() && se_pos_muted.is_empty());
}

#[test]
fn test_stage4_ev_prog_6_leave_ending_and_prog_7_trial_exit() {
    let mut state = ScenarioState::new(ScenarioKind::LetterFromSilentHeaven);

    // Without `flag(512)`, `ev_prog[6]` does not trigger Leave Ending
    state
        .prog_runner
        .start(4, 6, STG4_FLAG_LEAVE_ENDING_DONE as u16);
    assert!(!state.prog_runner.tick(
        0,
        0,
        0.016,
        &mut state.flags,
        &mut state.puzzle_state,
        &mut state.inventory_mgr,
        &mut state.cutaway_overlay,
        state.riddle_difficulty,
    ));
    assert_eq!(state.prog_runner.take_requested_demo(), None);
    assert!(!state.flags.get(STG4_FLAG_LEAVE_ENDING_DONE));

    // With `flag(512)`, `ev_prog[6]` requests `demo_no = 90`, SEs `0x3f4`/`0xeae1`, ending bit `0x01`
    state.flags.set(STG4_FLAG_LEAVE_ENDING_REQ, true);
    state
        .prog_runner
        .start(4, 6, STG4_FLAG_LEAVE_ENDING_DONE as u16);
    assert!(!state.prog_runner.tick(
        0,
        0,
        0.016,
        &mut state.flags,
        &mut state.puzzle_state,
        &mut state.inventory_mgr,
        &mut state.cutaway_overlay,
        state.riddle_difficulty,
    ));
    assert_eq!(
        state.prog_runner.take_requested_demo(),
        Some(STG4_LEAVE_ENDING_DEMO_NO)
    );
    assert_eq!(
        state.prog_runner.sound_effects(),
        &[STG4_SE_LEAVE_LETTER_A, STG4_SE_LEAVE_LETTER_B]
    );
    assert_eq!(state.prog_runner.take_triggered_ending(), Some(0x01));
    assert!(state.flags.get(STG4_FLAG_LEAVE_ENDING_DONE));

    // `ev_prog[7]` (`0x0059fb00`): plays `0x2744`
    state.prog_runner.start(4, 7, 0);
    assert!(!state.prog_runner.tick(
        0,
        0,
        0.016,
        &mut state.flags,
        &mut state.puzzle_state,
        &mut state.inventory_mgr,
        &mut state.cutaway_overlay,
        state.riddle_difficulty,
    ));
    assert_eq!(
        state.prog_runner.sound_effects(),
        &[STG4_SE_TRIAL_GATE_EXIT]
    );
}
