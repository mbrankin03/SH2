//! Headless Golden Trace Differ (`sh2-app --diff-trace`, `SH2-403`).
//!
//! Replays recorded retail `JSONL` traces (`sh2-retail-bridge record`) into `sh2-core` under
//! strict `VanillaParity` isolation and reports exact first-divergence frame diagnostics across
//! position, yaw, camera eye/target/FOV, room ID, enemy FSM/HP, active BGM/SE IDs, and `Effect2`.

pub mod compare;
pub mod parity_guard;
pub mod replay;
pub mod trace_io;

#[cfg(test)]
mod tests;

use std::fmt;

use serde::{Deserialize, Serialize};
use thiserror::Error;

pub use compare::{compare_frame, PortEnemyState, PortFrameState};
pub use parity_guard::{strict_vanilla_parity_config, validate_vanilla_parity_config};
pub use replay::{retail_input_to_gamepad_snapshot, run_headless_trace_diff};
pub use trace_io::{
    load_golden_trace_jsonl, parse_golden_trace_jsonl, GoldenTraceFile, GoldenTraceHeader,
    TraceEnvironmentInfo,
};

/// Typed errors returned by the headless Golden Trace Differ.
#[derive(Debug, Error)]
pub enum TraceDiffError {
    /// One or more `native-upgrade` or SH2:EE overrides were enabled on `AppConfig`.
    #[error("VanillaParity guardrail failed ({} override(s)): {}", .0.len(), .0.join("; "))]
    VanillaParityViolation(Vec<String>),
    /// Trace file contained no header or zero frames.
    #[error("Golden trace contains no frames to replay")]
    EmptyTrace,
    /// Malformed JSONL record at a specific 1-based line number.
    #[error("Malformed golden trace JSONL at line {line}: {message}")]
    InvalidJsonl {
        /// 1-based line number in the trace file.
        line: usize,
        /// Underlying parse or schema error message.
        message: String,
    },
    /// Trace schema version does not match `RETAIL_MIRROR_SCHEMA_VERSION`.
    #[error("Unsupported golden trace schema version {0}")]
    UnsupportedSchemaVersion(u32),
    /// Underlying filesystem I/O error.
    #[error("I/O error reading golden trace: {0}")]
    Io(#[from] std::io::Error),
}

/// Configurable per-subsystem tolerance thresholds for [`compare_frame`] and
/// [`run_headless_trace_diff`] (`docs/10_RETAIL_PARITY_BRIDGE_AND_DEBUG_SPEC.md` §4 Mode C).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TraceDiffTolerances {
    /// Maximum allowed player position Euclidean error in PS2 millimeters (default `1.0` mm).
    pub pos_mm: f32,
    /// Maximum allowed player facing yaw error in degrees (default `0.5` deg).
    pub yaw_deg: f32,
    /// Maximum allowed camera eye Euclidean error in PS2 millimeters (default `5.0` mm).
    pub camera_eye_mm: f32,
    /// Maximum allowed camera look-at target Euclidean error in PS2 millimeters (default `5.0` mm).
    pub camera_target_mm: f32,
    /// Maximum allowed camera projection focal distance `scr_z` error in pixels (default `1.0` px).
    pub camera_fov_scr_z: f32,
    /// Maximum allowed enemy HP error (default `0.1`).
    pub enemy_hp: f32,
    /// Assert exact `room_id` match when `true` (default `true`).
    pub check_room_id: bool,
    /// Assert camera eye, target, and FOV within tolerance when `true` (default `true`).
    pub check_camera: bool,
    /// Assert active enemy status/FSM and HP when `true` (default `true`).
    pub check_enemies: bool,
    /// Assert active BGM ID match when `true` (default `true`).
    pub check_audio_bgm: bool,
    /// Assert active 2D/3D SE ID set match when `true` (default `true`).
    pub check_audio_se: bool,
    /// Assert active `Effect2` VFX class ID set match when `true` (default `true`).
    pub check_effect2: bool,
    /// Stop collecting further divergences after this many records (`0` = unlimited, default `64`).
    pub max_divergences: usize,
}

impl Default for TraceDiffTolerances {
    fn default() -> Self {
        Self {
            pos_mm: 1.0,
            yaw_deg: 0.5,
            camera_eye_mm: 5.0,
            camera_target_mm: 5.0,
            camera_fov_scr_z: 1.0,
            enemy_hp: 0.1,
            check_room_id: true,
            check_camera: true,
            check_enemies: true,
            check_audio_bgm: true,
            check_audio_se: true,
            check_effect2: true,
            max_divergences: 64,
        }
    }
}

impl TraceDiffTolerances {
    /// Preset scoped to the subsystems directly driven by headless [`sh2_core::SimulationCore`]
    /// (player position, yaw, `vc_calc` camera eye/target/FOV, and stage/room ID), disabling
    /// checks for subsystems not instantiated in standalone `SimulationCore` replay (enemy AI,
    /// BGM/SE mixer, `Effect2` pool).
    #[must_use]
    pub fn simulation_core_headless() -> Self {
        Self {
            check_enemies: false,
            check_audio_bgm: false,
            check_audio_se: false,
            check_effect2: false,
            ..Self::default()
        }
    }
}

/// Engine subsystem that diverged between retail `sh2pc.exe` and headless `sh2-core`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum TraceSubsystem {
    /// Player world position (`pos_mm`).
    Position,
    /// Player facing yaw (`yaw_rad` / degrees).
    Yaw,
    /// Camera eye world position (`vcWork.cam_pos`).
    CameraEye,
    /// Camera look-at target (`vcWork.watch_pos`).
    CameraTarget,
    /// Camera projection focal distance `scr_z` (`CameraFOV`).
    CameraFov,
    /// Active room ID (`RoomID`).
    RoomId,
    /// Enemy actor count, archetype `kind`, or `status` bitfield.
    EnemyState,
    /// Enemy actor HP (`SubCharacter.battle.hp`).
    EnemyHp,
    /// Active BGM track ID (`BgmNow` `0x01F80BC0`).
    AudioBgm,
    /// Active 2D/3D sound effect IDs (`se_2d_manage_data` / `se_3d_channel_data`).
    AudioSe,
    /// Active `Effect2` (`hh_class_manager`) class IDs.
    Effect2,
}

/// Single-frame subsystem divergence record pinpointing expected retail vs actual port state.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FrameDivergence {
    /// Retail snapshot `frame_idx`.
    pub frame_idx: u64,
    /// Elapsed milliseconds in the trace.
    pub elapsed_ms: u64,
    /// Divergent subsystem.
    pub subsystem: TraceSubsystem,
    /// Expected retail value formatted for diagnostics.
    pub expected: String,
    /// Actual `sh2-core` value formatted for diagnostics.
    pub actual: String,
    /// Numeric delta (mm, deg, px, or HP), when applicable.
    pub delta: Option<f32>,
    /// Configured tolerance threshold, when applicable.
    pub tolerance: Option<f32>,
}

impl fmt::Display for FrameDivergence {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "frame #{} ({}ms) [{:?}]: expected {}, actual {}",
            self.frame_idx, self.elapsed_ms, self.subsystem, self.expected, self.actual
        )?;
        if let (Some(d), Some(t)) = (self.delta, self.tolerance) {
            write!(f, " (delta={d:.3} > tol={t:.3})")?;
        }
        Ok(())
    }
}

/// Aggregate summary returned by [`run_headless_trace_diff`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TraceDiffReport {
    /// Source trace identifier or path.
    pub trace_label: String,
    /// Retail binary version recorded in header.
    pub game_version: String,
    /// `true` if SH2:EE (`d3d8.dll`) was loaded during recording (warning for Vanilla diffs).
    pub sh2ee_loaded_in_trace: bool,
    /// Total frames replayed and compared.
    pub frames_replayed: usize,
    /// `true` when zero divergences occurred across all checked subsystems.
    pub passed: bool,
    /// Exact first divergence encountered, if any.
    pub first_divergence: Option<FrameDivergence>,
    /// Up to `max_divergences` recorded divergence entries.
    pub divergences: Vec<FrameDivergence>,
    /// Peak player position error observed across all frames (mm).
    pub max_pos_err_mm: f32,
    /// Peak player yaw error observed across all frames (degrees).
    pub max_yaw_err_deg: f32,
    /// Peak camera eye error observed across all frames (mm).
    pub max_cam_eye_err_mm: f32,
}

impl fmt::Display for TraceDiffReport {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let status = if self.passed { "PASS" } else { "DIVERGED" };
        writeln!(
            f,
            "SH2 Golden Trace Diff [{status}] ({}, {} frames, retail={}, sh2ee={})",
            self.trace_label, self.frames_replayed, self.game_version, self.sh2ee_loaded_in_trace
        )?;
        writeln!(
            f,
            "  Peak deltas: pos={:.3} mm, yaw={:.3} deg, cam_eye={:.3} mm",
            self.max_pos_err_mm, self.max_yaw_err_deg, self.max_cam_eye_err_mm
        )?;
        if let Some(ref first) = self.first_divergence {
            writeln!(f, "  First divergence: {first}")?;
        }
        Ok(())
    }
}
