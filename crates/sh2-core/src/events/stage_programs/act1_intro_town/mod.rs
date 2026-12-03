//! Act 1 Intro, Trial, Forest & Town East/West (`Stages 1, 2, 4, 5, 14`) `ev_prog` table & bespoke coroutine handlers.
//! All `va`, `demo_no`, `msg_id`, `se_ids`, `flags_set`, `flags_clr`, and `ending_bit`
//! fields are extracted 1:1 from retail `sh2pc.exe` `Stage_Data::ev_prog`.

mod intro;
mod town;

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
        // Stage 2 #4: Restroom mirror inspection (`0x005a1830`: `EvSubMessage(6)`)
        (2, 4) => {
            match p.step {
                0 => {
                    p.locked = true;
                    p.flag_set = false;
                    out.active_message_id = Some(6);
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
        // Stage 14 #4 (`stg_town_west.c`, `sh2pc.exe` `0x00592550`): Blocked Town West boundary.
        // Locks player (`0x5389c0`), stands (`0x53b160(0x65)`), shows message `90` (`0x5a`),
        // smoothly turns around & walks `+500.0 mm` along Z (`0x0062d230` via `0x53b3c0`), unlocks.
        (14, 4) => {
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
        _ => false,
    }
}
