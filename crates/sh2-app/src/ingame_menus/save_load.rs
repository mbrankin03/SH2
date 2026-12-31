//! Multi-slot Save/Load screen orchestration (`MC/mc_menu.c`, `SH2-144`).

use winit::keyboard::KeyCode;

use super::actions::ensure_savebg_loaded;
use super::key_to_nav;
use crate::menu_events::emit_menu_sound;
use crate::state::AppState;
use sh2_assets::formats::mes::load_localized_mes_table;
use sh2_assets::AssetPathResolver;
use sh2_ui::menu::MenuSoundCue;
use sh2_ui::save_load::{MC_MSG_QUICK_SAVE_ID, MC_MSG_REL_PATH};

/// Lazily loads `etc/message/m_card_x_msg_<lang>.mes` (honoring `sh2e/` override when
/// `enable_sh2ee_world_fixes` is enabled and falling back to `_e.mes` if absent) and caches the
/// parsed message strings keyed by `(prefer_sh2ee, language)` (`SH2-262`).
fn ensure_mc_messages_loaded(state: &mut AppState) -> Option<Vec<String>> {
    let game_cfg = &state.menu_ctrl.committed_config().game;
    let prefer_sh2ee = game_cfg.enable_sh2ee_world_fixes;
    let language = game_cfg.language;
    if let Some((cached_sh2ee, cached_lang, ref strings)) = state.ingame_menus.cached_mc_messages {
        if cached_sh2ee == prefer_sh2ee && cached_lang == language {
            return Some(strings.clone());
        }
    }
    let resolver = AssetPathResolver::resolve();
    let fallback_root =
        std::path::PathBuf::from("Silent-Hill-2-Restless-Dreams_Win_EN_Full-Rip/Silent Hill 2");
    let roots = [resolver.game_root.as_path(), fallback_root.as_path()];
    if let Some(table) =
        load_localized_mes_table(&roots, MC_MSG_REL_PATH, language.code(), prefer_sh2ee)
    {
        let strings: Vec<String> = table.messages.into_iter().map(|m| m.text).collect();
        state.ingame_menus.cached_mc_messages = Some((prefer_sh2ee, language, strings.clone()));
        return Some(strings);
    }
    None
}

/// Constructs a populated [`sh2_ui::SaveLoadScreen`] with retail `savebg`, `m_card_x_msg_e.mes`,
/// and scanned save slots (shared by Pause/Title `open_save_load` and Red Square save points).
pub(crate) fn build_save_load_screen(
    state: &mut AppState,
    mode: sh2_ui::SaveLoadMode,
) -> sh2_ui::SaveLoadScreen {
    let scenario = state.menu_ctrl.title_sm.selected_scenario;
    ensure_savebg_loaded(state, scenario);
    let mc_messages = ensure_mc_messages_loaded(state);
    let g = &state.menu_ctrl.options_menu.original_config.game;
    let cfg = sh2_ui::SaveLoadConfig {
        unlimited_slots: g.enable_unlimited_save_slots,
        quicksave_autosave: g.enable_quicksave_autosave,
        save_thumbnails: g.enable_save_thumbnails,
    };
    if mode == sh2_ui::SaveLoadMode::Save
        && cfg.save_thumbnails
        && state.ingame_menus.cached_save_thumbnail.is_none()
    {
        state.ingame_menus.pending_save_thumbnail_capture = true;
    }
    let mut sl = sh2_ui::SaveLoadScreen::new(mode, scenario, cfg);
    sl.ui_layout_mode = state
        .menu_ctrl
        .committed_config()
        .effective_ui_aspect_layout_mode();
    if let Some(messages) = mc_messages {
        sl.set_mc_messages(messages);
    }
    let repo = sh2_core::campaign::SaveSlotRepository::new(&state.menu_ctrl.save_dir);
    sl.set_slots(repo.scan_slots(cfg.unlimited_slots, cfg.quicksave_autosave));
    sl
}

/// Opens the multi-slot `SaveLoadScreen` (`MC/mc_menu.c`) in `mode` (`Save` or `Load`)
/// from the Pause Menu or Title Screen (Save Anywhere -> `save_point_name_id = 0`).
pub(crate) fn open_save_load(state: &mut AppState, mode: sh2_ui::SaveLoadMode) {
    state.clear_held_gameplay_keys();
    if let Some(ref mut orch) = state.campaign_orchestrator {
        orch.active_save_point_name_id = None;
    }
    let sl = build_save_load_screen(state, mode);
    state.ingame_menus.save_load = Some(sl);
    emit_menu_sound(state, MenuSoundCue::Confirm, "SaveLoad");
}

fn build_campaign_save_snapshot(
    state: &AppState,
    save_dir: &std::path::Path,
    prev_count: u32,
    kind: sh2_core::campaign::SaveSlotKind,
) -> sh2_core::campaign::CampaignSaveSnapshot {
    let clear_profile = sh2_core::campaign::ClearDataProfile::load_from_dir(save_dir);
    let play_time_secs = state
        .campaign_orchestrator
        .as_ref()
        .map_or(state.menu_ctrl.pause_menu.play_time_secs, |o| {
            o.play_time_secs
        });
    // `sh2pc.exe` `FUN_00454f70` (`0x00454f70`): `0xD8` for Quick Save, active Red Square ID
    // if triggered by a world save point, else `0` (Save Anywhere -> `stage_id + 0x9D`).
    let save_point_name_id = if kind == sh2_core::campaign::SaveSlotKind::Quicksave {
        MC_MSG_QUICK_SAVE_ID as u16
    } else {
        state
            .campaign_orchestrator
            .as_ref()
            .and_then(|o| o.active_save_point_name_id)
            .map_or(0, u16::from)
    };
    sh2_core::campaign::CampaignSaveSnapshot {
        scenario: state.menu_ctrl.title_sm.selected_scenario,
        stage_id: state.sim_core.scenario.current_stage.max(2),
        room_id: state.sim_core.scenario.current_room.clone(),
        player_position: state.sim_core.scenario.player_position.to_array(),
        player_yaw: state.sim_core.scenario.player_yaw,
        action_difficulty: state.sim_core.scenario.action_difficulty,
        riddle_difficulty: state.sim_core.scenario.riddle_difficulty,
        play_time_secs,
        save_count: prev_count.saturating_add(1),
        save_version: sh2_core::campaign::SAVE_FORMAT_VERSION,
        save_point_name_id,
        secondary_timer_secs: 0.0,
        player_hp: state.sim_core.scenario.health,
        player_max_hp: state.sim_core.scenario.max_health,
        clear_data: clear_profile.clear_data,
        previous_total_rank: clear_profile.previous_total_rank,
        spray_pow: clear_profile.spray_pow,
        event_flags_words: state.sim_core.scenario.flags.to_words(),
        inventory_items: state.sim_core.scenario.inventory_mgr.owned_items(),
        thumbnail_rgba: if state
            .menu_ctrl
            .options_menu
            .original_config
            .game
            .enable_save_thumbnails
        {
            state.ingame_menus.cached_save_thumbnail.clone()
        } else {
            None
        },
        ending_tracker: state.sim_core.scenario.ending_tracker.clone(),
        jms_damage_total: state.sim_core.scenario.playing_info.jms_damage_total,
        mar_damage_by_enemy: state.sim_core.scenario.playing_info.mar_damage_by_enemy,
        mar_damage_by_jms: state.sim_core.scenario.playing_info.mar_damage_by_jms,
    }
}

fn apply_loaded_snapshot(
    state: &mut AppState,
    snapshot: &sh2_core::campaign::CampaignSaveSnapshot,
) {
    state.sim_core.scenario.current_stage = snapshot.stage_id;
    // Retail PC `FUN_00408260` (`sh2pc.exe` `0x00408315`): restore `DAT_0079b830 = 1` on load.
    state.sim_core.scenario.can_quicksave = true;
    state.sim_core.scenario.current_room = snapshot.room_id.clone();
    state.sim_core.scenario.player_position = glam::Vec3::from_array(snapshot.player_position);
    state.sim_core.scenario.player_yaw = snapshot.player_yaw;
    state.sim_core.player_column.post_flag_timer = 0;
    state.sim_core.scenario.health = snapshot.player_hp;
    state.sim_core.scenario.max_health = snapshot.player_max_hp;
    if !snapshot.event_flags_words.is_empty() {
        state
            .sim_core
            .scenario
            .flags
            .from_words(&snapshot.event_flags_words);
    }
    if !snapshot.inventory_items.is_empty() {
        state
            .sim_core
            .scenario
            .inventory_mgr
            .restore_items(&snapshot.inventory_items);
    }
    state.sim_core.scenario.action_difficulty = snapshot.action_difficulty;
    state.sim_core.scenario.riddle_difficulty = snapshot.riddle_difficulty;
    state.sim_core.scenario.ending_tracker = snapshot.ending_tracker.clone();
    state.sim_core.scenario.playing_info.jms_damage_total = snapshot.jms_damage_total;
    state.sim_core.scenario.playing_info.mar_damage_by_enemy = snapshot.mar_damage_by_enemy;
    state.sim_core.scenario.playing_info.mar_damage_by_jms = snapshot.mar_damage_by_jms;
    state.sim_core.scenario.playing_info.clear_end_kind =
        sh2_core::endings::ClearEndKind::from_clear_data(snapshot.clear_data);
    state.sim_core.scenario.playing_info.battle_level = snapshot.action_difficulty.to_retail_code();
    state.menu_ctrl.title_sm.selected_scenario = snapshot.scenario;
    state.menu_ctrl.title_sm.action_difficulty = snapshot.action_difficulty;
    state.menu_ctrl.title_sm.riddle_difficulty = snapshot.riddle_difficulty;
    state
        .menu_ctrl
        .options_menu
        .draft_config
        .game
        .action_difficulty = snapshot.action_difficulty;
    state
        .menu_ctrl
        .options_menu
        .draft_config
        .game
        .riddle_difficulty = snapshot.riddle_difficulty;
    state.menu_ctrl.pause_menu.play_time_secs = snapshot.play_time_secs;
    state.ingame_menus.save_load = None;
    state.ingame_menus.pending_save_thumbnail_capture = false;
    state.ingame_menus.cached_save_thumbnail = None;
    let target = sh2_ui::menu::LaunchTarget::Campaign {
        scenario: snapshot.scenario,
        is_continue: true,
    };
    state.menu_ctrl.title_sm.launch_target = target;
    state.active_launch_target = target;
    if !state.menu_ctrl.in_game_active {
        state.menu_ctrl.in_game_active = true;
    }
    crate::rooms::campaign_room::CampaignRoomController::start_session(state, true);
    if let Some(ref mut orch) = state.campaign_orchestrator {
        orch.play_time_secs = snapshot.play_time_secs;
    }
    state.menu_ctrl.revision = state.menu_ctrl.revision.wrapping_add(1);
}

/// Returns `true` when Save UI input should be gated by an active screen fade (`sh2pc.exe`
/// `FUN_00453d60` `0x00453d60` case `2`: `FUN_004eecb0() != 0` waits for the `1.5s` red fade-in
/// or `1.5s` black exit fade-out to complete before accepting menu actions).
fn save_load_input_blocked_by_fade(state: &AppState) -> bool {
    state.campaign_orchestrator.as_ref().is_some_and(|orch| {
        matches!(
            orch.phase,
            sh2_core::campaign::CampaignPhase::SavePointFadeOut { .. }
                | sh2_core::campaign::CampaignPhase::SaveMenuFadeOut
        ) || (matches!(
            orch.phase,
            sh2_core::campaign::CampaignPhase::OverlayMenu(
                sh2_core::campaign::OverlayMenuKind::Save
            )
        ) && !orch.fade.is_fully_clear())
    })
}

pub(super) fn handle_save_load_key(state: &mut AppState, key_code: KeyCode) {
    if save_load_input_blocked_by_fade(state) {
        return;
    }
    let nav = match key_code {
        KeyCode::Delete | KeyCode::KeyX => {
            if let Some(ref mut sl) = state.ingame_menus.save_load {
                if sl.step == sh2_ui::SaveLoadStep::SelectSlot {
                    // `SLUS_202.28` `mcSaveMenu` (`0x00242c70`, `MC/mc_menu.c:157-166`) /
                    // `sh2pc.exe` `FUN_00453d60` (`0x00453d60`): `mcSoundDecide` (`0x2712`) on an
                    // existing slot, `mcSoundError` (`0x00247970`, `SeCall(1.0f, 0x2715, 0)`) on
                    // `"New Save"` or empty card.
                    if sl.request_delete() {
                        emit_menu_sound(state, MenuSoundCue::Confirm, "SaveLoad");
                    } else if let (Some(ref mut eng), Some(ref bank)) =
                        (&mut state.audio_engine, &state.audio_bank)
                    {
                        const MC_SOUND_ERROR_SE_ID: u32 = 0x2715;
                        let _ = bank.play_se_id(eng, MC_SOUND_ERROR_SE_ID, 1.0);
                    }
                }
            }
            return;
        }
        KeyCode::Tab => {
            if let Some(ref mut sl) = state.ingame_menus.save_load {
                sl.cycle_add_info();
            }
            return;
        }
        _ => key_to_nav(key_code, false, false),
    };
    let Some(nav) = nav else {
        return;
    };
    let action = {
        let Some(ref mut sl) = state.ingame_menus.save_load else {
            return;
        };
        sl.handle_nav(nav)
    };
    apply_save_load_action(state, action);
}

pub(super) fn handle_save_load_mouse_move(
    state: &mut AppState,
    mouse_x: f32,
    mouse_y: f32,
    vw: f32,
    vh: f32,
) {
    if save_load_input_blocked_by_fade(state) {
        return;
    }
    let moved = state
        .ingame_menus
        .save_load
        .as_mut()
        .is_some_and(|sl| sl.handle_mouse_move(mouse_x, mouse_y, vw, vh));
    if moved {
        emit_menu_sound(state, MenuSoundCue::CursorMove, "SaveLoad");
    }
}

pub(super) fn handle_save_load_mouse_click(
    state: &mut AppState,
    mouse_x: f32,
    mouse_y: f32,
    vw: f32,
    vh: f32,
) {
    if save_load_input_blocked_by_fade(state) {
        return;
    }
    let (changed, action) = match state.ingame_menus.save_load.as_mut() {
        Some(sl) => sl.handle_mouse_click(mouse_x, mouse_y, vw, vh),
        None => return,
    };
    if changed && action == sh2_ui::SaveLoadAction::None {
        emit_menu_sound(state, MenuSoundCue::CursorMove, "SaveLoad");
    }
    apply_save_load_action(state, action);
}

pub(super) fn handle_save_load_right_click(state: &mut AppState) {
    if save_load_input_blocked_by_fade(state) {
        return;
    }
    let action = match state.ingame_menus.save_load.as_mut() {
        Some(sl) => sl.handle_nav(sh2_ui::menu::MenuNavAction::Cancel),
        None => return,
    };
    emit_menu_sound(state, MenuSoundCue::Cancel, "SaveLoad");
    apply_save_load_action(state, action);
}

pub(super) fn handle_save_load_mouse_wheel(state: &mut AppState, steps: i32) {
    if save_load_input_blocked_by_fade(state) {
        return;
    }
    let moved = state
        .ingame_menus
        .save_load
        .as_mut()
        .is_some_and(|sl| sl.handle_mouse_wheel(steps));
    if moved {
        emit_menu_sound(state, MenuSoundCue::CursorMove, "SaveLoad");
    }
}

fn apply_save_load_action(state: &mut AppState, action: sh2_ui::SaveLoadAction) {
    let save_dir = state.menu_ctrl.save_dir.clone();
    let repo = sh2_core::campaign::SaveSlotRepository::new(&save_dir);
    let g = &state.menu_ctrl.options_menu.original_config.game;
    let (unlimited, quick_auto) = (g.enable_unlimited_save_slots, g.enable_quicksave_autosave);

    match action {
        sh2_ui::SaveLoadAction::WriteSlot {
            card_index,
            file_index,
            kind,
        } => {
            let prev_count = state
                .ingame_menus
                .save_load
                .as_ref()
                .and_then(|sl| {
                    sl.slots
                        .iter()
                        .find(|s| s.card_index == card_index && s.file_index == file_index)
                        .map(|s| s.snapshot.save_count)
                })
                .unwrap_or(0);
            let snapshot = build_campaign_save_snapshot(state, &save_dir, prev_count, kind);
            if repo
                .write_slot(card_index, file_index, kind, &snapshot)
                .is_ok()
            {
                state.sim_core.scenario.playing_info.savecount = state
                    .sim_core
                    .scenario
                    .playing_info
                    .savecount
                    .saturating_add(1);
                state
                    .menu_ctrl
                    .title_sm
                    .set_save_availability(sh2_ui::menu::SaveAvailability::LoadAndContinue);
                if let Some(ref mut sl) = state.ingame_menus.save_load {
                    sl.set_slots(repo.scan_slots(unlimited, quick_auto));
                    sl.status_message = Some("GAME SAVED".to_string());
                }
                emit_menu_sound(state, MenuSoundCue::Confirm, "SaveLoad");
            }
        }
        sh2_ui::SaveLoadAction::LoadSlot {
            card_index,
            file_index,
            kind,
        } => {
            let entries = repo.scan_slots(unlimited, quick_auto);
            if let Some(entry) = entries.into_iter().find(|e| {
                e.card_index == card_index && e.file_index == file_index && e.kind == kind
            }) {
                if !entry.is_corrupted {
                    apply_loaded_snapshot(state, &entry.snapshot);
                    emit_menu_sound(state, MenuSoundCue::Confirm, "SaveLoad");
                }
            }
        }
        sh2_ui::SaveLoadAction::DeleteSlot {
            card_index,
            file_index,
        } => {
            if repo.delete_slot(card_index, file_index).is_ok() {
                let remaining = repo.scan_slots(unlimited, quick_auto);
                let avail = if remaining.is_empty() {
                    sh2_ui::menu::SaveAvailability::None
                } else {
                    sh2_ui::menu::SaveAvailability::LoadAndContinue
                };
                state.menu_ctrl.title_sm.set_save_availability(avail);
                if let Some(ref mut sl) = state.ingame_menus.save_load {
                    sl.set_slots(remaining);
                }
                emit_menu_sound(state, MenuSoundCue::Confirm, "SaveLoad");
            }
        }
        sh2_ui::SaveLoadAction::Close => {
            let in_campaign_save = state.campaign_orchestrator.as_ref().is_some_and(|orch| {
                matches!(
                    orch.phase,
                    sh2_core::campaign::CampaignPhase::OverlayMenu(
                        sh2_core::campaign::OverlayMenuKind::Save
                    )
                )
            });
            if in_campaign_save {
                if let Some(ref mut orch) = state.campaign_orchestrator {
                    orch.begin_save_menu_exit();
                }
                emit_menu_sound(state, MenuSoundCue::Cancel, "SaveLoad");
                return;
            }
            state.ingame_menus.save_load = None;
            state.ingame_menus.pending_save_thumbnail_capture = false;
            state.ingame_menus.cached_save_thumbnail = None;
            if !state.menu_ctrl.in_game_active
                && state.menu_ctrl.title_sm.phase == sh2_ui::menu::TitlePhase::LoadMenu
            {
                state
                    .menu_ctrl
                    .title_sm
                    .show_phase_immediately(sh2_ui::menu::TitlePhase::MainMenu);
            }
            emit_menu_sound(state, MenuSoundCue::Cancel, "SaveLoad");
        }
        sh2_ui::SaveLoadAction::None
        | sh2_ui::SaveLoadAction::ExportJson { .. }
        | sh2_ui::SaveLoadAction::ExportBinary { .. } => {}
    }
}
