//! Keyboard and mouse input handlers for single-screen in-game menus.

use winit::keyboard::KeyCode;

use crate::menu_events::emit_menu_sound;
use crate::state::AppState;
use sh2_ui::map::PaperMapAction;
use sh2_ui::memo::MemoAction;
use sh2_ui::menu::{MenuNavAction, MenuSoundCue};

use super::actions::{
    self, apply_inventory_action, build_player_snapshot, handle_options_from_inventory_key,
};
use super::assets::{ensure_map_sheet_loaded, ensure_memo_assets_loaded};
use super::save_load::{
    handle_save_load_key, handle_save_load_mouse_click, handle_save_load_mouse_move,
    handle_save_load_mouse_wheel, handle_save_load_right_click,
};
use super::{
    open_map_direct, play_map_paper_sfx, reopen_inventory, restore_gameplay_phase_on_map_close,
    restore_gameplay_phase_on_memo_close,
};

/// Handles keyboard input while any single-screen in-game menu is open (non-repeat pulse).
pub(crate) fn handle_key_input(state: &mut AppState, key_code: KeyCode, pressed: bool) {
    handle_key_input_with_repeat(state, key_code, pressed, false);
}

/// Handles keyboard input while any single-screen in-game menu is open, with explicit OS
/// key-repeat filtering so held Confirm/Cancel/toggle keys never double-fire (`SH2-318`).
pub(crate) fn handle_key_input_with_repeat(
    state: &mut AppState,
    key_code: KeyCode,
    pressed: bool,
    repeat: bool,
) {
    // Track held directional keys for continuous paper map panning (`ChizuControl` 307.2/384.0 px/s)
    if state.ingame_menus.map_viewer.is_open {
        match key_code {
            KeyCode::KeyW | KeyCode::ArrowUp => state.ingame_menus.held_map_pan[0] = pressed,
            KeyCode::KeyS | KeyCode::ArrowDown => state.ingame_menus.held_map_pan[1] = pressed,
            KeyCode::KeyA | KeyCode::ArrowLeft => state.ingame_menus.held_map_pan[2] = pressed,
            KeyCode::KeyD | KeyCode::ArrowRight => state.ingame_menus.held_map_pan[3] = pressed,
            _ => {}
        }
    }

    let inv_options_open = state.ingame_menus.options_from_inventory
        && state.menu_ctrl.options_menu.sub_screen == sh2_ui::OptionsSubScreen::None;
    if let Some(cue) = state.menu_ctrl.handle_options_extra_chord_key(
        key_code == KeyCode::KeyQ,
        key_code == KeyCode::KeyE,
        pressed,
        inv_options_open,
    ) {
        emit_menu_sound(state, cue, "ExtraOptions");
        return;
    }

    if !pressed || should_ignore_menu_key_repeat(key_code, repeat) {
        return;
    }

    if state.ingame_menus.options_from_inventory {
        handle_options_from_inventory_key(state, key_code);
        return;
    }

    if state.ingame_menus.save_load.is_some() {
        handle_save_load_key(state, key_code);
        return;
    }

    if state.ingame_menus.map_viewer.is_open {
        // `SLUS_202.28` `ChizuMain` `case 4` (`0x001c6b90`) + `fontEachTurn` (`0x001b93a0`,
        // `Font/font.c:2672-2679`): while `"I don't have a map of this area."` is showing, only
        // Confirm (`_key_config`) and Cancel (`_DAT_0116db14`) are polled — Map (`_DAT_0116db54`)
        // is ignored until the map sheet itself is open (`ChizuControl` `0x001c8360:745-748`).
        let close_on_m = state.ingame_menus.map_viewer.no_map_message.is_none();
        let nav = key_to_nav(key_code, close_on_m, false);
        if let Some(nav) = nav {
            let return_to_inv = state.ingame_menus.map_viewer.opened_from_inventory;
            let (cue, action) = state
                .ingame_menus
                .map_viewer
                .handle_nav(nav, &state.sim_core.scenario.flags);
            emit_menu_sound(state, cue, "Map");
            match action {
                PaperMapAction::MapSheetChanged(new_id) => {
                    ensure_map_sheet_loaded(state, new_id);
                    play_map_paper_sfx(state);
                }
                PaperMapAction::Close => {
                    state.ingame_menus.held_map_pan = [false; 4];
                    if return_to_inv {
                        reopen_inventory(state);
                    } else if let Some(ref mut orch) = state.campaign_orchestrator {
                        restore_gameplay_phase_on_map_close(orch);
                    }
                }
                PaperMapAction::None => {}
            }
        }
        return;
    }

    if state.ingame_menus.memo_reader.is_open {
        if let Some(nav) = key_to_nav(key_code, false, false) {
            let (cue, action) = state.ingame_menus.memo_reader.handle_nav(
                nav,
                &state.sim_core.scenario.flags,
                state.ingame_menus.memo_messages.as_ref(),
            );
            emit_menu_sound(state, cue, "Memo");
            match action {
                MemoAction::TexturesChanged {
                    backdrop_path,
                    layer_path,
                } => ensure_memo_assets_loaded(state, backdrop_path, layer_path),
                MemoAction::Close => {
                    let return_to_inv = state.ingame_menus.memo_opened_from_inventory;
                    state.ingame_menus.memo_opened_from_inventory = false;
                    if return_to_inv {
                        reopen_inventory(state);
                    } else if let Some(ref mut orch) = state.campaign_orchestrator {
                        restore_gameplay_phase_on_memo_close(orch);
                    }
                }
                MemoAction::None => {}
            }
        }
        return;
    }

    if state.ingame_menus.inventory.is_open {
        if key_code == KeyCode::KeyM {
            open_map_direct(state, true);
            return;
        }
        if let Some(nav) = key_to_nav(key_code, false, true) {
            let snapshot = build_player_snapshot(state);
            let (cue, action) = state.ingame_menus.inventory.handle_nav(
                nav,
                &state.sim_core.scenario.inventory_mgr,
                &snapshot,
            );
            emit_menu_sound(state, cue, "Inventory");
            apply_inventory_action(state, action);
        }
    }
}

/// Returns `true` when an OS keyboard auto-repeat event (`repeat == true`) targets a
/// non-directional Confirm/Cancel/toggle key and must be suppressed across all in-game menus
/// (`Options`, `Save/Load`, `Map`, `Memo`, `Inventory`, `SH2-318`).
pub(super) fn should_ignore_menu_key_repeat(key_code: KeyCode, repeat: bool) -> bool {
    repeat
        && !matches!(
            key_code,
            KeyCode::ArrowUp
                | KeyCode::ArrowDown
                | KeyCode::ArrowLeft
                | KeyCode::ArrowRight
                | KeyCode::KeyW
                | KeyCode::KeyS
                | KeyCode::KeyA
                | KeyCode::KeyD
        )
}

pub(super) fn key_to_nav(
    key_code: KeyCode,
    close_on_m: bool,
    close_on_inv: bool,
) -> Option<MenuNavAction> {
    match key_code {
        KeyCode::KeyW | KeyCode::ArrowUp => Some(MenuNavAction::Up),
        KeyCode::KeyS | KeyCode::ArrowDown => Some(MenuNavAction::Down),
        KeyCode::KeyA | KeyCode::ArrowLeft => Some(MenuNavAction::Left),
        KeyCode::KeyD | KeyCode::ArrowRight => Some(MenuNavAction::Right),
        KeyCode::Enter | KeyCode::NumpadEnter | KeyCode::Space => Some(MenuNavAction::Confirm),
        KeyCode::Escape | KeyCode::Backspace => Some(MenuNavAction::Cancel),
        KeyCode::KeyM if close_on_m => Some(MenuNavAction::Cancel),
        KeyCode::Tab | KeyCode::KeyI if close_on_inv => Some(MenuNavAction::Cancel),
        _ => None,
    }
}

/// Routes mouse cursor movement when Inventory or Inventory->Options is open (`CommandWindowMouseFix.cpp`).
pub(crate) fn handle_mouse_move(state: &mut AppState, mouse_x: f32, mouse_y: f32) {
    let vw = state.surface_config.width.max(1) as f32;
    let vh = state.surface_config.height.max(1) as f32;
    if state.ingame_menus.options_from_inventory && !state.ingame_menus.options_closing_to_inventory
    {
        let (ox, oy, cw, ch) = sh2_ui::inventory::ps2_ui_canvas_rect(vw, vh);
        if cw > 0.0 && ch > 0.0 {
            let ps2_x = (mouse_x - ox) * 512.0 / cw;
            let ps2_y = (mouse_y - oy) * 448.0 / ch;
            if state.menu_ctrl.options_menu.handle_mouse_move(ps2_x, ps2_y) {
                state.menu_ctrl.revision = state.menu_ctrl.revision.wrapping_add(1);
                emit_menu_sound(state, MenuSoundCue::CursorMove, "Inventory Options");
            }
        }
        return;
    }
    let ui_mode = state
        .menu_ctrl
        .committed_config()
        .effective_ui_aspect_layout_mode();
    state.ingame_menus.inventory.ui_layout_mode = ui_mode;
    if let Some(ref mut sl) = state.ingame_menus.save_load {
        sl.ui_layout_mode = ui_mode;
    }
    if state.ingame_menus.save_load.is_some() {
        handle_save_load_mouse_move(state, mouse_x, mouse_y, vw, vh);
        return;
    }
    if state.ingame_menus.inventory.is_open {
        state
            .ingame_menus
            .inventory
            .handle_mouse_move(mouse_x, mouse_y, vw, vh);
    }
}

/// Routes left mouse click when Inventory, Inventory->Options, or Save/Load is open.
pub(crate) fn handle_mouse_click(state: &mut AppState, mouse_x: f32, mouse_y: f32) {
    let vw = state.surface_config.width.max(1) as f32;
    let vh = state.surface_config.height.max(1) as f32;
    if state.ingame_menus.options_from_inventory && !state.ingame_menus.options_closing_to_inventory
    {
        let (ox, oy, cw, ch) = sh2_ui::inventory::ps2_ui_canvas_rect(vw, vh);
        if cw > 0.0 && ch > 0.0 {
            let ps2_x = (mouse_x - ox) * 512.0 / cw;
            let ps2_y = (mouse_y - oy) * 448.0 / ch;
            if state.menu_ctrl.options_menu.sub_screen
                == sh2_ui::options::OptionsSubScreen::UnsavedChangesPrompt
            {
                if let Some(choice) = state
                    .menu_ctrl
                    .options_menu
                    .handle_unsaved_prompt_mouse_click(ps2_x, ps2_y)
                {
                    match choice {
                        sh2_ui::options::UnsavedPromptChoice::SaveAndApply => {
                            let cue = state.menu_ctrl.commit_options_and_save();
                            if let Some(cfg) = state.menu_ctrl.config_applied_pending.clone() {
                                crate::menu_events::sync_audio_config(state, &cfg);
                            }
                            state.ingame_menus.options_closing_to_inventory = true;
                            emit_menu_sound(state, cue, "Inventory Options");
                        }
                        sh2_ui::options::UnsavedPromptChoice::Discard => {
                            state.menu_ctrl.discard_options_and_restore_audio();
                            crate::menu_events::apply_pending_audio_preview(state);
                            state.ingame_menus.options_closing_to_inventory = true;
                            emit_menu_sound(state, MenuSoundCue::Cancel, "Inventory Options");
                        }
                        sh2_ui::options::UnsavedPromptChoice::Cancel => {
                            emit_menu_sound(state, MenuSoundCue::Cancel, "Inventory Options");
                        }
                    }
                }
                return;
            }
            if let Some(cue) = state
                .menu_ctrl
                .options_menu
                .handle_mouse_click(ps2_x, ps2_y)
            {
                state.menu_ctrl.queue_audio_preview_if_needed();
                crate::menu_events::apply_pending_audio_preview(state);
                if cue == sh2_ui::options::OptionsSoundCue::ValueChange {
                    actions::play_options_volume_or_cursor_sfx(state);
                } else {
                    emit_menu_sound(state, MenuSoundCue::Confirm, "Inventory Options");
                }
            }
        }
        return;
    }
    let ui_mode = state
        .menu_ctrl
        .committed_config()
        .effective_ui_aspect_layout_mode();
    state.ingame_menus.inventory.ui_layout_mode = ui_mode;
    if let Some(ref mut sl) = state.ingame_menus.save_load {
        sl.ui_layout_mode = ui_mode;
    }
    if state.ingame_menus.save_load.is_some() {
        handle_save_load_mouse_click(state, mouse_x, mouse_y, vw, vh);
        return;
    }
    if state.ingame_menus.inventory.is_open {
        let snapshot = build_player_snapshot(state);
        let (cue, action) = state.ingame_menus.inventory.handle_mouse_click(
            mouse_x,
            mouse_y,
            vw,
            vh,
            &state.sim_core.scenario.inventory_mgr,
            &snapshot,
        );
        emit_menu_sound(state, cue, "Inventory");
        apply_inventory_action(state, action);
    }
}

/// Routes right mouse click (Cancel / Back) when Save/Load or Inventory is open.
pub(crate) fn handle_mouse_right_click(state: &mut AppState) {
    if state.ingame_menus.save_load.is_some() {
        handle_save_load_right_click(state);
        return;
    }
    if state.ingame_menus.inventory.is_open {
        let snapshot = build_player_snapshot(state);
        let (cue, action) = state.ingame_menus.inventory.handle_nav(
            MenuNavAction::Cancel,
            &state.sim_core.scenario.inventory_mgr,
            &snapshot,
        );
        emit_menu_sound(state, cue, "Inventory");
        apply_inventory_action(state, action);
    }
}

/// Routes mouse scroll wheel when Inventory, Inventory->Options, or Save/Load is open.
pub(crate) fn handle_mouse_wheel(state: &mut AppState, steps: i32) {
    if steps == 0 {
        return;
    }
    if state.ingame_menus.save_load.is_some() {
        handle_save_load_mouse_wheel(state, steps);
        return;
    }
    if !state.ingame_menus.options_from_inventory || state.ingame_menus.options_closing_to_inventory
    {
        if state.ingame_menus.inventory.is_open {
            let snapshot = build_player_snapshot(state);
            let (cue, action) = state.ingame_menus.inventory.handle_mouse_wheel(
                steps,
                &state.sim_core.scenario.inventory_mgr,
                &snapshot,
            );
            emit_menu_sound(state, cue, "Inventory");
            apply_inventory_action(state, action);
        }
        return;
    }
    let vw = state.surface_config.width.max(1) as f32;
    let vh = state.surface_config.height.max(1) as f32;
    let hover_ps2 = state.last_cursor_pos.and_then(|(mx, my)| {
        let (ox, oy, cw, ch) = sh2_ui::inventory::ps2_ui_canvas_rect(vw, vh);
        if cw > 0.0 && ch > 0.0 {
            Some(((mx as f32 - ox) * 512.0 / cw, (my as f32 - oy) * 448.0 / ch))
        } else {
            None
        }
    });
    let cue = state
        .menu_ctrl
        .options_menu
        .handle_mouse_wheel(steps, hover_ps2);
    if cue != sh2_ui::options::OptionsSoundCue::None {
        state.menu_ctrl.revision = state.menu_ctrl.revision.wrapping_add(1);
        emit_menu_sound(state, MenuSoundCue::CursorMove, "Inventory Options");
    }
}

#[cfg(test)]
mod tests {
    use super::{key_to_nav, should_ignore_menu_key_repeat};
    use sh2_ui::menu::MenuNavAction;
    use winit::keyboard::KeyCode;

    #[test]
    fn test_key_to_nav_ignores_map_key_when_no_map_message_active() {
        assert_eq!(key_to_nav(KeyCode::KeyM, false, false), None);
        assert_eq!(
            key_to_nav(KeyCode::KeyM, true, false),
            Some(MenuNavAction::Cancel)
        );
        assert_eq!(
            key_to_nav(KeyCode::Enter, false, false),
            Some(MenuNavAction::Confirm)
        );
        assert_eq!(
            key_to_nav(KeyCode::Escape, false, false),
            Some(MenuNavAction::Cancel)
        );
    }

    #[test]
    fn test_should_ignore_menu_key_repeat_filters_non_directional_keys() {
        assert!(!should_ignore_menu_key_repeat(KeyCode::Enter, false));
        assert!(!should_ignore_menu_key_repeat(KeyCode::Escape, false));
        assert!(!should_ignore_menu_key_repeat(KeyCode::KeyM, false));
        assert!(should_ignore_menu_key_repeat(KeyCode::Enter, true));
        assert!(should_ignore_menu_key_repeat(KeyCode::Space, true));
        assert!(should_ignore_menu_key_repeat(KeyCode::Escape, true));
        assert!(should_ignore_menu_key_repeat(KeyCode::KeyM, true));
        assert!(should_ignore_menu_key_repeat(KeyCode::KeyI, true));
        assert!(should_ignore_menu_key_repeat(KeyCode::Tab, true));
        // Directional keys still allow repeat (throttled in Inventory by `DAT_0116e3e7`).
        assert!(!should_ignore_menu_key_repeat(KeyCode::ArrowLeft, true));
        assert!(!should_ignore_menu_key_repeat(KeyCode::ArrowRight, true));
        assert!(!should_ignore_menu_key_repeat(KeyCode::KeyA, true));
        assert!(!should_ignore_menu_key_repeat(KeyCode::KeyD, true));
    }
}
