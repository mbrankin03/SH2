//! Act 1 interactive puzzle `ev_prog` coroutines (`SH2-254`).
//!
//! Covers:
//! - Stage 10 `#2` (`sh2pc.exe` `0x00598a60` / `0x00597cd0`): Blue Creek Room 105 5-Hole Coin Desk
//! - Stage 11 `#7` (`sh2pc.exe` `0x00597930` / `0x005971a0`): Blue Creek Room 203 Safe Dial
//! - Stage 20 `#9` (`sh2pc.exe` `0x0058f100` / `0x0058e430`): Brookhaven 2F Room S14 Louise Box
//! - Stage 20 `#11` (`sh2pc.exe` `0x0058f910` / `0x0058ea40`): Brookhaven 3F Patient Wing Keypad
//! - Stage 25 `#3` (`sh2pc.exe` `0x0058a510` / `0x00589820`): Brookhaven 3F Otherworld Quiz Chest

use crate::config::RiddleDifficulty;
use crate::cutaway::CutawayOverlayEngine;
use crate::events::stages_act1::{
    act1_select_quiz_chest_button, Act1HospitalWingKeypad, Act1LouiseBoxState,
    Act1QuizChestOutcome, ACT1_COMBO_BULL_AND_LAPIS_KEYS, ACT1_FLAG_LOUISE_KEY1_OPEN,
    ACT1_FLAG_LOUISE_KEY2_OPEN, ACT1_ITEM_LAPIS_EYE_KEY, ACT1_ITEM_PURPLE_BULL_KEY,
    ACT1_SE_KEYPAD_BEEP, ACT1_SE_LOUISE_BOX_OPEN, ACT1_SE_LOUISE_KEY1_UNLOCK,
    ACT1_SE_LOUISE_KEY2_UNLOCK, ACT1_SE_LOUISE_KEYPAD_UNLOCK, ACT1_SE_LOUISE_WHEEL_CLICK,
    ACT1_SE_LOUISE_WHEEL_UNLOCK, ACT1_SE_QUIZ_CHEST_UNLOCK, ACT1_SE_QUIZ_GAS_TRAP,
    ACT1_SE_WING_KEYPAD_UNLOCK,
};
use crate::events::{
    place_coin_in_desk, step_safe_dial, try_open_safe, EventFlags, ProgContext, PuzzleState,
    PROG_KEY_A, PROG_KEY_B, PROG_KEY_DOWN, PROG_KEY_LEFT, PROG_KEY_RIGHT, PROG_KEY_UP,
};
use crate::inventory::InventoryManager;

use super::ProgTickOut;

/// Moves a 3x3 keypad cursor (`0..=8`) by D-pad edges.
#[inline]
pub(crate) fn move_grid_3x3(cursor: i32, down: u32) -> i32 {
    let mut row = (cursor.clamp(0, 8)) / 3;
    let mut col = (cursor.clamp(0, 8)) % 3;
    if (down & PROG_KEY_UP) != 0 {
        row = (row + 2) % 3;
    } else if (down & PROG_KEY_DOWN) != 0 {
        row = (row + 1) % 3;
    }
    if (down & PROG_KEY_LEFT) != 0 {
        col = (col + 2) % 3;
    } else if (down & PROG_KEY_RIGHT) != 0 {
        col = (col + 1) % 3;
    }
    row * 3 + col
}

/// Stage 10 `#2`: Blue Creek Room 105 5-Hole Coin Desk (`sh2pc.exe` `0x00598a60` / `0x00597cd0`).
///
/// - `work[0]`: highlighted desk slot (`0..=4`).
/// - `work[1]`: selected coin index (`0` = Snake `50`, `1` = Old Man `51`, `2` = Prisoner `52`).
pub(crate) fn tick_coin_desk(
    p: &mut ProgContext,
    down: u32,
    flags: &mut EventFlags,
    inventory: &mut InventoryManager,
    overlay: &mut CutawayOverlayEngine,
    riddle: RiddleDifficulty,
    out: &mut ProgTickOut,
) {
    const COINS: [u8; 3] = [50, 51, 52];
    match p.step {
        0 => {
            p.locked = true;
            p.work = [0, 0, 0, 0];
            overlay.set_picture(Some("apt_p_desk_coin"), flags);
            p.step = 1;
            out.finished = false;
        }
        1 => {
            if (down & PROG_KEY_B) != 0 {
                overlay.set_picture(None, flags);
                p.flag_set = false;
                p.locked = false;
                out.finished = true;
                return;
            }
            if (down & PROG_KEY_LEFT) != 0 {
                p.work[0] = (p.work[0] + 4) % 5;
            } else if (down & PROG_KEY_RIGHT) != 0 {
                p.work[0] = (p.work[0] + 1) % 5;
            }
            if (down & PROG_KEY_UP) != 0 {
                p.work[1] = (p.work[1] + 2) % 3;
            } else if (down & PROG_KEY_DOWN) != 0 {
                p.work[1] = (p.work[1] + 1) % 3;
            }
            if (down & PROG_KEY_A) != 0 {
                let slot = p.work[0].clamp(0, 4) as usize;
                let coin_id = COINS[(p.work[1].rem_euclid(3)) as usize];
                if let Some(solved) = place_coin_in_desk(flags, inventory, riddle, slot, coin_id) {
                    if solved {
                        overlay.set_picture(None, flags);
                        p.locked = false;
                        out.finished = true;
                        return;
                    }
                }
            }
            out.finished = false;
        }
        _ => {
            overlay.set_picture(None, flags);
            p.locked = false;
            out.finished = true;
        }
    }
}

/// Stage 11 `#7`: Blue Creek Room 203 Safe Dial (`sh2pc.exe` `0x00597930` / `0x005971a0`).
///
/// Left/Right rotates the 20-notch dial (`step_safe_dial`), Confirm attempts to open (`try_open_safe`),
/// and Cancel exits without solving.
pub(crate) fn tick_safe_dial(
    p: &mut ProgContext,
    down: u32,
    flags: &mut EventFlags,
    puzzle: &mut PuzzleState,
    inventory: &mut InventoryManager,
    overlay: &mut CutawayOverlayEngine,
    out: &mut ProgTickOut,
) {
    match p.step {
        0 => {
            p.locked = true;
            overlay.set_picture(Some("apt_p_safe_close"), flags);
            p.step = 1;
            out.finished = false;
        }
        1 => {
            if (down & PROG_KEY_B) != 0 {
                overlay.set_picture(None, flags);
                p.flag_set = false;
                p.locked = false;
                out.finished = true;
                return;
            }
            if (down & PROG_KEY_RIGHT) != 0 {
                step_safe_dial(flags, puzzle, true);
            } else if (down & PROG_KEY_LEFT) != 0 {
                step_safe_dial(flags, puzzle, false);
            }
            if (down & PROG_KEY_A) != 0 && try_open_safe(flags, puzzle, inventory) {
                overlay.set_picture(None, flags);
                p.locked = false;
                out.finished = true;
                return;
            }
            out.finished = false;
        }
        _ => {
            overlay.set_picture(None, flags);
            p.locked = false;
            out.finished = true;
        }
    }
}

/// Stage 20 `#11`: Brookhaven Hospital 3F Patient Wing Keypad (`sh2pc.exe` `0x0058f910` / `0x0058ea40`).
///
/// - `work[0]`: 3x3 grid cursor (`0..=8` -> digits `1..=9`).
/// - `work[1]`: packed 4-digit shift register (4 bits per digit, LSB = oldest).
pub(crate) fn tick_hospital_wing_keypad(
    p: &mut ProgContext,
    down: u32,
    flags: &mut EventFlags,
    riddle: RiddleDifficulty,
    overlay: &mut CutawayOverlayEngine,
    out: &mut ProgTickOut,
) {
    match p.step {
        0 => {
            p.locked = true;
            p.work = [0, 0, 0, 0];
            overlay.set_picture(Some("hsp_p_panel"), flags);
            p.step = 1;
            out.finished = false;
        }
        1 => {
            if (down & PROG_KEY_B) != 0 {
                overlay.set_picture(None, flags);
                p.flag_set = false;
                p.locked = false;
                out.finished = true;
                return;
            }
            p.work[0] = move_grid_3x3(p.work[0], down);
            if (down & PROG_KEY_A) != 0 {
                let packed = p.work[1] as u32;
                let mut kp = Act1HospitalWingKeypad {
                    digits: [
                        (packed & 0x0f) as u8,
                        ((packed >> 4) & 0x0f) as u8,
                        ((packed >> 8) & 0x0f) as u8,
                        ((packed >> 12) & 0x0f) as u8,
                    ],
                };
                let digit = (p.work[0].clamp(0, 8) + 1) as u8;
                out.sound_effects.push(ACT1_SE_KEYPAD_BEEP);
                if let Some(solved) = kp.press_digit(digit, riddle, flags) {
                    p.work[1] = (u32::from(kp.digits[0])
                        | (u32::from(kp.digits[1]) << 4)
                        | (u32::from(kp.digits[2]) << 8)
                        | (u32::from(kp.digits[3]) << 12)) as i32;
                    if solved {
                        overlay.set_picture(None, flags);
                        out.sound_effects.push(ACT1_SE_WING_KEYPAD_UNLOCK);
                        p.locked = false;
                        out.finished = true;
                        return;
                    }
                }
            }
            out.finished = false;
        }
        _ => {
            overlay.set_picture(None, flags);
            p.locked = false;
            out.finished = true;
        }
    }
}

/// Stage 20 `#9`: Brookhaven Hospital 2F Room S14 4-Lock Louise Box
/// (`sh2pc.exe` `0x0058f100` / `0x0058e430`, `SLUS_202.28` `EvProgBoxWithKey` `0x00248cd0`).
///
/// - `work[0]`: mode (`0` = 4-digit keypad, `1` = 4-wheel rotary lock).
/// - `work[1]`: cursor (`0..=8` in keypad mode, `0..=3` in wheel mode).
/// - `work[2]`: packed 4-digit keypad buffer (`0` = unset, `1..=9` = digit).
/// - `work[3]`: next keypad write slot (`0..=3`).
#[allow(clippy::too_many_arguments)]
pub(crate) fn tick_louise_box(
    p: &mut ProgContext,
    down: u32,
    flags: &mut EventFlags,
    puzzle: &mut PuzzleState,
    inventory: &mut InventoryManager,
    overlay: &mut CutawayOverlayEngine,
    out: &mut ProgTickOut,
) {
    let unpack_box = |p: &ProgContext| -> Act1LouiseBoxState {
        let packed = p.work[2] as u32;
        let mut slots = [-1i8; 4];
        for (i, slot) in slots.iter_mut().enumerate() {
            let v = ((packed >> (i * 4)) & 0x0f) as u8;
            if (1..=9).contains(&v) {
                *slot = (v - 1) as i8;
            }
        }
        Act1LouiseBoxState {
            keypad_slots: slots,
            keypad_cursor: (p.work[3].clamp(0, 3)) as usize,
        }
    };
    let pack_box = |p: &mut ProgContext, st: &Act1LouiseBoxState| {
        let mut packed = 0u32;
        for (i, &slot) in st.keypad_slots.iter().enumerate() {
            let v = if slot >= 0 { (slot + 1) as u32 } else { 0 };
            packed |= (v & 0x0f) << (i * 4);
        }
        p.work[2] = packed as i32;
        p.work[3] = (st.keypad_cursor % 4) as i32;
    };

    match p.step {
        0 => {
            p.locked = true;
            p.work = [0, 0, 0, 0];
            overlay.set_picture(Some("hsp_p_box"), flags);
            // Automatically unlock chain key locks if James carries or just used (`consume_item == 1`)
            // Purple Bull (`35`), Lapis Eye (`36`), or Combo (`86`) (`SH2-352`).
            let mut st = Act1LouiseBoxState::new();
            p.with_pre_consumed_item(inventory, |inv| {
                for item_id in [
                    ACT1_COMBO_BULL_AND_LAPIS_KEYS,
                    ACT1_ITEM_PURPLE_BULL_KEY,
                    ACT1_ITEM_LAPIS_EYE_KEY,
                ] {
                    let before_k1 = flags.get(ACT1_FLAG_LOUISE_KEY1_OPEN);
                    let before_k2 = flags.get(ACT1_FLAG_LOUISE_KEY2_OPEN);
                    if st.use_key(item_id, flags, inv) {
                        if !before_k1 && flags.get(ACT1_FLAG_LOUISE_KEY1_OPEN) {
                            out.sound_effects.push(ACT1_SE_LOUISE_KEY1_UNLOCK);
                        }
                        if !before_k2 && flags.get(ACT1_FLAG_LOUISE_KEY2_OPEN) {
                            out.sound_effects.push(ACT1_SE_LOUISE_KEY2_UNLOCK);
                        }
                    }
                }
            });
            p.step = 1;
            out.finished = false;
        }
        1 => {
            let mut st = unpack_box(p);
            if (down & PROG_KEY_B) != 0 {
                // `sh2pc.exe` `0x0058f81f..0x0058f88c`: anti-bruteforce scramble on exit.
                st.on_exit_box(p.timer.to_bits(), puzzle, flags);
                overlay.set_picture(None, flags);
                p.flag_set = false;
                p.locked = false;
                out.finished = true;
                return;
            }
            if (down & (PROG_KEY_UP | PROG_KEY_DOWN)) != 0 {
                p.work[0] ^= 1;
                p.work[1] = 0;
            }
            if p.work[0] == 0 {
                if (down & PROG_KEY_LEFT) != 0 {
                    p.work[1] = (p.work[1] + 8) % 9;
                } else if (down & PROG_KEY_RIGHT) != 0 {
                    p.work[1] = (p.work[1] + 1) % 9;
                }
                if (down & PROG_KEY_A) != 0 {
                    let digit = (p.work[1].clamp(0, 8) + 1) as u8;
                    out.sound_effects.push(ACT1_SE_KEYPAD_BEEP);
                    if st.press_keypad_digit(digit, puzzle, flags) {
                        out.sound_effects.push(ACT1_SE_LOUISE_KEYPAD_UNLOCK);
                    }
                }
            } else {
                if (down & PROG_KEY_LEFT) != 0 {
                    p.work[1] = (p.work[1] + 3) % 4;
                } else if (down & PROG_KEY_RIGHT) != 0 {
                    p.work[1] = (p.work[1] + 1) % 4;
                }
                if (down & PROG_KEY_A) != 0 {
                    let wheel_idx = p.work[1].clamp(0, 3) as usize;
                    out.sound_effects.push(ACT1_SE_LOUISE_WHEEL_CLICK);
                    if st.rotate_wheel(wheel_idx, puzzle, flags) {
                        out.sound_effects.push(ACT1_SE_LOUISE_WHEEL_UNLOCK);
                    }
                }
            }
            pack_box(p, &st);
            if st.all_four_locks_open(flags) && st.claim_piece_of_hair(flags, inventory) {
                out.sound_effects.push(ACT1_SE_LOUISE_BOX_OPEN);
                overlay.set_picture(None, flags);
                p.locked = false;
                out.finished = true;
                return;
            }
            out.finished = false;
        }
        _ => {
            overlay.set_picture(None, flags);
            p.locked = false;
            out.finished = true;
        }
    }
}

/// Stage 25 `#3`: Brookhaven Hospital 3F Otherworld Trick-or-Treat Quiz Chest
/// (`sh2pc.exe` `0x0058a510` / `0x00589820`).
///
/// - `work[0]`: question row (`0..=2` -> Q1..Q3).
/// - `work[1]`: answer column (`0..=2` -> choices `1..=3`).
pub(crate) fn tick_quiz_chest(
    p: &mut ProgContext,
    down: u32,
    flags: &mut EventFlags,
    overlay: &mut CutawayOverlayEngine,
    out: &mut ProgTickOut,
) {
    match p.step {
        0 => {
            p.locked = true;
            p.work = [0, 0, 0, 0];
            overlay.set_picture(Some("hsp_p_quiz"), flags);
            p.step = 1;
            out.finished = false;
        }
        1 => {
            if (down & PROG_KEY_B) != 0 {
                overlay.set_picture(None, flags);
                p.flag_set = false;
                p.locked = false;
                out.finished = true;
                return;
            }
            if (down & PROG_KEY_UP) != 0 {
                p.work[0] = (p.work[0] + 2) % 3;
            } else if (down & PROG_KEY_DOWN) != 0 {
                p.work[0] = (p.work[0] + 1) % 3;
            }
            if (down & PROG_KEY_LEFT) != 0 {
                p.work[1] = (p.work[1] + 2) % 3;
            } else if (down & PROG_KEY_RIGHT) != 0 {
                p.work[1] = (p.work[1] + 1) % 3;
            }
            if (down & PROG_KEY_A) != 0 {
                let question = (p.work[0].clamp(0, 2) + 1) as u8;
                let choice = (p.work[1].clamp(0, 2) + 1) as u8;
                if let Some(outcome) = act1_select_quiz_chest_button(question, choice, flags) {
                    match outcome {
                        Act1QuizChestOutcome::Incomplete => {}
                        Act1QuizChestOutcome::SolvedCorrectly => {
                            out.sound_effects.push(ACT1_SE_QUIZ_CHEST_UNLOCK);
                            overlay.set_picture(None, flags);
                            p.locked = false;
                            out.finished = true;
                            return;
                        }
                        Act1QuizChestOutcome::WrongPoisonSpray => {
                            out.sound_effects.push(ACT1_SE_QUIZ_GAS_TRAP);
                            overlay.set_picture(None, flags);
                            p.locked = false;
                            out.finished = true;
                            return;
                        }
                    }
                }
            }
            out.finished = false;
        }
        _ => {
            overlay.set_picture(None, flags);
            p.locked = false;
            out.finished = true;
        }
    }
}
