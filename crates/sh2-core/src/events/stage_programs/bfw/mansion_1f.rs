//! *Born from a Wish* Baldwin Mansion 1F (`Stage 55`) bespoke `ev_prog` handlers.
//!
//! Verified 1:1 against retail PC `sh2pc.exe`:
//! - `#2` (`0x00571af0`): Chimney cutaway (`add_p_entotsu`, `0x007db708`) + question `74` -> `flag 674`.
//! - `#3` (`0x00571cd0`): Door/examine question `75` -> `flag 675`.
//! - `#6` (`0x00572d40`): Gravestone 3-Board puzzle (`WishGravestonePuzzle`, `flags 672..=703`,
//!   4-rotation win check `0x0057328e..0x005732d7`, SEs `0x4290`/`0x4291`/`0x4292` -> `flag 704` +
//!   Acacia Key `item 82`).
//! - `#7` (`0x00572420`): Lost Book cutaway (`add_p_lostbook`, `0x007db718`) + SE `0x428f` + msg `80`.
//! - `#8` (`0x00572630`): Birthday Card delivery (`demo_no 102` `what_amy.dds`, post-pose `0x008c4780`,
//!   yaw `PI/4` at `0x0057267e`, `ItemUse(0x54)` at `0x005726c5`).
//! - `#10` (`0x00572830`): Empty study reveal (`demo_no 104` `inai.dds`, sets `flag 722` =
//!   `0x01f7aa38 |= 0x40000` at `0x005728d6`).

use std::f32::consts::FRAC_PI_4;

use crate::cutaway::CutawayOverlayEngine;
use crate::events::stages_act2::{
    BoardRotation, GravestoneBoard, WishGravestonePuzzle, FLAG_WISH_ERNEST_LIQUID_DELIVERED,
    ITEM_BIRTHDAY_CARD, ITEM_WHITE_LIQUID, SE_GRAVESTONE_REMOVE_BOARD,
};
use crate::events::{
    EventFlags, ProgContext, PROG_KEY_A, PROG_KEY_B, PROG_KEY_DOWN, PROG_KEY_LEFT, PROG_KEY_RIGHT,
    PROG_KEY_UP,
};
use crate::inventory::InventoryManager;

use super::super::ProgTickOut;

/// Post-cutscene Maria position after `demo_no 102` (`what_amy.dds`, `sh2pc.exe` `0x008c4780`).
pub const S55_POST_WHAT_AMY_POS: [f32; 3] = [-18738.05, 0.0, 20767.3];
/// Post-cutscene Maria yaw after `demo_no 102` (`sh2pc.exe` `0x0057267e`: `0x3f490fdb` = `PI/4`).
pub const S55_POST_WHAT_AMY_YAW: f32 = FRAC_PI_4;
/// Book page-turn / inspect SE (`sh2pc.exe` `0x0057249f`: `push 0x428f`).
pub const SE_WISH_BOOK_OPEN: u32 = 0x428f;

/// Handles Stage `55` bespoke `ev_prog` coroutines.
///
/// Returns `false` for pure `StaticProgSpec` programs (`#1` Mansion Map, `#4` Black Board,
/// `#5` Red Board, `#9` `demo_no 103`) so `tick_static_prog_spec` executes them 1:1.
pub(super) fn tick(
    p: &mut ProgContext,
    down: u32,
    flags: &mut EventFlags,
    inventory: &mut InventoryManager,
    overlay: &mut CutawayOverlayEngine,
    out: &mut ProgTickOut,
) -> bool {
    let dismissed = (down & (PROG_KEY_A | PROG_KEY_B)) != 0;
    match p.prog_no {
        // Stage 55 #2 (`0x00571af0`): Chimney cutaway (`add_p_entotsu`) + question `74` -> `flag 674`.
        2 => {
            match p.step {
                0 => {
                    p.locked = true;
                    out.player_pickup_anim = Some(0x0065);
                    overlay.set_picture(Some("add_p_entotsu"), flags);
                    p.step = 1;
                    out.finished = false;
                }
                1 => {
                    if dismissed {
                        out.active_message_id = Some(74);
                        p.step = 2;
                    }
                    out.finished = false;
                }
                2 => {
                    if dismissed {
                        out.active_message_id = None;
                        flags.set(674, true);
                        overlay.set_picture(None, flags);
                        p.locked = false;
                        out.finished = true;
                    } else {
                        out.finished = false;
                    }
                }
                _ => {
                    overlay.set_picture(None, flags);
                    p.locked = false;
                    out.finished = true;
                }
            }
            true
        }
        // Stage 55 #3 (`0x00571cd0`): Question `75` (`0x4b`) -> `flag 675` (`0x01f7aa34 |= 8`).
        3 => {
            match p.step {
                0 => {
                    p.locked = true;
                    out.player_pickup_anim = Some(0x0065);
                    out.active_message_id = Some(75);
                    p.step = 1;
                    out.finished = false;
                }
                1 => {
                    if dismissed {
                        out.active_message_id = None;
                        flags.set(675, true);
                        p.locked = false;
                        out.finished = true;
                    } else {
                        out.finished = false;
                    }
                }
                _ => {
                    p.locked = false;
                    out.finished = true;
                }
            }
            true
        }
        // Stage 55 #6 (`0x00572d40`): Baldwin Mansion Garden Gravestone 3-Board puzzle.
        6 => {
            tick_gravestone_puzzle(p, down, flags, inventory, overlay, out);
            true
        }
        // Stage 55 #7 (`0x00572420`): Lost Book cutaway (`add_p_lostbook`) + SE `0x428f` + msg `80`.
        7 => {
            match p.step {
                0 => {
                    p.locked = true;
                    overlay.set_picture(Some("add_p_lostbook"), flags);
                    out.sound_effects.push(SE_WISH_BOOK_OPEN);
                    p.step = 1;
                    out.finished = false;
                }
                1 => {
                    if dismissed {
                        out.active_message_id = Some(80);
                        p.step = 2;
                    }
                    out.finished = false;
                }
                2 => {
                    if dismissed {
                        out.active_message_id = None;
                        overlay.set_picture(None, flags);
                        p.locked = false;
                        out.finished = true;
                    } else {
                        out.finished = false;
                    }
                }
                _ => {
                    overlay.set_picture(None, flags);
                    p.locked = false;
                    out.finished = true;
                }
            }
            true
        }
        // Stage 55 #8 (`0x00572630`): Birthday Card delivery -> `demo_no 102` (`what_amy.dds`)
        // + `ItemUse(0x54)` at `0x005726c5`.
        8 => {
            inventory.item_lose(ITEM_BIRTHDAY_CARD);
            out.requested_demo = Some(102);
            out.requested_demo_post_pose = Some((S55_POST_WHAT_AMY_POS, S55_POST_WHAT_AMY_YAW));
            out.finished = true;
            true
        }
        // Stage 55 #10 (`0x00572830`): Empty study reveal -> `demo_no 104` (`inai.dds`)
        // + `flag 722` (`0x01f7aa38 |= 0x40000` at `0x005728d6`).
        10 => {
            inventory.item_lose(ITEM_WHITE_LIQUID);
            flags.set(FLAG_WISH_ERNEST_LIQUID_DELIVERED, true);
            out.requested_demo = Some(104);
            out.finished = true;
            true
        }
        _ => false,
    }
}

/// Interactive Stage 55 `#6` Baldwin Mansion Gravestone 3-Board puzzle (`sh2pc.exe` `0x00572d40`)
/// backed by [`WishGravestonePuzzle`] (`flags 672..=703`, 4-rotation win check `0x0057328e`,
/// awards Acacia Key `item 82` + sets `flag 704`).
///
/// - `work[0]`: selected board (`0` = White `79`, `1` = Black `80`, `2` = Red `81`).
/// - `work[1]`: pending 90° rotation (`0` = `Deg0`, `1` = `Right90`, `2` = `Deg180`, `3` = `Left90`).
fn tick_gravestone_puzzle(
    p: &mut ProgContext,
    down: u32,
    flags: &mut EventFlags,
    inventory: &mut InventoryManager,
    overlay: &mut CutawayOverlayEngine,
    out: &mut ProgTickOut,
) {
    const BOARDS: [GravestoneBoard; 3] = [
        GravestoneBoard::White,
        GravestoneBoard::Black,
        GravestoneBoard::Red,
    ];
    const ROTS: [BoardRotation; 4] = [
        BoardRotation::Deg0,
        BoardRotation::Right90,
        BoardRotation::Deg180,
        BoardRotation::Left90,
    ];

    match p.step {
        0 => {
            p.locked = true;
            p.work = [0, 0, 0, 0];
            p.restore_pre_consumed_item_for_puzzle(inventory);
            overlay.set_picture(Some("add_p_teien"), flags);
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
                p.work[0] = (p.work[0] + 2) % 3;
            } else if (down & PROG_KEY_RIGHT) != 0 {
                p.work[0] = (p.work[0] + 1) % 3;
            }
            if (down & PROG_KEY_UP) != 0 {
                p.work[1] = (p.work[1] + 1) & 3;
            } else if (down & PROG_KEY_DOWN) != 0 {
                p.work[1] = (p.work[1] + 3) & 3;
            }
            if (down & PROG_KEY_A) != 0 {
                let board = BOARDS[p.work[0].clamp(0, 2) as usize];
                let rot = ROTS[(p.work[1] & 3) as usize];
                let mut puzzle = WishGravestonePuzzle::from_flags(flags);
                if let Some((solved, se_id)) = puzzle.place_board(board, rot, flags, inventory) {
                    out.sound_effects.push(se_id);
                    if solved {
                        overlay.set_picture(None, flags);
                        p.locked = false;
                        out.finished = true;
                        return;
                    }
                    // If all 3 boards were placed in a non-winning orientation (`0x005732ec`),
                    // return all 3 boards in LIFO order (`0x00573430`, SE `0x4290`) so Maria can retry.
                    if puzzle.len() == 3 {
                        while puzzle.pop_board(flags, inventory).is_some() {}
                        out.sound_effects.push(SE_GRAVESTONE_REMOVE_BOARD);
                    }
                    overlay.set_picture(Some("add_p_teien"), flags);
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
