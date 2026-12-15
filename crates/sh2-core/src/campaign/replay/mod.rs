//! Deterministic Input-Trace, Waypoint, and Per-Tick State-Dump Replay Harness (`SH2-327`).
//!
//! Enables automated headless regression testing across any Silent Hill 2 chapter (`Stages 1..=58`)
//! without GPU, windowing, or audio devices (`AGENTS.md` §1):
//! - **`.replay` Input-Trace Format** ([`ReplayRecording`], [`ReplayInputFrame`]): serializable
//!   60 Hz virtual-time input routes (compatible with both Tank 3D `PlayerUpdateStatusLower3D`
//!   `0x0011a430` and Analog 2D `PlayerUpdateStatusLower2D` `0x00113470` / `0x00547fa0`).
//! - **Canonical Per-Tick State Dumps** ([`state_dump::ReplayStateDump`],
//!   [`state_dump::TickStateSnapshot`]): records player pos/yaw/HP/floor-material, active
//!   room/stage, `.cam` slot/eye/target, enemy states/HP, set `EventFlags`, and inventory on every
//!   60 Hz tick, compressed deterministically with gzip `mtime = 0`.
//! - **Per-Tick State Diff & Double-Run Determinism** ([`diff::compare_dumps`],
//!   [`diff::verify_double_run_determinism`]): pinpoints the exact first diverging tick and field
//!   and proves two independent runs produce byte-identical compressed dumps.
//! - **Curated Campaign & Combat Routes** ([`routes`]): built-in `.replay` routes covering
//!   Observation Deck Restroom (`er01`), Observation Deck (`ob01`), Forest Trail (`ca*`), Wood Side
//!   Apartments (`ap*`), and Brookhaven Hospital (`hp*`) combat.

pub mod diff;
pub mod routes;
pub mod runner;
pub mod state_dump;

#[cfg(test)]
mod tests;

use std::path::Path;

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::ai::creatures::EnemySpecies;
use crate::combat::WeaponGrip;
use crate::config::{ActionDifficulty, RiddleDifficulty};
use crate::input::ControlScheme;

pub use diff::{
    compare_dumps, verify_double_run_determinism, DeterminismCheckReport, ReplayCompareReport,
    StateDivergence,
};
pub use routes::{built_in_replay_routes, find_built_in_route, BuiltInRouteSpec};
pub use runner::{CampaignReplayRunner, ReplayDumpExecution, ReplayRunConfig, REPLAY_FIXED_DT_SEC};
pub use state_dump::{
    decode_dump_gzip, encode_dump_gzip, fnv1a_64_hex, read_dump_file, write_dump_file,
    EnemyTickSnapshot, ReplayStateDump, TickStateSnapshot, STATE_DUMP_SCHEMA_VERSION,
};

/// Current `.replay` file format version (`SH2-327`).
pub const REPLAY_FORMAT_VERSION: u32 = 1;

/// Default deterministic `Sh2Rng` (`sh2pc.exe` `0x00448810`) seed for `.replay` runs (`SH2-327`).
pub const DEFAULT_REPLAY_SEED: u32 = 0x2001_0924;

/// Typed errors emitted while loading, running, compressing, or comparing `.replay` artifacts.
#[derive(Debug, Error)]
pub enum ReplayError {
    /// Underlying filesystem I/O failure.
    #[error("replay I/O error at '{path}': {source}")]
    Io {
        /// File path involved in the operation.
        path: String,
        /// Original OS error.
        #[source]
        source: std::io::Error,
    },
    /// JSON serialization or deserialization error.
    #[error("replay JSON error: {0}")]
    Json(#[from] serde_json::Error),
    /// Gzip compression or decompression error.
    #[error("replay gzip codec error: {0}")]
    Gzip(std::io::Error),
    /// Invalid stage ID or malformed `.replay` metadata.
    #[error("invalid replay specification: {0}")]
    InvalidSpec(String),
    /// Campaign connect/room-loading failed to reach gameplay within its frame budget.
    #[error("campaign connect failed during replay '{route}': {detail}")]
    ConnectFailed {
        /// Route name.
        route: String,
        /// Underlying failure message.
        detail: String,
    },
}

/// Optional deterministic enemy encounter spawned at tick 0 for combat `.replay` routes (`SH2-327`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ReplayCombatSetup {
    /// Weapon equipped by the player (`WeaponGrip` serialized by variant name).
    pub weapon: ReplayWeaponKind,
    /// Enemies spawned into `AiSubsystem` once `ActiveGameplay` is reached.
    pub enemies: Vec<ReplayEnemySpawn>,
}

/// Serializable weapon selector for [`ReplayCombatSetup`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum ReplayWeaponKind {
    /// Unarmed (`WeaponGrip::None`).
    None,
    /// Wooden Plank (`WeaponGrip::WoodenPlank`).
    WoodenPlank,
    /// Steel Pipe (`WeaponGrip::SteelPipe`).
    SteelPipe,
    /// Handgun (`WeaponGrip::Handgun`).
    #[default]
    Handgun,
    /// Shotgun (`WeaponGrip::Shotgun`).
    Shotgun,
    /// Hunting Rifle (`WeaponGrip::HuntingRifle`).
    HuntingRifle,
}

impl From<ReplayWeaponKind> for WeaponGrip {
    fn from(kind: ReplayWeaponKind) -> Self {
        match kind {
            ReplayWeaponKind::None => Self::None,
            ReplayWeaponKind::WoodenPlank => Self::WoodenPlank,
            ReplayWeaponKind::SteelPipe => Self::SteelPipe,
            ReplayWeaponKind::Handgun => Self::Handgun,
            ReplayWeaponKind::Shotgun => Self::Shotgun,
            ReplayWeaponKind::HuntingRifle => Self::HuntingRifle,
        }
    }
}

/// Serializable enemy species selector for [`ReplayCombatSetup`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ReplayEnemySpecies {
    /// Lying Figure (`scu`, `0x200`).
    LyingFigure,
    /// Mannequin (`mkn`, `0x201`).
    Mannequin,
    /// Creeper (`tyu`, `0x202`).
    Creeper,
    /// Bubble Head Nurse (`nse`, `0x207`).
    Nurse,
    /// Pyramid Head (`red`, `0x208`).
    PyramidHead,
}

impl From<ReplayEnemySpecies> for EnemySpecies {
    fn from(species: ReplayEnemySpecies) -> Self {
        match species {
            ReplayEnemySpecies::LyingFigure => Self::LyingFigure,
            ReplayEnemySpecies::Mannequin => Self::Mannequin,
            ReplayEnemySpecies::Creeper => Self::Creeper,
            ReplayEnemySpecies::Nurse => Self::Nurse,
            ReplayEnemySpecies::PyramidHead => Self::PyramidHead,
        }
    }
}

/// Single deterministic enemy placement inside [`ReplayCombatSetup`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ReplayEnemySpawn {
    /// Species to spawn.
    pub species: ReplayEnemySpecies,
    /// World offset relative to player start position in PS2 mm `[dx, dy, dz]`.
    pub offset_mm: [f32; 3],
    /// Initial facing yaw in radians.
    pub yaw_rad: f32,
}

/// Serializable control scheme wrapper for `.replay` files.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum ReplayControlScheme {
    /// Classic 3D Tank controls (`PlayerUpdateStatusLower3D` `0x0011a430`).
    #[default]
    Tank,
    /// Camera-relative 2D analog controls (`PlayerUpdateStatusLower2D` `0x00113470`).
    AnalogDirectional,
}

impl From<ReplayControlScheme> for ControlScheme {
    fn from(scheme: ReplayControlScheme) -> Self {
        match scheme {
            ReplayControlScheme::Tank => Self::Tank,
            ReplayControlScheme::AnalogDirectional => Self::AnalogDirectional,
        }
    }
}

/// Single deterministic 60 Hz input sample stored in a [`ReplayRecording`].
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct ReplayInputFrame {
    /// Forward/backward movement axis (`-1.0..=1.0`, forwarded to `set_host_keyboard_state` `move_y`).
    pub forward: f32,
    /// Left/right turn/strafe axis (`-1.0..=1.0`, forwarded to `set_host_keyboard_state` `move_x`).
    pub turn: f32,
    /// Run modifier held.
    pub run: bool,
    /// Action / interact button pressed this tick.
    pub action_pressed: bool,
    /// Skip cutscene / FMV button pressed this tick.
    pub skip_cutscene: bool,
    /// Optional inventory item ID used from menu this tick.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub used_item_id: Option<u8>,
    /// Ready weapon / aim button held (`R2` / `R1`, `PlayerCheckKeyInputPrsReady`).
    #[serde(default, skip_serializing_if = "is_false")]
    pub aim_held: bool,
    /// Attack rising-edge trigger (`PlayerCheckKeyInputTrgAttack` `0x001068d0`).
    #[serde(default, skip_serializing_if = "is_false")]
    pub attack_triggered: bool,
    /// Pocket flashlight toggle rising-edge pulse (`LightSpotOnOffSet` `0x001aadd0`).
    #[serde(default, skip_serializing_if = "is_false")]
    pub flashlight_toggle: bool,
    /// Dismiss any active `.mes` message box this tick.
    #[serde(default, skip_serializing_if = "is_false")]
    pub dismiss_message: bool,
    /// Complete any active `.dds` DramaDemo or `.bik` FMV cleanly this tick.
    #[serde(default, skip_serializing_if = "is_false")]
    pub finish_demo_or_fmv: bool,
}

fn is_false(v: &bool) -> bool {
    !*v
}

const fn default_format_version() -> u32 {
    REPLAY_FORMAT_VERSION
}

const fn default_replay_seed() -> u32 {
    DEFAULT_REPLAY_SEED
}

/// Serializable `.replay` input-trace recording for deterministic campaign regression replay.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReplayRecording {
    /// `.replay` schema version (`REPLAY_FORMAT_VERSION`).
    #[serde(default = "default_format_version")]
    pub format_version: u32,
    /// Human-readable route name (e.g., `"er01_to_ob01_restroom_deck"`).
    pub name: String,
    /// Deterministic `Sh2Rng` (`sh2pc.exe` `0x00448810`) seed.
    #[serde(default = "default_replay_seed")]
    pub seed: u32,
    /// Initial retail stage ID (`1..=58`).
    pub start_stage_id: u16,
    /// Optional initial room override (e.g. `"ap30"`).
    pub start_room_override: Option<String>,
    /// Initial world position in PS2 millimeters (`None` uses `resolve_canonical_stage_entry_pose`).
    pub start_pos_mm: Option<[f32; 3]>,
    /// Initial yaw in radians (`None` uses `resolve_canonical_stage_entry_pose`).
    pub start_yaw_rad: Option<f32>,
    /// Movement control scheme (`Tank` or `AnalogDirectional`).
    #[serde(default)]
    pub control_scheme: ReplayControlScheme,
    /// Action difficulty preset (`ActionDifficulty::Normal` default).
    #[serde(default)]
    pub action_difficulty: ActionDifficulty,
    /// Riddle difficulty preset (`RiddleDifficulty::Normal` default).
    #[serde(default)]
    pub riddle_difficulty: RiddleDifficulty,
    /// Verified `EventFlags` indices set before tick 0.
    #[serde(default)]
    pub initial_flags: Vec<usize>,
    /// Verified `(item_id, quantity)` pairs granted before tick 0.
    #[serde(default)]
    pub initial_items: Vec<(u8, u16)>,
    /// Optional deterministic combat encounter spawned once gameplay starts.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub combat_setup: Option<ReplayCombatSetup>,
    /// Per-tick input frames executed at fixed 60 Hz (`1/60` s).
    pub frames: Vec<ReplayInputFrame>,
}

impl ReplayRecording {
    /// Loads a `.replay` JSON file from disk.
    pub fn load_from_file(path: &Path) -> Result<Self, ReplayError> {
        let raw = std::fs::read_to_string(path).map_err(|source| ReplayError::Io {
            path: path.display().to_string(),
            source,
        })?;
        let rec: Self = serde_json::from_str(&raw)?;
        if rec.format_version == 0 || rec.format_version > REPLAY_FORMAT_VERSION {
            return Err(ReplayError::InvalidSpec(format!(
                "unsupported replay format_version {} (supported: 1..={REPLAY_FORMAT_VERSION})",
                rec.format_version
            )));
        }
        if !(1..=58).contains(&rec.start_stage_id) {
            return Err(ReplayError::InvalidSpec(format!(
                "start_stage_id {} out of retail range 1..=58",
                rec.start_stage_id
            )));
        }
        Ok(rec)
    }

    /// Writes this recording as pretty-printed `.replay` JSON to disk.
    pub fn save_to_file(&self, path: &Path) -> Result<(), ReplayError> {
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent).map_err(|source| ReplayError::Io {
                    path: parent.display().to_string(),
                    source,
                })?;
            }
        }
        let json = serde_json::to_string_pretty(self)?;
        std::fs::write(path, json).map_err(|source| ReplayError::Io {
            path: path.display().to_string(),
            source,
        })
    }
}

/// Summary returned after executing a [`ReplayRecording`].
#[derive(Debug, Clone, PartialEq)]
pub struct ReplayOutcome {
    /// Number of 60 Hz ticks executed.
    pub ticks_executed: usize,
    /// Final retail stage ID.
    pub final_stage_id: u16,
    /// Final canonical room identifier.
    pub final_room_id: String,
    /// Final player world position (mm).
    pub final_pos_mm: [f32; 3],
    /// Final player yaw (radians).
    pub final_yaw_rad: f32,
    /// Number of room-load manifests emitted during replay.
    pub rooms_loaded: usize,
    /// Whether all player and camera transforms stayed strictly finite on every tick.
    pub all_transforms_finite: bool,
}

/// Single scripted waypoint step for [`CampaignReplayRunner::run_waypoint_script`].
#[derive(Debug, Clone, PartialEq)]
pub struct WaypointGoal {
    /// Descriptive label for failure diagnostics.
    pub label: String,
    /// Target world coordinates in PS2 mm.
    pub target_pos_mm: [f32; 3],
    /// Horizontal arrival tolerance in PS2 mm.
    pub tolerance_mm: f32,
    /// Press Action once upon reaching the waypoint.
    pub press_action_on_arrival: bool,
    /// Maximum 60 Hz ticks allowed to reach this waypoint.
    pub max_ticks: u32,
    /// Optional expected stage ID after completing this waypoint.
    pub expected_stage_after: Option<u16>,
}

/// Outcome of executing a sequence of [`WaypointGoal`] steps.
#[derive(Debug, Clone, PartialEq)]
pub struct WaypointOutcome {
    /// Number of waypoints successfully reached.
    pub waypoints_reached: usize,
    /// Total waypoints in the script.
    pub total_waypoints: usize,
    /// Total 60 Hz ticks executed.
    pub total_ticks: usize,
    /// Final stage ID.
    pub final_stage_id: u16,
    /// Final player position (mm).
    pub final_pos_mm: [f32; 3],
    /// First failure reason, if any.
    pub failure_reason: Option<String>,
}

/// Stateful recorder that captures live 60 Hz gameplay input into a [`ReplayRecording`].
#[derive(Debug, Clone)]
pub struct CampaignReplayRecorder {
    recording: ReplayRecording,
    active: bool,
}

impl CampaignReplayRecorder {
    /// Starts a new recording anchored at the given stage/pose.
    #[must_use]
    pub fn start(
        name: impl Into<String>,
        start_stage_id: u16,
        start_pos_mm: [f32; 3],
        start_yaw_rad: f32,
    ) -> Self {
        Self {
            recording: ReplayRecording {
                format_version: REPLAY_FORMAT_VERSION,
                name: name.into(),
                seed: DEFAULT_REPLAY_SEED,
                start_stage_id,
                start_room_override: None,
                start_pos_mm: Some(start_pos_mm),
                start_yaw_rad: Some(start_yaw_rad),
                control_scheme: ReplayControlScheme::Tank,
                action_difficulty: ActionDifficulty::Normal,
                riddle_difficulty: RiddleDifficulty::Normal,
                initial_flags: Vec::new(),
                initial_items: Vec::new(),
                combat_setup: None,
                frames: Vec::new(),
            },
            active: true,
        }
    }

    /// Appends one 60 Hz input sample while recording is active.
    pub fn push_frame(&mut self, frame: ReplayInputFrame) {
        if self.active {
            self.recording.frames.push(frame);
        }
    }

    /// Stops recording and returns the completed [`ReplayRecording`].
    #[must_use]
    pub fn finish(mut self) -> ReplayRecording {
        self.active = false;
        self.recording
    }
}
