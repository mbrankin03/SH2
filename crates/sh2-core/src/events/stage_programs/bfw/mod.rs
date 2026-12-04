//! *Born from a Wish* (`Stages 53..=58`) `ev_prog` table & bespoke coroutine handlers.
//!
//! Decomposed into cohesive submodules (`AGENTS.md` §2):
//! - [`specs`]: Binary-verified `sh2pc.exe` `Stage_Data::ev_prog` descriptors (`BFW_SPECS`).
//! - [`heaven_town`]: Stages `53..=54` (Heaven's Night intro `demo 99`, Town West / Rosewater Park ending `demo 105`).
//! - [`mansion_1f`]: Stage `55` (Baldwin Mansion 1F cutaways, `WishGravestonePuzzle` `#6`, Ernest `demos 102/104`).
//! - [`mansion_2f_bf_ap`]: Stages `56..=58` (Mansion 2F/Attic `demos 100/101`, candle `0x4293` + `flag 710`,
//!   Birthday Card `#7`, voices `#9..#13`, Basement `#1`, Blue Creek `#2`).
//!
//! Standard item pickups/uses and map pickups (`(53,2)`, `(55,1)`, `(55,4)`, `(55,5)`, `(55,9)`,
//! `(56,3)`, `(56,4)` SE `0x4a3b`, `(56,5)`, `(58,1)`, `(58,3)`) return `false` from
//! [`tick_bespoke`] so [`super::static_runner::tick_static_prog_spec`] executes them 1:1.

mod heaven_town;
mod mansion_1f;
mod mansion_2f_bf_ap;
mod specs;

pub use specs::BFW_SPECS;

use crate::cutaway::CutawayOverlayEngine;
use crate::events::{EventFlags, ProgContext};
use crate::inventory::InventoryManager;

use super::ProgTickOut;

/// Dispatches bespoke interactive handlers for *Born from a Wish* (`Stages 53..=58`).
pub(super) fn tick_bespoke(
    p: &mut ProgContext,
    down: u32,
    dt: f32,
    flags: &mut EventFlags,
    inventory: &mut InventoryManager,
    overlay: &mut CutawayOverlayEngine,
    out: &mut ProgTickOut,
) -> bool {
    match p.stage {
        53 | 54 => heaven_town::tick(p, flags, inventory, out),
        55 => mansion_1f::tick(p, down, flags, inventory, overlay, out),
        56..=58 => mansion_2f_bf_ap::tick(p, down, dt, flags, inventory, overlay, out),
        _ => false,
    }
}
