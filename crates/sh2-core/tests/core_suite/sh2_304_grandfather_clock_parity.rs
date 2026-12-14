//! Deterministic 1:1 parity tests for the Wood Side Apartments Room 208 Grandfather Clock puzzle
//! (`SH2-304`, `sh2pc.exe` `FUN_0059a1c0`, `0x0059bff0`, `0x0059c2e0`, `0x0059a4e0`).

use sh2_core::config::RiddleDifficulty;
use sh2_core::cutaway::CutawayOverlayEngine;
use sh2_core::events::stages_act1::ACT1_ITEM_CLOCK_KEY;
use sh2_core::events::{
    is_clock_solved, EventFlags, PuzzleState, StageProgramRunner, PROG_KEY_A, PROG_KEY_B, PZ_CLOCK,
};
use sh2_core::inventory::InventoryManager;
use sh2_core::world::{FLAG_APART_CLOCK_PUSHED, FLAG_APART_CLOCK_SOLVED};

fn quad_tip_center(vertices: &[(f32, f32, f32, f32); 4]) -> (f32, f32) {
    (
        (vertices[0].0 + vertices[1].0) * 0.5,
        (vertices[0].1 + vertices[1].1) * 0.5,
    )
}

#[test]
fn sh2_304_draw_clock_matches_fun_0059a1c0_geometry_order_and_uvs() {
    let flags = EventFlags::default();
    let mut puzzle = PuzzleState::default();
    // 8:00:15 (`8 * 60 * 64 = 30720 = 0x7800`)
    puzzle.write_u16(PZ_CLOCK, 0x7800);

    let mut overlay = CutawayOverlayEngine::new();
    overlay.set_picture(Some("apt_clock_close"), &flags);
    let closed_quads = overlay.evaluate_frame(&flags, &puzzle, 1, 0).to_vec();
    assert_eq!(closed_quads.len(), 4, "FUN_0059a1c0 emits 4 sprites");

    // Painter's order (`z = 3, 4, 5, 6` -> hour, minute, second, center cap).
    // 1. Hour hand (`i = 2`, `z = 3`, `tip = 112`, `ang = 240 deg` = 8 o'clock):
    //    tip (0, -112) rotated by 240 deg -> x = -(-112)*sin(240)*0.8 = -77.6, y = (-112)*cos(240) - 24 = +32.0.
    let (hx, hy) = quad_tip_center(&closed_quads[0].vertices);
    assert!((hx - (-77.595_87)).abs() < 0.05, "hour tip x={hx}");
    assert!((hy - 32.0).abs() < 0.05, "hour tip y={hy}");
    assert!((closed_quads[0].vertices[0].2 - 80.0 / 256.0).abs() < 1e-4);

    // 2. Minute hand (`i = 1`, `z = 4`, `tip = 144`, `ang = 0 deg` = 12 o'clock):
    //    tip (0, -144) -> x = 0.0, y = -168.0.
    let (mx, my) = quad_tip_center(&closed_quads[1].vertices);
    assert!(mx.abs() < 1e-3, "minute tip x={mx}");
    assert!((my - (-168.0)).abs() < 0.05, "minute tip y={my}");
    assert!((closed_quads[1].vertices[0].2 - 32.0 / 256.0).abs() < 1e-4);

    // 3. Second hand (`i = 0`, `z = 5`, `tip = 144`, fixed `ang = PI/2` = 3 o'clock / 15s):
    //    tip (0, -144) -> x = +115.2, y = -24.0.
    let (sx, sy) = quad_tip_center(&closed_quads[2].vertices);
    assert!((sx - 115.2).abs() < 0.05, "second tip x={sx}");
    assert!((sy - (-24.0)).abs() < 0.05, "second tip y={sy}");
    assert!((closed_quads[2].vertices[0].2 - 0.0).abs() < 1e-4);

    // 4. Center cap (`i = 3`, `z = 6`, `tip = 16`, `ang = 0`):
    //    top edge y = -16 - 24 = -40.0.
    let (cx, cy) = quad_tip_center(&closed_quads[3].vertices);
    assert!(cx.abs() < 1e-3, "cap top x={cx}");
    assert!((cy - (-40.0)).abs() < 0.05, "cap top y={cy}");
    assert!((closed_quads[3].vertices[0].2 - 80.0 / 256.0).abs() < 1e-4);
    assert!((closed_quads[3].vertices[0].3 - 128.0 / 256.0).abs() < 1e-4);

    // Open face (`apt_clock_open`, `eax = 1`) uses identical screen geometry and UV rows `4..7`.
    overlay.set_picture(Some("apt_clock_open"), &flags);
    let open_quads = overlay.evaluate_frame(&flags, &puzzle, 1, 0).to_vec();
    assert_eq!(open_quads.len(), 4);
    for k in 0..4 {
        for v in 0..4 {
            assert!((open_quads[k].vertices[v].0 - closed_quads[k].vertices[v].0).abs() < 1e-4);
            assert!((open_quads[k].vertices[v].1 - closed_quads[k].vertices[v].1).abs() < 1e-4);
        }
    }
    // Open UV u0 values: hour=192, minute=144, second=112, cap=192
    assert!((open_quads[0].vertices[0].2 - 192.0 / 256.0).abs() < 1e-4);
    assert!((open_quads[1].vertices[0].2 - 144.0 / 256.0).abs() < 1e-4);
    assert!((open_quads[2].vertices[0].2 - 112.0 / 256.0).abs() < 1e-4);
    assert!((open_quads[3].vertices[0].2 - 192.0 / 256.0).abs() < 1e-4);
}

#[test]
fn sh2_304_clock_key_unlock_never_softlocks_and_no_debug_hud_box() {
    let mut flags = EventFlags::default();
    let mut puzzle = PuzzleState::default();
    puzzle.write_u16(PZ_CLOCK, 0x7800); // 8:00 (unsolved)
    let mut inv = InventoryManager::new();
    inv.item_get_now(ACT1_ITEM_CLOCK_KEY);
    let mut overlay = CutawayOverlayEngine::new();
    let mut runner = StageProgramRunner::new();

    // 1. Use Clock Key on front of clock (`ev[17]` -> Stage 7 #5, `completion_flag = 80`).
    runner.start(7, 5, 80);
    runner.tick(
        0,
        0,
        1.0 / 60.0,
        &mut flags,
        &mut puzzle,
        &mut inv,
        &mut overlay,
        RiddleDifficulty::Normal,
    );
    assert!(!inv.has_item(ACT1_ITEM_CLOCK_KEY), "Clock Key consumed");
    assert!(flags.get(80), "flag(80) unlocked set immediately");
    assert_eq!(overlay.active_picture(), Some("apt_clock_open"));
    assert!(
        runner.active_puzzle_hud(&flags, &puzzle, &inv).is_none(),
        "Stage 7 #5 must not emit leftover CLOCK debug HUD box"
    );

    // 2. Exit without solving (`PROG_KEY_B`) — must NOT clear `flag(80)` (no softlock!).
    runner.tick(
        PROG_KEY_B,
        0,
        1.0 / 60.0,
        &mut flags,
        &mut puzzle,
        &mut inv,
        &mut overlay,
        RiddleDifficulty::Normal,
    );
    assert!(!runner.is_running());
    assert!(
        flags.get(80),
        "flag(80) must remain set after exiting unsolved so ev[16] re-opens puzzle"
    );
    assert!(!flags.get(FLAG_APART_CLOCK_SOLVED));

    // 3. Re-enter via `ev[16]` (Stage 7 #5 without key) and solve at 9:10 (`0x8980`).
    runner.start(7, 5, 0);
    runner.tick(
        0,
        0,
        1.0 / 60.0,
        &mut flags,
        &mut puzzle,
        &mut inv,
        &mut overlay,
        RiddleDifficulty::Normal,
    );
    assert_eq!(overlay.active_picture(), Some("apt_clock_open"));
    puzzle.write_u16(PZ_CLOCK, 0x8980);
    assert!(is_clock_solved(&puzzle));
    runner.tick(
        PROG_KEY_A,
        0,
        1.0 / 60.0,
        &mut flags,
        &mut puzzle,
        &mut inv,
        &mut overlay,
        RiddleDifficulty::Normal,
    );
    assert!(flags.get(FLAG_APART_CLOCK_SOLVED));
}

#[test]
fn sh2_304_clock_side_interaction_has_no_debug_hud_and_steps_msgs_6_13_14() {
    let mut flags = EventFlags::default();
    let mut puzzle = PuzzleState::default();
    puzzle.write_u16(PZ_CLOCK, 0x7800); // Unsolved
    let mut inv = InventoryManager::new();
    let mut overlay = CutawayOverlayEngine::new();
    let mut runner = StageProgramRunner::new();

    // Side of clock (`ev[22]` -> Stage 7 #6, `0x0059a4e0`): msg 6 -> msg 13 -> msg 14 -> exit.
    runner.start(7, 6, 1623);
    runner.tick(
        0,
        0,
        1.0 / 60.0,
        &mut flags,
        &mut puzzle,
        &mut inv,
        &mut overlay,
        RiddleDifficulty::Normal,
    );
    assert_eq!(runner.active_message_id(), Some(6));
    assert!(
        runner.active_puzzle_hud(&flags, &puzzle, &inv).is_none(),
        "Stage 7 #6 must NEVER show CLOCK 08:00 debug box over 'There is writing on the clock.'"
    );

    runner.tick(
        PROG_KEY_A,
        0,
        1.0 / 60.0,
        &mut flags,
        &mut puzzle,
        &mut inv,
        &mut overlay,
        RiddleDifficulty::Normal,
    );
    assert_eq!(runner.active_message_id(), Some(13));

    runner.tick(
        PROG_KEY_A,
        0,
        1.0 / 60.0,
        &mut flags,
        &mut puzzle,
        &mut inv,
        &mut overlay,
        RiddleDifficulty::Normal,
    );
    assert_eq!(runner.active_message_id(), Some(14));

    runner.tick(
        PROG_KEY_A,
        0,
        1.0 / 60.0,
        &mut flags,
        &mut puzzle,
        &mut inv,
        &mut overlay,
        RiddleDifficulty::Normal,
    );
    assert!(!runner.is_running());
    assert!(!flags.get(FLAG_APART_CLOCK_PUSHED));
}
