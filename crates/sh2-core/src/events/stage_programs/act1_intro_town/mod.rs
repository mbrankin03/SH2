//! Act 1 Intro, Trial, Forest & Town East/West (`Stages 1, 2, 4, 5, 14`) `ev_prog` table & bespoke coroutine handlers.
//! All `va`, `demo_no`, `msg_id`, `se_ids`, `flags_set`, `flags_clr`, and `ending_bit`
//! fields are extracted 1:1 from retail `sh2pc.exe` `Stage_Data::ev_prog`.

mod intro;
mod town;
mod town_west_bespoke;

pub use intro::INTRO_SPECS;
pub use town::TOWN_SPECS;

use super::StaticProgSpec;

/// Returns the binary-verified `StaticProgSpec` slice for `stage`.
#[must_use]
pub fn specs_for_stage(stage: u8) -> &'static [StaticProgSpec] {
    match stage {
        1 | 2 | 4 => INTRO_SPECS,
        5 | 14 => TOWN_SPECS,
        _ => &[],
    }
}

use crate::cutaway::CutawayOverlayEngine;
use crate::inventory::InventoryManager;
use crate::locomotion::BOUNDARY_WALKBACK_DISTANCE_MM;

use super::super::{EventFlags, ProgContext, PROG_KEY_A, PROG_KEY_B};
use super::cutaway_helpers::{tick_cutaway_msg_prog, CutawayMsgSpec};
use super::{tick_boundary_walkback_prog, ProgTickOut};

/// Bespoke interactive handlers for Act 1 Intro & Town stages (`Stages 1, 2, 4, 5, 14`).
#[allow(clippy::too_many_arguments)]
pub(super) fn tick_bespoke(
    p: &mut ProgContext,
    down: u32,
    dt: f32,
    event_move_finished: bool,
    flags: &mut EventFlags,
    inventory: &mut InventoryManager,
    overlay: &mut CutawayOverlayEngine,
    out: &mut ProgTickOut,
) -> bool {
    match (p.stage, p.prog_no) {
        // Stage 2 #1: Opening observation deck restroom start (`s02_game_start`, `0x005a14a0`)
        (2, 1) => {
            p.locked = true;
            out.requested_demo = Some(201);
            flags.set(18, true);
            p.locked = false;
            out.finished = true;
            true
        }
        // Stage 2 #3: Restroom stall / door prompt (`0x005a1710`: `EvSubMessage(5)`)
        (2, 3) => {
            match p.step {
                0 => {
                    p.locked = true;
                    p.flag_set = false;
                    out.active_message_id = Some(5);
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
        // Stage 2 #4 (`ACT1_TOILET_EVENT_LIST[5]`, `sh2pc.exe` `0x005a1830`): Neely's Bar (`er09`)
        // map on counter (`data/pic/out/p_outmape.tex` at `0x007dcca8`).
        // - `step 0` (`0x005a184b` -> `0x005a1875` step `0x1e`): lock player, anim `0x65`, `msg 6`.
        // - `step 1` (`0x005a1875` -> `0x005a1897` step `2`): on dismiss, open undimmed cutaway
        //   `"out_p_outmape"` (`data/pic/out/p_outmape.tex`).
        // - `step 2` (`0x005a18fb` step `8`): on Confirm/Cancel, ALWAYS set POI flags `1489, 1492,
        //   1493, 1512` (`0x01f7aa98 |= 0x00320000`, `0x01f7aa9c |= 0x00000100`).
        //   - If `flag(251) || flag(1498)` (revisit): hide cutaway and finalize (`0x005a1a67`).
        //   - Else if `flag(47)`: hide cutaway, open Town East map (`map_id = 2`, `FUN_0049c580(2)`
        //     + `FUN_0049e060`, `SE 0x2b17`) -> `step 4`.
        //   - Else (`!flag(47)`): dim cutaway 50% (`FUN_004a2830`) + `msg 7` (`0x005a19b0`) -> `step 3`.
        // - `step 3` (`0x005a19b0` step `0x1f`): on dismiss of `msg 7`, hide cutaway, open Town East
        //   map (`map_id = 2`, `FUN_0049c580(4)` + `FUN_0049e060`, `SE 0x2b17`) -> `step 4`.
        // - `step 4` (`0x005a19f0`/`0x005a1a11` steps `0x1b`/`0x1c`): on return from Town Map, emit
        //   `msg 8` (`0x005a1a3d` step `0x20`) -> `step 5`.
        // - `step 5` (`0x005a1a3d` -> `0x005a1a67` step `0xd`): on dismiss of `msg 8`, set `flag(1510)`
        //   if `!flag(47)`, set `flag(1498)`, unlock player, finish (committing `set_flag = 644` Memo #7).
        //
        // Note: the animated `FUN_0049c610` (`0x0049c610`) red pen-stroke sequence on the South Vale
        // East map is deferred; all retail POI markers (`1489, 1492, 1493, 1512`) are set immediately
        // before opening `map_id = 2` so they render on the map sheet.
        (2, 4) => {
            match p.step {
                0 => {
                    p.locked = true;
                    out.player_pickup_anim = Some(0x0065);
                    out.active_message_id = Some(6);
                    p.step = 1;
                    out.finished = false;
                }
                1 => {
                    if (down & (PROG_KEY_A | PROG_KEY_B)) != 0 {
                        out.active_message_id = None;
                        overlay.set_picture(Some("out_p_outmape"), flags);
                        p.step = 2;
                    }
                    out.finished = false;
                }
                2 => {
                    if (down & (PROG_KEY_A | PROG_KEY_B)) != 0 {
                        // `sh2pc.exe` `0x005a1985..0x005a19a6`: always mark Neely's Bar POIs.
                        flags.set(1489, true);
                        flags.set(1492, true);
                        flags.set(1493, true);
                        flags.set(1512, true);
                        if flags.get(251) || flags.get(1498) {
                            overlay.set_picture(None, flags);
                            if !flags.get(47) {
                                flags.set(1510, true);
                            }
                            flags.set(1498, true);
                            p.locked = false;
                            out.finished = true;
                        } else if flags.get(47) {
                            overlay.set_picture(None, flags);
                            out.open_map_id = Some(2);
                            out.sound_effects.push(0x2b17);
                            p.step = 4;
                            out.finished = false;
                        } else {
                            out.active_message_id = Some(7);
                            p.step = 3;
                            out.finished = false;
                        }
                    } else {
                        out.finished = false;
                    }
                }
                3 => {
                    if (down & (PROG_KEY_A | PROG_KEY_B)) != 0 {
                        out.active_message_id = None;
                        overlay.set_picture(None, flags);
                        out.open_map_id = Some(2);
                        out.sound_effects.push(0x2b17);
                        p.step = 4;
                    }
                    out.finished = false;
                }
                4 => {
                    out.active_message_id = Some(8);
                    p.step = 5;
                    out.finished = false;
                }
                5 => {
                    if (down & (PROG_KEY_A | PROG_KEY_B)) != 0 {
                        out.active_message_id = None;
                        if !flags.get(47) {
                            flags.set(1510, true);
                        }
                        flags.set(1498, true);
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
        // Stage 5 #2 (`stg_town_east.c`, `sh2pc.exe` `0x0059d0e0`): Wrench hint note cutaway
        // (`data/pic/out/p_spana.tex` at `0x007dccd8`, crouch `0x4e21`, dimmed `msg 32` / `0x20`).
        (5, 2) => {
            tick_cutaway_msg_prog(
                p,
                down,
                flags,
                inventory,
                overlay,
                out,
                &CutawayMsgSpec {
                    pic: "out_p_spana",
                    pre_msg: None,
                    cancel_aborts_pre_msg: false,
                    post_msg: Some(32),
                    pickup_anim: Some(0x4e21),
                    pre_item_get: None,
                    complete_flags: &[],
                },
            );
            true
        }
        // Stage 5 #3 (`stg_town_east.c`, `sh2pc.exe` `0x0059d320`): Town East `cb05` blood-trail
        // & Lying Figure silhouette sighting (`vcSetEventCamParamRefView`, `PlayerEventMove`,
        // `msg 28`, `machi.dds` `demo_no = 42`, `msg 29`, `SH2-212`).
        (5, 3) => {
            super::super::runner_stage5::tick_stage5_blood_trail_prog(
                p,
                down,
                dt,
                event_move_finished,
                out,
            );
            true
        }
        // Stage 5 #4 (`stg_town_east.c`, `sh2pc.exe` `0x0059d720`): Blocked Town East boundary.
        // Locks player (`0x5389c0`), stands (`0x53b160(0x65)`), shows message `30` (`0x1e`),
        // smoothly turns around & walks `+500.0 mm` along X (`0x0062d230` via `0x53b3c0`), unlocks.
        (5, 4) => {
            tick_boundary_walkback_prog(
                p,
                down,
                30,
                [BOUNDARY_WALKBACK_DISTANCE_MM, 0.0, 0.0],
                false,
                event_move_finished,
                out,
            );
            true
        }
        // Stage 5 #5..=#7 (`stg_town_east.c`, `sh2pc.exe` `0x0059d850`, `0x0059da00`, `0x0059db70`):
        // Vachss Rd tunnel first-encounter sequence (`saisho`, `saisho_c`, `saisho_d`).
        (5, 5..=7) => super::super::runner_stage5::tick_stage5_tunnel_prog(p, flags, out),
        // Stage 5 #8..=#11 (`stg_town_east.c`, `sh2pc.exe` `0x0059dc80`, `0x0059dcd0`,
        // `0x0059dcf0`, `0x0059dd10`): Swamp Monument cutaway, Apartment Gate Key pickup,
        // Wood Side Apartments gate unlock, and Town East corpse memos.
        (5, 8..=11) => super::super::runner_stage5_town::tick_stage5_town_prog(
            p, down, flags, inventory, overlay, out,
        ),
        // Stage 14 (`stg_town_west.c`): Town West & Rosewater Park bespoke handlers (`#2, #4, #7, #15, #17, #18, #21`).
        (14, _) => town_west_bespoke::tick_town_west_bespoke(
            p,
            down,
            event_move_finished,
            flags,
            inventory,
            overlay,
            out,
        ),
        _ => false,
    }
}
