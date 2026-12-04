//! Shared multi-floor elevator coroutine (`EvProgElevatorButton`) and live interactive puzzle
//! HUD snapshot types (`SH2-254`).
//!
//! Verified 1:1 against:
//! - PS2 prototype `SLUS_202.28` `EvProgElevatorButton` (`0x0024ab80`),
//!   `EvProgElevatorButtonCheck` (`0x0024af50`), and `EvProgElevatorButtonLight` (`0x0024b180`)
//!   in `Event/stage/stg_tgs_trial.c`.
//! - Retail PC `sh2pc.exe` `FUN_004a2a50` (`0x004a2a50` `EvSubPictureCursor`),
//!   `FUN_0058c650` (`0x0058c650`, Stage 21 #1 Hospital Normal Elevator `0x0058d2b0`),
//!   `FUN_00588420` (`0x00588420`, Stage 26 #5 Hospital Otherworld Elevator `0x00588c90`),
//!   Stage 41 #4 (`0x0057a5c0`) and Stage 43 #1 (`0x00577620`) Hotel Employee Elevator.

use crate::cutaway::CutawayOverlayEngine;
use crate::events::stages_act1::{
    ACT1_FLAG_LOUISE_KEY1_OPEN, ACT1_FLAG_LOUISE_KEY2_OPEN, ACT1_FLAG_LOUISE_KEYPAD_OPEN,
    ACT1_FLAG_LOUISE_WHEEL_OPEN,
};
use crate::events::stages_act2::{
    selected_briefcase_word, sync_labyrinth_face_cube, BRIEFCASE_TRUNK_DRUMS,
    FLAG_SCAFFOLD_SET_GLUTTONOUS_PIG, FLAG_SCAFFOLD_SET_OPPRESSOR, FLAG_SCAFFOLD_SET_SEDUCTRESS,
};
use crate::events::{
    EventFlags, ProgContext, PuzzleState, PROG_KEY_A, PROG_KEY_B, PROG_KEY_DOWN, PROG_KEY_UP,
    PZ_CLOCK, PZ_DRUM, PZ_WHEEL,
};
use crate::inventory::InventoryManager;
use crate::world::{ElevatorFloor, ElevatorKind, MultiFloorElevatorPanel};

use super::ProgTickOut;

/// Sound effect `0x4a49`: elevator floor button press (`SLUS_202.28` `0x0024af50`,
/// `sh2pc.exe` `0x0058c650` / `0x00588420`).
pub const SE_ELEVATOR_BUTTON_PRESS: u32 = 0x4a49;

/// Sound effect `0x4a43`: elevator cabin motor hum (`SLUS_202.28` `0x0024ab80`).
pub const SE_ELEVATOR_MOTOR_LOOP: u32 = 0x4a43;

/// Sound effect `0x4a44`: elevator arrival chime (`SLUS_202.28` `0x0024ab80`).
pub const SE_ELEVATOR_ARRIVAL_CHIME: u32 = 0x4a44;

/// Elevator cabin ride wait duration in seconds before `SeStop(0x4a43)` + `SeCall(0x4a44)`
/// (`SLUS_202.28` `EvProgElevatorButton` `0x0024ab80`: `if (3.0 < _ev_timer)`).
pub const ELEVATOR_TRAVEL_DURATION_SECS: f32 = 3.0;

/// Retail `Event_List` `Auto` `StageChange` trigger flag for 1F (`0xc015` = flag `21`).
pub const FLAG_ELEVATOR_DEST_1F: usize = 21;

/// Retail `Event_List` `Auto` `StageChange` trigger flag for 2F (`0xc016` = flag `22`).
pub const FLAG_ELEVATOR_DEST_2F: usize = 22;

/// Retail `Event_List` `Auto` `StageChange` trigger flag for 3F (`0xc017` = flag `23`).
pub const FLAG_ELEVATOR_DEST_3F: usize = 23;

/// Read-only snapshot of the currently active interactive puzzle's HUD state, produced by
/// `StageProgramRunner::active_puzzle_hud` and rendered by `sh2-ui::puzzle_hud` (`SH2-254`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ActivePuzzleHudSnapshot {
    /// Stage 7 #6: Room 208 Grandfather Clock (`0x0059a690`).
    Clock {
        /// Current clock hours (`1..=12`).
        hour: u8,
        /// Current clock minutes (`0..=59`).
        minute: u8,
    },
    /// Stage 10 #2: Room 105 5-Hole Coin Desk (`0x00598a60`).
    CoinDesk {
        /// Highlighted hole index (`0..=4`).
        cursor_slot: usize,
        /// Selected coin item ID (`50` Snake, `51` Old Man, `52` Prisoner).
        selected_coin_id: u8,
        /// Placed coin item IDs per hole (`0` = empty, `50..=52` = coin).
        placed: [u8; 5],
    },
    /// Stage 11 #7: Room 203 Safe Dial (`0x00597930`).
    SafeDial {
        /// Current dial position (`0..=19`, displayed as `1..=20` or `0..=19`).
        dial_pos: u8,
        /// Number of matched combination steps (`0..=4`).
        matched_steps: u8,
    },
    /// Stage 20 #9: Hospital 2F S14 Louise Box (`0x0058f100`).
    LouiseBox {
        /// `false` = 4-digit keypad mode, `true` = 4-wheel rotary mode.
        wheel_mode: bool,
        /// Active cursor (`0..=8` digit in keypad mode, `0..=3` wheel in wheel mode).
        cursor: usize,
        /// Entered 4 keypad digits (`0` = unset, `1..=9` = digit).
        keypad_digits: [u8; 4],
        /// Current 4 rotary wheel symbols (`1..=9`).
        wheels: [u8; 4],
        /// Lock open states `[key1, key2, wheel, keypad]`.
        locks_open: [bool; 4],
    },
    /// Stage 20 #11: Hospital 3F Patient Wing 3x3 Keypad (`0x0058f910`).
    HospitalKeypad {
        /// Highlighted 3x3 grid cell (`0..=8` -> digits `1..=9`).
        cursor: usize,
        /// Rolling 4-digit shift register (`0` = unset, `1..=9` = digit).
        digits: [u8; 4],
    },
    /// Stage 25 #3: Hospital 3F Otherworld Trick-or-Treat Quiz Chest (`0x0058a510`).
    QuizChest {
        /// Highlighted question row (`0..=2` -> Q1..Q3).
        row: usize,
        /// Highlighted answer column (`0..=2` -> 1..3).
        col: usize,
        /// Selected answers per question (`0` = unset, `1..=3` = choice).
        answers: [u8; 3],
    },
    /// Stage 30 #4: Delusion 3 Roach Room 3x3 Keypad (`0x005872a0`).
    RoachKeypad {
        /// Highlighted 3x3 grid cell (`0..=8` -> digits `1..=9`).
        cursor: usize,
        /// Number of digits currently entered (`0..=2`).
        entered_len: u8,
        /// The 3 lit button indices (`0..=8`).
        lit_buttons: [u8; 3],
    },
    /// Stage 32 #4: Toluca Prison 3-Tablet Gallows (`0x005847b0`).
    PrisonGallows {
        /// Highlighted tablet index (`0..=2`).
        cursor: usize,
        /// Mounted state of `[Oppressor, Gluttonous Pig, Seductress]`.
        mounted: [bool; 3],
    },
    /// Stage 34 #3: Labyrinth Rotating Face Cube (`0x00581c50`).
    LabyrinthCube {
        /// Logical vertical plane (`0..=3`).
        plane: u8,
        /// Logical horizontal roll (`0..=3`).
        roll: u8,
        /// Standard passage open (`flag 325`).
        passage_open: bool,
        /// Maria cell passage open (`flag 326`).
        maria_path_open: bool,
    },
    /// Stage 36 #1..#2: Labyrinth 6 Hanged Men (`0x0057f560` / `0x0057f780`).
    Hangman {
        /// Highlighted prisoner/noose slot (`0..=5`).
        cursor: usize,
        /// `true` when in noose-pull room (`#2`), `false` in corpse inspection room (`#1`).
        pull_mode: bool,
        /// Pulled state of each noose (`flags 355..=360`).
        pulled: [bool; 6],
    },
    /// Stage 40 #5: Hotel Lobby 3 Music Boxes (`0x0057c2a0`).
    MusicBox {
        /// Cursor (`0..=2` = seat Left/Center/Right, `3` = Play switch).
        cursor: usize,
        /// Selected inventory music box item ID (`67..=69`).
        selected_item_id: u8,
        /// Seated item IDs (`0` = empty, `67..=69` = seated).
        seats: [u8; 3],
    },
    /// Stage 41 #10: Hotel Room 204 4-Drum Briefcase (`0x0057adf0`).
    BriefcaseDrums {
        /// Highlighted drum index (`0..=3`).
        cursor: usize,
        /// Current 4 ASCII letters on the 4 drums.
        letters: [u8; 4],
        /// Whether the target word has been revealed via Room 202 Thinner (`flag 412`).
        hint_word: Option<&'static str>,
    },
    /// Stage 42 #3: Hotel Room 312 VCR (`0x00577dd0`).
    Room312Vcr {
        /// Whether James currently carries the Videotape (`item 23`).
        has_videotape: bool,
    },
    /// Stage 55 #6: *Born from a Wish* Baldwin Mansion Tombstone (`0x00572d40`).
    BaldwinTombstone {
        /// Selected board index (`0` = White `79`, `1` = Black `80`, `2` = Red `81`).
        cursor_board: usize,
        /// Pending rotation (`0..=3` * 90 deg) for the selected board.
        pending_rotation: u8,
        /// Placed flags `[White, Black, Red]` (`flags 691..=693`).
        placed: [bool; 3],
    },
}

/// Computes the 4-bit elevator button highlight mask passed as `extra` to
/// `CutawayOverlayEngine::evaluate_frame` (`OV_ELEVATOR` / `OV_ELEVATOR2` in `cutaway/draw.rs`).
#[must_use]
pub fn elevator_floor_mask(panel: Option<&MultiFloorElevatorPanel>) -> i32 {
    match panel {
        Some(p) if p.cursor_index < 4 => 1 << p.cursor_index,
        _ => 0,
    }
}

/// Returns the cutaway picture asset stem for an elevator panel (`SLUS_202.28` / `sh2pc.exe`).
#[must_use]
pub const fn elevator_cutaway_picture(kind: ElevatorKind, stage: u8) -> &'static str {
    match kind {
        ElevatorKind::HospitalNormal => "hsp_p_h_elevator",
        ElevatorKind::HospitalOtherworld => "hsp_p_h_elevator_2",
        ElevatorKind::HotelEmployee => {
            if stage == 43 {
                "htl_p_htl_elevator_2"
            } else {
                "htl_p_htl_elevator"
            }
        }
    }
}

/// Maps an [`ElevatorFloor`] destination to the retail `Event_List` `Auto` `StageChange` trigger
/// flag (`21` = 1F `0xc015`, `22` = 2F `0xc016`, `23` = 3F `0xc017`).
#[must_use]
pub const fn elevator_dest_stage_flag(floor: ElevatorFloor) -> Option<usize> {
    match floor {
        ElevatorFloor::Floor1 => Some(FLAG_ELEVATOR_DEST_1F),
        ElevatorFloor::Floor2 => Some(FLAG_ELEVATOR_DEST_2F),
        ElevatorFloor::Floor3 => Some(FLAG_ELEVATOR_DEST_3F),
        ElevatorFloor::Basement1 | ElevatorFloor::Roof => None,
    }
}

/// Executes the shared 1:1 multi-floor elevator coroutine (`SLUS_202.28` `EvProgElevatorButton`
/// `0x0024ab80`, `sh2pc.exe` `0x0058d2b0`, `0x00588c90`, `0x0057a5c0`, `0x00577620`).
///
/// - **Step 0:** Locks player, opens cutaway still (`hsp_p_h_elevator*` / `htl_p_htl_elevator*`),
///   and creates [`MultiFloorElevatorPanel`] with `enable_sh2ee_world_fixes`.
/// - **Step 1:** Up/Down moves cursor; Cancel (`PROG_KEY_B`) exits cleanly without travel;
///   Confirm (`PROG_KEY_A`) calls [`MultiFloorElevatorPanel::press_selected_floor`].
///   - `Err(se_id)` (e.g., `0x44c4` overweight buzzer): emits `se_id` and keeps panel open.
///   - `Ok(dest)`: emits `0x4a49` button click, sets destination flag `21`/`22`/`23`, emits
///     `0x4a43` motor hum, clears cutaway + panel, and enters Step 2.
/// - **Step 2:** Waits [`ELEVATOR_TRAVEL_DURATION_SECS`] (`3.0s`), stops `0x4a43`, emits `0x4a44`
///   arrival chime, unlocks player, and finishes so `EventMainStandard` triggers the retail
///   `Auto` `StageChange` on the next frame.
#[allow(clippy::too_many_arguments)]
pub(crate) fn tick_elevator_panel_prog(
    p: &mut ProgContext,
    down: u32,
    dt: f32,
    kind: ElevatorKind,
    current_floor: ElevatorFloor,
    enable_sh2ee_world_fixes: bool,
    flags: &mut EventFlags,
    inventory: &InventoryManager,
    overlay: &mut CutawayOverlayEngine,
    active_elevator: Option<&mut Option<MultiFloorElevatorPanel>>,
    out: &mut ProgTickOut,
) -> bool {
    let Some(slot) = active_elevator else {
        return false;
    };
    match p.step {
        0 => {
            p.locked = true;
            p.timer = 0.0;
            let pic = elevator_cutaway_picture(kind, p.stage);
            overlay.set_picture(Some(pic), flags);
            *slot = Some(MultiFloorElevatorPanel::new(
                kind,
                current_floor,
                enable_sh2ee_world_fixes,
            ));
            p.step = 1;
            out.finished = false;
        }
        1 => {
            if (down & PROG_KEY_B) != 0 {
                overlay.set_picture(None, flags);
                *slot = None;
                p.flag_set = false;
                p.locked = false;
                out.finished = true;
                return true;
            }
            if let Some(panel) = slot.as_mut() {
                if (down & PROG_KEY_UP) != 0 {
                    panel.move_cursor(-1);
                } else if (down & PROG_KEY_DOWN) != 0 {
                    panel.move_cursor(1);
                }
                if (down & PROG_KEY_A) != 0 {
                    let prev_floor = panel.current_floor;
                    match panel.press_selected_floor(flags, inventory) {
                        Err(se_id) => {
                            out.sound_effects.push(se_id);
                        }
                        Ok(dest) => {
                            out.sound_effects.push(SE_ELEVATOR_BUTTON_PRESS);
                            // `SLUS_202.28` `EvProgElevatorButton` (`0x0024ab80`): selecting the
                            // current floor (or a floor with no `StageChange` trigger flag such as
                            // `Roof`/`Basement1`) exits immediately (`_ev_p_step = 0xd`) without
                            // starting the 3.0s motor hum (`0x4a43`) or arrival chime (`0x4a44`).
                            let dest_flag = (dest != prev_floor)
                                .then(|| elevator_dest_stage_flag(dest))
                                .flatten();
                            overlay.set_picture(None, flags);
                            *slot = None;
                            if let Some(flag_id) = dest_flag {
                                flags.set(flag_id, true);
                                out.sound_effects.push(SE_ELEVATOR_MOTOR_LOOP);
                                p.timer = 0.0;
                                p.step = 2;
                            } else {
                                p.flag_set = false;
                                p.locked = false;
                                out.finished = true;
                                return true;
                            }
                        }
                    }
                }
            }
            out.finished = false;
        }
        2 => {
            p.timer += dt;
            if p.timer > ELEVATOR_TRAVEL_DURATION_SECS {
                out.stop_sound_effects.push(SE_ELEVATOR_MOTOR_LOOP);
                out.sound_effects.push(SE_ELEVATOR_ARRIVAL_CHIME);
                p.locked = false;
                out.finished = true;
            } else {
                out.finished = false;
            }
        }
        _ => {
            *slot = None;
            p.locked = false;
            out.finished = true;
        }
    }
    true
}

/// Builds an [`ActivePuzzleHudSnapshot`] from the currently running [`ProgContext`], if it is an
/// interactive puzzle program.
#[must_use]
pub fn build_active_puzzle_hud(
    p: &ProgContext,
    flags: &EventFlags,
    puzzle: &PuzzleState,
    inventory: &InventoryManager,
) -> Option<ActivePuzzleHudSnapshot> {
    if p.step != 1 {
        return None;
    }
    match (p.stage, p.prog_no) {
        (7, 6) => {
            let mins = puzzle.read_u16(PZ_CLOCK) >> 6;
            let raw_hour = (mins / 60) % 12;
            let hour = if raw_hour == 0 { 12 } else { raw_hour as u8 };
            let minute = (mins % 60) as u8;
            Some(ActivePuzzleHudSnapshot::Clock { hour, minute })
        }
        (10, 2) => {
            let mut placed = [0u8; 5];
            for (hole, slot) in placed.iter_mut().enumerate() {
                for (c, item_id) in [(0usize, 50u8), (1, 51), (2, 52)] {
                    if flags.get(126 + 5 * c + hole) {
                        *slot = item_id;
                        break;
                    }
                }
            }
            let coin_choices = [50u8, 51, 52];
            let selected_coin_id = coin_choices[(p.work[1].rem_euclid(3)) as usize];
            Some(ActivePuzzleHudSnapshot::CoinDesk {
                cursor_slot: p.work[0].clamp(0, 4) as usize,
                selected_coin_id,
                placed,
            })
        }
        (11, 7) => {
            let mut dial_pos = 0u8;
            for b in 0..5usize {
                if flags.get(103 + b) {
                    dial_pos |= 1 << b;
                }
            }
            let matched_steps = (0..4usize)
                .filter(|&i| (puzzle.raw()[crate::events::PZ_SAFE_PROG + i] as i8) >= 0)
                .count() as u8;
            Some(ActivePuzzleHudSnapshot::SafeDial {
                dial_pos,
                matched_steps,
            })
        }
        (20, 9) => {
            let wheel_mode = p.work[0] != 0;
            let cursor = if wheel_mode {
                p.work[1].clamp(0, 3) as usize
            } else {
                p.work[1].clamp(0, 8) as usize
            };
            let packed = p.work[2] as u32;
            let keypad_digits = [
                (packed & 0x0f) as u8,
                ((packed >> 4) & 0x0f) as u8,
                ((packed >> 8) & 0x0f) as u8,
                ((packed >> 12) & 0x0f) as u8,
            ];
            let wheels = [
                (puzzle.raw()[PZ_WHEEL] % 9) + 1,
                (puzzle.raw()[PZ_WHEEL + 1] % 9) + 1,
                (puzzle.raw()[PZ_WHEEL + 2] % 9) + 1,
                (puzzle.raw()[PZ_WHEEL + 3] % 9) + 1,
            ];
            let locks_open = [
                flags.get(ACT1_FLAG_LOUISE_KEY1_OPEN),
                flags.get(ACT1_FLAG_LOUISE_KEY2_OPEN),
                flags.get(ACT1_FLAG_LOUISE_WHEEL_OPEN),
                flags.get(ACT1_FLAG_LOUISE_KEYPAD_OPEN),
            ];
            Some(ActivePuzzleHudSnapshot::LouiseBox {
                wheel_mode,
                cursor,
                keypad_digits,
                wheels,
                locks_open,
            })
        }
        (20, 11) => {
            let packed = p.work[1] as u32;
            Some(ActivePuzzleHudSnapshot::HospitalKeypad {
                cursor: p.work[0].clamp(0, 8) as usize,
                digits: [
                    (packed & 0x0f) as u8,
                    ((packed >> 4) & 0x0f) as u8,
                    ((packed >> 8) & 0x0f) as u8,
                    ((packed >> 12) & 0x0f) as u8,
                ],
            })
        }
        (25, 3) => {
            let c1 = u8::from(flags.get(234)) | (u8::from(flags.get(235)) << 1);
            let c2 = u8::from(flags.get(236)) | (u8::from(flags.get(237)) << 1);
            let c3 = u8::from(flags.get(238)) | (u8::from(flags.get(239)) << 1);
            Some(ActivePuzzleHudSnapshot::QuizChest {
                row: p.work[0].clamp(0, 2) as usize,
                col: p.work[1].clamp(0, 2) as usize,
                answers: [c1, c2, c3],
            })
        }
        (30, 4) => Some(ActivePuzzleHudSnapshot::RoachKeypad {
            cursor: p.work[0].clamp(0, 8) as usize,
            entered_len: p.work[2].clamp(0, 3) as u8,
            lit_buttons: crate::events::stages_act2::RoachKeypadState::highlighted_buttons(puzzle),
        }),
        (32, 4) => Some(ActivePuzzleHudSnapshot::PrisonGallows {
            cursor: p.work[0].clamp(0, 2) as usize,
            mounted: [
                flags.get(FLAG_SCAFFOLD_SET_OPPRESSOR),
                flags.get(FLAG_SCAFFOLD_SET_GLUTTONOUS_PIG),
                flags.get(FLAG_SCAFFOLD_SET_SEDUCTRESS),
            ],
        }),
        (34, 3) => {
            let mut f = flags.clone();
            let cube = sync_labyrinth_face_cube(&mut f);
            Some(ActivePuzzleHudSnapshot::LabyrinthCube {
                plane: cube.plane,
                roll: cube.roll,
                passage_open: cube.passage_open,
                maria_path_open: cube.maria_path_open,
            })
        }
        (36, 1 | 2) => {
            let mut pulled = [false; 6];
            for (i, slot) in pulled.iter_mut().enumerate() {
                *slot = flags.get(355 + i);
            }
            Some(ActivePuzzleHudSnapshot::Hangman {
                cursor: p.work[0].clamp(0, 5) as usize,
                pull_mode: p.prog_no == 2,
                pulled,
            })
        }
        (40, 5) => {
            let items = [67u8, 68, 69];
            let selected_item_id = items[(p.work[1].rem_euclid(3)) as usize];
            let seats = [
                p.work[2] as u8,
                (p.work[2] >> 8) as u8,
                (p.work[2] >> 16) as u8,
            ];
            Some(ActivePuzzleHudSnapshot::MusicBox {
                cursor: p.work[0].clamp(0, 3) as usize,
                selected_item_id,
                seats,
            })
        }
        (41, 10) => {
            let letters = [
                BRIEFCASE_TRUNK_DRUMS[0][(puzzle.raw()[PZ_DRUM] & 7) as usize],
                BRIEFCASE_TRUNK_DRUMS[1][(puzzle.raw()[PZ_DRUM + 1] & 7) as usize],
                BRIEFCASE_TRUNK_DRUMS[2][(puzzle.raw()[PZ_DRUM + 2] & 7) as usize],
                BRIEFCASE_TRUNK_DRUMS[3][(puzzle.raw()[PZ_DRUM + 3] & 7) as usize],
            ];
            let hint_word = flags.get(412).then(|| selected_briefcase_word(flags));
            Some(ActivePuzzleHudSnapshot::BriefcaseDrums {
                cursor: p.work[0].clamp(0, 3) as usize,
                letters,
                hint_word,
            })
        }
        (42, 3) => Some(ActivePuzzleHudSnapshot::Room312Vcr {
            has_videotape: inventory.has_item(23),
        }),
        (55, 6) => Some(ActivePuzzleHudSnapshot::BaldwinTombstone {
            cursor_board: p.work[0].clamp(0, 2) as usize,
            pending_rotation: (p.work[1] & 3) as u8,
            placed: [flags.get(691), flags.get(692), flags.get(693)],
        }),
        _ => None,
    }
}
