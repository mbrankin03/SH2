//! Thin `sh2-app` runtime wiring for `--qa-tour <playlist>` interactive guided QA playlists (`SH2-379`).
//!
//! Zero overhead and zero impact on normal gameplay when `--qa-tour` is not passed (`state.qa_tour == None`).

mod render;

use std::str::FromStr;

use sh2_core::campaign::{CampaignEffects, DramaDemoTrigger};
use sh2_core::combat::{CombatMode, WeaponGrip};
use sh2_core::cutscene::find_drama_demo_by_id;
use sh2_core::event_camera::PostSequenceRestorePolicy;
use sh2_core::events::{EventFlags, PROG_KEY_LEFT, PROG_KEY_RIGHT};
use sh2_core::inventory::InventoryManager;
use sh2_core::scenario::ScenarioKind;
use sh2_core::GamepadSnapshot;
use sh2_debug::{QaTourPlaylistKind, QaTourSession};
use winit::keyboard::KeyCode;

use crate::state::AppState;

pub(crate) use render::{render_qa_tour_hud_if_active, QaTourSurface};

/// Maps a verified retail `ITEM_CATALOG` weapon item ID (`4, 6, 8, 10, 12..=17`) to [`WeaponGrip`].
fn weapon_grip_from_item_id(item_id: u8) -> Option<WeaponGrip> {
    match item_id {
        4 => Some(WeaponGrip::Handgun),
        6 => Some(WeaponGrip::Shotgun),
        8 => Some(WeaponGrip::HuntingRifle),
        10 => Some(WeaponGrip::MariaRevolver),
        12 => Some(WeaponGrip::HyperSpray),
        13 => Some(WeaponGrip::WoodenPlank),
        14 => Some(WeaponGrip::SteelPipe),
        15 => Some(WeaponGrip::GreatKnife),
        16 => Some(WeaponGrip::Chainsaw),
        17 => Some(WeaponGrip::MariaChineseCleaver),
        _ => None,
    }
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

/// Loads the currently selected [`QaTourStop`](sh2_debug::QaTourStop) cleanly (even mid-cutscene or
/// mid-boss-fight), resetting flags/inventory, loading stage/room, spawning bosses, and starting
/// any configured DramaDemo cutscene.
pub(crate) fn load_current_qa_tour_stop(state: &mut AppState) {
    let Some((stop, progress_label)) = state
        .qa_tour
        .as_ref()
        .map(|s| (s.current(), s.progress_label()))
    else {
        return;
    };

    // Abort any active FMV, DramaDemo, or async cutscene/FMV preloads cleanly.
    state.async_loader.pending_fmv = None;
    state.async_loader.pending_cutscene = None;
    if state.fmv_session.is_some() {
        crate::rooms::fmv_player::stop_active_fmv_session(state);
    }
    state.drama_demo_session = None;
    state.dev_console.is_open = false;
    state.dev_console_surface = None;
    state.clear_held_gameplay_keys();

    // Reset scenario flags, inventory, and player combat state for deterministic stop entry.
    state.sim_core.scenario.flags = EventFlags::default();
    state.sim_core.scenario.inventory_mgr = InventoryManager::new();
    for &flag_id in stop.pre_set_flags {
        state.sim_core.scenario.flags.set(flag_id, true);
    }
    for &(item_id, qty) in stop.pre_grant_items {
        state
            .sim_core
            .scenario
            .inventory_mgr
            .give_raw(item_id, i32::from(qty));
    }

    state.sim_core.scenario.health = state.sim_core.scenario.max_health;
    state.combat_arena.player.health = state.sim_core.scenario.health;
    state.combat_arena.player.max_health = state.sim_core.scenario.max_health;
    state.combat_arena.player.mode = CombatMode::Free;
    state.sim_core.animation_locked = false;

    if let Some(on) = stop.flashlight_on {
        state.sim_core.scenario.flashlight_on = on;
        state.combat_arena.flashlight_on = on;
    }

    let (pos, yaw) = stop.resolve_spawn_pose();
    let scenario = if stop.stage_id >= 53 {
        ScenarioKind::BornFromAWish
    } else {
        ScenarioKind::LetterFromSilentHeaven
    };
    crate::dev_console_hud::warp_to_stage_raw(
        state,
        stop.stage_id,
        stop.room_id.map(str::to_string),
        pos,
        yaw,
        scenario,
    );

    // Re-apply explicit flashlight & weapon loadout after `CampaignRoomController::start_session`.
    if let Some(on) = stop.flashlight_on {
        state.sim_core.scenario.flashlight_on = on;
        state.combat_arena.flashlight_on = on;
    }
    if let Some(grip) = stop.weapon_equip.and_then(weapon_grip_from_item_id) {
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

    // Inject binary-verified scripted boss spawns for Boss Fights stops.
    for spawn in stop.scripted_boss_spawns {
        state.combat_arena.ai.apply_scripted_enemy_spawn(spawn);
        if let Some((species, _)) =
            sh2_core::ai::spawn::EnemySpawnVariant::from_kind_and_status(spawn.kind, spawn.sub_type)
        {
            let _ = state.ensure_enemy_asset_for_species_mut(species, false);
        }
    }

    // Launch DramaDemo cutscene immediately for Cutscenes stops (dropping into gameplay after EOF).
    if let Some(cs_id) = stop.cutscene_id {
        if let Some(info) = find_drama_demo_by_id(cs_id) {
            let trigger = DramaDemoTrigger {
                demo_no: u32::from(info.demo_no),
                demo_id: Some(info.id),
                post_pos: stop.drop_into_gameplay_after_cutscene.then_some(pos),
                post_yaw: stop.drop_into_gameplay_after_cutscene.then_some(yaw),
                restore_policy: PostSequenceRestorePolicy::ReevaluateAtPlayerPose,
            };
            let mut effects = CampaignEffects::default();
            if let Some(ref mut orch) = state.campaign_orchestrator {
                orch.start_drama_demo(trigger, &mut effects);
            }
            let _ =
                crate::rooms::campaign_room::CampaignRoomController::apply_effects(state, effects);
        } else {
            tracing::warn!(
                "[QA Tour] Cutscene '{}' not found in DRAMA_DEMO_CATALOG",
                cs_id
            );
        }
    }

    // Force corner HUD banner re-rasterization on the next frame.
    state.qa_tour_surface = None;
    tracing::info!("[QA Tour] {progress_label}");
}

/// Handles `PageDown` (Next stop) and `PageUp` (Prev stop) while a `--qa-tour` session is active.
///
/// Returns `true` if the key event was consumed. Does nothing when `state.qa_tour.is_none()`.
pub(crate) fn handle_qa_tour_key(
    state: &mut AppState,
    key_code: KeyCode,
    pressed: bool,
    repeat: bool,
) -> bool {
    if state.qa_tour.is_none() || !pressed || repeat {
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
