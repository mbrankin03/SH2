//! Unified `winit::ApplicationHandler` runtime shell for Desktop and Android (`SH2-7`).

use winit::application::ApplicationHandler;
use winit::event::WindowEvent;
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::window::WindowId;

use crate::bootstrap::bootstrap_app_state;
use crate::cli::CliArgs;
use crate::frame::redraw_frame;
use crate::lifecycle::{LifecycleAction, SurfaceLifecycleController, SuspendAudioTracker};
use crate::menu_events::{handle_pause_menu_key_input, handle_title_menu_key_input};
use crate::state::AppState;

/// Cross-platform `winit` application handler driving both Desktop and Android NativeActivity.
#[derive(Default)]
pub struct SilentHillApp {
    state: Option<AppState>,
    cli_args: CliArgs,
    lifecycle: SurfaceLifecycleController,
    /// Pre-suspend audio & FMV pause-state tracker restored cleanly on `Resumed` (`SH2-509`).
    suspended_audio: SuspendAudioTracker,
}

impl SilentHillApp {
    /// Creates a new [`SilentHillApp`] configured with parsed [`CliArgs`].
    #[must_use]
    pub fn new(cli_args: CliArgs) -> Self {
        Self {
            state: None,
            cli_args,
            lifecycle: SurfaceLifecycleController::new(),
            suspended_audio: SuspendAudioTracker::new(),
        }
    }

    fn suspend_window_surface(&mut self) {
        if let Some(ref mut state) = self.state {
            crate::lifecycle_surface::suspend_window_surface(state, &mut self.suspended_audio);
        }
    }

    fn recreate_window_surface(&mut self, event_loop: &ActiveEventLoop) {
        if let Some(ref mut state) = self.state {
            crate::lifecycle_surface::recreate_window_surface(
                state,
                &mut self.suspended_audio,
                event_loop,
            );
        }
    }
}

impl ApplicationHandler for SilentHillApp {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        match self.lifecycle.on_resumed() {
            LifecycleAction::BootstrapApp => {
                self.state = Some(bootstrap_app_state(event_loop, &self.cli_args));
            }
            LifecycleAction::RecreateSurface => {
                self.recreate_window_surface(event_loop);
            }
            LifecycleAction::DropSurface | LifecycleAction::NoOp => {}
        }
    }

    fn suspended(&mut self, _event_loop: &ActiveEventLoop) {
        if self.lifecycle.on_suspended() == LifecycleAction::DropSurface {
            self.suspend_window_surface();
        }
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
                if crate::bug_reporter_hud::handle_bug_reporter_key_event(state, &key_event) {
                    return;
                }
                #[cfg(feature = "dev-tools")]
                if crate::dev_console_hud::handle_dev_console_key_event(state, &key_event) {
                    return;
                }
                if let winit::keyboard::PhysicalKey::Code(key_code) = key_event.physical_key {
                    let pressed = key_event.state == winit::event::ElementState::Pressed;

                    #[cfg(feature = "dev-tools")]
                    if crate::bug_reporter_hud::handle_bug_reporter_global_hotkey(
                        state,
                        key_code,
                        pressed,
                        key_event.repeat,
                    ) {
                        return;
                    }

                    #[cfg(feature = "dev-tools")]
                    if crate::dev_console_hud::handle_global_dev_hotkeys(
                        state,
                        key_code,
                        pressed,
                        key_event.repeat,
                    ) {
                        return;
                    }

                    #[cfg(feature = "dev-tools")]
                    if crate::retail_mirror_hud::handle_retail_mirror_key(
                        state,
                        key_code,
                        pressed,
                        key_event.repeat,
                    ) {
                        return;
                    }

                    #[cfg(feature = "dev-tools")]
                    if crate::photo_mode_hud::handle_photo_mode_key(
                        state,
                        key_code,
                        pressed,
                        key_event.repeat,
                    ) {
                        return;
                    }

                    if !state.menu_ctrl.in_game_active {
                        if pressed {
                            state.last_input_was_gamepad = false;
                            state.hide_software_cursor();
                        }
                        if state.ingame_menus.save_load.is_some() {
                            crate::ingame_menus::handle_key_input_with_repeat(
                                state,
                                key_code,
                                pressed,
                                key_event.repeat,
                            );
                            return;
                        }
                        handle_title_menu_key_input(state, key_code, pressed);
                        if state.menu_ctrl.title_sm.exit_requested {
                            tracing::info!("Main Menu: Exit confirmed, closing application.");
                            state.render_ctx.flush_pipeline_cache_sync();
                            event_loop.exit();
                        }
                        return;
                    }

                    if state.menu_ctrl.in_game_active && state.menu_ctrl.pause_menu.is_open {
                        if pressed {
                            state.last_input_was_gamepad = false;
                            state.hide_software_cursor();
                        }
                        handle_pause_menu_key_input(state, key_code, pressed);
                        return;
                    }

                    if state.menu_ctrl.in_game_active && state.ingame_menus.is_any_open() {
                        if pressed {
                            state.last_input_was_gamepad = false;
                            state.hide_software_cursor();
                        }
                        crate::ingame_menus::handle_key_input_with_repeat(
                            state,
                            key_code,
                            pressed,
                            key_event.repeat,
                        );
                        return;
                    }

                    if pressed {
                        state.last_input_was_gamepad = false;
                        state.hide_software_cursor();
                    }

                    #[cfg(feature = "dev-tools")]
                    if crate::repro_hud::handle_repro_key_event(
                        state,
                        key_code,
                        pressed,
                        key_event.repeat,
                    ) || crate::qa_tour_hud::handle_qa_tour_key(
                        state,
                        key_code,
                        pressed,
                        key_event.repeat,
                    ) {
                        return;
                    }

                    if pressed
                        && !key_event.repeat
                        && state.menu_ctrl.in_game_active
                        && state.is_3d_gameplay_room()
                    {
                        // `SLUS_202.28` `EventMain` (`0x001a7810`, `Event/event.c:258-302`):
                        // suppress Inventory and Map hotkeys while player is dying/dead, in
                        // Game Over / Save fade, in FMV/DramaDemo, or during DoorTransition /
                        // RoomLoading (`SH2-226`, `SH2-340`).
                        let hotkeys_suppressed = matches!(
                            state.combat_arena.player.mode,
                            sh2_core::combat::CombatMode::Dying
                                | sh2_core::combat::CombatMode::Dead
                        ) || state
                            .drama_demo_session
                            .as_ref()
                            .is_some_and(|s| s.player.locks_gameplay_input())
                            || crate::gamepad_routing::suppresses_gameplay_hotkeys_for_phase(
                                state.campaign_orchestrator.as_ref().map(|o| &o.phase),
                            );
                        match key_code {
                            winit::keyboard::KeyCode::Tab | winit::keyboard::KeyCode::KeyI
                                if !hotkeys_suppressed =>
                            {
                                crate::ingame_menus::open_inventory(state);
                                return;
                            }
                            winit::keyboard::KeyCode::KeyM if !hotkeys_suppressed => {
                                crate::ingame_menus::open_map_direct(state, false);
                                return;
                            }
                            #[cfg(feature = "dev-tools")]
                            winit::keyboard::KeyCode::F3 => {
                                crate::playtest_hud::toggle_playtest_overlay(state);
                                return;
                            }
                            winit::keyboard::KeyCode::F5
                                if state.active_test_room
                                    != sh2_ui::menu::TestRoomKind::HorrorTriggersRoom =>
                            {
                                crate::ending_tracker_hud::cycle_ending_tracker_mode(state);
                                return;
                            }
                            _ => {}
                        }
                    }

                    crate::rooms::dispatch_key_input(state, key_code, pressed, key_event.repeat);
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
                crate::window_input::handle_mouse_input(state, event_loop, element_state, button);
            }
            WindowEvent::CursorMoved { position, .. } => {
                crate::window_input::handle_cursor_moved(state, position);
            }
            WindowEvent::MouseWheel { delta, .. } => {
                crate::window_input::handle_mouse_wheel(state, delta);
            }
            WindowEvent::CloseRequested => {
                tracing::info!("Close requested, shutting down...");
                state.render_ctx.flush_pipeline_cache_sync();
                event_loop.exit();
            }
            WindowEvent::Focused(focused) => {
                state.window_focused = focused;
                state
                    .wake_lock
                    .set_active(focused && state.surface.is_some());
                if !focused {
                    state.hide_software_cursor_reset_anchor();
                    state.clear_held_gameplay_keys();
                    #[cfg(feature = "dev-tools")]
                    {
                        state.bug_reporter_hud.modifiers = winit::keyboard::ModifiersState::empty();
                    }
                } else {
                    crate::frame::sync_frame_pacer_vsync(state);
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
                    if let Some(ref surface) = state.surface {
                        surface.configure(&state.render_ctx.device, &state.surface_config);
                        state.last_hdr_swapchain_request = None;
                    }
                    state.render_ctx.resize(new_size.width, new_size.height);
                    state.resize_ui_overlays(new_size.width, new_size.height);
                    state.blit_bind_group = state
                        .render_ctx
                        .create_present_blit_bind_group(&state.blitter);
                    let aspect = new_size.width as f32 / new_size.height as f32;
                    let controls_cfg = state.menu_ctrl.committed_config().controls.clone();
                    state.sim_core.set_viewport_aspect(aspect, &controls_cfg);
                    crate::frame::sync_frame_pacer_vsync(state);
                }
            }
            WindowEvent::Moved(_) | WindowEvent::ScaleFactorChanged { .. } => {
                // Dragging the window across SDR/HDR monitors or changing display scale may
                // change surface capabilities or refresh rate; invalidate HDR & sync pacer (`SH2-311`, `SH2-410`).
                state.last_hdr_swapchain_request = None;
                crate::frame::sync_frame_pacer_vsync(state);
            }
            WindowEvent::RedrawRequested => {
                if !self.lifecycle.should_render() {
                    return;
                }
                redraw_frame(state);
                if state.menu_ctrl.title_sm.exit_requested {
                    tracing::info!("Main Menu: Exit confirmed, closing application.");
                    state.render_ctx.flush_pipeline_cache_sync();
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
        if !self.lifecycle.should_request_redraw() {
            event_loop.set_control_flow(ControlFlow::Wait);
            return;
        }
        if let Some(ref state) = self.state {
            let (flow, request_redraw) = crate::frame::resolve_event_loop_pacing(
                &state.frame_pacer,
                std::time::Instant::now(),
            );
            event_loop.set_control_flow(flow);
            if request_redraw {
                state.window.request_redraw();
            }
        }
    }
}

/// Runs the interactive Desktop event loop for Silent Hill 2 Open Port (`SH2-7`).
pub fn run_desktop() {
    crate::startup::init_tracing_and_panic_hook();

    let cli_args = CliArgs::parse_from_env();
    crate::startup::handle_cli_early_exit_commands(&cli_args);

    let event_loop = EventLoop::new().expect("Failed to create winit event loop");
    event_loop.set_control_flow(ControlFlow::Poll);

    let mut app = SilentHillApp::new(cli_args);
    event_loop.run_app(&mut app).expect("Event loop error");
}
