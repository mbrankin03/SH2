//! Bespoke `ev_prog` coroutine handlers for Brookhaven Hospital Normal (`Stages 18..=21`).
//!
//! Verified 1:1 against retail PC `sh2pc.exe`:
//! - `(19, 2)` `EvProgCarbonPaper` (`0x0058faf0`): BCD box code cutaway (`hsp_p_carbon`), SE `0x4a4a`,
//!   `flag(613)` / `msg 23` (Easy/Normal) or `flag(183)` / `msg 8` (Hard/Extra).
//! - `(19, 4)` `EvProgNeedleInAnimal` (`0x0058fec0`): Teddy Bear `Bent needle` (`54`) + `flag(170)`.
//! - `(20, 4)` `EvProgGuruguruNumber` (`0x0058eec0`): Wall blood code (`hsp_p_boxnumber`) + `flag(192)`.
//! - `(20, 5..=8)` Shower Room Drain (`0x0058dba0`, `0x0058da90`, `0x0058dcb0`, `0x0058dee0`):
//!   `EvProgOnlyHair` (`msg 11`), `EvProgOnlyNeedle` (`msg 12`), `EvProgInShowerDrain` (`msg 8/9`),
//!   `EvProgFishKey` (consumes combo `87`, grants `Elevator key` `37`, sets `flag(172)`, `demo_no = 37`).
//! - `(20, 9)` `EvProgBoxWithKey` (`0x0058f100`): Louise Box 4-lock puzzle (`puzzles_act1::tick_louise_box`).
//! - `(20, 11)` `EvProgSetPassNumberT` (`0x0058f910`): 3F Wing Keypad (`puzzles_act1::tick_hospital_wing_keypad`).
//! - `(21, 1)` Hospital Normal Elevator (`0x0058d2b0`): `elevator::tick_elevator_panel_prog`.
//! - `(21, 3)` `EvProgTriheadOnRoof` (`0x0058cad0`): Roof PH ambush (`demo_no = 35`, HP drop `0.7`/`0.05`,
//!   clears `flag(200)`, sets `flag(203)`).

use crate::config::RiddleDifficulty;
use crate::cutaway::CutawayOverlayEngine;
use crate::events::stages_act1::{
    act1_inspect_teddy_bear, act1_interact_shower_drain, act1_read_carbon_paper_memo,
    act1_read_louise_wall_blood_code, Act1ShowerDrainOutcome, ACT1_COMBO_HAIR_AND_NEEDLE,
    ACT1_FLAG_ROOF_DOOR_LOCKED_BEHIND, ACT1_FLAG_ROOF_PYRAMID_HEAD_PUSHED, ACT1_ITEM_BENT_NEEDLE,
    ACT1_ITEM_PIECE_OF_HAIR,
};
use crate::inventory::InventoryManager;
use crate::world::{ElevatorFloor, ElevatorKind, MultiFloorElevatorPanel};

use super::super::super::{EventFlags, ProgContext, PuzzleState, PROG_KEY_A, PROG_KEY_B};
use super::super::{elevator, puzzles_act1, ProgTickOut};

/// Sound effect `0x4a4a`: 2F Examining Room Carbon Paper rustle (`sh2pc.exe` `0x0058faf0`).
const SE_CARBON_PAPER: u32 = 0x4a4a;

/// Dispatches bespoke handlers for Brookhaven Hospital Normal (`Stages 18..=21`).
#[allow(clippy::too_many_arguments)]
pub(super) fn tick_normal_bespoke(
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
        // Stage 19 #2 (`0x0058faf0`): 2F Carbon Paper memo (`EvProgCarbonPaper`).
        // Matches `EvSubPictureDisplay` (`SLUS_202.28` `0x001aca00` / `sh2pc.exe` `0x004a3600`):
        // step `0` opens unobstructed `hsp_p_carbon` cutaway + SE `0x4a4a`, step `1` waits for
        // Confirm/Cancel to show memo message, step `2` dismisses message & closes cutaway.
        (19, 2) => {
            match p.step {
                0 => {
                    p.locked = true;
                    overlay.set_picture(Some("hsp_p_carbon"), flags);
                    out.sound_effects.push(SE_CARBON_PAPER);
                    p.step = 1;
                    out.finished = false;
                }
                1 => {
                    if (down & (PROG_KEY_A | PROG_KEY_B)) != 0 {
                        let (msg_id, _) = act1_read_carbon_paper_memo(riddle, puzzle, flags);
                        out.active_message_id = Some(i32::from(msg_id));
                        p.step = 2;
                    }
                    out.finished = false;
                }
                2 => {
                    if (down & (PROG_KEY_A | PROG_KEY_B)) != 0 {
                        overlay.set_picture(None, flags);
                        out.active_message_id = None;
                        p.locked = false;
                        out.finished = true;
                    } else {
                        out.finished = false;
                    }
                }
                _ => {
                    overlay.set_picture(None, flags);
                    out.active_message_id = None;
                    p.locked = false;
                    out.finished = true;
                }
            }
            true
        }
        // Stage 19 #4 (`0x0058fec0`): 2F Women's Locker Room Teddy Bear (`EvProgNeedleInAnimal`).
        (19, 4) => {
            p.locked = true;
            if !act1_inspect_teddy_bear(flags, inventory) {
                p.flag_set = false;
            }
            p.locked = false;
            out.finished = true;
            true
        }
        // Stage 20 #4 (`0x0058eec0`): 3F Special Treatment Room Wall Blood Code (`EvProgGuruguruNumber`).
        (20, 4) => {
            match p.step {
                0 => {
                    p.locked = true;
                    act1_read_louise_wall_blood_code(flags);
                    overlay.set_picture(Some("hsp_p_boxnumber"), flags);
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
                _ => {
                    overlay.set_picture(None, flags);
                    p.locked = false;
                    out.finished = true;
                }
            }
            true
        }
        // Stage 20 #5 (`0x0058dba0`): Shower Drain with Piece of Hair alone (`EvProgOnlyHair`, msg 11).
        (20, 5) => {
            tick_shower_drain_msg(
                p,
                down,
                Some(ACT1_ITEM_PIECE_OF_HAIR),
                flags,
                inventory,
                out,
            );
            true
        }
        // Stage 20 #6 (`0x0058da90`): Shower Drain with Bent Needle alone (`EvProgOnlyNeedle`, msg 12).
        (20, 6) => {
            tick_shower_drain_msg(p, down, Some(ACT1_ITEM_BENT_NEEDLE), flags, inventory, out);
            true
        }
        // Stage 20 #7 (`0x0058dcb0`): Shower Drain bare inspection (`EvProgInShowerDrain`, msg 8 or 9).
        (20, 7) => {
            tick_shower_drain_msg(p, down, None, flags, inventory, out);
            true
        }
        // Stage 20 #8 (`0x0058dee0`): Shower Drain key fishing with Hair+Needle combo `87` (`EvProgFishKey`).
        (20, 8) => {
            p.locked = true;
            match p.with_pre_consumed_item(inventory, |inv| {
                act1_interact_shower_drain(Some(ACT1_COMBO_HAIR_AND_NEEDLE), flags, inv)
            }) {
                Act1ShowerDrainOutcome::FishedElevatorKey => {
                    out.requested_demo = Some(37);
                }
                _ => {
                    p.flag_set = false;
                }
            }
            p.locked = false;
            out.finished = true;
            true
        }
        // Stage 20 #9 (`0x0058f100`): Brookhaven 2F Room S14 4-Lock Louise Box (`EvProgBoxWithKey`).
        (20, 9) => {
            puzzles_act1::tick_louise_box(p, down, flags, puzzle, inventory, overlay, out);
            true
        }
        // Stage 20 #11 (`0x0058f910` / `0x0058ea40`): Brookhaven 3F Patient Wing Keypad (`EvProgSetPassNumberT`).
        (20, 11) => {
            puzzles_act1::tick_hospital_wing_keypad(p, down, flags, riddle, overlay, out);
            true
        }
        // Stage 21 #1 (`0x0058d2b0` / `0x0058c650`): Brookhaven Hospital Normal Elevator Panel.
        (21, 1) => elevator::tick_elevator_panel_prog(
            p,
            down,
            dt,
            ElevatorKind::HospitalNormal,
            ElevatorFloor::Roof,
            enable_sh2ee_world_fixes,
            flags,
            inventory,
            overlay,
            active_elevator,
            out,
        ),
        // Stage 21 #3 (`0x0058cad0`): Roof Pyramid Head ambush (`EvProgTriheadOnRoof`, `demo_no = 35`).
        // In `sh2pc.exe`, step `0x0d` (`0x0058caee`) applies the `0.7`/`0.05` HP drop immediately after
        // `demo_no = 35` (`kanaami.dds`) finishes; emitting `out.apply_roof_ph_push = true` here
        // ensures the exact `act1_apply_roof_pyramid_head_push` formula always applies even if the
        // player skips `kanaami.dds`, while clearing `flag(200)` and setting `flag(203)`.
        (21, 3) => {
            p.locked = true;
            flags.set(ACT1_FLAG_ROOF_DOOR_LOCKED_BEHIND, false);
            flags.set(ACT1_FLAG_ROOF_PYRAMID_HEAD_PUSHED, true);
            out.apply_roof_ph_push = true;
            out.requested_demo = Some(35);
            // `sh2pc.exe` `0x0058cb90`: `DAT_0079b830 = 1` after roof PH ambush.
            out.set_can_quicksave = Some(true);
            p.locked = false;
            out.finished = true;
            true
        }
        _ => false,
    }
}

/// Shared message-dismiss helper for Shower Drain `#5` (`EvProgOnlyHair`), `#6` (`EvProgOnlyNeedle`),
/// and `#7` (`EvProgInShowerDrain`).
fn tick_shower_drain_msg(
    p: &mut ProgContext,
    down: u32,
    used_item: Option<u8>,
    flags: &mut EventFlags,
    inventory: &mut InventoryManager,
    out: &mut ProgTickOut,
) {
    match p.step {
        0 => {
            p.locked = true;
            p.flag_set = false;
            let msg_id = match act1_interact_shower_drain(used_item, flags, inventory) {
                Act1ShowerDrainOutcome::Inspected { message_id } => Some(i32::from(message_id)),
                Act1ShowerDrainOutcome::HairOnlyUseless => Some(11),
                Act1ShowerDrainOutcome::NeedleOnlyTooShort => Some(12),
                _ => None,
            };
            if let Some(id) = msg_id {
                out.active_message_id = Some(id);
                p.step = 1;
                out.finished = false;
            } else {
                p.locked = false;
                out.finished = true;
            }
        }
        1 => {
            if (down & (PROG_KEY_A | PROG_KEY_B)) != 0 {
                out.active_message_id = None;
                p.locked = false;
                out.finished = true;
            } else {
                out.finished = false;
            }
        }
        _ => {
            out.active_message_id = None;
            p.locked = false;
            out.finished = true;
        }
    }
}
