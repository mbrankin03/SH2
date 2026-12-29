//! Thin `sh2-app` runtime wiring for `--qa-tour <playlist>` interactive guided QA playlists (`SH2-379`).
//!
//! Zero overhead and zero impact on normal gameplay when `--qa-tour` is not passed (`state.qa_tour == None`).

mod boss_status;
mod render;
#[cfg(test)]
mod tests;

use std::str::FromStr;

use sh2_core::campaign::{
    CampaignEffects, CampaignOrchestrator, CampaignPhase, DramaDemoTrigger, PS2_DEFAULT_FADE_SPEED,
};
use sh2_core::combat::{CombatController, CombatMode, WeaponGrip};
use sh2_core::cutscene::find_drama_demo_by_id;
use sh2_core::event_camera::PostSequenceRestorePolicy;
use sh2_core::events::{
    init_new_game, init_new_game_wish, ClearData, Sh2Rng, PROG_KEY_LEFT, PROG_KEY_RIGHT,
};
use sh2_core::inventory::InventoryManager;
use sh2_core::scenario::{player_base_max_hp, PlayableCharacter, ScenarioKind, ScenarioState};
use sh2_core::GamepadSnapshot;
use sh2_debug::{QaTourPlaylistKind, QaTourSession, QaTourStop};
use winit::keyboard::KeyCode;

use crate::state::AppState;

pub(crate) use render::{render_qa_tour_hud_if_active, QaTourSurface};

/// Firearm grips and their indices in `CombatController::{loaded_rounds, spare_rounds}`.
const FIREARM_SLOTS: [(usize, WeaponGrip); 4] = [
    (0, WeaponGrip::Handgun),
    (1, WeaponGrip::Shotgun),
    (2, WeaponGrip::HuntingRifle),
    (3, WeaponGrip::MariaRevolver),
];

/// Pure input gate ensuring `--qa-tour` shortcuts never fire while Title/Pause/In-Game menus,
/// Photo Mode, Bug Reporter, or Dev Console are open.
#[inline]
#[must_use]
pub(crate) const fn should_accept_qa_tour_input(
    in_game_active: bool,
    pause_menu_open: bool,
    ingame_menu_open: bool,
    photo_mode_active: bool,
    bug_reporter_open: bool,
    dev_console_open: bool,
) -> bool {
    in_game_active
        && !pause_menu_open
        && !ingame_menu_open
        && !photo_mode_active
        && !bug_reporter_open
        && !dev_console_open
}

/// Resolves the explicit room override for a [`QaTourStop`](sh2_debug::QaTourStop), defaulting
/// to the cutscene's retail `DramaDemoPlayInfo::stage_name` when `stop.room_id` is `None` (`SH2-411`).
#[must_use]
fn resolve_qa_tour_room_override(stop: &sh2_debug::QaTourStop) -> Option<String> {
    stop.room_id
        .or_else(|| {
            stop.cutscene_id
                .and_then(find_drama_demo_by_id)
                .map(|d| d.stage_name)
        })
        .map(str::to_string)
}

/// Initializes a `--qa-tour` session from the CLI playlist argument and boots directly into Stop 1.
pub(crate) fn start_qa_tour_from_cli(state: &mut AppState, playlist_arg: &str) {
    match QaTourPlaylistKind::from_str(playlist_arg) {
        Ok(kind) => {
            state.qa_tour = Some(QaTourSession::new(kind));
            load_current_qa_tour_stop(state);
        }
        Err(err) => {
            tracing::warn!("[QA Tour] {err}");
            eprintln!("{err}\n{}", QaTourPlaylistKind::format_playlist_list());
        }
    }
}

/// Resets `CombatController` magazine & spare ammo arrays and loads each granted firearm's
/// magazine from `InventoryManager`, then syncs legacy scenario inventory views.
fn reset_and_sync_combat_ammo(state: &mut AppState) {
    state.combat_arena.player.loaded_rounds = [0; 4];
    state.combat_arena.player.spare_rounds = [0; 4];

    for (slot_idx, grip) in FIREARM_SLOTS {
        let Some(weapon_id) = grip.item_id().map(|id| id as u8) else {
            continue;
        };
        let Some(ammo_id) = grip.ammo_item_id().map(|id| id as u8) else {
            continue;
        };
        if !state.sim_core.scenario.inventory_mgr.has_item(weapon_id) {
            continue;
        }
        let avail = u32::from(state.sim_core.scenario.inventory_mgr.count(ammo_id));
        let loaded = state.combat_arena.player.load_magazine_rounds(grip, avail);
        if loaded > 0 {
            state
                .sim_core
                .scenario
                .inventory_mgr
                .give_raw(ammo_id, -(loaded as i32));
        }
        state.combat_arena.player.spare_rounds[slot_idx] =
            u32::from(state.sim_core.scenario.inventory_mgr.count(ammo_id));
    }

    state.sim_core.scenario.sync_legacy_views();
}

/// Deterministically resets transient runtime state, event flags, boss events, puzzle seeds,
/// inventory, and active character/scenario for a clean [`QaTourStop`] warp (`SH2-457`).
///
/// Calls [`ScenarioState::reset_transient_runtime`] to clear `prog_runner`, `cutaway_overlay`,
/// `active_elevator`, `event_main_sys_flags`, and restore `can_quicksave = true`, then re-seeds
/// `flags` and `puzzle_state` via `init_new_game` / `init_new_game_wish` (using deterministic seed
/// `0x1999_0901`, matching `ScenarioState::new`) so puzzle cutaways never inherit stale or zeroed
/// codes across `PgUp`/`PgDn` warps.
pub(crate) fn reset_scenario_for_qa_tour_stop(
    scenario: &mut ScenarioState,
    stop: &QaTourStop,
) -> ScenarioKind {
    let scenario_kind = if stop.stage_id >= 53 {
        ScenarioKind::BornFromAWish
    } else {
        ScenarioKind::LetterFromSilentHeaven
    };

    scenario.reset_transient_runtime();
    scenario.event_flags.clear();
    scenario.boss_events = Default::default();
    scenario.inventory_mgr = InventoryManager::new();
    if scenario_kind == ScenarioKind::BornFromAWish {
        init_new_game_wish(&mut scenario.flags, &mut scenario.puzzle_state);
    } else {
        let mut rng = Sh2Rng::new(0x1999_0901);
        init_new_game(
            &mut scenario.flags,
            &mut scenario.puzzle_state,
            &mut rng,
            scenario.riddle_difficulty,
            scenario.action_difficulty,
            ClearData::default(),
        );
    }
    scenario.scenario = scenario_kind;
    scenario.character = if scenario_kind == ScenarioKind::BornFromAWish {
        PlayableCharacter::Maria
    } else {
        PlayableCharacter::James
    };
    let base_max_hp = player_base_max_hp(scenario_kind, scenario.action_difficulty);
    scenario.max_health = base_max_hp;
    scenario.health = base_max_hp;
    scenario.flashlight_on = false;
    scenario.radio_on = false;
    for &flag_id in stop.pre_set_flags {
        scenario.flags.set(flag_id, true);
    }
    for &(item_id, qty) in stop.pre_grant_items {
        scenario.inventory_mgr.give_raw(item_id, i32::from(qty));
    }
    scenario.sync_legacy_views();
    scenario_kind
}

/// Loads the currently selected [`QaTourStop`](sh2_debug::QaTourStop) cleanly (even mid-cutscene or
/// mid-boss-fight), resetting flags/inventory/ammo, loading stage/room, and queuing post-room-load
/// boss spawns and DramaDemo cutscenes until async `RoomLoading` finishes.
pub(crate) fn load_current_qa_tour_stop(state: &mut AppState) {
    let Some((stop, progress_label)) = state
        .qa_tour
        .as_ref()
        .map(|s| (s.current(), s.progress_label()))
    else {
        return;
    };

    // Abort any active FMV, DramaDemo, voice stream, or async cutscene/FMV preloads cleanly
    // so previous stop dialogue cannot bleed into or auto-skip the next tour stop (`SH2-426`).
    state.async_loader.pending_fmv = None;
    state.async_loader.pending_cutscene = None;
    state.qa_tour_pending_cutscene_fade_in = false;
    if state.fmv_session.is_some() {
        crate::rooms::fmv_player::stop_active_fmv_session(state);
    }
    state.drama_demo_session = None;
    if let Some(ref mut eng) = state.audio_engine {
        eng.stop_voice(std::time::Duration::ZERO);
    }
    state.campaign_ambient_voice.clear();
    state.dev_console.is_open = false;
    state.dev_console_surface = None;
    state.clear_held_gameplay_keys();

    // Reset transient cutaway/elevator/program state, puzzle seeds, flags, water drain, pending
    // hit queues, and inventory cleanly so previous stop state never bleeds across warps
    // (`SH2-451`, `SH2-457`).
    let scenario = reset_scenario_for_qa_tour_stop(&mut state.sim_core.scenario, stop);
    state.active_maria = scenario == ScenarioKind::BornFromAWish;
    state.ap88_water_drain.reset();
    state.combat_arena.delayed_hit_sfx_queue.clear();
    state.combat_arena.pending_player_hit_impacts.clear();

    state.sim_core.scenario.health = state.sim_core.scenario.max_health;
    state.combat_arena.player.health = state.sim_core.scenario.health;
    state.combat_arena.player.max_health = state.sim_core.scenario.max_health;
    state.combat_arena.player.mode = CombatMode::Free;
    state.sim_core.animation_locked = false;

    let flashlight_on = stop.flashlight_on.unwrap_or(false);
    state.sim_core.scenario.flashlight_on = flashlight_on;
    state.combat_arena.flashlight_on = flashlight_on;

    let (pos, yaw) = stop.resolve_spawn_pose();
    let room_override = resolve_qa_tour_room_override(stop);
    crate::dev_console_hud::warp_to_stage_raw(
        state,
        stop.stage_id,
        room_override,
        pos,
        yaw,
        scenario,
    );

    // Re-apply explicit flashlight (defaulting `None` to `false` so prior `Some(true)` never
    // bleeds across stops), weapon loadout, and magazine/spare ammo after `start_session`.
    state.sim_core.scenario.flashlight_on = flashlight_on;
    state.combat_arena.flashlight_on = flashlight_on;
    reset_and_sync_combat_ammo(state);
    if let Some(grip) = stop
        .weapon_equip
        .and_then(CombatController::weapon_grip_from_item_id)
    {
        state.combat_arena.player.weapon = grip;
        let _ = state.ensure_james_weapon_asset_mut(grip);
        if state.active_maria {
            let _ =
                state.ensure_maria_anm_path(sh2_core::animation::maria_weapon_anm_rel_path(grip));
        } else {
            let _ =
                state.ensure_james_anm_path(sh2_core::animation::james_weapon_anm_rel_path(grip));
        }
    } else {
        state.combat_arena.player.weapon = WeaponGrip::None;
    }

    // Defer scripted boss spawns & DramaDemo start until `apply_prepared_room` finishes
    // `RoomLoading` so neither enemy spawns/GPU models nor the room manifest are wiped.
    state.qa_tour_pending_post_load = true;
    let still_loading_room = matches!(
        state.campaign_orchestrator.as_ref().map(|o| &o.phase),
        Some(CampaignPhase::RoomLoading { .. })
    );
    if !still_loading_room {
        apply_pending_post_room_load(state);
    }

    // Force corner HUD banner re-rasterization on the next frame.
    state.qa_tour_surface = None;
    tracing::info!("[QA Tour] {progress_label}");
}

/// Starts the deferred black fade-in once a `--qa-tour` cutscene or pre-demo FMV attaches
/// (`SH2-427`), preventing async asset loading from draining `orch.fade` before frame 0 renders.
pub(crate) fn trigger_pending_cutscene_fade_in(
    orch: &mut CampaignOrchestrator,
    pending_fade_in: &mut bool,
) {
    if *pending_fade_in {
        *pending_fade_in = false;
        orch.fade.start_fade_in(PS2_DEFAULT_FADE_SPEED, false);
    }
}

/// Clears `qa_tour_pending_cutscene_fade_in` and releases `orch.fade` when `DevCommand::SkipCutscene`
/// (`F9`) cancels an in-flight async cutscene/FMV load (`SH2-427`).
pub(crate) fn release_cutscene_fade_in_on_skip(
    orch: Option<&mut CampaignOrchestrator>,
    pending_fade_in: &mut bool,
) {
    if let Some(orch) = orch {
        trigger_pending_cutscene_fade_in(orch, pending_fade_in);
    } else {
        *pending_fade_in = false;
    }
}

/// Clears a stale `qa_tour_pending_cutscene_fade_in` latch when exiting back to the Title Screen
/// or Test Rooms menu (`exit_room_to_menu_with_sfx`, `SH2-427`).
pub(crate) fn reset_pending_cutscene_fade_in(pending_fade_in: &mut bool) {
    *pending_fade_in = false;
}

/// Initiates a QA tour `DramaDemo` cutscene after `RoomLoading` completes while holding `orch.fade`
/// at black until the async cutscene (or pre-demo FMV) finishes loading and attaches (`SH2-427`).
fn start_cutscene_with_held_fade_in(
    orch: &mut CampaignOrchestrator,
    trigger: DramaDemoTrigger,
    effects: &mut CampaignEffects,
    pending_fade_in: &mut bool,
) {
    *pending_fade_in = true;
    orch.start_drama_demo(trigger, effects);
}

/// Applies deferred `--qa-tour` scripted boss spawns (plus GPU enemy model uploads) and
/// `DramaDemo` cutscene launch immediately after `apply_prepared_room` completes `RoomLoading`.
pub(crate) fn apply_pending_post_room_load(state: &mut AppState) {
    if !state.qa_tour_pending_post_load {
        return;
    }
    state.qa_tour_pending_post_load = false;

    let Some(stop) = state.qa_tour.as_ref().map(QaTourSession::current) else {
        return;
    };

    if let Some(on) = stop.flashlight_on {
        state.sim_core.scenario.flashlight_on = on;
        state.combat_arena.flashlight_on = on;
    }

    for spawn in stop.scripted_boss_spawns {
        state.combat_arena.ai.apply_scripted_enemy_spawn(spawn);
        if let Some((species, _)) =
            sh2_core::ai::spawn::EnemySpawnVariant::from_kind_and_status(spawn.kind, spawn.sub_type)
        {
            let _ = state.ensure_enemy_asset_for_species_mut(species, false);
        }
    }

    if let Some(cs_id) = stop.cutscene_id {
        if let Some(info) = find_drama_demo_by_id(cs_id) {
            let (pos, yaw) = stop.resolve_spawn_pose();
            let trigger = DramaDemoTrigger {
                demo_no: u32::from(info.demo_no),
                demo_id: Some(info.id),
                post_pos: stop.drop_into_gameplay_after_cutscene.then_some(pos),
                post_yaw: stop.drop_into_gameplay_after_cutscene.then_some(yaw),
                restore_policy: PostSequenceRestorePolicy::ReevaluateAtPlayerPose,
            };
            let mut effects = CampaignEffects::default();
            state.loading_screen = None;
            if let Some(ref mut orch) = state.campaign_orchestrator {
                start_cutscene_with_held_fade_in(
                    orch,
                    trigger,
                    &mut effects,
                    &mut state.qa_tour_pending_cutscene_fade_in,
                );
            }
            let _ =
                crate::rooms::campaign_room::CampaignRoomController::apply_effects(state, effects);
            // If no async FMV or foreground cutscene load was queued (e.g. session already
            // resident), release the fade-in immediately so the screen cannot stay black.
            let waiting_on_async_media = state.async_loader.pending_fmv.is_some()
                || state
                    .async_loader
                    .pending_cutscene
                    .as_ref()
                    .is_some_and(|p| !p.is_background_preload);
            if !waiting_on_async_media {
                if let Some(ref mut orch) = state.campaign_orchestrator {
                    trigger_pending_cutscene_fade_in(
                        orch,
                        &mut state.qa_tour_pending_cutscene_fade_in,
                    );
                }
            }
        } else {
            tracing::warn!(
                "[QA Tour] Cutscene '{}' not found in DRAMA_DEMO_CATALOG",
                cs_id
            );
        }
    }
}

/// Handles `PageDown` (Next stop), `PageUp` (Prev stop), `Insert` (Boss Tour 3s timer fast-forward),
/// and `Home` (Boss Tour real instant defeat / phase-transition trigger) while a `--qa-tour`
/// session is active.
///
/// Returns `true` if the key event was consumed. Does nothing when `state.qa_tour.is_none()` or
/// when any menu, Photo Mode, Bug Reporter, or Dev Console is open.
pub(crate) fn handle_qa_tour_key(
    state: &mut AppState,
    key_code: KeyCode,
    pressed: bool,
    repeat: bool,
) -> bool {
    if state.qa_tour.is_none() || !pressed || repeat {
        return false;
    }
    if !should_accept_qa_tour_input(
        state.menu_ctrl.in_game_active,
        state.menu_ctrl.pause_menu.is_open,
        state.ingame_menus.is_any_open(),
        state.photo_mode.active,
        state.bug_reporter.is_open,
        state.dev_console.is_open,
    ) {
        return false;
    }
    match key_code {
        KeyCode::PageDown => {
            if let Some(ref mut session) = state.qa_tour {
                session.next();
            }
            load_current_qa_tour_stop(state);
            true
        }
        KeyCode::PageUp => {
            if let Some(ref mut session) = state.qa_tour {
                session.prev();
            }
            load_current_qa_tour_stop(state);
            true
        }
        KeyCode::Insert => {
            let clamped = state.qa_tour.as_ref().is_some_and(|session| {
                boss_status::fast_forward_boss_tour_timer(session, &mut state.combat_arena.ai)
            });
            if clamped {
                state.qa_tour_surface = None;
            }
            clamped
        }
        KeyCode::Home => {
            if state.drama_demo_session.is_some() || state.fmv_session.is_some() {
                return false;
            }
            let triggered = state.qa_tour.as_ref().is_some_and(|session| {
                boss_status::trigger_boss_tour_instant_defeat(session, &mut state.combat_arena.ai)
            });
            if triggered {
                state.qa_tour_surface = None;
            }
            triggered
        }
        _ => false,
    }
}

/// Handles gamepad `L1 + R1 + D-Pad Right/Left` (`Next`/`Prev` stop) while `--qa-tour` is active.
///
/// Returns `true` if a tour navigation shortcut was triggered.
pub(crate) fn handle_qa_tour_gamepad(state: &mut AppState, gp: &GamepadSnapshot) -> bool {
    if state.qa_tour.is_none() || !(gp.strafe_left && gp.strafe_right) {
        return false;
    }
    if !should_accept_qa_tour_input(
        state.menu_ctrl.in_game_active,
        state.menu_ctrl.pause_menu.is_open,
        state.ingame_menus.is_any_open(),
        state.photo_mode.active,
        state.bug_reporter.is_open,
        state.dev_console.is_open,
    ) {
        return false;
    }
    if (gp.dpad_triggered_mask & PROG_KEY_RIGHT) != 0 {
        if let Some(ref mut session) = state.qa_tour {
            session.next();
        }
        load_current_qa_tour_stop(state);
        return true;
    }
    if (gp.dpad_triggered_mask & PROG_KEY_LEFT) != 0 {
        if let Some(ref mut session) = state.qa_tour {
            session.prev();
        }
        load_current_qa_tour_stop(state);
        return true;
    }
    false
}
