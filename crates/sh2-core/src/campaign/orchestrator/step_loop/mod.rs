//! Per-frame `PlayableMain` (`0x0020b3c0`) phase dispatch and `connectMain` outcome handling
//! for [`CampaignOrchestrator`].

mod active_gameplay;
mod stage_assets;

use crate::events::stages_act1::{act1_eval_bgm_control_with_demo_no, act1_stage_descriptor};
use crate::simulation::SimulationCore;

use super::super::connect::{step_connect_pipeline, ConnectRequest, ConnectStepOutcome};
use super::super::gameplay::{run_prologue, sync_outdoor_streaming};
use super::super::io::{CampaignEffects, CampaignTickInput};
use super::super::state::{
    CampaignPhase, ConnectStep, FadeColor, OverlayMenuKind, SAVE_EXIT_FADE_OUT_BLACK_DURATION_SECS,
    SAVE_FADE_IN_RED_DURATION_SECS, SAVE_RETURN_FADE_IN_BLACK_DURATION_SECS,
};
use super::CampaignOrchestrator;

impl CampaignOrchestrator {
    /// Begins the retail Save UI exit fade-out (`sh2pc.exe` `FUN_00453d60` `0x00453d60` case
    /// `0xf`: `FUN_004eeab0(1, 1.5f)` black fade-out) before returning to
    /// [`CampaignPhase::ActiveGameplay`] with `EventExecSave` step `6`'s `1.2s` black fade-in.
    pub fn begin_save_menu_exit(&mut self) {
        self.player_locked = true;
        self.fade
            .start_fade_out_colored(FadeColor::Black, SAVE_EXIT_FADE_OUT_BLACK_DURATION_SECS);
        self.phase = CampaignPhase::SaveMenuFadeOut;
    }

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
        effects.adxt_looping_se_starts.clear();
        effects.adxt_looping_se_volumes.clear();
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
                        if self.fade.is_fully_clear() {
                            self.begin_save_menu_exit();
                        }
                    } else {
                        if kind == OverlayMenuKind::Map {
                            self.active_program_map_id = None;
                        }
                        self.phase = CampaignPhase::ActiveGameplay;
                    }
                }
            }
            CampaignPhase::SavePointFadeOut { .. } => {
                self.player_locked = true;
                effects.fade_alpha = self.fade.black_alpha();
                if self.fade.is_fully_black() {
                    // `SLUS_202.28` `mcSaveMenu` case `1` (`0x00242c70`) / `sh2pc.exe`
                    // `FUN_00453d60` (`0x00453d60`): reveal Save UI with `1.5s` pure-red
                    // fade-in (`0xc`, `0xFFFF0000`).
                    self.fade.start_fade_in_colored(
                        FadeColor::Red,
                        SAVE_FADE_IN_RED_DURATION_SECS,
                        false,
                    );
                    effects.fade_alpha = self.fade.black_alpha();
                    self.phase = CampaignPhase::OverlayMenu(OverlayMenuKind::Save);
                }
            }
            CampaignPhase::SaveMenuFadeOut => {
                self.player_locked = true;
                effects.fade_alpha = self.fade.black_alpha();
                if self.fade.is_fully_black() {
                    // `SLUS_202.28` `EventExecSave` step `6` (`0x001aab10`) / `sh2pc.exe`
                    // `FUN_0048c1d0` (`0x0048c1d0`): `FUN_004eeab0(4, 0.0)` (`1.2s` black
                    // fade-in back to gameplay) and unlock player control (`SCNowPlayableEventSwitch`).
                    // Unlocking here also ensures `ev_prog`-driven save points (e.g., Stage 4 Well
                    // `0x0059f2b0`, which finishes `prog_runner` before `OpenSavePoint(2)`) never
                    // remain soft-locked after returning to `ActiveGameplay` (`SH2-317`).
                    self.active_save_point_name_id = None;
                    self.player_locked = false;
                    self.fade.start_fade_in_colored(
                        FadeColor::Black,
                        SAVE_RETURN_FADE_IN_BLACK_DURATION_SECS,
                        self.delayed_fade_in_fix,
                    );
                    effects.fade_alpha = self.fade.black_alpha();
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
                        &mut self.event_camera,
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
                            &mut self.event_camera,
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
        // `FUN_00402d00` `0x00402d00` + `FUN_00514420`).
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

        self.sync_resident_stage_assets(
            sim,
            input.enable_sh2ee_world_fixes,
            input.drama_demo_frame,
            effects,
        );
        effects.fade_alpha = self.fade.black_alpha();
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
            ConnectStepOutcome::EnterGameplay => {
                self.player_locked = false;
                self.phase = CampaignPhase::ActiveGameplay;
                effects.allow_gameplay_sim = true;
            }
        }
    }

    /// Advances only the screen-fade timer while the Red Square Save UI is open or exiting,
    /// without stepping 3D gameplay or emitting [`CampaignEffects`] (`SH2-335`, preserving
    /// `SH2-210` resident NPC/prop caches).
    ///
    /// # Ground Truth
    /// - `SLUS_202.28` `mcSaveMenu` (`0x00242c70`, `MC/mc_menu.c:85, 110, 449, 745-762`) &
    ///   `mcMenuControl` (`0x00244710`, `MC/mc_menu.c:757`): ticks the `1.5s` pure-red fade-in
    ///   (`0xc`, `0x3fc00000`) and exit fade-out every frame while 3D gameplay is frozen.
    ///   Prototype-vs-retail drift: `SLUS_202.28` `mcMenuControl` used `2.0f` (`0x40000000`) for
    ///   the exit fade-out, whereas retail PC `sh2pc.exe` `FUN_00453d60` (`0x00453d60`, case `0xf`)
    ///   retuned it to `1.5f` (`1.5s`).
    /// - `sh2pc.exe` `FUN_00453d60` (`0x00453d60`, `sh2pc_00450000.c:2545, 2551-2561`): waits for
    ///   `FUN_004eecb0() != 0` (fade complete) before dispatching `FUN_0044fcc0()` input.
    /// - `SLUS_202.28` `EventExecSave` step `6` (`0x001aab10`) / `sh2pc.exe` `FUN_0048c1d0`
    ///   (`0x0048c1d0`): once exit fade-out reaches black, clears `active_save_point_name_id`,
    ///   unlocks player control, starts the `1.2s` black return fade-in
    ///   (`SAVE_RETURN_FADE_IN_BLACK_DURATION_SECS`), and returns to [`CampaignPhase::ActiveGameplay`].
    pub fn tick_save_menu_fade(&mut self, dt_sec: f32) {
        if dt_sec <= 0.0
            || !matches!(
                self.phase,
                CampaignPhase::OverlayMenu(OverlayMenuKind::Save) | CampaignPhase::SaveMenuFadeOut
            )
        {
            return;
        }
        self.fade.tick(dt_sec);
        if self.phase == CampaignPhase::SaveMenuFadeOut && self.fade.is_fully_black() {
            self.active_save_point_name_id = None;
            self.player_locked = false;
            self.fade.start_fade_in_colored(
                FadeColor::Black,
                SAVE_RETURN_FADE_IN_BLACK_DURATION_SECS,
                self.delayed_fade_in_fix,
            );
            self.phase = CampaignPhase::ActiveGameplay;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{ActionDifficulty, OutdoorStreamingMode, RiddleDifficulty};
    use crate::scenario::ScenarioKind;

    fn test_orchestrator() -> CampaignOrchestrator {
        CampaignOrchestrator::new_game(
            ScenarioKind::LetterFromSilentHeaven,
            ActionDifficulty::Normal,
            RiddleDifficulty::Normal,
            OutdoorStreamingMode::default(),
            false,
        )
    }

    #[test]
    fn sh2_335_tick_save_menu_fade_completes_red_fade_in_and_black_exit_fade_out() {
        let mut orch = test_orchestrator();
        orch.phase = CampaignPhase::OverlayMenu(OverlayMenuKind::Save);
        orch.fade
            .start_fade_in_colored(FadeColor::Red, SAVE_FADE_IN_RED_DURATION_SECS, false);
        assert!(!orch.fade.is_fully_clear());
        assert_eq!(orch.fade.rgb_u8(), [255, 0, 0]);

        // Zero/negative dt is a no-op.
        let alpha_before = orch.fade.black_alpha();
        orch.tick_save_menu_fade(0.0);
        assert_eq!(orch.fade.black_alpha(), alpha_before);

        // Advance 1.5s red fade-in to completion in 60 Hz steps.
        for _ in 0..95 {
            orch.tick_save_menu_fade(1.0 / 60.0);
        }
        assert!(
            orch.fade.is_fully_clear(),
            "1.5s red fade-in must clear so Save UI input unlocks"
        );
        assert_eq!(
            orch.phase,
            CampaignPhase::OverlayMenu(OverlayMenuKind::Save)
        );

        // Begin exit fade-out (`SaveMenuFadeOut`) and verify it reaches `ActiveGameplay`
        // with `player_locked = false` and starts the 1.2s black return fade-in.
        orch.active_save_point_name_id = Some(2);
        orch.player_locked = true;
        orch.begin_save_menu_exit();
        assert_eq!(orch.phase, CampaignPhase::SaveMenuFadeOut);

        for _ in 0..95 {
            orch.tick_save_menu_fade(1.0 / 60.0);
        }
        assert_eq!(orch.phase, CampaignPhase::ActiveGameplay);
        assert!(!orch.player_locked);
        assert_eq!(orch.active_save_point_name_id, None);
        assert_eq!(orch.fade.rgb_u8(), [0, 0, 0]);
        assert!(!orch.fade.is_fully_clear());
    }

    #[test]
    fn sh2_335_tick_save_menu_fade_is_noop_outside_save_phases() {
        let mut orch = test_orchestrator();
        orch.phase = CampaignPhase::ActiveGameplay;
        orch.fade
            .start_fade_in_colored(FadeColor::Black, 1.2, false);
        let alpha_before = orch.fade.black_alpha();
        orch.tick_save_menu_fade(0.5);
        assert_eq!(orch.fade.black_alpha(), alpha_before);
    }
}
