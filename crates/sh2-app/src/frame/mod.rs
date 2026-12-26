//! Frame rendering, room hot-swapping, and 2D menu/pause HUD presentation (`redraw_frame`).

pub(crate) mod capture;
mod present;
mod room_loader;
mod title_fmv_and_loading;
pub(crate) mod title_overlay;

use std::time::Instant;

use crate::menu_events::apply_pending_engine_config;
use crate::rooms;
use crate::state::AppState;
use sh2_ui::menu::{LaunchTarget, TestRoomKind};

use present::present_to_surface;
use room_loader::sync_active_room_and_viewers;
use title_fmv_and_loading::{tick_menu_and_loading_screen, tick_title_screen_fmv_if_active};

/// Computes whether background music, Pocket Radio static, and spatial/looping SFX should be
/// hard-paused for the current frame (`SH2-261`).
///
/// # Retail Ground Truth (`SLUS_202.28` & `sh2pc.exe`)
/// - `SLUS_202.28` `sd_call` (`0x00190cc0`, `sd_call.c:38-95`) and `sh2pc.exe` `FUN_00515110`
///   (`0x00515110`, `sh2pc_00510000.c:3805-3923`) have no IOP/ADX BGM pause command (only
///   `_BinkPause@8` at `0x0056fc7c` for FMVs).
/// - `SLUS_202.28` `SeBgmManager` (`0x00194300`, `sound/sh_sound.c:1406, 1485-1514`) and
///   `sh2pc.exe` `FUN_00516430` (`0x00516430`, `sh2pc_00510000.c:4756-4762, 4854-4910`) keep BGM
///   playing during in-game subscreens (`game_mode` `5..=9`: Map, Inventory, Options, Memo, Save)
///   and ramp volume toward `0.5` at `±dt / 2.0`.
///
/// Returns `true` when Bug Reporter (`F10`), Dev Console, or the in-game Pause Menu is open
/// (excluding standalone `FmvViewer` where `fmv_viewer.is_paused` owns playback unless Bug
/// Reporter or Dev Console is open), and `false` during normal gameplay or in-game subscreens
/// (`Inventory`, `Map`, `Memo`, `Options`, `Save`) so retail `0.5` ducking ramps cleanly.
#[inline]
pub(crate) fn compute_hard_audio_pause(
    bug_reporter_open: bool,
    dev_console_open: bool,
    is_in_game: bool,
    pause_menu_open: bool,
    is_fmv_viewer_room: bool,
) -> bool {
    if bug_reporter_open || dev_console_open {
        return true;
    }
    if is_fmv_viewer_room {
        return false;
    }
    is_in_game && pause_menu_open
}

/// Returns `true` when the frame should tick and render the active 3D gameplay/test room.
///
/// While on the Title Screen / Main Menu (`!is_in_game`), `present_to_surface` renders only
/// 2D title overlays (`title_overlay.rs`) and never reads the 3D offscreen target, so skipping
/// 3D simulation prevents stale background locomotion, footsteps, and wasted GPU passes (`SH2-277`).
#[inline]
pub(crate) const fn should_tick_3d_room(is_in_game: bool) -> bool {
    is_in_game
}

/// Constructs [`sh2_core::FramePacer`] seeded with the window's active display refresh rate and
/// compositor VSync setting (`SH2-410`).
pub(crate) fn build_frame_pacer(
    video: &sh2_core::config::VideoOptions,
    window: &winit::window::Window,
) -> sh2_core::FramePacer {
    let mut pacer = sh2_core::FramePacer::new(video.framerate_cap);
    let refresh_mhz = crate::bootstrap::gpu_init::detect_window_refresh_millihertz(window);
    pacer.set_vsync_context(video.vsync, refresh_mhz);
    tracing::info!(
        "[FramePacer] cap={:?}, vsync={}, monitor_refresh_mhz={:?}, software_pacer_bypassed={}",
        video.framerate_cap,
        video.vsync,
        refresh_mhz,
        pacer.is_software_pacer_bypassed()
    );
    pacer
}

/// Refreshes [`AppState::frame_pacer`] VSync context against the current display monitor after
/// bootstrap, resize, monitor move, DPI change, focus gain, or surface recreation (`SH2-410`).
pub(crate) fn sync_frame_pacer_vsync(state: &mut AppState) {
    let video = &state.menu_ctrl.committed_config().video;
    let refresh_mhz = crate::bootstrap::gpu_init::detect_window_refresh_millihertz(&state.window);
    let prev_refresh = state.frame_pacer.monitor_refresh_millihertz();
    let prev_bypass = state.frame_pacer.is_software_pacer_bypassed();
    state.frame_pacer.set_cap(video.framerate_cap);
    state
        .frame_pacer
        .set_vsync_context(video.vsync, refresh_mhz);
    let now_bypass = state.frame_pacer.is_software_pacer_bypassed();
    if prev_refresh != refresh_mhz || prev_bypass != now_bypass {
        tracing::info!(
            "[FramePacer] cap={:?}, vsync={}, monitor_refresh_mhz={:?}, software_pacer_bypassed={}",
            video.framerate_cap,
            video.vsync,
            refresh_mhz,
            now_bypass
        );
    }
}

/// Resolves the `winit` [`winit::event_loop::ControlFlow`] and whether `window.request_redraw()`
/// should be emitted from `ApplicationHandler::about_to_wait` (`SH2-410`).
///
/// When software pacing is bypassed (VSync pacing at or below display refresh, or `Uncapped`) or
/// the software deadline has already been reached, returns `(ControlFlow::Poll, true)` so exactly
/// one redraw is scheduled per frame without `WaitUntil` compositor phase drift. When an explicit
/// lower software cap is still waiting for its deadline, returns `(ControlFlow::WaitUntil(d), false)`
/// so `about_to_wait` does not prematurely queue a redundant redraw before the deadline.
#[must_use]
pub(crate) fn resolve_event_loop_pacing(
    pacer: &sh2_core::FramePacer,
    now: Instant,
) -> (winit::event_loop::ControlFlow, bool) {
    match pacer.next_deadline() {
        Some(deadline) if !pacer.is_ready_for_frame(now) => {
            (winit::event_loop::ControlFlow::WaitUntil(deadline), false)
        }
        _ => (winit::event_loop::ControlFlow::Poll, true),
    }
}

/// Advances a single frame of simulation, room switching, 3D/FMV rendering, and 2D swapchain presentation.
pub(crate) fn redraw_frame(state: &mut AppState) {
    let now = Instant::now();
    let dt = now.duration_since(state.last_frame);
    state.last_frame = now;
    state.frame_pacer.begin_frame(now);
    state.render_ctx.begin_frame_post_tracking();
    #[cfg(feature = "dev-tools")]
    state.frame_phase_telemetry.begin_frame(now);

    // 1. Check and apply committed options configuration, sync live font renderer, and poll loaders (`SH2-219`, `SH2-124`)
    apply_pending_engine_config(state);
    state.sync_ui_font_renderer();
    state.poll_async_loaders();
    #[cfg(feature = "dev-tools")]
    if state.dev_console.enabled {
        state
            .qa_launcher
            .poll_completed_sweeps(&mut state.dev_console);
    }

    // 1b. Poll active gamepad backend once per frame and route menu/UI/gameplay inputs (`SH2-279`)
    crate::gamepad_routing::poll_and_route_gamepad(state, dt.as_secs_f32());

    #[cfg(feature = "dev-tools")]
    let bug_reporter_open = state.bug_reporter.is_open;
    #[cfg(not(feature = "dev-tools"))]
    let bug_reporter_open = false;

    #[cfg(feature = "dev-tools")]
    let dev_console_open = state.dev_console.is_open;
    #[cfg(not(feature = "dev-tools"))]
    let dev_console_open = false;

    // 2. Advance menu transitions and loading screen fade state (paused while Bug Reporter is open)
    if !bug_reporter_open {
        tick_menu_and_loading_screen(state, dt.as_secs_f32());
    }

    // 3. Synchronize active test room, model viewer selection, FMV stream, and camera cursor grab
    sync_active_room_and_viewers(state);
    state.sync_cursor_grab_for_camera();

    // 4. Log menu HUD changes when menu revision updates
    if !state.menu_ctrl.in_game_active && state.last_menu_revision != state.menu_ctrl.revision {
        state.last_menu_revision = state.menu_ctrl.revision;
        let current_text = state.menu_ctrl.overlay_text().join(" | ");
        tracing::info!("[SH2 MENU HUD] {}", current_text);
        state.last_menu_state_log = current_text;
    }

    #[cfg(feature = "dev-tools")]
    {
        state.bug_reporter.tick_toast(dt.as_secs_f32());
        crate::bug_reporter_hud::poll_pending_report_upload(state);
        crate::retail_mirror_hud::step_retail_mirror_frame(state);
        crate::photo_mode_hud::step_photo_mode_frame(state, dt.as_secs_f32());
        crate::bug_reporter_hud::maybe_refresh_crash_telemetry_cache(state);
    }

    #[cfg(feature = "dev-tools")]
    let photo_mode_pauses_gameplay = state.photo_mode.active
        && (!state.photo_mode.in_cutscene || state.photo_mode.director.cutscene_paused);
    #[cfg(not(feature = "dev-tools"))]
    let photo_mode_pauses_gameplay = false;

    let is_in_game = state.menu_ctrl.in_game_active;
    let is_viewer = is_in_game && state.active_test_room == TestRoomKind::ModelAndTextureViewer;
    let is_grapple_room =
        is_in_game && state.active_test_room == TestRoomKind::GrappleAnimationRoom;
    let is_loading_test = is_in_game && state.active_test_room == TestRoomKind::LoadingScreenTest;
    let is_paused = bug_reporter_open
        || dev_console_open
        || photo_mode_pauses_gameplay
        || (is_in_game && (state.menu_ctrl.pause_menu.is_open || state.ingame_menus.is_any_open()));
    #[cfg(feature = "dev-tools")]
    if is_paused || !is_in_game {
        state.dev_assists.fast_forward_held = false;
    }

    let is_fmv_viewer_room = is_in_game
        && matches!(
            state.active_launch_target,
            LaunchTarget::TestRoom(TestRoomKind::FmvCutsceneViewer)
        );
    let hard_audio_pause = compute_hard_audio_pause(
        bug_reporter_open,
        dev_console_open,
        is_in_game,
        state.menu_ctrl.pause_menu.is_open,
        is_fmv_viewer_room,
    );
    if let Some(ref mut engine) = state.audio_engine {
        #[cfg(feature = "dev-tools")]
        let bgm_paused = if is_fmv_viewer_room {
            hard_audio_pause || state.fmv_viewer.is_paused
        } else {
            hard_audio_pause
        };
        #[cfg(not(feature = "dev-tools"))]
        let bgm_paused = if is_fmv_viewer_room {
            hard_audio_pause || state.fmv_playback.is_paused
        } else {
            hard_audio_pause
        };
        engine.set_bgm_paused(bgm_paused);
        engine.set_radio_paused(hard_audio_pause);
    }
    if let Some(ref mut bank) = state.audio_bank {
        bank.set_spatial_handles_paused(hard_audio_pause);
    }

    if !bug_reporter_open && is_in_game && state.ingame_menus.is_any_open() {
        if state.ingame_menus.options_from_inventory {
            state.menu_ctrl.options_menu.tick_frame();
        }
        let snapshot = crate::ingame_menus::build_player_snapshot(state);
        let (deferred_action, return_to_inventory) =
            state.ingame_menus.tick(dt.as_secs_f32(), &snapshot);
        if let Some(action) = deferred_action {
            crate::ingame_menus::apply_inventory_action(state, action);
        }
        if return_to_inventory {
            state.menu_ctrl.options_menu.discard_changes();
            crate::ingame_menus::ensure_item_atlas_loaded(state);
            crate::ingame_menus::reopen_inventory(state);
        }
    }

    // 5. Advance simulation time and frame counter for animated post-processing
    let dt_sec = if is_paused { 0.0 } else { dt.as_secs_f32() };
    if !is_paused {
        state.frame_counter = state.frame_counter.wrapping_add(1);
        state.sim_time += dt_sec;
    }

    let grain_pct = state
        .menu_ctrl
        .options_menu
        .original_config
        .video
        .grain_intensity;
    let grain_intensity = if is_viewer || is_grapple_room || is_loading_test {
        0.0
    } else {
        (grain_pct as f32) / 100.0
    };

    let aspect = state.surface_config.width as f32 / state.surface_config.height.max(1) as f32;

    let shadow_quality = state
        .menu_ctrl
        .options_menu
        .original_config
        .video
        .shadow_quality;
    state.render_ctx.set_soft_shadow_blur_enabled(
        shadow_quality != sh2_core::config::ShadowQualityMode::NativePcss,
    );

    // 6. Dispatch 3D scene or video pass into a single unified per-frame CommandEncoder (`SH2-182`)
    #[cfg(feature = "dev-tools")]
    let t_dispatch_start = Instant::now();
    state.frame_encoder = Some(state.render_ctx.device.create_command_encoder(
        &wgpu::CommandEncoderDescriptor {
            label: Some("Unified Frame Command Encoder"),
        },
    ));
    if !tick_title_screen_fmv_if_active(state, is_in_game, dt_sec, aspect, grain_pct)
        && should_tick_3d_room(is_in_game)
    {
        #[cfg(feature = "dev-tools")]
        let prev_player_pos = state.sim_core.scenario.player_position;
        let raw_effective_dt = if bug_reporter_open || dev_console_open {
            std::time::Duration::ZERO
        } else {
            dt
        };
        #[cfg(feature = "dev-tools")]
        let (effective_dt, room_dt_sec) = if is_paused {
            (raw_effective_dt, 0.0)
        } else {
            let (scaled_dt, scaled_sec, _scale) = crate::dev_console_hud::resolve_dev_frame_dt(
                raw_effective_dt,
                state.dev_console.enabled,
                &state.dev_assists,
            );
            (scaled_dt, scaled_sec)
        };
        #[cfg(not(feature = "dev-tools"))]
        let (effective_dt, room_dt_sec) = (raw_effective_dt, dt_sec);
        rooms::dispatch_tick_and_render_3d(
            state,
            effective_dt,
            room_dt_sec,
            aspect,
            grain_pct,
            is_paused,
            is_in_game,
        );
        #[cfg(feature = "dev-tools")]
        if is_in_game && !is_paused {
            crate::dev_console_hud::apply_dev_cheats_tick(state, prev_player_pos, dt_sec);
        }
    }

    // 7. Update post-processing uniforms for rooms that did not already upload them pre-encode
    //    (`combat_arena` updates post uniforms right before `submit_scene_draw`, `SH2-225`).
    if is_in_game && !state.render_ctx.was_post_updated_this_frame() {
        rooms::combat_arena::render::update_post_process_uniforms(
            state,
            grain_intensity,
            dt_sec,
            is_viewer,
            is_grapple_room,
        );
    }

    // 8. Present to window surface swapchain
    #[cfg(feature = "dev-tools")]
    let (sim_ms, encode_3d_ms) = state
        .frame_phase_telemetry
        .elapsed_sim_and_encode_ms(t_dispatch_start, Instant::now());
    let present_timings = present_to_surface(state, is_in_game, dt_sec);
    #[cfg(feature = "dev-tools")]
    if let Some(timings) = present_timings {
        state.frame_phase_telemetry.record_sample(
            sim_ms,
            encode_3d_ms,
            timings.hud_ui_ms,
            timings.acquire_ms,
            timings.submit_present_ms,
        );
    }
    #[cfg(not(feature = "dev-tools"))]
    let _ = present_timings;

    // 9. Enforce zero-jitter frame rate cap (30 / 60 / 120 / 144 / 240 FPS / Uncapped VRR) when
    //    software pacing is active (bypassed when `vsync == true` and cap >= monitor refresh Hz);
    //    `runner.rs::about_to_wait` issues the single per-frame `window.request_redraw()` (`SH2-410`).
    state.frame_pacer.wait_for_deadline();
}

/// Plays a single synchronized footstep SFX for a spawned loading-screen footprint (`SH2-75`).
#[cfg(feature = "dev-tools")]
pub(crate) fn trigger_loading_footstep_sfx(
    state: &mut AppState,
    material: sh2_core::SurfaceMaterial,
) {
    if let Some(ref mut engine) = state.audio_engine {
        if let Some(ref mut bank) = state.audio_bank {
            let _ = bank.play_footstep(engine, state.active_maria, material, false, 0.85);
        } else {
            let _ = sh2_audio::play_menu_sound(engine, None, sh2_audio::SoundCueKind::Footstep);
        }
    }
}

#[cfg(test)]
mod tests;
