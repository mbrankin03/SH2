//! Act 1 Wood Side & Blue Creek Apartments (`Stages 6..=13`) `ev_prog` table & bespoke coroutine handlers.
//!
//! Decomposed into cohesive submodules (`AGENTS.md` §2):
//! - `wood_side`: Static `sh2pc.exe` `ev_prog` descriptors for Stages `6..=9`.
//! - `blue_creek`: Static `sh2pc.exe` `ev_prog` descriptors for Stages `10..=13`.
//! - `wood_side_handlers`: Bespoke interactive handlers for Stages `6..=9`.
//! - `blue_creek_handlers`: Bespoke interactive handlers for Stages `10..=13`.
//! - `fire_escape_key`: Gated SH2:EE `FireEscapeKey.cpp` `Event_List` patch for Stages `8..=9`.

mod blue_creek;
mod blue_creek_handlers;
pub mod fire_escape_key;
mod wood_side;
mod wood_side_clock;
mod wood_side_cutaways;
mod wood_side_handlers;

pub use blue_creek::BLUE_CREEK_SPECS;
pub use fire_escape_key::{
    apply_fire_escape_key_fix, patch_fire_escape_key_event_entry, FIRE_ESCAPE_KEY_COND_CLEAR_MASK,
    FIRE_ESCAPE_KEY_EXAMINE_EVENT_INDEX, FIRE_ESCAPE_KEY_EXAMINE_STAGE_ID,
    FIRE_ESCAPE_KEY_PICKUP_EVENT_INDEX, FIRE_ESCAPE_KEY_PICKUP_STAGE_ID,
};
pub use wood_side::WOOD_SIDE_SPECS;

use crate::config::RiddleDifficulty;
use crate::cutaway::CutawayOverlayEngine;
use crate::inventory::InventoryManager;

use super::super::{EventFlags, ProgContext, PuzzleState};
use super::{PickupAnimContext, ProgTickOut, StaticProgSpec};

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
    pickup_anim_ctx: PickupAnimContext,
    out: &mut ProgTickOut,
) -> bool {
    match p.stage {
        6..=9 => {
            wood_side_cutaways::tick_wood_side_cutaways(
                p, down, flags, inventory, overlay, riddle, out,
            ) || wood_side_clock::tick_wood_side_clock_bespoke(
                p, down, held, dt, flags, puzzle, inventory, overlay, out,
            ) || wood_side_handlers::tick_wood_side_bespoke(
                p,
                down,
                dt,
                flags,
                inventory,
                overlay,
                riddle,
                pickup_anim_ctx,
                out,
            )
        }
        10..=13 => blue_creek_handlers::tick_blue_creek_bespoke(
            p, down, flags, puzzle, inventory, overlay, riddle, out,
        ),
        _ => false,
    }
}
