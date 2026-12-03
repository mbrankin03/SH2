//! Keyboard routing for the `SH2-43` Playtest Bug Reporter modal & global hotkey (`F10` / `F8`).

use winit::event::{ElementState, KeyEvent, MouseButton};
use winit::keyboard::{KeyCode, PhysicalKey};

use sh2_ui::{hit_test_bug_reporter_modal, window_to_modal_coords, BugReporterHitTarget};

use crate::state::AppState;

use super::{cancel_bug_reporter_modal, open_bug_reporter_modal, submit_active_bug_report};

/// Handles global hotkey triggers for the Playtest Bug Reporter.
///
/// - `F10` always opens the bug reporter (works in gameplay, cutscenes, menus, and Dev Mode).
/// - `F8` also opens the bug reporter when Dev Mode is **disabled** (preserving `F8` Stage Keys
///   while Dev Mode is active).
pub(crate) fn handle_bug_reporter_global_hotkey(
    state: &mut AppState,
    key_code: KeyCode,
    pressed: bool,
    repeat: bool,
) -> bool {
    if !pressed || repeat {
        return false;
    }

    let trigger = match key_code {
        KeyCode::F10 => true,
        KeyCode::F8 => !state.dev_console.enabled,
        _ => false,
    };

    if !trigger {
        return false;
    }

    if state.bug_reporter.is_open {
        cancel_bug_reporter_modal(state);
    } else {
        open_bug_reporter_modal(state);
    }
    true
}

/// Handles all keyboard events while the Playtest Bug Reporter modal is open.
///
/// Returns `true` when the modal is open and consumed the event (blocking gameplay/menu input).
pub(crate) fn handle_bug_reporter_key_event(state: &mut AppState, key_event: &KeyEvent) -> bool {
    if !state.bug_reporter.is_open {
        return false;
    }

    let pressed = key_event.state == ElementState::Pressed;
    if !pressed {
        return true;
    }

    if let PhysicalKey::Code(code) = key_event.physical_key {
        match code {
            KeyCode::Escape | KeyCode::F10 => {
                cancel_bug_reporter_modal(state);
                return true;
            }
            KeyCode::F8 if !state.dev_console.enabled => {
                cancel_bug_reporter_modal(state);
                return true;
            }
            KeyCode::Tab => {
                let forward = !state.bug_reporter_hud.modifiers.shift_key();
                state.bug_reporter.cycle_category(forward);
                return true;
            }
            KeyCode::Backspace => {
                state.bug_reporter.backspace();
                return true;
            }
            KeyCode::Delete => {
                state.bug_reporter.delete_forward();
                return true;
            }
            KeyCode::ArrowLeft => {
                state.bug_reporter.move_cursor_left();
                return true;
            }
            KeyCode::ArrowRight => {
                state.bug_reporter.move_cursor_right();
                return true;
            }
            KeyCode::Home => {
                state.bug_reporter.move_cursor_home();
                return true;
            }
            KeyCode::End => {
                state.bug_reporter.move_cursor_end();
                return true;
            }
            KeyCode::Enter | KeyCode::NumpadEnter => {
                submit_active_bug_report(state);
                return true;
            }
            _ => {}
        }
    }

    let mods = state.bug_reporter_hud.modifiers;
    if !mods.control_key() && !mods.alt_key() && !mods.super_key() {
        if let Some(ref text) = key_event.text {
            for ch in text.chars() {
                state.bug_reporter.push_char(ch);
            }
        }
    }

    true
}

/// Handles mouse button clicks while the Playtest Bug Reporter modal is open, allowing the user
/// to click anywhere inside the note box to position the editing cursor or click a category pill.
pub(crate) fn handle_bug_reporter_mouse_click(
    state: &mut AppState,
    button: MouseButton,
    pressed: bool,
) {
    if !pressed || button != MouseButton::Left || !state.bug_reporter.is_open {
        return;
    }
    let Some((mx, my)) = state.last_cursor_pos else {
        return;
    };
    let win_w = state.surface_config.width.max(1) as f32;
    let win_h = state.surface_config.height.max(1) as f32;
    let Some((modal_x, modal_y)) = window_to_modal_coords(mx as f32, my as f32, win_w, win_h)
    else {
        return;
    };
    if let Some(target) = hit_test_bug_reporter_modal(&state.bug_reporter, modal_x, modal_y) {
        match target {
            BugReporterHitTarget::Category(cat) => state.bug_reporter.set_category(cat),
            BugReporterHitTarget::NoteCursor(idx) => state.bug_reporter.set_cursor_pos(idx),
        }
    }
}
