//! Per-frame `PlayableMain` (`0x0020b3c0`) phase dispatch, active gameplay tick, and `connectMain`
//! room-loading outcome handling for [`CampaignOrchestrator`].

use crate::events::stages_act1::{act1_eval_bgm_control_with_demo_no, act1_stage_descriptor};
use crate::simulation::SimulationCore;
use crate::world::resolve_active_room_pickups_into;

use super::super::connect::{step_connect_pipeline, ConnectRequest, ConnectStepOutcome};
use super::super::gameplay::{
    run_active_gameplay, run_prologue, sync_outdoor_streaming, GameplayStepOutcome,
};
use super::super::io::{CampaignEffects, CampaignTickInput};
use super::super::npc_spawns::evaluate_stage_room_npcs_into;
use super::super::room_name::room_name_for_stage_pos;
use super::super::stage_props::evaluate_stage_model_props_for_room_into;
use super::super::stage_runtime::tick_stage_runtime;
use super::super::state::{CampaignPhase, ConnectStep, OverlayMenuKind};
use super::CampaignOrchestrator;

impl CampaignOrchestrator {
    /// Advances the unified campaign loop by one frame (`PlayableMain` `0x0020b3c0`), writing
    /// per-frame side effects into caller-owned `effects` (preserving `Vec` capacities across ticks).
    pub fn step_into(
        &mut self,
        sim: &mut SimulationCore,
        input: &CampaignTickInput,
        dt_sec: f32,
        effects: &mut CampaignEffects,
    ) {
        self.fade.tick(dt_sec);
        effects.load_room = None;
        effects.start_drama_demo = None;
        effects.start_fmv = None;
        effects.show_loading_screen = None;
        effects.hide_loading_screen = false;
        effects.fade_alpha = self.fade.black_alpha();
        effects.sound_effects.clear();
        effects.looping_se_starts.clear();
        effects.looping_se_volumes.clear();
        effects.stop_sound_effects.clear();
        effects.positional_sounds.clear();
        effects.stage_positional_sounds.clear();
        effects.updated_positional_sounds.clear();
        effects.stop_all_stage_ambient_se = false;
        effects.bgm_stage_id = None;
        effects.bgm_control_mask = None;
        effects.outdoor_plan = None;
        effects.common_message = None;
        effects.stage_message = None;
        effects.clear_message = false;
        effects.return_to_title = false;
        effects.active_room_pickups.clear();
        effects.active_npcs.clear();
        effects.active_stage_props.clear();
        effects.map_visibility_filter = None;
        effects.active_stage_models.clear();
        effects.room_fake_spot = None;
        effects.maria_connect_sync = None;
        effects.boat_state = None;
        effects.allow_gameplay_sim = false;

        match &mut self.phase {
            CampaignPhase::ActiveGameplay => {
                self.step_active_gameplay(sim, input, dt_sec, effects);
            }
            &mut CampaignPhase::OverlayMenu(kind) => {
                if kind.advances_game_timer() && dt_sec > 0.0 {
                    self.play_time_secs += f64::from(dt_sec);
                }
                if kind == OverlayMenuKind::Inventory && input.item_use_id != 0 {
                    // `SLUS_202.28` `event_item_use` (`0x001d3840`) / `combine_item_use` (`0x001d38d0`):
                    // using an item from Inventory returns to `ActiveGameplay` and evaluates the
                    // queued `item_use_id` against the current stage's `Event_List`.
                    self.phase = CampaignPhase::ActiveGameplay;
                    self.step_active_gameplay(sim, input, dt_sec, effects);
                } else if input.overlay_toggle == Some(kind) || input.cancel_pressed {
                    if kind == OverlayMenuKind::Save {
                        self.active_save_point_name_id = None;
                    }
                    self.phase = CampaignPhase::ActiveGameplay;
                }
            }
            CampaignPhase::GameOverFadeOut => {
                self.player_locked = true;
                effects.allow_gameplay_sim = true;
                effects.fade_alpha = self.fade.black_alpha();
                if self.fade.is_fully_black() {
                    self.phase = CampaignPhase::GameOver;
                }
            }
            CampaignPhase::GameOver => {
                if input.gameover_finished || input.confirm_terminal_exit || input.action_pressed {
                    effects.return_to_title = true;
                }
            }
            CampaignPhase::EndingCredits {
                showing_results, ..
            } => {
                if input.confirm_terminal_exit || input.action_pressed {
                    if !*showing_results {
                        *showing_results = true;
                    } else {
                        effects.return_to_title = true;
                    }
                }
            }
            &mut CampaignPhase::DramaDemo {
                demo_no,
                post_pos,
                post_yaw,
                restore_policy,
                chain_cursor,
            } => {
                self.step_drama_demo(
                    sim,
                    input,
                    demo_no,
                    post_pos,
                    post_yaw,
                    restore_policy,
                    chain_cursor,
                    effects,
                );
            }
            CampaignPhase::FmvPlayback { .. } => {
                self.step_fmv_playback(sim, input, effects);
            }
            CampaignPhase::Prologue { .. } => {
                if let CampaignPhase::Prologue {
                    scenario,
                    action_difficulty,
                    riddle_difficulty,
                    clear_data,
                    rng_seed,
                } = std::mem::replace(&mut self.phase, CampaignPhase::ActiveGameplay)
                {
                    self.phase = run_prologue(
                        sim,
                        &mut self.event_engine,
                        &mut self.outdoor_streamer,
                        &mut self.fade,
                        scenario,
                        action_difficulty,
                        riddle_difficulty,
                        clear_data,
                        rng_seed,
                    );
                }
            }
            CampaignPhase::RoomLoading { .. } => {
                if let CampaignPhase::RoomLoading {
                    target,
                    connect_step,
                    assets_ready,
                } = std::mem::replace(&mut self.phase, CampaignPhase::ActiveGameplay)
                {
                    let req = ConnectRequest {
                        target_stage: target.stage_id,
                        room_override: target.room_override.as_deref(),
                        spawn_pos: target.spawn_pos,
                        spawn_yaw: target.spawn_yaw,
                        is_connected_stage: target.is_connected_stage,
                        show_loading_screen: target.show_loading_screen,
                        door_command: None,
                        prefer_sh2ee: input.prefer_sh2ee,
                    };
                    let outcome = step_connect_pipeline(
                        sim,
                        &mut self.event_engine,
                        &mut self.horror_triggers,
                        &mut self.stage_audio,
                        &mut self.rng,
                        &mut self.fade,
                        &mut self.active_manifest,
                        &self.triggered_demos,
                        self.delayed_fade_in_fix,
                        connect_step,
                        assets_ready,
                        target.show_loading_screen,
                        &req,
                        effects,
                    );
                    self.finish_connect_outcome(outcome, effects, |next_step, _| {
                        CampaignPhase::RoomLoading {
                            target,
                            connect_step: next_step,
                            assets_ready,
                        }
                    });
                }
            }
            CampaignPhase::DoorTransition {
                fade_out_complete, ..
            } => {
                if !*fade_out_complete && self.fade.is_fully_black() {
                    *fade_out_complete = true;
                }
                if *fade_out_complete {
                    if let CampaignPhase::DoorTransition {
                        command,
                        resolved_room,
                        connect_step,
                        fade_out_complete,
                        assets_ready,
                        loading_screen_active,
                    } = std::mem::replace(&mut self.phase, CampaignPhase::ActiveGameplay)
                    {
                        let target_stage = if command.dest_stage != 0 {
                            command.dest_stage as u16
                        } else {
                            sim.scenario.current_stage
                        };
                        let is_inter_stage =
                            command.dest_stage != 0 && target_stage != sim.scenario.current_stage;
                        let req = ConnectRequest {
                            target_stage,
                            room_override: Some(&resolved_room),
                            spawn_pos: command.dest_pos,
                            spawn_yaw: command.dest_rot_y,
                            is_connected_stage: command.is_connected_stage,
                            show_loading_screen: is_inter_stage,
                            door_command: Some(command),
                            prefer_sh2ee: input.prefer_sh2ee,
                        };
                        let outcome = step_connect_pipeline(
                            sim,
                            &mut self.event_engine,
                            &mut self.horror_triggers,
                            &mut self.stage_audio,
                            &mut self.rng,
                            &mut self.fade,
                            &mut self.active_manifest,
                            &self.triggered_demos,
                            self.delayed_fade_in_fix,
                            connect_step,
                            assets_ready,
                            loading_screen_active,
                            &req,
                            effects,
                        );
                        self.finish_connect_outcome(outcome, effects, |next_step, ls_active| {
                            CampaignPhase::DoorTransition {
                                command,
                                resolved_room,
                                connect_step: next_step,
                                fade_out_complete,
                                assets_ready,
                                loading_screen_active: ls_active,
                            }
                        });
                    }
                }
            }
        }

        // Keep outdoor `LoadBg` multi-tile streaming active during `DramaDemo` and `FmvPlayback`
        // (`SLUS_202.28` `GameMain` `0x0020a860` `loadBgCommon_SetInfo` + `PlayableMain` `0x0020b3c0`
        // case `4` `gamemain.c:467` & case `0xe` `gamemain.c:606` `LoadBgSync(0, 1)`; `sh2pc.exe`
        // `FUN_00402d00` `0x00402d00` + `FUN_00514420`), so surrounding outdoor tiles (e.g. `ca10`/`ca11`/`ca13`/`ca14`
        // around the Stage 4 Graveyard `(0, 0)` corner during `hakaba.bik` -> `haka_agl` / `haka_agl_h`
        // / `haka_agl_i`) stream in and stay resident throughout cutscene playback (`SH2-196`).
        if matches!(
            self.phase,
            CampaignPhase::DramaDemo { .. } | CampaignPhase::FmvPlayback { .. }
        ) {
            sync_outdoor_streaming(sim, &mut self.outdoor_streamer, input.prefer_sh2ee, effects);
        }

        if let Some(desc) = act1_stage_descriptor(sim.scenario.current_stage as u8) {
            let (demo_active, active_demo_no) = match self.phase {
                CampaignPhase::DramaDemo { demo_no, .. } => (true, Some(demo_no)),
                _ => (false, None),
            };
            effects.bgm_control_mask = Some(act1_eval_bgm_control_with_demo_no(
                desc.stage_id,
                &sim.scenario.flags,
                0,
                demo_active,
                active_demo_no,
            ));
        }

        // Keep stage-resident NPCs (`EvRoomInit` `CharaSet` `0x0048f810`), `Model_List` props
        // (`ConnectCharaWorkAdminOut` `0x001cafe0`), and uncollected room pickups resident across
        // in-stage `DramaDemo`, `FmvPlayback`, `OverlayMenu`, `GameOverFadeOut`, and same-stage
        // `DoorTransition` / `RoomLoading` (`SLUS_202.28` `PlayableMain` `0x0020b3c0`). Evicting
        // them on cutscene/menu entry forced a 1–2 s synchronous main-thread disk reload of 4K PBR
        // models right on the final cutscene frame (`SH2-233`).
        let keep_stage_assets_resident = match self.phase {
            CampaignPhase::ActiveGameplay
            | CampaignPhase::OverlayMenu(_)
            | CampaignPhase::DramaDemo { .. }
            | CampaignPhase::FmvPlayback { .. }
            | CampaignPhase::GameOverFadeOut => true,
            CampaignPhase::DoorTransition {
                ref command,
                fade_out_complete,
                ..
            } => {
                !fade_out_complete
                    || command.dest_stage == 0
                    || u16::from(command.dest_stage) == sim.scenario.current_stage
            }
            CampaignPhase::RoomLoading { ref target, .. } => {
                target.stage_id == sim.scenario.current_stage
                    && self
                        .active_manifest
                        .as_ref()
                        .is_some_and(|m| m.stage_id == target.stage_id)
            }
            CampaignPhase::Prologue { .. }
            | CampaignPhase::GameOver
            | CampaignPhase::EndingCredits { .. } => false,
        };
        if keep_stage_assets_resident {
            evaluate_stage_room_npcs_into(
                sim.scenario.current_stage,
                &sim.scenario.flags,
                &mut effects.active_npcs,
            );
            let current_room_name = if crate::world::outdoor_grid::OutdoorArea::from_stage_id(
                sim.scenario.current_stage,
            )
            .is_none()
            {
                Some(room_name_for_stage_pos(
                    sim.scenario.current_stage,
                    sim.scenario.player_position.to_array(),
                ))
            } else {
                None
            };
            evaluate_stage_model_props_for_room_into(
                sim.scenario.current_stage,
                &sim.scenario.flags,
                current_room_name,
                &mut effects.active_stage_props,
            );
            if let Some(ref manifest) = self.active_manifest {
                if manifest.stage_id == sim.scenario.current_stage {
                    resolve_active_room_pickups_into(
                        &manifest.room_pickups,
                        &sim.scenario.flags,
                        sim.scenario.action_difficulty,
                        manifest.is_outdoor,
                        sim.scenario.player_position.to_array(),
                        &mut effects.active_room_pickups,
                    );
                }
            }
            // Stage 38 Toluca Lake rowboat render/lifecycle sync (`sh2pc.exe` `0x0057e5d0`/`0x0057db50`/`0x0057dc70`).
            let boat_phase = super::super::boat_state::CampaignBoatTracker::evaluate_phase(
                sim.scenario.current_stage,
                &sim.scenario.flags,
            );
            match boat_phase {
                super::super::boat_state::CampaignBoatPhase::Inactive => {
                    self.boat_tracker.reset();
                }
                super::super::boat_state::CampaignBoatPhase::ParkedAtPier => {
                    self.boat_tracker.rowing_initialized = false;
                    effects.boat_state = Some(super::super::boat_state::CampaignBoatRenderState {
                        phase: boat_phase,
                        position_mm: super::super::boat_state::LAKE_BOAT_PIER_PARKED_POS_MM,
                        yaw_rad: super::super::boat_state::LAKE_BOAT_PIER_PARKED_YAW_RAD,
                        pitch_rad: 0.0,
                        roll_rad: 0.0,
                    });
                }
                super::super::boat_state::CampaignBoatPhase::Rowing => {
                    if !self.boat_tracker.rowing_initialized {
                        self.boat_tracker.rowing_initialized = true;
                        let start_pos = glam::Vec3::from_array(
                            super::super::boat_state::LAKE_BOAT_ROW_START_POS_MM,
                        );
                        let start_yaw = super::super::boat_state::LAKE_BOAT_ROW_START_YAW_RAD;
                        if sim.rowboat.position == glam::Vec3::ZERO {
                            sim.rowboat = crate::boat::RowboatController::new(start_pos, start_yaw);
                        }
                    }
                    effects.boat_state = Some(super::super::boat_state::CampaignBoatRenderState {
                        phase: boat_phase,
                        position_mm: sim.rowboat.position.to_array(),
                        yaw_rad: sim.rowboat.yaw,
                        pitch_rad: sim.rowboat.pitch,
                        roll_rad: sim.rowboat.roll,
                    });
                }
                super::super::boat_state::CampaignBoatPhase::ParkedAtHotelDock => {
                    self.boat_tracker.rowing_initialized = false;
                    effects.boat_state = Some(super::super::boat_state::CampaignBoatRenderState {
                        phase: boat_phase,
                        position_mm: super::super::boat_state::LAKE_BOAT_HOTEL_PARKED_POS_MM,
                        yaw_rad: super::super::boat_state::LAKE_BOAT_HOTEL_PARKED_YAW_RAD,
                        pitch_rad: 0.0,
                        roll_rad: 0.0,
                    });
                }
            }
        }

        effects.fade_alpha = self.fade.black_alpha();
    }

    fn step_active_gameplay(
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
            // / `0x0051d280`) and unconditionally lock `ModernCameraRig` (Classic, OTS, or FPS) onto
            // the scripted shot until `vcReturnPreAutoCamWork` (`0x00195ea0` / `0x0051d520`)
            // restores gameplay camera control (`SH2-212`).
            if self.event_camera.script_camera.is_overriding() {
                let is_warp = (self.event_camera.script_camera.vc_flags
                    & crate::event_camera::VC_ALL_WARP_FLAGS)
                    != 0;
                self.event_camera
                    .script_camera
                    .apply_tick(&mut sim.camera, dt_sec);
                sim.sync_scripted_event_camera(Some((sim.camera.curr_snapshot, is_warp)), false);
            } else {
                sim.sync_scripted_event_camera(None, true);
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

    fn finish_connect_outcome<F>(
        &mut self,
        outcome: ConnectStepOutcome,
        effects: &mut CampaignEffects,
        make_continue: F,
    ) where
        F: FnOnce(ConnectStep, bool) -> CampaignPhase,
    {
        match outcome {
            ConnectStepOutcome::Continue {
                next_step,
                loading_screen_active,
            } => {
                self.phase = make_continue(next_step, loading_screen_active);
            }
            ConnectStepOutcome::StartDemo(demo) => {
                self.start_drama_demo(demo, effects);
            }
            ConnectStepOutcome::StartFmv(fmv) => {
                self.start_fmv(fmv, effects);
            }
            ConnectStepOutcome::StartEnding(stage) => {
                self.trigger_ending(stage);
            }
            ConnectStepOutcome::EnterGameplay => {
                self.player_locked = false;
                self.phase = CampaignPhase::ActiveGameplay;
                effects.allow_gameplay_sim = true;
            }
        }
    }
}
