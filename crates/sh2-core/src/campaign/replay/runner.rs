//! Deterministic headless replay runner for `.replay` input traces and waypoint scripts (`SH2-327`).
//!
//! Drives authentic 60 Hz [`SimulationCore`], [`CampaignOrchestrator`], [`GoldenPathRunner`],
//! [`AiSubsystem`], and (when configured) [`CombatArena`] against real retail `.cld`/`.cam`/`.fcl`/
//! `.mes` assets with zero GPU, windowing, or audio dependencies.

use glam::Vec3;
use sh2_assets::AssetPathResolver;

use crate::campaign::golden_path::GoldenPathRunner;
use crate::combat::{CombatArena, CombatController, CombatInputSnapshot, CombatRng};
use crate::config::{ActionDifficulty, OutdoorStreamingMode};
use crate::events::Sh2Rng;
use crate::input::{ControlScheme, GamepadInputState};
use crate::simulation::SimulationCore;

use super::state_dump::{ReplayStateDump, TickStateSnapshot, STATE_DUMP_SCHEMA_VERSION};
use super::{
    ReplayError, ReplayInputFrame, ReplayOutcome, ReplayRecording, WaypointGoal, WaypointOutcome,
};
use crate::campaign::io::CampaignTickInput;
use crate::campaign::orchestrator::CampaignOrchestrator;
use crate::campaign::stage_entry::resolve_canonical_stage_entry_pose;
use crate::campaign::state::CampaignPhase;

/// Fixed 60 Hz simulation timestep matching `SimulationCore::tick()` (`1.0 / 60.0` s).
pub const REPLAY_FIXED_DT_SEC: f32 = 1.0 / 60.0;

/// Heading alignment threshold (radians) below which waypoint steering walks/runs forward while
/// refining yaw through `SimulationCore::tick()`.
const WAYPOINT_FORWARD_ALIGN_RAD: f32 = 0.35;

/// Default connect frame budget for draining initial `connectMain` loading steps.
const DEFAULT_CONNECT_BUDGET: usize = 90;

/// Configuration for [`CampaignReplayRunner::run_with_state_dump`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReplayRunConfig {
    /// Maximum 60 Hz frames allowed to finish initial room connect before tick 0.
    pub connect_max_frames: usize,
    /// When `true`, automatically finishes any entry `.bik` FMV or `.dds` DramaDemo before tick 0.
    pub finish_entry_demo_or_fmv: bool,
    /// When `true`, ticks `AiSubsystem` on every gameplay tick when enemies are present.
    pub step_ai: bool,
}

impl Default for ReplayRunConfig {
    fn default() -> Self {
        Self {
            connect_max_frames: DEFAULT_CONNECT_BUDGET,
            finish_entry_demo_or_fmv: true,
            step_ai: true,
        }
    }
}

/// Complete output of executing a `.replay` recording with canonical per-tick state dumping.
#[derive(Debug, Clone)]
pub struct ReplayDumpExecution {
    /// High-level summary of final pose, room, and finiteness.
    pub outcome: ReplayOutcome,
    /// Full canonical per-tick state dump (ready for `mtime = 0` gzip or `compare_dumps`).
    pub dump: ReplayStateDump,
    /// Number of retail `.cld` wall segments loaded on the final room (0 if asset-free CI).
    pub loaded_cld_walls: usize,
    /// `true` if a retail `.cam` file was loaded on the final room.
    pub loaded_cam_file: bool,
}

/// Deterministic headless runner for [`ReplayRecording`] and [`WaypointGoal`] scripts.
pub struct CampaignReplayRunner;

impl CampaignReplayRunner {
    /// Executes a [`ReplayRecording`] headlessly against real retail assets (via `resolver`) and
    /// emits a canonical [`ReplayStateDump`] capturing every 60 Hz tick (`SH2-327`).
    pub fn run_with_state_dump(
        recording: &ReplayRecording,
        resolver: &AssetPathResolver,
        config: &ReplayRunConfig,
    ) -> Result<ReplayDumpExecution, ReplayError> {
        Self::run_with_state_dump_hook(recording, resolver, config, |_, _| {})
    }

    /// Identical to [`Self::run_with_state_dump`], plus an optional per-tick `hook(tick, &mut runner)`
    /// invoked immediately before stepping each frame (used by regression tests to inject controlled
    /// physics/collision/flag perturbations and verify exact divergence detection).
    pub fn run_with_state_dump_hook<F>(
        recording: &ReplayRecording,
        resolver: &AssetPathResolver,
        config: &ReplayRunConfig,
        mut before_tick: F,
    ) -> Result<ReplayDumpExecution, ReplayError>
    where
        F: FnMut(u64, &mut GoldenPathRunner),
    {
        if !(1..=58).contains(&recording.start_stage_id) {
            return Err(ReplayError::InvalidSpec(format!(
                "start_stage_id {} out of retail range 1..=58",
                recording.start_stage_id
            )));
        }

        let (canonical_pos, canonical_yaw) =
            resolve_canonical_stage_entry_pose(recording.start_stage_id);
        let start_pos = recording.start_pos_mm.unwrap_or(canonical_pos);
        let start_yaw = recording.start_yaw_rad.unwrap_or(canonical_yaw);

        let mut runner = GoldenPathRunner::from_checkpoint(
            resolver.clone(),
            recording.start_stage_id,
            recording.start_room_override.clone(),
            start_pos,
            start_yaw,
            &recording.initial_flags,
            &recording.initial_items,
        );
        runner.sim.scenario.action_difficulty = recording.action_difficulty;
        runner.sim.scenario.riddle_difficulty = recording.riddle_difficulty;
        runner.orch.rng = Sh2Rng::new(recording.seed.max(1));
        runner
            .sim
            .input
            .set_control_scheme(ControlScheme::from(recording.control_scheme));

        runner
            .drive_connect(config.connect_max_frames)
            .map_err(|e| ReplayError::ConnectFailed {
                route: recording.name.clone(),
                detail: e.to_string(),
            })?;
        if config.finish_entry_demo_or_fmv {
            runner
                .finish_active_demo_or_fmv()
                .map_err(|e| ReplayError::ConnectFailed {
                    route: recording.name.clone(),
                    detail: e.to_string(),
                })?;
        }

        let mut combat_arena = recording.combat_setup.as_ref().map(|setup| {
            let is_easy = matches!(
                recording.action_difficulty,
                ActionDifficulty::Beginner | ActionDifficulty::Easy
            );
            let is_maria = recording.start_stage_id >= 53;
            let mut arena = CombatArena::new();
            arena.player = CombatController::new(is_easy, is_maria);
            arena.player.equip_weapon(setup.weapon.into());
            arena.player.loaded_rounds = [10, 6, 4, 6];
            arena.player.spare_rounds = [120, 60, 40, 60];
            arena.rng = CombatRng::new(recording.seed.max(1));
            arena.ai.difficulty = recording.action_difficulty.into();
            arena.ai.enemies.clear();
            arena.player_position = runner.sim.scenario.player_position;
            arena.player_yaw = runner.sim.scenario.player_yaw;
            for (idx, spawn) in setup.enemies.iter().enumerate() {
                let (sin_y, cos_y) = arena.player_yaw.sin_cos();
                let [dx, dy, dz] = spawn.offset_mm;
                // Place enemy in James's local heading frame (`+Z` = forward along `player_yaw`).
                let world_offset = Vec3::new(dx * cos_y + dz * sin_y, dy, -dx * sin_y + dz * cos_y);
                let enemy_pos = arena.player_position + world_offset;
                arena.ai.spawn_enemy(
                    spawn.species.into(),
                    (idx as u32) + 1,
                    enemy_pos,
                    arena.player_yaw + spawn.yaw_rad,
                );
            }
            arena
        });

        let mut ticks = Vec::with_capacity(recording.frames.len());
        let mut all_finite = true;
        let mut rooms_loaded = runner.visited_rooms.len();

        for (idx, frame) in recording.frames.iter().enumerate() {
            let tick = idx as u64;
            before_tick(tick, &mut runner);

            if frame.finish_demo_or_fmv {
                let _ = runner.finish_active_demo_or_fmv();
            }

            let move_input = frame_to_gamepad_input(frame);
            let tick_input = CampaignTickInput {
                action_pressed: frame.action_pressed,
                cancel_pressed: frame.skip_cutscene,
                item_use_id: frame.used_item_id.unwrap_or(0),
                message_dismissed: frame.dismiss_message,
                ..Default::default()
            };

            let prev_rooms = runner.visited_rooms.len();
            runner.step_one(&tick_input, &move_input);
            if runner.visited_rooms.len() > prev_rooms {
                rooms_loaded += runner.visited_rooms.len() - prev_rooms;
            }

            if let Some(ref mut arena) = combat_arena {
                arena.player_position = runner.sim.scenario.player_position;
                arena.player_yaw = runner.sim.scenario.player_yaw;
                let combat_input = CombatInputSnapshot {
                    ready_held: frame.aim_held,
                    action_pressed: frame.attack_triggered,
                    action_held: frame.attack_triggered,
                    is_running: frame.run,
                    ..Default::default()
                };
                arena.tick_with_collision_input(
                    combat_input,
                    Some(&runner.sim.collision),
                    REPLAY_FIXED_DT_SEC,
                );
                runner.sim.scenario.health = arena.player.health;
            } else if config.step_ai && !runner.ai.enemies.is_empty() {
                runner.ai.update_filtered_with_collision(
                    runner.sim.scenario.player_position,
                    runner.sim.scenario.player_yaw,
                    runner.sim.scenario.flashlight_on,
                    frame.run,
                    runner.sim.scenario.radio_on,
                    None,
                    Some(&runner.sim.collision),
                    REPLAY_FIXED_DT_SEC,
                );
            }

            let ai_ref = combat_arena.as_ref().map_or(&runner.ai, |arena| &arena.ai);
            let snapshot =
                TickStateSnapshot::capture(tick, &runner.sim, &runner.orch.phase, ai_ref);

            let p = runner.sim.scenario.player_position;
            let cam = runner.sim.camera.curr_snapshot.eye;
            if !p.is_finite()
                || !cam.is_finite()
                || !runner.sim.scenario.player_yaw.is_finite()
                || !runner.sim.scenario.health.is_finite()
            {
                all_finite = false;
            }
            ticks.push(snapshot);
        }

        let outcome = ReplayOutcome {
            ticks_executed: ticks.len(),
            final_stage_id: runner.sim.scenario.current_stage,
            final_room_id: runner.sim.scenario.current_room.clone(),
            final_pos_mm: runner.sim.scenario.player_position.to_array(),
            final_yaw_rad: runner.sim.scenario.player_yaw,
            rooms_loaded,
            all_transforms_finite: all_finite,
        };

        let dump = ReplayStateDump {
            schema_version: STATE_DUMP_SCHEMA_VERSION,
            route_name: recording.name.clone(),
            start_stage_id: recording.start_stage_id,
            seed: recording.seed,
            ticks,
        };

        Ok(ReplayDumpExecution {
            outcome,
            dump,
            loaded_cld_walls: runner.sim.collision.walls.len(),
            loaded_cam_file: runner.sim.camera.cam_file.is_some(),
        })
    }

    /// Executes a [`ReplayRecording`] headlessly at fixed 60 Hz against `sim` and a fresh
    /// [`CampaignOrchestrator`], driving movement strictly through `SimulationCore::tick()`
    /// (authentic PS2 locomotion + `.cld` collision pushback).
    pub fn run_input_trace(recording: &ReplayRecording, sim: &mut SimulationCore) -> ReplayOutcome {
        let (canonical_pos, canonical_yaw) =
            resolve_canonical_stage_entry_pose(recording.start_stage_id);
        let start_pos = recording.start_pos_mm.unwrap_or(canonical_pos);
        let start_yaw = recording.start_yaw_rad.unwrap_or(canonical_yaw);

        for &flag_id in &recording.initial_flags {
            sim.scenario.flags.set(flag_id, true);
        }
        for &(item_id, qty) in &recording.initial_items {
            sim.scenario.inventory_mgr.give_raw(item_id, i32::from(qty));
        }

        let mut orch = CampaignOrchestrator::from_saved_stage(
            recording.start_stage_id,
            recording.start_room_override.clone(),
            start_pos,
            start_yaw,
            OutdoorStreamingMode::ClassicPs2LoadBg2x2,
            false,
        );

        let mut rooms_loaded = 0usize;
        let mut all_finite = true;
        sim.input
            .set_control_scheme(ControlScheme::from(recording.control_scheme));
        sim.input.clear_host_keyboard_state();

        // Drain initial `connectMain` loading steps before feeding recorded gameplay frames.
        for _ in 0..16 {
            let eff = orch.step(sim, &CampaignTickInput::default(), REPLAY_FIXED_DT_SEC);
            if eff.load_room.is_some() {
                rooms_loaded += 1;
                orch.notify_room_assets_loaded();
            }
            if matches!(orch.phase, CampaignPhase::ActiveGameplay) {
                break;
            }
        }

        for frame in &recording.frames {
            sim.input.set_host_keyboard_state(
                frame.turn,
                frame.forward,
                0.0,
                0.0,
                frame.run,
                false,
            );
            sim.tick();

            let eff = orch.step(
                sim,
                &CampaignTickInput {
                    action_pressed: frame.action_pressed,
                    cancel_pressed: frame.skip_cutscene,
                    item_use_id: frame.used_item_id.unwrap_or(0),
                    message_dismissed: frame.dismiss_message,
                    ..Default::default()
                },
                REPLAY_FIXED_DT_SEC,
            );
            if eff.load_room.is_some() {
                rooms_loaded += 1;
                orch.notify_room_assets_loaded();
            }

            let p = sim.scenario.player_position;
            let cam = sim.camera.curr_snapshot.eye;
            if !p.is_finite() || !cam.is_finite() || !sim.scenario.player_yaw.is_finite() {
                all_finite = false;
            }
        }

        sim.input.clear_host_keyboard_state();

        ReplayOutcome {
            ticks_executed: recording.frames.len(),
            final_stage_id: sim.scenario.current_stage,
            final_room_id: sim.scenario.current_room.clone(),
            final_pos_mm: sim.scenario.player_position.to_array(),
            final_yaw_rad: sim.scenario.player_yaw,
            rooms_loaded,
            all_transforms_finite: all_finite,
        }
    }

    /// Drives the player deterministically through a sequence of [`WaypointGoal`] positions
    /// starting at `stage_id` using authentic `SimulationCore::tick()` tank controls and `.cld`
    /// wall collision (never bypassing collision).
    pub fn run_waypoint_script(
        stage_id: u16,
        start_pos_mm: Option<[f32; 3]>,
        waypoints: &[WaypointGoal],
        sim: &mut SimulationCore,
    ) -> WaypointOutcome {
        let (canonical_pos, canonical_yaw) = resolve_canonical_stage_entry_pose(stage_id);
        let start_pos = start_pos_mm.unwrap_or(canonical_pos);

        let mut orch = CampaignOrchestrator::from_saved_stage(
            stage_id,
            None,
            start_pos,
            canonical_yaw,
            OutdoorStreamingMode::ClassicPs2LoadBg2x2,
            false,
        );

        sim.input.set_control_scheme(ControlScheme::Tank);
        sim.input.clear_host_keyboard_state();

        for _ in 0..16 {
            let eff = orch.step(sim, &CampaignTickInput::default(), REPLAY_FIXED_DT_SEC);
            if eff.load_room.is_some() {
                orch.notify_room_assets_loaded();
            }
            if matches!(orch.phase, CampaignPhase::ActiveGameplay) {
                break;
            }
        }

        let mut reached = 0usize;
        let mut total_ticks = 0usize;
        let mut failure_reason = None;

        for wp in waypoints {
            let target = Vec3::from_array(wp.target_pos_mm);
            let mut arrived = false;

            for _ in 0..wp.max_ticks {
                total_ticks += 1;
                let cur = sim.scenario.player_position;
                let to_target = Vec3::new(target.x - cur.x, 0.0, target.z - cur.z);
                let dist = to_target.length();
                if dist <= wp.tolerance_mm {
                    arrived = true;
                    sim.input.clear_host_keyboard_state();
                    sim.tick();
                    let eff = orch.step(
                        sim,
                        &CampaignTickInput {
                            action_pressed: wp.press_action_on_arrival,
                            ..Default::default()
                        },
                        REPLAY_FIXED_DT_SEC,
                    );
                    if eff.load_room.is_some() {
                        orch.notify_room_assets_loaded();
                    }
                    break;
                }

                // Steer via authentic tank controls (`LocomotionController::update` inside `sim.tick()`).
                let desired_yaw = to_target.x.atan2(to_target.z);
                let yaw_err = wrap_angle_rad(desired_yaw - sim.scenario.player_yaw);
                let turn_axis = (yaw_err / 0.25).clamp(-1.0, 1.0);
                let forward_axis = if yaw_err.abs() <= WAYPOINT_FORWARD_ALIGN_RAD {
                    1.0
                } else {
                    0.0
                };
                let run_held = forward_axis > 0.0 && dist > wp.tolerance_mm * 2.0;

                sim.input.set_host_keyboard_state(
                    turn_axis,
                    forward_axis,
                    0.0,
                    0.0,
                    run_held,
                    false,
                );
                sim.tick();

                let eff = orch.step(sim, &CampaignTickInput::default(), REPLAY_FIXED_DT_SEC);
                if eff.load_room.is_some() {
                    orch.notify_room_assets_loaded();
                }
            }

            if !arrived {
                failure_reason = Some(format!(
                    "Waypoint '{}' not reached within {} ticks (final pos {:?})",
                    wp.label, wp.max_ticks, sim.scenario.player_position
                ));
                break;
            }

            if let Some(expected_stage) = wp.expected_stage_after {
                for _ in 0..16 {
                    let eff = orch.step(sim, &CampaignTickInput::default(), REPLAY_FIXED_DT_SEC);
                    if eff.load_room.is_some() {
                        orch.notify_room_assets_loaded();
                    }
                    if sim.scenario.current_stage == expected_stage {
                        break;
                    }
                }
                if sim.scenario.current_stage != expected_stage {
                    failure_reason = Some(format!(
                        "Waypoint '{}' expected stage {expected_stage}, got {}",
                        wp.label, sim.scenario.current_stage
                    ));
                    break;
                }
            }

            reached += 1;
        }

        sim.input.clear_host_keyboard_state();

        WaypointOutcome {
            waypoints_reached: reached,
            total_waypoints: waypoints.len(),
            total_ticks,
            final_stage_id: sim.scenario.current_stage,
            final_pos_mm: sim.scenario.player_position.to_array(),
            failure_reason,
        }
    }
}

fn frame_to_gamepad_input(frame: &ReplayInputFrame) -> GamepadInputState {
    GamepadInputState {
        left_stick_x: frame.turn,
        left_stick_y: frame.forward,
        is_running: frame.run,
        action_triggered: frame.action_pressed || frame.attack_triggered,
        action_pressed: frame.action_pressed || frame.attack_triggered,
        cancel_pressed: frame.skip_cutscene,
        ready_weapon_pressed: frame.aim_held,
        light_toggle_pressed: frame.flashlight_toggle,
        ..Default::default()
    }
}

#[inline]
fn wrap_angle_rad(mut angle: f32) -> f32 {
    while angle > std::f32::consts::PI {
        angle -= std::f32::consts::TAU;
    }
    while angle < -std::f32::consts::PI {
        angle += std::f32::consts::TAU;
    }
    angle
}
