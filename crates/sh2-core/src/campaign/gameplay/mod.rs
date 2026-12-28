//! Active-gameplay (`EventMain` `0x001a7810` / `EventMainStandard` `0x001a7b50`) and
//! new-game prologue (`PlayableMain` step `0` `0x0020b414`) handlers for [`CampaignOrchestrator`].

mod active;
mod ending_hooks;
mod prog_step;

#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_graveyard;

pub(crate) use active::run_active_gameplay;

use crate::campaign::cutscene_handoff::DramaDemoTrigger;
use crate::campaign::io::{CampaignEffects, CampaignTickInput};
use crate::campaign::retail_events::tick_retail_stage_events;
use crate::campaign::stage_loader::{
    resolve_outdoor_area_block, resolve_stage_manifest, room_id_matches_outdoor_block,
};
use crate::campaign::state::{
    CampaignPhase, ConnectStep, OverlayMenuKind, RoomLoadTarget, ScreenFadeState,
    MAIN_SCENARIO_START_STAGE, WISH_SCENARIO_START_STAGE,
};
use crate::config::{ActionDifficulty, RiddleDifficulty};
use crate::events::engine::{EventEngine, EventEngineEffects, StageTransitionCommand};
use crate::events::stages_act1::act1_stage_descriptor;
use crate::events::stages_act2::stage_table_act2;
use crate::events::triggers::EventEvalInput;
use crate::events::{ClearData, Sh2Rng};
use crate::scenario::ScenarioKind;
use crate::simulation::SimulationCore;
use crate::types::ItemListEntry;
use crate::world::OutdoorTileStreamer;

/// Outcome of a single [`step_active_gameplay`] tick.
pub(crate) enum GameplayStepOutcome {
    /// Remain in [`CampaignPhase::ActiveGameplay`].
    Continue,
    /// Player HP reached `<= 0.0` (`PlayerEventJamesDeadly` `0x001a78a8`): enter `GameOver`.
    EnterGameOver,
    /// Player opened an overlay menu (`Map`, `Inventory`, `Options`, `Memo`, `Pause`).
    OpenOverlay(OverlayMenuKind),
    /// Red Square save point opened the Save screen with its `m_card_x_msg_e.mes` location ID
    /// (`SLUS_202.28` `SetSavePointName` `0x002479d0`, `MC/savedata.c:17-22`).
    OpenSavePoint(u8),
    /// Stage program requested opening a specific Area Map sheet (`sh2pc.exe` `FUN_0049c580`
    /// `0x0049c580` + `FUN_0049e060` `0x0049e060`, e.g., Stage 2 `ev_prog[4]` -> `map_id = 2`).
    OpenProgramMap(u8),
    /// `EventExecMove` (`0x001aa670`) requested a door/room/stage transition.
    RequestTransition {
        current_stage: u16,
        command: StageTransitionCommand,
    },
    /// `StageProgramRunner` (`ev_prog`) requested launching a real-time `.dds` cutscene (`p_demo`).
    StartDemo(DramaDemoTrigger),
    /// `p_game_end` triggered an ending sequence (`GameendMain` `0x001c4830`).
    TriggerEnding(u16),
}

/// Executes `PlayableMain` step `0` (`0x0020b414`: `FlagInit` `sh2pc.exe` `0x0048aa3e..0x0048af60`,
/// `ItemDataInit`, `ScreenEffectFadeStart(2)`) and returns the initial [`CampaignPhase::RoomLoading`] phase.
#[allow(clippy::too_many_arguments)]
pub(crate) fn run_prologue(
    sim: &mut SimulationCore,
    event_engine: &mut EventEngine,
    outdoor_streamer: &mut OutdoorTileStreamer,
    fade: &mut ScreenFadeState,
    scenario: ScenarioKind,
    action_difficulty: ActionDifficulty,
    riddle_difficulty: RiddleDifficulty,
    clear_data: ClearData,
    rng_seed: u32,
) -> CampaignPhase {
    sim.select_scenario(scenario);
    sim.scenario.action_difficulty = action_difficulty;
    sim.scenario.riddle_difficulty = riddle_difficulty;
    let base_max_hp = crate::scenario::player_base_max_hp(scenario, action_difficulty);
    sim.scenario.max_health = base_max_hp;
    sim.scenario.health = base_max_hp;
    sim.scenario.ending_tracker = crate::endings::EndingPointTracker::default();
    match scenario {
        ScenarioKind::LetterFromSilentHeaven => {
            let mut rng = Sh2Rng::new(rng_seed);
            let effective_riddle = crate::events::init_new_game(
                &mut sim.scenario.flags,
                &mut sim.scenario.puzzle_state,
                &mut rng,
                riddle_difficulty,
                action_difficulty,
                clear_data,
            );
            // Propagate Extra Riddle unlock (`sh2pc.exe` `0x0048aa78`: `movb $0x3, 0x1dbbff5`).
            sim.scenario.riddle_difficulty = effective_riddle;
        }
        ScenarioKind::BornFromAWish => {
            // `sh2pc.exe` `FlagInit` (`0x0048aa3e`): `orl $0x1000020, 0x1f7a9e0` (flags 5 & 24).
            crate::events::init_new_game_wish(
                &mut sim.scenario.flags,
                &mut sim.scenario.puzzle_state,
            );
        }
    }

    let start_stage = match scenario {
        ScenarioKind::LetterFromSilentHeaven => MAIN_SCENARIO_START_STAGE,
        ScenarioKind::BornFromAWish => WISH_SCENARIO_START_STAGE,
    };
    // Retail SH2 / SH2:EE transitions New Game straight from black screen into opening FMV
    // (`toilet.bik`) without displaying the `NOW LOADING...` footstep screen (`SH2-150`).
    let show_loading_screen = false;
    let manifest = resolve_stage_manifest(start_stage, None, false, show_loading_screen);
    event_engine.reset();
    outdoor_streamer.reset();
    fade.set_black_immediate();
    CampaignPhase::RoomLoading {
        target: RoomLoadTarget {
            stage_id: start_stage,
            room_override: Some(manifest.room_id),
            spawn_pos: sim.scenario.player_position.to_array(),
            spawn_yaw: sim.scenario.player_yaw,
            is_connected_stage: false,
            show_loading_screen,
        },
        connect_step: ConnectStep::StageOverlay,
        assets_ready: false,
    }
}

/// Plans outdoor multi-tile streaming (`LoadBgSync` `0x0020b240` / `loadBgAll_PrepareAround`
/// `0x002715d0` / `loadBgCommon_SetInfo` `0x00251e40`; `sh2pc.exe` `FUN_00402d00` `0x00402d00` &
/// `FUN_00514420`) around James's live world `(x, z)` and updates the active outdoor tile room ID +
/// `.cam` rails without firing a destructive single-tile `effects.load_room` sync reload (`SH2-183`,
/// `SH2-196`).
///
/// Retail `SLUS_202.28` `GameMain` (`0x0020a860`) and `PlayableMain` (`0x0020b3c0` case `4`
/// `gamemain.c:467` and case `0xe` `gamemain.c:606`) invoke `loadBgCommon_SetInfo` +
/// `LoadBgSync(0, 1)` on every frame across `ActiveGameplay`, `DramaDemo` (where `DdsPlay`
/// `0x001b1980` updates `_sh2jms->pos`), and `FmvPlayback` (e.g. `hakaba.bik` before `haka_agl.dds`),
/// keeping all surrounding outdoor tiles streamed and resident throughout cutscenes.
pub(super) fn sync_outdoor_streaming(
    sim: &mut SimulationCore,
    outdoor_streamer: &mut OutdoorTileStreamer,
    prefer_sh2ee: bool,
    effects: &mut CampaignEffects,
) {
    let stage_id = sim.scenario.current_stage;
    let player_pos_arr = sim.scenario.player_position.to_array();
    let mut tile_changed = false;
    if let Some((area, block_no)) = resolve_outdoor_area_block(stage_id, player_pos_arr) {
        if !room_id_matches_outdoor_block(&sim.scenario.current_room, area, block_no) {
            let tile_room_id = format!("{}{block_no:02}", area.prefix());
            sim.scenario.set_current_room(&tile_room_id);
            tile_changed = true;
        }
    }
    if let Some(plan) = outdoor_streamer.plan_if_changed(
        stage_id,
        sim.scenario.player_position.x,
        sim.scenario.player_position.z,
    ) {
        let _ = sim.sync_outdoor_camera_plan(&plan, prefer_sh2ee);
        effects.outdoor_plan = Some(plan);
    } else if tile_changed {
        let active_room = sim.scenario.current_room.clone();
        let _ = sim.switch_outdoor_tile_room(&active_room, prefer_sh2ee);
    }
}

pub(super) fn tick_stage_events(
    event_engine: &mut EventEngine,
    sim: &mut SimulationCore,
    stage_id: u16,
    scratch_stage_items: &mut Vec<ItemListEntry>,
    cached_stage_items_id: &mut Option<u16>,
    eval_input: &EventEvalInput,
    input: &CampaignTickInput,
) -> EventEngineEffects {
    let anim_success_frame = sim.is_event_anim_at_success_frame();
    let anim_ended = sim.is_event_anim_finished();
    if stage_id <= 27 {
        if let Some(act1) = act1_stage_descriptor(stage_id as u8) {
            if *cached_stage_items_id != Some(stage_id) {
                scratch_stage_items.clear();
                scratch_stage_items.extend(act1.item_list.iter().map(|e| e.to_item_list_entry()));
                *cached_stage_items_id = Some(stage_id);
            }
            let event_list =
                crate::events::stage_programs::act1_apartments::apply_fire_escape_key_fix(
                    stage_id as u8,
                    act1.event_list,
                    input.enable_sh2ee_world_fixes,
                );
            return tick_retail_stage_events(
                event_engine,
                event_list.as_ref(),
                scratch_stage_items,
                act1.ev_pos,
                stage_id as u8,
                eval_input,
                input.message_dismissed,
                anim_success_frame,
                anim_ended,
                &mut sim.scenario.flags,
                &mut sim.scenario.inventory_mgr,
            );
        }
    }
    if let Some(act2) = stage_table_act2(stage_id) {
        if *cached_stage_items_id != Some(stage_id) {
            scratch_stage_items.clear();
            scratch_stage_items.extend(act2.retail_items.iter().map(|e| e.to_ps2_clamped()));
            *cached_stage_items_id = Some(stage_id);
        }
        return tick_retail_stage_events(
            event_engine,
            act2.event_list,
            scratch_stage_items,
            act2.pos_list,
            stage_id as u8,
            eval_input,
            input.message_dismissed,
            anim_success_frame,
            anim_ended,
            &mut sim.scenario.flags,
            &mut sim.scenario.inventory_mgr,
        );
    }
    EventEngineEffects::default()
}
