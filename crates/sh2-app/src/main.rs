//! Interactive Desktop Playable Test Build for Silent Hill 2 Open Port.
//! Runs the pure PS2 camera, 60 Hz simulation core, volumetric fog, character skeletal animation, and gamepad controls.

mod assets;
mod async_loader;
mod audio_dispatch;
mod bootstrap;
#[cfg(feature = "dev-tools")]
mod bug_reporter_hud;
mod cli;
#[cfg(feature = "dev-tools")]
mod dev_console_hud;
mod ending_tracker_hud;
mod frame;
mod gamepad_routing;
mod ingame_menus;
mod menu_events;
#[cfg(feature = "dev-tools")]
mod photo_mode_hud;
#[cfg(feature = "dev-tools")]
mod playtest_hud;
mod rooms;
#[cfg(feature = "dev-tools")]
mod stage_sweep;
mod startup;
mod state;
mod window_input;

use winit::application::ApplicationHandler;
use winit::event::WindowEvent;
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::window::WindowId;

use crate::bootstrap::bootstrap_app_state;
use crate::cli::CliArgs;
use crate::frame::redraw_frame;
use crate::menu_events::{handle_pause_menu_key_input, handle_title_menu_key_input};
use crate::state::AppState;

#[derive(Default)]
struct SilentHillApp {
    state: Option<AppState>,
    cli_args: CliArgs,
}

impl ApplicationHandler for SilentHillApp {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.state.is_some() {
            return;
        }
        self.state = Some(bootstrap_app_state(event_loop, &self.cli_args));
    }

    fn window_event(
        &mut self,
        event_loop: &ActiveEventLoop,
        _window_id: WindowId,
        event: WindowEvent,
    ) {
        let Some(ref mut state) = self.state else {
            return;
        };

        match event {
            WindowEvent::KeyboardInput {
                event: key_event, ..
            } => {
                #[cfg(feature = "dev-tools")]
                if bug_reporter_hud::handle_bug_reporter_key_event(state, &key_event) {
                    return;
                }
                #[cfg(feature = "dev-tools")]
                if dev_console_hud::handle_dev_console_key_event(state, &key_event) {
                    return;
                }
                if let winit::keyboard::PhysicalKey::Code(key_code) = key_event.physical_key {
                    let pressed = key_event.state == winit::event::ElementState::Pressed;

                    #[cfg(feature = "dev-tools")]
                    if bug_reporter_hud::handle_bug_reporter_global_hotkey(
                        state,
                        key_code,
                        pressed,
                        key_event.repeat,
                    ) {
                        return;
                    }

                    #[cfg(feature = "dev-tools")]
                    if dev_console_hud::handle_global_dev_hotkeys(
                        state,
                        key_code,
                        pressed,
                        key_event.repeat,
                    ) {
                        return;
                    }

                    #[cfg(feature = "dev-tools")]
                    if photo_mode_hud::handle_photo_mode_key(
                        state,
                        key_code,
                        pressed,
                        key_event.repeat,
                    ) {
                        return;
                    }

                    if !state.menu_ctrl.in_game_active {
                        if state.ingame_menus.save_load.is_some() {
                            ingame_menus::handle_key_input(state, key_code, pressed);
                            return;
                        }
                        handle_title_menu_key_input(state, key_code, pressed);
                        if state.menu_ctrl.title_sm.exit_requested {
                            tracing::info!("Main Menu: Exit confirmed, closing application.");
                            event_loop.exit();
                        }
                        return;
                    }

                    if state.menu_ctrl.in_game_active && state.menu_ctrl.pause_menu.is_open {
                        handle_pause_menu_key_input(state, key_code, pressed);
                        return;
                    }

                    if state.menu_ctrl.in_game_active && state.ingame_menus.is_any_open() {
                        ingame_menus::handle_key_input(state, key_code, pressed);
                        return;
                    }

                    if pressed
                        && !key_event.repeat
                        && state.menu_ctrl.in_game_active
                        && state.is_3d_gameplay_room()
                    {
                        // `SLUS_202.28` `EventMain` (`0x001a7810`, `Event/event.c:258-302`):
                        // suppress Inventory and Map hotkeys while player is dying/dead or in
                        // Game Over fade/screen so players cannot heal out of death (`SH2-226`).
                        let death_or_gameover_locked = matches!(
                            state.combat_arena.player.mode,
                            sh2_core::combat::CombatMode::Dying
                                | sh2_core::combat::CombatMode::Dead
                        ) || matches!(
                            state.campaign_orchestrator.as_ref().map(|o| &o.phase),
                            Some(
                                sh2_core::campaign::CampaignPhase::GameOverFadeOut
                                    | sh2_core::campaign::CampaignPhase::GameOver
                            )
                        );
                        match key_code {
                            winit::keyboard::KeyCode::Tab | winit::keyboard::KeyCode::KeyI
                                if !death_or_gameover_locked =>
                            {
                                ingame_menus::open_inventory(state);
                                return;
                            }
                            winit::keyboard::KeyCode::KeyM if !death_or_gameover_locked => {
                                ingame_menus::open_map_direct(state, false);
                                return;
                            }
                            #[cfg(feature = "dev-tools")]
                            winit::keyboard::KeyCode::F3 => {
                                playtest_hud::toggle_playtest_overlay(state);
                                return;
                            }
                            winit::keyboard::KeyCode::F5
                                if state.active_test_room
                                    != sh2_ui::menu::TestRoomKind::HorrorTriggersRoom =>
                            {
                                ending_tracker_hud::cycle_ending_tracker_mode(state);
                                return;
                            }
                            _ => {}
                        }
                    }

                    rooms::dispatch_key_input(state, key_code, pressed, key_event.repeat);
                }
            }
            WindowEvent::ModifiersChanged(modifiers) => {
                #[cfg(feature = "dev-tools")]
                {
                    state.bug_reporter_hud.modifiers = modifiers.state();
                }
                #[cfg(not(feature = "dev-tools"))]
                let _ = modifiers;
            }
            WindowEvent::MouseInput {
                state: element_state,
                button,
                ..
            } => {
                window_input::handle_mouse_input(state, event_loop, element_state, button);
            }
            WindowEvent::CursorMoved { position, .. } => {
                window_input::handle_cursor_moved(state, position);
            }
            WindowEvent::MouseWheel { delta, .. } => {
                window_input::handle_mouse_wheel(state, delta);
            }
            WindowEvent::CloseRequested => {
                tracing::info!("Close requested, shutting down...");
                event_loop.exit();
            }
            WindowEvent::Focused(focused) => {
                state.window_focused = focused;
                if !focused {
                    state.clear_held_gameplay_keys();
                    #[cfg(feature = "dev-tools")]
                    {
                        state.bug_reporter_hud.modifiers = winit::keyboard::ModifiersState::empty();
                    }
                }
                state.sync_cursor_grab_for_camera();
                let mute_in_bg = state
                    .menu_ctrl
                    .options_menu
                    .original_config
                    .audio
                    .mute_in_background;
                if mute_in_bg {
                    if let Some(ref mut audio) = state.audio_engine {
                        if !focused {
                            audio.set_master_volume(0.0);
                            tracing::info!("[Options] Focus lost; muted audio in background.");
                        } else {
                            let master_vol = state
                                .menu_ctrl
                                .options_menu
                                .original_config
                                .audio
                                .master_volume;
                            audio.set_master_volume(master_vol);
                            tracing::info!(
                                "[Options] Focus restored; restored audio volume to {:.0}%.",
                                master_vol * 100.0
                            );
                        }
                    }
                }
            }
            WindowEvent::Resized(new_size) => {
                if new_size.width > 0 && new_size.height > 0 {
                    state.surface_config.width = new_size.width;
                    state.surface_config.height = new_size.height;
                    state
                        .surface
                        .configure(&state.render_ctx.device, &state.surface_config);
                    state.render_ctx.resize(new_size.width, new_size.height);
                    state.resize_ui_overlays(new_size.width, new_size.height);
                    let blit_view = if state.render_ctx.is_hdr_output_enabled() {
                        &state.render_ctx.hdr_output_resources.output_view
                    } else {
                        &state.render_ctx.ldr_output_view
                    };
                    state.blit_bind_group = state
                        .blitter
                        .create_bind_group(&state.render_ctx.device, blit_view);
                    let aspect = new_size.width as f32 / new_size.height as f32;
                    let controls_cfg = state.menu_ctrl.committed_config().controls.clone();
                    state.sim_core.set_viewport_aspect(aspect, &controls_cfg);
                }
            }
            WindowEvent::RedrawRequested => {
                redraw_frame(state);
                if state.menu_ctrl.title_sm.exit_requested {
                    tracing::info!("Main Menu: Exit confirmed, closing application.");
                    event_loop.exit();
                }
            }
            _ => {}
        }
    }

    fn device_event(
        &mut self,
        _event_loop: &ActiveEventLoop,
        _device_id: winit::event::DeviceId,
        event: winit::event::DeviceEvent,
    ) {
        let Some(ref mut state) = self.state else {
            return;
        };
        if let winit::event::DeviceEvent::MouseMotion { delta: (dx, dy) } = event {
            #[cfg(feature = "dev-tools")]
            let reporter_open = state.bug_reporter.is_open;
            #[cfg(not(feature = "dev-tools"))]
            let reporter_open = false;
            // Suppress mouse-look accumulation while gameplay is locked by a cutscene,
            // item pickup / `.mes` dialogue prompt, or standalone message so deltas cannot
            // accumulate unboundedly and snap FPS/OTS on dismissal (`SH2-274`).
            let event_or_message_locked = state
                .campaign_orchestrator
                .as_ref()
                .is_some_and(|o| o.player_locked)
                || state.campaign_messages.has_standalone_active()
                || state
                    .drama_demo_session
                    .as_ref()
                    .is_some_and(|s| s.player.locks_gameplay_input());
            if state.window_focused
                && state.menu_ctrl.in_game_active
                && !state.menu_ctrl.pause_menu.is_open
                && !state.ingame_menus.is_any_open()
                && !reporter_open
                && !event_or_message_locked
                && state.is_3d_gameplay_room()
            {
                state
                    .sim_core
                    .accumulate_mouse_motion_dots(dx as f32, dy as f32);
            }
        }
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        if let Some(ref state) = self.state {
            if let Some(deadline) = state.frame_pacer.next_deadline() {
                event_loop.set_control_flow(ControlFlow::WaitUntil(deadline));
            } else {
                event_loop.set_control_flow(ControlFlow::Poll);
            }
            state.window.request_redraw();
        }
    }
}

fn main() {
    startup::init_tracing_and_panic_hook();

    let cli_args = CliArgs::parse_from_env();
    startup::handle_cli_early_exit_commands(&cli_args);

    let event_loop = EventLoop::new().expect("Failed to create winit event loop");
    event_loop.set_control_flow(ControlFlow::Poll);

    let mut app = SilentHillApp {
        state: None,
        cli_args,
    };
    event_loop.run_app(&mut app).expect("Event loop error");
}
