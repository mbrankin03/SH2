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
mod frame;
mod ingame_menus;
mod menu_events;
#[cfg(feature = "dev-tools")]
mod playtest_hud;
mod rooms;
#[cfg(feature = "dev-tools")]
mod stage_sweep;
mod state;

use winit::application::ApplicationHandler;
use winit::event::WindowEvent;
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::window::WindowId;

use crate::bootstrap::bootstrap_app_state;
use crate::cli::CliArgs;
use crate::frame::redraw_frame;
use crate::menu_events::{
    emit_menu_sound, handle_pause_menu_key_input, handle_title_menu_key_input,
};
use crate::state::AppState;
use sh2_ui::menu::{MenuNavAction, TestRoomKind};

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
                #[cfg(feature = "dev-tools")]
                if state.bug_reporter.is_open {
                    let pressed = element_state == winit::event::ElementState::Pressed;
                    bug_reporter_hud::handle_bug_reporter_mouse_click(state, button, pressed);
                    return;
                }
                let pressed = element_state == winit::event::ElementState::Pressed;
                if button == winit::event::MouseButton::Left {
                    state.mouse_left_pressed = pressed;
                } else if button == winit::event::MouseButton::Right {
                    state.mouse_right_pressed = pressed;
                }

                if pressed && !state.menu_ctrl.in_game_active {
                    // Left/right click cancels Title Screen attract-mode `open.bik` (`MoviePlayOPMovie` `0x00287910`)
                    if state.menu_ctrl.title_sm.attract_movie_requested
                        && state.fmv_session.is_some()
                        && matches!(
                            button,
                            winit::event::MouseButton::Left | winit::event::MouseButton::Right
                        )
                    {
                        crate::rooms::fmv_player::stop_active_fmv_session(state);
                        state.menu_ctrl.title_sm.attract_movie_requested = false;
                        state.menu_ctrl.title_sm.phase = sh2_ui::menu::TitlePhase::TitleLogo;
                        state.menu_ctrl.title_sm.start_fade_in();
                        return;
                    }

                    // Left click confirms/skips the loading screen when active
                    if state.menu_ctrl.title_sm.phase == sh2_ui::menu::TitlePhase::TransitionToGame
                        && button == winit::event::MouseButton::Left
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
                        if button == winit::event::MouseButton::Right {
                            ingame_menus::handle_mouse_right_click(state);
                        } else if let Some((mx, my)) = state.last_cursor_pos {
                            ingame_menus::handle_mouse_click(state, mx as f32, my as f32);
                        }
                        return;
                    }
                    let vw = state.surface_config.width.max(1) as f32;
                    let vh = state.surface_config.height.max(1) as f32;
                    let sound = match button {
                        winit::event::MouseButton::Right | winit::event::MouseButton::Back => {
                            state.menu_ctrl.handle_nav(MenuNavAction::Cancel)
                        }
                        winit::event::MouseButton::Left => {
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
                } else if pressed
                    && state.menu_ctrl.in_game_active
                    && state.menu_ctrl.pause_menu.is_open
                {
                    if button == winit::event::MouseButton::Right {
                        menu_events::handle_pause_menu_right_click(state);
                    } else if button == winit::event::MouseButton::Left {
                        if let Some((mx, my)) = state.last_cursor_pos {
                            menu_events::handle_pause_menu_mouse_click(state, mx as f32, my as f32);
                        }
                    }
                } else if pressed
                    && state.menu_ctrl.in_game_active
                    && state.ingame_menus.is_any_open()
                {
                    if button == winit::event::MouseButton::Right {
                        if state.ingame_menus.options_from_inventory {
                            ingame_menus::handle_key_input(
                                state,
                                winit::keyboard::KeyCode::Escape,
                                true,
                            );
                        } else if state.ingame_menus.save_load.is_some()
                            || state.ingame_menus.inventory.is_open
                        {
                            ingame_menus::handle_mouse_right_click(state);
                        }
                    } else if button == winit::event::MouseButton::Left {
                        if let Some((mx, my)) = state.last_cursor_pos {
                            ingame_menus::handle_mouse_click(state, mx as f32, my as f32);
                        }
                    }
                } else if state.menu_ctrl.in_game_active
                    && !state.menu_ctrl.pause_menu.is_open
                    && !state.ingame_menus.is_any_open()
                    && state.is_3d_gameplay_room()
                {
                    let combat_active = state.active_test_room == TestRoomKind::CombatArena
                        || state.campaign_orchestrator.is_some();
                    if button == winit::event::MouseButton::Right {
                        state.key_ready_held = pressed;
                    } else if button == winit::event::MouseButton::Left && combat_active {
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
            WindowEvent::CursorMoved { position, .. } => {
                #[cfg(feature = "dev-tools")]
                if state.bug_reporter.is_open {
                    state.last_cursor_pos = Some((position.x, position.y));
                    return;
                }
                let vw = state.surface_config.width.max(1) as f32;
                let vh = state.surface_config.height.max(1) as f32;
                if !state.menu_ctrl.in_game_active && state.ingame_menus.save_load.is_some() {
                    ingame_menus::handle_mouse_move(state, position.x as f32, position.y as f32);
                } else if !state.menu_ctrl.in_game_active || state.menu_ctrl.pause_menu.is_open {
                    let cue = state.menu_ctrl.handle_mouse_move(
                        position.x as f32,
                        position.y as f32,
                        vw,
                        vh,
                    );
                    if cue != sh2_ui::menu::MenuSoundCue::None {
                        emit_menu_sound(state, cue, "MenuHover");
                    }
                } else if state.menu_ctrl.in_game_active && state.ingame_menus.is_any_open() {
                    ingame_menus::handle_mouse_move(state, position.x as f32, position.y as f32);
                }
                #[cfg(feature = "dev-tools")]
                if let Some((last_x, last_y)) = state.last_cursor_pos {
                    let dx = (position.x - last_x) as f32;
                    let dy = (position.y - last_y) as f32;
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
            WindowEvent::MouseWheel { delta, .. } => {
                #[cfg(feature = "dev-tools")]
                if state.bug_reporter.is_open {
                    return;
                }
                let raw_lines = match delta {
                    winit::event::MouseScrollDelta::LineDelta(_, y) => y,
                    winit::event::MouseScrollDelta::PixelDelta(pos) => (pos.y as f32) / 36.0,
                };
                if !state.menu_ctrl.in_game_active
                    || (state.menu_ctrl.pause_menu.is_open
                        && state.menu_ctrl.pause_menu.sub_phase
                            == sh2_ui::pause::PauseSubPhase::InOptionsMenu)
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
                        if state.ingame_menus.options_from_inventory
                            || state.ingame_menus.save_load.is_some()
                            || state.ingame_menus.inventory.is_open
                        {
                            ingame_menus::handle_mouse_wheel(state, steps);
                        } else {
                            let vw = state.surface_config.width.max(1) as f32;
                            let vh = state.surface_config.height.max(1) as f32;
                            let cue = state.menu_ctrl.handle_mouse_wheel(
                                steps,
                                state.last_cursor_pos,
                                vw,
                                vh,
                            );
                            if cue != sh2_ui::menu::MenuSoundCue::None {
                                emit_menu_sound(state, cue, "MenuScroll");
                            }
                        }
                    }
                } else if state.menu_ctrl.in_game_active {
                    #[cfg(feature = "dev-tools")]
                    {
                        let scroll = match delta {
                            winit::event::MouseScrollDelta::LineDelta(_, y) => y * 150.0,
                            winit::event::MouseScrollDelta::PixelDelta(pos) => pos.y as f32 * 1.5,
                        };
                        if state.active_test_room == TestRoomKind::ModelAndTextureViewer {
                            state.model_viewer.camera.zoom(-scroll);
                        } else if state.active_test_room == TestRoomKind::GrappleAnimationRoom {
                            state.grapple_viewer.camera.zoom(-scroll);
                        }
                    }
                }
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
                    state.blit_bind_group = state.blitter.create_bind_group(
                        &state.render_ctx.device,
                        &state.render_ctx.ldr_output_view,
                    );
                }
            }
            WindowEvent::RedrawRequested => {
                redraw_frame(state);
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
            if state.window_focused
                && state.menu_ctrl.in_game_active
                && !state.menu_ctrl.pause_menu.is_open
                && !state.ingame_menus.is_any_open()
                && !reporter_open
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
    #[cfg(feature = "dev-tools")]
    {
        bug_reporter_hud::init_tracing_with_ring_buffer();
        bug_reporter_hud::install_crash_panic_hook();
    }
    #[cfg(not(feature = "dev-tools"))]
    tracing_subscriber::fmt::init();
    tracing::info!(
        "Starting Silent Hill 2 Open Port Interactive Playable Test with Skeletal Mesh Runtime..."
    );

    let cli_args = CliArgs::parse_from_env();
    if cli_args.verify_fmv_pack {
        let resolver = sh2_assets::AssetPathResolver::resolve();
        let Some(dir) = resolver.resolve_4k_vsr_fmv_dir() else {
            eprintln!("4K VSR FMV pack directory not found. Set SH2_VSR_DIR or place files in mods/4k_vsr_fmvs/ or sh2e/movie_4k/.");
            std::process::exit(1);
        };
        match sh2_assets::verify_fmv_pack(&dir) {
            Ok(report) => {
                println!(
                    "SH2 4K VSR FMV Pack v{} ({}): {}/{} verified",
                    report.version,
                    dir.display(),
                    report.verified,
                    report.total
                );
                for (name, status) in &report.results {
                    println!("  {name:<28} {status:?}");
                }
                std::process::exit(if report.all_verified() { 0 } else { 1 });
            }
            Err(err) => {
                eprintln!("Failed to verify FMV pack at {}: {err}", dir.display());
                std::process::exit(1);
            }
        }
    }

    #[cfg(feature = "dev-tools")]
    if cli_args.generate_save_pack {
        let cfg_path = std::path::Path::new("config.json");
        let cfg = sh2_core::config::AppConfig::load_from_file(cfg_path);
        let save_dir = sh2_app::save_paths::resolve_save_dir(cfg_path, &cfg);
        match sh2_debug::generate_checkpoint_save_pack(&save_dir) {
            Ok(count) => {
                println!(
                    "Generated {count} Silent Hill 2 playtest checkpoint saves in {}",
                    save_dir.display()
                );
                std::process::exit(0);
            }
            Err(err) => {
                eprintln!("Failed to generate checkpoint save pack: {err}");
                std::process::exit(1);
            }
        }
    }

    #[cfg(feature = "dev-tools")]
    if let Some(ref out_dir) = cli_args.smoke_sweep_out_dir {
        match stage_sweep::run_all_58_stages_smoke_sweep(std::path::Path::new(out_dir)) {
            Ok(summary) => {
                println!("{summary}");
                std::process::exit(if summary.failed_count == 0 { 0 } else { 1 });
            }
            Err(err) => {
                eprintln!("58-stage smoke sweep failed: {err}");
                std::process::exit(1);
            }
        }
    }

    let event_loop = EventLoop::new().expect("Failed to create winit event loop");
    event_loop.set_control_flow(ControlFlow::Poll);

    let mut app = SilentHillApp {
        state: None,
        cli_args,
    };
    event_loop.run_app(&mut app).expect("Event loop error");
}
