//! Mouse button, cursor motion, and scroll wheel event handlers extracted from `main.rs`.

use winit::dpi::PhysicalPosition;
use winit::event::{ElementState, MouseButton, MouseScrollDelta};
use winit::event_loop::ActiveEventLoop;

use crate::ingame_menus;
use crate::menu_events::{self, emit_menu_sound};
use crate::state::AppState;
use sh2_ui::menu::{MenuNavAction, TestRoomKind};

pub(crate) fn handle_mouse_input(
    state: &mut AppState,
    event_loop: &ActiveEventLoop,
    element_state: ElementState,
    button: MouseButton,
) {
    #[cfg(feature = "dev-tools")]
    if state.bug_reporter.is_open {
        let pressed = element_state == ElementState::Pressed;
        crate::bug_reporter_hud::handle_bug_reporter_mouse_click(state, button, pressed);
        return;
    }
    #[cfg(feature = "dev-tools")]
    if state.dev_console.enabled && state.dev_console.is_open {
        let pressed = element_state == ElementState::Pressed;
        crate::dev_console_hud::handle_dev_console_mouse_click(state, button, pressed);
        return;
    }
    let pressed = element_state == ElementState::Pressed;
    if button == MouseButton::Left {
        state.mouse_left_pressed = pressed;
    } else if button == MouseButton::Right {
        state.mouse_right_pressed = pressed;
    }

    if pressed && !state.menu_ctrl.in_game_active {
        state.last_input_was_gamepad = false;
        state.menu_cursor.on_mouse_button_or_wheel();
        // Left/right click cancels Title Screen attract-mode `open.bik` (`MoviePlayOPMovie` `0x00287910`)
        if state.menu_ctrl.title_sm.attract_movie_requested
            && state.fmv_session.is_some()
            && matches!(button, MouseButton::Left | MouseButton::Right)
        {
            crate::rooms::fmv_player::stop_active_fmv_session(state);
            state.menu_ctrl.title_sm.attract_movie_requested = false;
            state.menu_ctrl.title_sm.phase = sh2_ui::menu::TitlePhase::TitleLogo;
            state.menu_ctrl.title_sm.start_fade_in();
            return;
        }

        // Left/right click smoothly fades out an active `CREDITS` FMV back to the `CREDITS` modal (`SH2-256`)
        if state.menu_ctrl.title_sm.phase == sh2_ui::menu::TitlePhase::Credits
            && matches!(
                state.menu_ctrl.title_sm.credits_sub_view,
                sh2_ui::menu::CreditsSubView::PlayingMovie { .. }
            )
            && matches!(button, MouseButton::Left | MouseButton::Right)
        {
            if !state.menu_ctrl.title_sm.is_fading_out {
                crate::rooms::fmv_player::fade_out_fmv_audio(
                    state,
                    std::time::Duration::from_millis(450),
                );
                state.menu_ctrl.title_sm.pending_credits_movie = None;
                state.menu_ctrl.title_sm.start_fade_out_duration(0.45);
            }
            return;
        }

        // Left click confirms/skips the loading screen when active
        if state.menu_ctrl.title_sm.phase == sh2_ui::menu::TitlePhase::TransitionToGame
            && button == MouseButton::Left
        {
            if let Some(ref mut ls) = state.loading_screen {
                if ls.handle_confirm() {
                    tracing::info!("Loading Screen: Player clicked continue.");
                    if let Some(ref mut engine) = state.audio_engine {
                        let _ = sh2_audio::play_menu_sound(
                            engine,
                            state.audio_bank.as_ref(),
                            sh2_audio::SoundCueKind::Confirm,
                        );
                    }
                }
                return;
            }
        }

        if state.ingame_menus.save_load.is_some() {
            if button == MouseButton::Right {
                ingame_menus::handle_mouse_right_click(state);
            } else if let Some((mx, my)) = state.last_cursor_pos {
                ingame_menus::handle_mouse_click(state, mx as f32, my as f32);
            }
            return;
        }
        let vw = state.surface_config.width.max(1) as f32;
        let vh = state.surface_config.height.max(1) as f32;
        let sound = match button {
            MouseButton::Right | MouseButton::Back => {
                state.menu_ctrl.handle_nav(MenuNavAction::Cancel)
            }
            MouseButton::Left => {
                if let Some((mx, my)) = state.last_cursor_pos {
                    state
                        .menu_ctrl
                        .handle_mouse_click(mx as f32, my as f32, vw, vh)
                } else {
                    state.menu_ctrl.handle_nav(MenuNavAction::Confirm)
                }
            }
            _ => sh2_ui::menu::MenuSoundCue::None,
        };
        emit_menu_sound(state, sound, "Menu");
        if state.menu_ctrl.title_sm.exit_requested {
            tracing::info!("Main Menu: Exit confirmed via mouse, closing application.");
            event_loop.exit();
        }
    } else if pressed && state.menu_ctrl.in_game_active && state.menu_ctrl.pause_menu.is_open {
        state.last_input_was_gamepad = false;
        state.menu_cursor.on_mouse_button_or_wheel();
        if button == MouseButton::Right {
            menu_events::handle_pause_menu_right_click(state);
        } else if button == MouseButton::Left {
            if let Some((mx, my)) = state.last_cursor_pos {
                menu_events::handle_pause_menu_mouse_click(state, mx as f32, my as f32);
            }
        }
    } else if pressed && state.menu_ctrl.in_game_active && state.ingame_menus.is_any_open() {
        state.last_input_was_gamepad = false;
        state.menu_cursor.on_mouse_button_or_wheel();
        if button == MouseButton::Right {
            if state.ingame_menus.options_from_inventory {
                ingame_menus::handle_key_input(state, winit::keyboard::KeyCode::Escape, true);
            } else if state.ingame_menus.save_load.is_some() || state.ingame_menus.inventory.is_open
            {
                ingame_menus::handle_mouse_right_click(state);
            }
        } else if button == MouseButton::Left {
            if let Some((mx, my)) = state.last_cursor_pos {
                ingame_menus::handle_mouse_click(state, mx as f32, my as f32);
            }
        }
    } else if state.menu_ctrl.in_game_active
        && !state.menu_ctrl.pause_menu.is_open
        && !state.ingame_menus.is_any_open()
        && state.is_3d_gameplay_room()
    {
        if crate::rooms::campaign_room::input::is_cutaway_or_prog_active(state) {
            if pressed {
                if button == MouseButton::Right {
                    let _ = crate::rooms::campaign_room::apply_campaign_confirm_or_cancel(
                        &mut state.campaign_messages,
                        &mut state.campaign_pending_input,
                        false,
                        false,
                        true,
                    );
                }
            } else if button == MouseButton::Right {
                state.key_ready_held = false;
            } else if button == MouseButton::Left {
                state.key_attack_held = false;
            }
            return;
        }
        let combat_active = state.active_test_room == TestRoomKind::CombatArena
            || state.campaign_orchestrator.is_some();
        if button == MouseButton::Right {
            state.key_ready_held = pressed;
        } else if button == MouseButton::Left && combat_active {
            if pressed && !state.key_attack_held {
                state.key_attack_pressed = true;
            }
            state.key_attack_held = pressed;
        }
        if pressed
            && combat_active
            && state.combat_arena.player.mode == sh2_core::combat::CombatMode::Held
        {
            state.struggle_button_press_count += 1;
        }
    }
}

pub(crate) fn handle_cursor_moved(state: &mut AppState, position: PhysicalPosition<f64>) {
    #[cfg(feature = "dev-tools")]
    if state.bug_reporter.is_open {
        state.last_cursor_pos = Some((position.x, position.y));
        return;
    }
    #[cfg(feature = "dev-tools")]
    let (dev_console_open, bug_reporter_open, photo_mode_active) = (
        state.dev_console.is_open,
        state.bug_reporter.is_open,
        state.photo_mode.active,
    );
    #[cfg(not(feature = "dev-tools"))]
    let (dev_console_open, bug_reporter_open, photo_mode_active) = (false, false, false);

    let accept_menu_cursor = crate::state::menu_cursor::should_accept_menu_cursor_motion(
        state.menu_ctrl.in_game_active,
        state.menu_ctrl.pause_menu.is_open,
        state.ingame_menus.is_any_open(),
        dev_console_open,
        bug_reporter_open,
        photo_mode_active,
    );
    let cursor_active =
        accept_menu_cursor && state.menu_cursor.on_cursor_moved((position.x, position.y));
    if cursor_active {
        state.last_input_was_gamepad = false;
        let vw = state.surface_config.width.max(1) as f32;
        let vh = state.surface_config.height.max(1) as f32;
        if !state.menu_ctrl.in_game_active && state.ingame_menus.save_load.is_some() {
            ingame_menus::handle_mouse_move(state, position.x as f32, position.y as f32);
        } else if !state.menu_ctrl.in_game_active || state.menu_ctrl.pause_menu.is_open {
            let cue =
                state
                    .menu_ctrl
                    .handle_mouse_move(position.x as f32, position.y as f32, vw, vh);
            if cue != sh2_ui::menu::MenuSoundCue::None {
                emit_menu_sound(state, cue, "MenuHover");
            }
        } else if state.menu_ctrl.in_game_active && state.ingame_menus.is_any_open() {
            ingame_menus::handle_mouse_move(state, position.x as f32, position.y as f32);
        }
    }
    #[cfg(feature = "dev-tools")]
    if let Some((last_x, last_y)) = state.last_cursor_pos {
        let dx = (position.x - last_x) as f32;
        let dy = (position.y - last_y) as f32;
        if state.photo_mode.active {
            crate::photo_mode_hud::handle_photo_mode_mouse_delta(
                state,
                position.x - last_x,
                position.y - last_y,
            );
            state.last_cursor_pos = Some((position.x, position.y));
            return;
        }
        if state.menu_ctrl.in_game_active {
            if state.active_test_room == TestRoomKind::ModelAndTextureViewer {
                if state.mouse_left_pressed {
                    state.model_viewer.camera.orbit(-dx * 0.007, dy * 0.007);
                } else if state.mouse_right_pressed {
                    state.model_viewer.camera.pan(-dx * 2.0, dy * 2.0);
                }
            } else if state.active_test_room == TestRoomKind::GrappleAnimationRoom {
                if state.mouse_left_pressed {
                    state.grapple_viewer.camera.orbit(-dx * 0.007, dy * 0.007);
                } else if state.mouse_right_pressed {
                    state.grapple_viewer.camera.pan(-dx * 2.0, dy * 2.0);
                }
            }
        }
    }
    state.last_cursor_pos = Some((position.x, position.y));
}

pub(crate) fn handle_mouse_wheel(state: &mut AppState, delta: MouseScrollDelta) {
    #[cfg(feature = "dev-tools")]
    if state.bug_reporter.is_open {
        return;
    }
    #[cfg(feature = "dev-tools")]
    if state.photo_mode.active {
        let raw_lines = match delta {
            MouseScrollDelta::LineDelta(_, y) => y,
            MouseScrollDelta::PixelDelta(pos) => (pos.y as f32) / 36.0,
        };
        crate::photo_mode_hud::handle_photo_mode_scroll(state, raw_lines);
        return;
    }
    let raw_lines = match delta {
        MouseScrollDelta::LineDelta(_, y) => y,
        MouseScrollDelta::PixelDelta(pos) => (pos.y as f32) / 36.0,
    };
    #[cfg(feature = "dev-tools")]
    if state.dev_console.enabled && state.dev_console.is_open {
        if raw_lines.abs() >= 0.1 {
            crate::dev_console_hud::handle_dev_console_mouse_wheel(state, raw_lines);
        }
        return;
    }
    if !state.menu_ctrl.in_game_active
        || (state.menu_ctrl.pause_menu.is_open
            && state.menu_ctrl.pause_menu.sub_phase == sh2_ui::pause::PauseSubPhase::InOptionsMenu)
        || state.ingame_menus.options_from_inventory
        || state.ingame_menus.save_load.is_some()
        || state.ingame_menus.inventory.is_open
    {
        let steps = if raw_lines.abs() >= 0.1 {
            let s = (-raw_lines).round() as i32;
            if s == 0 {
                if raw_lines > 0.0 {
                    -1
                } else {
                    1
                }
            } else {
                s
            }
        } else {
            0
        };
        if steps != 0 {
            state.last_input_was_gamepad = false;
            state.menu_cursor.on_mouse_button_or_wheel();
            if state.ingame_menus.options_from_inventory
                || state.ingame_menus.save_load.is_some()
                || state.ingame_menus.inventory.is_open
            {
                ingame_menus::handle_mouse_wheel(state, steps);
            } else {
                let vw = state.surface_config.width.max(1) as f32;
                let vh = state.surface_config.height.max(1) as f32;
                let cue = state
                    .menu_ctrl
                    .handle_mouse_wheel(steps, state.last_cursor_pos, vw, vh);
                if cue != sh2_ui::menu::MenuSoundCue::None {
                    emit_menu_sound(state, cue, "MenuScroll");
                }
            }
        }
    } else if state.menu_ctrl.in_game_active {
        #[cfg(feature = "dev-tools")]
        {
            let scroll = match delta {
                MouseScrollDelta::LineDelta(_, y) => y * 150.0,
                MouseScrollDelta::PixelDelta(pos) => pos.y as f32 * 1.5,
            };
            if state.active_test_room == TestRoomKind::ModelAndTextureViewer {
                state.model_viewer.camera.zoom(-scroll);
            } else if state.active_test_room == TestRoomKind::GrappleAnimationRoom {
                state.grapple_viewer.camera.zoom(-scroll);
            }
        }
    }
}
