//! Active-gameplay frame orchestration, stage runtime stepping, and scripted/event camera handoff.

use crate::simulation::SimulationCore;

use super::super::super::gameplay::{run_active_gameplay, GameplayStepOutcome};
use super::super::super::io::{CampaignEffects, CampaignTickInput};
use super::super::super::room_name::room_name_for_stage_pos;
use super::super::super::stage_runtime::tick_stage_runtime;
use super::super::super::state::{CampaignPhase, OverlayMenuKind};
use super::super::CampaignOrchestrator;

impl CampaignOrchestrator {
    /// Steps `CampaignPhase::ActiveGameplay`, including stage audio/runtime, scripted event
    /// camera overrides, `.cam` `RoadType::Event` / warp `Effect` handoffs, and phase outcomes.
    pub(super) fn step_active_gameplay(
        &mut self,
        sim: &mut SimulationCore,
        input: &CampaignTickInput,
        dt_sec: f32,
        effects: &mut CampaignEffects,
    ) {
        let outcome = run_active_gameplay(
            sim,
            &mut self.event_engine,
            &mut self.event_camera,
            &mut self.outdoor_streamer,
            &mut self.fade,
            &mut self.cutaway_fade,
            &mut self.play_time_secs,
            &mut self.player_locked,
            &mut self.scratch_stage_items,
            &mut self.cached_stage_items_id,
            input,
            dt_sec,
            effects,
        );
        if matches!(outcome, GameplayStepOutcome::Continue) {
            let mut numeric_room = room_name_for_stage_pos(
                sim.scenario.current_stage,
                sim.scenario.player_position.to_array(),
            );
            if numeric_room == 0 {
                numeric_room =
                    crate::fog::room_id_from_stage_code(&sim.scenario.current_room) as u16;
            }
            let stage_all_time = self.stage_audio.tick_all_time_full(
                sim.scenario.current_stage,
                numeric_room,
                sim.scenario.player_position.to_array(),
                sim.scenario.player_yaw,
                sim.locomotion.speed_mps,
                dt_sec,
                false,
                &input.active_stage_se_ids,
                &mut sim.scenario.flags,
                &mut self.horror_triggers,
                &mut self.rng,
                effects,
            );
            tick_stage_runtime(
                sim,
                &mut self.stage_parts,
                &mut self.stage_models,
                sim.scenario.current_stage,
                numeric_room,
                dt_sec,
                input.enable_sh2ee_world_fixes,
                &stage_all_time.model_states,
                &stage_all_time.collision_commands,
                effects,
            );
            if let Some(cmd) = stage_all_time.camera_override {
                let pos = sim.scenario.player_position;
                let yaw = sim.scenario.player_yaw;
                self.event_camera
                    .apply_stage_override(cmd, &mut sim.camera, pos, yaw);
            }
            if let Some(lake_cam_cmd) = self.boat_tracker.tick_hotel_pier_camera(
                sim.scenario.current_stage,
                sim.scenario.player_position.to_array(),
                &sim.scenario.flags,
            ) {
                let pos = sim.scenario.player_position;
                let yaw = sim.scenario.player_yaw;
                self.event_camera
                    .apply_stage_override(lake_cam_cmd, &mut sim.camera, pos, yaw);
            }
            // Step active scripted event camera overrides (`vcSetEventCamParamRefView` `0x0019db10`
            // / `0x0051d280`) and `.cam` `RoadType::Event` / warp `RoadType::Effect` cuts
            // (`vcRetRoadUsePriority` `0x00197a10` / `0x0051a500`), unconditionally locking
            // `ModernCameraRig` (Classic, OTS, or FPS) onto the authored shot until release
            // (`vcReturnPreAutoCamWork` `0x00195ea0` / `0x0051d520`, `SH2-212`, `SH2-260`).
            if self.event_camera.script_camera.is_overriding() {
                let is_warp = (self.event_camera.script_camera.vc_flags
                    & crate::event_camera::VC_ALL_WARP_FLAGS)
                    != 0;
                self.event_camera
                    .script_camera
                    .apply_tick(&mut sim.camera, dt_sec);
                if self.event_camera.script_camera.overrides_modern_camera() {
                    sim.cam_event_road_locked = false;
                    sim.sync_scripted_event_camera(
                        Some((sim.camera.curr_snapshot, is_warp)),
                        false,
                    );
                } else if let Some(road_is_warp) = sim.camera.active_event_road_handoff() {
                    sim.cam_event_road_locked = true;
                    sim.sync_scripted_event_camera(
                        Some((sim.camera.curr_snapshot, road_is_warp)),
                        false,
                    );
                } else {
                    let hard_restore = !sim.cam_event_road_locked;
                    sim.cam_event_road_locked = false;
                    sim.sync_scripted_event_camera(None, hard_restore);
                }
            } else if let Some(is_warp) = sim.camera.active_event_road_handoff() {
                sim.cam_event_road_locked = true;
                sim.sync_scripted_event_camera(Some((sim.camera.curr_snapshot, is_warp)), false);
            } else {
                let hard_restore = !sim.cam_event_road_locked;
                sim.cam_event_road_locked = false;
                sim.sync_scripted_event_camera(None, hard_restore);
            }
        }
        effects.fade_alpha = self.fade.black_alpha();
        match outcome {
            GameplayStepOutcome::Continue => {}
            GameplayStepOutcome::EnterGameOver => {
                self.phase = CampaignPhase::GameOverFadeOut;
                effects.allow_gameplay_sim = true;
            }
            GameplayStepOutcome::OpenOverlay(kind) => {
                self.active_save_point_name_id = None;
                self.phase = CampaignPhase::OverlayMenu(kind);
            }
            GameplayStepOutcome::OpenSavePoint(save_point_name_id) => {
                self.active_save_point_name_id = Some(save_point_name_id);
                self.phase = CampaignPhase::OverlayMenu(OverlayMenuKind::Save);
            }
            GameplayStepOutcome::RequestTransition {
                current_stage,
                command,
            } => {
                self.request_transition(current_stage, command, None);
            }
            GameplayStepOutcome::StartDemo(trigger) => {
                self.start_drama_demo(trigger, effects);
            }
            GameplayStepOutcome::TriggerEnding(ending_stage) => {
                self.trigger_ending(ending_stage);
            }
        }
    }
}
