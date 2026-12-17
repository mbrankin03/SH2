//! Menu navigation, pause screen routing, and live options configuration application.

use winit::keyboard::KeyCode;

use crate::state::AppState;
use sh2_audio::{play_menu_sound, AudioEngine, MenuAudioBank, SoundCueKind};
use sh2_core::config::AppConfig;
use sh2_ui::menu::{MenuNavAction, MenuSoundCue, TitlePhase};
use sh2_ui::pause::PauseAction;

/// Emits a menu navigation sound effect through the active `AudioEngine`.
pub(crate) fn emit_menu_sound(state: &mut AppState, sound: MenuSoundCue, log_prefix: &str) {
    if sound == MenuSoundCue::None {
        return;
    }
    tracing::info!("{} sound emitted: {:?}", log_prefix, sound);
    if let Some(ref mut engine) = state.audio_engine {
        let cue_kind = match sound {
            MenuSoundCue::CursorMove => Some(SoundCueKind::CursorMove),
            MenuSoundCue::Confirm => Some(SoundCueKind::Confirm),
            MenuSoundCue::Cancel => Some(SoundCueKind::Cancel),
            MenuSoundCue::GameStartTransition => Some(SoundCueKind::GameStartTransition),
            MenuSoundCue::None => None,
        };
        if let Some(kind) = cue_kind {
            let _ = play_menu_sound(engine, state.audio_bank.as_ref(), kind);
        }
    }
}

/// Applies live audio-only preview (volumes & speaker mode) without touching swapchain,
/// window mode, textures, or disk config (`SH2-253`).
pub(crate) fn apply_pending_audio_preview(state: &mut AppState) {
    let Some(audio_cfg) = state.menu_ctrl.audio_preview_pending.take() else {
        return;
    };
    if let Some(ref mut audio) = state.audio_engine {
        audio.set_master_volume(audio_cfg.master_volume);
        audio.set_bgm_volume(audio_cfg.bgm_volume);
        audio.set_sfx_volume(audio_cfg.sfx_volume);
        audio.set_voice_volume(audio_cfg.dialogue_volume);
        audio.set_spatial_audio_mode(audio_cfg.spatial_audio_mode);
        audio.set_speaker_config(audio_cfg.speaker_config);
        audio.set_acoustic_occlusion_enabled(audio_cfg.enable_acoustic_occlusion);
        audio.set_dynamic_room_acoustics_enabled(audio_cfg.enable_dynamic_room_acoustics);
    }
}

/// Applies audio volume levels and audio pack source hot-swapping from a committed `AppConfig`.
pub(crate) fn sync_audio_config(state: &mut AppState, cfg: &AppConfig) {
    if let Some(ref mut audio) = state.audio_engine {
        audio.set_master_volume(cfg.audio.master_volume);
        audio.set_bgm_volume(cfg.audio.bgm_volume);
        audio.set_sfx_volume(cfg.audio.sfx_volume);
        audio.set_voice_volume(cfg.audio.dialogue_volume);
        audio.set_spatial_audio_mode(cfg.audio.spatial_audio_mode);
        audio.set_speaker_config(cfg.audio.speaker_config);
        audio.set_acoustic_occlusion_enabled(cfg.audio.enable_acoustic_occlusion);
        audio.set_dynamic_room_acoustics_enabled(cfg.audio.enable_dynamic_room_acoustics);
    }
    let resolver = sh2_assets::AssetPathResolver::resolve();
    let resolved_fmv_source = crate::rooms::fmv_player::FmvPlaybackSource::from_config(
        cfg.video.fmv_source,
        resolver.has_4k_vsr_fmv_pack(),
    );
    state.fmv_playback.enable_restored_cut_audio = cfg.audio.enable_restored_cut_audio;
    state.fmv_playback.subtitles_enabled = cfg.game.subtitles;
    state.fmv_playback.video_source = resolved_fmv_source;
    #[cfg(feature = "dev-tools")]
    {
        state.fmv_viewer.enable_restored_cut_audio = cfg.audio.enable_restored_cut_audio;
        state.fmv_viewer.subtitles_enabled = cfg.game.subtitles;
        state.fmv_viewer.video_source = resolved_fmv_source.to_debug_source();
        state.fmv_viewer.prefer_hd_source = !matches!(
            resolved_fmv_source,
            crate::rooms::fmv_player::FmvPlaybackSource::VanillaPc
        );
    }
    state.bgm_manager.event_flags.enable_restored_cut_audio = cfg.audio.enable_restored_cut_audio;
    let resolved_pack = state
        .menu_ctrl
        .audio_pack_status
        .resolve_source(cfg.audio.audio_pack_source);
    if state.bgm_manager.audio_pack_source != resolved_pack {
        let _ = state
            .bgm_manager
            .set_audio_pack_source(resolved_pack, state.audio_engine.as_mut());
        let resolver = sh2_assets::AssetPathResolver::resolve();
        state.audio_bank = Some(MenuAudioBank::load_from_dirs_for_source(
            &resolver.data_dir,
            resolver.sh2e_dir.as_deref(),
            resolved_pack,
        ));
    }
}

/// Handles keyboard input when the Title Screen / Main Menu is active (`!state.menu_ctrl.in_game_active`).
pub(crate) fn handle_title_menu_key_input(state: &mut AppState, key_code: KeyCode, pressed: bool) {
    let options_open = state.menu_ctrl.title_sm.phase == TitlePhase::OptionsMenu
        && state.menu_ctrl.options_menu.sub_screen == sh2_ui::OptionsSubScreen::None;
    if let Some(cue) = state.menu_ctrl.handle_options_extra_chord_key(
        key_code == KeyCode::KeyQ,
        key_code == KeyCode::KeyE,
        pressed,
        options_open,
    ) {
        emit_menu_sound(state, cue, "ExtraOptions");
        return;
    }

    if !pressed {
        return;
    }

    // Any key press cancels Title Screen attract-mode `open.bik` (`MoviePlayOPMovie` `0x00287910`)
    if state.menu_ctrl.title_sm.attract_movie_requested && state.fmv_session.is_some() {
        crate::rooms::fmv_player::stop_active_fmv_session(state);
        state.menu_ctrl.title_sm.attract_movie_requested = false;
        state.menu_ctrl.title_sm.phase = TitlePhase::TitleLogo;
        state.menu_ctrl.title_sm.start_fade_in();
        return;
    }

    // Confirm / Cancel smoothly fades out the currently playing FMV in Main Menu `CREDITS` (`SH2-256`)
    if state.menu_ctrl.title_sm.phase == TitlePhase::Credits
        && matches!(
            key_code,
            KeyCode::Escape | KeyCode::Enter | KeyCode::NumpadEnter | KeyCode::Space
        )
        && matches!(
            state.menu_ctrl.title_sm.credits_sub_view,
            sh2_ui::menu::CreditsSubView::PlayingMovie { .. }
        )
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

    // Intercept Confirm button if loading screen is active
    if state.menu_ctrl.title_sm.phase == TitlePhase::TransitionToGame
        && matches!(
            key_code,
            KeyCode::Enter | KeyCode::NumpadEnter | KeyCode::Space
        )
    {
        if let Some(ref mut ls) = state.loading_screen {
            if ls.handle_confirm() {
                tracing::info!("Loading Screen: Player pressed continue.");
                if let Some(ref mut engine) = state.audio_engine {
                    let _ =
                        play_menu_sound(engine, state.audio_bank.as_ref(), SoundCueKind::Confirm);
                }
            }
            return;
        }
    }

    let sound = match key_code {
        KeyCode::KeyW | KeyCode::ArrowUp => state.menu_ctrl.handle_nav(MenuNavAction::Up),
        KeyCode::KeyS | KeyCode::ArrowDown => state.menu_ctrl.handle_nav(MenuNavAction::Down),
        KeyCode::KeyA | KeyCode::ArrowLeft => state.menu_ctrl.handle_nav(MenuNavAction::Left),
        KeyCode::KeyD | KeyCode::ArrowRight => state.menu_ctrl.handle_nav(MenuNavAction::Right),
        KeyCode::Enter | KeyCode::NumpadEnter | KeyCode::Space => {
            state.menu_ctrl.handle_nav(MenuNavAction::Confirm)
        }
        KeyCode::Escape | KeyCode::Backspace => state.menu_ctrl.handle_nav(MenuNavAction::Cancel),
        KeyCode::KeyQ => state.menu_ctrl.switch_options_tab(false),
        KeyCode::KeyE => state.menu_ctrl.switch_options_tab(true),
        KeyCode::PageUp | KeyCode::BracketLeft
            if state.menu_ctrl.title_sm.phase == TitlePhase::OptionsMenu
                && state.menu_ctrl.options_menu.active_tab == sh2_ui::OptionsTab::Mods =>
        {
            if state.menu_ctrl.options_menu.move_selected_mod(-1)
                == sh2_ui::OptionsSoundCue::ValueChange
            {
                MenuSoundCue::CursorMove
            } else {
                MenuSoundCue::None
            }
        }
        KeyCode::PageDown | KeyCode::BracketRight
            if state.menu_ctrl.title_sm.phase == TitlePhase::OptionsMenu
                && state.menu_ctrl.options_menu.active_tab == sh2_ui::OptionsTab::Mods =>
        {
            if state.menu_ctrl.options_menu.move_selected_mod(1)
                == sh2_ui::OptionsSoundCue::ValueChange
            {
                MenuSoundCue::CursorMove
            } else {
                MenuSoundCue::None
            }
        }
        _ => match state.menu_ctrl.title_sm.phase {
            TitlePhase::SplashIntro | TitlePhase::TitleLogo => {
                state.menu_ctrl.handle_nav(MenuNavAction::Confirm)
            }
            _ => MenuSoundCue::None,
        },
    };

    apply_pending_audio_preview(state);
    if let Some(cfg) = state.menu_ctrl.config_applied_pending.clone() {
        sync_audio_config(state, &cfg);
    }
    emit_menu_sound(state, sound, "Menu");
}

/// Handles keyboard input when the in-game Pause Menu is open (`state.menu_ctrl.pause_menu.is_open`).
pub(crate) fn handle_pause_menu_key_input(state: &mut AppState, key_code: KeyCode, pressed: bool) {
    let options_open = state.menu_ctrl.pause_menu.sub_phase == sh2_ui::PauseSubPhase::InOptionsMenu
        && state.menu_ctrl.options_menu.sub_screen == sh2_ui::OptionsSubScreen::None;
    if let Some(cue) = state.menu_ctrl.handle_options_extra_chord_key(
        key_code == KeyCode::KeyQ,
        key_code == KeyCode::KeyE,
        pressed,
        options_open,
    ) {
        emit_menu_sound(state, cue, "ExtraOptions");
        return;
    }

    if !pressed {
        return;
    }

    let (sound, action) = match key_code {
        KeyCode::KeyW | KeyCode::ArrowUp => state.menu_ctrl.handle_pause_nav(MenuNavAction::Up),
        KeyCode::KeyS | KeyCode::ArrowDown => state.menu_ctrl.handle_pause_nav(MenuNavAction::Down),
        KeyCode::KeyA | KeyCode::ArrowLeft => state.menu_ctrl.handle_pause_nav(MenuNavAction::Left),
        KeyCode::KeyD | KeyCode::ArrowRight => {
            state.menu_ctrl.handle_pause_nav(MenuNavAction::Right)
        }
        KeyCode::Enter | KeyCode::NumpadEnter | KeyCode::Space => {
            state.menu_ctrl.handle_pause_nav(MenuNavAction::Confirm)
        }
        KeyCode::Escape | KeyCode::Backspace => {
            state.menu_ctrl.handle_pause_nav(MenuNavAction::Cancel)
        }
        KeyCode::PageUp | KeyCode::BracketLeft
            if state.menu_ctrl.pause_menu.sub_phase == sh2_ui::PauseSubPhase::InOptionsMenu
                && state.menu_ctrl.options_menu.active_tab == sh2_ui::OptionsTab::Mods =>
        {
            let cue = if state.menu_ctrl.options_menu.move_selected_mod(-1)
                == sh2_ui::OptionsSoundCue::ValueChange
            {
                MenuSoundCue::CursorMove
            } else {
                MenuSoundCue::None
            };
            (cue, PauseAction::None)
        }
        KeyCode::PageDown | KeyCode::BracketRight
            if state.menu_ctrl.pause_menu.sub_phase == sh2_ui::PauseSubPhase::InOptionsMenu
                && state.menu_ctrl.options_menu.active_tab == sh2_ui::OptionsTab::Mods =>
        {
            let cue = if state.menu_ctrl.options_menu.move_selected_mod(1)
                == sh2_ui::OptionsSoundCue::ValueChange
            {
                MenuSoundCue::CursorMove
            } else {
                MenuSoundCue::None
            };
            (cue, PauseAction::None)
        }
        _ => (MenuSoundCue::None, PauseAction::None),
    };

    apply_pause_action(state, sound, action);
}

/// Handles left mouse click when the in-game Pause Menu (including Pause -> Options) is open.
pub(crate) fn handle_pause_menu_mouse_click(state: &mut AppState, mouse_x: f32, mouse_y: f32) {
    let vw = state.surface_config.width.max(1) as f32;
    let vh = state.surface_config.height.max(1) as f32;
    let (sound, action) = state
        .menu_ctrl
        .handle_pause_mouse_click(mouse_x, mouse_y, vw, vh);
    apply_pause_action(state, sound, action);
}

/// Handles right mouse click (Cancel / Back) when the in-game Pause Menu is open.
pub(crate) fn handle_pause_menu_right_click(state: &mut AppState) {
    let (sound, action) = state.menu_ctrl.handle_pause_nav(MenuNavAction::Cancel);
    apply_pause_action(state, sound, action);
}

fn apply_pause_action(state: &mut AppState, sound: MenuSoundCue, action: PauseAction) {
    apply_pending_audio_preview(state);
    if let Some(cfg) = state.menu_ctrl.config_applied_pending.clone() {
        sync_audio_config(state, &cfg);
    }
    emit_menu_sound(state, sound, "Pause menu");

    match action {
        PauseAction::Resume => {
            tracing::info!("Pause Menu: Resumed active gameplay.");
        }
        PauseAction::Save => {
            state.menu_ctrl.pause_menu.close();
            crate::ingame_menus::open_save_load(state, sh2_ui::SaveLoadMode::Save);
            state.menu_ctrl.revision = state.menu_ctrl.revision.wrapping_add(1);
            tracing::info!("Pause Menu: Opened multi-slot SaveLoadScreen (Save mode).");
        }
        PauseAction::Load => {
            state.menu_ctrl.pause_menu.close();
            crate::ingame_menus::open_save_load(state, sh2_ui::SaveLoadMode::Load);
            state.menu_ctrl.revision = state.menu_ctrl.revision.wrapping_add(1);
            tracing::info!("Pause Menu: Opened multi-slot SaveLoadScreen (Load mode).");
        }
        PauseAction::QuitToTitle => {
            state.exit_room_to_menu(TitlePhase::MainMenu);
            tracing::info!("Pause Menu: Exited to Main Menu.");
        }
        PauseAction::None | PauseAction::OpenOptions => {}
    }
}

/// Applies any pending committed options configuration (audio device migration, display resolution/VSync, and control scheme).
pub(crate) fn apply_pending_engine_config(state: &mut AppState) {
    apply_pending_audio_preview(state);
    let Some(cfg) = state.menu_ctrl.config_applied_pending.take() else {
        return;
    };

    tracing::info!(
        "[Options] Applying engine configuration: Resolution: {:?}, DisplayMode: {:?}, VSync: {}, FrameRateCap: {:?}, AudioDevice: {:?}, MasterVol: {:.0}%, BGMVol: {:.0}%",
        cfg.video.resolution,
        cfg.video.display_mode,
        cfg.video.vsync,
        cfg.video.framerate_cap,
        cfg.audio.selected_output_device.as_deref().unwrap_or("Default"),
        cfg.audio.master_volume * 100.0,
        cfg.audio.bgm_volume * 100.0,
    );
    state.frame_pacer.set_cap(cfg.video.framerate_cap);

    // 1. Audio Engine volume updates, audio pack source hot-swap, and device re-binding
    sync_audio_config(state, &cfg);
    // Invalidate cached localized `.mes` tables so language changes take effect live (`SH2-262`, `SH2-263`).
    state.ingame_menus.invalidate_localized_messages();
    state.campaign_messages.invalidate_language_caches();
    state.menu_ctrl.refresh_option_messages(&cfg);
    state.menu_ctrl.refresh_save_dir(&cfg);
    #[cfg(feature = "dev-tools")]
    {
        state.loading_screen_test =
            crate::rooms::loading_screen_room::LoadingScreenTestState::from_config(&cfg);
    }
    state.menu_ctrl.title_sm.action_difficulty = cfg.game.action_difficulty;
    state.menu_ctrl.title_sm.riddle_difficulty = cfg.game.riddle_difficulty;
    if !state.menu_ctrl.in_game_active {
        state.sim_core.scenario.action_difficulty = cfg.game.action_difficulty;
        state.sim_core.scenario.riddle_difficulty = cfg.game.riddle_difficulty;
    }

    if cfg.audio.selected_output_device != state.active_audio_device {
        if let Some(ref mut audio) = state.audio_engine {
            audio.migrate_stream_to_device(cfg.audio.selected_output_device.as_deref());
            tracing::info!(
                "[Options] Live migrated audio output stream to {:?}",
                cfg.audio
                    .selected_output_device
                    .as_deref()
                    .unwrap_or("Default (System)")
            );
        } else {
            match AudioEngine::new_with_device(cfg.audio.selected_output_device.as_deref()) {
                Ok(mut new_engine) => {
                    new_engine.set_master_volume(cfg.audio.master_volume);
                    new_engine.set_bgm_volume(cfg.audio.bgm_volume);
                    new_engine.set_sfx_volume(cfg.audio.sfx_volume);
                    new_engine.set_voice_volume(cfg.audio.dialogue_volume);
                    new_engine.set_spatial_audio_mode(cfg.audio.spatial_audio_mode);
                    new_engine.set_speaker_config(cfg.audio.speaker_config);
                    new_engine.set_acoustic_occlusion_enabled(cfg.audio.enable_acoustic_occlusion);
                    new_engine.set_dynamic_room_acoustics_enabled(
                        cfg.audio.enable_dynamic_room_acoustics,
                    );
                    state.audio_engine = Some(new_engine);
                }
                Err(e) => {
                    tracing::warn!("[Options] Failed to initialize audio device: {:?}", e);
                }
            }
        }
        state.active_audio_device = cfg.audio.selected_output_device.clone();
    }

    // 2. Video & Display Mode re-configuration
    let new_present_mode = present_mode_for_vsync(cfg.video.vsync);

    let (target_w, target_h) = match cfg.video.resolution {
        sh2_core::config::InternalResolution::Res720p => (1280, 720),
        sh2_core::config::InternalResolution::Res1080p => (1920, 1080),
        sh2_core::config::InternalResolution::Res1440p => (2560, 1440),
        sh2_core::config::InternalResolution::Res4k => (3840, 2160),
        sh2_core::config::InternalResolution::Native => {
            let s = state.window.inner_size();
            (s.width.max(640), s.height.max(480))
        }
    };

    // Only call window fullscreen / resize APIs when the mode, target monitor, or window size
    // actually changed, avoiding unnecessary compositor modeset/swapchain hiccups when only
    // toggling texture packs (`SH2-219`, `SH2-370`).
    state.menu_ctrl.options_menu.set_display_monitors(
        crate::bootstrap::gpu_init::enumerate_display_monitors_from_iter(
            state.window.available_monitors(),
        ),
    );
    let target_monitor = crate::bootstrap::gpu_init::resolve_target_monitor(
        state.window.available_monitors(),
        cfg.video.display_monitor.as_deref(),
    );
    let cur_monitor_name = state.window.current_monitor().and_then(|m| m.name());
    let target_monitor_name = target_monitor.as_ref().and_then(|m| m.name());
    let monitor_changed = target_monitor_name.is_some() && cur_monitor_name != target_monitor_name;

    let cur_fullscreen = state.window.fullscreen();
    let cur_size = state.window.inner_size();
    match cfg.video.display_mode {
        sh2_core::config::WindowDisplayMode::BorderlessFullscreen => {
            if monitor_changed
                || !matches!(
                    cur_fullscreen,
                    Some(winit::window::Fullscreen::Borderless(_))
                )
            {
                state
                    .window
                    .set_fullscreen(Some(winit::window::Fullscreen::Borderless(target_monitor)));
            }
        }
        sh2_core::config::WindowDisplayMode::ExclusiveFullscreen => {
            let already_matching = !monitor_changed
                && matches!(
                    cur_fullscreen,
                    Some(winit::window::Fullscreen::Exclusive(ref vm))
                        if vm.size().width == target_w && vm.size().height == target_h
                );
            if !already_matching {
                let monitor = target_monitor
                    .clone()
                    .or_else(|| state.window.current_monitor());
                let is_wayland =
                    cfg!(target_os = "linux") && std::env::var_os("WAYLAND_DISPLAY").is_some();
                let video_mode = if is_wayland {
                    // `winit` ignores `Fullscreen::Exclusive` on Wayland; fall back to
                    // `Fullscreen::Borderless(target_monitor)` so monitor selection works.
                    None
                } else {
                    monitor.and_then(|m| {
                        m.video_modes()
                            .find(|vm| vm.size().width == target_w && vm.size().height == target_h)
                    })
                };
                if let Some(vm) = video_mode {
                    state
                        .window
                        .set_fullscreen(Some(winit::window::Fullscreen::Exclusive(vm)));
                } else if monitor_changed
                    || !matches!(
                        cur_fullscreen,
                        Some(winit::window::Fullscreen::Borderless(_))
                    )
                {
                    state
                        .window
                        .set_fullscreen(Some(winit::window::Fullscreen::Borderless(
                            target_monitor,
                        )));
                }
            }
        }
        sh2_core::config::WindowDisplayMode::Windowed => {
            if cur_fullscreen.is_some() {
                state.window.set_fullscreen(None);
            }
            if monitor_changed {
                if let Some(mon) = target_monitor {
                    state.window.set_outer_position(mon.position());
                }
            }
            if cur_size.width != target_w || cur_size.height != target_h {
                let _ = state
                    .window
                    .request_inner_size(winit::dpi::PhysicalSize::new(target_w, target_h));
            }
        }
    }

    if state.surface_config.present_mode != new_present_mode {
        state.surface_config.present_mode = new_present_mode;
        if let Some(ref surface) = state.surface {
            surface.configure(&state.render_ctx.device, &state.surface_config);
            state.last_hdr_swapchain_request = None;
        }
    }

    state.apply_texture_quality_async(cfg.video.texture_quality);

    // 3. Control, Extra Gameplay & Modern Camera settings dispatch (`SH2-93`, `SH2-253`)
    let viewport_aspect =
        state.surface_config.width.max(1) as f32 / state.surface_config.height.max(1) as f32;
    if let Some(ref mut session) = state.drama_demo_session {
        session.player.border_mode = cfg.video.cutscene_border_mode;
        session
            .player
            .set_widescreen_config(viewport_aspect, cfg.video.cutscene_widescreen_mode);
    }
    state
        .sim_core
        .set_viewport_aspect(viewport_aspect, &cfg.controls);
    state.sim_core.apply_control_options(&cfg.controls);
    state.sim_core.apply_game_options(&cfg.game);
    state
        .gamepad
        .set_bindings(cfg.controls.ps2_bindings.clone());
    state.sync_cursor_grab_for_camera();

    // 4. Collision wireframe (`SH2-253`), Ending Tracker HUD (`SH2-74`), Playtest Debug Overlay & Developer Console visibility sync (`SH2-201`)
    state.debug_collision_overlay = cfg.debug.show_collision_wireframe;
    state.ending_tracker_mode = cfg.debug.ending_tracker_mode;
    if state.ending_tracker_mode == sh2_core::config::EndingTrackerMode::Off {
        state.ending_tracker_surface = None;
    } else if let Some(ref mut surf) = state.ending_tracker_surface {
        surf.last_refresh = None;
    }
    #[cfg(feature = "dev-tools")]
    {
        state
            .playtest_overlay
            .set_enabled(cfg.debug.show_playtest_overlay);
        if !cfg.debug.show_playtest_overlay {
            state.playtest_overlay_surface = None;
        }
        let dev_enabled = cfg.debug.enable_dev_console || state.cli_force_dev_console;
        state.dev_console.set_enabled(dev_enabled);
        if !dev_enabled {
            state.dev_console_surface = None;
            state.rosetta_tuner.active = false;
        }
    }
    tracing::info!(
        "[Options] Synced Controls & Camera: Mode={:?}, Cycle={:?}, Shoulder={:?}, Reticle={:?}, FpsFov={}°, Sway={}",
        cfg.controls.default_camera_mode,
        cfg.controls.camera_cycle_preset,
        cfg.controls.ots_shoulder,
        cfg.controls.ots_reticle,
        cfg.controls.first_person_fov_deg,
        cfg.controls.first_person_head_bob,
    );
}

/// Maps the user's `video.vsync` option to the corresponding [`wgpu::PresentMode`] used both at
/// initial swapchain configuration (`bootstrap.rs`) and when Options are applied (`SH2-225`).
#[must_use]
pub(crate) fn present_mode_for_vsync(vsync: bool) -> wgpu::PresentMode {
    if vsync {
        wgpu::PresentMode::AutoVsync
    } else {
        wgpu::PresentMode::AutoNoVsync
    }
}

#[cfg(test)]
mod tests {
    use super::present_mode_for_vsync;

    #[test]
    fn present_mode_for_vsync_maps_both_states() {
        assert_eq!(present_mode_for_vsync(true), wgpu::PresentMode::AutoVsync);
        assert_eq!(
            present_mode_for_vsync(false),
            wgpu::PresentMode::AutoNoVsync
        );
    }
}
