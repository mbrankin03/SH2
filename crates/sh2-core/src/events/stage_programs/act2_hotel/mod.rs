//! Act 2 Lakeview Hotel Normal & Otherworld (`Stages 39..=47`) `ev_prog` table & bespoke coroutine handlers.
//! All `va`, `demo_no`, `msg_id`, `se_ids`, `flags_set`, `flags_clr`, and `ending_bit`
//! fields are extracted 1:1 from retail `sh2pc.exe` `Stage_Data::ev_prog`.

mod hotel_normal;
mod hotel_otherworld;

pub use hotel_normal::HOTEL_NORMAL_SPECS;
pub use hotel_otherworld::HOTEL_OTHERWORLD_SPECS;

use super::StaticProgSpec;

/// Returns the binary-verified `StaticProgSpec` slice for `stage`.
#[must_use]
pub fn specs_for_stage(stage: u8) -> &'static [StaticProgSpec] {
    match stage {
        39..=42 => HOTEL_NORMAL_SPECS,
        43..=47 => HOTEL_OTHERWORLD_SPECS,
        _ => &[],
    }
}

use crate::config::RiddleDifficulty;
use crate::cutaway::CutawayOverlayEngine;
use crate::endings::{
    EndingEvalFlags, EndingPointTracker, MainEndingKind, PlayingInfo, FLAG_ENDING_IN_WATER,
    FLAG_ENDING_LEAVE, FLAG_ENDING_MARIA, FLAG_ENDING_REBIRTH, REBIRTH_RITUAL_ITEM_IDS,
};
use crate::inventory::InventoryManager;
use crate::world::{ElevatorFloor, ElevatorKind, MultiFloorElevatorPanel};

use super::super::{EventFlags, ProgContext, PuzzleState};
use super::{elevator, puzzles_act2, ProgTickOut};

/// Bespoke interactive handlers for Act 2 Lakeview Hotel (`Stages 39..=47`), including
/// `EvProgEndingJudge` (`Stage 44 #6`, `sh2pc.exe` `0x00576490..0x0057672a`), interactive
/// Music Box / Briefcase / VCR puzzles, and the Hotel Employee Elevator panel
/// (`Stage 41 #4`/`0x57a5c0`, `Stage 43 #1`/`0x577620`).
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
    enable_sh2ee_world_fixes: bool,
    out: &mut ProgTickOut,
) -> bool {
    match (p.stage, p.prog_no) {
        // Stage 40 #5: Hotel Lobby 3 Music Boxes (`EvProgOrgel` `0x0057c2a0`)
        (40, 5) => {
            puzzles_act2::tick_hotel_music_box(
                p,
                down,
                flags,
                inventory,
                riddle,
                enable_sh2ee_world_fixes,
                out,
            );
            true
        }
        // Stage 41 #10: Hotel Room 204 4-Drum Briefcase (`0x0057adf0` / `0x00579be0`)
        (41, 10) => {
            puzzles_act2::tick_hotel_briefcase(p, down, flags, puzzle, inventory, overlay, out);
            true
        }
        // Stage 42 #3: Hotel Room 312 VCR (`EvProgMemoryOfMurder` `0x00577dd0`)
        (42, 3) => {
            puzzles_act2::tick_room312_vcr(
                p,
                down,
                flags,
                inventory,
                overlay,
                enable_sh2ee_world_fixes,
                out,
            );
            true
        }
        // Stage 44 #6: `EvProgEndingJudge` (`sh2pc.exe` `0x00576490..0x0057672a`).
        // Evaluates Leave / Maria / In Water / Rebirth and sets the ending-selection flag
        // (`618`=Leave, `619`=Maria, `620`=In Water, `621`=Rebirth in `0x1f7aa2c`) WITHOUT
        // triggering the ending directly (the final boss & ending stage run after this).
        (44, 6) => {
            if let (Some(info), Some(tracker)) = (playing_info, ending_tracker) {
                let rebirth_count = REBIRTH_RITUAL_ITEM_IDS
                    .iter()
                    .filter(|&&id| inventory.has_item(id))
                    .count() as u8;
                let eval_flags = EndingEvalFlags::from_event_flags(flags, rebirth_count);
                let report = tracker.evaluate(info, eval_flags);
                out.evaluated_main_ending = Some(report.selected_ending);
                let ending_flag = match report.selected_ending {
                    MainEndingKind::Leave => FLAG_ENDING_LEAVE,
                    MainEndingKind::Maria => FLAG_ENDING_MARIA,
                    MainEndingKind::InWater => FLAG_ENDING_IN_WATER,
                    MainEndingKind::Rebirth => FLAG_ENDING_REBIRTH,
                };
                flags.set(ending_flag, true);
            }
            out.finished = true;
            true
        }
        // Lakeview Hotel Employee Elevator panel (`sh2pc.exe` Stage 41 #4 `0x0057a5c0`,
        // Stage 43 #1 `0x00577620`, `FUN_004a2a50` `0x0057a671`).
        (41, 4) | (43, 1) => {
            let current_floor = if p.stage == 43 {
                ElevatorFloor::Basement1
            } else {
                ElevatorFloor::Floor2
            };
            elevator::tick_elevator_panel_prog(
                p,
                down,
                dt,
                ElevatorKind::HotelEmployee,
                current_floor,
                enable_sh2ee_world_fixes,
                flags,
                inventory,
                overlay,
                active_elevator,
                out,
            )
        }
        _ => false,
    }
}
