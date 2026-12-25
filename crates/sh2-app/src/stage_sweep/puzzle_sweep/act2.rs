//! Act 2 interactive puzzle audits across Easy, Normal, Hard, and Extra Riddle difficulties:
//! Delusion 3 Roach Room Keypad, Labyrinth 6 Hanged Men, Lakeview Hotel Lobby Music Box,
//! and Lakeview Hotel 2F Briefcase Word Lock.

use sh2_core::config::{ActionDifficulty, RiddleDifficulty};
use sh2_core::events::stages_act2::riddles_hotel_2f::{
    init_briefcase_drums_if_needed, selected_briefcase_word, turn_briefcase_drum,
    FLAG_BRIEFCASE_UNLOCKED,
};
use sh2_core::events::stages_act2::riddles_hotel_lobby_bar::{
    HotelMusicBoxPuzzle, MusicBoxKind, FLAG_MUSIC_BOX_SOLVED, ITEM_HOTEL_STAIRWAY_KEY,
    ITEM_MUSIC_BOX_CINDERELLA,
};
use sh2_core::events::stages_act2::riddles_labyrinth::{
    hangman_innocent_slot, inspect_hanged_corpse_message, on_enter_hangman_corpse_room,
    pull_hangman_noose, read_hangman_poem_hint, HangmanNooseOutcome,
    FLAG_HANGMAN_WRONG_ROPE_AMBUSH,
};
use sh2_core::events::stages_act2::riddles_prison::{
    RoachKeypadOutcome, RoachKeypadState, FLAG_DELUSION3_BUG_DOOR_LOCKED,
};
use sh2_core::events::{init_new_game, ClearData, EventFlags, PuzzleState, Sh2Rng};
use sh2_core::inventory::InventoryManager;

use super::report::PuzzleAuditEntry;

fn make_state(riddle: RiddleDifficulty, seed: u32) -> (EventFlags, PuzzleState, Sh2Rng) {
    let mut flags = EventFlags::default();
    let mut puzzle = PuzzleState::default();
    let mut rng = Sh2Rng::new(seed);
    let clear = if riddle == RiddleDifficulty::Extra {
        ClearData {
            endings_seen: 0x07,
            cleared_levels: 0x80,
            clear_count: 3,
        }
    } else {
        ClearData::default()
    };
    let req_riddle = if riddle == RiddleDifficulty::Extra {
        RiddleDifficulty::Hard
    } else {
        riddle
    };
    let _ = init_new_game(
        &mut flags,
        &mut puzzle,
        &mut rng,
        req_riddle,
        ActionDifficulty::Normal,
        clear,
    );
    (flags, puzzle, rng)
}

/// Runs all 4 Act 2 puzzle audits for `riddle`.
pub fn audit_act2_puzzles(riddle: RiddleDifficulty) -> Vec<PuzzleAuditEntry> {
    vec![
        audit_roach_room_keypad(riddle),
        audit_labyrinth_hangman(riddle),
        audit_hotel_music_box(riddle),
        audit_hotel_briefcase(riddle),
    ]
}

fn audit_roach_room_keypad(riddle: RiddleDifficulty) -> PuzzleAuditEntry {
    let (mut flags, puzzle, _rng) = make_state(riddle, 0x606);
    flags.set(FLAG_DELUSION3_BUG_DOOR_LOCKED, true);
    let mut keypad = RoachKeypadState::new();
    let mut notes = Vec::new();

    let target = RoachKeypadState::highlighted_buttons(&puzzle);
    let wrong = [target[1], target[0], target[2]];

    let _ = keypad.press_button(wrong[0], &puzzle, &mut flags);
    let _ = keypad.press_button(wrong[1], &puzzle, &mut flags);
    let wrong_out = keypad.press_button(wrong[2], &puzzle, &mut flags);
    let wrong_rejected = matches!(wrong_out, RoachKeypadOutcome::Rejected { .. })
        && flags.get(FLAG_DELUSION3_BUG_DOOR_LOCKED);
    if !wrong_rejected {
        notes.push(format!(
            "wrong permutation {wrong:?} did not reject: {wrong_out:?}"
        ));
    }

    let _ = keypad.press_button(target[0], &puzzle, &mut flags);
    let _ = keypad.press_button(target[1], &puzzle, &mut flags);
    let right_out = keypad.press_button(target[2], &puzzle, &mut flags);
    let solved = matches!(right_out, RoachKeypadOutcome::Unlocked { .. });
    let reward_ok = !flags.get(FLAG_DELUSION3_BUG_DOOR_LOCKED);
    if !solved || !reward_ok {
        notes.push(format!(
            "target {target:?} failed to unlock door: {right_out:?}"
        ));
    }

    PuzzleAuditEntry::new(
        "act2_roach_keypad",
        "Delusion 3 Roach Room Keypad",
        riddle,
        wrong_rejected,
        solved,
        reward_ok,
        6,
        notes,
    )
}

fn audit_labyrinth_hangman(riddle: RiddleDifficulty) -> PuzzleAuditEntry {
    let (mut flags, puzzle, _rng) = make_state(riddle, 0x707);
    let mut notes = Vec::new();

    let (poem_flag, _poem_msg) = read_hangman_poem_hint(riddle, &mut flags);
    let mut inspect_ok = flags.get(poem_flag);
    for slot in 0..6 {
        if inspect_hanged_corpse_message(slot, riddle, &puzzle, &mut flags).is_none() {
            inspect_ok = false;
        }
    }
    if !inspect_ok {
        notes.push("failed to read poem hint or inspect all 6 hanged corpses".to_string());
    }

    let Some(innocent) = hangman_innocent_slot(&puzzle) else {
        notes.push("hangman_innocent_slot returned None".to_string());
        return PuzzleAuditEntry::new(
            "act2_labyrinth_hangman",
            "Labyrinth 6 Hanged Men",
            riddle,
            false,
            false,
            false,
            0,
            notes,
        );
    };
    let guilty = (innocent + 1) % 6;

    let wrong_out = pull_hangman_noose(guilty, &puzzle, &mut flags);
    let ambush_triggered = on_enter_hangman_corpse_room(&mut flags);
    let wrong_rejected = matches!(wrong_out, HangmanNooseOutcome::WrongGuilty { .. })
        && ambush_triggered
        && flags.get(FLAG_HANGMAN_WRONG_ROPE_AMBUSH);
    if !wrong_rejected {
        notes.push("pulling guilty noose did not trigger ambush & reset".to_string());
    }

    let right_out = pull_hangman_noose(innocent, &puzzle, &mut flags);
    let (solved, reward_ok) = match right_out {
        HangmanNooseOutcome::CorrectInnocent { reward_flag, .. } => (true, flags.get(reward_flag)),
        _ => (false, false),
    };
    if !solved || !reward_ok {
        notes.push(format!("innocent slot {innocent} failed: {right_out:?}"));
    }

    PuzzleAuditEntry::new(
        "act2_labyrinth_hangman",
        "Labyrinth 6 Hanged Men",
        riddle,
        wrong_rejected,
        solved && inspect_ok,
        reward_ok,
        8,
        notes,
    )
}

fn audit_hotel_music_box(riddle: RiddleDifficulty) -> PuzzleAuditEntry {
    let (mut flags, _puzzle, _rng) = make_state(riddle, 0x808);
    let mut inv = InventoryManager::new();
    let mut notes = Vec::new();
    inv.give_raw(MusicBoxKind::SnowWhite.item_id(), 1);
    inv.give_raw(MusicBoxKind::LittleMermaid.item_id(), 1);
    inv.give_raw(MusicBoxKind::Cinderella.item_id(), 1);

    let mut mb = HotelMusicBoxPuzzle::new();
    // Wrong test: for Easy (any 3 solves), test with only 2 boxes seated; for Normal/Hard/Extra,
    // test a deliberately reversed order [Cinderella, SnowWhite, LittleMermaid].
    let wrong_rejected = if riddle == RiddleDifficulty::Easy {
        let _ = mb.place_box(0, MusicBoxKind::SnowWhite, &mut flags, &mut inv);
        let _ = mb.place_box(1, MusicBoxKind::LittleMermaid, &mut flags, &mut inv);
        let res = mb.play_melody(riddle, false, &mut flags, &mut inv);
        mb.return_boxes_to_inventory(&mut flags, &mut inv);
        !res.solved && !flags.get(FLAG_MUSIC_BOX_SOLVED)
    } else {
        let _ = mb.place_box(0, MusicBoxKind::Cinderella, &mut flags, &mut inv);
        let _ = mb.place_box(1, MusicBoxKind::SnowWhite, &mut flags, &mut inv);
        let _ = mb.place_box(2, MusicBoxKind::LittleMermaid, &mut flags, &mut inv);
        let res = mb.play_melody(riddle, false, &mut flags, &mut inv);
        mb.return_boxes_to_inventory(&mut flags, &mut inv);
        !res.solved && !flags.get(FLAG_MUSIC_BOX_SOLVED)
    };
    if !wrong_rejected {
        notes.push("wrong music box arrangement unexpectedly solved".to_string());
    }

    let order = match riddle {
        RiddleDifficulty::Easy | RiddleDifficulty::Hard | RiddleDifficulty::Extra => [
            MusicBoxKind::SnowWhite,
            MusicBoxKind::LittleMermaid,
            MusicBoxKind::Cinderella,
        ],
        RiddleDifficulty::Normal => [
            MusicBoxKind::LittleMermaid,
            MusicBoxKind::SnowWhite,
            MusicBoxKind::Cinderella,
        ],
    };
    for (seat, kind) in order.into_iter().enumerate() {
        let _ = mb.place_box(seat, kind, &mut flags, &mut inv);
    }
    let res = mb.play_melody(riddle, false, &mut flags, &mut inv);
    let solved = res.solved && res.bgm_id == Some(34);
    let reward_ok = flags.get(FLAG_MUSIC_BOX_SOLVED) && inv.has_item(ITEM_HOTEL_STAIRWAY_KEY);
    if !solved || !reward_ok {
        notes.push("correct music box order failed to solve or award stairway key".to_string());
    }

    PuzzleAuditEntry::new(
        "act2_hotel_music_box",
        "Lakeview Hotel Lobby Music Box",
        riddle,
        wrong_rejected,
        solved,
        reward_ok,
        7,
        notes,
    )
}

fn audit_hotel_briefcase(riddle: RiddleDifficulty) -> PuzzleAuditEntry {
    let (mut flags, mut puzzle, mut rng) = make_state(riddle, 0x909);
    let mut inv = InventoryManager::new();
    let mut notes = Vec::new();

    init_briefcase_drums_if_needed(&mut flags, &mut puzzle, &mut rng);
    let word = selected_briefcase_word(&flags);
    let wrong_rejected = !flags.get(FLAG_BRIEFCASE_UNLOCKED);
    if !wrong_rejected {
        notes.push("briefcase started unlocked after scramble".to_string());
    }

    // Deterministic drum-by-drum alignment using the canonical BRIEFCASE_TRUNK_DRUMS table
    use sh2_core::events::stages_act2::riddles_hotel_2f::BRIEFCASE_TRUNK_DRUMS;
    use sh2_core::events::PZ_DRUM;
    let mut steps = 0usize;
    let mut solved = false;
    let word_bytes = word.as_bytes();
    for wheel in 0..4 {
        let target_idx = BRIEFCASE_TRUNK_DRUMS[wheel]
            .iter()
            .position(|&c| c == word_bytes[wheel])
            .unwrap_or(0) as u8;
        for _ in 0..8 {
            if (puzzle.raw()[PZ_DRUM + wheel] & 7) == target_idx {
                break;
            }
            if let Some((ok, _)) = turn_briefcase_drum(wheel, 1, &mut flags, &mut puzzle, &mut inv)
            {
                steps += 1;
                if ok {
                    solved = true;
                }
            }
        }
    }

    let reward_ok = flags.get(FLAG_BRIEFCASE_UNLOCKED) && inv.has_item(ITEM_MUSIC_BOX_CINDERELLA);
    if !solved || !reward_ok {
        notes.push(format!(
            "briefcase failed to unlock for word '{word}' (solved={solved}, reward={reward_ok})"
        ));
    }

    PuzzleAuditEntry::new(
        "act2_hotel_briefcase",
        "Lakeview Hotel 2F Briefcase",
        riddle,
        wrong_rejected,
        solved,
        reward_ok,
        steps,
        notes,
    )
}
