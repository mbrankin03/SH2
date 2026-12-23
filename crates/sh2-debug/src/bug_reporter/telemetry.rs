//! Structured telemetry snapshot and UTC timestamp helpers for `SH2-43` bug & crash reports.
//!
//! Pure data module with zero GPU, windowing, or network dependencies (`AGENTS.md` §1).

use std::sync::{Mutex, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use sh2_core::config::AppConfig;

use crate::playtest_overlay::PlaytestOverlaySnapshot;

/// Discriminator between interactive playtest/bug notes and automatic panic crash dumps.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BugReportKind {
    /// User-triggered playtest note or bug report (`F10` / `F8` / Dev Console `report`).
    #[default]
    PlaytestNote,
    /// Automatically captured unhandled Rust panic (`std::panic::set_hook`).
    Crash,
}

/// High-level subsystem tag attached to each playtest note or crash report.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BugReportCategory {
    /// Visuals, shaders, fog, lighting, textures, shadows, or 3D geometry.
    #[default]
    Rendering,
    /// Camera rails (`.cam`), OTS/FPS framing, or transitions.
    Camera,
    /// BGM, ambient SFX, footsteps, voice lines, or mixing.
    Audio,
    /// In-engine `DramaDemo` cutscenes, FMVs, or subtitles.
    Cutscene,
    /// Combat, enemy AI, hit detection, or player death/HP.
    Combat,
    /// Menus, inventory, map, memos, save/load, or HUD.
    Ui,
    /// `.cld` walls, floors, doors, or stage triggers.
    Collision,
    /// Unhandled panic or fatal runtime error.
    Crash,
    /// General observation that does not fit another category.
    Other,
}

impl BugReportCategory {
    /// Ordered list of categories cycled via `Tab` inside the interactive playtest modal.
    pub const PLAYTEST_CYCLE: [BugReportCategory; 8] = [
        Self::Rendering,
        Self::Camera,
        Self::Audio,
        Self::Cutscene,
        Self::Combat,
        Self::Ui,
        Self::Collision,
        Self::Other,
    ];

    /// Short uppercase UI badge label.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Rendering => "RENDERING",
            Self::Camera => "CAMERA",
            Self::Audio => "AUDIO",
            Self::Cutscene => "CUTSCENE",
            Self::Combat => "COMBAT",
            Self::Ui => "UI",
            Self::Collision => "COLLISION",
            Self::Crash => "CRASH",
            Self::Other => "OTHER",
        }
    }

    /// Lowercase filesystem/markdown slug.
    #[must_use]
    pub const fn slug(self) -> &'static str {
        match self {
            Self::Rendering => "rendering",
            Self::Camera => "camera",
            Self::Audio => "audio",
            Self::Cutscene => "cutscene",
            Self::Combat => "combat",
            Self::Ui => "ui",
            Self::Collision => "collision",
            Self::Crash => "crash",
            Self::Other => "other",
        }
    }

    /// Advances to the next playtest category (wrapping around).
    #[must_use]
    pub fn next(self) -> Self {
        let pos = Self::PLAYTEST_CYCLE
            .iter()
            .position(|&c| c == self)
            .unwrap_or(0);
        Self::PLAYTEST_CYCLE[(pos + 1) % Self::PLAYTEST_CYCLE.len()]
    }

    /// Steps to the previous playtest category (wrapping around).
    #[must_use]
    pub fn prev(self) -> Self {
        let pos = Self::PLAYTEST_CYCLE
            .iter()
            .position(|&c| c == self)
            .unwrap_or(0);
        let len = Self::PLAYTEST_CYCLE.len();
        Self::PLAYTEST_CYCLE[(pos + len - 1) % len]
    }
}

/// Complete diagnostic telemetry snapshot written to `telemetry.json` inside every report bundle.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BugReportTelemetry {
    /// Unique bundle identifier (e.g., `note_20261203_165500` or `crash_20261203_165500`).
    pub report_id: String,
    /// UTC timestamp in ISO-8601 format (`YYYY-MM-DDTHH:MM:SSZ`).
    pub timestamp_utc: String,
    /// Report type (`playtest_note` or `crash`).
    pub kind: BugReportKind,
    /// Subsystem category tag.
    pub category: BugReportCategory,
    /// Optional tester note entered in the modal or `report <note>` command.
    pub note: String,
    /// Active campaign stage ID (`1..=58`), if in campaign mode.
    pub stage_id: Option<u16>,
    /// Human-readable stage or room name.
    pub stage_name: String,
    /// Active room/tile ID (e.g., `"er01"`, `"ob01"`, `"ca12"`).
    pub room_id: String,
    /// Currently loaded outdoor map tiles, if any.
    pub loaded_tiles: Vec<String>,
    /// Player world position in PS2 millimeters (`[X, Y, Z]`).
    pub player_pos_mm: [f32; 3],
    /// Player facing yaw in degrees (`0..360`).
    pub player_yaw_deg: f32,
    /// Active `.cld` floor surface material name.
    pub floor_material: String,
    /// Player current HP (`0.0..=max_hp`).
    pub player_hp: f32,
    /// Player max HP (`100.0` normal).
    pub player_max_hp: f32,
    /// Player life/combat state label (`Alive`, `Dying`, `Dead`, `GameOver`).
    pub player_life_state: String,
    /// Active player skeletal animation clip index, if available.
    pub active_anim_index: Option<usize>,
    /// Active player skeletal animation frame, if available.
    pub active_anim_frame: Option<f32>,
    /// Active camera mode (`PS2 Rail`, `OTS (Right)`, `FPS`, `Cutscene`).
    pub camera_mode: String,
    /// Camera eye world position in PS2 millimeters (`[X, Y, Z]`).
    pub camera_eye_mm: [f32; 3],
    /// Active `.cam` rail volume index, if any.
    pub camera_cam_slot: Option<usize>,
    /// Active `.fcl` `FogEnv` zone index, if any.
    pub fcl_env_zone: Option<usize>,
    /// Effective depth-fog near plane distance in PS2 millimeters (mm).
    pub fog_near_mm: f32,
    /// Effective depth-fog far plane distance in PS2 millimeters (mm).
    pub fog_far_mm: f32,
    /// Active BGM page index (`0..=47`).
    pub bgm_page: u32,
    /// Active BGM track filename or relative path (e.g. `"bgm_101.aix"`), if playing.
    pub bgm_track: Option<String>,
    /// Currently playing ambient/oneshot SE IDs.
    pub playing_se_ids: Vec<u32>,
    /// Active cutscene/demo identifier, if a `DramaDemo` or FMV is playing.
    pub active_cutscene: Option<String>,
    /// Active test room / runtime mode label (e.g., `"Campaign"`, `"ObservationDeck"`).
    pub active_test_room: String,
    /// Whether gameplay (`in_game_active`) is active vs. title/menus.
    pub in_game_active: bool,
    /// Instantaneous/smoothed framerate in frames per second.
    pub fps: f32,
    /// Frame time in milliseconds (ms).
    pub frame_time_ms: f32,
    /// Active swapchain present mode label.
    pub present_mode: String,
    /// GPU adapter name reported by `wgpu`.
    pub gpu_adapter: String,
    /// GPU driver name reported by `wgpu` (`adapter.get_info().driver`, `SH2-298`).
    #[serde(default)]
    pub gpu_driver: String,
    /// GPU driver version/build string reported by `wgpu` (`adapter.get_info().driver_info`, `SH2-298`).
    #[serde(default)]
    pub gpu_driver_info: String,
    /// Graphics API backend reported by `wgpu` (e.g., `"Vulkan"`, `"Dx12"`, `"Metal"`).
    pub wgpu_backend: String,
    /// Host operating system (`std::env::consts::OS`).
    pub os: String,
    /// Host CPU architecture (`std::env::consts::ARCH`).
    pub arch: String,
    /// Current window / swapchain dimensions in pixels (`[width, height]`).
    pub window_size: [u32; 2],
    /// Active engine & game options (`video`, `audio`, `controls`, `game`, `debug`, `mods`)
    /// enabled at the moment the report was captured.
    #[serde(default)]
    pub options: AppConfig,
    /// Panic payload message (populated only for `BugReportKind::Crash`).
    pub panic_message: Option<String>,
    /// Panic source file/line/column (populated only for `BugReportKind::Crash`).
    pub panic_location: Option<String>,
    /// Optional retail mirror snapshot + live parity deltas attached when `F10` is pressed
    /// during `--mirror-retail` (`SH2-402`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub retail_parity: Option<crate::retail_bridge::RetailParityBundleData>,
}

impl Default for BugReportTelemetry {
    fn default() -> Self {
        Self {
            report_id: String::new(),
            timestamp_utc: String::new(),
            kind: BugReportKind::PlaytestNote,
            category: BugReportCategory::Rendering,
            note: String::new(),
            stage_id: None,
            stage_name: String::new(),
            room_id: String::new(),
            loaded_tiles: Vec::new(),
            player_pos_mm: [0.0; 3],
            player_yaw_deg: 0.0,
            floor_material: "Unknown".to_string(),
            player_hp: 100.0,
            player_max_hp: 100.0,
            player_life_state: "Alive".to_string(),
            active_anim_index: None,
            active_anim_frame: None,
            camera_mode: "PS2 Rail".to_string(),
            camera_eye_mm: [0.0; 3],
            camera_cam_slot: None,
            fcl_env_zone: None,
            fog_near_mm: 0.0,
            fog_far_mm: 0.0,
            bgm_page: 0,
            bgm_track: None,
            playing_se_ids: Vec::new(),
            active_cutscene: None,
            active_test_room: String::new(),
            in_game_active: false,
            fps: 0.0,
            frame_time_ms: 0.0,
            present_mode: String::new(),
            gpu_adapter: String::new(),
            gpu_driver: String::new(),
            gpu_driver_info: String::new(),
            wgpu_backend: String::new(),
            os: std::env::consts::OS.to_string(),
            arch: std::env::consts::ARCH.to_string(),
            window_size: [0, 0],
            options: AppConfig::default(),
            panic_message: None,
            panic_location: None,
            retail_parity: None,
        }
    }
}

impl BugReportTelemetry {
    /// Populates stage, player, camera, fog, audio, and timing fields from an existing
    /// [`PlaytestOverlaySnapshot`] (`SH2-201`).
    #[must_use]
    pub fn from_playtest_snapshot(snap: &PlaytestOverlaySnapshot) -> Self {
        Self {
            stage_id: snap.stage_id,
            stage_name: snap.stage_name.clone(),
            room_id: snap.room_id.clone(),
            loaded_tiles: snap.loaded_outdoor_tiles.clone(),
            player_pos_mm: snap.player_pos_mm,
            player_yaw_deg: snap.player_yaw_deg,
            floor_material: format!("{:?}", snap.floor_material),
            player_hp: snap.player_hp,
            player_max_hp: snap.player_max_hp,
            player_life_state: snap.player_life_state.label().to_string(),
            camera_mode: snap.camera_mode.label(),
            camera_eye_mm: snap.camera_eye_mm,
            camera_cam_slot: snap.cam_slot_index,
            fcl_env_zone: snap.fcl_env_zone,
            fog_near_mm: snap.fog_near_mm,
            fog_far_mm: snap.fog_far_mm,
            bgm_page: snap.bgm_page,
            bgm_track: snap.bgm_track.clone(),
            playing_se_ids: snap.playing_ambient_se_ids.clone(),
            fps: snap.fps(),
            frame_time_ms: snap.frame_time_ms,
            present_mode: snap.present_mode.clone(),
            ..Self::default()
        }
    }

    /// Formats a compact 1-line location summary for UI headers and markdown logs.
    #[must_use]
    pub fn compact_location_summary(&self) -> String {
        let stage_part = match self.stage_id {
            Some(id) => format!("STG {id} {} ({})", self.stage_name, self.room_id),
            None if !self.room_id.is_empty() => format!("{} ({})", self.stage_name, self.room_id),
            None => self.active_test_room.clone(),
        };
        format!(
            "{stage_part} | XYZ({:.0}, {:.0}, {:.0}) Yaw {:.0}deg | Cam {} ({})",
            self.player_pos_mm[0],
            self.player_pos_mm[1],
            self.player_pos_mm[2],
            self.player_yaw_deg,
            self.camera_mode,
            self.camera_cam_slot
                .map_or_else(|| "-".to_string(), |s| format!("#{s}"))
        )
    }
}

/// Broken-down UTC calendar timestamp derived purely from `std::time::SystemTime`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UtcTimestamp {
    /// Full Gregorian year (e.g., `2026`).
    pub year: i32,
    /// Month (`1..=12`).
    pub month: u32,
    /// Day of month (`1..=31`).
    pub day: u32,
    /// Hour (`0..=23`).
    pub hour: u32,
    /// Minute (`0..=59`).
    pub minute: u32,
    /// Second (`0..=59`).
    pub second: u32,
}

impl UtcTimestamp {
    /// Captures the current wall-clock UTC timestamp.
    #[must_use]
    pub fn now() -> Self {
        let secs = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        Self::from_unix_secs(secs)
    }

    /// Converts seconds since Unix epoch (`1970-01-01T00:00:00Z`) to UTC calendar components
    /// using Howard Hinnant's civil-from-days algorithm.
    #[must_use]
    pub fn from_unix_secs(unix_secs: u64) -> Self {
        let days = (unix_secs / 86_400) as i64;
        let secs_of_day = (unix_secs % 86_400) as u32;
        let hour = secs_of_day / 3600;
        let minute = (secs_of_day % 3600) / 60;
        let second = secs_of_day % 60;

        // Civil date from days since 1970-01-01 (Howard Hinnant algorithm).
        let z = days + 719_468;
        let era = z.div_euclid(146_097);
        let doe = z.rem_euclid(146_097) as u64; // [0, 146096]
        let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365; // [0, 399]
        let y = (yoe as i64) + era * 400;
        let doy = doe - (365 * yoe + yoe / 4 - yoe / 100); // [0, 365]
        let mp = (5 * doy + 2) / 153; // [0, 11]
        let d = doy - (153 * mp + 2) / 5 + 1; // [1, 31]
        let m = if mp < 10 { mp + 3 } else { mp - 9 }; // [1, 12]
        let year = (y + i64::from(m <= 2)) as i32;

        Self {
            year,
            month: m as u32,
            day: d as u32,
            hour,
            minute,
            second,
        }
    }

    /// Formats as `YYYY-MM-DD` for daily report directories.
    #[must_use]
    pub fn date_folder(self) -> String {
        format!("{:04}-{:02}-{:02}", self.year, self.month, self.day)
    }

    /// Formats as `YYYYMMDD_HHMMSS` for compact bundle IDs.
    #[must_use]
    pub fn compact(self) -> String {
        format!(
            "{:04}{:02}{:02}_{:02}{:02}{:02}",
            self.year, self.month, self.day, self.hour, self.minute, self.second
        )
    }

    /// Formats as ISO-8601 UTC (`YYYY-MM-DDTHH:MM:SSZ`).
    #[must_use]
    pub fn iso8601(self) -> String {
        format!(
            "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}Z",
            self.year, self.month, self.day, self.hour, self.minute, self.second
        )
    }
}

static LAST_CRASH_TELEMETRY: OnceLock<Mutex<Option<BugReportTelemetry>>> = OnceLock::new();

fn crash_telemetry_slot() -> &'static Mutex<Option<BugReportTelemetry>> {
    LAST_CRASH_TELEMETRY.get_or_init(|| Mutex::new(None))
}

/// Updates the process-wide cached telemetry snapshot read by the unhandled panic crash hook.
pub fn update_cached_crash_telemetry(telemetry: BugReportTelemetry) {
    let mut guard = match crash_telemetry_slot().lock() {
        Ok(g) => g,
        Err(poisoned) => poisoned.into_inner(),
    };
    *guard = Some(telemetry);
}

/// Returns a clone of the most recently cached runtime telemetry snapshot, if available.
#[must_use]
pub fn cached_crash_telemetry() -> Option<BugReportTelemetry> {
    let guard = match crash_telemetry_slot().lock() {
        Ok(g) => g,
        Err(poisoned) => poisoned.into_inner(),
    };
    guard.clone()
}

/// Non-blocking variant of [`cached_crash_telemetry`] for use inside `std::panic::set_hook`.
///
/// Uses `try_lock()` so panicking while the same thread already holds the cache mutex returns
/// `None` instead of self-deadlocking.
#[must_use]
pub fn try_cached_crash_telemetry() -> Option<BugReportTelemetry> {
    match crash_telemetry_slot().try_lock() {
        Ok(guard) => guard.clone(),
        Err(std::sync::TryLockError::Poisoned(poisoned)) => poisoned.into_inner().clone(),
        Err(std::sync::TryLockError::WouldBlock) => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn utc_timestamp_matches_known_epochs_and_leap_day() {
        let epoch = UtcTimestamp::from_unix_secs(0);
        assert_eq!(epoch.iso8601(), "1970-01-01T00:00:00Z");
        assert_eq!(epoch.date_folder(), "1970-01-01");
        assert_eq!(epoch.compact(), "19700101_000000");

        let sample = UtcTimestamp::from_unix_secs(1_700_000_000);
        assert_eq!(sample.iso8601(), "2023-11-14T22:13:20Z");

        let leap_day = UtcTimestamp::from_unix_secs(1_709_164_800);
        assert_eq!(leap_day.iso8601(), "2024-02-29T00:00:00Z");
        assert_eq!(leap_day.date_folder(), "2024-02-29");
    }

    #[test]
    fn category_cycle_wraps_cleanly() {
        let mut cat = BugReportCategory::Rendering;
        for _ in 0..BugReportCategory::PLAYTEST_CYCLE.len() {
            cat = cat.next();
        }
        assert_eq!(cat, BugReportCategory::Rendering);
        assert_eq!(
            BugReportCategory::Rendering.prev(),
            BugReportCategory::Other
        );
    }

    #[test]
    fn telemetry_gpu_driver_fields_roundtrip_and_default_when_missing() {
        let telemetry = BugReportTelemetry {
            gpu_adapter: "Adreno (TM) 740".to_string(),
            gpu_driver: "turnip".to_string(),
            gpu_driver_info: "Mesa 25.0.0".to_string(),
            ..BugReportTelemetry::default()
        };
        let json = serde_json::to_string(&telemetry).expect("serialize telemetry");
        let parsed: BugReportTelemetry =
            serde_json::from_str(&json).expect("deserialize telemetry");
        assert_eq!(parsed.gpu_driver, "turnip");
        assert_eq!(parsed.gpu_driver_info, "Mesa 25.0.0");

        // Older telemetry.json without `gpu_driver` / `gpu_driver_info` deserializes cleanly.
        let mut val: serde_json::Value = serde_json::from_str(&json).expect("json value");
        let obj = val.as_object_mut().expect("json object");
        obj.remove("gpu_driver");
        obj.remove("gpu_driver_info");
        let legacy: BugReportTelemetry =
            serde_json::from_value(val).expect("legacy telemetry deserialization");
        assert!(legacy.gpu_driver.is_empty());
        assert!(legacy.gpu_driver_info.is_empty());
    }
}
