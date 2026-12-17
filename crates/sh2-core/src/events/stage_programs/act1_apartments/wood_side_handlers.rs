//! Act 1A Wood Side Apartments (`Stages 6..=9`) bespoke interactive `ev_prog` handlers.
//!
//! Disassembled 1:1 from retail `sh2pc.exe` (`0x005992d0..0x0059c500`):
//! - Stage 7 `#1` (`0x00599d90`): Room 208 (`ap42`) wall writing cutaway (`apt_clock_name`, `msg 7`, `msg 8`, `flag 74`).
//! - Stage 7 `#3` (`0x0059bff0`): Room 208 closed clock inspection (`apt_clock_close`, `msg 11`).
//! - Stage 7 `#4` (`0x0059a4d0`): Retail no-op stub (`xor eax, eax; ret`).
//! - Stage 7 `#5` (`0x0059c2e0`): Room 208 use Clock Key (`item 28`) + open clock face.
//! - Stage 7 `#6` (`0x0059a4e0`): Room 208 clock hands puzzle (`0x88c0..0x8a40`) & push (`demo 12` `tokei`).
//! - Stage 7 `#8` (`0x0059a860`): Room 202 Butterfly Hole (`EvProgAnyoneInHole`, `demo 11` `ana`, Clock Key `28`).
//! - Stage 7 `#9` (`0x0059abb0`): Room 202 Butterfly Hole re-examine (`EvProgNooneInHole`, `demo 11` `ana`, `msg 3`).
//! - Stage 7 `#10` (`0x0059ade0`): 2F Trash Chute inspect (`EvProgLookDustChute`, `msg 15`, +`msg 16` on Easy).
//! - Stage 7 `#11` (`0x0059b010`): 2F Trash Chute drop Canned Juice (`EvProgUseCannedJuice`, `demo 15` `dust`, `flag 95`).
//! - Stage 7 `#12` (`0x0059b130`): Room 208 (`ap42`) dead body in front of TV (`demo 10` `kao`).
//! - Stage 7 `#13` (`0x0059b1f0`): Wood Side 2F hallway scream (`EvProgAnyoneCry`, `SE 0x9c49`, stage anim `0x4e22`).
//! - Stage 7 `#20` (`0x0059b980`): Wood Side 2F Room 206 thud (`EvProgMonkeyKick206`, `SE 0x9c47`).
//! - Stage 8 `#1` (`0x00599b10`): Wood Side 3F West (`ap104`) Laura kicks key (`EvSubQuestion(3)`, `demo 9` `kagikeri`, `flag 67`).
//! - Stage 9 `#3` (`0x005992d0`): Wood Side 3F Fire-Escape Key (`item 30`, sets `flag(1656)` on Easy only).

use crate::config::RiddleDifficulty;
use crate::cutaway::CutawayOverlayEngine;
use crate::events::stages_act1::{
    act1_interact_butterfly_hole, act1_look_trash_chute, act1_use_canned_juice_on_chute,
    ACT1_ITEM_CLOCK_KEY, ACT1_ITEM_FIRE_ESCAPE_KEY,
};
use crate::events::{
    is_clock_solved, step_clock_needles, EventFlags, ProgContext, PuzzleState, PROG_KEY_A,
    PROG_KEY_B, PZ_CLOCK,
};
use crate::inventory::InventoryManager;
use crate::world::{FLAG_APART_CLOCK_PUSHED, FLAG_APART_CLOCK_SOLVED};

use super::super::static_runner::retail_item_to_chara;
use super::super::ProgTickOut;

/// Positional SE `0x9c49` (`EvProgAnyoneCry`, `sh2pc.exe` `0x0059b1f0`) coordinates in PS2 mm.
const ANYONE_CRY_POS_MM: [f32; 3] = [-99_400.0, -500.0, 26_400.0];
/// Positional SE `0x9c47` (`EvProgMonkeyKick206`, `sh2pc.exe` `0x0059b980`) coordinates in PS2 mm.
const MONKEY_KICK_206_POS_MM: [f32; 3] = [-99_000.0, -500.0, 13_600.0];

/// Bespoke interactive handlers for Wood Side Apartments (`Stages 6..=9`).
#[allow(clippy::too_many_arguments)]
pub(super) fn tick_wood_side_bespoke(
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
                    } else {
                        out.sound_effects.push(0x3e83);
                    }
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
                            // `sh2pc.exe` `0x0059c781`: unlock click SE `0x426c` (+ legacy `0x2b1b`).
                            out.sound_effects.push(0x426c);
                            out.sound_effects.push(0x2b1b);
                            flags.set(FLAG_APART_CLOCK_SOLVED, true);
                            out.requested_demo = Some(12);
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
        // Stage 7 #8 (`0x0059a860`): Room 202 Butterfly Hole (`EvProgAnyoneInHole`, `demo 11` `ana`).
        (7, 8) => {
            match p.step {
                0 => {
                    p.locked = true;
                    out.active_message_id = Some(2);
                    p.step = 1;
                    out.finished = false;
                }
                1 => {
                    if (down & PROG_KEY_A) != 0 {
                        let (msg, awarded) = act1_interact_butterfly_hole(true, flags, inventory);
                        out.active_message_id = Some(i32::from(msg));
                        if awarded {
                            out.requested_demo = Some(11);
                        }
                        p.step = 2;
                        out.finished = false;
                    } else if (down & PROG_KEY_B) != 0 {
                        out.active_message_id = None;
                        p.flag_set = false;
                        p.locked = false;
                        out.finished = true;
                    } else {
                        out.finished = false;
                    }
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
                _ => out.finished = true,
            }
            true
        }
        // Stage 7 #9 (`0x0059abb0`): Room 202 Butterfly Hole re-examine (`EvProgNooneInHole`, `demo 11`, `msg 3`).
        (7, 9) => {
            match p.step {
                0 => {
                    p.locked = true;
                    out.requested_demo = Some(11);
                    out.active_message_id = Some(3);
                    p.step = 1;
                    out.finished = false;
                }
                1 => {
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
        // Stage 7 #10 (`0x0059ade0`): 2F Trash Chute inspect (`EvProgLookDustChute`, `msg 15`, +`msg 16` on Easy).
        // Matches `sh2pc.exe` `0x0059ade0` 1:1:
        // - `step 0`: lock player, load & fade into `apt_p_dust_in` only (no message).
        // - `step 1` (`0x0059ae84` step `7`): display unobstructed cutaway until Confirm/Cancel,
        //   then emit `EvSubPictureFilter` + `EvSubMessage(15)` (`0x0059aed6`).
        // - `step 2` (`0x0059aed6` step `0x1e`): dismiss `msg 15` -> `msg 16` on Easy (`0x0059af1c`),
        //   or fade out & unlock on Normal/Hard/Extra.
        // - `step 3` (`0x0059af1c` step `0x1f`): dismiss `msg 16`, fade out & unlock.
        (7, 10) => {
            let msgs = act1_look_trash_chute(riddle);
            match p.step {
                0 => {
                    p.locked = true;
                    overlay.set_picture(Some("apt_p_dust_in"), flags);
                    p.step = 1;
                    out.finished = false;
                }
                1 => {
                    if (down & (PROG_KEY_A | PROG_KEY_B)) != 0 {
                        out.active_message_id = Some(i32::from(msgs[0]));
                        p.step = 2;
                    }
                    out.finished = false;
                }
                2 => {
                    if (down & (PROG_KEY_A | PROG_KEY_B)) != 0 {
                        if msgs.len() > 1 {
                            out.active_message_id = Some(i32::from(msgs[1]));
                            p.step = 3;
                            out.finished = false;
                        } else {
                            out.active_message_id = None;
                            overlay.set_picture(None, flags);
                            p.locked = false;
                            out.finished = true;
                        }
                    } else {
                        out.finished = false;
                    }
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
        // Stage 7 #11 (`0x0059b010`): 2F Trash Chute Canned Juice drop (`EvProgUseCannedJuice`, `demo 15` `dust`).
        // `EventCheck` (`0x001a8330` / `0x0048e2d8`) pre-consumes `item 49` (`consume_item == 1`);
        // `EvProgUseCannedJuice` (`0x0059b010..0x0059b127`) never re-checks inventory (`SH2-352`).
        (7, 11) => {
            if let Some(se) = p
                .with_pre_consumed_item(inventory, |inv| act1_use_canned_juice_on_chute(flags, inv))
            {
                out.sound_effects.push(se);
                out.requested_demo = Some(15);
            } else {
                p.flag_set = false;
            }
            out.finished = true;
            true
        }
        // Stage 7 #12 (`0x0059b130`): Room 208 (`ap42`) dead body in front of TV (`demo 10` `kao`).
        (7, 12) => {
            out.requested_demo = Some(10);
            out.finished = true;
            true
        }
        // Stage 7 #13 (`0x0059b1f0`): Wood Side 2F hallway scream (`EvProgAnyoneCry`, `SE 0x9c49`,
        // `0x0059b22a`: `PlayerEventAnimeSet(0x4e22)` -> `jms_stg_apart_e2f.anm` frames `20..=87`).
        (7, 13) => {
            match p.sub {
                0 => {
                    p.locked = true;
                    p.timer = 0.0;
                    out.player_pickup_anim = Some(0x4e22);
                    out.sound_effects.push(0x9c49);
                    out.positional_sound_effects
                        .push((0x9c49, ANYONE_CRY_POS_MM));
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
        // Stage 7 #20 (`0x0059b980`): Wood Side 2F Room 206 thud (`EvProgMonkeyKick206`, `SE 0x9c47`).
        (7, 20) => {
            if !flags.get(69) {
                out.sound_effects.push(0x9c47);
                out.positional_sound_effects
                    .push((0x9c47, MONKEY_KICK_206_POS_MM));
            }
            out.finished = true;
            true
        }
        // Stage 8 #1 (`0x00599b10`): Wood Side 3F West (`ap104`) key behind bars (`kagikeri`, `demo 9`).
        // - Step `0` (`0x599b68`): locks player, sets `flag(1655)` on Easy (`0x599b68..0x599b77`),
        //   sets `flag(540)` (`0x599baa..0x599bb7`), plays standing pose `0x0065` (`0x599b88`),
        //   shows `EvSubQuestion(3)` (`0x599bcc..0x599bce`, 3-page Yes/No prompt).
        // - Step `1`:
        //   - `Yes` (`PROG_KEY_A`, `0x599be3 -> 0x599c18 -> 0x599c66 -> 0x599c8f`): clears message
        //     (`0x4a2350 -> 0x47eee0`), clears `flag(540)` (`0x599d06`), sets `flag(67)` (`0x599ce2`,
        //     hides old key `0x0732` and reveals kicked key + disables `Event_List[0]`), sets
        //     `flag(68)` if `flag(66)` Handgun is already held (`0x599ce8..0x599cf1` `FUN_00599a60`),
        //     and launches `demo 9` (`kagikeri.dds`).
        //   - `No` (`PROG_KEY_B`, `0x599bf7 -> 0x599d06`): clears message, clears `flag(540)`,
        //     leaves `flag(67)` unset so James can re-examine the key later.
        (8, 1) => {
            match p.step {
                0 => {
                    p.locked = true;
                    if riddle == RiddleDifficulty::Easy {
                        flags.set(1655, true);
                    }
                    flags.set(540, true);
                    out.player_pickup_anim = Some(0x0065);
                    out.active_message_id = Some(3);
                    p.step = 1;
                    out.finished = false;
                }
                1 => {
                    if (down & PROG_KEY_A) != 0 {
                        out.active_message_id = None;
                        flags.set(67, true);
                        if flags.get(66) {
                            flags.set(68, true);
                        }
                        flags.set(540, false);
                        out.requested_demo = Some(9);
                        p.locked = false;
                        out.finished = true;
                    } else if (down & PROG_KEY_B) != 0 {
                        out.active_message_id = None;
                        flags.set(540, false);
                        p.flag_set = false;
                        p.locked = false;
                        out.finished = true;
                    } else {
                        out.finished = false;
                    }
                }
                _ => {
                    out.active_message_id = None;
                    flags.set(540, false);
                    p.locked = false;
                    out.finished = true;
                }
            }
            true
        }
        // Stage 9 #3 (`0x005992d0`): Fire-Escape Key (`item 30`, `msg 2`); sets `flag(1656)` on Easy only.
        (9, 3) => {
            match p.step {
                0 => {
                    p.locked = true;
                    if riddle == RiddleDifficulty::Easy {
                        flags.set(1656, true);
                    }
                    inventory.item_get_now(ACT1_ITEM_FIRE_ESCAPE_KEY);
                    out.player_pickup_anim = Some(0x4e21);
                    out.deleted_item_model = Some(retail_item_to_chara(ACT1_ITEM_FIRE_ESCAPE_KEY));
                    out.active_message_id = Some(2);
                    p.step = 1;
                    out.finished = false;
                }
                1 => {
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
