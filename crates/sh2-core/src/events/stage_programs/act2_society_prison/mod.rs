//! Act 2A Historical Society, Delusion & Toluca Prison (`Stages 28..=33`) `ev_prog` tables and
//! bespoke coroutine handlers (`AGENTS.md` §2 submodule split).
//!
//! - [`society_delusion`]: Stages `28..=30` (`stg_society`, `stg_delusion_2`, `stg_delusion_3`).
//! - [`prison`]: Stages `31..=33` (`stg_prison_n`, `stg_prison_s`, `stg_prison_bf`).

pub mod prison;
pub mod society_delusion;

use crate::cutaway::CutawayOverlayEngine;
use crate::inventory::InventoryManager;

use super::super::{EventFlags, ProgContext, PuzzleState};
use super::{ProgTickOut, StaticProgSpec};

/// Returns the binary-verified `sh2pc.exe` `ev_prog` table for `stage` (`28..=33`).
#[must_use]
pub const fn specs_for_stage(stage: u8) -> &'static [StaticProgSpec] {
    match stage {
        28..=30 => society_delusion::SOCIETY_DELUSION_SPECS,
        31..=33 => prison::PRISON_SPECS,
        _ => &[],
    }
}

/// Bespoke interactive handlers for Act 2A Society, Delusion & Toluca Prison (`Stages 28..=33`).
pub(super) fn tick_bespoke(
    p: &mut ProgContext,
    down: u32,
    flags: &mut EventFlags,
    puzzle: &mut PuzzleState,
    inventory: &mut InventoryManager,
    overlay: &mut CutawayOverlayEngine,
    out: &mut ProgTickOut,
) -> bool {
    match p.stage {
        28..=30 => society_delusion::tick_bespoke(p, down, flags, puzzle, inventory, out),
        31..=33 => prison::tick_bespoke(p, down, flags, inventory, overlay, out),
        _ => false,
    }
}
