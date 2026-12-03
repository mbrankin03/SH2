//! Unified start-to-credits Campaign Game Loop orchestrator (`gamemain.c` / `PlayableMain`
//! `0x0020b3c0` / `connectMain` `0x0020bf80` / `EventMain` `0x001a7810`).
//!
//! Coordinates `SimulationCore`, `EventEngine`, `EventCameraSystem`, `OutdoorTileStreamer`,
//! `ScreenFadeState`, and `RoomLoadManifest` generation without any `wgpu`/`winit`/`kira`
//! dependencies (`AGENTS.md` §1).

use std::collections::HashSet;

use crate::config::{ActionDifficulty, OutdoorStreamingMode, RiddleDifficulty};
use crate::cutscene::{find_drama_demo_by_no, sequence_chain_for_demo_no, CutsceneSequenceStep};
use crate::event_camera::{EventCameraSystem, PostSequenceRestorePolicy};
use crate::events::engine::{EventEngine, StageTransitionCommand};
use crate::events::horror_triggers::StageEventDispatcher;
use crate::events::stages_act1::{act1_eval_bgm_control_with_demo_no, act1_stage_descriptor};
use crate::events::{is_connected_stage_pair, ClearData, Sh2Rng};
use crate::scenario::ScenarioKind;
use crate::simulation::SimulationCore;
use crate::types::ItemListEntry;
use crate::world::{resolve_active_room_pickups_into, OutdoorTileStreamer};

use super::connect::{step_connect_pipeline, ConnectRequest, ConnectStepOutcome};
use super::cutscene_handoff::{
    apply_post_cutscene_handoff, apply_post_demo_stage_effects,
    apply_post_demo_stage_flags_with_rng, build_fmv_trigger_from_chain, ending_stage_for_demo_no,
    pre_demo_fmv_for_demo_no, tick_demo_stage_hooks, DramaDemoTrigger, FmvTrigger,
    AUTO_STAGE_DEMO_RULES,
};
use super::gameplay::{
    run_active_gameplay, run_prologue, sync_outdoor_streaming, GameplayStepOutcome,
};
use super::io::{CampaignEffects, CampaignTickInput};
use super::npc_spawns::evaluate_stage_room_npcs_into;
use super::room_name::room_name_for_stage_pos;
use super::stage_audio::StageAudioCoordinator;
use super::stage_loader::{
    resolve_room_id_for_stage_pos, resolve_stage_manifest, RoomLoadManifest,
};
use super::stage_props::evaluate_stage_model_props_into;
use super::state::{
    CampaignPhase, ConnectStep, CutawayFadeState, FmvExitState, RoomLoadTarget, ScreenFadeState,
    PS2_DEFAULT_FADE_SPEED,
};

/// Unified start-to-credits Campaign Game Loop orchestrator (`gamemain.c` / `PlayableMain`
/// `0x0020b3c0` / `connectMain` `0x0020bf80`).
#[derive(Debug)]
pub struct CampaignOrchestrator {
    /// Current typed lifecycle phase (`Prologue` .. `EndingCredits`).
    pub phase: CampaignPhase,
    /// `EventMainStandard` (`0x001a7b50`) trigger & action executor.
    pub event_engine: EventEngine,
    /// Ambient stage/room horror triggers (`Stage_Data::stage_init_fn` / `room_init_fn`).
    pub horror_triggers: StageEventDispatcher,
    /// Unified runtime stage ambient & horror SFX coordinator (`EvSoundCallAfterLoad` / `EvAllTime`).
    pub stage_audio: StageAudioCoordinator,
    /// Campaign RNG used by `connectRoomInit` hooks (`0x005859a0`, `0x005972d0`, `0x0057a240`).
    pub rng: Sh2Rng,
    /// Cutscene & scripted event camera authority (`EventCameraSystem`).
    pub event_camera: EventCameraSystem,
    /// Outdoor `LoadBg` multi-tile streaming planner (`loadbg_all.c`).
    pub outdoor_streamer: OutdoorTileStreamer,
    /// Deterministic screen fade ramp (`ScreenEffectManager` `0x0020df30`).
    pub fade: ScreenFadeState,
    /// Cutaway still fade-out / fade-in transition state (`EvSubPictureDisplay` `0x001aca00`).
    pub cutaway_fade: CutawayFadeState,
    /// Toggleable SH2:EE `DelayedFadeIn.cpp` (`-0.133334f` black hold) vs 1:1 vanilla PS2 fade-in.
    pub delayed_fade_in_fix: bool,
    /// Cumulative campaign play time in seconds (`GameTimerCountUp` `0x002902d0`).
    pub play_time_secs: f64,
    /// Most recently loaded stage/room manifest.
    pub active_manifest: Option<RoomLoadManifest>,
    /// Set of `demo_no` cutscenes already triggered during this session.
    pub triggered_demos: HashSet<u32>,
    /// `true` while `EventEngine` or a cutscene locks player locomotion.
    pub player_locked: bool,
    /// Active Red Square save point location ID (`m_card_x_msg_e.mes` index) set when entering
    /// [`super::state::OverlayMenuKind::Save`] from a world save point (`SLUS_202.28` `SetSavePointName`
    /// `0x002479d0`, `MC/savedata.c:17-22`; `sh2pc.exe` `FUN_00454f70` `0x00454f70`).
    /// `None` for Pause-menu Save Anywhere (which resolves to `stage_id + 0x9D`).
    pub active_save_point_name_id: Option<u8>,
    /// Reusable cached stage `Item_List` converted for `EventEngine::tick_standard` (zero alloc per tick).
    scratch_stage_items: Vec<ItemListEntry>,
    /// Stage ID currently cached in [`Self::scratch_stage_items`].
    cached_stage_items_id: Option<u16>,
}

impl CampaignOrchestrator {
    /// Starts a fresh New Game campaign session (`PlayableMain` step `0` `0x0020b414`),
    /// entering [`CampaignPhase::Prologue`] with immediate black screen (`ScreenEffectFadeStart(2)`).
    #[must_use]
    pub fn new_game(
        scenario: ScenarioKind,
        action_difficulty: ActionDifficulty,
        riddle_difficulty: RiddleDifficulty,
        streaming_mode: OutdoorStreamingMode,
        delayed_fade_in_fix: bool,
    ) -> Self {
        Self::new_game_with_clear_data(
            scenario,
            action_difficulty,
            riddle_difficulty,
            ClearData::default(),
            0x2001_0924,
            streaming_mode,
            delayed_fade_in_fix,
        )
    }

    /// Starts a fresh New Game campaign session with explicit persistent NG+ [`ClearData`]
    /// (`0x01dbbf80..0x01dbbf85`) and a caller-supplied non-hardcoded `rng_seed` for `FlagInit`.
    #[must_use]
    pub fn new_game_with_clear_data(
        scenario: ScenarioKind,
        action_difficulty: ActionDifficulty,
        riddle_difficulty: RiddleDifficulty,
        clear_data: ClearData,
        rng_seed: u32,
        streaming_mode: OutdoorStreamingMode,
        delayed_fade_in_fix: bool,
    ) -> Self {
        let seed = if rng_seed == 0 { 1 } else { rng_seed };
        Self {
            phase: CampaignPhase::Prologue {
                scenario,
                action_difficulty,
                riddle_difficulty,
                clear_data,
                rng_seed: seed,
            },
            event_engine: EventEngine::new(),
            horror_triggers: StageEventDispatcher::new(),
            stage_audio: StageAudioCoordinator::new(),
            rng: Sh2Rng::new(seed),
            event_camera: EventCameraSystem::new(),
            outdoor_streamer: OutdoorTileStreamer::new(streaming_mode),
            fade: ScreenFadeState::new_black(),
            cutaway_fade: CutawayFadeState::Idle,
            delayed_fade_in_fix,
            play_time_secs: 0.0,
            active_manifest: None,
            triggered_demos: HashSet::new(),
            player_locked: true,
            active_save_point_name_id: None,
            scratch_stage_items: Vec::new(),
            cached_stage_items_id: None,
        }
    }

    /// Starts a campaign session from an existing stage/room/pose (e.g. `Continue` / Save Load),
    /// entering [`CampaignPhase::RoomLoading`] directly at `connectMain` step `0`.
    #[must_use]
    pub fn from_saved_stage(
        stage_id: u16,
        room_override: Option<String>,
        spawn_pos: [f32; 3],
        spawn_yaw: f32,
        streaming_mode: OutdoorStreamingMode,
        delayed_fade_in_fix: bool,
    ) -> Self {
        Self {
            phase: CampaignPhase::RoomLoading {
                target: RoomLoadTarget {
                    stage_id,
                    room_override,
                    spawn_pos,
                    spawn_yaw,
                    is_connected_stage: false,
                    show_loading_screen: true,
                },
                connect_step: ConnectStep::StageOverlay,
                assets_ready: false,
            },
            event_engine: EventEngine::new(),
            horror_triggers: StageEventDispatcher::new(),
            stage_audio: StageAudioCoordinator::new(),
            rng: Sh2Rng::new(0x2001_0924),
            event_camera: EventCameraSystem::new(),
            outdoor_streamer: OutdoorTileStreamer::new(streaming_mode),
            fade: ScreenFadeState::new_black(),
            cutaway_fade: CutawayFadeState::Idle,
            delayed_fade_in_fix,
            play_time_secs: 0.0,
            active_manifest: None,
            triggered_demos: HashSet::new(),
            player_locked: true,
            active_save_point_name_id: None,
            scratch_stage_items: Vec::new(),
            cached_stage_items_id: None,
        }
    }

    /// Notifies the orchestrator that the thin `sh2-app` shell has finished loading the room's
    /// `.map`, `.cld`, GPU textures, and audio banks (`lisSync` / `fsSync` `0x0020c154`).
    pub fn notify_room_assets_loaded(&mut self) {
        match &mut self.phase {
            CampaignPhase::RoomLoading { assets_ready, .. }
            | CampaignPhase::DoorTransition { assets_ready, .. } => {
                *assets_ready = true;
            }
            _ => {}
        }
    }

    /// Initiates a scripted or door-triggered stage/room transition (`EventExecMove` `0x001aa670`).
    pub fn request_transition(
        &mut self,
        current_stage: u16,
        mut cmd: StageTransitionCommand,
        room_override: Option<String>,
    ) {
        let target_stage = if cmd.dest_stage != 0 {
            cmd.dest_stage as u16
        } else {
            current_stage
        };
        if cmd.dest_stage != 0 {
            cmd.is_connected_stage = is_connected_stage_pair(current_stage as u8, cmd.dest_stage);
        }
        let resolved_room = room_override
            .is_none()
            .then(|| resolve_room_id_for_stage_pos(target_stage, cmd.dest_pos))
            .flatten();
        let effective_room = room_override.as_deref().or(resolved_room.as_deref());
        let manifest =
            resolve_stage_manifest(target_stage, effective_room, cmd.is_connected_stage, false);
        self.fade.start_fade_out(PS2_DEFAULT_FADE_SPEED);
        self.player_locked = true;
        self.phase = CampaignPhase::DoorTransition {
            command: cmd,
            resolved_room: manifest.room_id,
            connect_step: ConnectStep::StageOverlay,
            fade_out_complete: self.fade.is_fully_black(),
            assets_ready: false,
            loading_screen_active: false,
        };
    }

    /// Explicitly triggers a `.dds` real-time 3D cutscene (`DramaDemoMain` `0x001b0f00`).
    ///
    /// Checks [`pre_demo_fmv_for_demo_no`] (`sh2pc.exe` `EvSubMovieReady` `0x004a2fc0` preceding
    /// `EvSubDemo` `0x004a2110`) so FMV-first cutscenes (`toilet` -> `1`, `hakaba` -> `3`,
    /// `gero` -> `13`, `knife` -> `18`, `deai` -> `21`, `saikai` -> `45`) play their leading
    /// `.bik` FMV first and hand off into the preloaded `.dds` cutscene on natural EOF.
    pub fn start_drama_demo(&mut self, trigger: DramaDemoTrigger, effects: &mut CampaignEffects) {
        if let Some(pre_fmv) = pre_demo_fmv_for_demo_no(trigger.demo_no) {
            let post_pos = trigger.post_pos;
            let post_yaw = trigger.post_yaw;
            let completion_flag = AUTO_STAGE_DEMO_RULES
                .iter()
                .find(|r| r.demo_no == trigger.demo_no)
                .map(|r| r.completion_flag);
            self.start_fmv(
                FmvTrigger {
                    movie_id: pre_fmv.movie_id,
                    post_stage: None,
                    post_pos,
                    post_yaw,
                    post_demo: Some(Box::new(trigger)),
                    post_fmv: None,
                    audio_track: None,
                    post_ending_stage: None,
                    completion_flag,
                    chain_cursor: 0,
                },
                effects,
            );
            return;
        }
        self.start_drama_demo_at_cursor(trigger, 0, effects);
    }

    fn start_drama_demo_at_cursor(
        &mut self,
        trigger: DramaDemoTrigger,
        chain_cursor: usize,
        effects: &mut CampaignEffects,
    ) {
        self.triggered_demos.insert(trigger.demo_no);
        self.player_locked = true;
        self.phase = CampaignPhase::DramaDemo {
            demo_no: trigger.demo_no,
            post_pos: trigger.post_pos,
            post_yaw: trigger.post_yaw,
            restore_policy: trigger.restore_policy,
            chain_cursor,
        };
        effects.start_drama_demo = Some(trigger);
    }

    /// Explicitly triggers a pre-rendered `.bik` FMV (`PlayableMain` steps `13..=14`).
    pub fn start_fmv(&mut self, trigger: FmvTrigger, effects: &mut CampaignEffects) {
        self.player_locked = true;
        self.phase = CampaignPhase::FmvPlayback {
            movie_id: trigger.movie_id,
            post_stage: trigger.post_stage,
            post_pos: trigger.post_pos,
            post_yaw: trigger.post_yaw,
            post_demo: trigger.post_demo.clone(),
            post_fmv: trigger.post_fmv.clone(),
            post_ending_stage: trigger.post_ending_stage,
            completion_flag: trigger.completion_flag,
            chain_cursor: trigger.chain_cursor,
            exit_state: FmvExitState::Playing,
        };
        effects.start_fmv = Some(trigger);
    }

    /// Transitions into `EndingCredits` (`GameendMain` `0x001c4830` -> `ResultMain` `0x00293e40`).
    pub fn trigger_ending(&mut self, ending_stage: u16) {
        self.player_locked = true;
        self.fade.start_fade_in(PS2_DEFAULT_FADE_SPEED, false);
        self.phase = CampaignPhase::EndingCredits {
            ending_stage,
            showing_results: false,
        };
    }

    /// Advances the unified campaign loop by one frame (`PlayableMain` `0x0020b3c0`).
    pub fn step(
        &mut self,
        sim: &mut SimulationCore,
        input: &CampaignTickInput,
        dt_sec: f32,
    ) -> CampaignEffects {
        let mut effects = CampaignEffects::default();
        self.step_into(sim, input, dt_sec, &mut effects);
        effects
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
        effects.allow_gameplay_sim = false;

        match &mut self.phase {
            CampaignPhase::ActiveGameplay => {
                self.step_active_gameplay(sim, input, dt_sec, effects);
            }
            &mut CampaignPhase::OverlayMenu(kind) => {
                if kind.advances_game_timer() && dt_sec > 0.0 {
                    self.play_time_secs += f64::from(dt_sec);
                }
                if kind == super::state::OverlayMenuKind::Inventory && input.item_use_id != 0 {
                    // `SLUS_202.28` `event_item_use` (`0x001d3840`) / `combine_item_use` (`0x001d38d0`):
                    // using an item from Inventory returns to `ActiveGameplay` and evaluates the
                    // queued `item_use_id` against the current stage's `Event_List`.
                    self.phase = CampaignPhase::ActiveGameplay;
                    self.step_active_gameplay(sim, input, dt_sec, effects);
                } else if input.overlay_toggle == Some(kind) || input.cancel_pressed {
                    if kind == super::state::OverlayMenuKind::Save {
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
                        effects
                            .scripted_enemy_despawns
                            .push(super::io::ScriptedEnemyDespawn {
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
                } else if input.drama_demo_finished {
                    let chain = sequence_chain_for_demo_no(demo_no as u16);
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
                                    demo_id: find_drama_demo_by_no(next_demo).map(|d| d.id),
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
            CampaignPhase::FmvPlayback { exit_state, .. } => {
                let should_complete = match *exit_state {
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
                if should_complete {
                    let keep_chained =
                        !input.cancel_pressed && matches!(*exit_state, FmvExitState::Playing);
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
            evaluate_stage_model_props_into(
                sim.scenario.current_stage,
                &sim.scenario.flags,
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
            let hook_cam_override = self.stage_audio.tick_all_time(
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
            if let Some(cmd) = hook_cam_override {
                let pos = sim.scenario.player_position;
                let yaw = sim.scenario.player_yaw;
                self.event_camera
                    .apply_stage_override(cmd, &mut sim.camera, pos, yaw);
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
                self.phase = CampaignPhase::OverlayMenu(super::state::OverlayMenuKind::Save);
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
