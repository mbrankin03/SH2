//! Versioned snapshot and Golden Trace (`JSONL`) schemas for `sh2-retail-bridge`.

use std::io::Write;

use serde::{Deserialize, Serialize};

use crate::env::RetailEnvironmentInfo;
use crate::signatures::GameVersion;
use crate::Result;

/// Schema version for `RetailFrameSnapshot` and `GoldenTraceHeader`.
pub const RETAIL_BRIDGE_SCHEMA_VERSION: u32 = 1;

/// Snapshot of a single active `SubCharacter` actor (`0x01FB1000`, stride `0x2CC`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RetailActorSnapshot {
    /// Pool slot index (`+0x000`, `0..31`).
    pub index: i32,
    /// Primary status bitfield (`+0x004`).
    pub status: u32,
    /// Archetype / kind ID (`+0x010`, e.g., `0x10e` = Maria, `0x200..0x20d` = enemies).
    pub kind: i16,
    /// World position in PS2 millimeters (`+0x01C`, `[X, Y, Z]`).
    pub pos_mm: [f32; 3],
    /// Facing yaw in radians (`+0x030`).
    pub yaw_rad: f32,
    /// Current HP (`+0x13C`).
    pub hp: f32,
    /// Pending damage this tick (`+0x11C`).
    pub pending_damage: f32,
    /// Base-layer active animation clip ID (`*(i16*)(*(u32*)(subchar + 0x258) + 0x00)`,
    /// `FUN_005394f0`).
    #[serde(default)]
    pub anim_clip_id: i16,
    /// Base-layer absolute `.anm` frame index + Q12 fractional offset (`+0x24C` / `+0x238`,
    /// `FUN_00539360`, `FUN_00539480`).
    #[serde(default)]
    pub anim_frame_abs: f32,
    /// Base-layer clip-relative frame offset (`anim_frame_abs - start_frame`, `FUN_00539360`).
    #[serde(default)]
    pub anim_frame_rel: f32,
}

/// Snapshot of an active `Effect2` (`hh_class_manager`) VFX instance (`0x009562F8`, stride `0x58`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RetailEffect2Instance {
    /// Class descriptor index (`0..57`, `+0x00`, `FUN_004cb0d0`).
    pub class_id: u32,
    /// Human-readable class name verified from `SLUS_202.28` `0x00370560`.
    pub class_name: String,
    /// Instance handle (`+0x04`).
    pub handle: u32,
    /// World position in PS2 millimeters (`+0x10..+0x1B`, `hh_class_blood_00.c:151`).
    pub pos_mm: [f32; 3],
    /// Elapsed instance lifetime in seconds (`+0x4C`, `InstanceManager:141`).
    pub timer_s: f32,
}

/// Snapshot of `vcWork` camera state (`0x01F8123C..94`, FOV `0x01F80FC0`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RetailCameraSnapshot {
    /// Live camera eye position in PS2 mm (`vcWork.cam_pos`).
    pub eye_mm: [f32; 3],
    /// Live camera look-at target in PS2 mm (`vcWork.watch_pos`).
    pub target_mm: [f32; 3],
    /// Camera pitch (`ang_x`, `0x01F81290`) and yaw (`ang_y`, `0x01F81294`) angles in radians
    /// (`FUN_00519aa0`).
    pub angles_xy_rad: [f32; 2],
    /// Active camera FOV (`CameraFOV`).
    pub fov: f32,
}

/// Snapshot of active depth-fog, `fogSetColor`, and `.fcl` `FogEnv` parameters
/// (`0x00942C20..34`, `0x01F7D634`, `0x01F7A678..AC`, `FUN_00488f40` / `FUN_00487510`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RetailFogSnapshot {
    /// Depth-fog near plane (`FogNear`, `0x00942C34`).
    pub near: f32,
    /// Depth-fog far plane (`FogFar`, `0x00942C30`).
    pub far: f32,
    /// Active environment fog RGB (`NewEnvFogRGB`, `0x00942C20`).
    pub active_rgb: u32,
    /// Base environment fog RGB (`OriginalEnvFogRGB`, `0x01F7D634`).
    pub base_rgb: u32,
    /// Fog animation speed / `grid_repulsion_f14` (`FogSpeed`, `0x01F7A68C`).
    pub speed: f32,
    /// Packed `AARRGGBB` particle & 2D screen-fog color (`fogSetColor` `FUN_00487510`, `0x01F7A6AC`).
    #[serde(default)]
    pub particle_color_argb: u32,
    /// Active `.fcl` 3D fog particle count (`fogSetPartNum` `FUN_00487550`, `0x01F7A694`).
    #[serde(default)]
    pub env_part_num: i16,
    /// Active `.fcl` volume half-extent in PS2 mm (`FUN_00488f40`, `0x01F7A678`).
    #[serde(default)]
    pub env_area_mm: f32,
    /// Active `.fcl` particle billboard radius in PS2 mm (`FUN_00488f40`, `0x01F7A680`).
    #[serde(default)]
    pub env_size_mm: f32,
    /// Active `.fcl` fixed floor/anchor Y in PS2 mm (`FUN_00488f40`, `0x01F7A690`).
    #[serde(default)]
    pub env_y_fix_mm: f32,
    /// Active `.fcl` target particle alpha byte (`FUN_00488f40`, `0x01F7A69E`).
    #[serde(default)]
    pub env_alpha_u8: u8,
    /// Active `.fcl` vertical subdivision shift (`FUN_00488f40`, `0x01F7A6A2`).
    #[serde(default)]
    pub env_subdiv: u8,
    /// Active `.fcl` environment & `fog_blow` bitflags (`FUN_00488f40`, `0x01F7A6A8`, bit `0x100` = `fog_blow`).
    #[serde(default)]
    pub env_flags: u16,
}

/// Snapshot of an active 3D positional SFX channel (`se_3d_channel_data`, 8 slots × `0x20`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RetailSe3dChannel {
    /// Channel slot index (`0..8`).
    pub slot: u8,
    /// Sound effect ID (`+0x00`, non-zero when active).
    pub se_id: i32,
    /// 3D world position (`+0x0C..+0x17`, PS2 mm).
    pub pos_mm: [f32; 3],
    /// Volume / radius parameter (`+0x1C`).
    pub volume_param: f32,
}

/// Snapshot of an active 2D/ambient SFX channel (`se_2d_manage_data`, 4 slots × `0x28`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RetailSe2dChannel {
    /// Channel slot index (`0..4`).
    pub slot: u8,
    /// Sound effect ID (`+0x00`, non-zero when active).
    pub se_id: i32,
    /// Timer / volume parameter (`+0x20`).
    pub timer_param: f32,
}

/// Snapshot of active retail audio channels (`SeCallReset` tables + `BgmNow`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RetailAudioSnapshot {
    /// Active BGM track/page ID (`DAT_01f80bc0` `BgmNow`, `FUN_00515990` `0x00515990`).
    #[serde(default)]
    pub bgm_id: i32,
    /// Active 3D channel count (`_se_3d_channel_number`).
    pub se_3d_active_count: i32,
    /// Active 3D positional SFX channels (only populated slots with `se_id != 0`).
    pub se_3d_channels: Vec<RetailSe3dChannel>,
    /// Active 2D/ambient SFX channels (only populated slots with `se_id != 0`).
    pub se_2d_channels: Vec<RetailSe2dChannel>,
}

/// Processed player input block (`FUN_0052e4c0` `0x0052e4c0`, 32-byte `key_now` struct at
/// `0x01FB7F0C..0x01FB7F2B` = `PlayerAnalogX - 0x0C`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RetailInputSnapshot {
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

/// Complete single-tick telemetry snapshot read from live `sh2pc.exe` memory.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RetailFrameSnapshot {
    /// Monotonic frame/poll sequence number.
    pub frame_idx: u64,
    /// Elapsed milliseconds since poll/record start.
    pub elapsed_ms: u64,
    /// Active 1-based retail stage ID (`1..=58`, `StageID`, `0x01DBBF80`).
    #[serde(default)]
    pub stage_id: u8,
    /// Active room ID (`RoomID`, `0x01FB7DAC`).
    pub room_id: u32,
    /// Low byte of active stage/event index (`u32` `DAT_00932178`, `EventIndex`, `0x00932178`).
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
    /// Flashlight switch (`0` = off, non-zero = on).
    pub flashlight_on: bool,
    /// Inventory screen state (`0` = gameplay).
    pub inventory_status: u8,
    /// Player dying/dead state (`0` = alive, `1` = dying, `2` = dead).
    pub player_is_dying: u8,
    /// Processed analog X input byte (`0x01FB7F18`).
    pub player_analog_x: u8,
    /// Active player (`SubCharacter` pointed to by `PlayerWork.player`).
    pub player: Option<RetailActorSnapshot>,
    /// All active `SubCharacter` actors (including player and enemies).
    pub actors: Vec<RetailActorSnapshot>,
    /// Live `vcWork` camera snapshot.
    pub camera: RetailCameraSnapshot,
    /// Live depth-fog snapshot.
    pub fog: RetailFogSnapshot,
    /// Live SFX & BGM channel snapshot.
    pub audio: RetailAudioSnapshot,
    /// Processed 32-byte retail player input block (`0x01FB7F0C..0x01FB7F2B`), when readable.
    #[serde(default)]
    pub input: Option<RetailInputSnapshot>,
    /// Active `Effect2` (`hh_class_manager`) VFX instances, when initialized.
    #[serde(default)]
    pub effect2: Vec<RetailEffect2Instance>,
}

/// First line of a Golden Trace `.jsonl` file capturing binary and environment metadata.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GoldenTraceHeader {
    /// Always `"header"` to distinguish from `"frame"` lines in `.jsonl`.
    pub record_type: String,
    /// Wire/file schema version (`RETAIL_BRIDGE_SCHEMA_VERSION`).
    pub schema_version: u32,
    /// Detected `sh2pc.exe` binary version.
    pub game_version: GameVersion,
    /// Lowercase hex MD5 digest of `sh2pc.exe`.
    pub binary_md5: String,
    /// Target poll rate in Hz (e.g., 30 or 60).
    pub sample_hz: u32,
    /// Retail runtime environment (Vanilla vs. SH2:EE + active `d3d8.ini` flags).
    pub environment: RetailEnvironmentInfo,
}

/// Per-frame line in a Golden Trace `.jsonl` file.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GoldenTraceFrame {
    /// Always `"frame"`.
    pub record_type: String,
    /// Captured telemetry snapshot.
    pub snapshot: RetailFrameSnapshot,
}

/// Streaming writer for Golden Trace `.jsonl` files.
pub struct GoldenTraceWriter<W: Write> {
    writer: W,
}

impl<W: Write> GoldenTraceWriter<W> {
    /// Write the initial `GoldenTraceHeader` line and return the trace writer.
    pub fn start(mut writer: W, header: &GoldenTraceHeader) -> Result<Self> {
        serde_json::to_writer(&mut writer, header)?;
        writer.write_all(b"\n")?;
        Ok(Self { writer })
    }

    /// Append a single `RetailFrameSnapshot` as one JSONL record.
    pub fn write_frame(&mut self, snapshot: RetailFrameSnapshot) -> Result<()> {
        let rec = GoldenTraceFrame {
            record_type: "frame".to_string(),
            snapshot,
        };
        serde_json::to_writer(&mut self.writer, &rec)?;
        self.writer.write_all(b"\n")?;
        Ok(())
    }

    /// Flush buffered JSONL records to disk.
    pub fn flush(&mut self) -> Result<()> {
        self.writer.flush()?;
        Ok(())
    }
}
