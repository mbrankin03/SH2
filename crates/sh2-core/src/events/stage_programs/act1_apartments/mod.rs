//! Act 1 Wood Side & Blue Creek Apartments (`Stages 6..=13`) `ev_prog` table & bespoke coroutine handlers.
//! All `va`, `demo_no`, `msg_id`, `se_ids`, `flags_set`, `flags_clr`, and `ending_bit`
//! fields are extracted 1:1 from retail `sh2pc.exe` `Stage_Data::ev_prog`.

mod blue_creek;
mod wood_side;

pub use blue_creek::BLUE_CREEK_SPECS;
pub use wood_side::WOOD_SIDE_SPECS;

use super::StaticProgSpec;

/// Returns the binary-verified `StaticProgSpec` slice for `stage`.
#[must_use]
pub fn specs_for_stage(stage: u8) -> &'static [StaticProgSpec] {
    match stage {
        6..=9 => WOOD_SIDE_SPECS,
        10..=13 => BLUE_CREEK_SPECS,
        _ => &[],
    }
}

use crate::config::RiddleDifficulty;
use crate::cutaway::CutawayOverlayEngine;
use crate::inventory::InventoryManager;
use crate::world::{PushableObjectKind, FLAG_APART_CLOCK_SOLVED};

use super::super::{
    is_clock_solved, step_clock_needles, EventFlags, ProgContext, PuzzleState, PROG_KEY_A,
    PROG_KEY_B,
};
use super::{puzzles_act1, ProgTickOut};

/// Bespoke interactive handlers for Act 1 Apartments (`Stages 6..=13`).
#[allow(clippy::too_many_arguments)]
pub(super) fn tick_bespoke(
    p: &mut ProgContext,
    down: u32,
    held: u32,
    dt: f32,
    flags: &mut EventFlags,
    puzzle: &mut PuzzleState,
    inventory: &mut InventoryManager,
    overlay: &mut CutawayOverlayEngine,
    riddle: RiddleDifficulty,
    out: &mut ProgTickOut,
) -> bool {
    match (p.stage, p.prog_no) {
        // Stage 7 #1: Wood Side E 2F scream jumpscare (`EvProgAnyoneCry`, `0x0059b1f0`)
        (7, 1) => {
            match p.sub {
                0 => {
                    p.locked = true;
                    p.timer = 0.0;
                    out.sound_effects.push(0x9c49);
                    p.sub = 0x1b;
                    out.finished = false;
                }
                0x1b => {
                    p.timer += dt;
                    if p.timer >= 2.0 {
                        out.active_message_id = Some(0);
                        if (down & (PROG_KEY_A | PROG_KEY_B)) != 0 {
                            out.active_message_id = None;
                            p.sub = 0x0d;
                        }
                    }
                    out.finished = false;
                }
                0x0d => {
                    p.locked = false;
                    out.finished = true;
                }
                _ => out.finished = true,
            }
            true
        }
        // Stage 7 #4: Room 208 closed clock inspection (`s07_clock_time`)
        (7, 4) => {
            match p.step {
                0 => {
                    p.locked = true;
                    p.flag_set = false;
                    overlay.set_picture(Some("apt_clock_close"), flags);
                    out.active_message_id = Some(58);
                    p.step = 1;
                    out.finished = false;
                }
                1 => {
                    if (down & (PROG_KEY_A | PROG_KEY_B)) != 0 {
                        out.active_message_id = None;
                        overlay.set_picture(None, flags);
                        p.locked = false;
                        out.finished = true;
                    } else {
                        out.finished = false;
                    }
                }
                _ => out.finished = true,
            }
            true
        }
        // Stage 7 #5: Use Clock Key on Room 208 clock (`s07_use_clock_key`)
        (7, 5) => {
            p.locked = true;
            inventory.item_lose(28);
            out.sound_effects.push(11033);
            flags.set(71, true);
            p.locked = false;
            out.finished = true;
            true
        }
        // Stage 7 #6: Room 208 open clock hands puzzle (`s07_try_move_clock`, `0x0059a690`)
        (7, 6) => {
            match p.step {
                0 => {
                    p.locked = true;
                    overlay.set_picture(Some("apt_clock_open"), flags);
                    p.timer = 0.0;
                    p.step = 1;
                    out.finished = false;
                }
                1 => {
                    if let Some(se) = step_clock_needles(puzzle, held, dt, &mut p.timer) {
                        out.sound_effects.push(se);
                    }
                    if (down & (PROG_KEY_A | PROG_KEY_B)) != 0 {
                        overlay.set_picture(None, flags);
                        if is_clock_solved(puzzle) {
                            out.sound_effects.push(0x2b1b);
                            flags.set(FLAG_APART_CLOCK_SOLVED, true);
                        } else {
                            p.flag_set = false;
                        }
                        p.locked = false;
                        out.finished = true;
                    } else {
                        out.finished = false;
                    }
                }
                _ => out.finished = true,
            }
            true
        }
        // Stage 7 #7: Push Room 208 Grandfather Clock (`sh2pc.exe` `0x0059a840`, SE `0x4a51` at `0x0059a849`)
        (7, 7) => {
            p.locked = true;
            if PushableObjectKind::Apart208GrandfatherClock.trigger_push(flags) {
                out.sound_effects.push(0x4a51);
            } else {
                p.flag_set = false;
            }
            p.locked = false;
            out.finished = true;
            true
        }
        // Stage 7 #17: Wood Side E 2F Room 206 thud (`EvProgMonkeyKick206`, `0x0059b980`)
        (7, 17) => {
            if !flags.get(69) {
                out.sound_effects.push(0x9c47);
            }
            out.finished = true;
            true
        }
        // Stage 10 #2: Blue Creek Room 105 5-Hole Coin Desk (`0x00598a60` / `0x00597cd0`)
        (10, 2) => {
            puzzles_act1::tick_coin_desk(p, down, flags, inventory, overlay, riddle, out);
            true
        }
        // Stage 11 #7: Blue Creek Room 203 Safe Dial (`0x00597930` / `0x005971a0`)
        (11, 7) => {
            puzzles_act1::tick_safe_dial(p, down, flags, puzzle, inventory, overlay, out);
            true
        }
        _ => false,
    }
}
