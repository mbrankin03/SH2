//! Lakeview Hotel Normal (`Stages 39..=42`) bespoke `ev_prog` coroutine handlers (`SH2-251`).
//!
//! Verified 1:1 against retail PC `sh2pc.exe` `Stage_Data::ev_prog`:
//! - Stage 39 `#4` (`0x0057d3a0`): Bar Venus Tears Can Opener -> Lightbulb (`71`), `flag 385`, `demo 79`, `SE 0x44c5`.
//! - Stage 39 `#5` (`0x0057d880`): Bar Venus Tears Lightbulb (`71`) -> `flag 386`, `SE 0x4dc1`.
//! - Stage 39 `#6` (`0x0057d8b0`): Bar Venus Tears Bar Key (`46`) -> `flag 387`, `SE 0x4a3b`.
//! - Stage 40 `#5` (`0x0057c2a0`): 1F Lobby 3-Figurine Music Box (`EvProgOrgel`, all 4 riddle difficulties -> `48`).
//! - Stage 40 `#11` (`0x0057bce0`): Restaurant Laura (`demo 78`, `flags 528, 636`, `ItemGet(22)` Letter from Laura).
//! - Stage 41 `#1` (`0x00579050`): 2F Employee Elevator weight check (`flag 400` / `401`, `SE 0x44c4`).
//! - Stage 41 `#4` (`0x0057a5c0`): 2F Employee Elevator panel (`ElevatorKind::HotelEmployee`).
//! - Stage 41 `#5` (`0x00579330`): 2F Employee Elevator Cupboard withdraw (`EvProgGetBaggageInShelf`, `SE 0x2b21`).
//! - Stage 41 `#6` (`0x00579510`): 2F Employee Elevator Cupboard deposit (`EvProgPutBaggageForShelf`, `flag 416`, `SE 0x2b21`).
//! - Stage 41 `#7` (`0x0057aac0`): Cloakroom Fish Key (`47`) -> Room 204 Key (`44`), `flag 403`, `SE 0x44c0`/`0x44c1`.
//! - Stage 41 `#10` (`0x0057adf0` / `0x00579be0`): Room 204 Briefcase 4-letter drum lock -> Cinderella (`68`).
//! - Stage 41 `#11` (`0x0057b020`): Room 202 Thinner (`66`) on photo -> `flag 412`, `SE 0x44c2`.
//! - Stage 42 `#3` (`0x00577dd0`): Room 312 VCR (`EvProgMemoryOfMurder`, `demo 81` -> `murder.bik` -> `demo 82`, `flag 527`).
//! - Stage 42 `#5` (`0x00578c30`): Room 312 Window UFO Ending (`EvProgUfoMado`, 35-slide slideshow -> `0x20`).

use crate::config::RiddleDifficulty;
use crate::cutaway::CutawayOverlayEngine;
use crate::endings::UfoSlideShowPlayer;
use crate::events::stages_act2::{
    apply_bar_can_opener, apply_bar_key, apply_bar_lightbulb, apply_cloakroom_fish_key,
    apply_room202_thinner, try_board_employee_elevator, ElevatorCupboardState, SE_SHELF_TRANSFER,
};
use crate::events::{EventFlags, ProgContext, PuzzleState, PROG_KEY_A, PROG_KEY_B};
use crate::inventory::InventoryManager;
use crate::world::{ElevatorFloor, ElevatorKind, MultiFloorElevatorPanel};

use super::super::{elevator, puzzles_act2, ProgTickOut};

/// Letter from Laura item ID (`sh2pc.exe` `0x0057bfd1`: `push $0x16; call 0x49e7a0`).
const ITEM_LETTER_FROM_LAURA: u8 = 22;
/// Restaurant Laura cutscene completion flag (`sh2pc.exe` `0x0057bfd6`: `0x01f7aa0c |= 0x80000000` -> `flag 383`).
const FLAG_LAURA_RESTAURANT_LETTER: usize = 383;
/// UFO Ending current-run event flag (`sh2pc.exe` `0x00578ee2..0x00578ef3`: `0x01f7aa38 |= 0x800000` -> `flag 727`).
const FLAG_ENDING_UFO_COMPLETE: usize = 727;
/// Bar Venus Tears can-opening SFX (`sh2pc.exe` `0x0057d4ed`: `SeCallPos(0x44c5)`).
const SE_BAR_CAN_OPEN: u32 = 0x44c5;
/// Bar Venus Tears lightbulb socket SFX (`sh2pc.exe` `0x0057d880`: `19905` = `0x4dc1`).
const SE_BAR_LIGHTBULB_USE: u32 = 0x4dc1;
/// Bar Venus Tears door unlock SFX (`sh2pc.exe` `0x0057d8c2`: `19003` = `0x4a3b`).
const SE_BAR_DOOR_UNLOCK: u32 = 0x4a3b;
/// Cloakroom Fish Key unlock SFX (`sh2pc.exe` `0x0057ac1f`: `0x44c0` & `0x0057ac37`: `0x44c1`).
const SE_FISH_KEY_USE: u32 = 0x44c0;
const SE_FISH_KEY_OPEN: u32 = 0x44c1;
/// Room 202 Thinner wipe SFX (`sh2pc.exe` `0x0057b194`: `0x44c2`).
const SE_THINNER_WIPE: u32 = 0x44c2;
/// UFO Ending audio stop (`0x3f4`) and UFO theme stream (`0xeafc`, `sh2pc.exe` `0x00578d2a..0x00578d37`).
const SE_UFO_STOP_ALL: u32 = 0x3f4;
const SE_UFO_ENDING_BGM: u32 = 0xeafc;

/// Dispatches bespoke Lakeview Hotel Normal (`Stages 39..=42`) `ev_prog` coroutines.
#[allow(clippy::too_many_arguments)]
pub(super) fn tick_normal(
    p: &mut ProgContext,
    down: u32,
    dt: f32,
    flags: &mut EventFlags,
    puzzle: &mut PuzzleState,
    inventory: &mut InventoryManager,
    overlay: &mut CutawayOverlayEngine,
    riddle: RiddleDifficulty,
    active_elevator: Option<&mut Option<MultiFloorElevatorPanel>>,
    cupboard: &mut ElevatorCupboardState,
    ufo_slideshow: &mut Option<UfoSlideShowPlayer>,
    enable_sh2ee_world_fixes: bool,
    out: &mut ProgTickOut,
) -> bool {
    match (p.stage, p.prog_no) {
        // Stage 39 #4 (`0x0057d3a0`): Bar Venus Tears Can Opener (`70`) -> Lightbulb (`71`), `flag 385`.
        (39, 4) => {
            p.locked = true;
            if p.with_pre_consumed_item(inventory, |inv| apply_bar_can_opener(flags, inv)) {
                out.requested_demo = Some(79);
                out.sound_effects.push(SE_BAR_CAN_OPEN);
                out.active_message_id = Some(3);
            } else {
                p.flag_set = false;
            }
            p.locked = false;
            out.finished = true;
            true
        }
        // Stage 39 #5 (`0x0057d880`): Bar Venus Tears Lightbulb (`71`) -> `flag 386`.
        (39, 5) => {
            p.locked = true;
            if p.with_pre_consumed_item(inventory, |inv| apply_bar_lightbulb(flags, inv)) {
                out.sound_effects.push(SE_BAR_LIGHTBULB_USE);
                out.active_message_id = Some(12);
            } else {
                p.flag_set = false;
            }
            p.locked = false;
            out.finished = true;
            true
        }
        // Stage 39 #6 (`0x0057d8b0`): Bar Venus Tears exit Bar Key (`46`) -> `flag 387`.
        (39, 6) => {
            p.locked = true;
            if p.with_pre_consumed_item(inventory, |inv| apply_bar_key(flags, inv)) {
                out.sound_effects.push(SE_BAR_DOOR_UNLOCK);
                out.active_message_id = Some(11);
            } else {
                p.flag_set = false;
            }
            p.locked = false;
            out.finished = true;
            true
        }
        // Stage 40 #5 (`0x0057c2a0`): 1F Lobby 3-Figurine Music Box (`EvProgOrgel`).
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
        // Stage 40 #11 (`0x0057bce0`): Restaurant Laura cutscene (`demo 78`, `flags 528, 636, 383`, `ItemGet(22)`).
        (40, 11) => {
            p.locked = true;
            flags.set(636, true);
            flags.set(528, true);
            flags.set(FLAG_LAURA_RESTAURANT_LETTER, true);
            out.requested_demo = Some(78);
            out.active_message_id = Some(46);
            if !inventory.has_item(ITEM_LETTER_FROM_LAURA) {
                inventory.give_raw(ITEM_LETTER_FROM_LAURA, 1);
            }
            p.locked = false;
            out.finished = true;
            true
        }
        // Stage 41 #1 (`0x00579050`): 2F Employee Elevator weight check (`flag 400` / `401`).
        (41, 1) => {
            if let Err(se_id) = try_board_employee_elevator(flags, inventory) {
                out.sound_effects.push(se_id);
                p.flag_set = false;
            }
            out.finished = true;
            true
        }
        // Stage 41 #4 (`0x0057a5c0`): 2F Employee Elevator panel.
        (41, 4) => elevator::tick_elevator_panel_prog(
            p,
            down,
            dt,
            ElevatorKind::HotelEmployee,
            ElevatorFloor::Floor2,
            enable_sh2ee_world_fixes,
            flags,
            inventory,
            overlay,
            active_elevator,
            out,
        ),
        // Stage 41 #5 (`0x00579330`): 2F Employee Elevator Cupboard withdraw (`EvProgGetBaggageInShelf`).
        (41, 5) => {
            p.locked = true;
            if cupboard.withdraw_all(flags, inventory) > 0 {
                out.sound_effects.push(SE_SHELF_TRANSFER);
            }
            out.active_message_id = Some(10);
            p.locked = false;
            out.finished = true;
            true
        }
        // Stage 41 #6 (`0x00579510`): 2F Employee Elevator Cupboard deposit (`EvProgPutBaggageForShelf`).
        (41, 6) => {
            p.locked = true;
            flags.set(416, true);
            if cupboard.deposit_all(flags, inventory) > 0 {
                out.sound_effects.push(SE_SHELF_TRANSFER);
            }
            out.active_message_id = Some(10);
            p.locked = false;
            out.finished = true;
            true
        }
        // Stage 41 #7 (`0x0057aac0`): Cloakroom Fish Key (`47`) -> Room 204 Key (`44`).
        (41, 7) => {
            p.locked = true;
            if p.with_pre_consumed_item(inventory, |inv| apply_cloakroom_fish_key(flags, inv)) {
                out.sound_effects.push(SE_FISH_KEY_USE);
                out.sound_effects.push(SE_FISH_KEY_OPEN);
                out.active_message_id = Some(12);
            } else {
                p.flag_set = false;
            }
            p.locked = false;
            out.finished = true;
            true
        }
        // Stage 41 #10 (`0x0057adf0` / `0x00579be0`): Room 204 4-Drum Briefcase.
        (41, 10) => {
            puzzles_act2::tick_hotel_briefcase(p, down, flags, puzzle, inventory, overlay, out);
            true
        }
        // Stage 41 #11 (`0x0057b020`): Room 202 Thinner (`66`) on marker-defaced photo -> `flag 412`.
        (41, 11) => {
            p.locked = true;
            if p.with_pre_consumed_item(inventory, |inv| apply_room202_thinner(flags, inv))
                .is_some()
            {
                out.sound_effects.push(SE_THINNER_WIPE);
                out.active_message_id = Some(5);
            } else {
                out.active_message_id = Some(4);
                p.flag_set = false;
            }
            p.locked = false;
            out.finished = true;
            true
        }
        // Stage 42 #3 (`0x00577dd0`): Room 312 VCR (`EvProgMemoryOfMurder`).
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
        // Stage 42 #5 (`0x00578c30`): Room 312 Window UFO Ending (`EvProgUfoMado`, `0x20`, `flag 727`).
        (42, 5) => {
            tick_ufo_mado(p, down, dt, flags, ufo_slideshow, out);
            true
        }
        _ => false,
    }
}

/// Stage 42 `#5` (`EvProgUfoMado`, `sh2pc.exe` `0x00578c30..0x00578f63`):
/// Plays the 35-slide Director's Cut UFO comic & silent-film staff credits (`UfoSlideShowPlayer`),
/// records `ClearData::ENDING_UFO` (`0x20` at `0x00578ed6`), and sets retail `flag 727`
/// (`0x01f7aa38 |= 0x800000` at `0x00578ee2..0x00578ef3`).
fn tick_ufo_mado(
    p: &mut ProgContext,
    down: u32,
    dt: f32,
    flags: &mut EventFlags,
    ufo_slideshow: &mut Option<UfoSlideShowPlayer>,
    out: &mut ProgTickOut,
) {
    match p.step {
        0 => {
            p.locked = true;
            out.sound_effects.push(SE_UFO_STOP_ALL);
            out.sound_effects.push(SE_UFO_ENDING_BGM);
            *ufo_slideshow = Some(UfoSlideShowPlayer::new());
            p.step = 1;
            out.finished = false;
        }
        1 => {
            let skip = (down & (PROG_KEY_A | PROG_KEY_B)) != 0;
            if let Some(player) = ufo_slideshow.as_mut() {
                player.tick(dt, skip);
                let sub = player.current_slide().subtitle_msg_index;
                out.active_message_id = (sub != 0).then_some(i32::from(sub));
                if player.finished {
                    *ufo_slideshow = None;
                    out.active_message_id = None;
                    flags.set(FLAG_ENDING_UFO_COMPLETE, true);
                    out.triggered_ending = Some(0x20);
                    p.locked = false;
                    out.finished = true;
                } else {
                    out.finished = false;
                }
            } else {
                flags.set(FLAG_ENDING_UFO_COMPLETE, true);
                out.triggered_ending = Some(0x20);
                p.locked = false;
                out.finished = true;
            }
        }
        _ => {
            *ufo_slideshow = None;
            p.locked = false;
            out.finished = true;
        }
    }
}
