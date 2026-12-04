//! Act 1 Wood Side & Blue Creek Apartments (`Stages 6..=13`) `ev_prog` table & bespoke coroutine handlers.
//!
//! Decomposed into cohesive submodules (`AGENTS.md` §2):
//! - [`wood_side`]: Static `sh2pc.exe` `ev_prog` descriptors for Stages `6..=9`.
//! - [`blue_creek`]: Static `sh2pc.exe` `ev_prog` descriptors for Stages `10..=13`.
//! - [`wood_side_handlers`]: Bespoke interactive handlers for Stages `6..=9`.
//! - [`blue_creek_handlers`]: Bespoke interactive handlers for Stages `10..=13`.

mod blue_creek;
mod blue_creek_handlers;
mod wood_side;
mod wood_side_handlers;

pub use blue_creek::BLUE_CREEK_SPECS;
pub use wood_side::WOOD_SIDE_SPECS;

use crate::config::RiddleDifficulty;
use crate::cutaway::CutawayOverlayEngine;
use crate::inventory::InventoryManager;

use super::super::{EventFlags, ProgContext, PuzzleState};
use super::{ProgTickOut, StaticProgSpec};

/// Returns the binary-verified `StaticProgSpec` slice for `stage`.
#[must_use]
pub fn specs_for_stage(stage: u8) -> &'static [StaticProgSpec] {
    match stage {
        6..=9 => WOOD_SIDE_SPECS,
        10..=13 => BLUE_CREEK_SPECS,
        _ => &[],
    }
}

/// Bespoke interactive handlers for Act 1 Apartments (`Stages 6..=13`).
#[allow(clippy::too_many_arguments)]
pub(super) fn tick_bespoke(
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
    match p.stage {
        6..=9 => wood_side_handlers::tick_wood_side_bespoke(
            p, down, held, dt, flags, puzzle, inventory, overlay, riddle, out,
        ),
        10..=13 => blue_creek_handlers::tick_blue_creek_bespoke(
            p, down, flags, puzzle, inventory, overlay, riddle, out,
        ),
        _ => false,
    }
}
