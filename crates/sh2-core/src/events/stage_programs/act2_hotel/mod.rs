//! Act 2 Lakeview Hotel Normal & Otherworld (`Stages 39..=47`) `ev_prog` table & bespoke coroutine handlers.
//! All `va`, `demo_no`, `msg_id`, `se_ids`, `flags_set`, `flags_clr`, and `ending_bit`
//! fields are extracted 1:1 from retail `sh2pc.exe` `Stage_Data::ev_prog`.

mod hotel_normal;
mod hotel_otherworld;
mod prog_normal;
mod prog_otherworld;

pub use hotel_normal::HOTEL_NORMAL_SPECS;
pub use hotel_otherworld::{
    HOTEL_OTHERWORLD_SPECS, STG44_FLAG_TWIN_PH_DEFEATED, STG44_FLAG_TWIN_PH_SUICIDE_READY,
    STG44_ITEM_MARYS_LETTER, STG44_TWIN_PH_BOSS_SPAWNS, STG44_TWIN_PH_DEAD_SPAWNS,
    STG44_TWIN_PH_ID_LEFT, STG44_TWIN_PH_ID_RIGHT, STG44_TWIN_PH_KIND,
    STG44_TWIN_PH_POST_INTRO_JAMES_POSE,
};
pub use prog_otherworld::{FIRE_WALL_ATTACK_KIND, FIRE_WALL_DAMAGE_HP_RATIO};

use crate::config::RiddleDifficulty;
use crate::cutaway::CutawayOverlayEngine;
use crate::endings::{EndingPointTracker, PlayingInfo, UfoSlideShowPlayer};
use crate::events::stages_act2::ElevatorCupboardState;
use crate::inventory::InventoryManager;
use crate::world::MultiFloorElevatorPanel;

use super::super::{EventFlags, ProgContext, PuzzleState};
use super::cutaway_helpers::{tick_cutaway_msg_prog, CutawayMsgSpec};
use super::{ProgTickOut, StaticProgSpec};

/// Returns the binary-verified `StaticProgSpec` slice for `stage`.
#[must_use]
pub fn specs_for_stage(stage: u8) -> &'static [StaticProgSpec] {
    match stage {
        39..=42 => HOTEL_NORMAL_SPECS,
        43..=47 => HOTEL_OTHERWORLD_SPECS,
        _ => &[],
    }
}

/// Bespoke interactive handlers for Act 2 Lakeview Hotel (`Stages 39..=47`), split into
/// [`prog_normal`] (`Stages 39..=42`) and [`prog_otherworld`] (`Stages 43..=47`) per `AGENTS.md` §2.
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
    playing_info: Option<&PlayingInfo>,
    ending_tracker: Option<&EndingPointTracker>,
    active_elevator: Option<&mut Option<MultiFloorElevatorPanel>>,
    cupboard: &mut ElevatorCupboardState,
    ufo_slideshow: &mut Option<UfoSlideShowPlayer>,
    enable_sh2ee_world_fixes: bool,
    out: &mut ProgTickOut,
) -> bool {
    // Stage 45 #2 (`sh2pc.exe` `0x00575aa0`): Hotel Otherworld Reading Room Crimson Ceremony book
    // (`EvSubItemGet(0x4b = 75)` at `0x00575af8`, cutaway `data/pic/htl/p_redreling.tex` at
    // `0x007d1118`, `anim 0x65`, dimmed `msg 1` at `0x00575bfd`).
    if (p.stage, p.prog_no) == (45, 2) {
        tick_cutaway_msg_prog(
            p,
            down,
            flags,
            inventory,
            overlay,
            out,
            &CutawayMsgSpec {
                pic: "htl_p_redreling",
                pre_msg: None,
                cancel_aborts_pre_msg: false,
                post_msg: Some(1),
                pickup_anim: Some(0x0065),
                pre_item_get: Some(75),
                complete_flags: &[],
            },
        );
        return true;
    }
    match p.stage {
        39..=42 => prog_normal::tick_normal(
            p,
            down,
            dt,
            flags,
            puzzle,
            inventory,
            overlay,
            riddle,
            active_elevator,
            cupboard,
            ufo_slideshow,
            enable_sh2ee_world_fixes,
            out,
        ),
        43..=47 => prog_otherworld::tick_otherworld(
            p,
            down,
            dt,
            flags,
            inventory,
            overlay,
            playing_info,
            ending_tracker,
            active_elevator,
            enable_sh2ee_world_fixes,
            out,
        ),
        _ => false,
    }
}
