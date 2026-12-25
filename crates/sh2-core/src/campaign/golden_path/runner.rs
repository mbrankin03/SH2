//! Headless 60 Hz [`GoldenPathRunner`] loading real retail `.cld`/`.cam`/`.fcl`/`.mes` assets.

use std::collections::BTreeSet;
use std::time::Duration;

use glam::Vec3;
use sh2_assets::formats::cld::parse_cld;
use sh2_assets::formats::fcl::parse_fcl;
use sh2_assets::formats::mes::{parse_mes, MessageTable};
use sh2_assets::{AssetPathResolver, FclFile};

use crate::ai::AiSubsystem;
use crate::campaign::{
    CampaignEffects, CampaignOrchestrator, CampaignPhase, CampaignTickInput, RoomLoadManifest,
};
use crate::collision::CollisionWorld;
use crate::config::{ActionDifficulty, OutdoorStreamingMode, RiddleDifficulty};
use crate::input::GamepadInputState;
use crate::scenario::ScenarioKind;
use crate::simulation::SimulationCore;

use super::assertions::{
    assert_indoor_darkness_and_fcl, assert_no_softlock, evaluate_assertion, GoldenPathAssertion,
    GoldenPathError,
};

/// Fixed 60 Hz simulation step in seconds (`1.0 / 60.0`).
pub const GOLDEN_PATH_DT_60HZ: f32 = 1.0 / 60.0;

/// Declarative action executed by [`GoldenPathRunner::run_script`].
#[derive(Debug, Clone, PartialEq)]
pub enum GoldenPathAction {
    /// Walk toward `target_mm` until within `arrival_radius_mm`, or fail after `max_frames`.
    WalkTo {
        target_mm: [f32; 3],
        arrival_radius_mm: f32,
        max_frames: usize,
    },
    /// Press the interact/action button and step up to `max_frames` for any resulting transition.
    Interact { max_frames: usize },
    /// Use inventory item `item_id` on the current frame.
    UseItem { item_id: u8 },
    /// Step until `sim.scenario.current_stage == stage_id` and `ActiveGameplay` is reached.
    WaitForStage { stage_id: u16, max_frames: usize },
    /// Step until `DramaDemo { demo_no, .. }` starts (or completes).
    WaitForDemo { demo_no: u32, max_frames: usize },
    /// Dismiss any active `.mes` message box.
    DismissMessage,
    /// Finish any active `.dds` DramaDemo or `.bik` FMV cleanly.
    FinishActiveDemoOrFmv,
    /// Step `frames` neutral gameplay ticks.
    StepFrames { frames: usize },
    /// Evaluate a [`GoldenPathAssertion`].
    Assert(GoldenPathAssertion),
}

/// Summary report emitted after running a golden-path script.
#[derive(Debug, Clone)]
pub struct GoldenPathReport {
    /// Total 60 Hz simulation ticks executed.
    pub ticks_elapsed: u64,
    /// Final stage ID.
    pub final_stage_id: u16,
    /// Final room code.
    pub final_room: String,
    /// Distinct `(stage_id, room_id)` pairs visited during the run.
    pub visited_rooms: BTreeSet<(u16, String)>,
}

/// Headless 60 Hz campaign test runner wired to real retail `.cld`/`.cam`/`.fcl`/`.mes` assets.
pub struct GoldenPathRunner {
    /// Deterministic 60 Hz simulation core (player kinematics, collision, camera, scenario).
    pub sim: SimulationCore,
    /// Unified campaign orchestrator (`PlayableMain` / `connectMain` / `stage_runtime`).
    pub orch: CampaignOrchestrator,
    /// Enemy AI & companion subsystem.
    pub ai: AiSubsystem,
    /// Retail asset resolver pointing at `Silent-Hill-2-Restless-Dreams_Win_EN_Full-Rip/Silent Hill 2`.
    pub resolver: AssetPathResolver,
    /// Most recent frame's [`CampaignEffects`].
    pub last_effects: CampaignEffects,
    /// Total 60 Hz ticks executed.
    pub ticks_elapsed: u64,
    /// Distinct `(stage_id, room_id)` pairs loaded or visited.
    pub visited_rooms: BTreeSet<(u16, String)>,
    /// Most recently loaded retail `.fcl` fog file (if present for the active stage).
    pub loaded_fcl: Option<FclFile>,
    /// Most recently loaded retail stage `.mes` message table (if present).
    pub loaded_mes: Option<MessageTable>,
}

impl GoldenPathRunner {
    /// Creates a new headless runner starting from a fresh New Game (`CampaignPhase::Prologue`).
    #[must_use]
    pub fn new_game(
        resolver: AssetPathResolver,
        scenario: ScenarioKind,
        action_difficulty: ActionDifficulty,
        riddle_difficulty: RiddleDifficulty,
    ) -> Self {
        let mut sim = SimulationCore::new(scenario);
        sim.scenario.action_difficulty = action_difficulty;
        sim.scenario.riddle_difficulty = riddle_difficulty;
        let orch = CampaignOrchestrator::new_game(
            scenario,
            action_difficulty,
            riddle_difficulty,
            OutdoorStreamingMode::ClassicPs2LoadBg2x2,
            false,
        );
        Self {
            sim,
            orch,
            ai: AiSubsystem::default(),
            resolver,
            last_effects: CampaignEffects::default(),
            ticks_elapsed: 0,
            visited_rooms: BTreeSet::new(),
            loaded_fcl: None,
            loaded_mes: None,
        }
    }

    /// Creates a headless runner starting directly at a saved/checkpoint stage, pose, flags, and gear.
    #[must_use]
    pub fn from_checkpoint(
        resolver: AssetPathResolver,
        stage_id: u16,
        room_override: Option<String>,
        pos_mm: [f32; 3],
        yaw_rad: f32,
        flags: &[usize],
        items: &[(u8, u16)],
    ) -> Self {
        let scenario = if stage_id >= 53 {
            ScenarioKind::BornFromAWish
        } else {
            ScenarioKind::LetterFromSilentHeaven
        };
        let mut sim = SimulationCore::new(scenario);
        for &flag_id in flags {
            sim.scenario.flags.set(flag_id, true);
        }
        sim.scenario.inventory_mgr.restore_items(items);
        let orch = CampaignOrchestrator::from_saved_stage(
            stage_id,
            room_override,
            pos_mm,
            yaw_rad,
            OutdoorStreamingMode::ClassicPs2LoadBg2x2,
            false,
        );
        Self {
            sim,
            orch,
            ai: AiSubsystem::default(),
            resolver,
            last_effects: CampaignEffects::default(),
            ticks_elapsed: 0,
            visited_rooms: BTreeSet::new(),
            loaded_fcl: None,
            loaded_mes: None,
        }
    }

    /// Loads real retail `.cld`, `.cam`, `.fcl`, and `.mes` assets for `manifest` and synchronizes
    /// enemy spawns into [`Self::ai`], then calls `orch.notify_room_assets_loaded()`.
    fn load_room_assets(&mut self, manifest: &RoomLoadManifest) {
        self.visited_rooms
            .insert((manifest.stage_id, manifest.room_id.clone()));

        // 1. Load retail `.cld` collision world if present on disk.
        if let Some(cld_path) = self.resolver.resolve_file(&manifest.cld_rel_path) {
            if let Ok(bytes) = std::fs::read(&cld_path) {
                if let Ok(cld) = parse_cld(&bytes) {
                    self.sim.collision = CollisionWorld::from_cld(&cld);
                }
            }
        }

        // 2. Load retail `.cam` camera zones if present on disk, then snap `vcWork` to the
        // player's entry pose (`vcSetFirstCamWork`, `SLUS_202.28` `0x00195ad0`) so chase/follow
        // rails (e.g., Forest Trail `ca04`) do not damp from stale prior-room coordinates.
        let glb_crd = crate::campaign::room_name::stage_glb_crd(manifest.stage_id);
        if glb_crd != 0 {
            self.sim.camera.set_stage_glb_crd(glb_crd);
        }
        if let Ok(Some(resolved)) = self.resolver.load_cam_for_room(&manifest.room_id, true) {
            self.sim.camera.set_cam_file_with_metadata(
                Some(resolved.cam_file),
                Some(manifest.room_id.clone()),
                Some(resolved.source),
            );
        } else {
            self.sim.camera.set_cam_file(None);
        }
        let entry_pos = self.sim.scenario.player_position;
        let entry_yaw = self.sim.scenario.player_yaw;
        self.sim.reset_cameras_to_player(entry_pos, entry_yaw);

        // 3. Load retail `.fcl` stage fog zones if present on disk (`data/bg/<area>/<area>.fcl`).
        let area_prefix: String = manifest
            .room_id
            .chars()
            .take_while(|c| c.is_ascii_alphabetic())
            .collect();
        let fcl_candidates = [
            format!("bg/{area_prefix}/{area_prefix}.fcl"),
            format!("bg2/{area_prefix}/{area_prefix}.fcl"),
        ];
        self.loaded_fcl = fcl_candidates.iter().find_map(|rel| {
            self.resolver
                .resolve_file(rel)
                .and_then(|p| std::fs::read(p).ok())
                .and_then(|b| parse_fcl(&b).ok())
        });

        // 4. Load retail common/stage `.mes` message table if present on disk.
        self.loaded_mes = self
            .resolver
            .resolve_file("etc/message/common_msg_e.mes")
            .and_then(|p| std::fs::read(p).ok())
            .and_then(|b| parse_mes(&b).ok());

        // 5. Sync stage manifest enemies into `AiSubsystem`.
        let ai_diff = self.sim.scenario.action_difficulty.into();
        self.ai.enemies.clear();
        self.ai.spawned_manifest_indices.clear();
        self.ai.sync_manifest_spawns_with_flags(
            &manifest.enemy_spawns,
            ai_diff,
            manifest.stage_id,
            &self.sim.scenario.flags,
        );

        self.orch.notify_room_assets_loaded();
    }

    /// Advances the entire headless campaign stack by one 60 Hz frame.
    pub fn step_one(&mut self, tick_input: &CampaignTickInput, move_input: &GamepadInputState) {
        let effects = self
            .orch
            .step(&mut self.sim, tick_input, GOLDEN_PATH_DT_60HZ);
        if let Some(ref manifest) = effects.load_room {
            self.load_room_assets(manifest);
        }
        for despawn in &effects.scripted_enemy_despawns {
            self.ai.apply_scripted_enemy_despawn(despawn);
        }
        for spawn in &effects.scripted_enemy_spawns {
            self.ai.apply_scripted_enemy_spawn(spawn);
        }
        if let Some((kind, arg)) = effects.enemy_wake_kind {
            self.ai.apply_enemy_wake_kind(kind, arg);
        }
        let boss_events = self.ai.consume_boss_events();
        self.sim.scenario.apply_boss_events(&boss_events);
        if effects.allow_gameplay_sim {
            self.sim.input.state = *move_input;
            let _ = self
                .sim
                .update(Duration::from_secs_f32(GOLDEN_PATH_DT_60HZ));
        }
        self.last_effects = effects;
        self.ticks_elapsed += 1;
    }

    /// Drives `Prologue`, `RoomLoading`, or `DoorTransition` until `ActiveGameplay` (or a demo/FMV)
    /// is reached, loading retail room assets automatically.
    pub fn drive_connect(&mut self, max_frames: usize) -> Result<(), GoldenPathError> {
        let neutral_tick = CampaignTickInput::default();
        let neutral_move = GamepadInputState::default();
        for _ in 0..max_frames {
            match self.orch.phase {
                CampaignPhase::ActiveGameplay
                | CampaignPhase::DramaDemo { .. }
                | CampaignPhase::FmvPlayback { .. } => return Ok(()),
                _ => self.step_one(&neutral_tick, &neutral_move),
            }
        }
        Err(GoldenPathError::TransitionTimeout {
            phase: format!("{:?}", self.orch.phase),
            max_frames,
            stage_id: self.sim.scenario.current_stage,
        })
    }

    /// Steps `frames` 60 Hz frames with the given [`CampaignTickInput`].
    pub fn step_frames(&mut self, frames: usize, input: &CampaignTickInput) {
        let neutral_move = GamepadInputState::default();
        for _ in 0..frames {
            self.step_one(input, &neutral_move);
        }
    }

    /// Dismisses any active `.mes` message box.
    pub fn dismiss_active_message(&mut self) {
        let tick = CampaignTickInput {
            message_dismissed: true,
            ..Default::default()
        };
        self.step_one(&tick, &GamepadInputState::default());
    }

    /// Completes any active `.bik` FMV or `.dds` DramaDemo cleanly and drives any post-demo connect.
    pub fn finish_active_demo_or_fmv(&mut self) -> Result<(), GoldenPathError> {
        for _ in 0..16 {
            match self.orch.phase {
                CampaignPhase::FmvPlayback { .. } => {
                    let tick = CampaignTickInput {
                        fmv_finished: true,
                        ..Default::default()
                    };
                    self.step_one(&tick, &GamepadInputState::default());
                }
                CampaignPhase::DramaDemo { .. } => {
                    let tick = CampaignTickInput {
                        drama_demo_finished: true,
                        ..Default::default()
                    };
                    self.step_one(&tick, &GamepadInputState::default());
                }
                CampaignPhase::RoomLoading { .. } | CampaignPhase::DoorTransition { .. } => {
                    self.drive_connect(180)?;
                }
                _ => return Ok(()),
            }
        }
        Ok(())
    }

    /// Positions/steers James to `target_mm` with facing `yaw` and optionally presses interact.
    pub fn walk_to_and_interact(&mut self, target_mm: [f32; 3], yaw: f32, press_action: bool) {
        self.sim
            .snap_player_transform(Vec3::from_array(target_mm), yaw);
        let tick = CampaignTickInput {
            action_pressed: press_action,
            ..Default::default()
        };
        self.step_one(&tick, &GamepadInputState::default());
    }

    /// Uses inventory item `item_id` at `(pos_mm, yaw)`.
    pub fn use_item_at(&mut self, item_id: u8, pos_mm: [f32; 3], yaw: f32) {
        self.sim
            .snap_player_transform(Vec3::from_array(pos_mm), yaw);
        let tick = CampaignTickInput {
            item_use_id: item_id,
            ..Default::default()
        };
        self.step_one(&tick, &GamepadInputState::default());
    }

    /// Drives an active `StageProgramRunner` puzzle/program with a sequence of directional/action
    /// inputs until it finishes or `max_frames` elapses.
    pub fn advance_stage_program(
        &mut self,
        inputs: &[CampaignTickInput],
        max_frames: usize,
    ) -> bool {
        for idx in 0..max_frames {
            if !self.sim.scenario.prog_runner.is_running() {
                return true;
            }
            let tick = inputs.get(idx).cloned().unwrap_or_default();
            self.step_one(&tick, &GamepadInputState::default());
        }
        !self.sim.scenario.prog_runner.is_running()
    }

    /// Checks softlock invariants (`assert_no_softlock`).
    pub fn assert_no_softlock(&self) -> Result<(), GoldenPathError> {
        assert_no_softlock(&self.sim, &self.orch, self.ticks_elapsed)
    }

    /// Checks indoor darkness & `.fcl` parity.
    pub fn assert_indoor_darkness_and_fcl(
        &self,
        expected_dark: bool,
    ) -> Result<(), GoldenPathError> {
        assert_indoor_darkness_and_fcl(&self.sim, expected_dark, self.loaded_fcl.is_some())
    }

    /// Verifies that live `stage_runtime` hooks have executed cleanly (finite state, valid manifest).
    pub fn assert_hooks_active(&self) -> Result<(), GoldenPathError> {
        if self.ticks_elapsed == 0 {
            return Err(GoldenPathError::AssertionFailed(
                "assert_hooks_active called before any ticks elapsed".into(),
            ));
        }
        self.assert_no_softlock()
    }

    /// Evaluates a single [`GoldenPathAssertion`].
    pub fn eval_assertion(&self, assertion: &GoldenPathAssertion) -> Result<(), GoldenPathError> {
        evaluate_assertion(
            assertion,
            &self.sim,
            &self.orch,
            &self.ai,
            &self.last_effects,
            self.loaded_fcl.is_some(),
            self.ticks_elapsed,
        )
    }

    /// Executes a declarative sequence of [`GoldenPathAction`] steps.
    pub fn run_script(
        &mut self,
        actions: &[GoldenPathAction],
    ) -> Result<GoldenPathReport, GoldenPathError> {
        for action in actions {
            match action {
                GoldenPathAction::WalkTo {
                    target_mm,
                    arrival_radius_mm,
                    max_frames,
                } => {
                    let target = Vec3::from_array(*target_mm);
                    let mut arrived = false;
                    let neutral_tick = CampaignTickInput::default();
                    for _ in 0..*max_frames {
                        let delta = target - self.sim.scenario.player_position;
                        let horiz = Vec3::new(delta.x, 0.0, delta.z);
                        if horiz.length() <= *arrival_radius_mm {
                            arrived = true;
                            break;
                        }
                        let yaw = horiz.x.atan2(horiz.z);
                        self.sim.scenario.player_yaw = yaw;
                        let mv = GamepadInputState {
                            left_stick_y: 1.0,
                            is_running: true,
                            ..Default::default()
                        };
                        self.step_one(&neutral_tick, &mv);
                    }
                    if !arrived {
                        let dist_mm = (target - self.sim.scenario.player_position).length();
                        return Err(GoldenPathError::WalkTimeout {
                            target: *target_mm,
                            max_frames: *max_frames,
                            dist_mm,
                        });
                    }
                }
                GoldenPathAction::Interact { max_frames } => {
                    let tick = CampaignTickInput {
                        action_pressed: true,
                        ..Default::default()
                    };
                    self.step_one(&tick, &GamepadInputState::default());
                    if matches!(
                        self.orch.phase,
                        CampaignPhase::RoomLoading { .. } | CampaignPhase::DoorTransition { .. }
                    ) {
                        self.drive_connect(*max_frames)?;
                    }
                }
                GoldenPathAction::UseItem { item_id } => {
                    let tick = CampaignTickInput {
                        item_use_id: *item_id,
                        ..Default::default()
                    };
                    self.step_one(&tick, &GamepadInputState::default());
                }
                GoldenPathAction::WaitForStage {
                    stage_id,
                    max_frames,
                } => {
                    let mut matched = false;
                    for _ in 0..*max_frames {
                        if self.sim.scenario.current_stage == *stage_id
                            && matches!(self.orch.phase, CampaignPhase::ActiveGameplay)
                        {
                            matched = true;
                            break;
                        }
                        self.step_one(&CampaignTickInput::default(), &GamepadInputState::default());
                    }
                    if !matched {
                        return Err(GoldenPathError::WaitTimeout {
                            expected: format!("stage {stage_id}"),
                            max_frames: *max_frames,
                            stage_id: self.sim.scenario.current_stage,
                        });
                    }
                }
                GoldenPathAction::WaitForDemo {
                    demo_no,
                    max_frames,
                } => {
                    let mut matched = false;
                    for _ in 0..*max_frames {
                        if matches!(
                            self.orch.phase,
                            CampaignPhase::DramaDemo { demo_no: d, .. } if d == *demo_no
                        ) || self.orch.triggered_demos.contains(demo_no)
                        {
                            matched = true;
                            break;
                        }
                        self.step_one(&CampaignTickInput::default(), &GamepadInputState::default());
                    }
                    if !matched {
                        return Err(GoldenPathError::WaitTimeout {
                            expected: format!("demo {demo_no}"),
                            max_frames: *max_frames,
                            stage_id: self.sim.scenario.current_stage,
                        });
                    }
                }
                GoldenPathAction::DismissMessage => self.dismiss_active_message(),
                GoldenPathAction::FinishActiveDemoOrFmv => self.finish_active_demo_or_fmv()?,
                GoldenPathAction::StepFrames { frames } => {
                    self.step_frames(*frames, &CampaignTickInput::default());
                }
                GoldenPathAction::Assert(assertion) => self.eval_assertion(assertion)?,
            }
        }

        Ok(GoldenPathReport {
            ticks_elapsed: self.ticks_elapsed,
            final_stage_id: self.sim.scenario.current_stage,
            final_room: self.sim.scenario.current_room.clone(),
            visited_rooms: self.visited_rooms.clone(),
        })
    }
}
