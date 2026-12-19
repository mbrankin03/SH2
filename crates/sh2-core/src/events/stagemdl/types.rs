//! Constants and data types for animated stage-placed `.mdl` props (`stagemdl.c`).

use std::f32::consts::{FRAC_PI_2, PI};

use crate::events::EventFlags;

/// Model kind ID for Lakeview Hotel Lobby Music Box (`data/chr/item/org.mdl`).
pub const MODEL_KIND_HOTEL_MUSIC_BOX: u16 = 0x0524;
/// Model kind ID for Labyrinth Rotating Cube Room (`sh2pc.exe` `0x00582c50`, `data/chr/item/box.mdl`).
pub const MODEL_KIND_LABYRINTH_CUBE: u16 = 0x0522;
/// Model kind ID for Labyrinth Elevator Gate prop (`sh2pc.exe` `0x00582fdd`, `data/chr/item/evj.mdl`).
pub const MODEL_KIND_LABYRINTH_ELEVATOR_GATE: u16 = 0x0530;
/// Model kind ID for Old Man Coin in Wood Side garbage chute (`Patches/OldManCoinFix.cpp:30`, `data/chr/item/x_coinelder.mdl`).
pub const MODEL_KIND_OLD_MAN_COIN: u16 = 0x071f;
/// Model kind ID for Maria resting in Brookhaven Room S3 (`sh2pc.exe` `0x0058ee0f`, `data/chr/mar/lll_mar.mdl`).
pub const MODEL_KIND_MARIA_RESTING: u16 = 0x0106;
/// Model kind ID for Abstract Daddy room 24-bone wall pistons (`sh2pc.exe` `0x005814a5`, `data/chr/item/cda.mdl`).
pub const MODEL_KIND_ABSTRACT_DADDY_PISTONS: u16 = 0x051f;
/// Abstract Daddy wall pistons (`cda.mdl`) world position in `ps97` (`ACT2_LABYRINTH_E_MODEL_LIST`
/// `sh2pc.exe` `0x008d0010`).
pub const ABSTRACT_DADDY_PISTONS_POS_MM: [f32; 3] = [20_000.0, -1_000.0, 60_000.0];
/// Per-bone angular velocity table for `cda.mdl`'s 24 pistons (`sh2pc.exe` `0x008d0518`, `0x005814cc`).
pub const ABSTRACT_DADDY_PISTON_SPEEDS: [f32; 24] = [
    0.8462, 0.4614, 0.8548, 0.9873, 0.7685, 0.8462, 0.5648, 0.8747, 0.2136, 0.9875, 0.2469, 0.6745,
    0.4435, 0.6874, 0.7897, 0.6878, 0.4549, 0.1577, 0.6549, 0.5265, 0.9847, 0.5487, 0.7845, 0.4871,
];
/// Per-bone piston thrust axis/direction (`0=+X, 1=-X, 2=+Z, 3=-Z`, `sh2pc.exe` `0x008d0578`).
pub const ABSTRACT_DADDY_PISTON_DIRS: [u8; 24] = [
    2, 0, 0, 0, 1, 0, 0, 1, 2, 2, 1, 1, 3, 3, 3, 0, 1, 3, 3, 1, 2, 2, 1, 1,
];
/// Piston angular speed scale (`3.0`, `sh2pc.exe` `0x0062ede0` at `0x005814d3`).
pub const ABSTRACT_DADDY_PISTON_SPEED_SCALE: f32 = 3.0;
/// Piston sinusoidal half-stroke amplitude in mm (`212.5` mm -> `[0..425]` mm stroke, `sh2pc.exe` `0x0071d390`).
pub const ABSTRACT_DADDY_PISTON_AMPLITUDE_MM: f32 = 212.5;

/// Flag `186` (`0xba`): Maria is resting on the bed in Brookhaven Hospital Room S3 (`Stage 20`).
pub const FLAG_MARIA_RESTING_ROOM_S3: usize = 186;

/// Hotel Music Box base & figurine angular span (`5 * PI` rad = `15.707964`, `sh2pc.exe` `0x00715cf8`).
pub const MUSIC_BOX_ROTATION_SPAN_RAD: f32 = 5.0 * PI;
/// Hotel Music Box lid/crank (bone 2) angular span (`3.75 * PI` rad = `11.7809725`, `sh2pc.exe` `0x00715cf4`).
pub const MUSIC_BOX_LID_SPAN_RAD: f32 = 3.75 * PI;
/// Hotel Music Box opening phase end ratio (`0.1`, `sh2pc.exe` `0x0069e7e8`).
pub const MUSIC_BOX_PHASE_OPEN_END: f32 = 0.1;
/// Hotel Music Box closing phase start ratio (`0.9`, `sh2pc.exe` `0x0069f3a8`).
pub const MUSIC_BOX_PHASE_CLOSE_START: f32 = 0.9;

/// Hotel Lobby Music Box world placement in PS2 mm (`sh2pc.exe` `0x008cb970`).
pub const HOTEL_MUSIC_BOX_POS_MM: [f32; 3] = [-20_000.0, 0.0, 24_000.0];
/// Labyrinth Rotating Cube world placement in PS2 mm (`sh2pc.exe` `0x008d1368`).
pub const LABYRINTH_CUBE_POS_MM: [f32; 3] = [20_000.0, -400.0, -24_050.0];
/// Labyrinth Elevator Gate world placement in PS2 mm (`sh2pc.exe` `0x008d12c8`).
pub const LABYRINTH_ELEVATOR_GATE_POS_MM: [f32; 3] = [-19_062.5, 0.0, -100_000.0];
/// Old Man Coin world placement in PS2 mm (`sh2pc.exe` `0x008de900` + `0x08`).
pub const OLD_MAN_COIN_POS_MM: [f32; 3] = [-103_369.96, -495.0, 9_170.001];
/// Old Man Coin world yaw in radians (`0x3ffafb5d`, `sh2pc.exe` `0x008de900` + `0x18`).
pub const OLD_MAN_COIN_YAW_RAD: f32 = 1.960_796;

/// Labyrinth Rotating Cube quarter-turn angle (`PI / 2` rad = `1.5707964`, `sh2pc.exe` `0x006a14e4`).
pub const LABYRINTH_CUBE_STEP_RAD: f32 = FRAC_PI_2;

/// Labyrinth Rotating Cube 4x4 `(x_step * 4 + y_step)` doorway alignment table (`sh2pc.exe` `0x008d14d4`).
///
/// Value `> 0` sets flag bit `0x20` (`sh2pc.exe` `0x00582cdd`); value `> 1` sets flag bit `0x40` (`0x00582cf2`).
pub const LABYRINTH_CUBE_ALIGNMENT_TABLE: [u8; 16] =
    [2, 1, 2, 0, 1, 0, 1, 0, 0, 1, 1, 0, 0, 0, 0, 0];

/// Labyrinth Elevator bottom floor Y coordinate in PS2 mm (`-45600.0`, `sh2pc.exe` `0x0071eb68`).
pub const LABYRINTH_ELEVATOR_BOTTOM_Y_MM: f32 = -45_600.0;

/// Labyrinth Elevator speed factor (`500.0 mm/s`, `sh2pc.exe` `0x0062d230`).
pub const LABYRINTH_ELEVATOR_SPEED_MM_PER_SEC: f32 = 500.0;

/// Labyrinth Elevator Gate travel distance in PS2 mm (`450.0` = `0x43e10000`, `sh2pc.exe` `0x00582fd0`).
pub const LABYRINTH_ELEVATOR_GATE_TRAVEL_MM: f32 = 450.0;

/// Labyrinth Elevator Gate translation speed in PS2 mm/s (`1000.0` = `0x447a0000`, `sh2pc.exe` `0x00582f06`).
pub const LABYRINTH_ELEVATOR_GATE_SPEED_MM_PER_SEC: f32 = 1_000.0;

/// Labyrinth Elevator sound IDs (`sh2pc.exe` `0x005831ad` & `Patches/LabyrinthElevatorVolumeFix.cpp:48`).
pub const SE_LABYRINTH_ELEVATOR_LOOP: u16 = 0x4653;
pub const SE_LABYRINTH_ELEVATOR_STOP: u16 = 0x4654;
pub const SE_LABYRINTH_GATE_OPEN: u16 = 0x4655;
pub const SE_LABYRINTH_GATE_CLOSE: u16 = 0x4656;

/// Maria resting world position in Brookhaven Room S3 in PS2 mm (`sh2pc.exe` `0x008d85fc`).
pub const MARIA_ROOM_S3_POS_MM: [f32; 3] = [99_742.56, 203.282_56, 58_623.12];
/// Maria resting yaw in radians (`PI` = `0x40490fdb`, `sh2pc.exe` `0x0058ee2c`).
pub const MARIA_ROOM_S3_YAW_RAD: f32 = PI;
/// Maria resting animation ID (`0x0d49`, `sh2pc.exe` `0x0058ee39`).
pub const MARIA_ROOM_S3_ANIM_ID: u16 = 0x0d49;

/// Identifies which stage-placed `.mdl` prop an instance represents.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum StageModelKind {
    /// Hotel Lobby Music Box (`Stage 40`, `0x0524`, `data/chr/item/org.mdl`).
    HotelMusicBox,
    /// Labyrinth Rotating Cube Room (`Stage 36`, `0x0522`).
    LabyrinthRotatingCube,
    /// Labyrinth Elevator Gate (`Stage 35/36`, `0x0520`).
    LabyrinthElevatorGate,
    /// Old Man Coin in Garbage Chute (`Stage 13`, `0x071f`).
    OldManCoin,
    /// Maria Resting in Brookhaven Room S3 (`Stage 20`, `0x0106`).
    MariaRestingRoomS3,
    /// Abstract Daddy Room 24-Bone Wall Pistons (`Stage 35`, `ps97`, `0x051f`, `data/chr/item/cda.mdl`).
    AbstractDaddyPistons,
}

impl StageModelKind {
    /// Returns the original PS2/PC `chara_data_load` model kind ID.
    #[inline]
    #[must_use]
    pub const fn model_kind_id(self) -> u16 {
        match self {
            Self::HotelMusicBox => MODEL_KIND_HOTEL_MUSIC_BOX,
            Self::LabyrinthRotatingCube => MODEL_KIND_LABYRINTH_CUBE,
            Self::LabyrinthElevatorGate => MODEL_KIND_LABYRINTH_ELEVATOR_GATE,
            Self::OldManCoin => MODEL_KIND_OLD_MAN_COIN,
            Self::MariaRestingRoomS3 => MODEL_KIND_MARIA_RESTING,
            Self::AbstractDaddyPistons => MODEL_KIND_ABSTRACT_DADDY_PISTONS,
        }
    }

    /// Returns the canonical relative `.mdl` path under `data/` (verified against retail `data/chr/`).
    #[inline]
    #[must_use]
    pub const fn asset_rel_path(self) -> &'static str {
        match self {
            Self::HotelMusicBox => "chr/item/org.mdl",
            Self::LabyrinthRotatingCube => "chr/item/box.mdl",
            Self::LabyrinthElevatorGate => "chr/item/evj.mdl",
            Self::OldManCoin => "chr/item/x_coinelder.mdl",
            Self::MariaRestingRoomS3 => "chr/mar/lll_mar.mdl",
            Self::AbstractDaddyPistons => "chr/item/cda.mdl",
        }
    }
}

/// Per-bone local transform override applied to a stage-placed `.mdl` skeleton.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BoneTransformOverride {
    /// Target bone index in the `.mdl` skeleton (e.g. `6`, `7`, `8` for music box figurines; `1` for cube).
    pub bone_index: u8,
    /// Local translation offset in PS2 mm `[x, y, z]`.
    pub translation_mm: [f32; 3],
    /// Local Euler rotation in radians `[pitch_x, yaw_y, roll_z]`.
    pub rotation_rad: [f32; 3],
}

/// Positional sound cue emitted by an animated stage model (e.g. Labyrinth lift gates & descent).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StageModelAudioCue {
    /// Retail `sddata.bin` sound effect ID (`0x4653`..`0x4656`).
    pub sound_id: u16,
    /// Normalized playback volume (`1.0` with SH2:EE `LabyrinthElevatorVolumeFix`, `0.8` vanilla).
    pub volume: f32,
}

/// Runtime descriptor for a placed stage `.mdl` prop ready for `sh2-renderer` consumption.
#[derive(Debug, Clone, PartialEq)]
pub struct StageModelInstance {
    /// Prop kind identifier.
    pub kind: StageModelKind,
    /// Original PS2/PC `chara_data_load` model kind ID.
    pub model_kind_id: u16,
    /// Relative `.mdl` path under `data/`.
    pub asset_rel_path: &'static str,
    /// Whether this prop should currently be rendered.
    pub visible: bool,
    /// World-space position in PS2 mm `[x, y, z]`.
    pub position_mm: [f32; 3],
    /// World-space Euler rotation in radians `[pitch_x, yaw_y, roll_z]`.
    pub rotation_rad: [f32; 3],
    /// Optional skeletal animation ID (e.g. `0x0d49` for Maria resting on bed).
    pub anim_id: Option<u16>,
    /// Per-bone local transform overrides (cylinder, figurines, rotating cube bone 1, lift gates).
    pub bone_overrides: Vec<BoneTransformOverride>,
}

/// Hotel Lobby Music Box runtime animation state (`Stage 40`, `sh2pc.exe` `0x0057b400..0x0057b720`).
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
}

/// Labyrinth Rotating Cube Room state (`Stage 36`, `sh2pc.exe` `0x00582bd0`).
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

/// Labyrinth Elevator Gates & Cabin descent state (`Stage 35/36`, `sh2pc.exe` `0x00583160`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LabyrinthElevatorState {
    /// Whether the elevator cabin is currently descending.
    pub descending: bool,
    /// Current cabin Y position in PS2 mm (`0.0` top -> `-45600.0` bottom).
    pub cabin_y_mm: f32,
    /// Gate open ratio (`0.0` closed -> `1.0` fully open).
    pub gate_open_ratio: f32,
    /// Target gate open state (`true` = opening, `false` = closing).
    pub gate_target_open: bool,
    /// Gate translation travel in PS2 mm when fully open.
    pub gate_travel_mm: f32,
    /// Tracks whether the arrival stop sound (`0x4654`) has already fired.
    pub arrived: bool,
    /// Accumulated audio fade time in seconds (`0x01d835e4`, stepped by `LabyrinthElevatorVolumeFix` `1/60` vs `1/30`).
    pub audio_fade_secs: f32,
}

impl Default for LabyrinthElevatorState {
    fn default() -> Self {
        Self {
            descending: false,
            cabin_y_mm: 0.0,
            gate_open_ratio: 0.0,
            gate_target_open: false,
            gate_travel_mm: LABYRINTH_ELEVATOR_GATE_TRAVEL_MM,
            arrived: false,
            audio_fade_secs: 0.0,
        }
    }
}

/// Inputs to [`super::StageModelManager::tick`] for one simulation step.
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
}

/// Output produced by [`super::StageModelManager::tick`] for the current frame.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct StageModelTickOutput {
    /// Active stage-placed `.mdl` prop instances for the current stage.
    pub instances: Vec<StageModelInstance>,
    /// Sound effect cues triggered during this frame.
    pub audio_cues: Vec<StageModelAudioCue>,
}
