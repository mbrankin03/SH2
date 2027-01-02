//! Labyrinth 3D interactive puzzles (`Stages 34, 36`): Rotating Face Cube & 6 Hanged Men (`SH2-521`).

use crate::config::RiddleDifficulty;
use crate::events::stages_act2::{
    inspect_hanged_corpse_message, pull_hangman_noose, read_hangman_poem_hint,
    rotate_labyrinth_face_cube, CubeTurnDirection, HangmanNooseOutcome,
};
use crate::events::{
    CameraOverrideCommand, EventFlags, ProgContext, PuzzleState, PROG_KEY_A, PROG_KEY_B,
    PROG_KEY_DOWN, PROG_KEY_LEFT, PROG_KEY_RIGHT, PROG_KEY_UP,
};
use crate::types::EventCamSetData;

use super::super::{PickupAnimContext, ProgTickOut};

/// Labyrinth Rotating Face Cube closeup camera eye `[x, y, z]` in PS2 mm
/// (`sh2pc.exe` `EvProgControlCube` `0x00581dc0`, `.rdata` `0x008d1510`).
pub const LABYRINTH_CUBE_CAM_POS_MM: [f32; 3] = [20_300.0, -860.0, -23_600.08];

/// Labyrinth Rotating Face Cube closeup camera watch target `[x, y, z]` in PS2 mm
/// (`sh2pc.exe` `EvProgControlCube` `0x00581dba`, `.rdata` `0x008d1520`).
pub const LABYRINTH_CUBE_CAM_WATCH_MM: [f32; 3] = [20_170.0, -770.0, -23_780.0];

/// Labyrinth Rotating Face Cube closeup camera roll in radians
/// (`sh2pc.exe` `EvProgControlCube` `0x00581db0`, `.rdata` `0x008d1530` = `0x3e4ccccd`).
pub const LABYRINTH_CUBE_CAM_ROLL_RAD: f32 = 0.2;

/// Labyrinth Rotating Face Cube closeup camera projection `scr_z` written to `DAT_01f80fc0`
/// (`sh2pc.exe` `EvProgControlCube` `0x00581dca`, `.rdata` `0x008d1534` = `0x43c80000`).
pub const LABYRINTH_CUBE_CAM_FOV_SCR_Z: f32 = 400.0;

/// Labyrinth Rotating Face Cube closeup James `[x, z]` position in PS2 mm
/// (`sh2pc.exe` `EvProgControlCube` `0x00581d78` `0x469e5c00 = 20270.0`,
/// `0x00581d84` `0xc6b09000 = -22600.0`).
pub const LABYRINTH_CUBE_JAMES_POS_XZ_MM: [f32; 2] = [20_270.0, -22_600.0];

/// Labyrinth Rotating Face Cube closeup James yaw in radians (`-PI`, `0xc0490fdb`,
/// `sh2pc.exe` `EvProgControlCube` `0x00581da4`).
pub const LABYRINTH_CUBE_JAMES_YAW_RAD: f32 = -std::f32::consts::PI;

/// Stage 36 `stage_labyrinth_n_msg_e.mes` index `8` (`0x08`, `sh2pc.exe` `0x0057f5bd`:
/// `EvSubMessage(0x08)`): *"His face is covered with a piece of paper..."*
pub const HANGMAN_CORPSE_INTRO_MSG_ID: i32 = 8;

/// Stage 36 `stage_labyrinth_n_msg_e.mes` index `13` (`0x0d`, `sh2pc.exe` `0x0057f7e3`:
/// `EvSubQuestion(0x0d)`): *"There is a rope hanging from the ceiling."*
pub const HANGMAN_NOOSE_PROMPT_MSG_ID: i32 = 13;

/// Builds the 1:1 retail `EventCamSetData` for Stage 34 `#3` (`EvProgControlCube` `0x00581c50`).
#[must_use]
pub const fn labyrinth_cube_closeup_camera_data() -> EventCamSetData {
    EventCamSetData {
        flag: 1,
        pad: [0; 3],
        cam_pos: [
            LABYRINTH_CUBE_CAM_POS_MM[0],
            LABYRINTH_CUBE_CAM_POS_MM[1],
            LABYRINTH_CUBE_CAM_POS_MM[2],
            0.0,
        ],
        cam_watch: [
            LABYRINTH_CUBE_CAM_WATCH_MM[0],
            LABYRINTH_CUBE_CAM_WATCH_MM[1],
            LABYRINTH_CUBE_CAM_WATCH_MM[2],
            0.0,
        ],
        fov: LABYRINTH_CUBE_CAM_FOV_SCR_Z,
        roll: LABYRINTH_CUBE_CAM_ROLL_RAD,
        reserve: [0.0; 2],
    }
}

/// Stage 34 `#3`: Labyrinth Rotating Face Cube (`EvProgControlCube`, `sh2pc.exe` `0x00581c50`).
///
/// - Step `0`: locks James (`JmsEventMode(jms, 1)` `0x00581cff`), saves James's original pose
///   (`0x00581d69..0x00581d9e`), moves James to `(20270.0, y, -22600.0)` yaw `-PI`
///   (`0x00581d78..0x00581da4`), and locks the closeup camera (`0x008d1510`/`0x008d1520`,
///   `roll = 0.2`, `fov = 400.0`, `0x00581db0..0x00581dd7`).
/// - Step `1`: Up/Down/Left/Right rotates the cube 90 degrees (`rotate_labyrinth_face_cube`),
///   updating flags `317..=326` and emitting `SE 0x4970`/`0x4971` + `0x4972`. Confirm or Cancel
///   restores James's saved pose (`0x00582408..0x00582431`), releases the camera override, and exits.
pub(crate) fn tick_labyrinth_cube(
    p: &mut ProgContext,
    down: u32,
    flags: &mut EventFlags,
    pickup_anim_ctx: PickupAnimContext,
    out: &mut ProgTickOut,
) {
    match p.step {
        0 => {
            p.locked = true;
            p.saved_player_pose = Some((pickup_anim_ctx.player_pos, pickup_anim_ctx.player_yaw));
            out.camera_override = Some(CameraOverrideCommand::Lock(
                labyrinth_cube_closeup_camera_data(),
            ));
            out.player_teleport = Some((
                [
                    LABYRINTH_CUBE_JAMES_POS_XZ_MM[0],
                    pickup_anim_ctx.player_y,
                    LABYRINTH_CUBE_JAMES_POS_XZ_MM[1],
                ],
                LABYRINTH_CUBE_JAMES_YAW_RAD,
            ));
            p.step = 1;
            out.finished = false;
        }
        1 => {
            if (down & (PROG_KEY_A | PROG_KEY_B)) != 0 {
                out.camera_override = Some(CameraOverrideCommand::Release);
                if let Some((saved_pos, saved_yaw)) = p.saved_player_pose.take() {
                    out.player_teleport = Some((saved_pos, saved_yaw));
                }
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
            out.camera_override = Some(CameraOverrideCommand::Release);
            if let Some((saved_pos, saved_yaw)) = p.saved_player_pose.take() {
                out.player_teleport = Some((saved_pos, saved_yaw));
            }
            p.locked = false;
            out.finished = true;
        }
    }
}

/// Stage 36 `#1..#3`: Labyrinth 6 Hanged Men (`0x0057f560`, `0x0057f780`, `0x0057fab0`).
///
/// - `#1` (`0x0057f560`, `ps113` corpse room): Step `0` emits retail `EvSubMessage(8)`
///   (`0x0057f5bd`) so the player receives immediate visible feedback; `Left`/`Right` cycles
///   corpses `0..=5`, `A` inspects (`inspect_hanged_corpse_message`), `B` exits cleanly.
/// - `#2` (`0x0057f780`, `ps137` noose room): Step `0` emits retail `EvSubQuestion(13)`
///   (`0x0057f7e3`); `Left`/`Right` cycles nooses `0..=5`, `A` pulls, `B` exits cleanly.
/// - `#3` (`0x0057fab0`): Read gallows poem hint.
pub(crate) fn tick_labyrinth_hangman(
    p: &mut ProgContext,
    down: u32,
    flags: &mut EventFlags,
    puzzle: &PuzzleState,
    riddle: RiddleDifficulty,
    out: &mut ProgTickOut,
) {
    if p.prog_no == 3 {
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
            // Emit exact retail step-0 message (`0x0057f5bd` `EvSubMessage(8)` for `#1`,
            // `0x0057f7e3` `EvSubQuestion(13)` for `#2`) so 3D room entry never looks frozen.
            out.active_message_id = Some(if p.prog_no == 1 {
                HANGMAN_CORPSE_INTRO_MSG_ID
            } else {
                HANGMAN_NOOSE_PROMPT_MSG_ID
            });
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
            out.active_message_id = None;
            p.locked = false;
            out.finished = true;
        }
    }
}
