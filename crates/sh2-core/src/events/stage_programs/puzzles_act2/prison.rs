//! Historical Society / Delusion & Toluca Prison interactive puzzles (`Stages 30, 32`).

use crate::cutaway::CutawayOverlayEngine;
use crate::events::stages_act2::{
    apply_prison_scaffold_tablet, RoachKeypadOutcome, RoachKeypadState, ITEM_TABLET_GLUTTONOUS_PIG,
    ITEM_TABLET_OPPRESSOR, ITEM_TABLET_SEDUCTRESS,
};
use crate::events::{
    EventFlags, ProgContext, PuzzleState, PROG_KEY_A, PROG_KEY_B, PROG_KEY_LEFT, PROG_KEY_RIGHT,
};
use crate::inventory::InventoryManager;

use super::super::puzzles_act1::move_grid_3x3;
use super::super::ProgTickOut;

/// Stage 30 `#4`: Delusion 3 Roach Room 3x3 Keypad (`sh2pc.exe` `0x005872a0` / `0x00586910`).
///
/// - `work[0]`: 3x3 cursor (`0..=8`).
/// - `work[1]`: packed entered digits (4 bits each).
/// - `work[2]`: number of digits currently entered (`0..=2`).
pub(crate) fn tick_roach_keypad(
    p: &mut ProgContext,
    down: u32,
    flags: &mut EventFlags,
    puzzle: &PuzzleState,
    overlay: &mut CutawayOverlayEngine,
    out: &mut ProgTickOut,
) {
    match p.step {
        0 => {
            p.locked = true;
            p.work = [0, 0, 0, 0];
            overlay.set_picture(Some("dls_p_panelrun"), flags);
            p.step = 1;
            out.finished = false;
        }
        1 => {
            if (down & PROG_KEY_B) != 0 {
                overlay.set_picture(None, flags);
                p.flag_set = false;
                p.locked = false;
                out.finished = true;
                return;
            }
            p.work[0] = move_grid_3x3(p.work[0], down);
            if (down & PROG_KEY_A) != 0 {
                let mut state = RoachKeypadState::new();
                let mut scratch_flags = flags.clone();
                let count = p.work[2].clamp(0, 2) as usize;
                let packed = p.work[1] as u32;
                for i in 0..count {
                    let prev_btn = ((packed >> (i * 4)) & 0x0f) as u8;
                    let _ = state.press_button(prev_btn, puzzle, &mut scratch_flags);
                }
                let btn = p.work[0].clamp(0, 8) as u8;
                match state.press_button(btn, puzzle, flags) {
                    RoachKeypadOutcome::DigitAccepted {
                        digits_entered,
                        se_id,
                    } => {
                        out.sound_effects.push(se_id);
                        let shift = (usize::from(digits_entered - 1)) * 4;
                        p.work[1] =
                            ((packed & !(0x0fu32 << shift)) | (u32::from(btn) << shift)) as i32;
                        p.work[2] = i32::from(digits_entered);
                    }
                    RoachKeypadOutcome::Unlocked { se_id } => {
                        overlay.set_picture(None, flags);
                        out.sound_effects.push(se_id);
                        p.work[1] = 0;
                        p.work[2] = 0;
                        p.locked = false;
                        out.finished = true;
                        return;
                    }
                    RoachKeypadOutcome::Rejected { se_id } => {
                        out.sound_effects.push(se_id);
                        p.work[1] = 0;
                        p.work[2] = 0;
                    }
                    RoachKeypadOutcome::InvalidButton => {}
                }
            }
            out.finished = false;
        }
        _ => {
            overlay.set_picture(None, flags);
            p.locked = false;
            out.finished = true;
        }
    }
}

/// Stage 32 `#4`: Toluca Prison Yard 3-Tablet Gallows (`sh2pc.exe` `0x005847b0`).
///
/// - `work[0]`: highlighted tablet slot (`0` = Oppressor `59`, `1` = Gluttonous Pig `60`, `2` = Seductress `61`).
pub(crate) fn tick_prison_gallows(
    p: &mut ProgContext,
    down: u32,
    flags: &mut EventFlags,
    inventory: &mut InventoryManager,
    overlay: &mut CutawayOverlayEngine,
    out: &mut ProgTickOut,
) {
    const TABLETS: [u8; 3] = [
        ITEM_TABLET_OPPRESSOR,
        ITEM_TABLET_GLUTTONOUS_PIG,
        ITEM_TABLET_SEDUCTRESS,
    ];
    match p.step {
        0 => {
            p.locked = true;
            p.work = [0, 0, 0, 0];
            p.restore_pre_consumed_item_for_puzzle(inventory);
            overlay.set_picture(Some("dls_p_tablet"), flags);
            p.step = 1;
            out.finished = false;
        }
        1 => {
            if (down & PROG_KEY_B) != 0 {
                overlay.set_picture(None, flags);
                p.flag_set = false;
                p.locked = false;
                out.finished = true;
                return;
            }
            if (down & PROG_KEY_LEFT) != 0 {
                p.work[0] = (p.work[0] + 2) % 3;
            } else if (down & PROG_KEY_RIGHT) != 0 {
                p.work[0] = (p.work[0] + 1) % 3;
            }
            if (down & PROG_KEY_A) != 0 {
                let selected = TABLETS[p.work[0].clamp(0, 2) as usize];
                let candidate = [92u8, 89, 90, 91]
                    .into_iter()
                    .find(|&id| inventory.has_item(id))
                    .unwrap_or(selected);
                if let Some(res) = apply_prison_scaffold_tablet(candidate, flags, inventory) {
                    out.sound_effects.push(res.insert_se_id);
                    if let Some(scream) = res.completion_se_id {
                        out.sound_effects.push(scream);
                    }
                    if res.puzzle_completed {
                        overlay.set_picture(None, flags);
                        p.locked = false;
                        out.finished = true;
                        return;
                    }
                }
            }
            out.finished = false;
        }
        _ => {
            overlay.set_picture(None, flags);
            p.locked = false;
            out.finished = true;
        }
    }
}
