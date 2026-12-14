//! Act 1 Bowling, Heaven Night & Brookhaven Hospital (`Stages 15..=27`) `ev_prog` table & bespoke coroutine handlers.
//! All `va`, `demo_no`, `msg_id`, `se_ids`, `flags_set`, `flags_clr`, and `ending_bit`
//! fields are extracted 1:1 from retail `sh2pc.exe` `Stage_Data::ev_prog`.

mod bespoke_normal;
mod bespoke_otherworld;
mod bowling;
mod cutaways;
mod hospital_normal;
mod hospital_otherworld;

pub use bespoke_otherworld::{
    CHARA_KIND_FLESH_LIPS, CHARA_KIND_PYRAMID_HEAD_CHASE, STAGE22_FLESH_LIPS_SPAWNS,
    STAGE27_PH_CHASE_SPAWN,
};
pub use bowling::BOWLING_SPECS;
pub use hospital_normal::HOSPITAL_NORMAL_SPECS;
pub use hospital_otherworld::HOSPITAL_OTHERWORLD_SPECS;

use crate::config::RiddleDifficulty;
use crate::cutaway::CutawayOverlayEngine;
use crate::inventory::InventoryManager;
use crate::world::MultiFloorElevatorPanel;

use super::super::{EventFlags, ProgContext, PuzzleState};
use super::{ProgTickOut, StaticProgSpec};

/// Returns the binary-verified `StaticProgSpec` slice for `stage`.
///
/// Matches `SLUS_202.28` `StgOverlayGetStageData` (`0x00228670`):
/// - `15..=17`: Bowling & Heaven's Night (`stg_bowling`, `stg_to_heaven`, `stg_heaven_night`)
/// - `18..=21`: Brookhaven Hospital Normal (`stg_hospital_1f_f..rf_f`)
/// - `22..=27`: Brookhaven Hospital Otherworld (`stg_hospital_1fw_b..bf_b`, `stg_hospital_pass`)
#[must_use]
pub fn specs_for_stage(stage: u8) -> &'static [StaticProgSpec] {
    match stage {
        15..=17 => BOWLING_SPECS,
        18..=21 => HOSPITAL_NORMAL_SPECS,
        22..=27 => HOSPITAL_OTHERWORLD_SPECS,
        _ => &[],
    }
}

/// Bespoke interactive handlers for Act 1 Bowling, Heaven's Night & Brookhaven Hospital (`Stages 15..=27`).
#[allow(clippy::too_many_arguments)]
pub(super) fn tick_bespoke(
    p: &mut ProgContext,
    down: u32,
    dt: f32,
    flags: &mut EventFlags,
    puzzle: &mut PuzzleState,
    inventory: &mut InventoryManager,
    overlay: &mut CutawayOverlayEngine,
    riddle: RiddleDifficulty,
    active_elevator: Option<&mut Option<MultiFloorElevatorPanel>>,
    enable_sh2ee_world_fixes: bool,
    out: &mut ProgTickOut,
) -> bool {
    if cutaways::tick_hospital_cutaways(p, down, flags, inventory, overlay, out) {
        return true;
    }
    match p.stage {
        18..=21 => bespoke_normal::tick_normal_bespoke(
            p,
            down,
            dt,
            flags,
            puzzle,
            inventory,
            overlay,
            riddle,
            active_elevator,
            enable_sh2ee_world_fixes,
            out,
        ),
        22..=27 => bespoke_otherworld::tick_otherworld_bespoke(
            p,
            down,
            dt,
            flags,
            inventory,
            overlay,
            active_elevator,
            enable_sh2ee_world_fixes,
            out,
        ),
        _ => false,
    }
}
