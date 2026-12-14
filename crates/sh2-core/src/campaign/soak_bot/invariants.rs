//! Per-tick spatial, collision, camera, and transition-lock invariant verification (`SH2-292`).
//!
//! Ground truth touchpoints:
//! - Camera eye-ray obstruction: `clCheckHitEyes` (`SLUS_202.28` `0x00138ea0`) /
//!   `clCheckHitEyeVector` (`0x00139420`, skips `Thru` materials `9, 11, 12`) /
//!   `clCheckHitEyeVectorWall` (`0x00139b90`).
//! - Floor support sampling: `clCheckHitEyesOnlyFloor` (`SLUS_202.28` `0x00138f10`).
//! - Room transition lock: `connectMain` (`SLUS_202.28` `0x0020bf80`).

use std::collections::VecDeque;

use glam::Vec3;

use crate::campaign::{CampaignOrchestrator, CampaignPhase};
use crate::collision::{listener_head_position, EyeRayMode, PLAYER_HEIGHT_RAY_DOWN_NORMAL};
use crate::scenario::PlayableCharacter;
use crate::simulation::SimulationCore;

use super::{SoakBotConfig, SoakViolation};

/// Stateful per-tick invariant checker for autonomous `.cld`-walking soak runs (`SH2-292`).
#[derive(Debug, Clone)]
pub struct SoakInvariantTracker {
    config: SoakBotConfig,
    /// Rolling window of recent player world positions (PS2 mm) while actively moving.
    move_window: VecDeque<Vec3>,
    /// Consecutive 60 Hz ticks spent in a room/door transition or stage-program lock.
    transition_locked_ticks: usize,
    /// Consecutive 60 Hz ticks where the camera-to-player eye ray hit a `.cld` barrier.
    consecutive_cam_obstructed_ticks: usize,
    /// Total ticks with camera sightline obstruction.
    total_cam_obstructed_ticks: u64,
    /// Consecutive 60 Hz ticks with missing `.cld` floor support (deduplicates contiguous spans).
    consecutive_missing_floor_ticks: usize,
    /// Total ticks with missing `.cld` floor support.
    total_missing_floor_ticks: u64,
    /// Cumulative horizontal XZ distance walked (PS2 mm).
    distance_walked_mm: f32,
    /// Last observed `(stage_id, room_id)` for detecting room cuts and resetting rolling windows.
    last_stage_room: Option<(u16, String)>,
    /// Last observed player world position (PS2 mm).
    last_pos: Option<Vec3>,
    /// Recorded invariant violations.
    violations: Vec<SoakViolation>,
}

impl SoakInvariantTracker {
    /// Creates a new tracker configured with `config`.
    #[must_use]
    pub fn new(config: SoakBotConfig) -> Self {
        let cap = config.stuck_window_ticks.max(1);
        Self {
            config,
            move_window: VecDeque::with_capacity(cap),
            transition_locked_ticks: 0,
            consecutive_cam_obstructed_ticks: 0,
            total_cam_obstructed_ticks: 0,
            consecutive_missing_floor_ticks: 0,
            total_missing_floor_ticks: 0,
            distance_walked_mm: 0.0,
            last_stage_room: None,
            last_pos: None,
            violations: Vec::new(),
        }
    }

    /// Resets the rolling stuck-in-geometry window (e.g., when switching waypoints or after a cut).
    pub fn reset_movement_window(&mut self) {
        self.move_window.clear();
    }

    /// Returns all recorded [`SoakViolation`]s so far.
    #[must_use]
    pub fn violations(&self) -> &[SoakViolation] {
        &self.violations
    }

    /// Appends an external violation (such as [`SoakViolation::UnreachableTarget`]).
    pub fn push_violation(&mut self, violation: SoakViolation) {
        self.violations.push(violation);
    }

    /// Total horizontal XZ distance walked in PS2 mm.
    #[must_use]
    pub fn distance_walked_mm(&self) -> f32 {
        self.distance_walked_mm
    }

    /// Total ticks during which the camera eye ray was obstructed.
    #[must_use]
    pub fn total_camera_obstruction_ticks(&self) -> u64 {
        self.total_cam_obstructed_ticks
    }

    /// Total ticks during which `.cld` floor support was absent.
    #[must_use]
    pub fn total_missing_floor_ticks(&self) -> u64 {
        self.total_missing_floor_ticks
    }

    /// Evaluates all spatial, collision, camera, and transition-lock invariants on a single 60 Hz tick.
    pub fn observe_tick(
        &mut self,
        sim: &SimulationCore,
        orch: &CampaignOrchestrator,
        tick: u64,
        commanding_movement: bool,
    ) {
        let stage_id = sim.scenario.current_stage;
        let room = &sim.scenario.current_room;
        let pos = sim.scenario.player_position;
        let yaw = sim.scenario.player_yaw;
        let cam_eye = sim.camera.curr_snapshot.eye;
        let cam_target = sim.camera.curr_snapshot.target;

        // 1. Non-finite transform check (player pose + Ps2CameraController snapshot).
        if !pos.is_finite() || !yaw.is_finite() || !cam_eye.is_finite() || !cam_target.is_finite() {
            let detail = if !pos.is_finite() {
                format!("player_position={pos:?}")
            } else if !yaw.is_finite() {
                format!("player_yaw={yaw}")
            } else if !cam_eye.is_finite() {
                format!("camera.eye={cam_eye:?}")
            } else {
                format!("camera.target={cam_target:?}")
            };
            self.violations.push(SoakViolation::NonFiniteTransform {
                tick,
                stage_id,
                room: room.clone(),
                detail,
            });
            return;
        }

        // 2. World coordinate bounds check (PS2 mm).
        let max_abs = pos.x.abs().max(pos.y.abs()).max(pos.z.abs());
        if max_abs > self.config.max_world_coord_mm {
            self.violations.push(SoakViolation::OutOfBoundsPosition {
                tick,
                stage_id,
                room: room.clone(),
                position_mm: pos.to_array(),
                limit_mm: self.config.max_world_coord_mm,
            });
        }

        // Detect room/stage transition and reset rolling distance/stuck buffers across cuts.
        let stage_changed = self
            .last_stage_room
            .as_ref()
            .is_none_or(|(prev_s, prev_r)| *prev_s != stage_id || prev_r != room);
        if stage_changed {
            self.last_stage_room = Some((stage_id, room.clone()));
            self.move_window.clear();
            self.consecutive_cam_obstructed_ticks = 0;
            self.consecutive_missing_floor_ticks = 0;
            self.last_pos = Some(pos);
        } else if let Some(prev) = self.last_pos {
            let dx = pos.x - prev.x;
            let dz = pos.z - prev.z;
            self.distance_walked_mm += (dx * dx + dz * dz).sqrt();
            self.last_pos = Some(pos);
        }

        // 3. Transition & stage-program lock timeout check (`connectMain` `0x0020bf80`).
        let is_locked = matches!(
            orch.phase,
            CampaignPhase::RoomLoading { .. } | CampaignPhase::DoorTransition { .. }
        ) || sim.scenario.prog_runner.is_running();
        if is_locked {
            self.transition_locked_ticks += 1;
            if self.transition_locked_ticks == self.config.max_transition_ticks {
                let phase = if sim.scenario.prog_runner.is_running() {
                    "StageProgramRunner".to_string()
                } else {
                    format!("{:?}", orch.phase)
                };
                self.violations.push(SoakViolation::TransitionLockTimeout {
                    tick,
                    stage_id,
                    room: room.clone(),
                    phase,
                    locked_ticks: self.transition_locked_ticks,
                });
            }
        } else {
            self.transition_locked_ticks = 0;
        }

        // 4. Rolling-window stuck-in-geometry check while actively commanding locomotion.
        let can_move_freely = commanding_movement
            && matches!(orch.phase, CampaignPhase::ActiveGameplay)
            && !sim.demo_event_active
            && !sim.event_move.is_active();
        if can_move_freely && self.config.stuck_window_ticks > 0 {
            self.move_window.push_back(pos);
            if self.move_window.len() > self.config.stuck_window_ticks {
                self.move_window.pop_front();
            }
            if self.move_window.len() == self.config.stuck_window_ticks {
                if let (Some(&first), Some(&last)) =
                    (self.move_window.front(), self.move_window.back())
                {
                    let dx = last.x - first.x;
                    let dz = last.z - first.z;
                    let disp = (dx * dx + dz * dz).sqrt();
                    if disp < self.config.stuck_min_displacement_mm {
                        self.violations.push(SoakViolation::StuckInGeometry {
                            tick,
                            stage_id,
                            room: room.clone(),
                            position_mm: pos.to_array(),
                            window_ticks: self.config.stuck_window_ticks,
                            displacement_mm: disp,
                        });
                        // Reset window so subsequent frames only re-report if still stuck.
                        self.move_window.clear();
                    }
                }
            }
        } else if !commanding_movement {
            self.move_window.clear();
        }

        // 5. Camera eye-ray obstruction check (`clCheckHitEyes` `0x00138ea0` / `EyeRayMode::Thru`).
        if self.config.check_camera_obstruction
            && matches!(orch.phase, CampaignPhase::ActiveGameplay)
            && (!sim.collision.walls.is_empty()
                || !sim.collision.raw_walls.is_empty()
                || !sim.collision.dynamic_walls.is_empty())
        {
            let is_maria = sim.scenario.character == PlayableCharacter::Maria;
            let head_pos = listener_head_position(pos, is_maria);
            if let Some(hit) =
                sim.collision
                    .check_hit_eyes(cam_eye, head_pos, EyeRayMode::Thru, None, &[])
            {
                self.total_cam_obstructed_ticks += 1;
                self.consecutive_cam_obstructed_ticks += 1;
                if self.config.max_camera_obstructed_ticks > 0
                    && self.consecutive_cam_obstructed_ticks
                        == self.config.max_camera_obstructed_ticks
                {
                    self.violations.push(SoakViolation::CameraObstructed {
                        tick,
                        stage_id,
                        room: room.clone(),
                        eye_mm: cam_eye.to_array(),
                        target_mm: head_pos.to_array(),
                        obstructed_ticks: self.consecutive_cam_obstructed_ticks,
                        hit_point_mm: hit.point.to_array(),
                    });
                }
            } else {
                self.consecutive_cam_obstructed_ticks = 0;
            }
        }

        // 6. `.cld` floor support check (`clCheckHitEyesOnlyFloor` `0x00138f10`).
        if self.config.check_floor_support
            && matches!(orch.phase, CampaignPhase::ActiveGameplay)
            && sim.collision.all_floors().next().is_some()
        {
            let floor = sim.collision.sample_floor_surface(
                pos.x,
                pos.z,
                pos.y,
                sim.collision_config.max_step_up,
                PLAYER_HEIGHT_RAY_DOWN_NORMAL,
            );
            if floor.is_none() {
                self.total_missing_floor_ticks += 1;
                self.consecutive_missing_floor_ticks += 1;
                if self.consecutive_missing_floor_ticks == 1 {
                    self.violations.push(SoakViolation::MissingFloorSupport {
                        tick,
                        stage_id,
                        room: room.clone(),
                        position_mm: pos.to_array(),
                    });
                }
            } else {
                self.consecutive_missing_floor_ticks = 0;
            }
        }
    }
}
