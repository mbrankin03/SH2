//! Brookhaven Hospital Normal & Otherworld (`Stages 18, 21, 22, 23`) cutaway & map-open `ev_prog`
//! handlers (`sh2pc.exe` verified 1:1, `SH2-317`):
//! - Stage 18 `#2` (`0x00590260`): Doctor's memo with key (`p_doctormemo_key` -> `item 35` -> `p_doctormemo`).
//! - Stage 18 `#3` (`0x00590560`): Doctor's memo re-examine (`p_doctormemo`, `msg 5`).
//! - Stage 18 `#6` (`0x00590720`): Patient chart (`p_patient`, `msg 3`, `msg 2`).
//! - Stage 21 `#5` (`0x0058cd00`): Roof diary (`p_diary`, `msg 0`, `msg 1`, `msg 2`).
//! - Stage 22 `#5` (`0x0058c2e0`): Hospital Garden UFO slides (`ufo_ufoniwa01..04`).
//! - Stage 23 `#3` (`0x0058ae90`): Lobby Historical Society leaflet & key (`p_museuminfo_key` ->
//!   `msg 4` -> `MapOpen(0)` `map_id = 2` + `SE 0x2b17` -> `msg 3` -> `item 39` `msg 2` -> `p_musiuminfo`).

use crate::cutaway::CutawayOverlayEngine;
use crate::inventory::InventoryManager;

use super::super::super::{EventFlags, ProgContext, PROG_KEY_A, PROG_KEY_B};
use super::super::cutaway_helpers::{
    tick_cutaway_msg_prog, tick_two_pic_item_cutaway_prog, tick_ufo_slides_prog, CutawayMsgSpec,
    TwoPicItemCutawaySpec,
};
use super::super::ProgTickOut;

/// Dispatches Brookhaven Hospital (`Stages 18, 21, 22, 23`) cutaway & map-open `ev_prog` handlers.
pub(super) fn tick_hospital_cutaways(
    p: &mut ProgContext,
    down: u32,
    flags: &mut EventFlags,
    inventory: &mut InventoryManager,
    overlay: &mut CutawayOverlayEngine,
    out: &mut ProgTickOut,
) -> bool {
    match (p.stage, p.prog_no) {
        // Stage 18 #2 (`sh2pc.exe` `0x00590260`): 1F Doctor's memo with key (`p_doctormemo.tex`
        // 512x512 backdrop at `0x007c2a18` + `p_doctormemo_key.tex` 128x128 key overlay at
        // `0x007c2a28` -> `EvSubItemGet(0x23 = 35)` at `0x005904b8`).
        (18, 2) => {
            tick_two_pic_item_cutaway_prog(
                p,
                down,
                flags,
                inventory,
                overlay,
                out,
                &TwoPicItemCutawaySpec {
                    pre_msg: Some(4),
                    pickup_anim: Some(0x0065),
                    initial_pic: "hsp_p_doctormemo",
                    after_take_pic: "hsp_p_doctormemo",
                    dimmed_msg: 5,
                    item_get_id: 35,
                    item_get_msg: None,
                    item_use_id: None,
                    mid_pic: None,
                },
            );
            true
        }
        // Stage 18 #3 (`sh2pc.exe` `0x00590560`): 1F Doctor's memo re-examine (`p_doctormemo.tex`
        // at `0x007c2a18`, `anim 0x65`, dimmed `msg 5`).
        (18, 3) => {
            tick_cutaway_msg_prog(
                p,
                down,
                flags,
                inventory,
                overlay,
                out,
                &CutawayMsgSpec {
                    pic: "hsp_p_doctormemo",
                    pre_msg: None,
                    cancel_aborts_pre_msg: false,
                    post_msg: Some(5),
                    pickup_anim: Some(0x0065),
                    pre_item_get: None,
                    complete_flags: &[],
                },
            );
            true
        }
        // Stage 18 #6 (`sh2pc.exe` `0x00590720`): 1F Patient medical record (`p_patient.tex` at
        // `0x007c2b08`, `anim 0x65`, `pre_msg 3`, dimmed `post_msg 2`).
        (18, 6) => {
            tick_cutaway_msg_prog(
                p,
                down,
                flags,
                inventory,
                overlay,
                out,
                &CutawayMsgSpec {
                    pic: "hsp_p_patient",
                    pre_msg: Some(3),
                    cancel_aborts_pre_msg: false,
                    post_msg: Some(2),
                    pickup_anim: Some(0x0065),
                    pre_item_get: None,
                    complete_flags: &[],
                },
            );
            true
        }
        // Stage 21 #5 (`sh2pc.exe` `0x0058cd00`): Hospital Roof diary (`p_diary.tex` at `0x007c2a08`,
        // crouch `0x4e21`, `pre_msg 0` -> cutaway -> dimmed `msg 1` -> `msg 2`).
        (21, 5) => {
            match p.step {
                0 => {
                    p.locked = true;
                    out.player_pickup_anim = Some(0x4e21);
                    out.active_message_id = Some(0);
                    p.step = 1;
                    out.finished = false;
                }
                1 => {
                    if (down & (PROG_KEY_A | PROG_KEY_B)) != 0 {
                        out.active_message_id = None;
                        overlay.set_picture(Some("hsp_p_diary"), flags);
                        p.step = 2;
                    }
                    out.finished = false;
                }
                2 => {
                    if (down & (PROG_KEY_A | PROG_KEY_B)) != 0 {
                        out.active_message_id = Some(1);
                        p.step = 3;
                    }
                    out.finished = false;
                }
                3 => {
                    if (down & (PROG_KEY_A | PROG_KEY_B)) != 0 {
                        out.active_message_id = Some(2);
                        p.step = 4;
                    }
                    out.finished = false;
                }
                4 => {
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
        // Stage 22 #5 (`sh2pc.exe` `0x0058c2e0`): Hospital Garden UFO Blue Gem sighting slides
        // (`data/pic/ufo/ufoniwa01..04.tex` at `0x007d6678..0x007d66a8`).
        (22, 5) => {
            tick_ufo_slides_prog(
                p,
                down,
                flags,
                overlay,
                out,
                [
                    "ufo_ufoniwa01",
                    "ufo_ufoniwa02",
                    "ufo_ufoniwa03",
                    "ufo_ufoniwa04",
                ],
                &[0xeafb, 0x4a49],
            );
            true
        }
        // Stage 23 #3 (`sh2pc.exe` `0x0058ae90`): Otherworld Hospital 1F Lobby leaflet & key:
        // - `0x0058aee3`: open `"hsp_p_musiuminfo"` (512x512 backdrop at `0x007c2ad8`; retail key
        //   sprite `p_museuminfo_key.tex` at `0x007c2ac8` is a 256x128 overlay)
        // - `0x0058b00b`: dimmed `msg 4` -> `FUN_0049c580(0)` (`map_id = 2`, `SE 0x2b17`)
        // - `0x0058b069`: resume `"hsp_p_musiuminfo"`, dimmed `msg 3` -> `EvSubItemGet(0x27 = 39,
        //   msg 2)` (Historical Society Key).
        (23, 3) => {
            match p.step {
                0 => {
                    p.locked = true;
                    out.player_pickup_anim = Some(0x0065);
                    overlay.set_picture(Some("hsp_p_musiuminfo"), flags);
                    p.step = 1;
                    out.finished = false;
                }
                1 => {
                    if (down & (PROG_KEY_A | PROG_KEY_B)) != 0 {
                        out.active_message_id = Some(4);
                        p.step = 2;
                    }
                    out.finished = false;
                }
                2 => {
                    if (down & (PROG_KEY_A | PROG_KEY_B)) != 0 {
                        out.active_message_id = None;
                        overlay.set_picture(None, flags);
                        out.open_map_id = Some(2);
                        out.sound_effects.push(0x2b17);
                        p.step = 3;
                    }
                    out.finished = false;
                }
                3 => {
                    overlay.set_picture(Some("hsp_p_musiuminfo"), flags);
                    out.active_message_id = Some(3);
                    p.step = 4;
                    out.finished = false;
                }
                4 => {
                    if (down & (PROG_KEY_A | PROG_KEY_B)) != 0 {
                        inventory.item_get_now(39);
                        overlay.set_picture(Some("hsp_p_musiuminfo"), flags);
                        out.active_message_id = Some(2);
                        p.step = 5;
                    }
                    out.finished = false;
                }
                5 => {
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
        _ => false,
    }
}
