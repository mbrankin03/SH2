//! Act 1A Wood Side Apartments (`Stages 6..=9`) bespoke interactive `ev_prog` handlers.
//!
//! Disassembled 1:1 from retail `sh2pc.exe` (`0x005992d0..0x0059c500`):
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
    act1_look_trash_chute, act1_use_canned_juice_on_chute, ACT1_FLAG_BUTTERFLY_HOLE_TAKEN,
    ACT1_ITEM_CLOCK_KEY, ACT1_ITEM_FIRE_ESCAPE_KEY,
};
use crate::events::{EventFlags, ProgContext, PROG_KEY_A, PROG_KEY_B};
use crate::inventory::InventoryManager;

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
    dt: f32,
    flags: &mut EventFlags,
    inventory: &mut InventoryManager,
    overlay: &mut CutawayOverlayEngine,
    riddle: RiddleDifficulty,
    out: &mut ProgTickOut,
) -> bool {
    match (p.stage, p.prog_no) {
        // Stage 7 #8 (`sh2pc.exe` `0x0059a860..0x0059ab67`, `EvProgAnyoneInHole`, `demo 11` `ana`):
        // - Step `0` (`0x0059a87c`): lock player, standing anim `0x65`, show `EvSubQuestion(2)` (`0x0059a8c1`).
        // - Step `1` (`0x0059a8cf`):
        //   - Yes (`PROG_KEY_A`, `0x0059a90f..0x0059a973`): clear `msg 2`, set tension BGM `flag(540)`
        //     (`0x0059a954: 0x1f7aa20 |= 0x10000000`), and play `ana.dds` (`demo 11`) BEFORE granting
        //     Clock Key (`item 28`), `msg 19`, or `flag(79)`.
        //   - No (`PROG_KEY_B`, `0x0059a8ed`): clear `msg 2`, cancel `p.flag_set`, unlock & finish.
        // - Step `2` (resumes on the first `ActiveGameplay` tick after `ana.dds` completes or skips;
        //   `0x0059aa53` / `0x0059aa92` `EvSubItemGet(0x1c = 28, 0x13 = 19)`): grant Clock Key (`28`)
        //   and show `msg 19`.
        // - Step `3` (`0x0059aac9..0x0059ab67`): on A/B dismiss, clear `msg 19`, set `flag(79)`
        //   (`0x0059ab25: 0x1f7a9e8 |= 0x8000`), clear `flag(540)` (`0x0059ab2b: 0x1f7aa20 &= 0xefffffff`),
        //   unlock player, and finish.
        (7, 8) => {
            match p.step {
                0 => {
                    p.locked = true;
                    out.player_pickup_anim = Some(0x0065);
                    out.active_message_id = Some(2);
                    p.step = 1;
                    out.finished = false;
                }
                1 => {
                    if (down & PROG_KEY_A) != 0 {
                        out.active_message_id = None;
                        if flags.get(ACT1_FLAG_BUTTERFLY_HOLE_TAKEN) {
                            out.requested_demo = Some(11);
                            p.step = 2;
                            out.finished = false;
                        } else {
                            flags.set(540, true);
                            out.requested_demo = Some(11);
                            p.step = 2;
                            out.finished = false;
                        }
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
                    p.locked = true;
                    if flags.get(ACT1_FLAG_BUTTERFLY_HOLE_TAKEN) {
                        out.active_message_id = Some(3);
                    } else {
                        inventory.item_get_now(ACT1_ITEM_CLOCK_KEY);
                        out.active_message_id = Some(19);
                    }
                    p.step = 3;
                    out.finished = false;
                }
                3 => {
                    if (down & (PROG_KEY_A | PROG_KEY_B)) != 0 {
                        out.active_message_id = None;
                        flags.set(ACT1_FLAG_BUTTERFLY_HOLE_TAKEN, true);
                        flags.set(540, false);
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
        // Stage 7 #9 (`sh2pc.exe` `0x0059abb0..0x0059ad9d`, `EvProgNooneInHole`, `demo 11` `ana`, `msg 3`):
        // - Step `0` (`0x0059abcd..0x0059ac76`): lock player, standing anim `0x65` (`0x0059abdb`),
        //   play `ana.dds` (`demo 11`) first.
        // - Step `1` (resumes after `ana.dds` finishes or skips; `0x0059ace4` / `0x0059ad0c`):
        //   emit `EvSubMessage(3)`.
        // - Step `2` (`0x0059ad32..0x0059ad9d`): dismiss `msg 3`, unlock player, finish.
        (7, 9) => {
            match p.step {
                0 => {
                    p.locked = true;
                    out.player_pickup_anim = Some(0x0065);
                    out.active_message_id = None;
                    out.requested_demo = Some(11);
                    p.step = 1;
                    out.finished = false;
                }
                1 => {
                    p.locked = true;
                    out.active_message_id = Some(3);
                    p.step = 2;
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
        // Stage 7 #12 (`0x0059b130..0x0059b1ef`): Room 208 (`ap42`) dead body in front of TV (`demo 10` `kao`).
        // Retail `0x0059b14a..0x0059b18f` deletes demo James (`0x102`) and unhides gameplay James
        // without calling `CharaSetPos` (`post_pos: None`), preserving his pre-cutscene pose.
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
