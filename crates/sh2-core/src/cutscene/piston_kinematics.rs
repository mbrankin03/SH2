//! Doorway piston retraction index (`PistonRoom.cpp`) and Wood Side Room 307 `b_doo.glb`
//! closet door replacement (`ClosetRoomEnhanced`) / bonus audio state (`ClosetCutsceneBonusAudio`)
//! (`SH2-105`, `SH2-474`).
//!
//! # Ground Truth (`sh2pc.exe`, `PistonRoom.cpp`, `ClosetCutscene.cpp`, `Common/Settings.h`, & `PlayWavSound.cpp`)
//! 1. **Abstract Daddy Doorway Piston (`PistonRoom.cpp:35..64`, `sh2pc.exe` `0x005814d9`)**:
//!    - All 24-piston kinematics and tables live canonically in `events::stagemdl::types::constants`
//!      (`ABSTRACT_DADDY_PISTON_SPEEDS`, `ABSTRACT_DADDY_PISTON_DIRS`, `ABSTRACT_DADDY_PISTON_SPEED_SCALE`,
//!      `ABSTRACT_DADDY_PISTON_AMPLITUDE_MM`) and `events::stagemdl::labyrinth_en::tick_stage35_labyrinth_e`.
//!    - During `CS_PS_ANGELA_BOSS_FINISH` (`demo_no = 68`), once `CameraX == 20278.414f` (`0x469E6CD4`),
//!      `PistonRoom.cpp:50..56` replaces `fadd [esi*4+0x01d83570]` at `0x005814d9` with `fadd 2.50f`
//!      (`0x40200000`) for `PistonList[1]` (`0x01d83574`, bone `1`).
//! 2. **Wood Side Rm 307 `b_doo.glb` Replacement (`ClosetRoomEnhanced` in `ClosetCutscene.cpp:258..290`)**:
//!    - Replaces `kClosetModelTable` (`b_doo_pos`, `kind_id = 0x040C`, `data/chr/item/b_doo.mdl`) during
//!      `CS_APT_RPT_CLOSET` (`demo_no = 14`) with optional `sh2e/model/b_doo.glb` transformed by
//!      `CLOSET_DOOR_WORLD_MATRIX` (`closetXForm`), visible when `scene_frame < 359.5 || scene_frame > 1695.0`
//!      (`Common/Settings.h:238..239`).
//!    - Like `dmr.glb`, `b_doo.glb` renders in post-scene `encode_glb_overlays` without shadow/mirror integration.
//! 3. **Closet Cutscene Bonus Audio (`ClosetCutsceneBonusAudio` in `PlayWavSound.cpp:37..38,321..346`)**:
//!    - Requires `ClosetRoomEnhanced` (`enable_sh2ee_world_fixes`), `sh2e/model/b_doo.glb` present on disk,
//!      `demo_no == 14` (`CS_APT_RPT_CLOSET`), and `scene_frame > 1900.0`. Stops immediately when any condition
//!      becomes false or playback exits/scrubs backward (`StopWavSoundBuffer(ClosetCutsceneID)`).

use super::atmosphere::{CS_APT_RPT_FIGHT_DEMO_NO, R_LAB_BOTTOM_D_ID, R_LAB_TOP_H_ID};
use super::stage_fixes::{CS_APT_RPT_CLOSET_DEMO_NO, R_APT_E_RM_307_ID};

/// Index (`1`, corresponding to `PistonItem = PistonList + 4` at `0x01D83574` in `PistonRoom.cpp:41..52`)
/// of the doorway piston whose phase addend is replaced with `+2.50f` (`0x40200000`) at `0x005814d9`.
pub const DOORWAY_PISTON_INDEX: usize = 1;

/// `DramaDemo_AnimInfo` `kind_id` (`0x040C`) for `"b_doo_pos"` (`data/chr/item/b_doo.mdl`,
/// `cutscene/anim_info/table.rs:369..374`).
pub const MODEL_KIND_CLOSET_DOOR: u16 = 0x040C;

/// Returns `true` if `room_id` or `demo_no` corresponds to the Abstract Daddy piston room.
#[inline]
#[must_use]
pub const fn is_piston_room_active(room_id: u32, demo_no: u16) -> bool {
    matches!(room_id, R_LAB_BOTTOM_D_ID | R_LAB_TOP_H_ID) || matches!(demo_no, 67 | 68)
}

/// Cutscene frame (`359.5f` in `Common/Settings.h:238`, used in `ClosetCutscene.cpp:269`) at which
/// the replacement 3D closet door (`b_doo.glb`) hides when switching to the interior closet POV.
pub const CLOSET_DOOR_HIDE_START_FRAME: f32 = 359.5;

/// Cutscene frame (`1695.0f` in `Common/Settings.h:239`, used in `ClosetCutscene.cpp:269`) after which
/// the replacement 3D closet door (`b_doo.glb`) reappears when switching back to the exterior Room 307 camera.
pub const CLOSET_DOOR_HIDE_END_FRAME: f32 = 1695.0;

/// Cutscene frame (`1900.0f` in `PlayWavSound.cpp:334`) at which the optional bonus audio cue
/// (`sh2e/sound/extra/sankaku_toujyou_2.wav`) is triggered in `CS_APT_RPT_CLOSET` (`demo_no = 14`).
pub const CLOSET_BONUS_AUDIO_TRIGGER_FRAME: f32 = 1900.0;

/// Relative path to the Pyramid Head closet cutscene bonus audio file (`PlayWavSound.cpp:37`),
/// loaded into `MenuAudioBank::closet_bonus_audio` (`sh2e/sound/extra/sankaku_toujyou_2.wav`).
pub const CLOSET_BONUS_AUDIO_WAV_PATH: &str = "sh2e/sound/extra/sankaku_toujyou_2.wav";

/// Exact 4x4 `D3DXMATRIX` rows (`closetXForm` in `ClosetCutscene.cpp:258..261`) positioning the
/// replacement `sh2e/model/b_doo.glb` closet door in Wood Side Apartments Room 307 (`R_APT_E_RM_307`).
///
/// Because `D3DXMATRIX` multiplies row vectors (`v_row * M`), passing these 4 rows directly to
/// `glam::Mat4::from_cols_array_2d(&CLOSET_DOOR_WORLD_MATRIX)` yields the exact column-vector
/// equivalent (`M^T * v_col`).
pub const CLOSET_DOOR_WORLD_MATRIX: [[f32; 4]; 4] = [
    [-0.999_675, 0.000_000, 0.025_510, 0.000_000],
    [-0.025_510, 0.000_240, -0.999_675, 0.000_000],
    [-0.000_006, -1.000_000, -0.000_240, 0.000_000],
    [-21_059.994, -550.000_55, -101_184.02, 1.000_000],
];

/// Evaluated state for the Wood Side Room 307 `b_doo.glb` replacement overlay (`ClosetCutscene.cpp:258..269`)
/// and bonus audio trigger (`PlayWavSound.cpp:334..339`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ClosetDoorReplacementState {
    /// Whether optional `sh2e/model/b_doo.glb` should render during the current frame (`ClosetCutscene.cpp:269`).
    pub render_replacement_door: bool,
    /// `D3DXMATRIX` rows (`closetXForm`, `ClosetCutscene.cpp:258..261`) for `sh2e/model/b_doo.glb`.
    pub world_matrix: [[f32; 4]; 4],
    /// Whether the `sankaku_toujyou_2.wav` trigger (`scene_frame > 1900.0`, `PlayWavSound.cpp:334`) is active.
    pub bonus_audio_triggered: bool,
}

impl Default for ClosetDoorReplacementState {
    fn default() -> Self {
        Self {
            render_replacement_door: false,
            world_matrix: CLOSET_DOOR_WORLD_MATRIX,
            bonus_audio_triggered: false,
        }
    }
}

impl ClosetDoorReplacementState {
    /// Evaluates `ClosetDoorReplacementState` for `(room_id, demo_no, scene_frame, bonus_audio_enabled)`.
    #[inline]
    #[must_use]
    pub fn evaluate(
        room_id: u32,
        demo_no: u16,
        scene_frame: f32,
        bonus_audio_enabled: bool,
    ) -> Self {
        let in_closet_cutscene = demo_no == CS_APT_RPT_CLOSET_DEMO_NO;
        let in_room_307 = room_id == R_APT_E_RM_307_ID
            || in_closet_cutscene
            || demo_no == CS_APT_RPT_FIGHT_DEMO_NO;

        let render_replacement_door = if !in_room_307 {
            false
        } else if in_closet_cutscene {
            !(CLOSET_DOOR_HIDE_START_FRAME..=CLOSET_DOOR_HIDE_END_FRAME).contains(&scene_frame)
        } else {
            true
        };

        let bonus_audio_triggered = bonus_audio_enabled
            && in_closet_cutscene
            && scene_frame > CLOSET_BONUS_AUDIO_TRIGGER_FRAME;

        Self {
            render_replacement_door,
            world_matrix: CLOSET_DOOR_WORLD_MATRIX,
            bonus_audio_triggered,
        }
    }
}
