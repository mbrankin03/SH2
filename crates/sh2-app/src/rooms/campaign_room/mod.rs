//! Thin shell controller for the unified start-to-credits Campaign Game Loop (`SH2-112`).
//!
//! All lifecycle state transitions, `connectMain` staging, `EventMainStandard` evaluation,
//! cutscene handoffs, and outdoor `LoadBg` planning live in `sh2_core::campaign::CampaignOrchestrator`.

pub(crate) mod ambient_voice;
pub(crate) mod boat;
pub(crate) mod cutaway;
mod effects;
mod hud;
mod hud_credits;
mod hud_gameover;
pub(crate) mod input;
pub(crate) mod loader;
pub(crate) mod messages;
pub(crate) mod npcs;
pub(crate) mod pickups;
mod player_damage;
pub(crate) mod props;
#[cfg(test)]
mod props_visual_tests;
pub(crate) mod stage_models;
#[cfg(test)]
mod tests;
mod tick;

pub(crate) use input::{
    apply_campaign_confirm_or_cancel, apply_campaign_gamepad_directions,
    apply_campaign_gamepad_snapshot,
};

use std::time::Duration;
use winit::keyboard::KeyCode;

use crate::rooms::RoomController;
use crate::state::AppState;
use sh2_core::campaign::{CampaignEffects, CampaignOrchestrator};

/// Advances [`CampaignOrchestrator`] by one frame only when `!is_paused`, returning
/// `Some(CampaignEffects)` when stepped and `None` while any overlay/pause menu is open.
///
/// Matches `SLUS_202.28` `PlayableMain` (`0x0020b3c0`, `gamemain.c:462-636`), `ChizuMain`
/// (`0x001c6b90`, `Event/chizu.c:23-165`), `PauseDisp` (`0x00298bb0`, `pause.c:89-217`), and
/// retail `sh2pc.exe` `FUN_0049e2e0` (`0x0049e2e0`) / `FUN_00401700` (`0x00401700`): opening
/// or closing Map (`M`), Pause, Inventory, Memo, Save/Load, or Options never evicts or reloads
/// resident 3D stage/NPC/prop models (`SH2-210`).
pub(crate) fn step_campaign_orchestrator_if_unpaused(
    orch: &mut CampaignOrchestrator,
    sim_core: &mut sh2_core::SimulationCore,
    tick_input: &sh2_core::campaign::CampaignTickInput,
    campaign_dt_sec: f32,
    streaming_mode: sh2_core::config::OutdoorStreamingMode,
    delayed_fade_in: bool,
    is_paused: bool,
) -> Option<CampaignEffects> {
    orch.outdoor_streamer.set_mode(streaming_mode);
    orch.delayed_fade_in_fix = delayed_fade_in;
    if is_paused {
        None
    } else {
        Some(orch.step(sim_core, tick_input, campaign_dt_sec))
    }
}

/// Thin [`RoomController`] bridging [`CampaignOrchestrator`] to `wgpu`, audio, FMV, and UI.
pub(crate) struct CampaignRoomController;

impl CampaignRoomController {
    /// Initializes a fresh [`CampaignOrchestrator`] on `AppState` when launching a campaign
    /// from the Title Screen (`NewGame` or `Continue`).
    pub(crate) fn start_session(state: &mut AppState, is_continue: bool) {
        let scenario = state.menu_ctrl.title_sm.selected_scenario;
        let (action_diff, riddle_diff) = if is_continue {
            let action = state.sim_core.scenario.action_difficulty;
            let riddle = state.sim_core.scenario.riddle_difficulty;
            state.menu_ctrl.title_sm.action_difficulty = action;
            state.menu_ctrl.title_sm.riddle_difficulty = riddle;
            state
                .menu_ctrl
                .options_menu
                .draft_config
                .game
                .action_difficulty = action;
            state
                .menu_ctrl
                .options_menu
                .draft_config
                .game
                .riddle_difficulty = riddle;
            (action, riddle)
        } else {
            let action = state.menu_ctrl.title_sm.action_difficulty;
            let riddle = state.menu_ctrl.title_sm.riddle_difficulty;
            state.sim_core.scenario.action_difficulty = action;
            state.sim_core.scenario.riddle_difficulty = riddle;
            state
                .menu_ctrl
                .options_menu
                .draft_config
                .game
                .action_difficulty = action;
            state
                .menu_ctrl
                .options_menu
                .draft_config
                .game
                .riddle_difficulty = riddle;
            (action, riddle)
        };
        let streaming_mode = state
            .menu_ctrl
            .options_menu
            .original_config
            .video
            .outdoor_streaming_mode;
        let delayed_fade_in = state
            .menu_ctrl
            .options_menu
            .original_config
            .game
            .enable_delayed_fade_in;

        state.async_loader.cancel_active_preserving_prewarm();
        state.drama_demo_session = None;
        // Stop any active cutscene/ambient voice stream immediately (`shSdCall(0x3f4)`) so
        // dialogue never bleeds across session restarts or QA tour stop warps (`SH2-426`).
        if let Some(ref mut eng) = state.audio_engine {
            eng.stop_voice(Duration::ZERO);
            eng.stop_radio_tracks();
        }
        state.campaign_ambient_voice.clear();
        crate::rooms::fmv_player::stop_active_fmv_session(state);
        state.campaign_credits_seq = None;
        state.bgm_stage_override = None;
        state.bgm_manager.stop_all(state.audio_engine.as_mut());
        state.se_pool.reset();
        state.chainsaw_sfx.stop();
        state.standalone_stage_audio.reset();
        if let Some(ref mut bank) = state.audio_bank {
            bank.stop_all_gameplay_se();
        }
        crate::audio_dispatch::sync_se_pool_3d_bank(state);

        let orchestrator = if is_continue {
            let stage = state.sim_core.scenario.current_stage.max(2);
            let room = Some(state.sim_core.scenario.current_room.clone());
            let pos = state.sim_core.scenario.player_position.to_array();
            let yaw = state.sim_core.scenario.player_yaw;
            CampaignOrchestrator::from_saved_stage(
                stage,
                room,
                pos,
                yaw,
                streaming_mode,
                delayed_fade_in,
            )
        } else {
            let clear_profile =
                sh2_core::campaign::ClearDataProfile::load_from_dir(&state.menu_ctrl.save_dir);
            let rng_seed = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| (d.as_secs() as u32) ^ d.subsec_nanos().rotate_left(13))
                .unwrap_or(0x2001_0924);
            CampaignOrchestrator::new_game_with_clear_data(
                scenario,
                action_diff,
                riddle_diff,
                clear_profile.clear_data,
                rng_seed,
                streaming_mode,
                delayed_fade_in,
            )
        };

        state.campaign_orchestrator = Some(orchestrator);
        state.campaign_loaded_room = None;
        state.outdoor_tile_pool.clear();
        state.campaign_pending_input = Default::default();
        state.campaign_messages.reset();
        state.campaign_npcs.clear();
        state.campaign_stage_props.clear();
        state.campaign_stage_models.clear();
        state.campaign_room_fake_spot = None;
        state.campaign_pickups.clear();

        // Reset transient per-session runtime state (`boss_events`, `event_flags`, `active_elevator`,
        // `prog_runner`, `cutaway_overlay`, `event_main_sys_flags`, `can_quicksave`,
        // `ap88_water_drain`) while preserving loaded `flags` and `puzzle_state` (`SH2-451`).
        state.sim_core.scenario.reset_transient_runtime();
        state.ap88_water_drain.reset();

        // Initialize or restore live combat/animation/UI state so loading a save or starting a new
        // game after dying never inherits `CombatMode::Dead`, `0 HP`, `animation_locked`, a stale
        // weapon, or a stale `DAT_0079b830 = 0` quicksave lock from a prior session (`SH2-226`, `SH2-421`).
        let initial_weapon = reset_scenario_for_session(
            &mut state.sim_core.scenario,
            scenario,
            action_diff,
            state.combat_arena.player.weapon,
            is_continue,
        );
        state.combat_arena.reset_for_session(
            state.sim_core.scenario.health,
            state.sim_core.scenario.max_health,
            initial_weapon,
        );
        state.sim_core.animation_locked = false;
        state.upper_body_split_active = false;
        state.last_combat_anim_key = None;
        state.last_combat_anim_frame = 0.0;
        state.ingame_menus.gameover = sh2_ui::GameOverScreen::new();
        state.ingame_menus.red_cross = sh2_ui::inventory::RedCrossIconState::new();
        state.clear_held_gameplay_keys();

        state
            .sim_core
            .scenario
            .cutaway_overlay
            .set_picture(None, &state.sim_core.scenario.flags);
        tracing::info!(
            "[Campaign] Started unified campaign session (scenario={:?}, continue={})",
            scenario,
            is_continue
        );
    }
}

impl RoomController for CampaignRoomController {
    fn handle_key_input(state: &mut AppState, key_code: KeyCode, pressed: bool, repeat: bool) {
        input::handle_campaign_key_input(state, key_code, pressed, repeat);
    }

    fn tick_and_render_3d(
        state: &mut AppState,
        dt: Duration,
        dt_sec: f32,
        aspect: f32,
        grain_pct: u32,
        is_paused: bool,
        is_in_game: bool,
    ) {
        tick::tick_and_render_3d(state, dt, dt_sec, aspect, grain_pct, is_paused, is_in_game);
    }

    fn render_hud(
        state: &mut AppState,
        encoder: &mut wgpu::CommandEncoder,
        surface_view: &wgpu::TextureView,
    ) {
        hud::render_hud(state, encoder, surface_view);
    }
}

/// Resets `ScenarioState` HP, weapon grip, and retail PC `DAT_0079b830` (`can_quicksave`,
/// `sh2pc.exe` `FUN_00408260` `0x00408315`) when starting a New Game (`!is_continue`) or
/// continuing from a loaded save (`is_continue`).
pub(crate) fn reset_scenario_for_session(
    scenario: &mut sh2_core::scenario::ScenarioState,
    scenario_kind: sh2_core::scenario::ScenarioKind,
    action_diff: sh2_core::config::ActionDifficulty,
    current_weapon: sh2_core::combat::WeaponGrip,
    is_continue: bool,
) -> sh2_core::combat::WeaponGrip {
    if !is_continue {
        let base_max_hp = sh2_core::scenario::player_base_max_hp(scenario_kind, action_diff);
        scenario.max_health = base_max_hp;
        scenario.health = base_max_hp;
        // Retail PC `FUN_00408260` (`sh2pc.exe` `0x00408315`): restore `DAT_0079b830 = 1`
        // on New Game so a prior boss lock or `DAT_01fb8117` death latch never leaks across sessions.
        scenario.can_quicksave = true;
        sh2_core::combat::WeaponGrip::None
    } else {
        let max_hp = if scenario.max_health.is_finite() && scenario.max_health > 0.0 {
            scenario.max_health
        } else {
            sh2_core::scenario::player_base_max_hp(scenario_kind, action_diff)
        };
        scenario.max_health = max_hp;
        if !scenario.health.is_finite() || scenario.health <= 0.0 {
            scenario.health = max_hp;
        }
        let still_owned =
            sh2_core::combat::CombatController::weapon_grip_to_item_id(current_weapon)
                .is_some_and(|id| scenario.inventory_mgr.has_item(id));
        if still_owned {
            current_weapon
        } else {
            sh2_core::combat::WeaponGrip::None
        }
    }
}
