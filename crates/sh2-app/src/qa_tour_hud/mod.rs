//! Thin `sh2-app` runtime wiring for `--qa-tour <playlist>` interactive guided QA playlists (`SH2-379`).
//!
//! Zero overhead and zero impact on normal gameplay when `--qa-tour` is not passed (`state.qa_tour == None`).

mod render;

use std::str::FromStr;

use sh2_core::campaign::{
    CampaignEffects, CampaignOrchestrator, CampaignPhase, DramaDemoTrigger, PS2_DEFAULT_FADE_SPEED,
};
use sh2_core::combat::{CombatController, CombatMode, WeaponGrip};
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

    // Reset scenario flags, inventory, and player combat state for deterministic stop entry.
    state.sim_core.scenario.flags = EventFlags::default();
    state.sim_core.scenario.inventory_mgr = InventoryManager::new();
    // Retail PC `FUN_00408260` (`sh2pc.exe` `0x00408315`): restore `DAT_0079b830 = 1` on warp.
    state.sim_core.scenario.can_quicksave = true;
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
    let room_override = resolve_qa_tour_room_override(stop);
    crate::dev_console_hud::warp_to_stage_raw(
        state,
        stop.stage_id,
        room_override,
        pos,
        yaw,
        scenario,
    );

    // Re-apply explicit flashlight, weapon loadout, and magazine/spare ammo after `start_session`.
    if let Some(on) = stop.flashlight_on {
        state.sim_core.scenario.flashlight_on = on;
        state.combat_arena.flashlight_on = on;
    }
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

/// Handles `PageDown` (Next stop) and `PageUp` (Prev stop) while a `--qa-tour` session is active.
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

#[cfg(test)]
mod tests {
    use sh2_core::campaign::{
        CampaignEffects, CampaignOrchestrator, DramaDemoTrigger, ScreenFadeState,
    };
    use sh2_core::config::OutdoorStreamingMode;
    use sh2_core::event_camera::PostSequenceRestorePolicy;

    use super::{
        release_cutscene_fade_in_on_skip, reset_pending_cutscene_fade_in,
        resolve_qa_tour_room_override, should_accept_qa_tour_input,
        start_cutscene_with_held_fade_in, trigger_pending_cutscene_fade_in,
    };

    #[test]
    fn qa_tour_room_override_defaults_to_cutscene_stage_name_when_room_id_is_none() {
        let stop_without_room = sh2_debug::QaTourStop {
            id: "test-cs-default",
            title: "Test",
            what_to_check: "Test",
            stage_id: 5,
            room_id: None,
            spawn_pos_override: None,
            cutscene_id: Some("first_battle"),
            drop_into_gameplay_after_cutscene: true,
            pre_grant_items: &[],
            pre_set_flags: &[],
            flashlight_on: None,
            weapon_equip: None,
            scripted_boss_spawns: &[],
        };
        assert_eq!(
            resolve_qa_tour_room_override(&stop_without_room).as_deref(),
            Some("cb54")
        );

        let stop_with_explicit_room = sh2_debug::QaTourStop {
            room_id: Some("ap30"),
            ..stop_without_room
        };
        assert_eq!(
            resolve_qa_tour_room_override(&stop_with_explicit_room).as_deref(),
            Some("ap30")
        );
    }

    #[test]
    fn qa_tour_input_gate_blocks_all_menus_and_overlays() {
        assert!(should_accept_qa_tour_input(
            true, false, false, false, false, false
        ));
        assert!(!should_accept_qa_tour_input(
            false, false, false, false, false, false
        ));
        assert!(!should_accept_qa_tour_input(
            true, true, false, false, false, false
        ));
        assert!(!should_accept_qa_tour_input(
            true, false, true, false, false, false
        ));
        assert!(!should_accept_qa_tour_input(
            true, false, false, true, false, false
        ));
        assert!(!should_accept_qa_tour_input(
            true, false, false, false, true, false
        ));
        assert!(!should_accept_qa_tour_input(
            true, false, false, false, false, true
        ));
    }

    #[test]
    fn qa_tour_cutscene_launch_holds_black_fade_until_media_attaches() {
        let mut orch = CampaignOrchestrator::from_saved_stage(
            3,
            Some("ob01".to_string()),
            [0.0, 0.0, 0.0],
            0.0,
            OutdoorStreamingMode::default(),
            false,
        );
        assert_eq!(orch.fade.black_alpha(), 1.0);

        let mut effects = CampaignEffects::default();
        let mut pending_fade_in = false;
        start_cutscene_with_held_fade_in(
            &mut orch,
            DramaDemoTrigger {
                demo_no: 2,
                demo_id: Some("tenbou"),
                post_pos: Some([0.0, 0.0, 0.0]),
                post_yaw: Some(0.0),
                restore_policy: PostSequenceRestorePolicy::ReevaluateAtPlayerPose,
            },
            &mut effects,
            &mut pending_fade_in,
        );
        assert!(pending_fade_in);
        assert_eq!(orch.fade, ScreenFadeState::new_black());
        // Even if async cutscene loading takes > 1s, fade stays black until frame 0 attaches.
        orch.fade.tick(1.0);
        assert_eq!(orch.fade.black_alpha(), 1.0);

        trigger_pending_cutscene_fade_in(&mut orch, &mut pending_fade_in);
        assert!(!pending_fade_in);
        assert_ne!(orch.fade, ScreenFadeState::new_black());
        orch.fade.tick(1.0);
        assert_eq!(orch.fade.black_alpha(), 0.0);
    }

    #[test]
    fn qa_tour_skip_cutscene_and_room_exit_clear_pending_fade_in() {
        let mut orch = CampaignOrchestrator::from_saved_stage(
            35,
            Some("ps97".to_string()),
            [0.0, 0.0, 0.0],
            0.0,
            OutdoorStreamingMode::default(),
            false,
        );
        let mut effects = CampaignEffects::default();
        let mut pending_fade_in = false;
        start_cutscene_with_held_fade_in(
            &mut orch,
            DramaDemoTrigger {
                demo_no: 67,
                demo_id: Some("papa_agl_a"),
                post_pos: None,
                post_yaw: None,
                restore_policy: PostSequenceRestorePolicy::ReevaluateAtPlayerPose,
            },
            &mut effects,
            &mut pending_fade_in,
        );
        assert!(pending_fade_in);
        assert_eq!(orch.fade.black_alpha(), 1.0);

        // `DevCommand::SkipCutscene` (`F9`) must clear the latch and release black fade.
        release_cutscene_fade_in_on_skip(Some(&mut orch), &mut pending_fade_in);
        assert!(!pending_fade_in);
        orch.fade.tick(1.0);
        assert_eq!(orch.fade.black_alpha(), 0.0);

        // Skipping without an active orchestrator still clears the latch safely.
        pending_fade_in = true;
        release_cutscene_fade_in_on_skip(None, &mut pending_fade_in);
        assert!(!pending_fade_in);

        // Returning to menu (`exit_room_to_menu_with_sfx`) clears any stale pending latch.
        pending_fade_in = true;
        reset_pending_cutscene_fade_in(&mut pending_fade_in);
        assert!(!pending_fade_in);
    }
}
