//! Act 1A Wood Side Apartments Room 208 (`ap42`) wall-writing & clock `ev_prog` handlers.
//!
//! Extracted from `wood_side_handlers.rs` (`AGENTS.md` §2) and verified 1:1 against retail
//! `sh2pc.exe`:
//! - Stage 7 `#1` (`0x00599d90`): Room 208 (`ap42`) wall writing cutaway (`apt_clock_name`, `msg 7`, `msg 8`, `flag 74`).
//! - Stage 7 `#3` (`0x0059bff0`): Room 208 closed clock inspection (`apt_clock_close`, `msg 10`/`11`).
//! - Stage 7 `#4` (`0x0059a4d0`): Retail PC no-op stub (`xor eax, eax; ret`).
//! - Stage 7 `#5` (`0x0059c2e0`): Room 208 use Clock Key (`item 28`) + open clock face (`apt_clock_open`).
//! - Stage 7 `#6` (`0x0059a4e0`): Room 208 clock hands puzzle (`0x88c0..0x8a40`) & push (`demo 12` `tokei`).

use crate::cutaway::CutawayOverlayEngine;
use crate::events::stages_act1::ACT1_ITEM_CLOCK_KEY;
use crate::events::{
    is_clock_solved, step_clock_needles, EventFlags, ProgContext, PuzzleState, PROG_KEY_A,
    PROG_KEY_B, PZ_CLOCK,
};
use crate::inventory::InventoryManager;
use crate::world::{FLAG_APART_CLOCK_PUSHED, FLAG_APART_CLOCK_SOLVED};

use super::super::ProgTickOut;

/// Bespoke interactive handlers for Wood Side Apartments Room 208 (`ap42`) clock & wall writing
/// (`Stage 7 #1, #3, #4, #5, #6`).
#[allow(clippy::too_many_arguments)]
pub(super) fn tick_wood_side_clock_bespoke(
    p: &mut ProgContext,
    down: u32,
    held: u32,
    dt: f32,
    flags: &mut EventFlags,
    puzzle: &mut PuzzleState,
    inventory: &mut InventoryManager,
    overlay: &mut CutawayOverlayEngine,
    out: &mut ProgTickOut,
) -> bool {
    match (p.stage, p.prog_no) {
        // Stage 7 #1 (`ACT1_APART_E2F_EVENT_LIST[15]`, `sh2pc.exe` `0x00599d90`): Room 208 (`ap42`)
        // wall writing cutaway (`data/pic/apt/clock_name.tex` at `0x007cf3b8`).
        // - `step 0` (`0x00599da8` -> `0x00599dd1` step `0xa`): lock player, anim `0x65`, `msg 7` ("What's this?").
        // - `step 1` (`0x00599dd1` step `0xa`):
        //   - Cancel (`PROG_KEY_B`, `0x00599dff`): clear `p.flag_set = false` (suppresses `set_flag = 74`
        //     Memo #13, matching `DAT_01f7a954 = 0`), unlock player, finish without cutaway.
        //   - Confirm (`PROG_KEY_A`, `0x00599df1` -> `0x00599e13` step `2`): open undimmed cutaway
        //     `"apt_clock_name"` (`data/pic/apt/clock_name.tex`).
        // - `step 2` (`0x00599e75` step `8`): undimmed cutaway; on Confirm or Cancel, dim 50%
        //   (`FUN_004a2830`) and emit `msg 8` ("Henry / Mildred / Scott").
        // - `step 3` (`0x00599ec4` step `7`): on Confirm or Cancel, clear message, hide cutaway
        //   (triggers fade-out -> gameplay fade-in), unlock player, finish (committing `flag 74` Memo #13).
        (7, 1) => {
            match p.step {
                0 => {
                    p.locked = true;
                    out.player_pickup_anim = Some(0x0065);
                    out.active_message_id = Some(7);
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
                        overlay.set_picture(Some("apt_clock_name"), flags);
                        p.step = 2;
                        out.finished = false;
                    } else {
                        out.finished = false;
                    }
                }
                2 => {
                    if (down & (PROG_KEY_A | PROG_KEY_B)) != 0 {
                        out.active_message_id = Some(8);
                        p.step = 3;
                    }
                    out.finished = false;
                }
                3 => {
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
        // Stage 7 #3 (`0x0059bff0`): Room 208 closed clock inspection (`apt_clock_close`,
        // `msg 10` when `flag(82)` pushed else `msg 11`, `fontSetMes` slots 0=hour, 1=minute).
        // Matches `sh2pc.exe` `0x0059bff0` 1:1:
        // - `step 0` (`0x0059c020`): lock player, load & fade into `apt_clock_close` + hands only.
        // - `step 1` (`0x0059c0dc` step `8`): display unobstructed cutaway (no text/filter) until
        //   Confirm/Cancel (`0x00446540`), then emit `msg 10`/`11` with `PZ_CLOCK` slots (`0x0059c124`).
        // - `step 2` (`0x0059c124` step `0xa`): dismiss message, hide cutaway, unlock player.
        (7, 3) => {
            match p.step {
                0 => {
                    p.locked = true;
                    flags.set(77, true);
                    overlay.set_picture(Some("apt_clock_close"), flags);
                    p.step = 1;
                    out.finished = false;
                }
                1 => {
                    if (down & (PROG_KEY_A | PROG_KEY_B)) != 0 {
                        // `sh2pc.exe` `0x0059c165..0x0059c1f1`:
                        // `total_mins = (PZ_CLOCK + 0x20) >> 6`; slot 0 = `total_mins / 60`,
                        // slot 1 = zero-padded 2-digit `total_mins % 60` (European/English).
                        let total_mins = (u32::from(puzzle.read_u16(PZ_CLOCK)) + 0x20) >> 6;
                        let hour = total_mins / 60;
                        let minute = total_mins % 60;
                        let mut slots: [Option<String>; 10] = Default::default();
                        slots[0] = Some(format!("{hour}"));
                        slots[1] = Some(format!("{minute:02}"));
                        out.message_var_slots = Some(slots);
                        // `sh2pc.exe` `0x0059c1fe..0x0059c212`: `flag(82)` (`0x1f7a9e8 & 0x40000`) -> msg 10 else msg 11.
                        out.active_message_id = Some(if flags.get(FLAG_APART_CLOCK_PUSHED) {
                            10
                        } else {
                            11
                        });
                        p.step = 2;
                    }
                    out.finished = false;
                }
                2 => {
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
        // Stage 7 #4 (`0x0059a4d0`): Retail PC `xor eax, eax; ret` no-op stub.
        (7, 4) => {
            out.finished = true;
            true
        }
        // Stage 7 #5 (`0x0059c2e0`): Room 208 use Clock Key (`item 28`) + open clock face.
        // - `ev[17]` (`0x008e1bc8`, `item = 28`, `flag_set = 80`) unlocks the glass case on first
        //   use (`EvSubItemUse0(0x1c = 28, msg 22, SE 0x3e81)` at `0x0059c3ae..0x0059c3b7`) and
        //   permanently sets `flag(80)` so `ev[16]` (`flag(80) == 1 && flag(82) == 0`) re-opens the
        //   clock hands cutaway (`apt_clock_open`) directly on subsequent interactions even if the
        //   player exits before setting `9:10` (never clear `p.flag_set`, `SH2-304`).
        (7, 5) => {
            match p.step {
                0 => {
                    p.locked = true;
                    flags.set(77, true);
                    // `EventCheck` (`SLUS_202.28` `0x001a8330` / `sh2pc.exe` `0x0048e2d8`) already
                    // consumes Clock Key (`item 28`) when `ACT1_APART_E2F_EVENT_LIST[17]` fires
                    // (`consume_item == 1`), so check `was_item_pre_consumed` as well (`SH2-352`).
                    if !flags.get(80)
                        && (p.was_item_pre_consumed(ACT1_ITEM_CLOCK_KEY)
                            || inventory.has_item(ACT1_ITEM_CLOCK_KEY))
                    {
                        out.sound_effects.push(0x3e82);
                        inventory.item_lose(ACT1_ITEM_CLOCK_KEY);
                        p.triggered_item_consumed = false;
                        out.sound_effects.push(0x3e81);
                        flags.set(80, true);
                    }
                    // `sh2pc.exe` `0x0059c516`: `SeCall(0x3e83, 1.0f, 0)` + `0x0059c525`:
                    // `ADXT_SetOutVol(0x3e83, -960)` (`0x00514ca0` -> `0x0055cc60`, `-96.0 dB`
                    // muted while idle; `SH2-369`).
                    out.looping_se_starts.push((0x3e83, 0.0));
                    overlay.set_picture(Some("apt_clock_open"), flags);
                    p.sub = 0;
                    p.timer = 0.0;
                    p.step = 1;
                    out.finished = false;
                }
                1 => {
                    let is_turning = step_clock_needles(puzzle, held, dt, &mut p.timer);
                    if is_turning && p.sub == 0 {
                        // `sh2pc.exe` `0x0059c796..0x0059c7c9`: `ADXT_SetOutVol(0x3e83, 0)` (`0 dB`).
                        p.sub = 1;
                        out.looping_se_volumes.push((0x3e83, 1.0));
                    } else if !is_turning && p.sub != 0 {
                        // `sh2pc.exe` `0x0059c74f..0x0059c794`: `ADXT_SetOutVol(0x3e83, -960)` mute,
                        // and if hands stopped inside `9:10` (`0x88c0 < PZ_CLOCK < 0x8a40`), fire
                        // unlock click `SeCall(0x426c, 1.0f, 0)` (`0x0059c781`).
                        p.sub = 0;
                        out.looping_se_volumes.push((0x3e83, 0.0));
                        if is_clock_solved(puzzle) {
                            out.sound_effects.push(0x426c);
                        }
                    }
                    if (down & (PROG_KEY_A | PROG_KEY_B)) != 0 {
                        // `sh2pc.exe` `0x0059c7f4..0x0059c804`: `SeStop(0x3e83)` on exit.
                        out.stop_sound_effects.push(0x3e83);
                        overlay.set_picture(None, flags);
                        if is_clock_solved(puzzle) {
                            if p.sub != 0 {
                                // Hands were still held when exiting on `9:10`: emit unlock click.
                                out.sound_effects.push(0x426c);
                            }
                            flags.set(FLAG_APART_CLOCK_SOLVED, true);
                            out.requested_demo = Some(12);
                        }
                        p.sub = 0;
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
        // Stage 7 #6 (`0x0059a4e0`): Room 208 side of clock (`ev[22]` at `pos@0x0c0`):
        // - `0x0059a5a5`: `msg 6` ("There is writing on the clock.")
        // - `0x0059a5c8`: `msg 13` ("Will you push the clock?", Yes/No)
        // - If solved (`0x88c0 < PZ_CLOCK < 0x8a40` or `FLAG_APART_CLOCK_SOLVED`): pushes clock
        //   (`demo 12` `tokei_0b/clock_push.dds`, sets `FLAG_APART_CLOCK_PUSHED` `flag 82`).
        // - Otherwise: `0x0059a754` `msg 14` ("No matter how hard I push, it doesn't move...").
        (7, 6) => {
            match p.step {
                0 => {
                    p.locked = true;
                    flags.set(77, true);
                    if is_clock_solved(puzzle) || flags.get(FLAG_APART_CLOCK_SOLVED) {
                        flags.set(FLAG_APART_CLOCK_SOLVED, true);
                        flags.set(FLAG_APART_CLOCK_PUSHED, true);
                        out.requested_demo = Some(12);
                        p.locked = false;
                        out.finished = true;
                    } else {
                        out.active_message_id = Some(6);
                        p.flag_set = false;
                        p.step = 1;
                        out.finished = false;
                    }
                }
                1 => {
                    if (down & PROG_KEY_A) != 0 {
                        out.active_message_id = Some(13);
                        p.step = 2;
                        out.finished = false;
                    } else if (down & PROG_KEY_B) != 0 {
                        out.active_message_id = None;
                        p.locked = false;
                        out.finished = true;
                    } else {
                        out.finished = false;
                    }
                }
                2 => {
                    if (down & PROG_KEY_A) != 0 {
                        out.active_message_id = Some(14);
                        p.step = 3;
                        out.finished = false;
                    } else if (down & PROG_KEY_B) != 0 {
                        out.active_message_id = None;
                        p.locked = false;
                        out.finished = true;
                    } else {
                        out.finished = false;
                    }
                }
                3 => {
                    if (down & (PROG_KEY_A | PROG_KEY_B)) != 0 {
                        out.active_message_id = None;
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
