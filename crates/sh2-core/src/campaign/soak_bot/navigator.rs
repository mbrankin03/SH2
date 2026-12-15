//! Autonomous `.cld`-guided walking bot driving [`GoldenPathRunner`] via real 60 Hz inputs (`SH2-292`).
//!
//! Ground truth touchpoints:
//! - Pathfinding: `enInitPath` (`SLUS_202.28` `0x00144aa0`), `enSetPath` (`SLUS_202.28` `0x00144ae0`
//!   / `sh2pc.exe` `0x004aadf0`), `enCheckPath` (`SLUS_202.28` `0x00145350`).
//! - Tank 3D locomotion: `PlayerUpdateStatusLower3D` (`SLUS_202.28` `0x0011a430`) and analog
//!   cross-deadzone filtering (`sh2pc.exe` `0x0052e110`).
//! - Analog 2D locomotion: `PlayerUpdateStatusLower2D` (`SLUS_202.28` `0x00113470` / `sh2pc.exe`
//!   `0x00547fa0`).
//! - Deterministic PRNG: `Sh2Rng` (`sh2pc.exe` `0x00448810` / `0x00448830`).

use glam::Vec3;

use crate::ai::pathfinding::{check_path_ray_with_source, EnemyPathState};
use crate::ai::sensory::{normalize_angle, AiWallSource};
use crate::campaign::golden_path::GoldenPathRunner;
use crate::campaign::{CampaignPhase, CampaignTickInput};
use crate::events::Sh2Rng;
use crate::input::{ControlScheme, GamepadInputState};
use crate::simulation::SimulationCore;

use super::invariants::SoakInvariantTracker;
use super::{SoakBotConfig, SoakReport, SoakViolation, SoakWaypoint, SoakWaypointOutcome};

/// Cross-deadzone floor in Tank 3D steering (`0x52e110` filters `|stick_x| <= 0.5` when
/// `|stick_y| == 1.0`; `0.55` safely clears the deadzone for curved forward walking, `SH2-292`).
const TANK_CURVE_MIN_STICK_X: f32 = 0.55;

/// Remaining Tank 3D stick-X range above [`TANK_CURVE_MIN_STICK_X`] (`1.0 - 0.55 = 0.45`, `SH2-292`).
const TANK_CURVE_SPAN_STICK_X: f32 = 0.45;

/// Small yaw deadband in radians below which Tank 3D walks straight without lateral trim (`SH2-292`).
const TANK_STRAIGHT_YAW_EPS_RAD: f32 = 0.05;

/// Number of 60 Hz ticks a seeded corner-recovery heading perturbation stays active (`SH2-292`).
const PERTURB_HOLD_TICKS: usize = 24;

/// Maximum ticks spent aligning facing yaw on arrival before pressing Interact (`SH2-292`).
const APPROACH_ALIGN_MAX_TICKS: usize = 45;

/// Minimal Analog 2D stick magnitude well above `STICK_2D_ACTIVE_EPSILON` (`1 / 127`, `sh2pc.exe` `0x0052e4c0`)
/// used for `approach_yaw_rad` facing alignment: triggers full-rate `PlayerChangeAngleToCameraY`
/// (`SLUS_202.28` `0x00111370` / `sh2pc.exe` `0x00546b10`) turning while minimizing translational
/// creep (`stick_mag = 0.22 / (100 / 127) ≈ 0.279` of walk speed, zero running, `SH2-292`).
const ANALOG_ALIGN_STICK_MAG: f32 = 0.22;

/// Autonomous `.cld`-walking campaign soak bot (`SH2-292`).
#[derive(Debug, Clone)]
pub struct CldWalkingBot {
    config: SoakBotConfig,
    path: EnemyPathState,
    rng: Sh2Rng,
    tracker: SoakInvariantTracker,
    low_progress_ticks: usize,
    perturb_ticks_remaining: usize,
    perturb_angle_offset: f32,
    last_progress_pos: Option<Vec3>,
    ticks_executed: u64,
    waypoints_reached: usize,
    waypoints_attempted: usize,
}

impl CldWalkingBot {
    /// Creates a new deterministic `.cld`-walking soak bot from `config`.
    #[must_use]
    pub fn new(config: SoakBotConfig) -> Self {
        let rng = Sh2Rng::new(config.seed);
        let tracker = SoakInvariantTracker::new(config.clone());
        Self {
            config,
            path: EnemyPathState::new(0.0),
            rng,
            tracker,
            low_progress_ticks: 0,
            perturb_ticks_remaining: 0,
            perturb_angle_offset: 0.0,
            last_progress_pos: None,
            ticks_executed: 0,
            waypoints_reached: 0,
            waypoints_attempted: 0,
        }
    }

    /// Borrows the underlying [`SoakInvariantTracker`].
    #[must_use]
    pub fn tracker(&self) -> &SoakInvariantTracker {
        &self.tracker
    }

    /// Returns the active [`SoakBotConfig`].
    #[must_use]
    pub fn config(&self) -> &SoakBotConfig {
        &self.config
    }

    /// Computes one 60 Hz [`GamepadInputState`] steering command toward `target` using
    /// `EnemyPathState::set_path` (`0x00144ae0` / `0x004aadf0`) against `sim.collision`.
    pub fn compute_move_input(
        &mut self,
        sim: &SimulationCore,
        target: Vec3,
        dist_mm: f32,
        arrival_radius_mm: f32,
    ) -> GamepadInputState {
        let pos = sim.scenario.player_position;
        let yaw = sim.scenario.player_yaw;

        // Track short-horizon progress for deterministic corner-recovery perturbations.
        if let Some(prev) = self.last_progress_pos {
            let moved = Vec3::new(pos.x - prev.x, 0.0, pos.z - prev.z).length();
            if moved < 2.0 {
                self.low_progress_ticks += 1;
            } else {
                self.low_progress_ticks = 0;
            }
        }
        self.last_progress_pos = Some(pos);

        if self.perturb_ticks_remaining > 0 {
            self.perturb_ticks_remaining -= 1;
        } else if self.config.perturb_after_stuck_ticks > 0
            && self.low_progress_ticks >= self.config.perturb_after_stuck_ticks
        {
            self.low_progress_ticks = 0;
            self.perturb_ticks_remaining = PERTURB_HOLD_TICKS;
            let sign = if (self.rng.next_i32() & 1) == 0 {
                1.0
            } else {
                -1.0
            };
            // Deterministic seeded deflection in [0.55, 1.35] rad (~31°..77°).
            self.perturb_angle_offset = sign * (0.55 + self.rng.next_f32() * 0.80);
        } else {
            self.perturb_angle_offset = 0.0;
        }

        // Run authentic PS2/PC `enSetPath` (`0x00144ae0` / `0x004aadf0`) against `.cld` walls,
        // probing center + ±shoulder offsets so `enSetPath`'s ±15°..±75° fan accounts for James's
        // real collision cylinder (`sim.collision_config.radius`).
        self.path.cur_angle = yaw;
        let sway = self.rng.next_f32() - 0.5;
        let wall_src = AiWallSource::World(&sim.collision);
        let radius = sim.collision_config.radius;
        let _blocked = self.path.set_path(
            self.config.path_enemy_type,
            pos,
            target,
            sway,
            1,
            |from, to| probe_capsule_path_ray(from, to, radius, wall_src),
        );

        let desired_yaw = normalize_angle(self.path.target_angle + self.perturb_angle_offset);
        let run = self.config.run_when_far && dist_mm > (arrival_radius_mm * 2.0).max(400.0);

        self.yaw_to_gamepad_input(sim, desired_yaw, run, true)
    }

    /// Translates a desired world heading (`desired_yaw`, radians) into a [`GamepadInputState`]
    /// for either Tank 3D (`0x0011a430`) or Analog 2D (`0x00113470` / `0x00547fa0`) mode.
    fn yaw_to_gamepad_input(
        &self,
        sim: &SimulationCore,
        desired_yaw: f32,
        is_running: bool,
        allow_forward: bool,
    ) -> GamepadInputState {
        match self.config.control_scheme {
            ControlScheme::Tank => {
                let yaw_err = normalize_angle(desired_yaw - sim.scenario.player_yaw);
                if !allow_forward || yaw_err.abs() > self.config.approach_align_rad {
                    let turn = (yaw_err / 0.25).clamp(-1.0, 1.0);
                    GamepadInputState {
                        left_stick_x: turn,
                        left_stick_y: 0.0,
                        is_running: false,
                        ..Default::default()
                    }
                } else {
                    let turn = if yaw_err.abs() > TANK_STRAIGHT_YAW_EPS_RAD {
                        let frac = (yaw_err.abs() / self.config.approach_align_rad).min(1.0);
                        yaw_err.signum() * (TANK_CURVE_MIN_STICK_X + TANK_CURVE_SPAN_STICK_X * frac)
                    } else {
                        0.0
                    };
                    GamepadInputState {
                        left_stick_x: turn,
                        left_stick_y: 1.0,
                        is_running,
                        ..Default::default()
                    }
                }
            }
            ControlScheme::AnalogDirectional => {
                let cam_yaw = active_2d_camera_yaw(sim);
                let rel = normalize_angle(desired_yaw - cam_yaw);
                // When aligning facing yaw on arrival (`!allow_forward`), apply a minimal stick
                // tilt (`ANALOG_ALIGN_STICK_MAG = 0.22`, above `STICK_2D_ACTIVE_EPSILON = 1 / 127`
                // from `sh2pc.exe` `0x0052e4c0`) so `PlayerChangeAngleToCameraY` (`0x00111370`)
                // rotates cleanly without overshooting past the door/pickup trigger.
                let mag = if allow_forward {
                    1.0
                } else {
                    ANALOG_ALIGN_STICK_MAG
                };
                GamepadInputState {
                    left_stick_x: rel.sin() * mag,
                    left_stick_y: rel.cos() * mag,
                    is_running: allow_forward && is_running,
                    ..Default::default()
                }
            }
        }
    }

    /// Walks `runner` autonomously to `waypoint` at 60 Hz using real `.cld` collision and inputs.
    pub fn walk_to(
        &mut self,
        runner: &mut GoldenPathRunner,
        waypoint: &SoakWaypoint,
    ) -> SoakWaypointOutcome {
        self.waypoints_attempted += 1;
        runner
            .sim
            .input
            .set_control_scheme(self.config.control_scheme);
        self.path.init(runner.sim.scenario.player_yaw);
        self.tracker.reset_movement_window();
        self.low_progress_ticks = 0;
        self.perturb_ticks_remaining = 0;
        self.perturb_angle_offset = 0.0;
        self.last_progress_pos = None;

        let target = Vec3::from_array(waypoint.target_mm);
        let mut arrived = false;
        let mut ticks_spent = 0usize;

        for _ in 0..waypoint.max_ticks {
            // If a cutscene/FMV/transition interrupts mid-walk, drain it while tracking lock timeouts.
            match runner.orch.phase {
                CampaignPhase::FmvPlayback { .. } => {
                    let tick_in = CampaignTickInput {
                        fmv_finished: true,
                        ..Default::default()
                    };
                    runner.step_one(&tick_in, &GamepadInputState::default());
                    self.ticks_executed += 1;
                    ticks_spent += 1;
                    self.tracker.observe_tick(
                        &runner.sim,
                        &runner.orch,
                        runner.ticks_elapsed,
                        false,
                    );
                    continue;
                }
                CampaignPhase::DramaDemo { .. } => {
                    let tick_in = CampaignTickInput {
                        drama_demo_finished: true,
                        ..Default::default()
                    };
                    runner.step_one(&tick_in, &GamepadInputState::default());
                    self.ticks_executed += 1;
                    ticks_spent += 1;
                    self.tracker.observe_tick(
                        &runner.sim,
                        &runner.orch,
                        runner.ticks_elapsed,
                        false,
                    );
                    continue;
                }
                CampaignPhase::RoomLoading { .. } | CampaignPhase::DoorTransition { .. } => {
                    runner.step_one(&CampaignTickInput::default(), &GamepadInputState::default());
                    self.ticks_executed += 1;
                    ticks_spent += 1;
                    self.tracker.observe_tick(
                        &runner.sim,
                        &runner.orch,
                        runner.ticks_elapsed,
                        false,
                    );
                    continue;
                }
                _ => {}
            }

            let cur = runner.sim.scenario.player_position;
            let dist_mm = Vec3::new(target.x - cur.x, 0.0, target.z - cur.z).length();
            if dist_mm <= waypoint.arrival_radius_mm {
                arrived = true;
                break;
            }

            let mv =
                self.compute_move_input(&runner.sim, target, dist_mm, waypoint.arrival_radius_mm);
            runner.step_one(&CampaignTickInput::default(), &mv);
            self.ticks_executed += 1;
            ticks_spent += 1;
            self.tracker
                .observe_tick(&runner.sim, &runner.orch, runner.ticks_elapsed, true);
        }

        if arrived {
            // Optional facing alignment before interacting with a door/pickup trigger.
            if let Some(target_yaw) = waypoint.approach_yaw_rad {
                for _ in 0..APPROACH_ALIGN_MAX_TICKS {
                    let err = normalize_angle(target_yaw - runner.sim.scenario.player_yaw).abs();
                    if err <= 0.12 {
                        break;
                    }
                    let mv = self.yaw_to_gamepad_input(&runner.sim, target_yaw, false, false);
                    runner.step_one(&CampaignTickInput::default(), &mv);
                    self.ticks_executed += 1;
                    ticks_spent += 1;
                    self.tracker.observe_tick(
                        &runner.sim,
                        &runner.orch,
                        runner.ticks_elapsed,
                        false,
                    );
                }
            }

            if waypoint.press_action_on_arrival || waypoint.use_item_on_arrival.is_some() {
                let tick_in = CampaignTickInput {
                    action_pressed: waypoint.press_action_on_arrival,
                    item_use_id: waypoint.use_item_on_arrival.unwrap_or(0),
                    ..Default::default()
                };
                runner.step_one(&tick_in, &GamepadInputState::default());
                self.ticks_executed += 1;
                ticks_spent += 1;
                self.tracker
                    .observe_tick(&runner.sim, &runner.orch, runner.ticks_elapsed, false);

                // Drive any resulting room/door transition to completion.
                for _ in 0..self.config.max_transition_ticks {
                    if matches!(runner.orch.phase, CampaignPhase::ActiveGameplay) {
                        break;
                    }
                    let tick_in = match runner.orch.phase {
                        CampaignPhase::FmvPlayback { .. } => CampaignTickInput {
                            fmv_finished: true,
                            ..Default::default()
                        },
                        CampaignPhase::DramaDemo { .. } => CampaignTickInput {
                            drama_demo_finished: true,
                            ..Default::default()
                        },
                        _ => CampaignTickInput::default(),
                    };
                    runner.step_one(&tick_in, &GamepadInputState::default());
                    self.ticks_executed += 1;
                    ticks_spent += 1;
                    self.tracker.observe_tick(
                        &runner.sim,
                        &runner.orch,
                        runner.ticks_elapsed,
                        false,
                    );
                }
            }
        }

        let final_cur = runner.sim.scenario.player_position;
        let final_dist_mm = Vec3::new(target.x - final_cur.x, 0.0, target.z - final_cur.z).length();
        let stage_ok = waypoint
            .expected_stage_after
            .is_none_or(|exp| runner.sim.scenario.current_stage == exp);

        if arrived && stage_ok {
            self.waypoints_reached += 1;
        } else {
            self.tracker
                .push_violation(SoakViolation::UnreachableTarget {
                    tick: runner.ticks_elapsed,
                    stage_id: runner.sim.scenario.current_stage,
                    room: runner.sim.scenario.current_room.clone(),
                    label: waypoint.label.clone(),
                    target_mm: waypoint.target_mm,
                    dist_mm: final_dist_mm,
                    max_ticks: waypoint.max_ticks,
                });
        }

        SoakWaypointOutcome {
            arrived: arrived && stage_ok,
            ticks_spent,
            final_dist_mm,
            stage_after: runner.sim.scenario.current_stage,
            room_after: runner.sim.scenario.current_room.clone(),
        }
    }

    /// Executes a sequence of [`SoakWaypoint`]s and returns a [`SoakReport`].
    pub fn run_route(
        &mut self,
        runner: &mut GoldenPathRunner,
        waypoints: &[SoakWaypoint],
    ) -> SoakReport {
        for wp in waypoints {
            let _ = self.walk_to(runner, wp);
        }
        self.build_report(runner)
    }

    /// Builds a [`SoakReport`] snapshot from the bot's accumulated telemetry.
    #[must_use]
    pub fn build_report(&self, runner: &GoldenPathRunner) -> SoakReport {
        SoakReport {
            seed: self.config.seed,
            control_scheme: self.config.control_scheme,
            ticks_executed: self.ticks_executed,
            waypoints_reached: self.waypoints_reached,
            waypoints_attempted: self.waypoints_attempted,
            distance_walked_mm: self.tracker.distance_walked_mm(),
            camera_obstruction_ticks: self.tracker.total_camera_obstruction_ticks(),
            missing_floor_ticks: self.tracker.total_missing_floor_ticks(),
            visited_rooms: runner.visited_rooms.clone(),
            violations: self.tracker.violations().to_vec(),
        }
    }
}

/// Resolves the live camera yaw used by 2D directional controls (`PlayerUpdateStatusLower2D`
/// `0x00113470` / `0x00547fa0`), respecting any latched pre-cut camera yaw slot.
fn active_2d_camera_yaw(sim: &SimulationCore) -> f32 {
    if sim.locomotion.control_2d.latched {
        return sim.locomotion.control_2d.active_read_yaw();
    }
    let fwd = sim.camera.curr_snapshot.target - sim.camera.curr_snapshot.eye;
    if fwd.x * fwd.x + fwd.z * fwd.z > 1e-6 {
        fwd.x.atan2(fwd.z)
    } else {
        sim.camera.raw_state.cam_mat_ang[1]
    }
}

/// Evaluates `enCheckPath` (`0x00145350`) along center and ±shoulder parallel rays offset by
/// `radius` so `enSetPath` (`0x00144ae0`) steers around corners with full cylinder clearance.
fn probe_capsule_path_ray(from: Vec3, to: Vec3, radius: f32, wall_src: AiWallSource<'_>) -> f32 {
    let center = check_path_ray_with_source(from, to, radius, wall_src, None);
    let dx = to.x - from.x;
    let dz = to.z - from.z;
    let len = (dx * dx + dz * dz).sqrt();
    if len < 1e-3 || radius <= 1.0 {
        return center;
    }
    let perp = Vec3::new(-dz / len * radius, 0.0, dx / len * radius);
    let left = check_path_ray_with_source(from + perp, to + perp, radius, wall_src, None);
    let right = check_path_ray_with_source(from - perp, to - perp, radius, wall_src, None);

    let mut best_hit: Option<f32> = None;
    for d in [center, left, right] {
        if d >= 0.0 {
            best_hit = Some(best_hit.map_or(d, |b| b.min(d)));
        }
    }
    best_hit.unwrap_or(-len)
}
