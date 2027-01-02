//! Unified start-to-credits Campaign Game Loop orchestrator (`gamemain.c` / `PlayableMain`
//! `0x0020b3c0` / `connectMain` `0x0020bf80` / `EventMain` `0x001a7810`).
//!
//! Coordinates `SimulationCore`, `EventEngine`, `EventCameraSystem`, `OutdoorTileStreamer`,
//! `ScreenFadeState`, and `RoomLoadManifest` generation without any `wgpu`/`winit`/`kira`
//! dependencies (`AGENTS.md` §1).

mod cutscene_steps;
mod seamless_door;
mod step_loop;

use std::collections::HashSet;

use crate::config::{ActionDifficulty, OutdoorStreamingMode, RiddleDifficulty};
use crate::event_camera::EventCameraSystem;
use crate::events::engine::{EventEngine, StageTransitionCommand};
use crate::events::horror_triggers::StageEventDispatcher;
use crate::events::stagemdl::StageModelManager;
use crate::events::stageparts::StagePartsState;
use crate::events::{is_connected_stage_pair, ClearData, Sh2Rng};
use crate::scenario::ScenarioKind;
use crate::simulation::SimulationCore;
use crate::types::ItemListEntry;
use crate::world::OutdoorTileStreamer;

use super::boat_state::CampaignBoatTracker;
use super::cutscene_handoff::{
    pre_demo_fmv_for_demo_no, DramaDemoTrigger, FmvTrigger, AUTO_STAGE_DEMO_RULES,
    STG22_GO_TO_URA_B_DEMO_NO, STG22_GO_TO_URA_B_POST_POS_MM, STG22_GO_TO_URA_B_POST_YAW_RAD,
    STG22_GO_TO_URA_B_ROOM_ID,
};
use super::io::{CampaignEffects, CampaignTickInput};
use super::stage_audio::StageAudioCoordinator;
use super::stage_loader::{
    resolve_room_id_for_stage_pos, resolve_stage_manifest, RoomLoadManifest,
};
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
    /// Persistent state for dynamic map part switches (`stageparts.c`: traffic lights + story toggles).
    pub stage_parts: StagePartsState,
    /// Animated stage-placed `.mdl` prop controller (`stagemdl.c`: Music Box, Cube, Elevator, Coin, Maria S3).
    pub stage_models: StageModelManager,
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
    /// Active Area Map sheet ID requested by a stage program (`sh2pc.exe` `FUN_0049c580`
    /// `0x0049c580` + `FUN_0049e060` `0x0049e060`, e.g., Stage 2 `ev_prog[4]` -> `map_id = 2`).
    pub active_program_map_id: Option<u8>,
    /// Reusable cached stage `Item_List` converted for `EventEngine::tick_standard` (zero alloc per tick).
    pub(super) scratch_stage_items: Vec<ItemListEntry>,
    /// Stage ID currently cached in [`Self::scratch_stage_items`].
    pub(super) cached_stage_items_id: Option<u16>,
    /// Stage 38 Toluca Lake rowboat lifecycle & `EvAllTime` (`0x0057e690`) camera tracker.
    pub boat_tracker: CampaignBoatTracker,
    /// Optional chained `DramaDemo` + `sequence_chain` cursor launched immediately when an
    /// intermediate `DoorTransition` (`connectMain`) finishes (e.g. Stage 22 `Event_List[4]`
    /// `act_type = 5` `MovePlusProgram` `0x008d6e58`: load `hp170` *before* `go_to_ura_b` so
    /// frame 490 cuts seamlessly into gameplay with zero black fade or disk reload).
    pub(super) pending_post_transition_demo: Option<(DramaDemoTrigger, usize)>,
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
            stage_parts: StagePartsState::new(seed),
            stage_models: StageModelManager::new(),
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
            active_program_map_id: None,
            scratch_stage_items: Vec::new(),
            cached_stage_items_id: None,
            boat_tracker: CampaignBoatTracker::default(),
            pending_post_transition_demo: None,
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
            stage_parts: StagePartsState::default(),
            stage_models: StageModelManager::new(),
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
            active_program_map_id: None,
            scratch_stage_items: Vec::new(),
            cached_stage_items_id: None,
            boat_tracker: CampaignBoatTracker::default(),
            pending_post_transition_demo: None,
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

    /// Resolves the initial `sequence_chain` cursor for `(demo_no, demo_id)` so starting a
    /// mid-chain entry (e.g. `deai` `demo_no = 22` at index `2` of `SEQ_DEAI`, `papa_agl`
    /// `demo_no = 68` at index `1` of `SEQ_PAPA_AGL`, or `edi_korosu_c` / `edi_korosu_e` at
    /// indices `2` / `4` of `SEQ_EDI_KOROSU`) never starts at cursor `0` and replays earlier
    /// segments (`SH2-411`, `SH2-541`).
    fn initial_sequence_chain_cursor(&self, demo_no: u32, demo_id: Option<&str>) -> usize {
        let demo_u16 = demo_no as u16;
        let chain = self
            .active_manifest
            .as_ref()
            .map(|m| crate::cutscene::sequence_chain_for_stage_demo(m.stage_id, demo_u16))
            .unwrap_or_else(|| crate::cutscene::sequence_chain_for_demo_no(demo_u16));
        if let Some(target_id) = demo_id {
            if let Some(idx) = chain.iter().position(|step| {
                matches!(
                    step,
                    crate::cutscene::CutsceneSequenceStep::InEngineDemoById {
                        demo_no: step_no,
                        id,
                    } if *step_no == demo_u16 && id.eq_ignore_ascii_case(target_id)
                )
            }) {
                return idx;
            }
        }
        chain
            .iter()
            .position(|step| {
                matches!(
                    step,
                    crate::cutscene::CutsceneSequenceStep::InEngineDemo { demo_no: step_no }
                        if *step_no == demo_u16
                )
            })
            .unwrap_or(0)
    }

    /// Explicitly triggers a `.dds` real-time 3D cutscene (`DramaDemoMain` `0x001b0f00`).
    ///
    /// Checks [`pre_demo_fmv_for_demo_no`] (`sh2pc.exe` `EvSubMovieReady` `0x004a2fc0` preceding
    /// `EvSubDemo` `0x004a2110`) so FMV-first cutscenes (`toilet` -> `1`, `hakaba` -> `3`,
    /// `gero` -> `13`, `knife` -> `18`, `deai` -> `21`, `saikai` -> `45`) play their leading
    /// `.bik` FMV first and hand off into the preloaded `.dds` cutscene on natural EOF.
    pub fn start_drama_demo(&mut self, trigger: DramaDemoTrigger, effects: &mut CampaignEffects) {
        let initial_cursor = self.initial_sequence_chain_cursor(trigger.demo_no, trigger.demo_id);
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
                    chain_cursor: initial_cursor,
                },
                effects,
            );
            return;
        }
        if trigger.demo_no == STG22_GO_TO_URA_B_DEMO_NO
            && self.active_manifest.as_ref().is_some_and(|m| {
                m.stage_id == 22 && !m.room_id.eq_ignore_ascii_case(STG22_GO_TO_URA_B_ROOM_ID)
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
            self.pending_post_transition_demo = Some((trigger, initial_cursor));
            self.fade = ScreenFadeState::new_black();
            self.request_transition(22, cmd, Some(STG22_GO_TO_URA_B_ROOM_ID.to_string()));
            effects.fade_alpha = self.fade.black_alpha();
            return;
        }
        self.start_drama_demo_at_cursor(trigger, initial_cursor, effects);
    }

    pub(super) fn start_drama_demo_at_cursor(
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

    /// Evaluates `ItemEventCheck` (`SLUS_202.28` `0x001ae1f0`, `Event/item.c:300-316`) for
    /// `item_id` against the current stage's `Event_List` and `ev_pos` without mutating flags
    /// or inventory.
    ///
    /// Called by `event_item_use` (`0x001d3840`, `Item/otn_itemmain.c:1599-1617`) and
    /// `combine_item_use` (`0x001d38d0`, `Item/otn_itemmain.c:1624-1656`) BEFORE closing the
    /// Inventory screen:
    /// - `Some(work_no)` -> valid contextual trigger; close Inventory and queue `item_use_id`.
    /// - `None` (`-1` on PS2) -> stay in Inventory and display `item_msg_e.mes[0x10]`
    ///   (`"It looks like I can't use that here."`).
    #[must_use]
    pub fn item_event_check(&self, sim: &SimulationCore, item_id: u8) -> Option<usize> {
        if item_id == 0 {
            return None;
        }
        let stage_id = sim.scenario.current_stage;
        let (draw_env, is_dark_room) = crate::lighting::resolve_room_night_or_day(
            stage_id,
            &sim.scenario.current_room,
            sim.scenario.is_current_stage_dark(),
        );
        let bg_spot_active = crate::lighting::is_bg_spot_active_for_room(
            &sim.scenario.current_room,
            sim.scenario.has_flashlight(),
        );
        let eval_input = crate::events::triggers::EventEvalInput {
            player_pos: sim.scenario.player_position.to_array(),
            player_rot_y: sim.scenario.player_yaw,
            action_pressed: false,
            used_item_id: Some(item_id),
            is_dark_room,
            flashlight_on: sim.scenario.is_flashlight_active(),
            draw_env,
            bg_spot_active,
            action_difficulty: sim.scenario.action_difficulty,
            ..crate::events::triggers::EventEvalInput::default()
        };

        if stage_id <= 27 {
            if let Some(act1) = crate::events::stages_act1::act1_stage_descriptor(stage_id as u8) {
                return crate::events::triggers::event_check(
                    act1.event_list,
                    &[],
                    act1.ev_pos,
                    &sim.scenario.flags,
                    &sim.scenario.inventory_mgr,
                    &eval_input,
                );
            }
        }
        if let Some(act2) = crate::events::stages_act2::stage_table_act2(stage_id) {
            return crate::events::triggers::event_check(
                act2.event_list,
                &[],
                act2.pos_list,
                &sim.scenario.flags,
                &sim.scenario.inventory_mgr,
                &eval_input,
            );
        }
        None
    }

    /// Returns `true` when `EventEngine` is waiting in `ev_e_step == 2` for a standalone `.mes`
    /// message dismissal (`EventExecDoor` `0x001a9f20`, `EventExecMessage` `0x001a9cc0`,
    /// `EventExecItem` `0x001aa260` step `2`, or `EventExecChizuFail` `0x001aae40`).
    #[must_use]
    pub const fn is_waiting_for_standalone_message(&self) -> bool {
        self.event_engine.is_waiting_for_standalone_message()
    }

    /// Returns `true` if `ItemEventCheck` (`SLUS_202.28` `0x001ae1f0`) matches an active stage
    /// event trigger for `item_id` at the player's current position, facing, lighting, and flags.
    #[must_use]
    pub fn can_use_item_here(&self, sim: &SimulationCore, item_id: u8) -> bool {
        self.item_event_check(sim, item_id).is_some()
    }
}
