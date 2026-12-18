//! Keyboard input routing for the Developer Console GUI and global playtest hotkeys.

use winit::event::{ElementState, KeyEvent};
use winit::keyboard::{KeyCode, PhysicalKey};

use sh2_debug::{DevCommand, DevConsoleTab};
use sh2_ui::DEV_CONSOLE_VISIBLE_ROWS;

use crate::state::AppState;

use super::exec::execute_dev_command;

/// Returns `true` when `--dev` gameplay assist hotkeys (`\` Fast-Forward hold, `End` cutscene
/// jump-to-end) are allowed to activate (live in-game session with no menu or overlay open).
#[must_use]
pub(crate) const fn allow_dev_assist_gameplay_hotkeys(
    in_game_active: bool,
    pause_menu_open: bool,
    ingame_menus_open: bool,
    dev_console_open: bool,
    photo_mode_active: bool,
    bug_reporter_open: bool,
) -> bool {
    in_game_active
        && !pause_menu_open
        && !ingame_menus_open
        && !dev_console_open
        && !photo_mode_active
        && !bug_reporter_open
}

/// Handles global developer hotkeys (`Backquote`, `F4`, `F6`, `F7`, `F8`, `F9`, `End`, `\`) and
/// Noclip vertical flight keys (`Q`/`E`) when Dev Mode is enabled.
///
/// Returns `true` if the key event was consumed.
pub(crate) fn handle_global_dev_hotkeys(
    state: &mut AppState,
    key_code: KeyCode,
    pressed: bool,
    repeat: bool,
) -> bool {
    if !state.dev_console.enabled {
        return false;
    }

    let can_use_assist_hotkeys = allow_dev_assist_gameplay_hotkeys(
        state.menu_ctrl.in_game_active,
        state.menu_ctrl.pause_menu.is_open,
        state.ingame_menus.is_any_open(),
        state.dev_console.is_open,
        state.photo_mode.active,
        state.bug_reporter.is_open,
    );

    // Track temporary 4.0x Fast-Forward hold (`\`) only during active gameplay with no menu/overlay
    // open, while always clearing `fast_forward_held` on key release so it can never stick `true`.
    if key_code == KeyCode::Backslash {
        if !pressed {
            let was_held = state.dev_assists.fast_forward_held;
            state.dev_assists.fast_forward_held = false;
            return was_held || can_use_assist_hotkeys;
        }
        if can_use_assist_hotkeys {
            state.dev_assists.fast_forward_held = true;
            return true;
        }
        return false;
    }

    // Track dedicated Q/E vertical flight keys while Noclip is active (works in Campaign mode).
    if state.dev_console.cheats.noclip && !state.dev_console.is_open {
        match key_code {
            KeyCode::KeyQ => {
                state.dev_console.cheats.noclip_ascend = pressed;
                return true;
            }
            KeyCode::KeyE => {
                state.dev_console.cheats.noclip_descend = pressed;
                return true;
            }
            _ => {}
        }
    }

    if !pressed || repeat {
        return false;
    }

    match key_code {
        KeyCode::Backquote => {
            let opened = state.dev_console.toggle_open();
            state.clear_held_gameplay_keys();
            state.dev_console.cheats.noclip_ascend = false;
            state.dev_console.cheats.noclip_descend = false;
            if !opened {
                state.dev_console_surface = None;
            }
            state.sync_cursor_grab_for_camera();
            tracing::info!(
                "[DevConsole] Overlay {}",
                if opened { "OPEN" } else { "CLOSED" }
            );
            true
        }
        KeyCode::F4 => {
            execute_dev_command(state, DevCommand::Noclip(None));
            true
        }
        KeyCode::F6 => {
            execute_dev_command(state, DevCommand::GodMode(None));
            true
        }
        KeyCode::F7 => {
            execute_dev_command(state, DevCommand::Speed(None));
            true
        }
        KeyCode::F8 => {
            execute_dev_command(state, DevCommand::GiveStageKeys);
            true
        }
        KeyCode::F9 => {
            execute_dev_command(state, DevCommand::SkipCutscene);
            true
        }
        KeyCode::End if can_use_assist_hotkeys && state.drama_demo_session.is_some() => {
            execute_dev_command(state, DevCommand::CutsceneEnd);
            true
        }
        _ => false,
    }
}

/// Handles keyboard input while the Developer Console GUI is open.
///
/// Returns `true` if the console is open and consumed the event (blocking gameplay input).
pub(crate) fn handle_dev_console_key_event(state: &mut AppState, key_event: &KeyEvent) -> bool {
    if !state.dev_console.enabled || !state.dev_console.is_open {
        return false;
    }

    let pressed = key_event.state == ElementState::Pressed;
    if !pressed {
        return true;
    }

    if let PhysicalKey::Code(code) = key_event.physical_key {
        match code {
            KeyCode::Escape | KeyCode::Backquote => {
                state.dev_console.is_open = false;
                state.dev_console_surface = None;
                state.dev_console.mark_dirty();
                state.clear_held_gameplay_keys();
                state.sync_cursor_grab_for_camera();
                return true;
            }
            KeyCode::Tab => {
                state.dev_console.cycle_tab();
                return true;
            }
            KeyCode::ArrowUp => {
                state
                    .dev_console
                    .move_selection(-1, DEV_CONSOLE_VISIBLE_ROWS);
                return true;
            }
            KeyCode::ArrowDown => {
                state
                    .dev_console
                    .move_selection(1, DEV_CONSOLE_VISIBLE_ROWS);
                return true;
            }
            KeyCode::PageUp => {
                state
                    .dev_console
                    .move_selection(-8, DEV_CONSOLE_VISIBLE_ROWS);
                return true;
            }
            KeyCode::PageDown => {
                state
                    .dev_console
                    .move_selection(8, DEV_CONSOLE_VISIBLE_ROWS);
                return true;
            }
            KeyCode::Backspace => {
                state.dev_console.backspace();
                return true;
            }
            KeyCode::Enter | KeyCode::NumpadEnter => {
                if let Some(res) = state.dev_console.submit() {
                    match res {
                        Ok(cmd) => execute_dev_command(state, cmd),
                        Err(err) => state.dev_console.push_log(format!("ERR: {err}")),
                    }
                }
                return true;
            }
            KeyCode::Digit1 if state.dev_console.input_buffer.is_empty() => {
                state.dev_console.set_tab(DevConsoleTab::Checkpoints);
                return true;
            }
            KeyCode::Digit2 if state.dev_console.input_buffer.is_empty() => {
                state.dev_console.set_tab(DevConsoleTab::Stages);
                return true;
            }
            KeyCode::Digit3 if state.dev_console.input_buffer.is_empty() => {
                state.dev_console.set_tab(DevConsoleTab::Commands);
                return true;
            }
            _ => {}
        }
    }

    if let Some(ref text) = key_event.text {
        for ch in text.chars() {
            if ch != '`' && ch != '~' {
                state.dev_console.push_char(ch);
            }
        }
    }

    true
}

#[cfg(test)]
mod tests {
    use super::allow_dev_assist_gameplay_hotkeys;

    #[test]
    fn assist_hotkeys_require_live_unobstructed_gameplay() {
        assert!(allow_dev_assist_gameplay_hotkeys(
            true, false, false, false, false, false
        ));
        assert!(!allow_dev_assist_gameplay_hotkeys(
            false, false, false, false, false, false
        ));
        assert!(!allow_dev_assist_gameplay_hotkeys(
            true, true, false, false, false, false
        ));
        assert!(!allow_dev_assist_gameplay_hotkeys(
            true, false, true, false, false, false
        ));
        assert!(!allow_dev_assist_gameplay_hotkeys(
            true, false, false, true, false, false
        ));
        assert!(!allow_dev_assist_gameplay_hotkeys(
            true, false, false, false, true, false
        ));
        assert!(!allow_dev_assist_gameplay_hotkeys(
            true, false, false, false, false, true
        ));
    }
}
