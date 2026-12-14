//! Autonomous `.cld`-walking campaign soak bot and combat/collision softlock fuzzer (`SH2-292`).
//!
//! Upgrades the headless [`super::golden_path::GoldenPathRunner`] with physically steered
//! navigation using authentic PS2/PC pathfinding, locomotion, collision, camera, and combat
//! subsystems — zero GPU, audio, or windowing dependencies (`AGENTS.md` §1):
//! - [`navigator::CldWalkingBot`]: Drives [`crate::ai::pathfinding::EnemyPathState`] (`enSetPath`
//!   `SLUS_202.28` `0x00144ae0` / `sh2pc.exe` `0x004aadf0`) against `AiWallSource::World` and
//!   translates desired heading into real [`crate::input::GamepadInputState`] inputs for both
//!   Tank 3D (`PlayerUpdateStatusLower3D` `0x0011a430`) and Analog 2D (`PlayerUpdateStatusLower2D`
//!   `0x00113470` / `0x00547fa0`) control schemes.
//! - [`invariants::SoakInvariantTracker`]: Enforces spatial, collision, floor-support
//!   (`clCheckHitEyesOnlyFloor` `0x00138f10`), camera eye-ray (`clCheckHitEyes` `0x00138ea0` /
//!   `clCheckHitEyeVectorWall` `0x00139b90`), and transition-lock (`connectMain` `0x0020bf80`)
//!   invariants on every 60 Hz tick.
//! - [`combat_soak::CombatSoakHarness`]: Deterministic seeded combat encounters exercising all
//!   12 enemy species with James, companion Maria (`MariaCheckDamage` `0x002270d0` / `0x0052d630`,
//!   `mar_muteki_set` `0x002249c0`), and playable *Born from a Wish* Maria (`shBattleExecAttackQueue`
//!   `0x00123760` / `0x00544f90`, `PlayerCheckHuggingButton` `0x0021c360`).

pub mod combat_soak;
pub mod invariants;
pub mod navigator;

#[cfg(test)]
mod tests;

use std::collections::BTreeSet;

use thiserror::Error;

use crate::ai::pathfinding::PathEnemyType;
use crate::input::ControlScheme;

pub use combat_soak::{
    CombatSoakConfig, CombatSoakHarness, CombatSoakReport, CombatSoakSpeciesResult,
    ALL_SOAK_ENEMY_SPECIES,
};
pub use invariants::SoakInvariantTracker;
pub use navigator::CldWalkingBot;

/// Single target waypoint for [`CldWalkingBot::walk_to`] (`SH2-292`).
#[derive(Debug, Clone, PartialEq)]
pub struct SoakWaypoint {
    /// Human-readable label for diagnostics (e.g., `"Room 205 Flashlight"`).
    pub label: String,
    /// Target world coordinates in PS2 mm.
    pub target_mm: [f32; 3],
    /// Horizontal XZ arrival radius in PS2 mm.
    pub arrival_radius_mm: f32,
    /// Optional facing yaw (radians) to align toward upon arrival before interacting.
    pub approach_yaw_rad: Option<f32>,
    /// Whether to press Interact/Action once upon arrival.
    pub press_action_on_arrival: bool,
    /// Optional inventory item ID to use upon arrival.
    pub use_item_on_arrival: Option<u8>,
    /// Maximum 60 Hz ticks allowed to reach this waypoint.
    pub max_ticks: usize,
    /// Optional expected retail stage ID after arrival/interaction.
    pub expected_stage_after: Option<u16>,
}

impl SoakWaypoint {
    /// Constructs a walking waypoint with sensible defaults (`press_action = false`, no item use).
    #[must_use]
    pub fn walk(
        label: impl Into<String>,
        target_mm: [f32; 3],
        arrival_radius_mm: f32,
        max_ticks: usize,
    ) -> Self {
        Self {
            label: label.into(),
            target_mm,
            arrival_radius_mm,
            approach_yaw_rad: None,
            press_action_on_arrival: false,
            use_item_on_arrival: None,
            max_ticks,
            expected_stage_after: None,
        }
    }

    /// Enables Interact/Action on arrival with an optional facing yaw (radians).
    #[must_use]
    pub fn with_interact(mut self, approach_yaw_rad: Option<f32>) -> Self {
        self.approach_yaw_rad = approach_yaw_rad;
        self.press_action_on_arrival = true;
        self
    }

    /// Sets an expected stage ID after completing this waypoint.
    #[must_use]
    pub fn expecting_stage(mut self, stage_id: u16) -> Self {
        self.expected_stage_after = Some(stage_id);
        self
    }
}

/// Result of navigating a single [`SoakWaypoint`] (`SH2-292`).
#[derive(Debug, Clone, PartialEq)]
pub struct SoakWaypointOutcome {
    /// `true` if the bot arrived within `arrival_radius_mm` (and matched any expected stage).
    pub arrived: bool,
    /// Number of 60 Hz ticks spent on this waypoint.
    pub ticks_spent: usize,
    /// Final horizontal XZ distance to the target in PS2 mm.
    pub final_dist_mm: f32,
    /// Active retail stage ID when the waypoint concluded.
    pub stage_after: u16,
    /// Active room identifier when the waypoint concluded.
    pub room_after: String,
}

/// Default deterministic `Sh2Rng` (`sh2pc.exe` `0x00448810`) seed for soak runs (`SH2-292`).
pub const DEFAULT_SOAK_SEED: u32 = 0x5348_2292;

/// Default rolling stuck-detection window in 60 Hz ticks (2.0 seconds = 120 ticks, `SH2-292`).
pub const DEFAULT_STUCK_WINDOW_TICKS: usize = 120;

/// Minimum horizontal XZ displacement in PS2 mm expected over [`DEFAULT_STUCK_WINDOW_TICKS`]
/// while actively walking (`SH2-292`: James base walk is ~1300 mm/s, so < 50 mm in 1.5 s is stuck).
pub const DEFAULT_STUCK_MIN_DISPLACEMENT_MM: f32 = 50.0;

/// Default maximum consecutive ticks allowed in `RoomLoading`, `DoorTransition`, or an active
/// `StageProgramRunner` lock before reporting [`SoakViolation::TransitionLockTimeout`] (`SH2-292`).
pub const DEFAULT_MAX_TRANSITION_TICKS: usize = 300;

/// Default maximum world coordinate magnitude in PS2 mm (`1_000_000.0` mm = 1 km, safely above
/// all Silent Hill 2 outdoor town/lake blocks, `SH2-292`).
pub const DEFAULT_MAX_WORLD_COORD_MM: f32 = 1_000_000.0;

/// Default Tank 3D forward-walk yaw alignment threshold in radians (`~20°`, `SH2-292`).
pub const DEFAULT_APPROACH_ALIGN_RAD: f32 = 0.35;

/// Configuration for [`CldWalkingBot`] and [`SoakInvariantTracker`] (`SH2-292`).
#[derive(Debug, Clone, PartialEq)]
pub struct SoakBotConfig {
    /// Deterministic PRNG seed passed to [`crate::events::Sh2Rng`] (`0x00448810`).
    pub seed: u32,
    /// Active player locomotion scheme (`ControlScheme::Tank` or `ControlScheme::AnalogDirectional`).
    pub control_scheme: ControlScheme,
    /// Rolling window length (60 Hz ticks) used to detect stuck-in-geometry loops.
    pub stuck_window_ticks: usize,
    /// Minimum XZ displacement (PS2 mm) required across `stuck_window_ticks` while moving.
    pub stuck_min_displacement_mm: f32,
    /// Maximum consecutive 60 Hz ticks allowed inside a transition or event lock.
    pub max_transition_ticks: usize,
    /// Maximum consecutive 60 Hz ticks the camera-to-head `.cld` eye ray may be obstructed
    /// before emitting [`SoakViolation::CameraObstructed`].
    pub max_camera_obstructed_ticks: usize,
    /// Maximum allowed absolute coordinate (PS2 mm) along any axis before out-of-bounds triggers.
    pub max_world_coord_mm: f32,
    /// When `true`, verifies `CollisionWorld::sample_floor_surface` (`0x00138f10`) whenever the
    /// loaded `.cld` contains floor triangles.
    pub check_floor_support: bool,
    /// When `true`, verifies `CollisionWorld::check_hit_eyes` (`0x00138ea0`) from camera eye to
    /// player head whenever the loaded `.cld` contains walls.
    pub check_camera_obstruction: bool,
    /// When `true`, holds Run while far from the target waypoint.
    pub run_when_far: bool,
    /// Maximum yaw error (radians) in Tank 3D mode before advancing forward.
    pub approach_align_rad: f32,
    /// Number of consecutive low-progress ticks before injecting a seeded recovery perturbation.
    pub perturb_after_stuck_ticks: usize,
    /// [`PathEnemyType`] lock-duration profile passed to [`crate::ai::pathfinding::EnemyPathState::set_path`]
    /// (`PATH_LOCK_DURATION_TABLE` in `enSetPath` `SLUS_202.28` `0x00144ae0`).
    pub path_enemy_type: PathEnemyType,
}

impl Default for SoakBotConfig {
    fn default() -> Self {
        Self {
            seed: DEFAULT_SOAK_SEED,
            control_scheme: ControlScheme::Tank,
            stuck_window_ticks: DEFAULT_STUCK_WINDOW_TICKS,
            stuck_min_displacement_mm: DEFAULT_STUCK_MIN_DISPLACEMENT_MM,
            max_transition_ticks: DEFAULT_MAX_TRANSITION_TICKS,
            max_camera_obstructed_ticks: 30,
            max_world_coord_mm: DEFAULT_MAX_WORLD_COORD_MM,
            check_floor_support: true,
            check_camera_obstruction: true,
            run_when_far: true,
            approach_align_rad: DEFAULT_APPROACH_ALIGN_RAD,
            perturb_after_stuck_ticks: 30,
            path_enemy_type: PathEnemyType::Nurse,
        }
    }
}

/// Structured invariant violation recorded by [`SoakInvariantTracker`] or [`CldWalkingBot`] (`SH2-292`).
#[derive(Debug, Error, Clone, PartialEq)]
pub enum SoakViolation {
    /// Player or camera transform contained NaN or infinity.
    #[error("non-finite transform at tick {tick} (stage={stage_id}, room={room}): {detail}")]
    NonFiniteTransform {
        /// 60 Hz tick index where the violation occurred.
        tick: u64,
        /// Retail stage ID (`1..=58`).
        stage_id: u16,
        /// Active room identifier (e.g., `"ap30"`).
        room: String,
        /// Description of the non-finite field.
        detail: String,
    },
    /// Player position escaped the valid world bounds (PS2 mm).
    #[error("out-of-bounds position {position_mm:?} (> {limit_mm:.0} mm) at tick {tick} (stage={stage_id}, room={room})")]
    OutOfBoundsPosition {
        /// 60 Hz tick index.
        tick: u64,
        /// Retail stage ID.
        stage_id: u16,
        /// Active room identifier.
        room: String,
        /// Player world coordinates in PS2 mm.
        position_mm: [f32; 3],
        /// Configured coordinate bound in PS2 mm.
        limit_mm: f32,
    },
    /// Player failed to displace across the configured rolling window while commanding movement.
    #[error("stuck in geometry at {position_mm:?} (disp={displacement_mm:.1} mm over {window_ticks} ticks) at tick {tick} (stage={stage_id}, room={room})")]
    StuckInGeometry {
        /// 60 Hz tick index.
        tick: u64,
        /// Retail stage ID.
        stage_id: u16,
        /// Active room identifier.
        room: String,
        /// Player world coordinates in PS2 mm.
        position_mm: [f32; 3],
        /// Rolling window size in 60 Hz ticks.
        window_ticks: usize,
        /// Measured XZ displacement in PS2 mm across the window.
        displacement_mm: f32,
    },
    /// Target waypoint, pickup, or door could not be reached within its tick budget.
    #[error("unreachable target '{label}' at {target_mm:?} after {max_ticks} ticks (remaining={dist_mm:.1} mm, stage={stage_id}, room={room})")]
    UnreachableTarget {
        /// 60 Hz tick index.
        tick: u64,
        /// Retail stage ID.
        stage_id: u16,
        /// Active room identifier.
        room: String,
        /// Human-readable waypoint label.
        label: String,
        /// Target coordinates in PS2 mm.
        target_mm: [f32; 3],
        /// Remaining XZ distance in PS2 mm.
        dist_mm: f32,
        /// Tick budget exhausted.
        max_ticks: usize,
    },
    /// Orchestrator remained locked in a room/door transition or stage program past its budget.
    #[error("transition/event lock timeout in {phase} for {locked_ticks} ticks at tick {tick} (stage={stage_id}, room={room})")]
    TransitionLockTimeout {
        /// 60 Hz tick index.
        tick: u64,
        /// Retail stage ID.
        stage_id: u16,
        /// Active room identifier.
        room: String,
        /// Phase or program lock description.
        phase: String,
        /// Consecutive locked ticks observed.
        locked_ticks: usize,
    },
    /// Camera-to-player `.cld` eye ray (`clCheckHitEyes` `0x00138ea0`) remained obstructed.
    #[error("camera obstructed for {obstructed_ticks} ticks (eye={eye_mm:?}, target={target_mm:?}, hit={hit_point_mm:?}) at tick {tick} (stage={stage_id}, room={room})")]
    CameraObstructed {
        /// 60 Hz tick index.
        tick: u64,
        /// Retail stage ID.
        stage_id: u16,
        /// Active room identifier.
        room: String,
        /// Camera eye coordinates in PS2 mm.
        eye_mm: [f32; 3],
        /// Player head target coordinates in PS2 mm.
        target_mm: [f32; 3],
        /// Consecutive ticks with an obstructed sightline.
        obstructed_ticks: usize,
        /// World-space `.cld` obstruction point in PS2 mm.
        hit_point_mm: [f32; 3],
    },
    /// Player stepped off supported `.cld` floor geometry (`clCheckHitEyesOnlyFloor` `0x00138f10`).
    #[error("missing .cld floor support at {position_mm:?} at tick {tick} (stage={stage_id}, room={room})")]
    MissingFloorSupport {
        /// 60 Hz tick index.
        tick: u64,
        /// Retail stage ID.
        stage_id: u16,
        /// Active room identifier.
        room: String,
        /// Player world coordinates in PS2 mm.
        position_mm: [f32; 3],
    },
}

/// Summary report emitted after a [`CldWalkingBot`] campaign soak run (`SH2-292`).
#[derive(Debug, Clone)]
pub struct SoakReport {
    /// Deterministic seed used for this run (`Sh2Rng` `0x00448810`).
    pub seed: u32,
    /// Control scheme exercised (`Tank` or `AnalogDirectional`).
    pub control_scheme: ControlScheme,
    /// Total 60 Hz ticks executed by the bot.
    pub ticks_executed: u64,
    /// Number of waypoints successfully reached.
    pub waypoints_reached: usize,
    /// Total waypoints attempted.
    pub waypoints_attempted: usize,
    /// Cumulative horizontal XZ distance walked in PS2 mm.
    pub distance_walked_mm: f32,
    /// Total ticks during which the camera eye-ray hit an obstructing `.cld` wall.
    pub camera_obstruction_ticks: u64,
    /// Total ticks during which `.cld` floor support was absent beneath the player.
    pub missing_floor_ticks: u64,
    /// Distinct `(stage_id, room_id)` pairs visited during the soak run.
    pub visited_rooms: BTreeSet<(u16, String)>,
    /// All invariant violations recorded during the run (empty means clean).
    pub violations: Vec<SoakViolation>,
}

impl SoakReport {
    /// Returns `true` when zero invariant violations occurred and all waypoints were reached.
    #[must_use]
    pub fn is_clean(&self) -> bool {
        self.violations.is_empty() && self.waypoints_reached == self.waypoints_attempted
    }
}
