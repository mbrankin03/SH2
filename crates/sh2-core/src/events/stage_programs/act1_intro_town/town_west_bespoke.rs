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

use crate::events::stages_act1::ACT1_FLAG_MARIA_ACCOMPANYING;
use crate::inventory::InventoryManager;
use crate::locomotion::BOUNDARY_WALKBACK_DISTANCE_MM;

use super::super::super::{EventFlags, ProgContext, PROG_KEY_A, PROG_KEY_B};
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
    out: &mut ProgTickOut,
) -> bool {
    match p.prog_no {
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
        // Consumes `Wrench` (`58`, `msg 73` at `0x594a68`), then awards `Old bronze key` (`40`,
        // `msg 74` at `0x594af7`).
        17 => {
            match p.step {
                0 => {
                    p.locked = true;
                    if !inventory.has_item(TOWN_WEST_ITEM_WRENCH) {
                        p.flag_set = false;
                        p.locked = false;
                        out.finished = true;
                        return true;
                    }
                    inventory.item_lose(TOWN_WEST_ITEM_WRENCH);
                    out.active_message_id = Some(73);
                    p.step = 1;
                    out.finished = false;
                }
                1 => {
                    if (down & (PROG_KEY_A | PROG_KEY_B)) != 0 {
                        inventory.item_get_now(TOWN_WEST_ITEM_OLD_BRONZE_KEY);
                        out.active_message_id = Some(74);
                        p.step = 2;
                    }
                    out.finished = false;
                }
                2 => {
                    if (down & (PROG_KEY_A | PROG_KEY_B)) != 0 {
                        out.active_message_id = None;
                        p.locked = false;
                        out.finished = true;
                    } else {
                        out.finished = false;
                    }
                }
                _ => {
                    out.active_message_id = None;
                    p.locked = false;
                    out.finished = true;
                }
            }
            true
        }
        _ => false,
    }
}
