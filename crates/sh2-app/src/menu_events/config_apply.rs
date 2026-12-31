//! Live options configuration application for audio, FMV playback, display, controls, and debug state.

use crate::state::AppState;
use sh2_audio::{AudioEngine, MenuAudioBank};
use sh2_core::config::AppConfig;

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

/// Synchronizes runtime FMV source, subtitles, restored cut audio, film grain, and CAS sharpening
/// from a committed [`AppConfig`] to `fmv_playback` (and `fmv_viewer` under `dev-tools`).
fn sync_fmv_config(state: &mut AppState, cfg: &AppConfig) {
    let resolver = sh2_assets::AssetPathResolver::resolve();
    let resolved_fmv_source = crate::rooms::fmv_player::FmvPlaybackSource::from_config(
        cfg.video.fmv_source,
        resolver.has_4k_vsr_fmv_pack(),
    );
    state
        .fmv_playback
        .sync_from_config(cfg, resolved_fmv_source);
    #[cfg(feature = "dev-tools")]
    {
        state.fmv_viewer.enable_restored_cut_audio = cfg.audio.enable_restored_cut_audio;
        state.fmv_viewer.subtitles_enabled = cfg.game.subtitles;
        state.fmv_viewer.film_grain_enabled = cfg.video.fmv_film_grain_enabled;
        state.fmv_viewer.sharpen_level = cfg.video.fmv_sharpen_level.tier();
        state.fmv_viewer.video_source = resolved_fmv_source.to_debug_source();
        state.fmv_viewer.prefer_hd_source = !matches!(
            resolved_fmv_source,
            crate::rooms::fmv_player::FmvPlaybackSource::VanillaPc
        );
    }
}

/// Applies audio volume levels, audio pack source hot-swapping, and FMV settings from a committed `AppConfig`.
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
    sync_fmv_config(state, cfg);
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

/// Applies any pending committed options configuration (audio device migration, display resolution/VSync, and control scheme).
pub(crate) fn apply_pending_engine_config(state: &mut AppState) {
    apply_pending_audio_preview(state);
    let Some(cfg) = state.menu_ctrl.config_applied_pending.take() else {
        return;
    };

    tracing::info!(
        "[Options] Applying engine configuration: Resolution: {:?}, DisplayMode: {:?}, VSync: {}, LowLatency: {}, FrameRateCap: {:?}, AudioDevice: {:?}, MasterVol: {:.0}%, BGMVol: {:.0}%",
        cfg.video.resolution,
        cfg.video.display_mode,
        cfg.video.vsync,
        cfg.video.low_latency_mode,
        cfg.video.framerate_cap,
        cfg.audio.selected_output_device.as_deref().unwrap_or("Default"),
        cfg.audio.master_volume * 100.0,
        cfg.audio.bgm_volume * 100.0,
    );
    state.frame_pacer.set_cap(cfg.video.framerate_cap);

    // 1. Audio Engine volume updates, audio pack source hot-swap, FMV sync, and device re-binding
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
    let ui_layout_mode = cfg.effective_ui_aspect_layout_mode();
    let ui_layout_changed = state.menu_ctrl.title_sm.ui_layout_mode != ui_layout_mode
        || state.menu_ctrl.pause_menu.ui_layout_mode != ui_layout_mode
        || state.ingame_menus.inventory.ui_layout_mode != ui_layout_mode
        || state.ingame_menus.gameover.ui_layout_mode != ui_layout_mode
        || state
            .ingame_menus
            .save_load
            .as_ref()
            .is_some_and(|sl| sl.ui_layout_mode != ui_layout_mode);
    state.menu_ctrl.title_sm.ui_layout_mode = ui_layout_mode;
    state.menu_ctrl.pause_menu.ui_layout_mode = ui_layout_mode;
    state.ingame_menus.inventory.ui_layout_mode = ui_layout_mode;
    state.ingame_menus.gameover.ui_layout_mode = ui_layout_mode;
    if let Some(ref mut sl) = state.ingame_menus.save_load {
        sl.ui_layout_mode = ui_layout_mode;
    }
    if ui_layout_changed {
        state.menu_overlay_fingerprint = None;
        state.inventory_overlay_fingerprint = None;
    }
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
    let supported_present_modes = state
        .surface
        .as_ref()
        .map(|surface| {
            surface
                .get_capabilities(&state.render_ctx.adapter)
                .present_modes
        })
        .unwrap_or_default();
    let new_present_mode = select_present_mode(
        cfg.video.vsync,
        cfg.video.low_latency_mode,
        &supported_present_modes,
    );
    let new_frame_latency = desired_frame_latency(cfg.video.low_latency_mode);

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

    let monitors = crate::bootstrap::gpu_init::apply_display_mode_and_monitor(
        &state.window,
        &cfg.video,
        target_w,
        target_h,
    );
    state.menu_ctrl.options_menu.set_display_monitors(monitors);
    let refresh_mhz = crate::bootstrap::gpu_init::detect_window_refresh_millihertz(&state.window);
    state
        .frame_pacer
        .set_vsync_context(cfg.video.vsync, refresh_mhz);

    if state.surface_config.present_mode != new_present_mode
        || state.surface_config.desired_maximum_frame_latency != new_frame_latency
    {
        state.surface_config.present_mode = new_present_mode;
        state.surface_config.desired_maximum_frame_latency = new_frame_latency;
        if let Some(ref surface) = state.surface {
            surface.configure(&state.render_ctx.device, &state.surface_config);
            state.last_hdr_swapchain_request = None;
        }
    }

    let prev_sh2ee_world_fixes = state.loaded_sh2ee_world_fixes;
    state.apply_texture_quality_async(cfg.video.texture_quality);
    state.sync_warm_cache_budget(cfg.video.handheld_low_ram_mode);
    if !cfg.video.seamless_door_streaming || cfg.video.handheld_low_ram_mode {
        state.seamless_door.clear(&state.render_ctx);
    }
    state.sync_static_contact_bvh_for_active_room();
    if !cfg.game.enable_foot_ik {
        state.enemy_foot_ik_solvers.clear();
        state.enemy_corpse_settle_cache.clear();
        state.enemy_pose_ik_scratch.clear();
    }
    if !cfg.game.enable_hit_reaction_springs {
        state.enemy_hit_react_system.clear();
    } else {
        for enemy in &state.combat_arena.ai.enemies {
            state
                .enemy_hit_react_system
                .acknowledge_if_unseen(enemy.id(), enemy.last_hit_snapshot);
        }
    }
    if !cfg.game.enable_corpse_ragdoll {
        state.enemy_ragdoll_system.clear();
    }

    // 3. Control, Extra Gameplay & Modern Camera settings dispatch (`SH2-93`, `SH2-253`)
    let viewport_aspect =
        state.surface_config.width.max(1) as f32 / state.surface_config.height.max(1) as f32;
    if let Some(ref mut session) = state.drama_demo_session {
        session.player.border_mode = cfg.video.cutscene_border_mode;
        session
            .player
            .set_widescreen_config(viewport_aspect, cfg.video.cutscene_widescreen_mode);
        session
            .player
            .set_sh2ee_world_fixes(cfg.game.enable_sh2ee_world_fixes);
        if !cfg.game.enable_sh2ee_world_fixes {
            session.stop_closet_bonus_audio();
        }
    }
    super::sync::refresh_room_glb_models_if_changed(
        state,
        prev_sh2ee_world_fixes,
        cfg.game.enable_sh2ee_world_fixes,
    );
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
    super::sync::sync_debug_overlays_and_dev_console(state, &cfg);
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

/// Swapchain `desired_maximum_frame_latency` when `low_latency_mode` is enabled (`native-upgrade`, `SH2-329`).
pub(crate) const LOW_LATENCY_MAX_FRAME_LATENCY: u32 = 1;

/// Default swapchain `desired_maximum_frame_latency` preserving the strict vanilla baseline (`native-upgrade`, `SH2-329`).
pub(crate) const DEFAULT_MAX_FRAME_LATENCY: u32 = 2;

/// Returns the swapchain `desired_maximum_frame_latency` for the configured `low_latency_mode`
/// (`1` when enabled, `2` by default, `native-upgrade`, `SH2-329`).
#[must_use]
pub(crate) const fn desired_frame_latency(low_latency: bool) -> u32 {
    if low_latency {
        LOW_LATENCY_MAX_FRAME_LATENCY
    } else {
        DEFAULT_MAX_FRAME_LATENCY
    }
}

/// Selects the optimal [`wgpu::PresentMode`] for the active `vsync`, `low_latency`, and swapchain
/// capabilities (`surface_caps.present_modes`) (`native-upgrade`, `SH2-225`, `SH2-329`).
///
/// Fallback matrix:
/// - `vsync == true && low_latency == true`: `Mailbox` -> `FifoRelaxed` -> `Fifo` -> `AutoVsync`.
/// - `vsync == true && low_latency == false`: `Fifo` (if supported) -> `AutoVsync`.
/// - `vsync == false && low_latency == true`: `Immediate` -> `Mailbox` -> `FifoRelaxed` -> `AutoNoVsync`.
/// - `vsync == false && low_latency == false`: `AutoNoVsync`.
#[must_use]
pub(crate) fn select_present_mode(
    vsync: bool,
    low_latency: bool,
    supported: &[wgpu::PresentMode],
) -> wgpu::PresentMode {
    let pick = |prefs: &[wgpu::PresentMode], fallback: wgpu::PresentMode| -> wgpu::PresentMode {
        prefs
            .iter()
            .copied()
            .find(|mode| supported.contains(mode))
            .unwrap_or(fallback)
    };
    match (vsync, low_latency) {
        (true, true) => pick(
            &[
                wgpu::PresentMode::Mailbox,
                wgpu::PresentMode::FifoRelaxed,
                wgpu::PresentMode::Fifo,
            ],
            wgpu::PresentMode::AutoVsync,
        ),
        (true, false) => pick(&[wgpu::PresentMode::Fifo], wgpu::PresentMode::AutoVsync),
        (false, true) => pick(
            &[
                wgpu::PresentMode::Immediate,
                wgpu::PresentMode::Mailbox,
                wgpu::PresentMode::FifoRelaxed,
            ],
            wgpu::PresentMode::AutoNoVsync,
        ),
        (false, false) => wgpu::PresentMode::AutoNoVsync,
    }
}
