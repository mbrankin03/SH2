//! Keyboard, mouse look, and scroll-zoom routing for Real-Time Photo Mode (`SH2-89`).

use sh2_debug::{PhotoCameraMode, RoomBoundsAabb};
use winit::keyboard::KeyCode;

use crate::state::AppState;

use super::toggle_photo_mode;

/// Handles keyboard events for Photo Mode. Returns `true` if the event was consumed.
pub(crate) fn handle_photo_mode_key(
    state: &mut AppState,
    key_code: KeyCode,
    pressed: bool,
    repeat: bool,
) -> bool {
    // Global F11 toggle in 3D gameplay / cutscenes when `DebugOptions::enable_photo_mode` is ON
    if key_code == KeyCode::F11 && pressed && !repeat {
        if state.photo_mode.active
            || (state.menu_ctrl.in_game_active
                && state.is_3d_gameplay_room()
                && state
                    .menu_ctrl
                    .options_menu
                    .original_config
                    .debug
                    .enable_photo_mode)
        {
            toggle_photo_mode(state);
            return true;
        }
        return false;
    }

    if !state.photo_mode.active {
        return false;
    }

    // Track held 6-DOF flight & roll keys on both press and release
    match key_code {
        KeyCode::KeyW => {
            state.photo_mode_hud.key_w = pressed;
            return true;
        }
        KeyCode::KeyS => {
            state.photo_mode_hud.key_s = pressed;
            return true;
        }
        KeyCode::KeyA => {
            state.photo_mode_hud.key_a = pressed;
            return true;
        }
        KeyCode::KeyD => {
            state.photo_mode_hud.key_d = pressed;
            return true;
        }
        KeyCode::KeyQ => {
            state.photo_mode_hud.key_q = pressed;
            return true;
        }
        KeyCode::KeyE => {
            state.photo_mode_hud.key_e = pressed;
            return true;
        }
        KeyCode::ShiftLeft | KeyCode::ShiftRight => {
            state.photo_mode_hud.key_shift = pressed;
            return true;
        }
        KeyCode::KeyZ => {
            state.photo_mode_hud.key_z = pressed;
            return true;
        }
        KeyCode::KeyC => {
            state.photo_mode_hud.key_c = pressed;
            return true;
        }
        _ => {}
    }

    if !pressed {
        return true;
    }

    let base_grain_pct = state
        .menu_ctrl
        .options_menu
        .original_config
        .video
        .grain_intensity;

    match key_code {
        KeyCode::Escape if !repeat => {
            toggle_photo_mode(state);
        }
        KeyCode::Tab if !repeat => {
            state.photo_mode.cycle_tab(!state.photo_mode_hud.key_shift);
        }
        KeyCode::ArrowUp => state.photo_mode.move_selection(-1),
        KeyCode::ArrowDown => state.photo_mode.move_selection(1),
        KeyCode::ArrowLeft => state.photo_mode.adjust_selected(-1, base_grain_pct),
        KeyCode::ArrowRight | KeyCode::Enter => state.photo_mode.adjust_selected(1, base_grain_pct),
        KeyCode::KeyH if !repeat => {
            state.photo_mode.overrides.hide_hud = !state.photo_mode.overrides.hide_hud;
            state.photo_mode.mark_dirty();
        }
        KeyCode::KeyR if !repeat => {
            state.photo_mode.reset_camera();
        }
        KeyCode::KeyG if !repeat => {
            state.photo_mode.director.safe_frame_guide =
                state.photo_mode.director.safe_frame_guide.cycle(true);
            state.photo_mode.mark_dirty();
        }
        KeyCode::Space if !repeat && state.photo_mode.in_cutscene => {
            state.photo_mode.director.cutscene_paused = !state.photo_mode.director.cutscene_paused;
            state.photo_mode.mark_dirty();
        }
        KeyCode::BracketLeft if state.photo_mode.in_cutscene => {
            let step = if state.photo_mode_hud.key_shift {
                -10
            } else {
                -1
            };
            state.photo_mode.director.request_step(step);
            state.photo_mode.mark_dirty();
        }
        KeyCode::BracketRight if state.photo_mode.in_cutscene => {
            let step = if state.photo_mode_hud.key_shift {
                10
            } else {
                1
            };
            state.photo_mode.director.request_step(step);
            state.photo_mode.mark_dirty();
        }
        KeyCode::F12 | KeyCode::KeyP if !repeat => {
            state.photo_mode.request_screenshot();
        }
        _ => {}
    }
    true
}

/// Applies mouse drag delta to Photo Mode 6-DOF look/orbit rotation when a mouse button is held.
pub(crate) fn handle_photo_mode_mouse_delta(state: &mut AppState, dx: f64, dy: f64) {
    if !state.photo_mode.active || (!state.mouse_left_pressed && !state.mouse_right_pressed) {
        return;
    }
    let bounds = state
        .sim_core
        .collision
        .room_bounds_aabb()
        .map(|(min, max)| RoomBoundsAabb::new(min, max));
    const SENSITIVITY: f32 = 0.004;
    state.photo_mode.camera.apply_look_delta(
        (dx as f32) * SENSITIVITY,
        -(dy as f32) * SENSITIVITY,
        bounds,
    );
    state.photo_mode.mark_dirty();
}

/// Applies scroll wheel zoom to Photo Mode focal length (`FreeFly`) or orbit distance (`Orbit`).
pub(crate) fn handle_photo_mode_scroll(state: &mut AppState, scroll_y: f32) {
    if !state.photo_mode.active || scroll_y.abs() < 1e-4 {
        return;
    }
    let bounds = state
        .sim_core
        .collision
        .room_bounds_aabb()
        .map(|(min, max)| RoomBoundsAabb::new(min, max));
    match state.photo_mode.camera.mode {
        PhotoCameraMode::FreeFly => {
            state.photo_mode.camera.adjust_focal_mm(scroll_y * 3.0);
        }
        PhotoCameraMode::Orbit => {
            state
                .photo_mode
                .camera
                .apply_orbit_zoom(-scroll_y * 250.0, bounds);
        }
    }
    state.photo_mode.mark_dirty();
}
