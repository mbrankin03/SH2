//! Surface suspend and resume execution helpers for [`crate::runner::SilentHillApp`]
//! (`SH2-7`, `SH2-509`).

use winit::event_loop::ActiveEventLoop;

use crate::lifecycle::{SuspendAudioSnapshot, SuspendAudioTracker};
use crate::state::AppState;

/// Drops the active `wgpu::Surface`, releases the OS wake lock, clears held inputs, and pauses
/// all active audio streams (BGM, Pocket Radio, spatial/looping SE, cutscene voice, and FMV
/// audio/clock) while preserving their pre-suspend pause state (`SH2-509`).
pub(crate) fn suspend_window_surface(
    state: &mut AppState,
    audio_tracker: &mut SuspendAudioTracker,
) {
    tracing::info!(
        "[Lifecycle] Suspended: dropping wgpu::Surface & pausing active audio/FMV while preserving sh2-core & Vulkan device."
    );
    state.render_ctx.flush_pipeline_cache_sync();
    state.frame_encoder = None;
    state.surface = None;
    state.last_hdr_swapchain_request = None;
    state.window_focused = false;
    state.wake_lock.set_active(false);
    state.clear_held_gameplay_keys();
    state.gamepad.clear_held_state();
    #[cfg(feature = "dev-tools")]
    {
        state.bug_reporter_hud.modifiers = winit::keyboard::ModifiersState::empty();
        state.repro_hud.drop_surface();
    }

    let pause_menu_open = state.menu_ctrl.in_game_active && state.menu_ctrl.pause_menu.is_open;
    let fmv_playback_already_paused = state.fmv_playback.is_paused;
    #[cfg(feature = "dev-tools")]
    let fmv_audio_already_paused = fmv_playback_already_paused
        || state.fmv_viewer.is_paused
        || state.bug_reporter.is_open
        || state.dev_console.is_open
        || pause_menu_open;
    #[cfg(not(feature = "dev-tools"))]
    let fmv_audio_already_paused = fmv_playback_already_paused || pause_menu_open;

    let snapshot = SuspendAudioSnapshot {
        master_volume: state
            .menu_ctrl
            .options_menu
            .original_config
            .audio
            .master_volume,
        bgm_already_paused: state
            .audio_engine
            .as_ref()
            .is_none_or(|audio| audio.is_bgm_paused()),
        radio_already_paused: state
            .audio_engine
            .as_ref()
            .is_none_or(|audio| audio.is_radio_paused()),
        spatial_se_already_paused: state
            .audio_bank
            .as_ref()
            .is_none_or(|bank| bank.is_spatial_handles_paused()),
        voice_was_playing: state
            .audio_engine
            .as_ref()
            .is_some_and(|audio| audio.is_voice_playing()),
        fmv_active: state.fmv_session.is_some(),
        fmv_playback_already_paused,
        fmv_audio_already_paused,
    };
    audio_tracker.on_suspended(snapshot);

    if let Some(ref mut audio) = state.audio_engine {
        audio.set_bgm_paused(true);
        audio.set_radio_paused(true);
        audio.pause_voice();
        if state.fmv_session.is_some() {
            audio.set_fmv_audio_paused(true);
        }
        audio.set_master_volume(0.0);
    }
    if let Some(ref mut bank) = state.audio_bank {
        bank.set_spatial_handles_paused(true);
    }
    if state.fmv_session.is_some() {
        state.fmv_playback.is_paused = true;
    }
}

/// Recreates the `winit` `Window` and `wgpu::Surface` on `Resumed`, refreshes swapchain-dependent
/// render/UI bind groups, and restores ONLY the audio/FMV streams that were not already paused
/// prior to `Suspended` (`SH2-7`, `SH2-509`).
pub(crate) fn recreate_window_surface(
    state: &mut AppState,
    audio_tracker: &mut SuspendAudioTracker,
    event_loop: &ActiveEventLoop,
) {
    tracing::info!(
        "[Lifecycle] Resumed: recreating Window + wgpu::Surface on existing Vulkan Device/Queue."
    );
    let cfg = state.menu_ctrl.committed_config().clone();
    let (window, surface, hdr_active) = crate::bootstrap::gpu_init::recreate_window_and_surface(
        event_loop,
        &state.render_ctx.instance,
        &state.render_ctx.adapter,
        &state.render_ctx.device,
        &mut state.surface_config,
        &cfg,
    );
    state.window = window;
    state.surface = Some(surface);
    // `recreate_window_and_surface` already evaluated and configured the swapchain for
    // `cfg.video.hdr_output`, so seed the cache to avoid a redundant frame-1 capability query.
    state.last_hdr_swapchain_request = Some(cfg.video.hdr_output);
    // Assume focused on surface resume: Wayland compositors often report `window.has_focus() == false`
    // right after surface creation until the initial `Focused(true)` event arrives; if the window
    // actually starts unfocused, `WindowEvent::Focused(false)` releases the wake lock cleanly.
    state.window_focused = true;
    state.wake_lock.set_active(true);

    let new_w = state.surface_config.width;
    let new_h = state.surface_config.height;
    state.render_ctx.resize(new_w, new_h);
    state.render_ctx.set_hdr_output_enabled(hdr_active);
    state.resize_ui_overlays(new_w, new_h);
    state.blitter = sh2_renderer::SurfaceBlitter::new_with_cache(
        &state.render_ctx.device,
        state.surface_config.format,
        state.render_ctx.pipeline_cache(),
    );
    state.ingame_menus.invalidate_gpu_backdrops();
    state.title_logo_gpu = None;
    state.software_cursor_gpu = None;
    state.options_arrows_gpu = None;
    state.blit_bind_group = state
        .render_ctx
        .create_present_blit_bind_group(&state.blitter);
    let menu_view = state
        .menu_text_texture
        .create_view(&wgpu::TextureViewDescriptor::default());
    state.menu_text_bind_group = state.blitter.create_bind_group_with_uniform_buffer(
        &state.render_ctx.device,
        &menu_view,
        &state.menu_uniform_buffer,
    );
    let inv_view = state
        .inventory_texture
        .create_view(&wgpu::TextureViewDescriptor::default());
    state.inventory_bind_group = state.blitter.create_bind_group_with_uniform_buffer(
        &state.render_ctx.device,
        &inv_view,
        &state.menu_uniform_buffer,
    );
    let aspect = new_w.max(1) as f32 / new_h.max(1) as f32;
    state.sim_core.set_viewport_aspect(aspect, &cfg.controls);
    crate::frame::sync_frame_pacer_vsync(state);
    // Reset frame clock so the first resumed frame does not observe a multi-second `dt` spike
    // accumulated while backgrounded (`SH2-509`).
    state.last_frame = std::time::Instant::now();

    if let Some(plan) = audio_tracker.on_resumed() {
        if plan.unpause_fmv_playback && state.fmv_session.is_some() {
            state.fmv_playback.is_paused = false;
        }
        if plan.unpause_spatial_se {
            if let Some(ref mut bank) = state.audio_bank {
                bank.set_spatial_handles_paused(false);
            }
        }
        if let Some(ref mut audio) = state.audio_engine {
            if plan.unpause_bgm {
                audio.set_bgm_paused(false);
            }
            if plan.unpause_radio {
                audio.set_radio_paused(false);
            }
            if plan.resume_voice {
                audio.resume_voice();
            }
            // Apply FMV audio state AFTER `set_bgm_paused` so a user-paused FMV remains paused
            // even when BGM is unpaused (`SH2-509`).
            if let Some(fmv_paused) = plan.restore_fmv_audio_paused {
                audio.set_fmv_audio_paused(fmv_paused);
            }
            audio.set_master_volume(plan.master_volume);
        }
    }
}
