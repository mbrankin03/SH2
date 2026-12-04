//! Act 2 & *Born from a Wish* interactive puzzle `ev_prog` coroutines (`SH2-254`).
//!
//! Covers:
//! - Stage 30 `#4` (`sh2pc.exe` `0x005872a0` / `0x00586910`): Delusion 3 Roach Room 3x3 Keypad
//! - Stage 32 `#4` (`sh2pc.exe` `0x005847b0`): Toluca Prison 3-Tablet Gallows Scaffold
//! - Stage 34 `#3` (`sh2pc.exe` `0x00581c50`): Labyrinth Rotating Face Cube
//! - Stage 36 `#1..#3` (`sh2pc.exe` `0x0057f560`, `0x0057f780`, `0x0057fab0`): Labyrinth 6 Hanged Men
//! - Stage 40 `#5` (`sh2pc.exe` `0x0057c2a0`): Lakeview Hotel Lobby 3 Music Boxes
//! - Stage 41 `#10` (`sh2pc.exe` `0x0057adf0` / `0x00579be0`): Lakeview Hotel Room 204 4-Drum Briefcase
//! - Stage 42 `#3` (`sh2pc.exe` `0x00577dd0`): Lakeview Hotel Room 312 VCR
//! - Stage 55 `#6` (`sh2pc.exe` `0x00572d40` / `0x005722b0`): *Born from a Wish* Baldwin Tombstone

use crate::config::RiddleDifficulty;
use crate::cutaway::CutawayOverlayEngine;
use crate::events::stages_act2::{
    apply_prison_scaffold_tablet, init_briefcase_drums_if_needed, inspect_hanged_corpse_message,
    pull_hangman_noose, read_hangman_poem_hint, rotate_labyrinth_face_cube, trigger_room312_vcr,
    turn_briefcase_drum, CubeTurnDirection, HangmanNooseOutcome, HotelMusicBoxPuzzle, MusicBoxKind,
    RoachKeypadOutcome, RoachKeypadState, ITEM_MUSIC_BOX_CINDERELLA, ITEM_MUSIC_BOX_LITTLE_MERMAID,
    ITEM_MUSIC_BOX_SNOW_WHITE, ITEM_TABLET_GLUTTONOUS_PIG, ITEM_TABLET_OPPRESSOR,
    ITEM_TABLET_SEDUCTRESS,
};
use crate::events::{
    evaluate_baldwin_tombstone_boards, place_baldwin_board, EventFlags, ProgContext, PuzzleState,
    Sh2Rng, PROG_KEY_A, PROG_KEY_B, PROG_KEY_DOWN, PROG_KEY_LEFT, PROG_KEY_RIGHT, PROG_KEY_UP,
};
use crate::inventory::InventoryManager;

use super::puzzles_act1::move_grid_3x3;
use super::ProgTickOut;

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
    out: &mut ProgTickOut,
) {
    match p.step {
        0 => {
            p.locked = true;
            p.work = [0, 0, 0, 0];
            p.step = 1;
            out.finished = false;
        }
        1 => {
            if (down & PROG_KEY_B) != 0 {
                p.flag_set = false;
                p.locked = false;
                out.finished = true;
                return;
            }
            p.work[0] = move_grid_3x3(p.work[0], down);
            if (down & PROG_KEY_A) != 0 {
                // Reconstruct `RoachKeypadState` from `p.work[1..=2]` and press the selected key.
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
                // Support combined tablet items (`92, 89, 90, 91`) as well as single tablets.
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

/// Stage 34 `#3`: Labyrinth Rotating Face Cube (`sh2pc.exe` `0x00581c50`).
///
/// Up/Down/Left/Right rotates the cube 90 degrees (`rotate_labyrinth_face_cube`), updating
/// flags `317..=326` and emitting `SE 0x4970`/`0x4971` + `0x4972`. Confirm or Cancel exits.
pub(crate) fn tick_labyrinth_cube(
    p: &mut ProgContext,
    down: u32,
    flags: &mut EventFlags,
    out: &mut ProgTickOut,
) {
    match p.step {
        0 => {
            p.locked = true;
            p.step = 1;
            out.finished = false;
        }
        1 => {
            if (down & (PROG_KEY_A | PROG_KEY_B)) != 0 {
                p.locked = false;
                out.finished = true;
                return;
            }
            let dir = if (down & PROG_KEY_UP) != 0 {
                Some(CubeTurnDirection::Up)
            } else if (down & PROG_KEY_DOWN) != 0 {
                Some(CubeTurnDirection::Down)
            } else if (down & PROG_KEY_RIGHT) != 0 {
                Some(CubeTurnDirection::Right)
            } else if (down & PROG_KEY_LEFT) != 0 {
                Some(CubeTurnDirection::Left)
            } else {
                None
            };
            if let Some(d) = dir {
                let st = rotate_labyrinth_face_cube(flags, d);
                if let Some(ses) = st.sound_effects {
                    out.sound_effects.extend_from_slice(&ses);
                }
            }
            out.finished = false;
        }
        _ => {
            p.locked = false;
            out.finished = true;
        }
    }
}

/// Stage 36 `#1..#3`: Labyrinth 6 Hanged Men (`0x0057f560`, `0x0057f780`, `0x0057fab0`).
pub(crate) fn tick_labyrinth_hangman(
    p: &mut ProgContext,
    down: u32,
    flags: &mut EventFlags,
    puzzle: &PuzzleState,
    riddle: RiddleDifficulty,
    out: &mut ProgTickOut,
) {
    if p.prog_no == 3 {
        // `#3`: Read gallows poem hint (`EvProgReadHangHint` `0x0057fab0`).
        match p.step {
            0 => {
                p.locked = true;
                let (_, msg_id) = read_hangman_poem_hint(riddle, flags);
                out.active_message_id = Some(i32::from(msg_id));
                p.step = 1;
                out.finished = false;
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
                p.locked = false;
                out.finished = true;
            }
        }
        return;
    }

    match p.step {
        0 => {
            p.locked = true;
            p.work = [0, 0, 0, 0];
            p.step = 1;
            out.finished = false;
        }
        1 => {
            if (down & PROG_KEY_B) != 0 {
                out.active_message_id = None;
                p.flag_set = false;
                p.locked = false;
                out.finished = true;
                return;
            }
            if (down & PROG_KEY_LEFT) != 0 {
                p.work[0] = (p.work[0] + 5) % 6;
            } else if (down & PROG_KEY_RIGHT) != 0 {
                p.work[0] = (p.work[0] + 1) % 6;
            }
            if (down & PROG_KEY_A) != 0 {
                let slot = p.work[0].clamp(0, 5) as usize;
                if p.prog_no == 1 {
                    if let Some(msg) = inspect_hanged_corpse_message(slot, riddle, puzzle, flags) {
                        out.active_message_id = Some(i32::from(msg));
                    }
                } else {
                    match pull_hangman_noose(slot, puzzle, flags) {
                        HangmanNooseOutcome::CorrectInnocent { .. }
                        | HangmanNooseOutcome::WrongGuilty { .. } => {
                            out.active_message_id = None;
                            p.locked = false;
                            out.finished = true;
                            return;
                        }
                        HangmanNooseOutcome::InvalidOrAlreadyPulled => {}
                    }
                }
            }
            out.finished = false;
        }
        _ => {
            p.locked = false;
            out.finished = true;
        }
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
                out.finished = true;
                return;
            }
            if (down & PROG_KEY_LEFT) != 0 {
                p.work[0] = (p.work[0] + 3) % 4;
            } else if (down & PROG_KEY_RIGHT) != 0 {
                p.work[0] = (p.work[0] + 1) % 4;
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
                        }
                    } else {
                        let item_id = BOX_ITEMS[(p.work[1].rem_euclid(3)) as usize];
                        if let Some(kind) = MusicBoxKind::from_item_id(item_id) {
                            if let Some(se) = mb.place_box(cursor, kind, flags, inventory) {
                                out.sound_effects.push(se);
                                p.work[2] |= i32::from(item_id) << (cursor * 8);
                            }
                        }
                    }
                } else {
                    let res = mb.play_melody(riddle, enable_sh2ee_world_fixes, flags, inventory);
                    if res.solved {
                        p.locked = false;
                        out.finished = true;
                        return;
                    }
                }
            }
            out.finished = false;
        }
        _ => {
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

/// Stage 55 `#6`: *Born from a Wish* Baldwin Mansion Garden Tombstone (`sh2pc.exe` `0x00572d40` / `0x005722b0`).
///
/// - `work[0]`: selected board (`0` = White `79`, `1` = Black `80`, `2` = Red `81`).
/// - `work[1]`: pending 90-degree rotation (`0..=3`).
pub(crate) fn tick_baldwin_tombstone(
    p: &mut ProgContext,
    down: u32,
    flags: &mut EventFlags,
    inventory: &mut InventoryManager,
    overlay: &mut CutawayOverlayEngine,
    out: &mut ProgTickOut,
) {
    const BOARDS: [u8; 3] = [79, 80, 81];
    match p.step {
        0 => {
            p.locked = true;
            p.work = [0, 0, 0, 0];
            overlay.set_picture(Some("add_p_teien"), flags);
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
            if (down & PROG_KEY_UP) != 0 {
                p.work[1] = (p.work[1] + 1) & 3;
            } else if (down & PROG_KEY_DOWN) != 0 {
                p.work[1] = (p.work[1] + 3) & 3;
            }
            if (down & PROG_KEY_A) != 0 {
                let board_id = BOARDS[p.work[0].clamp(0, 2) as usize];
                let rot = (p.work[1] & 3) as u8;
                let _ = place_baldwin_board(flags, inventory, board_id, rot);
                if flags.get(691) && flags.get(692) && flags.get(693) {
                    let solved = evaluate_baldwin_tombstone_boards(flags, inventory);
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
