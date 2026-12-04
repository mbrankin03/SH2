//! Live campaign interactive puzzle & multi-floor elevator HUD overlays (`SH2-254`).
//!
//! Pure `TextRasterizer` + `AtlasFont` rendering consuming `sh2-core`'s
//! [`sh2_core::world::MultiFloorElevatorPanel`] and
//! [`sh2_core::events::stage_programs::ActivePuzzleHudSnapshot`].

mod elevator;
mod overlays;
#[cfg(test)]
mod tests;

pub use elevator::{draw_elevator_panel_hud, gs_tint_to_rgba};
pub use overlays::draw_puzzle_hud;
