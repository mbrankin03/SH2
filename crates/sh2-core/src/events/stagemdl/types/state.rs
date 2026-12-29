//! Runtime state, instance descriptor, tick input, and tick output structs for `stagemdl`.

use crate::events::EventFlags;

use super::constants::LABYRINTH_ELEVATOR_GATE_TRAVEL_MM;
use super::StageModelKind;

/// Per-bone local transform override applied to a stage-placed `.mdl` skeleton.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BoneTransformOverride {
    /// Target bone index in the `.mdl` skeleton.
    pub bone_index: u8,
    /// Local translation offset in PS2 mm `[x, y, z]`.
    pub translation_mm: [f32; 3],
    /// Local Euler rotation in radians `[pitch_x, yaw_y, roll_z]`.
    pub rotation_rad: [f32; 3],
}

/// Positional/2D sound cue emitted by an animated stage model (e.g. Labyrinth lift gates & descent).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StageModelAudioCue {
    /// Retail `sddata.bin` sound effect ID (`0x4653`..`0x4656`).
    pub sound_id: u16,
    /// Normalized playback volume (`1.0` with SH2:EE `LabyrinthElevatorVolumeFix`, `0.8` vanilla,
    /// or `0.0` for silent-start `0x4654` per `FUN_00515580(0x4654, 0, 0)` at `0x00582f40`).
    pub volume: f32,
}

/// Runtime descriptor for a placed stage `.mdl` prop ready for `sh2-renderer` consumption.
#[derive(Debug, Clone, PartialEq)]
pub struct StageModelInstance {
    /// Prop kind identifier.
    pub kind: StageModelKind,
    /// Per-kind instance index (e.g. `0..=5` for Stage 36's 6 `b_rop.mdl` hanging ropes).
    pub instance_id: u8,
    /// Original PS2/PC `chara_data_load` model kind ID.
    pub model_kind_id: u16,
    /// Relative `.mdl` path under `data/`.
    pub asset_rel_path: &'static str,
    /// Optional relative `.anm` path under `data/` when driven by a skeletal clip (`anim_id`).
    pub anm_rel_path: Option<&'static str>,
    /// Whether this prop should currently be rendered.
    pub visible: bool,
    /// World-space position in PS2 mm `[x, y, z]`.
    pub position_mm: [f32; 3],
    /// World-space Euler rotation in radians `[pitch_x, yaw_y, roll_z]`.
    pub rotation_rad: [f32; 3],
    /// Optional skeletal animation ID (e.g. `0x0d49` for Maria resting on bed, `8301..=8303` for `b_nik.anm`).
    pub anim_id: Option<u16>,
    /// Initial frame offset within `anim_id`'s clip applied when the instance first initializes its
    /// animation clock (`_920` `SLUS_202.28` `0x0034c470` / `sh2pc.exe` `0x00555594`).
    pub anim_start_frame_offset: u16,
    /// Per-bone local transform overrides (cylinder, figurines, rotating cube bone 1, lift gates).
    pub bone_overrides: Vec<BoneTransformOverride>,
}

/// Hotel Lobby Music Box runtime animation state (`Stage 40`, `sh2pc.exe` `0x0057b400..0x0057ba50`).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct MusicBoxAnimState {
    /// Whether the music box tune is currently playing.
    pub playing: bool,
    /// Elapsed playback time in seconds (`0x01d83350`).
    pub elapsed_secs: f32,
    /// Total tune duration in seconds.
    pub duration_secs: f32,
    /// Base/cylinder bone `0` rotation angle in radians (`0x01d83354`).
    pub cylinder_angle_rad: f32,
    /// Lid/crank bone `2` rotation angle in radians (`0x01d8335c`, clamps to `PI` at `>= 0.9 * dur`).
    pub lid_angle_rad: f32,
    /// Per-figurine Y rotation angles for bones `6`, `7`, `8` (`0x01d8336c`, `0x01d83370`, `0x01d83374`).
    pub figurine_angles_rad: [f32; 3],
    /// Hotel 3F Corridor Key (`0x0747`) bone 0 Z-spin angle in radians (`0x01d83384`).
    pub key_3f_angle_rad: f32,
}

/// Labyrinth Rotating Cube Room state (`Stage 34`, `sh2pc.exe` `0x00582bd0`).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct LabyrinthCubeState {
    /// Quarter-turn index around X axis (`0..=3`, `edi`).
    pub x_quarter_turns: u8,
    /// Quarter-turn index around Y axis (`0..=3`, `ebx`).
    pub y_quarter_turns: u8,
    /// Doorway alignment bit `0x20` (`table[x*4 + y] > 0`).
    pub doorway_flag_20: bool,
    /// Doorway alignment bit `0x40` (`table[x*4 + y] > 1`).
    pub doorway_flag_40: bool,
}

/// Labyrinth Elevator Gates & Cabin descent state (`Stage 34`, `sh2pc.exe` `0x00582d60`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LabyrinthElevatorState {
    /// Whether the elevator cabin is currently descending.
    pub descending: bool,
    /// Current cabin Y position in PS2 mm (`0.0` top -> `-45600.0` bottom).
    pub cabin_y_mm: f32,
    /// Gate open ratio (`0.0` closed -> `1.0` fully open). Default `1.0` (`450.0 mm`, wide open).
    pub gate_open_ratio: f32,
    /// Target gate open state (`true` = opening, `false` = closing).
    pub gate_target_open: bool,
    /// Gate translation travel in PS2 mm when fully open (`450.0 mm`, `0x006c86e0`).
    pub gate_travel_mm: f32,
    /// Current gate offset in PS2 mm (`_DAT_01d83610`: `450.0` open -> `0.0` closed).
    pub gate_offset_mm: f32,
    /// Current gate speed in PS2 mm/s (`_DAT_01d83614`, ramps by `800*dt` capped at `1000`).
    pub gate_velocity_mm_per_sec: f32,
    /// Delay timer after gate closes before setting `flag(313)` (`_DAT_01d83618`, `> 2.0 s`).
    pub close_wait_secs: f32,
    /// Delay timer after `flag(314)` before gate opens (`_DAT_01d8361c`, `> 2.0 s`).
    pub open_wait_secs: f32,
    /// Tracks whether the arrival stop sequence (`FUN_00515f10(0x4654)` at `0x005831ad`) has fired.
    pub arrived: bool,
    /// Accumulated audio fade time in seconds (`LabyrinthElevatorVolumeFix` `1/60` vs `1/30`).
    pub audio_fade_secs: f32,
    /// Per-frame cabin speed displacement `_DAT_01d835e4` (`0.0..=audio_fade_dt * 500.0`, ramped
    /// by `audio_fade_dt * 6.0` at `0x00583388`/`0x0058339b`) feeding `FUN_005169f0(0x4654, ...)`
    /// (`0x00582f48..0x00582f6c`).
    pub audio_speed_frame_mm: f32,
    /// Latched cabin Y displacement when cruise speed was first reached (`_DAT_01d835dc`, `0x005833d6`),
    /// used to begin symmetric deceleration at `-45600.0 - accel_dist_mm`.
    pub accel_dist_mm: f32,
    /// Horizontal shaft shake offset `[x, z]` in PS2 mm (`_DAT_01d835f4`, `_DAT_01d835fc`, `0x0058332e..0x00583364`).
    pub shake_xz_mm: [f32; 2],
    /// Deterministic ANSI-LCG state backing `FUN_00448670` (`shRandI`) / `FUN_00448690` (`shRandF`).
    pub rng_state: u32,
}

impl Default for LabyrinthElevatorState {
    fn default() -> Self {
        Self {
            descending: false,
            cabin_y_mm: 0.0,
            gate_open_ratio: 1.0,
            gate_target_open: true,
            gate_travel_mm: LABYRINTH_ELEVATOR_GATE_TRAVEL_MM,
            gate_offset_mm: LABYRINTH_ELEVATOR_GATE_TRAVEL_MM,
            gate_velocity_mm_per_sec: 0.0,
            close_wait_secs: 0.0,
            open_wait_secs: 0.0,
            arrived: false,
            audio_fade_secs: 0.0,
            audio_speed_frame_mm: 0.0,
            accel_dist_mm: 0.0,
            shake_xz_mm: [0.0, 0.0],
            rng_state: 0x1999_0901,
        }
    }
}

/// Sliding two-leaf elevator door state for Stage 41 (`evj.mdl`, `0x01d83348`) and
/// Stage 43 (`evk.mdl`, `0x01d83140`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HotelElevatorDoorState {
    /// Current per-leaf Z opening distance in PS2 mm (`0.0` closed -> `max_open_mm` open).
    pub open_offset_mm: f32,
    /// Whether the doors are actively opening (`true`) or closing (`false`).
    pub target_open: bool,
    /// Tracks whether the initial flag-based state has been synchronized.
    pub initialized: bool,
}

impl Default for HotelElevatorDoorState {
    fn default() -> Self {
        Self {
            open_offset_mm: 0.0,
            target_open: true,
            initialized: false,
        }
    }
}

/// Rooftop Final Boss Bed/Frame (`0x0517`, `lsi.mdl`, Stages `48..=51`) collapse timers
/// (`sh2pc.exe` `0x0093295c` for Flag `503`, `0x00932910` for Flag `504`).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct RooftopBedFrameState {
    /// Elapsed collapse time in seconds for phase 1 (bones `0x12, 0x13, 0x32, 0x33`).
    pub phase1_secs: f32,
    /// Elapsed collapse time in seconds for phase 2 (bones `0x1e, 0x1f, 0x3e, 0x3f`).
    pub phase2_secs: f32,
}

/// Inputs to [`super::super::StageModelManager::tick`] for one simulation step.
#[derive(Debug, Clone, Copy)]
pub struct StageModelTickInput<'a> {
    /// Retail stage ID (`1..=58`).
    pub stage_id: u16,
    /// Delta time in seconds (e.g. `1.0 / 60.0` or `1.0 / 30.0`).
    pub dt_secs: f32,
    /// Global `16384`-bit story progression flag bank.
    pub flags: &'a EventFlags,
    /// Whether SH2:EE fixes (`OldManCoinFix`, `LabyrinthElevatorVolumeFix`) are enabled.
    pub enable_sh2ee_fixes: bool,
    /// Whether the game is running in 60 FPS mode (used by `LabyrinthElevatorVolumeFix`).
    pub sixty_fps_mode: bool,
    /// Optional active indoor room numeric ID (`ConnectCharaWorkAdminIn` `0x001cb8c0:422`) used to
    /// scope multi-room stage props (e.g. Stage 37 `ps193` hanging meats vs `ps189`).
    pub room_id: Option<u16>,
    /// Optional active camera world position in PS2 mm (`vwGetViewPosition` in `enNIKCtrlMain`
    /// `0x0014ddd0:2427-2437`) for `< 300.0 mm` camera proximity hiding.
    pub camera_pos_mm: Option<[f32; 3]>,
    /// Optional player (James) world position in PS2 mm (`*(sh2jms + 0x1c..=0x24)` in retail PC
    /// `sh2pc.exe` `0x0043f6b8..0x0043f732` for Rooftop Ending stairwell collapse Flags `503`/`504`).
    pub player_pos_mm: Option<[f32; 3]>,
    /// When `true` alongside `enable_sh2ee_fixes`, applies the SH2:EE `PistonRoom.cpp`
    /// (`Patches/PistonRoom.cpp:35..64`, `0x005814d9`) `+2.50f` (`PISTON_DOORWAY_PROP_OFFSET`)
    /// phase replacement to doorway wall piston bone `1` (`PistonList[1]` at `0x01d83574`)
    /// during `CS_PS_ANGELA_BOSS_FINISH` (`demo_no == 68`) after `CameraX == 20278.414f`.
    pub retract_doorway_piston: bool,
}

/// Per-room world-space translation override emitted by `stagemdl.c`
/// (e.g. `sh2pc.exe` `FUN_00582d60` `0x0058341e..0x0058344a` calling `FUN_0047d260` on
/// `0xb0043..=0xb0045` = `ps67..=ps69` to scroll the Labyrinth elevator shaft).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RoomTranslationOverride {
    /// Numeric room file ID (e.g. `67` for `ps67.map`, matching `GpuMap::base_room_id`).
    pub room_id: u16,
    /// World-space offset `[x, y, z]` in PS2 mm added to the room's static geometry.
    pub offset_mm: [f32; 3],
}

/// Output produced by [`super::super::StageModelManager::tick`] for the current frame.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct StageModelTickOutput {
    /// Active stage-placed `.mdl` prop instances for the current stage.
    pub instances: Vec<StageModelInstance>,
    /// Sound effect cues triggered during this frame.
    pub audio_cues: Vec<StageModelAudioCue>,
    /// Per-frame looping 2D SE volume updates (`FUN_005169f0`, e.g. `0x4654` elevator rumble fade).
    pub audio_volume_updates: Vec<(u16, f32)>,
    /// Sound effect IDs to stop this frame (`FUN_00515f10`, e.g. `0x4654` on elevator arrival).
    pub stop_sound_ids: Vec<u16>,
    /// Global `EventFlags` bits raised by stage model state machines this frame (e.g. `flag(313)`,
    /// `flag(314)`, `flag(315)` from `FUN_00582d60`).
    pub set_flags: Vec<usize>,
    /// Optional retail PC `DAT_0079b830` (`can_quicksave`) lock/unlock write (e.g. `FUN_00582d60`
    /// `0x00583159` -> `Some(false)` while descending, `0x005831ba` -> `Some(true)` on arrival).
    pub set_can_quicksave: Option<bool>,
    /// Per-room world-space translation overrides (`FUN_0047d260`, e.g. `ps67..=ps69` elevator shaft).
    pub room_translations: Vec<RoomTranslationOverride>,
    /// Optional scripted camera shake mode write (`sh2pc.exe` `FUN_0051d020` `DAT_01f81210`, e.g.
    /// `Some(1)` during Labyrinth elevator descent, `Some(3)` on arrival, `Some(0)` after `0.5 s`).
    pub set_camera_shake_mode: Option<i32>,
    /// Optional gamepad vibration command emitted this frame (`sh2pc.exe` `FUN_004f4dc0`, e.g.
    /// Labyrinth elevator gate slide, descent vibration, and arrival thump).
    pub haptic_rumble: Option<crate::input::HapticFeedback>,
}
