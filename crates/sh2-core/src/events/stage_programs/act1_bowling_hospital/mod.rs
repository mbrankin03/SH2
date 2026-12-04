//! Act 1 Bowling, Heaven Night & Brookhaven Hospital (`Stages 15..=27`) `ev_prog` table & bespoke coroutine handlers.
//! All `va`, `demo_no`, `msg_id`, `se_ids`, `flags_set`, `flags_clr`, and `ending_bit`
//! fields are extracted 1:1 from retail `sh2pc.exe` `Stage_Data::ev_prog`.

mod bowling;
mod hospital_normal;
mod hospital_otherworld;

pub use bowling::BOWLING_SPECS;
pub use hospital_normal::HOSPITAL_NORMAL_SPECS;
pub use hospital_otherworld::HOSPITAL_OTHERWORLD_SPECS;

use super::StaticProgSpec;

/// Returns the binary-verified `StaticProgSpec` slice for `stage`.
#[must_use]
pub fn specs_for_stage(stage: u8) -> &'static [StaticProgSpec] {
    match stage {
        15..=17 => BOWLING_SPECS,
        18..=22 => HOSPITAL_NORMAL_SPECS,
        23..=27 => HOSPITAL_OTHERWORLD_SPECS,
        _ => &[],
    }
}

use crate::config::RiddleDifficulty;
use crate::cutaway::CutawayOverlayEngine;
use crate::inventory::InventoryManager;
use crate::world::{ElevatorFloor, ElevatorKind, MultiFloorElevatorPanel, PushableObjectKind};

use super::super::{EventFlags, ProgContext, PuzzleState, PROG_KEY_A, PROG_KEY_B};
use super::{elevator, puzzles_act1, ProgTickOut};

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
    match (p.stage, p.prog_no) {
        // Stage 19 #4: Hospital 3F carbon paper memo (`s19_carbon_number`)
        (19, 4) => {
            match p.step {
                0 => {
                    p.locked = true;
                    overlay.set_picture(Some("hsp_p_carbon"), flags);
                    p.step = 1;
                    out.finished = false;
                }
                1 => {
                    if (down & (PROG_KEY_A | PROG_KEY_B)) != 0 {
                        overlay.set_picture(None, flags);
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
        // Stage 20 #5: Hospital 3F wall blood symbols (`s20_guruguru_number`)
        (20, 5) => {
            match p.step {
                0 => {
                    p.locked = true;
                    overlay.set_picture(Some("hsp_p_boxnumber"), flags);
                    flags.set(203, true);
                    p.step = 1;
                    out.finished = false;
                }
                1 => {
                    if (down & (PROG_KEY_A | PROG_KEY_B)) != 0 {
                        overlay.set_picture(None, flags);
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
        // Stage 20 #10: Shower drain key fishing with combined Bent needle + Piece of hair (`87`)
        (20, 10) => {
            p.locked = true;
            inventory.item_lose(87);
            inventory.item_get_now(37); // Elevator key
            flags.set(210, true);
            out.sound_effects.push(0x2b21);
            p.locked = false;
            out.finished = true;
            true
        }
        // Stage 26 #2: Brookhaven Otherworld B1 Storeroom shelf push (`sh2pc.exe` `0x00588220` / `0x00588370`, `flag 223`)
        (26, 2) => {
            p.locked = true;
            if !PushableObjectKind::HospitalB1StoreroomShelf.trigger_push(flags) {
                p.flag_set = false;
            }
            p.locked = false;
            out.finished = true;
            true
        }
        // Stage 20 #9: Brookhaven 2F Room S14 4-Lock Louise Box (`sh2pc.exe` `0x0058f100`)
        (20, 9) => {
            puzzles_act1::tick_louise_box(p, down, flags, puzzle, inventory, overlay, out);
            true
        }
        // Stage 20 #11: Brookhaven 3F Patient Wing Keypad (`sh2pc.exe` `0x0058f910` / `0x0058ea40`)
        (20, 11) => {
            puzzles_act1::tick_hospital_wing_keypad(p, down, flags, riddle, out);
            true
        }
        // Stage 25 #3: Brookhaven 3F Otherworld Quiz Chest (`sh2pc.exe` `0x0058a510` / `0x00589820`)
        (25, 3) => {
            puzzles_act1::tick_quiz_chest(p, down, flags, overlay, out);
            true
        }
        // Brookhaven Hospital Normal & Otherworld Elevator Panels (`SLUS_202.28` `0x0024ab80`,
        // `sh2pc.exe` Stage 21 #1 `0x0058d2b0` / `0x0058c650`, Stage 26 #5 `0x00588c90` / `0x00588420`).
        (21, 1) | (26, 5) => {
            let (kind, current_floor) = if p.stage == 21 {
                (ElevatorKind::HospitalNormal, ElevatorFloor::Roof)
            } else {
                (ElevatorKind::HospitalOtherworld, ElevatorFloor::Basement1)
            };
            elevator::tick_elevator_panel_prog(
                p,
                down,
                dt,
                kind,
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
