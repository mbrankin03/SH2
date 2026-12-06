//! Keyboard input handling for the Grapple Animation & Elevation Inspection Room (`SH2-57`).

use winit::keyboard::KeyCode;

use crate::state::AppState;
use sh2_ui::menu::TitlePhase;

pub(super) fn handle_key_input(
    state: &mut AppState,
    key_code: KeyCode,
    pressed: bool,
    _repeat: bool,
) {
    match key_code {
        KeyCode::Escape | KeyCode::Backspace if pressed => {
            state.exit_room_to_menu(TitlePhase::TestRoomsSelect);
            tracing::info!("Returned from Grapple Animation Room to Test Rooms menu.");
        }
        KeyCode::Tab | KeyCode::KeyN if pressed => {
            state.grapple_viewer.next_entry();
            tracing::info!(
                "[Grapple Viewer] Switched to encounter: {}",
                state.grapple_viewer.current_entry().name
            );
        }
        KeyCode::KeyP if pressed => {
            state.grapple_viewer.prev_entry();
            tracing::info!(
                "[Grapple Viewer] Switched to encounter: {}",
                state.grapple_viewer.current_entry().name
            );
        }
        KeyCode::Digit1 if pressed => {
            state.grapple_viewer.cycle_enemy_clip();
            tracing::info!(
                "[Grapple Viewer] Creature clip: {}",
                state.grapple_viewer.active_enemy_clip_name()
            );
        }
        KeyCode::Digit2 if pressed => {
            if state.sim_core.input.state.is_running {
                state.grapple_viewer.prev_james_clip();
            } else {
                state.grapple_viewer.next_james_clip();
            }
            tracing::info!(
                "[Grapple Viewer] James clip: {}",
                state.grapple_viewer.active_james_clip_name()
            );
        }
        KeyCode::Digit4 if pressed => {
            state.grapple_viewer.prev_james_clip();
            tracing::info!(
                "[Grapple Viewer] James clip: {}",
                state.grapple_viewer.active_james_clip_name()
            );
        }
        KeyCode::Digit3 if pressed => {
            let forward = !state.sim_core.input.state.is_running;
            state.grapple_viewer.cycle_anm_source(forward);
            tracing::info!(
                "[Grapple Viewer] James ANM source: {:?}",
                state.grapple_viewer.active_james_anm_source()
            );
        }
        KeyCode::KeyM if pressed => {
            state.grapple_viewer.toggle_scrub_mode();
            tracing::info!(
                "[Grapple Viewer] Free timeline scrub mode: {}",
                state.grapple_viewer.is_free_scrubbing
            );
        }
        KeyCode::PageDown if pressed => {
            if state.grapple_viewer.is_free_scrubbing {
                state.grapple_viewer.scrub_shift(15);
                tracing::info!(
                    "[Grapple Viewer] Scrub window: {}..={}",
                    state.grapple_viewer.scrub_start_frame,
                    state.grapple_viewer.scrub_start_frame
                        + state.grapple_viewer.scrub_window_len.saturating_sub(1)
                );
            } else {
                state.grapple_viewer.next_entry();
                tracing::info!(
                    "[Grapple Viewer] Switched to encounter: {}",
                    state.grapple_viewer.current_entry().name
                );
            }
        }
        KeyCode::PageUp if pressed => {
            if state.grapple_viewer.is_free_scrubbing {
                state.grapple_viewer.scrub_shift(-15);
                tracing::info!(
                    "[Grapple Viewer] Scrub window: {}..={}",
                    state.grapple_viewer.scrub_start_frame,
                    state.grapple_viewer.scrub_start_frame
                        + state.grapple_viewer.scrub_window_len.saturating_sub(1)
                );
            } else {
                state.grapple_viewer.prev_entry();
                tracing::info!(
                    "[Grapple Viewer] Switched to encounter: {}",
                    state.grapple_viewer.current_entry().name
                );
            }
        }
        KeyCode::Home if pressed => {
            state.grapple_viewer.scrub_jump_start();
        }
        KeyCode::End if pressed => {
            let max_f = state
                .grapple_viewer
                .active_james_anm_source()
                .total_frames();
            state.grapple_viewer.scrub_jump_end(max_f);
        }
        KeyCode::Comma if pressed => {
            state.grapple_viewer.scrub_adjust_window(-5);
            tracing::info!(
                "[Grapple Viewer] Scrub window len: {}",
                state.grapple_viewer.scrub_window_len
            );
        }
        KeyCode::Period if pressed => {
            state.grapple_viewer.scrub_adjust_window(5);
            tracing::info!(
                "[Grapple Viewer] Scrub window len: {}",
                state.grapple_viewer.scrub_window_len
            );
        }
        KeyCode::ShiftLeft | KeyCode::ShiftRight => {
            state.sim_core.input.state.is_running = pressed;
        }
        KeyCode::Space if pressed => {
            state.grapple_viewer.toggle_pause();
            tracing::info!(
                "[Grapple Viewer] Playback paused: {}",
                state.grapple_viewer.is_paused
            );
        }
        KeyCode::BracketLeft if pressed => {
            state.grapple_viewer.step_frame(false);
        }
        KeyCode::BracketRight if pressed => {
            state.grapple_viewer.step_frame(true);
        }
        KeyCode::Minus | KeyCode::NumpadSubtract if pressed => {
            state.grapple_viewer.adjust_speed(false);
            tracing::info!(
                "[Grapple Viewer] Playback speed: {:.2}x",
                state.grapple_viewer.playback_speed
            );
        }
        KeyCode::Equal | KeyCode::NumpadAdd if pressed => {
            state.grapple_viewer.adjust_speed(true);
            tracing::info!(
                "[Grapple Viewer] Playback speed: {:.2}x",
                state.grapple_viewer.playback_speed
            );
        }
        KeyCode::KeyI | KeyCode::ArrowUp if pressed => {
            // In PS2 world space, UP is -Y
            state.grapple_viewer.adjust_james_elevation(-25.0);
            tracing::info!(
                "[Grapple Viewer] James Y elevation: {:.1} mm",
                state.grapple_viewer.james_y_offset
            );
        }
        KeyCode::KeyK | KeyCode::ArrowDown if pressed => {
            state.grapple_viewer.adjust_james_elevation(25.0);
            tracing::info!(
                "[Grapple Viewer] James Y elevation: {:.1} mm",
                state.grapple_viewer.james_y_offset
            );
        }
        KeyCode::KeyJ | KeyCode::ArrowLeft if pressed => {
            state.grapple_viewer.adjust_relative_distance(-25.0);
            tracing::info!(
                "[Grapple Viewer] Creature Z distance: {:.1} mm",
                state.grapple_viewer.relative_z_offset
            );
        }
        KeyCode::KeyL | KeyCode::ArrowRight if pressed => {
            state.grapple_viewer.adjust_relative_distance(25.0);
            tracing::info!(
                "[Grapple Viewer] Creature Z distance: {:.1} mm",
                state.grapple_viewer.relative_z_offset
            );
        }
        KeyCode::KeyR if pressed => {
            state.grapple_viewer.reset_for_current_entry();
            tracing::info!("[Grapple Viewer] Reset framing & offsets to default.");
        }
        KeyCode::KeyB if pressed => {
            state.grapple_viewer.skeleton_overlay = !state.grapple_viewer.skeleton_overlay;
        }
        KeyCode::KeyH | KeyCode::KeyT if pressed => {
            let next_quality = state
                .menu_ctrl
                .options_menu
                .original_config
                .video
                .texture_quality
                .next();
            state
                .menu_ctrl
                .options_menu
                .original_config
                .video
                .texture_quality = next_quality;
            state
                .menu_ctrl
                .options_menu
                .original_config
                .video
                .texture_quality = next_quality;
            state.apply_texture_quality_async(next_quality);
            tracing::info!(
                "[Grapple Viewer] Switched Texture Quality -> {:?} ({})",
                next_quality,
                next_quality.label()
            );
        }
        KeyCode::KeyW => {
            state.key_forward = pressed;
        }
        KeyCode::KeyS => {
            state.key_backward = pressed;
        }
        KeyCode::KeyA => {
            state.key_left = pressed;
        }
        KeyCode::KeyD => {
            state.key_right = pressed;
        }
        KeyCode::KeyQ => {
            state.key_zoom_in = pressed;
        }
        KeyCode::KeyE => {
            state.key_zoom_out = pressed;
        }
        KeyCode::KeyZ => {
            state.key_pan_up = pressed;
        }
        KeyCode::KeyX => {
            state.key_pan_down = pressed;
        }
        _ => {}
    }
}
