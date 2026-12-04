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
use super::{ProgTickOut, StaticProgSpec};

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
    out: &mut ProgTickOut,
) -> bool {
    match p.stage {
        34..=36 => labyrinth::tick_bespoke(p, down, flags, puzzle, inventory, riddle, out),
        37..=38 => {
            let _ = (down, flags, puzzle, inventory, overlay, riddle);
            eddie_lake::tick_bespoke(p, out)
        }
        _ => false,
    }
}
