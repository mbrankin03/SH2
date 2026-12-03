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
use crate::endings::{
    EndingEvalFlags, EndingPointTracker, MainEndingKind, PlayingInfo, FLAG_ENDING_IN_WATER,
    FLAG_ENDING_LEAVE, FLAG_ENDING_MARIA, FLAG_ENDING_REBIRTH, REBIRTH_RITUAL_ITEM_IDS,
};
use crate::inventory::InventoryManager;
use crate::world::{ElevatorFloor, ElevatorKind, MultiFloorElevatorPanel};

use super::super::{EventFlags, ProgContext, PROG_KEY_A, PROG_KEY_B, PROG_KEY_DOWN, PROG_KEY_UP};
use super::ProgTickOut;

/// Bespoke interactive handlers for Act 2 Lakeview Hotel (`Stages 39..=47`), including
/// `EvProgEndingJudge` (`Stage 44 #6`, `sh2pc.exe` `0x00576490..0x0057672a`) and the Hotel
/// Employee Elevator panel (`Stage 41 #4`/`0x57a674`, `Stage 41 #10`/`0x57aefd`, `Stage 43 #1`/`0x5776d4`).
#[allow(clippy::too_many_arguments)]
pub(super) fn tick_bespoke(
    p: &mut ProgContext,
    down: u32,
    flags: &mut EventFlags,
    inventory: &InventoryManager,
    _riddle: RiddleDifficulty,
    playing_info: Option<&PlayingInfo>,
    ending_tracker: Option<&EndingPointTracker>,
    active_elevator: Option<&mut Option<MultiFloorElevatorPanel>>,
    out: &mut ProgTickOut,
) -> bool {
    match (p.stage, p.prog_no) {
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
        // Lakeview Hotel Employee Elevator panel (`sh2pc.exe` `FUN_004a2a50` callers:
        // Stage 41 #4 `0x0057a674`, Stage 41 #10 `0x0057aefd`, Stage 43 #1 `0x005776d4`).
        (41, 4 | 10) | (43, 1) => {
            let Some(slot) = active_elevator else {
                return false;
            };
            let current_floor = if p.stage == 43 {
                ElevatorFloor::Basement1
            } else {
                ElevatorFloor::Floor2
            };
            match p.step {
                0 => {
                    p.locked = true;
                    *slot = Some(MultiFloorElevatorPanel::new(
                        ElevatorKind::HotelEmployee,
                        current_floor,
                        false,
                    ));
                    p.step = 1;
                    out.finished = false;
                }
                1 => {
                    if let Some(panel) = slot.as_mut() {
                        if (down & PROG_KEY_UP) != 0 {
                            panel.move_cursor(-1);
                        } else if (down & PROG_KEY_DOWN) != 0 {
                            panel.move_cursor(1);
                        }
                    }
                    if (down & (PROG_KEY_A | PROG_KEY_B)) != 0 {
                        *slot = None;
                        p.locked = false;
                        out.finished = true;
                    } else {
                        out.finished = false;
                    }
                }
                _ => out.finished = true,
            }
            true
        }
        _ => false,
    }
}
