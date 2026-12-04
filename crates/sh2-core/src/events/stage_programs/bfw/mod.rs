//! *Born from a Wish* (`Stages 53..=58`) `ev_prog` table & bespoke coroutine handlers.
//! All `va`, `demo_no`, `msg_id`, `se_ids`, `flags_set`, `flags_clr`, and `ending_bit`
//! fields are extracted 1:1 from retail `sh2pc.exe` `Stage_Data::ev_prog`.

mod specs;

pub use specs::BFW_SPECS;

use crate::cutaway::CutawayOverlayEngine;
use crate::inventory::InventoryManager;

use super::super::{
    evaluate_baldwin_tombstone_boards, EventFlags, ProgContext, PROG_KEY_A, PROG_KEY_B,
};
use super::ProgTickOut;

/// Bespoke interactive handlers for *Born from a Wish* (`Stages 53..=58`).
pub(super) fn tick_bespoke(
    p: &mut ProgContext,
    down: u32,
    flags: &mut EventFlags,
    inventory: &mut InventoryManager,
    overlay: &mut CutawayOverlayEngine,
    out: &mut ProgTickOut,
) -> bool {
    match (p.stage, p.prog_no) {
        // Stage 53 #1: Born from a Wish start (`s53_wish_start`)
        (53, 1) => {
            inventory.item_get_now(10); // Revolver
            inventory.item_get_now(11); // Revolver bullets x2 boxes
            inventory.item_get_now(11);
            inventory.item_get_now(2); // First-aid kit
            out.finished = true;
            true
        }
        // Stage 53 #2: Born from a Wish Chinese cleaver pickup (`s53_get_cleaver`)
        (53, 2) => {
            inventory.item_get_now(17);
            out.sound_effects.push(0x2b21);
            out.finished = true;
            true
        }
        // Stage 54 #1: Born from a Wish ending (`s54_end_wish`, `0x00573b8b`: `push $0x40; call 0x48d330`)
        (54, 1) => {
            out.triggered_ending = Some(0x40);
            out.finished = true;
            true
        }
        // Stage 55 #1: Baldwin Mansion map pickup (`s55_get_map`)
        (55, 1) => {
            match p.step {
                0 => {
                    p.locked = true;
                    overlay.set_picture(Some("add_mapboldwin"), flags);
                    p.step = 1;
                    out.finished = false;
                }
                1 => {
                    if (down & (PROG_KEY_A | PROG_KEY_B)) != 0 {
                        out.sound_effects.push(0x2b17);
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
        // Stage 55 #4: Baldwin Mansion Black Board pickup (`s55_get_black_board`)
        (55, 4) => {
            inventory.item_get_now(80);
            out.sound_effects.push(0x2b21);
            out.finished = true;
            true
        }
        // Stage 55 #5: Baldwin Mansion Red Board pickup (`s55_get_red_board`)
        (55, 5) => {
            inventory.item_get_now(81);
            out.sound_effects.push(0x2b21);
            out.finished = true;
            true
        }
        // Stage 55 #6: Baldwin Mansion garden tombstone board puzzle (`s55_board_puzzle`)
        (55, 6) => {
            match p.step {
                0 => {
                    p.locked = true;
                    overlay.set_picture(Some("add_p_teien"), flags);
                    p.step = 1;
                    out.finished = false;
                }
                1 => {
                    if (down & (PROG_KEY_A | PROG_KEY_B)) != 0 {
                        overlay.set_picture(None, flags);
                        if !evaluate_baldwin_tombstone_boards(flags, inventory) {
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
        // Stage 55 #8: Give Birthday card to Ernest (`s55_ernest_card`)
        (55, 8) => {
            inventory.item_lose(84);
            out.finished = true;
            true
        }
        // Stage 55 #10: Give White liquid to Ernest (`s55_ernest_liquid`)
        (55, 10) => {
            inventory.item_lose(85);
            out.finished = true;
            true
        }
        // Stage 56 #3: Baldwin Mansion White Board pickup (`s56_get_white_board`)
        (56, 3) => {
            inventory.item_get_now(79);
            out.sound_effects.push(0x2b21);
            out.finished = true;
            true
        }
        // Stage 56 #4: Use Acacia key (`s56_use_acacia_key`)
        (56, 4) => {
            inventory.item_lose(82);
            out.sound_effects.push(11011);
            out.finished = true;
            true
        }
        // Stage 56 #5: Matches pickup (`s56_get_matches`)
        (56, 5) => {
            inventory.item_get_now(83);
            out.sound_effects.push(0x2b21);
            out.finished = true;
            true
        }
        // Stage 56 #6: Light attic candlestick with Matches (`s56_light_candle`)
        (56, 6) => {
            inventory.item_lose(83);
            out.sound_effects.push(21000);
            flags.set(712, true);
            out.finished = true;
            true
        }
        // Stage 56 #7: Birthday card pickup (`s56_birthday_card`)
        (56, 7) => {
            inventory.item_get_now(84);
            out.sound_effects.push(0x2b21);
            out.finished = true;
            true
        }
        // Stage 58 #3: Blue Creek White liquid pickup (`s58_get_white_liquid`)
        (58, 3) => {
            inventory.item_get_now(85);
            out.sound_effects.push(0x2b21);
            out.finished = true;
            true
        }
        _ => false,
    }
}
