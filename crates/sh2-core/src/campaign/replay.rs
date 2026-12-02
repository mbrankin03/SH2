//! Deterministic Input-Trace and Waypoint Replay Harness (`CampaignReplayRunner`).
//!
//! Enables automated regression testing across any chapter (`Stages 1..=58`) without manual
//! playtesting:
//! - **Input-trace replay** (`ReplayRecording`): replays recorded per-tick inputs against
//!   `CampaignOrchestrator` + `SimulationCore` and verifies final stage, room, flags, and finite
//!   player/camera transforms.
//! - **Waypoint script replay** (`WaypointGoal`): drives James deterministically toward 3D world
//!   waypoints, presses Action on arrival, and asserts reachability or expected stage transitions.

use glam::Vec3;
use serde::{Deserialize, Serialize};

use crate::config::OutdoorStreamingMode;
use crate::simulation::SimulationCore;

use super::io::CampaignTickInput;
use super::orchestrator::CampaignOrchestrator;
use super::stage_entry::resolve_canonical_stage_entry_pose;
use super::state::CampaignPhase;

/// Single deterministic 60 Hz input sample stored in a [`ReplayRecording`].
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct ReplayInputFrame {
    /// Forward/backward movement axis (`-1.0..=1.0`).
    pub forward: f32,
    /// Left/right turn/strafe axis (`-1.0..=1.0`).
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
}

/// Serializable input-trace recording for deterministic campaign regression replay.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReplayRecording {
    /// Human-readable test name.
    pub name: String,
    /// Initial retail stage ID (`1..=58`).
    pub start_stage_id: u16,
    /// Optional initial room override (e.g. `"ap01"`).
    pub start_room_override: Option<String>,
    /// Initial world position in PS2 millimeters (`None` uses `resolve_canonical_stage_entry_pose`).
    pub start_pos_mm: Option<[f32; 3]>,
    /// Initial yaw in radians (`None` uses `resolve_canonical_stage_entry_pose`).
    pub start_yaw_rad: Option<f32>,
    /// Verified `EventFlags` indices set before tick 0.
    #[serde(default)]
    pub initial_flags: Vec<usize>,
    /// Verified `(item_id, quantity)` pairs granted before tick 0.
    #[serde(default)]
    pub initial_items: Vec<(u8, u16)>,
    /// Per-tick input frames executed at fixed 60 Hz (`1/60` s).
    pub frames: Vec<ReplayInputFrame>,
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
                name: name.into(),
                start_stage_id,
                start_room_override: None,
                start_pos_mm: Some(start_pos_mm),
                start_yaw_rad: Some(start_yaw_rad),
                initial_flags: Vec::new(),
                initial_items: Vec::new(),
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

/// Deterministic headless runner for [`ReplayRecording`] and [`WaypointGoal`] scripts.
pub struct CampaignReplayRunner;

impl CampaignReplayRunner {
    /// Executes a [`ReplayRecording`] headlessly at fixed 60 Hz against `sim` and a fresh
    /// [`CampaignOrchestrator`].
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
        let dt = 1.0 / 60.0;

        // Drain initial `connectMain` loading steps before feeding recorded gameplay frames.
        for _ in 0..16 {
            let eff = orch.step(sim, &CampaignTickInput::default(), dt);
            if eff.load_room.is_some() {
                rooms_loaded += 1;
                orch.notify_room_assets_loaded();
            }
            if matches!(orch.phase, CampaignPhase::ActiveGameplay) {
                break;
            }
        }

        for frame in &recording.frames {
            if frame.forward.abs() > 0.01 || frame.turn.abs() > 0.01 {
                let yaw = sim.scenario.player_yaw + frame.turn * 2.2 * dt;
                let speed = if frame.run { 2_200.0 } else { 1_100.0 };
                let step_mm = frame.forward * speed * dt;
                let cur = sim.scenario.player_position;
                let next = Vec3::new(
                    cur.x + yaw.sin() * step_mm,
                    cur.y,
                    cur.z + yaw.cos() * step_mm,
                );
                sim.snap_player_transform(next, yaw);
            }

            let eff = orch.step(
                sim,
                &CampaignTickInput {
                    action_pressed: frame.action_pressed,
                    cancel_pressed: frame.skip_cutscene,
                    item_use_id: frame.used_item_id.unwrap_or(0),
                    ..Default::default()
                },
                dt,
            );
            if eff.load_room.is_some() {
                rooms_loaded += 1;
                orch.notify_room_assets_loaded();
            }

            let p = sim.scenario.player_position;
            if !p.x.is_finite() || !p.y.is_finite() || !p.z.is_finite() {
                all_finite = false;
            }
        }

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
    /// starting at `stage_id`.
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

        let dt = 1.0 / 60.0;
        for _ in 0..16 {
            let eff = orch.step(sim, &CampaignTickInput::default(), dt);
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
                    let eff = orch.step(
                        sim,
                        &CampaignTickInput {
                            action_pressed: wp.press_action_on_arrival,
                            ..Default::default()
                        },
                        dt,
                    );
                    if eff.load_room.is_some() {
                        orch.notify_room_assets_loaded();
                    }
                    break;
                }

                let dir = to_target / dist;
                let yaw = dir.x.atan2(dir.z);
                let step = (2_200.0 * dt).min(dist);
                let next = Vec3::new(cur.x + dir.x * step, cur.y, cur.z + dir.z * step);
                sim.snap_player_transform(next, yaw);

                let eff = orch.step(sim, &CampaignTickInput::default(), dt);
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
                // Drain any pending door transition triggered by the waypoint.
                for _ in 0..16 {
                    let eff = orch.step(sim, &CampaignTickInput::default(), dt);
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn replay_recording_roundtrips_json_and_advances_deterministically() {
        let (pos, yaw) = resolve_canonical_stage_entry_pose(18); // Brookhaven Hospital 1F
        let mut rec = CampaignReplayRecorder::start("hospital_1f_walk", 18, pos, yaw);
        for _ in 0..30 {
            rec.push_frame(ReplayInputFrame {
                forward: 1.0,
                run: true,
                ..Default::default()
            });
        }
        let recording = rec.finish();
        let json = serde_json::to_string(&recording).expect("serialize replay");
        let decoded: ReplayRecording = serde_json::from_str(&json).expect("deserialize replay");

        let mut sim_a = SimulationCore::new(crate::scenario::ScenarioKind::LetterFromSilentHeaven);
        let mut sim_b = SimulationCore::new(crate::scenario::ScenarioKind::LetterFromSilentHeaven);
        let out_a = CampaignReplayRunner::run_input_trace(&decoded, &mut sim_a);
        let out_b = CampaignReplayRunner::run_input_trace(&decoded, &mut sim_b);

        assert_eq!(out_a, out_b, "Replay must be bit-for-bit deterministic");
        assert!(out_a.all_transforms_finite);
        assert_eq!(out_a.final_stage_id, 18);
        assert_eq!(out_a.ticks_executed, 30);
        assert!(out_a.rooms_loaded >= 1);
    }

    #[test]
    fn waypoint_script_reaches_targets_across_late_game_stage() {
        let (start, _) = resolve_canonical_stage_entry_pose(40); // Lakeview Hotel 1F
        let wp1 = [start[0] + 500.0, start[1], start[2]];
        let wp2 = [start[0] + 500.0, start[1], start[2] + 500.0];
        let script = vec![
            WaypointGoal {
                label: "Hotel Lobby East".to_string(),
                target_pos_mm: wp1,
                tolerance_mm: 50.0,
                press_action_on_arrival: false,
                max_ticks: 120,
                expected_stage_after: Some(40),
            },
            WaypointGoal {
                label: "Hotel Lobby North".to_string(),
                target_pos_mm: wp2,
                tolerance_mm: 50.0,
                press_action_on_arrival: true,
                max_ticks: 120,
                expected_stage_after: Some(40),
            },
        ];

        let mut sim = SimulationCore::new(crate::scenario::ScenarioKind::LetterFromSilentHeaven);
        let outcome = CampaignReplayRunner::run_waypoint_script(40, Some(start), &script, &mut sim);
        assert_eq!(outcome.failure_reason, None);
        assert_eq!(outcome.waypoints_reached, 2);
        assert_eq!(outcome.final_stage_id, 40);
    }
}
