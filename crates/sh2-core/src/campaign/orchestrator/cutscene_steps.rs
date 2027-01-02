//! `DramaDemo` (`.dds`) and `FmvPlayback` (`.bik`) phase ticking and post-cutscene handoff
//! helpers for [`CampaignOrchestrator`].

use crate::cutscene::{
    closet_cutscene_exit_camera_fov, find_drama_demo_for_stage, resolve_closet_post_cutscene_spawn,
    sequence_chain_for_stage_demo, CutsceneSequenceStep, CS_APT_RPT_CLOSET_DEMO_NO,
};
use crate::event_camera::PostSequenceRestorePolicy;
use crate::events::engine::StageTransitionCommand;
use crate::events::is_connected_stage_pair;
use crate::simulation::SimulationCore;

use super::super::cutscene_handoff::{
    apply_post_cutscene_handoff, apply_post_demo_stage_effects,
    apply_post_demo_stage_flags_with_rng, build_fmv_trigger_from_chain, ending_stage_for_demo_no,
    tick_demo_stage_hooks, DramaDemoTrigger, FmvTrigger, AUTO_STAGE_DEMO_RULES,
    STG22_GO_TO_URA_B_DEMO_NO, STG22_GO_TO_URA_B_POST_POS_MM, STG22_GO_TO_URA_B_POST_YAW_RAD,
    STG22_GO_TO_URA_B_ROOM_ID,
};
use super::super::io::{CampaignEffects, CampaignTickInput, ScriptedEnemyDespawn};
use super::super::state::{CampaignPhase, FmvExitState, ScreenFadeState, PS2_DEFAULT_FADE_SPEED};
use super::CampaignOrchestrator;

impl CampaignOrchestrator {
    #[allow(clippy::too_many_arguments)]
    pub(super) fn step_drama_demo(
        &mut self,
        sim: &mut SimulationCore,
        input: &CampaignTickInput,
        demo_no: u32,
        post_pos: Option<[f32; 3]>,
        post_yaw: Option<f32>,
        restore_policy: PostSequenceRestorePolicy,
        chain_cursor: usize,
        effects: &mut CampaignEffects,
    ) {
        tick_demo_stage_hooks(
            sim.scenario.current_stage,
            demo_no,
            input.drama_demo_frame,
            &mut sim.scenario.flags,
        );
        // Stage 22 `EvMain` (`sh2pc.exe` `0x0058c005..0x0058c130`): tick Room `0x49` (`hp170`)
        // siren `0x2716` fade-out and rain SE `0x4db8` fade-in during `go_to_ura_b` once
        // `flag(214)` flips at frame `> 430.0`.
        if sim.scenario.current_stage == 22 && demo_no == STG22_GO_TO_URA_B_DEMO_NO {
            let demo_dt = input
                .drama_demo_dt_secs
                .filter(|&d| d > 0.0)
                .unwrap_or(1.0 / 60.0);
            let _ = self.stage_audio.tick_all_time_full(
                22,
                super::super::stage_audio::ROOM_HOSPITAL_1FW_B_COURTYARD,
                sim.scenario.player_position.to_array(),
                sim.scenario.player_yaw,
                0.0,
                demo_dt,
                true,
                &[],
                &mut sim.scenario.flags,
                &mut self.horror_triggers,
                &mut self.rng,
                effects,
            );
        }
        if input.cancel_pressed {
            // `sh2pc.exe` `0x0059d52b..0x0059d53f -> 0x0059d419 -> step 0x0d`: skipping
            // `machi.dds` (`demo_no == 42`) aborts the remaining `ev_prog[3]` post-demo
            // message beat (`step 0x1f..0x20`) and immediately sets `flag(39)`.
            if demo_no == crate::events::STG5_BLOOD_TRAIL_DEMO_NO
                && sim
                    .scenario
                    .prog_runner
                    .context()
                    .is_some_and(|p| p.stage == 5 && p.prog_no == 3)
            {
                // `sh2pc.exe` `0x0059d694..0x0059d69b` (step `0x0d`): despawn the
                // transient Lying Figure (`FUN_0053a700(0, 0x200, 0)`) spawned at step `0x1e`.
                effects.scripted_enemy_despawns.push(ScriptedEnemyDespawn {
                    kind: crate::events::STG5_BLOOD_TRAIL_SCU_KIND,
                    id: crate::events::STG5_BLOOD_TRAIL_SCU_ID,
                });
                sim.scenario
                    .flags
                    .set(crate::events::STG5_FLAG_BLOOD_TRAIL_SEEN, true);
                let flags_ref = &sim.scenario.flags;
                sim.scenario
                    .prog_runner
                    .abort(&mut sim.scenario.cutaway_overlay, flags_ref);
                self.event_engine.finish_active_program();
            }
            for rule in AUTO_STAGE_DEMO_RULES {
                if rule.demo_no == demo_no {
                    sim.scenario.flags.set(rule.completion_flag, true);
                }
            }
            apply_post_demo_stage_flags_with_rng(demo_no, &mut sim.scenario.flags, &mut self.rng);
            apply_post_demo_stage_effects(demo_no, sim, effects);
            if let Some(ending_stage) = ending_stage_for_demo_no(demo_no) {
                self.trigger_ending(ending_stage);
            } else {
                self.finish_drama_demo_to_gameplay(
                    sim,
                    demo_no,
                    post_pos,
                    post_yaw,
                    restore_policy,
                    input.enable_sh2ee_world_fixes,
                    effects,
                );
            }
        } else if input.drama_demo_finished {
            let stage_id = sim.scenario.current_stage;
            let chain = sequence_chain_for_stage_demo(stage_id, demo_no as u16);
            // Guard against stale/zero `chain_cursor` when a mid-chain entry finishes (e.g.
            // `deai` `demo_no = 22` in `SEQ_DEAI` or `papa_agl` `demo_no = 68` in `SEQ_PAPA_AGL`)
            // so Part 2 can never replay itself (`SH2-411`).
            let effective_cursor = if chain
                .get(chain_cursor)
                .is_some_and(|step| step.in_engine_demo_no().map(u32::from) == Some(demo_no))
            {
                chain_cursor
            } else {
                chain
                    .iter()
                    .position(|step| step.in_engine_demo_no().map(u32::from) == Some(demo_no))
                    .unwrap_or(chain_cursor)
            };
            let next_step = chain.get(effective_cursor + 1).copied();
            match next_step {
                Some(CutsceneSequenceStep::FmvMovie { .. }) => {
                    if let Some(fmv) = build_fmv_trigger_from_chain(
                        demo_no,
                        chain,
                        effective_cursor + 1,
                        post_pos,
                        post_yaw,
                        restore_policy,
                    ) {
                        self.start_fmv(fmv, effects);
                    }
                }
                Some(CutsceneSequenceStep::InEngineDemo { demo_no: next_demo }) => {
                    // Run the completed segment's post-demo flags & effects before chaining into
                    // the next in-engine segment (e.g. `go_to_ura_a` `42` -> `go_to_ura_b` `43`:
                    // despawns Flesh Lips `0x0a..=0x0c`, sets `213`/`215`, clears `521`;
                    // `sh2pc.exe` Stage 22 `ev_prog[3]` `0x0058b75a..0x0058b868`, `SH2-427`).
                    apply_post_demo_stage_flags_with_rng(
                        demo_no,
                        &mut sim.scenario.flags,
                        &mut self.rng,
                    );
                    apply_post_demo_stage_effects(demo_no, sim, effects);
                    let next_trigger = DramaDemoTrigger {
                        demo_no: u32::from(next_demo),
                        demo_id: find_drama_demo_for_stage(stage_id, next_demo).map(|d| d.id),
                        post_pos,
                        post_yaw,
                        restore_policy,
                    };
                    // Retail Stage 22 `Event_List[4]` (`0x008d6e58`, `act_type = 5`
                    // `MovePlusProgram`): load `hp170` *before* `go_to_ura_b` (`demo_no == 43`)
                    // starts under the black screen at the end of `go_to_ura_a`, so frame 490 of
                    // `go_to_ura_b` cuts seamlessly into `hp170` gameplay with zero black fade or
                    // redundant disk reload (`SH2-524`).
                    if stage_id == 22
                        && u32::from(next_demo) == STG22_GO_TO_URA_B_DEMO_NO
                        && self.active_manifest.as_ref().is_none_or(|m| {
                            !m.room_id.eq_ignore_ascii_case(STG22_GO_TO_URA_B_ROOM_ID)
                        })
                    {
                        let cmd = StageTransitionCommand {
                            dest_stage: 22,
                            stage_change_mode: 22,
                            is_connected_stage: false,
                            observation_mode: false,
                            dest_pos: STG22_GO_TO_URA_B_POST_POS_MM,
                            dest_rot_y: STG22_GO_TO_URA_B_POST_YAW_RAD,
                        };
                        self.pending_post_transition_demo =
                            Some((next_trigger, effective_cursor + 1));
                        self.fade = ScreenFadeState::new_black();
                        self.request_transition(
                            22,
                            cmd,
                            Some(STG22_GO_TO_URA_B_ROOM_ID.to_string()),
                        );
                        effects.fade_alpha = self.fade.black_alpha();
                    } else {
                        self.start_drama_demo_at_cursor(
                            next_trigger,
                            effective_cursor + 1,
                            effects,
                        );
                    }
                }
                Some(CutsceneSequenceStep::InEngineDemoById {
                    demo_no: next_demo,
                    id: next_id,
                }) => {
                    apply_post_demo_stage_flags_with_rng(
                        demo_no,
                        &mut sim.scenario.flags,
                        &mut self.rng,
                    );
                    apply_post_demo_stage_effects(demo_no, sim, effects);
                    self.start_drama_demo_at_cursor(
                        DramaDemoTrigger {
                            demo_no: u32::from(next_demo),
                            demo_id: Some(next_id),
                            post_pos,
                            post_yaw,
                            restore_policy,
                        },
                        effective_cursor + 1,
                        effects,
                    );
                }
                _ => {
                    for rule in AUTO_STAGE_DEMO_RULES {
                        if rule.demo_no == demo_no {
                            sim.scenario.flags.set(rule.completion_flag, true);
                        }
                    }
                    apply_post_demo_stage_flags_with_rng(
                        demo_no,
                        &mut sim.scenario.flags,
                        &mut self.rng,
                    );
                    apply_post_demo_stage_effects(demo_no, sim, effects);
                    if let Some(ending_stage) = ending_stage_for_demo_no(demo_no) {
                        self.trigger_ending(ending_stage);
                    } else {
                        self.finish_drama_demo_to_gameplay(
                            sim,
                            demo_no,
                            post_pos,
                            post_yaw,
                            restore_policy,
                            input.enable_sh2ee_world_fixes,
                            effects,
                        );
                    }
                }
            }
        }
    }

    /// Commits post-`DramaDemo` player/camera handoff back into `ActiveGameplay`, applying
    /// `ChangeClosetSpawn.cpp` (`Patches/ChangeClosetSpawn.cpp:39-64`, `sh2pc.exe` `0x00599226`)
    /// for `CS_APT_RPT_CLOSET` (`0x0E`, Stage 9 Room 307) when `enable_sh2ee_world_fixes` is `true`.
    #[allow(clippy::too_many_arguments)]
    fn finish_drama_demo_to_gameplay(
        &mut self,
        sim: &mut SimulationCore,
        demo_no: u32,
        post_pos: Option<[f32; 3]>,
        post_yaw: Option<f32>,
        restore_policy: PostSequenceRestorePolicy,
        enable_sh2ee_world_fixes: bool,
        effects: &mut CampaignEffects,
    ) {
        let (effective_pos, effective_yaw) = if demo_no == u32::from(CS_APT_RPT_CLOSET_DEMO_NO) {
            let (spawn_pos, spawn_yaw) =
                resolve_closet_post_cutscene_spawn(enable_sh2ee_world_fixes);
            (Some(spawn_pos), Some(spawn_yaw))
        } else if demo_no == STG22_GO_TO_URA_B_DEMO_NO && sim.scenario.current_stage == 22 {
            // `sh2pc.exe` Stage 22 `ev_prog[4]` (`0x0058b908..0x0058b913`, `0x008d73a4`):
            // always wake James in Otherworld 1F Garden (`hp170`), overriding any caller pose
            // (such as QA Tour's `hp37` entry pose for `go_to_ura_a`, `SH2-427`).
            (
                Some(STG22_GO_TO_URA_B_POST_POS_MM),
                Some(STG22_GO_TO_URA_B_POST_YAW_RAD),
            )
        } else {
            (post_pos, post_yaw)
        };

        apply_post_cutscene_handoff(
            sim,
            &mut self.event_camera,
            effective_pos,
            effective_yaw,
            restore_policy,
        );

        // `Patches/ChangeClosetSpawn.cpp:61-64`: restore camera projection (`448.0`) on the frame
        // `CS_APT_RPT_CLOSET` (`0x0E`) transitions back to gameplay (`curr_cutscene_id = 0`).
        if let Some(fov_scr_z) =
            closet_cutscene_exit_camera_fov(demo_no as u16, 0, enable_sh2ee_world_fixes)
        {
            sim.camera.projection_ramp.current_scr_z = fov_scr_z;
            sim.camera.projection_ramp.start_scr_z = fov_scr_z;
            sim.camera.projection_ramp.target_scr_z = fov_scr_z;
            sim.camera.projection_ramp.step_per_tick = 0.0;
            sim.camera.projection_ramp.mode = 0;
            let fov_y = crate::camera::kinematics::fov_y_from_ps2_projection_unclamped(fov_scr_z);
            sim.camera.curr_snapshot.fov_y = fov_y;
            sim.camera.prev_snapshot.fov_y = fov_y;
        }

        // Preserve player lock when a stage `ev_prog` coroutine remains active across the demo
        // (e.g. `EvProgAnyoneInHole` `0x0059a860` / `EvProgWalletInToilet` `0x00597540` / Stage 5
        // `ev_prog[3]` `0x0059d5cf`) so there is zero 1-frame unlocked gameplay window before the
        // post-cutscene item-get or message beat resumes on the next `ActiveGameplay` tick.
        let prog_keeps_lock =
            sim.scenario.prog_runner.is_running() && sim.scenario.prog_runner.is_player_locked();
        self.player_locked = prog_keeps_lock;
        self.phase = CampaignPhase::ActiveGameplay;
        effects.allow_gameplay_sim = !prog_keeps_lock;
    }

    pub(super) fn step_fmv_playback(
        &mut self,
        sim: &mut SimulationCore,
        input: &CampaignTickInput,
        effects: &mut CampaignEffects,
    ) {
        let (should_complete, keep_chained) = match &mut self.phase {
            CampaignPhase::FmvPlayback { exit_state, .. } => {
                let done = match *exit_state {
                    FmvExitState::FadingOutSkip => self.fade.is_fully_black(),
                    FmvExitState::Playing => {
                        if input.cancel_pressed {
                            if self.fade.is_fully_black() {
                                true
                            } else {
                                self.fade.start_fade_out(PS2_DEFAULT_FADE_SPEED);
                                *exit_state = FmvExitState::FadingOutSkip;
                                false
                            }
                        } else {
                            input.fmv_finished
                        }
                    }
                };
                let keep = !input.cancel_pressed && matches!(*exit_state, FmvExitState::Playing);
                (done, keep)
            }
            _ => return,
        };
        if should_complete {
            if let CampaignPhase::FmvPlayback {
                movie_id,
                post_stage,
                post_pos,
                post_yaw,
                post_demo,
                post_fmv,
                post_ending_stage,
                completion_flag,
                chain_cursor,
                ..
            } = std::mem::replace(&mut self.phase, CampaignPhase::ActiveGameplay)
            {
                let skipped_demo_no = if keep_chained {
                    None
                } else {
                    post_demo.as_ref().map(|d| d.demo_no)
                };
                // Retail `sh2pc.exe` ending `ev_prog`s (`0x0059f9a8`, `0x005a1216`,
                // `0x0043f1bf`, `0x0057def9`, `0x00574540`, `0x00573b3b`) do not gate
                // `credits.sfd` on `movieGetLastExitStatus`: skipping `end*.bik` still
                // advances to `credits.bik` (which can then be skipped independently).
                let next_fmv = if keep_chained
                    || post_fmv.as_deref().is_some_and(|f| f.movie_id == "credits")
                {
                    post_fmv
                } else {
                    None
                };
                self.complete_fmv_handoff(
                    sim,
                    movie_id,
                    post_stage,
                    post_pos,
                    post_yaw,
                    if keep_chained { post_demo } else { None },
                    next_fmv,
                    post_ending_stage,
                    skipped_demo_no,
                    completion_flag,
                    chain_cursor,
                    effects,
                );
            }
        }
    }

    /// Commits post-FMV handoff into `DramaDemo`, `DoorTransition`, `EndingCredits`, or
    /// `ActiveGameplay`, initiating a retail-faithful fade-in from black
    /// (`ScreenEffectFadeStart(1.2, 4)` `SLUS_202.28` `0x0020dfc0` + SH2:EE `DelayedFadeIn.cpp`
    /// `-0.133334f` black hold when `delayed_fade_in_fix` is enabled, `SH2-150`).
    #[allow(clippy::too_many_arguments)]
    fn complete_fmv_handoff(
        &mut self,
        sim: &mut SimulationCore,
        movie_id: &'static str,
        post_stage: Option<u16>,
        post_pos: Option<[f32; 3]>,
        post_yaw: Option<f32>,
        post_demo: Option<Box<DramaDemoTrigger>>,
        post_fmv: Option<Box<FmvTrigger>>,
        post_ending_stage: Option<u16>,
        skipped_demo_no: Option<u32>,
        completion_flag: Option<usize>,
        chain_cursor: usize,
        effects: &mut CampaignEffects,
    ) {
        if let Some(flag) = completion_flag {
            sim.scenario.flags.set(flag, true);
        }
        // When a pre-demo FMV (e.g. `hakaba.bik` `0x005a0638`) is skipped by the player,
        // retail `sh2pc.exe` (`0x005a069c -> step 0x2f -> 0x005a0748`) skips `haka_agl.dds`
        // while still applying the demo's completion/RNG flags (`flag(36)` + `flag(37)`).
        if let Some(skipped_no) = skipped_demo_no {
            for rule in AUTO_STAGE_DEMO_RULES {
                if rule.demo_no == skipped_no {
                    sim.scenario.flags.set(rule.completion_flag, true);
                }
            }
            apply_post_demo_stage_flags_with_rng(
                skipped_no,
                &mut sim.scenario.flags,
                &mut self.rng,
            );
        }
        if let Some(demo) = post_demo {
            // Retail `SLUS_202.28` `PlayableMain` case `0xe` (`gamemain.c:593-610`) & SH2:EE:
            // natural FMV EOF (which already fades to dark inside the movie, e.g. `toilet.bik`,
            // `hakaba.bik`) transitions directly into the preloaded chained `.dds` cutscene with
            // no extra 0.83s black fade-in (`SH2-150`, `SH2-195`).
            self.start_drama_demo_at_cursor(*demo, chain_cursor, effects);
        } else if let Some(next_fmv) = post_fmv {
            self.start_fmv(*next_fmv, effects);
        } else if let Some(next_stage) = post_stage {
            let cmd = StageTransitionCommand {
                dest_stage: next_stage as u8,
                stage_change_mode: next_stage as u8,
                is_connected_stage: is_connected_stage_pair(
                    sim.scenario.current_stage as u8,
                    next_stage as u8,
                ),
                observation_mode: false,
                dest_pos: post_pos.unwrap_or_else(|| sim.scenario.player_position.to_array()),
                dest_rot_y: post_yaw.unwrap_or(sim.scenario.player_yaw),
            };
            self.request_transition(sim.scenario.current_stage, cmd, None);
        } else if let Some(ending_stage) =
            post_ending_stage.or_else(|| ending_stage_for_fmv(movie_id, sim.scenario.current_stage))
        {
            self.trigger_ending(ending_stage);
        } else {
            apply_post_cutscene_handoff(
                sim,
                &mut self.event_camera,
                post_pos,
                post_yaw,
                PostSequenceRestorePolicy::ReevaluateAtPlayerPose,
            );
            self.fade
                .start_fade_in(PS2_DEFAULT_FADE_SPEED, self.delayed_fade_in_fix);
            self.player_locked = false;
            self.phase = CampaignPhase::ActiveGameplay;
            effects.allow_gameplay_sim = true;
        }
    }
}

/// Maps an ending FMV (`"end"`, `"water"`, `"end_dog"`, `"end_wish"`) or ending stage (`48..=52`,
/// `54`) to its `EndingCredits` stage ID.
fn ending_stage_for_fmv(movie_id: &str, current_stage: u16) -> Option<u16> {
    if (48..=52).contains(&current_stage) || current_stage == 54 {
        return Some(current_stage);
    }
    match movie_id {
        "end" => Some(48),
        "water" => Some(50),
        "end_dog" => Some(52),
        "end_wish" => Some(54),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cutscene::{
        APT_307_CLOSET_SPAWN_POS_X, APT_307_CLOSET_SPAWN_POS_Z_SH2EE,
        APT_307_CLOSET_SPAWN_POS_Z_VANILLA, APT_307_CLOSET_SPAWN_ROT_X_SH2EE,
        APT_307_CLOSET_SPAWN_YAW_VANILLA, CLOSET_EXIT_CAMERA_FOV_SH2EE,
    };

    #[test]
    fn closet_cutscene_exit_applies_spawn_and_fov_only_when_sh2ee_enabled() {
        use crate::config::{ActionDifficulty, OutdoorStreamingMode, RiddleDifficulty};
        use crate::scenario::ScenarioKind;

        for enable_sh2ee in [false, true] {
            let mut orch = CampaignOrchestrator::new_game(
                ScenarioKind::LetterFromSilentHeaven,
                ActionDifficulty::Normal,
                RiddleDifficulty::Normal,
                OutdoorStreamingMode::default(),
                false,
            );
            let mut sim = SimulationCore::new(ScenarioKind::LetterFromSilentHeaven);
            sim.scenario.current_stage = 9;
            sim.camera.cam_file = None;
            // Simulate a narrowed cutscene projection (`600.0` instead of `448.0`)
            sim.camera.projection_ramp.current_scr_z = 600.0;
            sim.camera.curr_snapshot.fov_y =
                crate::camera::kinematics::fov_y_from_ps2_projection_unclamped(600.0);

            orch.phase = CampaignPhase::DramaDemo {
                demo_no: u32::from(CS_APT_RPT_CLOSET_DEMO_NO),
                post_pos: None,
                post_yaw: None,
                restore_policy: PostSequenceRestorePolicy::ReevaluateAtPlayerPose,
                chain_cursor: 0,
            };

            let mut effects = CampaignEffects::default();
            let input = CampaignTickInput {
                drama_demo_finished: true,
                enable_sh2ee_world_fixes: enable_sh2ee,
                ..CampaignTickInput::default()
            };
            orch.step_into(&mut sim, &input, 1.0 / 60.0, &mut effects);

            assert!(matches!(orch.phase, CampaignPhase::ActiveGameplay));
            assert!((sim.scenario.player_position.x - APT_307_CLOSET_SPAWN_POS_X).abs() < 1e-3);
            if enable_sh2ee {
                assert!(
                    (sim.scenario.player_position.z - APT_307_CLOSET_SPAWN_POS_Z_SH2EE).abs()
                        < 1e-3
                );
                assert!((sim.scenario.player_yaw - APT_307_CLOSET_SPAWN_ROT_X_SH2EE).abs() < 1e-4);
                assert!(
                    (sim.camera.projection_ramp.current_scr_z - CLOSET_EXIT_CAMERA_FOV_SH2EE).abs()
                        < 1e-3
                );
                let expected_fov = crate::camera::kinematics::fov_y_from_ps2_projection_unclamped(
                    CLOSET_EXIT_CAMERA_FOV_SH2EE,
                );
                assert!((sim.camera.curr_snapshot.fov_y - expected_fov).abs() < 1e-5);
            } else {
                assert!(
                    (sim.scenario.player_position.z - APT_307_CLOSET_SPAWN_POS_Z_VANILLA).abs()
                        < 1e-3
                );
                assert!((sim.scenario.player_yaw - APT_307_CLOSET_SPAWN_YAW_VANILLA).abs() < 1e-4);
                // Vanilla mode does NOT force `projection_ramp.current_scr_z` to `448.0`
                assert!((sim.camera.projection_ramp.current_scr_z - 600.0).abs() < 1e-3);
            }
        }
    }
}
