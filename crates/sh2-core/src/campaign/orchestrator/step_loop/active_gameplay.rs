//! Active-gameplay frame orchestration, stage runtime stepping, and scripted/event camera handoff.

use crate::simulation::SimulationCore;

use super::super::super::gameplay::{run_active_gameplay, GameplayStepOutcome};
use super::super::super::io::{CampaignEffects, CampaignTickInput};
use super::super::super::room_name::room_name_for_stage_pos;
use super::super::super::stage_runtime::tick_stage_runtime;
use super::super::super::state::{
    CampaignPhase, FadeColor, OverlayMenuKind, SAVE_FADE_OUT_RED_DURATION_SECS,
};
use super::super::CampaignOrchestrator;

impl CampaignOrchestrator {
    /// Steps `CampaignPhase::ActiveGameplay`, including stage audio/runtime, scripted event
    /// camera overrides, `.cam` `RoadType::Event` / warp `Effect` handoffs, and phase outcomes.
    ///
    /// Returns `true` iff `tick_stage_runtime` ran during this frame.
    pub(super) fn step_active_gameplay(
        &mut self,
        sim: &mut SimulationCore,
        input: &CampaignTickInput,
        dt_sec: f32,
        effects: &mut CampaignEffects,
    ) -> bool {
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
        let stage_runtime_ran = matches!(outcome, GameplayStepOutcome::Continue);
        if stage_runtime_ran {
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
                } else {
                    sync_soft_event_road_or_release(sim);
                }
            } else {
                sync_soft_event_road_or_release(sim);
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
                self.active_program_map_id = None;
                self.phase = CampaignPhase::OverlayMenu(kind);
            }
            GameplayStepOutcome::OpenProgramMap(map_id) => {
                // `sh2pc.exe` `FUN_0049c580` (`0x0049c580`) + `FUN_0049e060` (`0x0049e060`):
                // Stage program requested opening Area Map sheet `map_id` (e.g., Stage 2
                // `ev_prog[4]` `0x005a1830` opening South Vale East `map_id = 2`).
                self.active_save_point_name_id = None;
                self.active_program_map_id = Some(map_id);
                self.phase = CampaignPhase::OverlayMenu(OverlayMenuKind::Map);
            }
            GameplayStepOutcome::OpenSavePoint(save_point_name_id) => {
                // `SLUS_202.28` `EventExecSave` step `7` (`0x001aab10`) / `sh2pc.exe`
                // `FUN_0048c1d0` (`0x0048c1d0`): start `1.2s` pure-red fade-out (`0xb`,
                // `0xFFFF0000`) before revealing the Save UI with a `1.5s` red fade-in (`0xc`).
                self.active_save_point_name_id = Some(save_point_name_id);
                self.player_locked = true;
                self.fade
                    .start_fade_out_colored(FadeColor::Red, SAVE_FADE_OUT_RED_DURATION_SECS);
                effects.fade_alpha = self.fade.black_alpha();
                self.phase = CampaignPhase::SavePointFadeOut { save_point_name_id };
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
        stage_runtime_ran
    }
}

/// Applies soft `.cam` `RoadType::Event` / warp `Effect` handoff unless overridden by `V`/`R3`
/// for the current road index, or releases any active event-road lock (`SH2-451`).
fn sync_soft_event_road_or_release(sim: &mut SimulationCore) {
    if let Some((road_idx, road_is_warp)) = sim.camera.active_event_road_handoff_with_index() {
        if sim
            .modern_camera
            .overridden_event_road_index
            .is_some_and(|ov| ov != road_idx)
        {
            sim.modern_camera.overridden_event_road_index = None;
        }
        if sim.modern_camera.overridden_event_road_index == Some(road_idx) {
            sim.cam_event_road_locked = false;
        } else {
            sim.cam_event_road_locked = true;
            sim.modern_camera.sync_soft_cam_road_handoff(
                road_idx,
                (sim.camera.curr_snapshot, road_is_warp),
                false,
            );
        }
    } else {
        sim.modern_camera.overridden_event_road_index = None;
        let hard_restore = !sim.cam_event_road_locked;
        sim.cam_event_road_locked = false;
        sim.sync_scripted_event_camera(None, hard_restore);
    }
}
