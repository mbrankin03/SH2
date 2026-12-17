//! Regression tests for `SH2-369`: Room 208 (`ap42`) Grandfather Clock puzzle SFX parity
//! (`sh2pc.exe` Stage 7 #5 `0x0059c2e0` & Stage 7 #6 `0x0059a4e0`).

use sh2_core::config::RiddleDifficulty;
use sh2_core::cutaway::CutawayOverlayEngine;
use sh2_core::events::{
    is_clock_solved, step_clock_needles, EventFlags, PuzzleState, StageProgramRunner, PROG_KEY_A,
    PROG_KEY_LEFT, PZ_CLOCK,
};
use sh2_core::inventory::InventoryManager;

#[test]
fn sh2_369_step_clock_needles_returns_turning_bool_and_never_emits_scream_sfx() {
    let mut puzzle = PuzzleState::new();
    puzzle.write_u16(PZ_CLOCK, 0x8970);
    let mut accel = 0.0;

    assert!(!step_clock_needles(&mut puzzle, 0, 0.016, &mut accel));
    assert_eq!(puzzle.read_u16(PZ_CLOCK), 0x8970);

    for _ in 0..16 {
        assert!(step_clock_needles(
            &mut puzzle,
            PROG_KEY_LEFT,
            0.016,
            &mut accel
        ));
    }
    assert_eq!(puzzle.read_u16(PZ_CLOCK), 0x8980);
    assert!(is_clock_solved(&puzzle));
}

#[test]
fn sh2_369_stage7_clock_puzzle_uses_looping_0x3e83_adxt_mute_and_0x426c_unlock() {
    let mut runner = StageProgramRunner::new();
    let mut flags = EventFlags::new();
    flags.set(80, true); // Glass case already unlocked
    let mut puzzle = PuzzleState::new();
    puzzle.write_u16(PZ_CLOCK, 0x897f); // 1 step away from 9:10 (`0x8980`)
    let mut inv = InventoryManager::new();
    let mut overlay = CutawayOverlayEngine::new();

    runner.start(7, 5, 81);

    // Tick 1 (step 0): entry starts looping `0x3e83` muted (`ADXT_SetOutVol(0x3e83, -960)` -> `0.0`).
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
    assert_eq!(runner.looping_se_starts(), &[(0x3e83, 0.0)]);
    assert!(!runner.sound_effects().contains(&0x3e83));

    // Tick 2 (step 1, holding Left): unmutes `0x3e83` (`ADXT_SetOutVol(0x3e83, 0)` -> `1.0`),
    // never emits James scream `0x2b0a`/`0x2b0b`.
    runner.tick(
        0,
        PROG_KEY_LEFT,
        0.016,
        &mut flags,
        &mut puzzle,
        &mut inv,
        &mut overlay,
        RiddleDifficulty::Normal,
    );
    assert_eq!(runner.looping_se_volumes(), &[(0x3e83, 1.0)]);
    assert!(!runner.sound_effects().contains(&0x2b0a));
    assert!(!runner.sound_effects().contains(&0x2b0b));
    assert!(is_clock_solved(&puzzle));

    // Tick 3 (step 1, releasing Left on 9:10): mutes `0x3e83` (`0.0`) and plays unlock click `0x426c`.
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
    assert_eq!(runner.looping_se_volumes(), &[(0x3e83, 0.0)]);
    assert!(runner.sound_effects().contains(&0x426c));
    assert!(!runner.sound_effects().contains(&0x2b1b));

    // Tick 4 (step 1, Confirm/Exit): stops `0x3e83` (`SeStop(0x3e83)`) and requests `DramaDemo #12`.
    runner.tick(
        PROG_KEY_A,
        0,
        0.016,
        &mut flags,
        &mut puzzle,
        &mut inv,
        &mut overlay,
        RiddleDifficulty::Normal,
    );
    assert!(runner.stop_sound_effects().contains(&0x3e83));
    assert!(!runner.sound_effects().contains(&0x2b1b));
    assert_eq!(runner.take_requested_demo(), Some(12));
}
