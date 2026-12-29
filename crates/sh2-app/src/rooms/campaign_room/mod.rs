//! Thin shell controller for the unified start-to-credits Campaign Game Loop (`SH2-112`).
//!
//! All lifecycle state transitions, `connectMain` staging, `EventMainStandard` evaluation,
//! cutscene handoffs, and outdoor `LoadBg` planning live in `sh2_core::campaign::CampaignOrchestrator`.

pub(crate) mod ambient_voice;
pub(crate) mod boat;
pub(crate) mod cutaway;
mod effects;
mod hud;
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

use std::time::Duration;
use winit::keyboard::KeyCode;

use crate::rooms::combat_arena::CombatArenaRoomController;
use crate::rooms::RoomController;
use crate::state::AppState;
use sh2_core::campaign::{CampaignEffects, CampaignOrchestrator, CampaignPhase, OverlayMenuKind};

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

/// Routes a rising-edge Confirm (`KeyE` / `Enter` / `Space` / gamepad `South`) or Cancel
/// (`Backspace` / gamepad `East`) input through [`messages::CampaignMessageState`] and into
/// [`sh2_core::campaign::CampaignTickInput`], matching PS2 `EventCheck` (`0x001a7ed0`) and
/// `EventExecMessage` (`0x001a9cc0`) / `fontNextMessage` (`0x001b9cb0`) / `fontGetStatus`
/// (`0x001b9e30`).
///
/// Returns `true` when the input was consumed by an active standalone message or FMV skip
/// (preventing the same press from leaking into `action_pressed` or combat input).
pub(crate) fn apply_campaign_confirm_or_cancel(
    campaign_messages: &mut messages::CampaignMessageState,
    pending: &mut sh2_core::campaign::CampaignTickInput,
    in_fmv: bool,
    confirm_edge: bool,
    cancel_edge: bool,
) -> bool {
    if !confirm_edge && !cancel_edge {
        return false;
    }
    if in_fmv {
        pending.cancel_pressed = true;
        return true;
    }
    match campaign_messages.handle_dismiss_input() {
        messages::MessageInputOutcome::AdvancedPage => true,
        messages::MessageInputOutcome::Dismissed => {
            pending.message_dismissed = true;
            true
        }
        messages::MessageInputOutcome::NotActive => {
            if let Some(choice) = campaign_messages.active_yes_no_selected() {
                // `EvSubQuestion` (`0x004a2330`) / `fontGetYesNo` (`0x0047ed70`):
                // Confirm with `No` (`1`) selected or Cancel routes `cancel_pressed` (`PROG_KEY_B`);
                // Confirm with `Yes` (`0`) selected routes `action_pressed` (`PROG_KEY_A`).
                if cancel_edge || (confirm_edge && choice != 0) {
                    pending.cancel_pressed = true;
                } else if confirm_edge {
                    pending.action_pressed = true;
                }
                return true;
            }
            if confirm_edge {
                pending.action_pressed = true;
                pending.confirm_terminal_exit = true;
            }
            if cancel_edge {
                pending.cancel_pressed = true;
            }
            false
        }
    }
}

/// Clears discrete button edges on a [`sh2_core::GamepadSnapshot`] consumed during an active
/// FMV or `DramaDemo` cutscene so no button edges (`START`/`B`/`A`/`SELECT`/etc.) can leak into
/// `CombatArenaRoomController` on the same frame when the cutscene exits to `ActiveGameplay`
/// (`SH2-340`).
fn clear_cutscene_gamepad_edges(gp: &mut sh2_core::GamepadSnapshot) {
    gp.action_pressed = false;
    gp.action_triggered = false;
    gp.cancel_pressed = false;
    gp.cancel_triggered = false;
    gp.skip_pressed = false;
    gp.inventory_pressed = false;
    gp.start_triggered = false;
    gp.pause_pressed = false;
    gp.map_pressed = false;
    gp.light_toggle_pressed = false;
    gp.quick_turn_pressed = false;
    gp.camera_mode_cycle_pressed = false;
    gp.shoulder_swap_pressed = false;
    gp.guard_pressed = false;
    gp.dpad_triggered_mask = 0;
    gp.l1_triggered = false;
    gp.r1_triggered = false;
    gp.raw_ps2_bit_triggered = 0;
}

/// Applies a polled [`sh2_core::GamepadSnapshot`] to Campaign Confirm/Cancel/Skip input and
/// suppresses consumed action/cancel/skip buttons from leaking into `CombatArenaRoomController`
/// on the same frame (e.g., when skipping a `DramaDemo` or dismissing a message unlocks the
/// player on that tick, `SH2-213`, `SH2-340`).
pub(crate) fn apply_campaign_gamepad_snapshot(
    campaign_messages: &mut messages::CampaignMessageState,
    pending: &mut sh2_core::campaign::CampaignTickInput,
    in_fmv: bool,
    in_drama_demo: bool,
    gp: &mut sh2_core::GamepadSnapshot,
) -> bool {
    if in_fmv || in_drama_demo {
        // `sh2pc.exe` `EvSubDemo` (`FUN_004a2110` `0x004a2110`, `sh2pc_004a0000.c:1445`):
        // skip (`START` / `skip_pressed`) and `B`/`Circle` (`cancel_triggered`) skip `DramaDemo`
        // (FMV additionally accepts `A`/`Cross` `action_triggered`). Scrub all discrete button
        // edges on `gp` so zero edges leak into the first gameplay frame (`SH2-340`).
        let skip_triggered =
            gp.skip_pressed || gp.cancel_triggered || (in_fmv && gp.action_triggered);
        if skip_triggered {
            pending.cancel_pressed = true;
        }
        clear_cutscene_gamepad_edges(gp);
        return skip_triggered;
    }
    let consumed = apply_campaign_confirm_or_cancel(
        campaign_messages,
        pending,
        false,
        gp.action_triggered,
        gp.cancel_triggered,
    );
    if consumed {
        gp.action_pressed = false;
        gp.action_triggered = false;
        gp.cancel_pressed = false;
        gp.cancel_triggered = false;
    }
    consumed
}

/// Forwards gamepad D-pad and left-stick directional input into `pending.prog_dir_down` while an
/// interactive cutaway, stage program, or elevator panel is active (`SH2-254`), returning the
/// current frame's gamepad directional held mask (`PROG_KEY_*`) so `tick.rs` can OR it into
/// `tick_input.prog_dir_held` without latching released gamepad axes into keyboard held state.
///
/// Tracks `prev_stick_mask` across frames so holding the left stick fires a single rising-edge
/// `prog_dir_down` on initial deflection rather than repeating every frame.
///
/// Analog deadzone threshold `27.0 / 128.0` (`≈ 0.2109`) matches `sh2pc.exe` `FUN_004a2a50`
/// (`0x004a2b7c..0x004a2bd4`, raw axis `0..=255` centered at `128` with neutral band `0x65..0x9b`
/// = `101..155`).
pub(crate) fn apply_campaign_gamepad_directions(
    pending: &mut sh2_core::campaign::CampaignTickInput,
    prev_stick_mask: &mut u32,
    prog_or_elevator_active: bool,
    gp: &mut sh2_core::GamepadSnapshot,
) -> u32 {
    if !prog_or_elevator_active {
        *prev_stick_mask = 0;
        return 0;
    }
    const STICK_DEADZONE: f32 = 27.0 / 128.0;
    let mut stick_mask = 0u32;
    if gp.raw_left_stick_y > STICK_DEADZONE {
        stick_mask |= sh2_core::events::PROG_KEY_UP;
    } else if gp.raw_left_stick_y < -STICK_DEADZONE {
        stick_mask |= sh2_core::events::PROG_KEY_DOWN;
    }
    if gp.raw_left_stick_x < -STICK_DEADZONE {
        stick_mask |= sh2_core::events::PROG_KEY_LEFT;
    } else if gp.raw_left_stick_x > STICK_DEADZONE {
        stick_mask |= sh2_core::events::PROG_KEY_RIGHT;
    }
    let stick_edges = stick_mask & !*prev_stick_mask;
    *prev_stick_mask = stick_mask;
    let combined_held = gp.dpad_held_mask | stick_mask;
    pending.prog_dir_down |= gp.dpad_triggered_mask | stick_edges;
    gp.quick_turn_pressed = false;
    gp.raw_left_stick_x = 0.0;
    gp.raw_left_stick_y = 0.0;
    combined_held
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
        let in_fmv = state
            .campaign_orchestrator
            .as_ref()
            .is_some_and(|o| matches!(o.phase, CampaignPhase::FmvPlayback { .. }));
        if in_fmv {
            if !pressed {
                // Never swallow key-release events while an FMV is playing; otherwise releasing
                // `W`/`A`/`S`/`D` during the movie leaves `state.key_forward` latched on exit (`SH2-227`).
                CombatArenaRoomController::handle_key_input(state, key_code, false, repeat);
            } else if !repeat
                && matches!(
                    key_code,
                    KeyCode::Escape
                        | KeyCode::Backspace
                        | KeyCode::Space
                        | KeyCode::Enter
                        | KeyCode::NumpadEnter
                )
            {
                state.campaign_pending_input.cancel_pressed = true;
            }
            return;
        }

        let cutaway_or_prog_active = cutaway::has_active_cutaway(state)
            || state.sim_core.scenario.prog_runner.is_running()
            || state.sim_core.scenario.active_elevator.is_some();

        if cutaway_or_prog_active {
            let dir_bit = match key_code {
                KeyCode::ArrowUp | KeyCode::KeyW => sh2_core::events::PROG_KEY_UP,
                KeyCode::ArrowDown | KeyCode::KeyS => sh2_core::events::PROG_KEY_DOWN,
                KeyCode::ArrowLeft | KeyCode::KeyA => sh2_core::events::PROG_KEY_LEFT,
                KeyCode::ArrowRight | KeyCode::KeyD => sh2_core::events::PROG_KEY_RIGHT,
                _ => 0,
            };
            if dir_bit != 0 {
                if pressed {
                    if !repeat {
                        if (dir_bit
                            & (sh2_core::events::PROG_KEY_LEFT | sh2_core::events::PROG_KEY_RIGHT))
                            != 0
                            && state.campaign_messages.toggle_yes_no_selection()
                        {
                            return;
                        }
                        state.campaign_pending_input.prog_dir_down |= dir_bit;
                    }
                    state.campaign_pending_input.prog_dir_held |= dir_bit;
                } else {
                    state.campaign_pending_input.prog_dir_held &= !dir_bit;
                    // Always clear the corresponding held locomotion key on release so releasing
                    // `W`/`A`/`S`/`D` during an event program (e.g. Stage 5 `cb05` `ev_prog[3]`)
                    // never leaves James walking autonomously when control returns (`SH2-227`).
                    CombatArenaRoomController::handle_key_input(state, key_code, false, repeat);
                }
                return;
            }
        }

        if pressed && !repeat {
            match key_code {
                KeyCode::KeyE | KeyCode::Enter | KeyCode::Space => {
                    let consumed = apply_campaign_confirm_or_cancel(
                        &mut state.campaign_messages,
                        &mut state.campaign_pending_input,
                        false,
                        true,
                        false,
                    );
                    if consumed || cutaway_or_prog_active || key_code != KeyCode::Space {
                        return;
                    }
                }
                KeyCode::Backspace => {
                    let consumed = apply_campaign_confirm_or_cancel(
                        &mut state.campaign_messages,
                        &mut state.campaign_pending_input,
                        false,
                        false,
                        true,
                    );
                    if consumed || cutaway_or_prog_active {
                        return;
                    }
                }
                KeyCode::KeyM => {
                    state.campaign_pending_input.overlay_toggle = Some(OverlayMenuKind::Map);
                    return;
                }
                KeyCode::KeyI | KeyCode::Tab => {
                    state.campaign_pending_input.overlay_toggle = Some(OverlayMenuKind::Inventory);
                    return;
                }
                _ => {}
            }
        }
        CombatArenaRoomController::handle_key_input(state, key_code, pressed, repeat);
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
