//! Act 1 interactive puzzle audits across Easy, Normal, Hard, and Extra Riddle difficulties:
//! Grandfather Clock, 5-Slot Coin Cabinet, W2F Safe Dial, Hospital 3F Corridor Keypad, and
//! Hospital 2F Louise's 4-Lock Box.

use sh2_core::config::{ActionDifficulty, RiddleDifficulty};
use sh2_core::events::{
    format_carbon_box_code, format_wallet_safe_code, init_new_game, is_clock_solved,
    is_coin_desk_solved, place_coin_in_desk, step_clock_needles, step_safe_dial, try_open_safe,
    use_key_on_hospital_box, verify_hospital_box_keypad, verify_hospital_box_wheels,
    verify_hospital_corridor_keypad, ClearData, EventFlags, MessageInsertState, PuzzleState,
    Sh2Rng, PROG_KEY_LEFT, PZ_BOX_CODE, PZ_SAFE_CODE, PZ_WHEEL, PZ_WHEEL_GOAL,
};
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

/// Runs all 5 Act 1 puzzle audits for `riddle`.
pub fn audit_act1_puzzles(riddle: RiddleDifficulty) -> Vec<PuzzleAuditEntry> {
    vec![
        audit_grandfather_clock(riddle),
        audit_coin_cabinet(riddle),
        audit_w2f_safe_dial(riddle),
        audit_hospital_3f_keypad(riddle),
        audit_hospital_2f_box(riddle),
    ]
}

fn audit_grandfather_clock(riddle: RiddleDifficulty) -> PuzzleAuditEntry {
    let (_flags, mut puzzle, _rng) = make_state(riddle, 0x101);
    let mut notes = Vec::new();
    let rejected_initial = !is_clock_solved(&puzzle);
    if !rejected_initial {
        notes.push("initial clock started inside 9:10 solved window".to_string());
    }

    let mut accel = 0.0f32;
    let mut steps = 0usize;
    while !is_clock_solved(&puzzle) && steps < 4000 {
        let turning = step_clock_needles(&mut puzzle, PROG_KEY_LEFT, 1.0 / 60.0, &mut accel);
        if !turning {
            notes.push("step_clock_needles reported not turning while LEFT held".to_string());
            break;
        }
        steps += 1;
    }
    let solved = is_clock_solved(&puzzle);
    if !solved {
        notes.push(format!("clock did not reach 9:10 within {steps} ticks"));
    }

    PuzzleAuditEntry::new(
        "act1_grandfather_clock",
        "Wood Side 208 Grandfather Clock",
        riddle,
        rejected_initial,
        solved,
        solved,
        steps,
        notes,
    )
}

fn audit_coin_cabinet(riddle: RiddleDifficulty) -> PuzzleAuditEntry {
    let (mut flags, _puzzle, _rng) = make_state(riddle, 0x202);
    let mut inv = InventoryManager::new();
    inv.item_get_now(50); // Snake
    inv.item_get_now(51); // Old Man
    inv.item_get_now(52); // Prisoner

    let mut notes = Vec::new();
    // 1. Deliberately wrong placement: Snake(0), OldMan(1), Prisoner(2) is never a solution
    //    for any difficulty (Easy=[2,0,4], Normal=[4,1,2], Hard=[3,1,4], Extra=[2,0,3]).
    let _ = place_coin_in_desk(&mut flags, &mut inv, riddle, 0, 50);
    let _ = place_coin_in_desk(&mut flags, &mut inv, riddle, 1, 51);
    let wrong_res = place_coin_in_desk(&mut flags, &mut inv, riddle, 2, 52);
    let wrong_rejected = wrong_res == Some(false)
        && !is_coin_desk_solved(&flags, riddle)
        && inv.has_item(50)
        && inv.has_item(51)
        && inv.has_item(52);
    if !wrong_rejected {
        notes.push(format!(
            "wrong coin placement did not reject & refund coins (res={wrong_res:?})"
        ));
    }

    // 2. Exact difficulty-specific solution slots (Snake, Old Man, Prisoner)
    let (snake_slot, old_man_slot, prisoner_slot) = match riddle {
        RiddleDifficulty::Easy => (2, 0, 4),
        RiddleDifficulty::Normal => (4, 1, 2),
        RiddleDifficulty::Hard => (3, 1, 4),
        RiddleDifficulty::Extra => (2, 0, 3),
    };
    let _ = place_coin_in_desk(&mut flags, &mut inv, riddle, snake_slot, 50);
    let _ = place_coin_in_desk(&mut flags, &mut inv, riddle, old_man_slot, 51);
    let solve_res = place_coin_in_desk(&mut flags, &mut inv, riddle, prisoner_slot, 52);
    let solved = solve_res == Some(true) && is_coin_desk_solved(&flags, riddle);
    let reward_ok = flags.get(142) && flags.get(112) && inv.has_item(31);
    if !solved {
        notes.push(format!("correct coin placement failed (res={solve_res:?})"));
    }
    if !reward_ok {
        notes.push("missing Lyne house key (31) or flags 142/112 after solve".to_string());
    }

    PuzzleAuditEntry::new(
        "act1_coin_cabinet",
        "Wood Side 105 Coin Cabinet",
        riddle,
        wrong_rejected,
        solved,
        reward_ok,
        6,
        notes,
    )
}

fn audit_w2f_safe_dial(riddle: RiddleDifficulty) -> PuzzleAuditEntry {
    let (mut flags, mut puzzle, _rng) = make_state(riddle, 0x303);
    let mut inv = InventoryManager::new();
    let mut inserts = MessageInsertState::default();
    let mut notes = Vec::new();

    format_wallet_safe_code(&puzzle, riddle, &mut inserts);
    let mut code = [0u8; 4];
    for (i, slot) in code.iter_mut().enumerate() {
        *slot = puzzle.raw()[PZ_SAFE_CODE + i];
    }

    let wrong_rejected = !try_open_safe(&mut flags, &puzzle, &mut inv);
    if !wrong_rejected {
        notes.push("safe opened before dialing combination".to_string());
    }

    // Dial: Right to code[0], Right to code[1], Left to code[2], Right to code[3]
    let turns = [
        (true, code[0]),
        (true, code[1]),
        (false, code[2]),
        (true, code[3]),
    ];
    let mut steps = 0usize;
    for (turn_right, target) in turns {
        let mut found = false;
        for _ in 0..25 {
            let pos = step_safe_dial(&mut flags, &mut puzzle, turn_right);
            steps += 1;
            if pos == target {
                found = true;
                break;
            }
        }
        if !found {
            notes.push(format!("dial never reached target notch {target}"));
        }
    }

    let solved = try_open_safe(&mut flags, &puzzle, &mut inv);
    let reward_ok = flags.get(108) && inv.has_item(5);
    if !solved {
        notes.push("try_open_safe returned false after dialing exact combo".to_string());
    }
    if !reward_ok {
        notes.push("missing flag 108 or Handgun bullets (5) after safe open".to_string());
    }

    PuzzleAuditEntry::new(
        "act1_w2f_safe",
        "Wood Side W2F Safe Dial",
        riddle,
        wrong_rejected,
        solved,
        reward_ok,
        steps,
        notes,
    )
}

fn audit_hospital_3f_keypad(riddle: RiddleDifficulty) -> PuzzleAuditEntry {
    let (mut flags, _puzzle, _rng) = make_state(riddle, 0x404);
    let mut notes = Vec::new();

    let wrong_code = match riddle {
        RiddleDifficulty::Easy | RiddleDifficulty::Normal => 1328,
        RiddleDifficulty::Hard | RiddleDifficulty::Extra => 7335,
    };
    let right_code = match riddle {
        RiddleDifficulty::Easy | RiddleDifficulty::Normal => 7335,
        RiddleDifficulty::Hard | RiddleDifficulty::Extra => 1328,
    };

    let wrong_rejected =
        !verify_hospital_corridor_keypad(&mut flags, riddle, wrong_code) && !flags.get(181);
    if !wrong_rejected {
        notes.push(format!(
            "wrong code {wrong_code} unexpectedly unlocked 3F door"
        ));
    }

    let solved = verify_hospital_corridor_keypad(&mut flags, riddle, right_code);
    let reward_ok = flags.get(181);
    if !solved || !reward_ok {
        notes.push(format!("right code {right_code} failed to unlock flag 181"));
    }

    PuzzleAuditEntry::new(
        "act1_hospital_3f_keypad",
        "Brookhaven 3F Corridor Keypad",
        riddle,
        wrong_rejected,
        solved,
        reward_ok,
        2,
        notes,
    )
}

fn audit_hospital_2f_box(riddle: RiddleDifficulty) -> PuzzleAuditEntry {
    let (mut flags, mut puzzle, mut rng) = make_state(riddle, 0x505);
    let mut inv = InventoryManager::new();
    let mut inserts = MessageInsertState::default();
    let mut notes = Vec::new();

    let _code_str = format_carbon_box_code(&puzzle, &mut inserts);
    let v = puzzle.read_u16(PZ_BOX_CODE);
    let expected = [
        ((v >> 12) & 0x0f) as u8,
        ((v >> 8) & 0x0f) as u8,
        ((v >> 4) & 0x0f) as u8,
        (v & 0x0f) as u8,
    ];
    let wrong_digits = [(expected[0] % 9) + 1, expected[1], expected[2], expected[3]];

    let kp_wrong_rejected = !verify_hospital_box_keypad(&mut flags, &puzzle, wrong_digits);
    // Anti-brute-force wheel check before flag 203 (blood wall read)
    for i in 0..4 {
        puzzle.raw_mut()[PZ_WHEEL + i] = puzzle.raw()[PZ_WHEEL_GOAL + i];
    }
    let wheel_wrong_rejected = !verify_hospital_box_wheels(&mut flags, &mut puzzle, &mut rng);
    let wrong_rejected = kp_wrong_rejected && wheel_wrong_rejected;
    if !wrong_rejected {
        notes.push("box keypad or wheel anti-brute-force failed to reject".to_string());
    }

    // Solve all 4 locks: keypad + wheels (with flag 203) + Purple Bull (35) + Lapis Eye (36)
    let kp_ok = verify_hospital_box_keypad(&mut flags, &puzzle, expected);
    flags.set(203, true);
    for i in 0..4 {
        puzzle.raw_mut()[PZ_WHEEL + i] = puzzle.raw()[PZ_WHEEL_GOAL + i];
    }
    let wheel_ok = verify_hospital_box_wheels(&mut flags, &mut puzzle, &mut rng);
    inv.item_get_now(35);
    inv.item_get_now(36);
    let _ = use_key_on_hospital_box(&mut flags, &mut inv, 35);
    let box_done = use_key_on_hospital_box(&mut flags, &mut inv, 36);

    let solved = kp_ok && wheel_ok && box_done;
    let reward_ok = flags.get(199) && inv.has_item(53);
    if !solved {
        notes.push(format!(
            "box solve failed (kp={kp_ok}, wheel={wheel_ok}, done={box_done})"
        ));
    }
    if !reward_ok {
        notes.push("missing flag 199 or Piece of hair (53)".to_string());
    }

    PuzzleAuditEntry::new(
        "act1_hospital_2f_box",
        "Brookhaven 2F Louise's 4-Lock Box",
        riddle,
        wrong_rejected,
        solved,
        reward_ok,
        6,
        notes,
    )
}
