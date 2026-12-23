//! Wire packet types received over localhost UDP from `sh2-retail-bridge mirror`.

use serde::{Deserialize, Serialize};

/// Default localhost UDP port for live retail shadow mirroring (`127.0.0.1:47202`).
pub const DEFAULT_RETAIL_MIRROR_PORT: u16 = 47_202;

/// Expected wire schema version (`sh2-retail-bridge::schema::RETAIL_BRIDGE_SCHEMA_VERSION`).
pub const RETAIL_MIRROR_SCHEMA_VERSION: u32 = 1;

/// Mirrored `SubCharacter` actor (`sh2pc.exe` `0x01FB1000`, stride `0x2CC`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MirroredActor {
    /// Pool slot index (`0..31`).
    pub index: i32,
    /// Primary status bitfield (`+0x004`).
    pub status: u32,
    /// Archetype / kind ID (`+0x010`).
    pub kind: i16,
    /// World position in PS2 millimeters (`+0x01C`).
    pub pos_mm: [f32; 3],
    /// Facing yaw in radians (`+0x030`).
    pub yaw_rad: f32,
    /// Current HP (`+0x13C`).
    pub hp: f32,
    /// Pending hit damage (`+0x11C`).
    pub pending_damage: f32,
    /// Base-layer active animation clip ID (`FUN_005394f0`).
    #[serde(default)]
    pub anim_clip_id: i16,
    /// Base-layer absolute `.anm` frame index + Q12 fractional offset (`+0x24C` / `+0x238`).
    #[serde(default)]
    pub anim_frame_abs: f32,
    /// Base-layer clip-relative frame offset (`FUN_00539360`).
    #[serde(default)]
    pub anim_frame_rel: f32,
}

/// Mirrored `vcWork` camera state (`0x01F8123C..94`, FOV `0x01F80FC0`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MirroredCamera {
    /// Camera eye in PS2 mm.
    pub eye_mm: [f32; 3],
    /// Camera look-at target in PS2 mm.
    pub target_mm: [f32; 3],
    /// Camera pitch (`ang_x` @ `0x01F81290`) and yaw (`ang_y` @ `0x01F81294`) in radians.
    pub angles_xy_rad: [f32; 2],
    /// PS2/PC projection focal distance `scr_z` in pixels (`0x01F80FC0`, default `448.0`;
    /// `fov_y_rad = 2 * atan2(256.0, scr_z)` ≈ `59.49°`, `FUN_0045b2a0` / `ChangeClosetSpawn.cpp`).
    pub fov: f32,
}

/// Mirrored depth-fog parameters (`0x00942C20..34`, `0x01F7D634`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MirroredFog {
    /// Depth-fog near plane (`0x00942C34`).
    pub near: f32,
    /// Depth-fog far plane (`0x00942C30`).
    pub far: f32,
    /// Active environment fog RGB (`0x00942C20`).
    pub active_rgb: u32,
    /// Base environment fog RGB (`0x01F7D634`).
    pub base_rgb: u32,
    /// Fog animation speed (`0x01F7A68C`).
    pub speed: f32,
}

/// Mirrored 3D positional SFX channel (`se_3d_channel_data`, 8 slots × `0x20`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MirroredSe3dChannel {
    /// Channel slot index (`0..8`).
    pub slot: u8,
    /// Sound effect ID.
    pub se_id: i32,
    /// World position in PS2 mm.
    pub pos_mm: [f32; 3],
    /// Volume / radius parameter.
    pub volume_param: f32,
}

/// Mirrored 2D/ambient SFX channel (`se_2d_manage_data`, 4 slots × `0x28`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MirroredSe2dChannel {
    /// Channel slot index (`0..4`).
    pub slot: u8,
    /// Sound effect ID.
    pub se_id: i32,
    /// Timer / volume parameter.
    pub timer_param: f32,
}

/// Mirrored active retail audio channels.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MirroredAudio {
    /// Active BGM track/page ID (`DAT_01f80bc0` `BgmNow`, `sh2pc.exe` `FUN_00515990` `0x00515990`).
    #[serde(default)]
    pub bgm_id: i32,
    /// Active 3D SFX channel count.
    pub se_3d_active_count: i32,
    /// Populated 3D SFX slots.
    pub se_3d_channels: Vec<MirroredSe3dChannel>,
    /// Populated 2D SFX slots.
    pub se_2d_channels: Vec<MirroredSe2dChannel>,
}

/// Mirrored processed player input block (`sh2pc.exe` `FUN_0052e4c0` `0x0052e4c0`,
/// 32-byte `key_now` struct at `0x01FB7F0C..0x01FB7F2B` = `PlayerAnalogX - 0x0C`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct MirroredInput {
    /// Left analog stick X (`+0x0C` = `0x01FB7F18`, `i8`: negative = left, positive = right).
    pub stick_x: i8,
    /// Left analog stick Y (`+0x0D` = `0x01FB7F19`, `i8`: negative = forward, positive = backward).
    pub stick_y: i8,
    /// Right analog stick X (`+0x0E` = `0x01FB7F1A`, `i8`).
    pub rstick_x: i8,
    /// Right analog stick Y (`+0x0F` = `0x01FB7F1B`, `i8`).
    pub rstick_y: i8,
    /// D-pad / keyboard forward (`+0x10` = `0x01FB7F1C`).
    pub dpad_up: bool,
    /// D-pad / keyboard backward (`+0x11` = `0x01FB7F1D`).
    pub dpad_down: bool,
    /// D-pad / keyboard turn left (`+0x12` = `0x01FB7F1E`).
    pub dpad_left: bool,
    /// D-pad / keyboard turn right (`+0x13` = `0x01FB7F1F`).
    pub dpad_right: bool,
    /// Action / confirm rising-edge trigger (`+0x00` = `0x01FB7F0C`).
    pub action_pressed: bool,
    /// Run held (`+0x01` = `0x01FB7F0D`).
    pub run_held: bool,
    /// Action / attack held (`+0x02` = `0x01FB7F0E`).
    pub action_held: bool,
    /// Ready weapon / aim (`R2`) held (`+0x06` = `0x01FB7F12`).
    pub aim_held: bool,
    /// Search View (`L2`) held (`+0x07` = `0x01FB7F13`, `FUN_00534660`).
    pub search_view_held: bool,
    /// Strafe left (`L1`) held (`+0x1A` = `0x01FB7F26`).
    pub strafe_left: bool,
    /// Strafe right (`R1`) held (`+0x1B` = `0x01FB7F27`).
    pub strafe_right: bool,
}

/// Mirrored active `Effect2` (`hh_class_manager`) VFX instance (`sh2pc.exe` `0x009562F8`, stride `0x58`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MirroredEffect2Instance {
    /// Class descriptor index (`0..57`, `+0x00`, `FUN_004cb0d0`).
    pub class_id: u32,
    /// Human-readable class name (`SLUS_202.28` `0x00370560`).
    pub class_name: String,
    /// Instance handle (`+0x04`).
    pub handle: u32,
    /// World position in PS2 millimeters (`+0x10..+0x1B`).
    pub pos_mm: [f32; 3],
    /// Elapsed lifetime in seconds (`+0x4C`).
    pub timer_s: f32,
}

/// Complete single-frame telemetry snapshot streamed from `sh2-retail-bridge`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MirroredSnapshot {
    /// Monotonic frame sequence number.
    pub frame_idx: u64,
    /// Elapsed milliseconds since mirror start.
    pub elapsed_ms: u64,
    /// Active 1-based retail stage ID (`1..=58`, `stg_overlay.c` `0x01DBBF80`).
    #[serde(default)]
    pub stage_id: u8,
    /// Active room ID (`RoomID`, `0x01FB7DAC`).
    pub room_id: u32,
    /// Active stage/event index (`EventIndex`, `0x00932178`).
    pub event_index: u8,
    /// Active campaign chapter (`ChapterID`, `0x01DBC00C`).
    pub chapter_id: u8,
    /// Fade/transition state (`TransitionState`, `0x01F7D490`).
    pub transition_state: u32,
    /// Action difficulty (`0..=4`).
    pub action_difficulty: i8,
    /// Riddle difficulty (`0..=4`).
    pub riddle_difficulty: i8,
    /// Active cutscene ID (`0` = none).
    pub cutscene_id: u32,
    /// Cutscene playback position.
    pub cutscene_pos: f32,
    /// Cutscene timer.
    pub cutscene_timer: f32,
    /// Flashlight on/off.
    pub flashlight_on: bool,
    /// Inventory screen state (`0` = gameplay).
    pub inventory_status: u8,
    /// Player dying/dead state (`0` = alive, `1` = dying, `2` = dead).
    pub player_is_dying: u8,
    /// Processed analog X input byte.
    pub player_analog_x: u8,
    /// Active player `SubCharacter`, if valid.
    pub player: Option<MirroredActor>,
    /// All active `SubCharacter` actors.
    pub actors: Vec<MirroredActor>,
    /// Live `vcWork` camera snapshot.
    pub camera: MirroredCamera,
    /// Live depth-fog snapshot.
    pub fog: MirroredFog,
    /// Live SFX & BGM snapshot.
    pub audio: MirroredAudio,
    /// Processed retail player input block (`0x01FB7F0C..0x01FB7F2B`), when recorded.
    #[serde(default)]
    pub input: Option<MirroredInput>,
    /// Active `Effect2` (`hh_class_manager`) VFX instances, when recorded.
    #[serde(default)]
    pub effect2: Vec<MirroredEffect2Instance>,
}

/// UDP datagram envelope sent by `sh2-retail-bridge mirror`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RetailMirrorPacket {
    /// Wire schema version (must equal [`RETAIL_MIRROR_SCHEMA_VERSION`]).
    pub schema_version: u32,
    /// Detected `sh2pc.exe` binary version label (`"V10"`, `"V11"`, `"Dc"`, `"Unknown"`).
    pub game_version: String,
    /// Whether SH2:EE (`d3d8.dll`) is active in the retail process.
    pub sh2ee_loaded: bool,
    /// Live snapshot polled from `sh2pc.exe`.
    pub snapshot: MirroredSnapshot,
}
