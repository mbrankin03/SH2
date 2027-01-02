//! Lakeview Hotel interactive puzzles (`Stages 40..=42`): Lobby Music Box, Room 204 Briefcase,
//! and Room 312 VCR (`SH2-254`, `SH2-521`).

use crate::config::RiddleDifficulty;
use crate::cutaway::CutawayOverlayEngine;
use crate::events::stages_act2::{
    init_briefcase_drums_if_needed, trigger_room312_vcr, turn_briefcase_drum, HotelMusicBoxPuzzle,
    MusicBoxKind, ITEM_MUSIC_BOX_CINDERELLA, ITEM_MUSIC_BOX_LITTLE_MERMAID,
    ITEM_MUSIC_BOX_SNOW_WHITE,
};
use crate::events::{
    EventFlags, ProgContext, PuzzleState, Sh2Rng, PROG_KEY_A, PROG_KEY_B, PROG_KEY_DOWN,
    PROG_KEY_LEFT, PROG_KEY_RIGHT, PROG_KEY_UP,
};
use crate::inventory::InventoryManager;

use super::super::ProgTickOut;

/// Stage 40 `stage_hotel_1f_f_msg_e.mes` index `4` (`0x04`, `sh2pc.exe` `0x0057ca04`:
/// `EvSubQuestion(4)`): *"Play the music box?"*
pub const HOTEL_MUSIC_BOX_PLAY_PROMPT_MSG_ID: i32 = 4;

/// Stage 40 `stage_hotel_1f_f_msg_e.mes` index `5` (`0x05`, `sh2pc.exe` `0x0057ce4b`:
/// `EvSubMessage(5)`): *"This doesn't sound quite right..."*
pub const HOTEL_MUSIC_BOX_WRONG_MELODY_MSG_ID: i32 = 5;

/// Stage 40 `stage_hotel_1f_f_msg_e.mes` index `6` (`0x06`, `sh2pc.exe` `0x0057c8f8`:
/// `EvSubMessage(6)`): *"There's a rectangular indentation..."*
pub const HOTEL_MUSIC_BOX_EMPTY_SEAT_MSG_ID: i32 = 6;

/// Stage 40 `stage_hotel_1f_f_msg_e.mes` placement confirmation messages (`sh2pc.exe`
/// `0x0057c510` `0x18` Snow White, `0x0057c60c` `0x19` Little Mermaid, `0x0057c6dc` `0x1a`
/// Cinderella).
fn music_box_place_msg_id(kind: MusicBoxKind) -> i32 {
    match kind {
        MusicBoxKind::SnowWhite => 0x18,
        MusicBoxKind::LittleMermaid => 0x19,
        MusicBoxKind::Cinderella => 0x1a,
    }
}

/// Stage 40 `#5`: Lakeview Hotel 1F Lobby 3 Music Boxes (`EvProgOrgel` `sh2pc.exe` `0x0057c2a0`).
///
/// - `work[0]`: cursor (`0..=2` = seat Left/Center/Right, `3` = Play switch).
/// - `work[1]`: selected music box index (`0` = Little Mermaid `67`, `1` = Cinderella `68`, `2` = Snow White `69`).
/// - `work[2]`: packed seated item IDs (`byte 0` = seat 0, `byte 1` = seat 1, `byte 2` = seat 2).
pub(crate) fn tick_hotel_music_box(
    p: &mut ProgContext,
    down: u32,
    flags: &mut EventFlags,
    inventory: &mut InventoryManager,
    riddle: RiddleDifficulty,
    enable_sh2ee_world_fixes: bool,
    out: &mut ProgTickOut,
) {
    const BOX_ITEMS: [u8; 3] = [
        ITEM_MUSIC_BOX_LITTLE_MERMAID,
        ITEM_MUSIC_BOX_CINDERELLA,
        ITEM_MUSIC_BOX_SNOW_WHITE,
    ];
    let rebuild_puzzle = |packed: i32| -> HotelMusicBoxPuzzle {
        let mut mb = HotelMusicBoxPuzzle::new();
        let mut tmp_flags = EventFlags::new();
        let mut tmp_inv = InventoryManager::new();
        for seat in 0..3usize {
            let id = ((packed >> (seat * 8)) & 0xff) as u8;
            if let Some(kind) = MusicBoxKind::from_item_id(id) {
                tmp_inv.give_raw(id, 1);
                let _ = mb.place_box(seat, kind, &mut tmp_flags, &mut tmp_inv);
            }
        }
        mb
    };

    match p.step {
        0 => {
            p.locked = true;
            p.work = [0, 0, 0, 0];
            p.restore_pre_consumed_item_for_puzzle(inventory);
            // Emit exact retail step-0 message (`0x0057c8f8`: `EvSubMessage(6)`) so inspecting
            // the 3D music box stand in `rr25` immediately shows visible feedback instead of
            // freezing with an empty screen (`SH2-521`).
            out.active_message_id = Some(HOTEL_MUSIC_BOX_EMPTY_SEAT_MSG_ID);
            p.step = 1;
            out.finished = false;
        }
        1 => {
            if (down & PROG_KEY_B) != 0 {
                let mut mb = rebuild_puzzle(p.work[2]);
                mb.return_boxes_to_inventory(flags, inventory);
                p.work[2] = 0;
                p.flag_set = false;
                p.locked = false;
                out.active_message_id = None;
                out.finished = true;
                return;
            }
            let cursor_changed = (down & (PROG_KEY_LEFT | PROG_KEY_RIGHT)) != 0;
            if (down & PROG_KEY_LEFT) != 0 {
                p.work[0] = (p.work[0] + 3) % 4;
            } else if (down & PROG_KEY_RIGHT) != 0 {
                p.work[0] = (p.work[0] + 1) % 4;
            }
            if cursor_changed {
                out.active_message_id = Some(if p.work[0] == 3 {
                    HOTEL_MUSIC_BOX_PLAY_PROMPT_MSG_ID
                } else {
                    HOTEL_MUSIC_BOX_EMPTY_SEAT_MSG_ID
                });
            }
            if (down & PROG_KEY_UP) != 0 {
                p.work[1] = (p.work[1] + 2) % 3;
            } else if (down & PROG_KEY_DOWN) != 0 {
                p.work[1] = (p.work[1] + 1) % 3;
            }
            if (down & PROG_KEY_A) != 0 {
                let mut mb = rebuild_puzzle(p.work[2]);
                let cursor = p.work[0].clamp(0, 3) as usize;
                if cursor < 3 {
                    let seated_id = ((p.work[2] >> (cursor * 8)) & 0xff) as u8;
                    if seated_id != 0 {
                        if mb.remove_box(cursor, flags, inventory).is_some() {
                            p.work[2] &= !(0xff << (cursor * 8));
                            out.active_message_id = Some(HOTEL_MUSIC_BOX_EMPTY_SEAT_MSG_ID);
                        }
                    } else {
                        let item_id = BOX_ITEMS[(p.work[1].rem_euclid(3)) as usize];
                        if let Some(kind) = MusicBoxKind::from_item_id(item_id) {
                            if let Some(se) = mb.place_box(cursor, kind, flags, inventory) {
                                out.sound_effects.push(se);
                                p.work[2] |= i32::from(item_id) << (cursor * 8);
                                out.active_message_id = Some(music_box_place_msg_id(kind));
                            }
                        }
                    }
                } else {
                    let res = mb.play_melody(riddle, enable_sh2ee_world_fixes, flags, inventory);
                    if res.solved {
                        out.active_message_id = None;
                        p.locked = false;
                        out.finished = true;
                        return;
                    }
                    out.active_message_id = Some(HOTEL_MUSIC_BOX_WRONG_MELODY_MSG_ID);
                }
            }
            out.finished = false;
        }
        _ => {
            out.active_message_id = None;
            p.locked = false;
            out.finished = true;
        }
    }
}

/// Stage 41 `#10`: Lakeview Hotel Room 204 4-Drum Briefcase (`sh2pc.exe` `0x0057adf0` / `0x00579be0`).
///
/// - `work[0]`: highlighted drum index (`0..=3`).
pub(crate) fn tick_hotel_briefcase(
    p: &mut ProgContext,
    down: u32,
    flags: &mut EventFlags,
    puzzle: &mut PuzzleState,
    inventory: &mut InventoryManager,
    overlay: &mut CutawayOverlayEngine,
    out: &mut ProgTickOut,
) {
    match p.step {
        0 => {
            p.locked = true;
            p.work = [0, 0, 0, 0];
            let mut rng = Sh2Rng::new(0x0057_adf0);
            init_briefcase_drums_if_needed(flags, puzzle, &mut rng);
            overlay.set_picture(Some("htl_p_trank"), flags);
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
                p.work[0] = (p.work[0] + 3) % 4;
            } else if (down & PROG_KEY_RIGHT) != 0 {
                p.work[0] = (p.work[0] + 1) % 4;
            }
            let delta = if (down & (PROG_KEY_UP | PROG_KEY_A)) != 0 {
                1i8
            } else if (down & PROG_KEY_DOWN) != 0 {
                -1i8
            } else {
                0i8
            };
            if delta != 0 {
                let wheel = p.work[0].clamp(0, 3) as usize;
                if let Some((solved, se_id)) =
                    turn_briefcase_drum(wheel, delta, flags, puzzle, inventory)
                {
                    out.sound_effects.push(se_id);
                    if solved {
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

/// Stage 42 `#3`: Lakeview Hotel Room 312 VCR (`EvProgMemoryOfMurder` `sh2pc.exe` `0x00577dd0`).
pub(crate) fn tick_room312_vcr(
    p: &mut ProgContext,
    down: u32,
    flags: &mut EventFlags,
    inventory: &mut InventoryManager,
    overlay: &mut CutawayOverlayEngine,
    enable_sh2ee_world_fixes: bool,
    out: &mut ProgTickOut,
) {
    match p.step {
        0 => {
            p.locked = true;
            p.restore_pre_consumed_item_for_puzzle(inventory);
            overlay.set_picture(Some("htl_p_video"), flags);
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
            if (down & PROG_KEY_A) != 0 {
                if let Some(playback) =
                    trigger_room312_vcr(enable_sh2ee_world_fixes, flags, inventory)
                {
                    out.sound_effects.push(playback.se_id);
                    // `sh2pc.exe` `0x00577e59`: `EvSubDemo(81)` -> `SEQ_VTR` (`demo 81` -> `murder.bik` -> `demo 82`).
                    out.requested_demo = Some(81);
                    overlay.set_picture(None, flags);
                    p.locked = false;
                    out.finished = true;
                    return;
                }
                overlay.set_picture(None, flags);
                p.flag_set = false;
                p.locked = false;
                out.finished = true;
                return;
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
