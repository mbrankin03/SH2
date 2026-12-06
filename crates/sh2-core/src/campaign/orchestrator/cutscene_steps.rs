//! `DramaDemo` (`.dds`) and `FmvPlayback` (`.bik`) phase ticking and post-cutscene handoff
//! helpers for [`CampaignOrchestrator`].

use crate::cutscene::{
    find_drama_demo_for_stage, sequence_chain_for_stage_demo, CutsceneSequenceStep,
};
use crate::event_camera::PostSequenceRestorePolicy;
use crate::events::engine::StageTransitionCommand;
use crate::events::is_connected_stage_pair;
use crate::simulation::SimulationCore;

use super::super::cutscene_handoff::{
    apply_post_cutscene_handoff, apply_post_demo_stage_effects,
    apply_post_demo_stage_flags_with_rng, build_fmv_trigger_from_chain, ending_stage_for_demo_no,
    tick_demo_stage_hooks, DramaDemoTrigger, FmvTrigger, AUTO_STAGE_DEMO_RULES,
};
use super::super::io::{CampaignEffects, CampaignTickInput, ScriptedEnemyDespawn};
use super::super::state::{CampaignPhase, FmvExitState, PS2_DEFAULT_FADE_SPEED};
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
        tick_demo_stage_hooks(demo_no, input.drama_demo_frame, &mut sim.scenario.flags);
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
                apply_post_cutscene_handoff(
                    sim,
                    &mut self.event_camera,
                    post_pos,
                    post_yaw,
                    restore_policy,
                );
                self.player_locked = false;
                self.phase = CampaignPhase::ActiveGameplay;
                effects.allow_gameplay_sim = true;
            }
        } else if input.drama_demo_finished {
            let stage_id = sim.scenario.current_stage;
            let chain = sequence_chain_for_stage_demo(stage_id, demo_no as u16);
            let next_step = chain.get(chain_cursor + 1).copied();
            match next_step {
                Some(CutsceneSequenceStep::FmvMovie { .. }) => {
                    if let Some(fmv) = build_fmv_trigger_from_chain(
                        demo_no,
                        chain,
                        chain_cursor + 1,
                        post_pos,
                        post_yaw,
                        restore_policy,
                    ) {
                        self.start_fmv(fmv, effects);
                    }
                }
                Some(CutsceneSequenceStep::InEngineDemo { demo_no: next_demo }) => {
                    self.start_drama_demo_at_cursor(
                        DramaDemoTrigger {
                            demo_no: u32::from(next_demo),
                            demo_id: find_drama_demo_for_stage(stage_id, next_demo).map(|d| d.id),
                            post_pos,
                            post_yaw,
                            restore_policy,
                        },
                        chain_cursor + 1,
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
                        apply_post_cutscene_handoff(
                            sim,
                            &mut self.event_camera,
                            post_pos,
                            post_yaw,
                            restore_policy,
                        );
                        self.player_locked = false;
                        self.phase = CampaignPhase::ActiveGameplay;
                        effects.allow_gameplay_sim = true;
                    }
                }
            }
        }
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
