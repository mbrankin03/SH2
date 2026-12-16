//! Bespoke `ev_prog` coroutine handlers for Stage 14 (`stg_town_west.c`, Town West & Rosewater Park).
//!
//! Verified 1:1 against retail PC `sh2pc.exe`:
//! - `#4` (`0x00592550`): Blocked Town West boundary turn-back (`msg 90`, `+500.0 mm` along Z).
//! - `#7` (`0x00592710`): Rosewater Park Maria meet (`demo_no = 21` -> `flash.bik` -> `demo_no = 22`,
//!   sets `flag(15)` `ACT1_FLAG_MARIA_ACCOMPANYING` so Maria joins James).
//! - `#15` (`0x00593170`): Night Town Rosewater Park statue dig (`EvSubQuestion(1)` -> `demo_no = 52`
//!   `anahori.dds` on confirm, or cancel without setting completion flag).
//! - `#17` (`0x005948c0`): Night Town buried box bolts (`EvSubItemUse(58, msg 73)` Wrench at `0x594a68`
//!   -> `EvSubItemGet(40, msg 74)` Old Bronze Key at `0x594af7`).

use crate::cutaway::CutawayOverlayEngine;
use crate::events::stages_act1::ACT1_FLAG_MARIA_ACCOMPANYING;
use crate::inventory::InventoryManager;
use crate::locomotion::BOUNDARY_WALKBACK_DISTANCE_MM;

use super::super::super::{EventFlags, ProgContext, PROG_KEY_A, PROG_KEY_B};
use super::super::cutaway_helpers::{tick_cutaway_msg_prog, CutawayMsgSpec};
use super::super::{tick_boundary_walkback_prog, ProgTickOut};

/// Retail PC item ID for the Wrench (`0x3a = 58`, `sh2pc.exe` `0x00594a66`).
pub const TOWN_WEST_ITEM_WRENCH: u8 = 58;

/// Retail PC item ID for the Old Bronze Key (`0x28 = 40`, `sh2pc.exe` `0x00594af5`).
pub const TOWN_WEST_ITEM_OLD_BRONZE_KEY: u8 = 40;

/// Dispatches bespoke Stage 14 (`stg_town_west.c`) `ev_prog` handlers.
pub(super) fn tick_town_west_bespoke(
    p: &mut ProgContext,
    down: u32,
    event_move_finished: bool,
    flags: &mut EventFlags,
    inventory: &mut InventoryManager,
    overlay: &mut CutawayOverlayEngine,
    out: &mut ProgTickOut,
) -> bool {
    match p.prog_no {
        // Stage 14 #2 (`stg_town_west.c`, `sh2pc.exe` `0x00591f90`): Town West map cutaway
        // (`data/pic/out/p_outmapw.tex` at `0x007dccb8`):
        // - `step 0` (`0x00591fbe` -> `0x00591fd0`): lock player, `msg 95` (`0x5f`); Cancel aborts.
        // - `step 1` (`0x00591fe4` -> `0x00592053`): crouch anim `0x4e21`, open `"out_p_outmapw"`.
        // - `step 2` (`0x005920e2`): if `!flag(251) && !flag(1536)`, open Town West map (`map_id = 3`,
        //   `FUN_0049c580(3)` + `FUN_0049e060`, `SE 0x2b17`) -> on close emit `msg 110` (`0x6e`).
        // - Finalize (`0x005921c4..0x005921e5`): set `flag(1536)` (`0x01f7aaa0 |= 0x1`) and
        //   `flag(1530)` (`0x01f7aa9c |= 0x04000000`), unlock player.
        2 => {
            match p.step {
                0 => {
                    p.locked = true;
                    out.active_message_id = Some(95);
                    p.step = 1;
                    out.finished = false;
                }
                1 => {
                    if (down & PROG_KEY_B) != 0 {
                        out.active_message_id = None;
                        p.flag_set = false;
                        p.locked = false;
                        out.finished = true;
                    } else if (down & PROG_KEY_A) != 0 {
                        out.active_message_id = None;
                        out.player_pickup_anim = Some(0x4e21);
                        overlay.set_picture(Some("out_p_outmapw"), flags);
                        p.step = 2;
                        out.finished = false;
                    } else {
                        out.finished = false;
                    }
                }
                2 => {
                    if (down & (PROG_KEY_A | PROG_KEY_B)) != 0 {
                        overlay.set_picture(None, flags);
                        if !flags.get(251) && !flags.get(1536) {
                            out.open_map_id = Some(3);
                            out.sound_effects.push(0x2b17);
                            p.step = 3;
                            out.finished = false;
                        } else {
                            flags.set(1536, true);
                            flags.set(1530, true);
                            p.locked = false;
                            out.finished = true;
                        }
                    } else {
                        out.finished = false;
                    }
                }
                3 => {
                    out.active_message_id = Some(110);
                    p.step = 4;
                    out.finished = false;
                }
                4 => {
                    if (down & (PROG_KEY_A | PROG_KEY_B)) != 0 {
                        out.active_message_id = None;
                        flags.set(1536, true);
                        flags.set(1530, true);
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
        // Stage 14 #4 (`stg_town_west.c`, `sh2pc.exe` `0x00592550`): Blocked Town West boundary.
        // Locks player (`0x5389c0`), stands (`0x53b160(0x65)`), shows message `90` (`0x5a`),
        // smoothly turns around & walks `+500.0 mm` along Z (`0x0062d230` via `0x53b3c0`), unlocks.
        4 => {
            tick_boundary_walkback_prog(
                p,
                down,
                90,
                [0.0, 0.0, BOUNDARY_WALKBACK_DISTANCE_MM],
                false,
                event_move_finished,
                out,
            );
            true
        }
        // Stage 14 #7 (`stg_town_west.c`, `sh2pc.exe` `0x00592710`): Rosewater Park Maria meet.
        // Launches `demo_no = 21` (`mar_deai_c` -> `flash.bik` -> `demo_no = 22` `mar_deai_e`)
        // and raises `flag(15)` (`ACT1_FLAG_MARIA_ACCOMPANYING`) so Maria accompanies James.
        7 => {
            p.locked = true;
            flags.set(ACT1_FLAG_MARIA_ACCOMPANYING, true);
            out.requested_demo = Some(21);
            p.locked = false;
            out.finished = true;
            true
        }
        // Stage 14 #15 (`stg_town_west.c`, `sh2pc.exe` `0x00593170`): Night Town Rosewater Park
        // statue dig (`EvSubQuestion(1)` -> `demo_no = 52` `anahori.dds`).
        15 => {
            match p.step {
                0 => {
                    p.locked = true;
                    out.active_message_id = Some(1);
                    p.step = 1;
                    out.finished = false;
                }
                1 => {
                    if (down & PROG_KEY_A) != 0 {
                        out.active_message_id = None;
                        out.requested_demo = Some(52);
                        p.locked = false;
                        out.finished = true;
                    } else if (down & PROG_KEY_B) != 0 {
                        out.active_message_id = None;
                        p.flag_set = false;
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
        // Stage 14 #17 (`stg_town_west.c`, `sh2pc.exe` `0x005948c0`): Night Town buried box bolts.
        // Shows `data/pic/out/statuebox.tex` (`0x007dcd38`), consumes `Wrench` (`58`, `msg 73` at
        // `0x594a68`), reveals `data/pic/out/statuekey.tex` (`0x007dcd48`), awards `Old bronze key`
        // (`40`, `msg 74` at `0x594af7`), and transitions to `data/pic/out/statuekey2.tex` (`0x007dcd58`).
        17 => {
            match p.step {
                0 => {
                    p.locked = true;
                    // `ACT1_TOWN_WEST_EVENT_LIST[22]` has `consume_item == 1` (`item 58` Wrench),
                    // so `EventEngine::step` pre-consumes it before `ev_prog[17]` starts (`SH2-352`).
                    if !p.was_item_pre_consumed(TOWN_WEST_ITEM_WRENCH)
                        && !inventory.has_item(TOWN_WEST_ITEM_WRENCH)
                    {
                        p.flag_set = false;
                        p.locked = false;
                        out.finished = true;
                        return true;
                    }
                    out.player_pickup_anim = Some(0x4e21);
                    overlay.set_picture(Some("out_statuebox"), flags);
                    inventory.item_lose(TOWN_WEST_ITEM_WRENCH);
                    p.triggered_item_consumed = false;
                    out.active_message_id = Some(73);
                    p.step = 1;
                    out.finished = false;
                }
                1 => {
                    if (down & (PROG_KEY_A | PROG_KEY_B)) != 0 {
                        overlay.set_picture(Some("out_statuekey"), flags);
                        inventory.item_get_now(TOWN_WEST_ITEM_OLD_BRONZE_KEY);
                        out.active_message_id = Some(74);
                        p.step = 2;
                    }
                    out.finished = false;
                }
                2 => {
                    if (down & (PROG_KEY_A | PROG_KEY_B)) != 0 {
                        overlay.set_picture(Some("out_statuekey2"), flags);
                        out.active_message_id = None;
                        overlay.set_picture(None, flags);
                        p.locked = false;
                        out.finished = true;
                    } else {
                        out.finished = false;
                    }
                }
                _ => {
                    out.active_message_id = None;
                    overlay.set_picture(None, flags);
                    p.locked = false;
                    out.finished = true;
                }
            }
            true
        }
        // Stage 14 #18 (`stg_town_west.c`, `sh2pc.exe` `0x005935f0`): Rosewater Park buried box
        // inspect (`EvSubPictureDisplay` `0x004a3600`):
        // - `flag(257)` (`0x1f7aa00 & 0x02`): `"out_statuekey"` + `msg 94` (`0x5e`)
        // - `flag(260)` (`0x1f7aa00 & 0x10`): `"out_statuebox"` + `msg 2`
        // - otherwise: `"out_statuebox"` + `msg 3`
        18 => {
            let (pic, msg) = if flags.get(257) {
                ("out_statuekey", 94)
            } else if flags.get(260) {
                ("out_statuebox", 2)
            } else {
                ("out_statuebox", 3)
            };
            tick_cutaway_msg_prog(
                p,
                down,
                flags,
                inventory,
                overlay,
                out,
                &CutawayMsgSpec {
                    pic,
                    pre_msg: None,
                    cancel_aborts_pre_msg: false,
                    post_msg: Some(msg),
                    pickup_anim: None,
                    pre_item_get: None,
                    complete_flags: &[],
                },
            );
            true
        }
        // Stage 14 #21 (`stg_town_west.c`, `sh2pc.exe` `0x005937b0`): Book of Lost Memories
        // (`EvSubItemGet(0x4a = 74)` at `0x00593808`, cutaway `data/pic/out/p_lostmemory.tex` at
        // `0x007dcc98`, dimmed `msg 11` / `0x0b` at `0x0059390a`).
        21 => {
            tick_cutaway_msg_prog(
                p,
                down,
                flags,
                inventory,
                overlay,
                out,
                &CutawayMsgSpec {
                    pic: "out_p_lostmemory",
                    pre_msg: None,
                    cancel_aborts_pre_msg: false,
                    post_msg: Some(11),
                    pickup_anim: Some(0x0065),
                    pre_item_get: Some(74),
                    complete_flags: &[],
                },
            );
            true
        }
        _ => false,
    }
}
