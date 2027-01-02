//! Per-frame FMV video decoding, GPU presentation, audio teardown, and subtitle rendering.

use std::time::Duration;

use crate::state::AppState;
use sh2_assets::formats::bink::BinkAudioStream;
use sh2_renderer::FmvUniforms;

/// Maximum `native-upgrade` procedural film grain intensity layered over FMVs (zero binary
/// counterpart; PS2 `MovieMain` `0x002877b0` and `sh2pc.exe` `FUN_0043dd10` `0x0043dd10` /
/// `_BinkDoFrame@4` `0x0056fc70`, IAT `0x024a6bcc` apply no synthetic film grain, so `VanillaPc`
/// always forces `0.0`).
pub(crate) const FMV_NATIVE_UPGRADE_GRAIN_MAX_INTENSITY: f32 = 0.45;

/// Maximum number of FMV frames decoded per render tick during hitch catch-up (`non-binary`
/// real-time presentation budget).
pub(crate) const FMV_MAX_CATCHUP_FRAMES_PER_TICK: u32 = 4;

/// Maximum per-tick delta (seconds) applied to `fallback_clock_sec` when audio clock is
/// unavailable (preserves the previous `dt_sec.min(0.1)` stall guard; `non-binary`).
pub(crate) const FMV_FALLBACK_MAX_DT_SEC: f32 = 0.1;

/// Computes how many FMV video frames to advance on the current tick, locking video frame pacing
/// to the audio playback clock when available.
///
/// Aligns with `SLUS_202.28` `MovieMain` (`0x002877b0`), `readMpeg` (`0x0028b130`),
/// `pssMpegPlayStart` (`0x0028b540`), `audioDecIsPreset` (`0x00288130`), `audioDecPause`
/// (`0x00287d80`), `vblankHandler` (`0x00289dd0`), and `sh2pc.exe` `FUN_0043dd10` (`0x0043dd10`,
/// `sh2pc_00430000.c:7750, 7786, 7791`) calling `_BinkWait@4` (`0x0056fc76`, IAT `0x024a6bd0`)
/// and `_BinkDoFrame@4` (`0x0056fc70`, IAT `0x024a6bcc`).
///
/// When `audio_elapsed_secs` is finite, `>= 0.0`, and `audio_t * fps` is finite,
/// `*fallback_clock_sec` advances monotonically (`max(audio_t)`) so an audio-EOF handoff never
/// rewinds. Returns `0` for non-positive/non-finite `fps` or `max_catchup == 0`.
#[must_use]
pub(crate) fn compute_fmv_step(
    displayed_frame: u32,
    fps: f64,
    dt_sec: f32,
    audio_elapsed_secs: Option<f64>,
    fallback_clock_sec: &mut f64,
    max_catchup: u32,
) -> u32 {
    if !fps.is_finite() || fps <= 0.0 || max_catchup == 0 {
        return 0;
    }

    let safe_dt = if dt_sec.is_finite() {
        f64::from(dt_sec.clamp(0.0, FMV_FALLBACK_MAX_DT_SEC))
    } else {
        0.0
    };

    let target_clock = match audio_elapsed_secs {
        Some(audio_t) if audio_t.is_finite() && audio_t >= 0.0 && (audio_t * fps).is_finite() => {
            let clean_audio_t = if audio_t == 0.0 { 0.0 } else { audio_t };
            *fallback_clock_sec = if *fallback_clock_sec == 0.0 && clean_audio_t == 0.0 {
                0.0
            } else {
                (*fallback_clock_sec).max(clean_audio_t)
            };
            clean_audio_t
        }
        _ => {
            *fallback_clock_sec += safe_dt;
            *fallback_clock_sec
        }
    };

    let target_frame = (target_clock * fps).floor();
    if !target_frame.is_finite() || target_frame <= 0.0 {
        return 0;
    }
    let target_frame_u32 = if target_frame >= f64::from(u32::MAX) {
        u32::MAX
    } else {
        target_frame as u32
    };

    target_frame_u32
        .saturating_sub(displayed_frame)
        .min(max_catchup)
}

/// Resolves `(grain_intensity, sharpen)` for FMV presentation uniforms.
///
/// Forces both `native-upgrade` post-filters to `0.0` when `is_vanilla_pc` is `true` for 1:1
/// parity with `SLUS_202.28` `MovieMain` (`0x002877b0`) and `sh2pc.exe` `FUN_0043dd10`
/// (`0x0043dd10`) / `_BinkDoFrame@4` (`0x0056fc70`, IAT `0x024a6bcc`).
#[must_use]
pub(crate) fn compute_fmv_post_filters(
    is_vanilla_pc: bool,
    film_grain_enabled: bool,
    grain_pct: u32,
    sharpen_level: u8,
) -> (f32, f32) {
    if is_vanilla_pc {
        return (0.0, 0.0);
    }
    let grain = if film_grain_enabled {
        (grain_pct as f32 / 100.0) * FMV_NATIVE_UPGRADE_GRAIN_MAX_INTENSITY
    } else {
        0.0
    };
    let sharpen = sh2_core::config::FmvSharpenLevel::from_tier(sharpen_level).strength();
    (grain, sharpen)
}

/// Returns `true` when the `dev-tools` `FmvCutsceneViewer` test room is currently active.
/// Always `false` in shipping (`--no-default-features`) builds.
#[must_use]
fn is_fmv_viewer_active(state: &AppState) -> bool {
    #[cfg(feature = "dev-tools")]
    {
        state.menu_ctrl.in_game_active
            && matches!(
                state.menu_ctrl.title_sm.launch_target,
                sh2_ui::menu::LaunchTarget::TestRoom(sh2_ui::menu::TestRoomKind::FmvCutsceneViewer)
            )
    }
    #[cfg(not(feature = "dev-tools"))]
    {
        let _ = state;
        false
    }
}

/// Resolves whether FMV subtitles should be displayed for the active FMV frame (`SH2-497`).
///
/// Uses `viewer_enabled` (`state.fmv_viewer.subtitles_enabled`) only when `in_fmv_viewer` is
/// `true` (`FmvCutsceneViewer` test room), so theater HUD subtitle toggles (`S`) never bleed
/// into Campaign, Title Attract, or Credits FMVs, which read `playback_enabled`
/// (`state.fmv_playback.subtitles_enabled`, synced from committed `config.game.subtitles`).
#[must_use]
pub(crate) const fn resolve_fmv_subtitles_enabled(
    in_fmv_viewer: bool,
    viewer_enabled: bool,
    playback_enabled: bool,
) -> bool {
    if in_fmv_viewer {
        viewer_enabled
    } else {
        playback_enabled
    }
}

/// Returns whether FMV subtitles are enabled for the currently active FMV context (`SH2-497`).
#[must_use]
fn active_fmv_subtitles_enabled(state: &AppState) -> bool {
    let in_fmv_viewer = is_fmv_viewer_active(state);
    #[cfg(feature = "dev-tools")]
    let viewer_enabled = state.fmv_viewer.subtitles_enabled;
    #[cfg(not(feature = "dev-tools"))]
    let viewer_enabled = false;
    resolve_fmv_subtitles_enabled(
        in_fmv_viewer,
        viewer_enabled,
        state.fmv_playback.subtitles_enabled,
    )
}

/// Resolves `(uv_y_offset, uv_y_scale, video_aspect, film_grain_enabled, sharpen_level)` for the
/// active FMV frame.
///
/// Uses `state.fmv_viewer` only when inside the `dev-tools` `FmvCutsceneViewer` test room so
/// theater HUD preview keys (`G`/`U`) never bleed into Campaign, Title Attract, or Credits FMVs;
/// all shipping (`--no-default-features`) and non-viewer FMVs read `state.fmv_playback`, synced
/// from committed `config.video` via `sync_from_config`.
#[must_use]
fn active_fmv_render_params(state: &AppState) -> (f32, f32, f32, bool, u8) {
    #[cfg(feature = "dev-tools")]
    if is_fmv_viewer_active(state) {
        let (yo, ys, va) = state.fmv_viewer.compute_uv_crop_and_aspect();
        return (
            yo,
            ys,
            va,
            state.fmv_viewer.film_grain_enabled,
            state.fmv_viewer.sharpen_level,
        );
    }
    let (yo, ys, va) = state.fmv_playback.compute_uv_crop_and_aspect();
    (
        yo,
        ys,
        va,
        state.fmv_playback.film_grain_enabled,
        state.fmv_playback.sharpen_level,
    )
}

/// Clears `state.render_ctx.ldr_output_view` to opaque black (`pssDispClear` `SLUS_202.28`
/// `0x00289ce0` / `sh2pc.exe` D3D8 clear after `_BinkClose_4`) so EOF never leaves a 1-frame
/// stale image flash (`SH2-150`). Records into `state.frame_encoder` when active (`SH2-296`).
pub(crate) fn clear_ldr_output_black(state: &mut AppState) {
    let encode_clear = |encoder: &mut wgpu::CommandEncoder| {
        let _rpass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("FMV Clear Black Pass"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &state.render_ctx.ldr_output_view,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                    store: wgpu::StoreOp::Store,
                },
                depth_slice: None,
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
    };

    if let Some(ref mut encoder) = state.frame_encoder {
        encode_clear(encoder);
    } else {
        let mut encoder =
            state
                .render_ctx
                .device
                .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                    label: Some("FMV Black Clear Encoder"),
                });
        encode_clear(&mut encoder);
        state
            .render_ctx
            .queue
            .submit(std::iter::once(encoder.finish()));
    }
}

/// Smoothly fades out active FMV `.bik`/`.mp4` audio over `duration` during a skip fade-out
/// (`SH2-150`). Leaves stage BGM managed by `SeBgmManager` (`SLUS_202.28` `movie_main.c:141-143`).
pub(crate) fn fade_out_fmv_audio(state: &mut AppState, duration: Duration) {
    if let Some(ref mut engine) = state.audio_engine {
        engine.stop_fmv_audio(duration);
    }
}

/// Stops any active FMV session (or in-flight async FMV open) and its `.bik`/`.mp4` audio,
/// optionally stopping FMV-started BGM.
pub(crate) fn stop_active_fmv_session_with_bgm_policy(state: &mut AppState, stop_bgm: bool) {
    // Cancel any in-flight background FMV open so a skipped FMV cannot finalize later (`SH2-219`).
    state.async_loader.pending_fmv = None;
    let had_fmv_bgm = state
        .fmv_session
        .take()
        .is_some_and(|session| session.bgm_stream.is_some());
    if let Some(ref mut engine) = state.audio_engine {
        engine.stop_fmv_audio(Duration::from_millis(50));
        if stop_bgm && had_fmv_bgm {
            engine.stop_bgm(Duration::from_millis(150));
        }
    }
}

/// Stops any active FMV session and its associated FMV audio (plus any FMV-started BGM stream).
pub(crate) fn stop_active_fmv_session(state: &mut AppState) {
    stop_active_fmv_session_with_bgm_policy(state, true);
}

/// Decodes and renders the active `state.fmv_session` frame.
pub(crate) fn tick_and_render_fmv_frame(
    state: &mut AppState,
    dt_sec: f32,
    aspect: f32,
    grain_pct: u32,
    loop_on_eof: bool,
) -> bool {
    let mut finished_eof = false;
    let pause_menu_open = state.menu_ctrl.in_game_active && state.menu_ctrl.pause_menu.is_open;
    #[cfg(feature = "dev-tools")]
    let is_paused = state.fmv_viewer.is_paused
        || state.fmv_playback.is_paused
        || state.bug_reporter.is_open
        || state.dev_console.is_open
        || pause_menu_open;
    #[cfg(not(feature = "dev-tools"))]
    let is_paused = state.fmv_playback.is_paused || pause_menu_open;

    if let Some(ref mut engine) = state.audio_engine {
        engine.set_fmv_audio_paused(is_paused);
    }

    let audio_elapsed_secs = state
        .audio_engine
        .as_ref()
        .and_then(|engine| engine.fmv_audio_elapsed_secs());

    let (uv_y_offset, uv_y_scale, video_aspect, film_grain_enabled, sharpen_level) =
        active_fmv_render_params(state);

    if let Some(ref mut session) = state.fmv_session {
        let fps = session.header.fps();
        if !is_paused {
            let displayed_frame = session.stream.current_frame_index.saturating_sub(1);
            let steps = compute_fmv_step(
                displayed_frame,
                fps,
                dt_sec,
                audio_elapsed_secs,
                &mut session.fallback_clock_sec,
                FMV_MAX_CATCHUP_FRAMES_PER_TICK,
            );
            let mut decoded_any_frame = false;
            for _ in 0..steps {
                if session.stream.next_frame_ref().is_some() {
                    decoded_any_frame = true;
                } else if loop_on_eof {
                    session.stream.restart();
                    session.fallback_clock_sec = 0.0;
                    if let Some(engine) = state.audio_engine.as_mut() {
                        if let Some((ref path, track)) = session.audio_source {
                            match BinkAudioStream::open(path, &session.header, track) {
                                Ok(audio_stream) => {
                                    if let Err(e) = engine.play_fmv_stream(audio_stream, 1.0) {
                                        tracing::warn!(
                                            "[FMV Player] Loop restart audio playback failed for '{}': {:?}",
                                            path.display(),
                                            e
                                        );
                                    }
                                }
                                Err(e) => {
                                    tracing::warn!(
                                        "[FMV Player] Loop restart failed to re-open FMV audio '{}': {:?}",
                                        path.display(),
                                        e
                                    );
                                    engine.stop_fmv_audio(Duration::from_millis(50));
                                }
                            }
                        }
                        if let Some((ref bgm_path, is_aix, vol, fade)) = session.bgm_stream {
                            if let Err(e) =
                                engine.play_bgm_file_with_fade(bgm_path, is_aix, vol, fade)
                            {
                                tracing::warn!(
                                    "[FMV Player] Loop restart BGM playback failed for '{}': {:?}",
                                    bgm_path.display(),
                                    e
                                );
                            }
                        }
                    }
                    if session.stream.next_frame_ref().is_some() {
                        decoded_any_frame = true;
                    }
                    break;
                } else {
                    finished_eof = true;
                    break;
                }
            }
            if decoded_any_frame && !finished_eof {
                if let Some(frame) = session.stream.current_frame_ref() {
                    state.fmv_pipeline.upload_frame_ref(
                        &state.render_ctx.queue,
                        &session.gpu_surface,
                        frame,
                    );
                }
            }
        }

        if !finished_eof {
            let is_vanilla_pc = !session.is_hd_source
                || session.video_source == super::FmvPlaybackSource::VanillaPc;
            let (fmv_grain, fmv_sharpen) = compute_fmv_post_filters(
                is_vanilla_pc,
                film_grain_enabled,
                grain_pct,
                sharpen_level,
            );
            let fmv_uniforms = FmvUniforms {
                viewport_aspect: aspect,
                video_aspect,
                uv_y_offset,
                uv_y_scale,
                grain_intensity: fmv_grain,
                time: state.sim_time,
                fade_alpha: 1.0,
                sharpen: fmv_sharpen,
            };
            state
                .fmv_pipeline
                .update_uniforms(&state.render_ctx.queue, &fmv_uniforms);

            if let Some(ref mut encoder) = state.frame_encoder {
                state.fmv_pipeline.render(
                    encoder,
                    &session.gpu_surface,
                    &state.render_ctx.ldr_output_view,
                );
            } else {
                let mut fmv_encoder = state.render_ctx.device.create_command_encoder(
                    &wgpu::CommandEncoderDescriptor {
                        label: Some("FMV Render Encoder"),
                    },
                );
                state.fmv_pipeline.render(
                    &mut fmv_encoder,
                    &session.gpu_surface,
                    &state.render_ctx.ldr_output_view,
                );
                state
                    .render_ctx
                    .queue
                    .submit(std::iter::once(fmv_encoder.finish()));
            }
        }
    }

    if finished_eof {
        clear_ldr_output_black(state);
        let stop_bgm = state.campaign_orchestrator.is_none();
        stop_active_fmv_session_with_bgm_policy(state, stop_bgm);
    }

    finished_eof
}

/// Draws synchronized FMV subtitles onto `state.menu_rasterizer` when `subtitles_enabled` is true.
/// Returns the active FMV subtitle line (if subtitles are enabled and a line is active at the
/// current frame), used for `SH2-177` / `SH2-124` 4K overlay dirty-checking.
pub(crate) fn active_fmv_subtitle_text(state: &AppState) -> Option<String> {
    if !active_fmv_subtitles_enabled(state) {
        return None;
    }
    let session = state.fmv_session.as_ref()?;
    let cur_frame = session.stream.current_frame_index.saturating_sub(1);
    let movie_path = session.stream.path.as_deref();
    let game_cfg = &state.menu_ctrl.committed_config().game;
    let lang_code = game_cfg.language.code();
    sh2_assets::formats::bink::active_subtitle_text_for_language_with_sh2ee(
        session.meta.id,
        &session.header,
        cur_frame,
        movie_path,
        lang_code,
        game_cfg.enable_sh2ee_world_fixes,
    )
}

pub(crate) fn render_fmv_subtitles(state: &mut AppState) {
    if !active_fmv_subtitles_enabled(state) {
        return;
    }
    let Some(ref session) = state.fmv_session else {
        return;
    };
    let cur_frame = session.stream.current_frame_index.saturating_sub(1);
    let movie_path = session.stream.path.as_deref();
    let game_cfg = &state.menu_ctrl.committed_config().game;
    let lang_code = game_cfg.language.code();
    if let Some(sub_line) = sh2_assets::formats::bink::active_subtitle_text_for_language_with_sh2ee(
        session.meta.id,
        &session.header,
        cur_frame,
        movie_path,
        lang_code,
        game_cfg.enable_sh2ee_world_fixes,
    ) {
        let game_root = movie_path.and_then(sh2_assets::formats::bink::game_root_from_movie_path);
        sh2_ui::atlas_font::draw_subtitle_ps2(
            &mut state.menu_rasterizer,
            game_root.as_deref(),
            &sub_line,
            sh2_ui::atlas_font::PS2_SUBTITLE_COLOR_WHITE,
        );
    }
}

#[cfg(test)]
#[path = "playback_tests.rs"]
mod tests;
