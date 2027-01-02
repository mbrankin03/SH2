//! Act 2A Labyrinth, Eddie Boss & Toluca Lake (`Stages 34..=38`) `ev_prog` tables and bespoke
//! coroutine handlers (`AGENTS.md` §2 submodule split).
//!
//! - [`labyrinth`]: Stages `34..=36` (`stg_labyrinth_w`, `stg_labyrinth_e`, `stg_labyrinth_n`).
//! - [`eddie_lake`]: Stages `37..=38` (`stg_eddie_boss`, `stg_lake`).

pub mod eddie_lake;
pub mod labyrinth;

use crate::config::RiddleDifficulty;
use crate::cutaway::CutawayOverlayEngine;
use crate::inventory::InventoryManager;

use super::super::{EventFlags, ProgContext, PuzzleState};
use super::cutaway_helpers::{tick_cutaway_msg_prog, tick_ufo_slides_prog, CutawayMsgSpec};
use super::{PickupAnimContext, ProgTickOut, StaticProgSpec};

/// Returns the binary-verified `sh2pc.exe` `ev_prog` table for `stage` (`34..=38`).
#[must_use]
pub const fn specs_for_stage(stage: u8) -> &'static [StaticProgSpec] {
    match stage {
        34..=36 => labyrinth::LABYRINTH_SPECS,
        37..=38 => eddie_lake::EDDIE_LAKE_SPECS,
        _ => &[],
    }
}

/// Bespoke interactive & boss-lifecycle handlers for Act 2A Labyrinth, Eddie Boss & Toluca Lake
/// (`Stages 34..=38`).
#[allow(clippy::too_many_arguments)]
pub(super) fn tick_bespoke(
    p: &mut ProgContext,
    down: u32,
    flags: &mut EventFlags,
    puzzle: &mut PuzzleState,
    inventory: &mut InventoryManager,
    overlay: &mut CutawayOverlayEngine,
    riddle: RiddleDifficulty,
    pickup_anim_ctx: PickupAnimContext,
    out: &mut ProgTickOut,
) -> bool {
    match (p.stage, p.prog_no) {
        // Stage 35 #5 (`sh2pc.exe` `0x00581090`): Labyrinth newspaper cutaway
        // (`data/pic/dls/p_newspaper.tex` at `0x007dcbe8`, crouch `0x4e21`, `pre_msg 1`, dimmed `post_msg 0`).
        (35, 5) => {
            tick_cutaway_msg_prog(
                p,
                down,
                flags,
                inventory,
                overlay,
                out,
                &CutawayMsgSpec {
                    pic: "dls_p_newspaper",
                    pre_msg: Some(1),
                    cancel_aborts_pre_msg: false,
                    post_msg: Some(0),
                    pickup_anim: Some(0x4e21),
                    pre_item_get: None,
                    complete_flags: &[],
                },
            );
            return true;
        }
        // Stage 36 #3 (`sh2pc.exe` `0x0057fab0`): Labyrinth Hanging Man riddle plaque
        // (`EvSubPictureDisplay` `0x004a3600`, branched on `riddle_level` `0x01dbbff5`):
        // - Easy (`0`): `dls_p_hanging_easy`, `msg 9`, sets `flag(361)` (`0x1f7aa0c |= 0x200`)
        // - Normal (`1`): `dls_p_hanging_normal`, `msg 10`, sets `flag(362)` (`0x1f7aa0c |= 0x400`)
        // - Hard (`2`): `dls_p_hanging_hard`, `msg 11`, sets `flag(363)` (`0x1f7aa0c |= 0x800`)
        // - Extra (`3`): `dls_p_hanging_extra`, `msg 12`, sets `flag(612)` (`0x1f7aa2c |= 0x10`)
        (36, 3) => {
            let (pic, msg, done_flags): (&'static str, i32, &'static [usize]) = match riddle {
                RiddleDifficulty::Easy => ("dls_p_hanging_easy", 9, &[361]),
                RiddleDifficulty::Normal => ("dls_p_hanging_normal", 10, &[362]),
                RiddleDifficulty::Hard => ("dls_p_hanging_hard", 11, &[363]),
                RiddleDifficulty::Extra => ("dls_p_hanging_extra", 12, &[612]),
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
                    complete_flags: done_flags,
                },
            );
            return true;
        }
        // Stage 38 #5 (`sh2pc.exe` `0x0057e810`): Toluca Lake Boat UFO Blue Gem sighting slides
        // (`data/pic/ufo/ufomizu01..04.tex` at `0x007d6638..0x007d6668`).
        (38, 5) => {
            tick_ufo_slides_prog(
                p,
                down,
                flags,
                overlay,
                out,
                [
                    "ufo_ufomizu01",
                    "ufo_ufomizu02",
                    "ufo_ufomizu03",
                    "ufo_ufomizu04",
                ],
                &[0xeafa],
            );
            return true;
        }
        _ => {}
    }
    match p.stage {
        34..=36 => labyrinth::tick_bespoke(
            p,
            down,
            flags,
            puzzle,
            inventory,
            riddle,
            pickup_anim_ctx,
            out,
        ),
        37..=38 => {
            let _ = (down, puzzle, inventory, overlay, riddle);
            eddie_lake::tick_bespoke(p, flags, out)
        }
        _ => false,
    }
}
