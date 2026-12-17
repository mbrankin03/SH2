//! Deterministic 1:1 parity tests for `SH2-366` (Blue Creek Room 203 safe dial alignment &
//! Room 209 door note 3-message sequence) and `SH2-367` (`ChizuMain` unowned-area-map Town
//! Overall fallback verification).

use sh2_core::config::RiddleDifficulty;
use sh2_core::events::stage_programs::find_static_prog_spec;
use sh2_core::events::{PROG_KEY_A, PROG_KEY_B};
use sh2_core::{
    CutawayOverlayEngine, EventFlags, InventoryManager, PuzzleState, StageProgramRunner,
};

fn set_safe_dial_pos(flags: &mut EventFlags, pos: u8) {
    for b in 0..5usize {
        flags.set(103 + b, ((pos >> b) & 1) != 0);
    }
}

/// Golden-vector verification of `CutawayOverlayEngine::draw_safe` against `SLUS_202.28`
/// `MemoPictureLayerDrawSafeLock` (`0x002317c0`, `Event/memo.c:588-698`) and `sh2pc.exe`
/// `FUN_00499250` (`0x00499250..0x004994cb`, `.rdata` `0x006ae2f0..0x006ae308`).
#[test]
fn sh2_366_safe_dial_draw_matches_ps2_and_pc_exact_transform() {
    let puzzle = PuzzleState::default();

    // Case 1: pos = 19 -> theta = -(19 + 1) * (TAU / 20) = -TAU (cos = 1, sin = 0).
    // Corners (-80, -64)..(80, 64) with X*0.8 - 14.5, Y - 4.75 ->
    // x in [-78.5, +49.5] (width 128.0 = 2 * 80 * 0.8), y in [-68.75, +59.25] (height 128.0).
    let mut flags = EventFlags::new();
    set_safe_dial_pos(&mut flags, 19);
    let mut overlay = CutawayOverlayEngine::new();
    overlay.set_picture(Some("apt_p_safe_close"), &flags);
    let quads = overlay.evaluate_frame(&flags, &puzzle, 1, 0);
    assert_eq!(quads.len(), 1);
    assert_eq!(quads[0].sheet_name, "apt/p_safe_close2");

    let v = quads[0].vertices;
    let eps = 1e-4;
    assert!((v[0].0 - (-78.5)).abs() < eps, "TL x: {}", v[0].0);
    assert!((v[0].1 - (-68.75)).abs() < eps, "TL y: {}", v[0].1);
    assert!((v[1].0 - 49.5).abs() < eps, "TR x: {}", v[1].0);
    assert!((v[1].1 - (-68.75)).abs() < eps, "TR y: {}", v[1].1);
    assert!((v[2].0 - 49.5).abs() < eps, "BR x: {}", v[2].0);
    assert!((v[2].1 - 59.25).abs() < eps, "BR y: {}", v[2].1);
    assert!((v[3].0 - (-78.5)).abs() < eps, "BL x: {}", v[3].0);
    assert!((v[3].1 - 59.25).abs() < eps, "BL y: {}", v[3].1);

    // UV matches `0x7f0 >> 4` = 127.0 on 128x128 sheet.
    let expected_uv_max = 127.0 / 128.0;
    assert!((v[0].2 - 0.0).abs() < eps);
    assert!((v[0].3 - 0.0).abs() < eps);
    assert!((v[2].2 - expected_uv_max).abs() < eps);
    assert!((v[2].3 - expected_uv_max).abs() < eps);

    // Case 2: pos = 4 -> theta = -(4 + 1) * (TAU / 20) = -PI/2 (cos = 0, sin = -1).
    // TL (-80, -64): rx = (-(-64)*(-1))*0.8 - 14.5 = -64*0.8 - 14.5 = -65.7,
    //                ry = (-80)*(-1) - 4.75 = +75.25.
    set_safe_dial_pos(&mut flags, 4);
    let quads_90 = overlay.evaluate_frame(&flags, &puzzle, 1, 0);
    let v90 = quads_90[0].vertices;
    assert!((v90[0].0 - (-65.7)).abs() < eps, "pos=4 TL x: {}", v90[0].0);
    assert!((v90[0].1 - 75.25).abs() < eps, "pos=4 TL y: {}", v90[0].1);

    // Case 3: pos = 0 -> theta = -(0 + 1) * (TAU / 20) = -18 deg (NOT 0 deg!).
    set_safe_dial_pos(&mut flags, 0);
    let quads_0 = overlay.evaluate_frame(&flags, &puzzle, 1, 0);
    let theta0 = -(std::f32::consts::TAU / 20.0);
    let expected_x0 = (-80.0 * theta0.cos() - (-64.0) * theta0.sin()) * 0.8 - 14.5;
    let expected_y0 = (-80.0 * theta0.sin() + (-64.0) * theta0.cos()) - 4.75;
    assert!(
        (quads_0[0].vertices[0].0 - expected_x0).abs() < eps,
        "pos=0 must include +1 notch offset (-18 deg)"
    );
    assert!((quads_0[0].vertices[0].1 - expected_y0).abs() < eps);
}

/// Verifies Stage 11 `ev_prog[1]` (`sh2pc.exe` `0x00596a40..0x00596b64`, Blue Creek 2F Room 209
/// door & note):
/// 1. Locks player, sets map mark `flag(1698)`, plays 3D SE `0x4a3c` at `0x008dfa7c`, shows
///    `common_msg[4]`.
/// 2. Confirm or Cancel advances to `stage_apart_w2f_msg[0]` ("There's a note stuck on the door.").
/// 3. Confirm or Cancel advances to `stage_apart_w2f_msg[1]` (full Room 209 note text).
/// 4. Final Confirm or Cancel unlocks player, finishes program, and commits `flag(111)` (Memo).
#[test]
fn sh2_366_blue_creek_room209_note_runs_full_3_message_sequence_and_sets_memo_flag() {
    let spec = find_static_prog_spec(11, 1).expect("Stage 11 prog 1 spec must exist");
    assert!(!spec.clears_flag_set, "Stage 11 #1 must commit flag(111)");
    assert_eq!(spec.va, 0x00596a40);

    let mut runner = StageProgramRunner::new();
    let mut flags = EventFlags::new();
    let mut puzzle = PuzzleState::default();
    let mut inventory = InventoryManager::new();
    let mut overlay = CutawayOverlayEngine::new();

    // Start Stage 11 #1 with retail completion_flag = 111 (`0x006f` from `Event_List`).
    runner.start(11, 1, 111);

    // Tick 0: lock player, set map mark flag(1698), play 3D SE 0x4a3c, display common_msg[4].
    assert!(runner.tick(
        0,
        0,
        1.0 / 60.0,
        &mut flags,
        &mut puzzle,
        &mut inventory,
        &mut overlay,
        RiddleDifficulty::Normal,
    ));
    assert!(runner.is_player_locked());
    assert!(flags.get(1698), "map mark flag(1698) must be set on step 0");
    assert!(!flags.get(111), "memo flag(111) must not be set yet");
    assert_eq!(runner.active_common_message_id(), Some(4));
    assert_eq!(runner.active_message_id(), None);
    assert_eq!(
        runner.positional_sound_effects(),
        &[(0x4a3c, [99_584.99, -500.0, -12_452.445])]
    );
    assert_eq!(
        overlay.active_picture(),
        None,
        "Retail SH2 has no 2D cutaway .tex for Room 209 door note"
    );

    // Idle tick: common_msg[4] remains displayed.
    assert!(runner.tick(
        0,
        0,
        1.0 / 60.0,
        &mut flags,
        &mut puzzle,
        &mut inventory,
        &mut overlay,
        RiddleDifficulty::Normal,
    ));
    assert_eq!(runner.active_common_message_id(), Some(4));

    // Dismiss common_msg[4] (even with Cancel `PROG_KEY_B` — `DAT_01f7ae84` is enemy-damage
    // interrupt, NOT Cancel!): transitions to stage_apart_w2f_msg[0].
    assert!(runner.tick(
        PROG_KEY_B,
        0,
        1.0 / 60.0,
        &mut flags,
        &mut puzzle,
        &mut inventory,
        &mut overlay,
        RiddleDifficulty::Normal,
    ));
    assert_eq!(runner.active_common_message_id(), None);
    assert_eq!(runner.active_message_id(), Some(0));
    assert!(!flags.get(111));

    // Advance stage_apart_w2f_msg[0] -> stage_apart_w2f_msg[1] (actual Room 209 note text).
    assert!(runner.tick(
        PROG_KEY_A,
        0,
        1.0 / 60.0,
        &mut flags,
        &mut puzzle,
        &mut inventory,
        &mut overlay,
        RiddleDifficulty::Normal,
    ));
    assert_eq!(runner.active_message_id(), Some(1));
    assert!(!flags.get(111));

    // Dismiss stage_apart_w2f_msg[1] -> unlocks player, finishes, commits flag(111).
    assert!(!runner.tick(
        PROG_KEY_A,
        0,
        1.0 / 60.0,
        &mut flags,
        &mut puzzle,
        &mut inventory,
        &mut overlay,
        RiddleDifficulty::Normal,
    ));
    assert_eq!(runner.active_message_id(), None);
    assert_eq!(runner.active_common_message_id(), None);
    assert!(!runner.is_player_locked());
    assert!(
        flags.get(111),
        "Room 209 note Memo flag(111) must be committed on completion"
    );
}
