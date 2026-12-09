//! Per-frame FMV video decoding, GPU presentation, audio teardown, and subtitle rendering.

use std::time::Duration;

use crate::state::AppState;
use sh2_assets::formats::bink::BinkAudioStream;
use sh2_renderer::FmvUniforms;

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
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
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

    if let Some(ref mut session) = state.fmv_session {
        let fps = (session.header.fps() as f32).max(1.0);
        let frame_duration = 1.0 / fps;
        if !is_paused {
            session.frame_accumulator_sec += dt_sec.min(0.1);
            let mut advanced = 0;
            let mut decoded_any_frame = false;
            while session.frame_accumulator_sec >= frame_duration && advanced < 4 {
                session.frame_accumulator_sec -= frame_duration;
                advanced += 1;
                if session.stream.next_frame_ref().is_some() {
                    decoded_any_frame = true;
                } else if loop_on_eof {
                    session.stream.restart();
                    if let Some(engine) = state.audio_engine.as_mut() {
                        if let Some((ref path, track)) = session.audio_source {
                            if let Ok(audio_stream) =
                                BinkAudioStream::open(path, &session.header, track)
                            {
                                let _ = engine.play_fmv_stream(audio_stream, 1.0);
                            }
                        }
                        if let Some((ref bgm_path, is_aix, vol, fade)) = session.bgm_stream {
                            let _ = engine.play_bgm_file_with_fade(bgm_path, is_aix, vol, fade);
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
            #[cfg(feature = "dev-tools")]
            let (uv_y_offset, uv_y_scale, video_aspect, film_grain_enabled, sharpen_level) = (
                state.fmv_viewer.compute_uv_crop_and_aspect().0,
                state.fmv_viewer.compute_uv_crop_and_aspect().1,
                state.fmv_viewer.compute_uv_crop_and_aspect().2,
                state.fmv_viewer.film_grain_enabled,
                state.fmv_viewer.sharpen_level,
            );
            #[cfg(not(feature = "dev-tools"))]
            let (uv_y_offset, uv_y_scale, video_aspect, film_grain_enabled, sharpen_level) = {
                let (yo, ys, va) = state.fmv_playback.compute_uv_crop_and_aspect();
                (
                    yo,
                    ys,
                    va,
                    state.fmv_playback.film_grain_enabled,
                    state.fmv_playback.sharpen_level,
                )
            };

            let fmv_grain = if film_grain_enabled {
                ((grain_pct as f32) / 100.0) * 0.45
            } else {
                0.0
            };
            let fmv_uniforms = FmvUniforms {
                viewport_aspect: aspect,
                video_aspect,
                uv_y_offset,
                uv_y_scale,
                grain_intensity: fmv_grain,
                time: state.sim_time,
                fade_alpha: 1.0,
                sharpen: match sharpen_level {
                    0 => 0.0,
                    1 => 0.35,
                    2 => 0.7,
                    _ => 1.0,
                },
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
    #[cfg(feature = "dev-tools")]
    let subtitles_enabled = state.fmv_viewer.subtitles_enabled;
    #[cfg(not(feature = "dev-tools"))]
    let subtitles_enabled = state.fmv_playback.subtitles_enabled;

    if !subtitles_enabled {
        return None;
    }
    let session = state.fmv_session.as_ref()?;
    let cur_frame = session.stream.current_frame_index.saturating_sub(1);
    let movie_path = session.stream.path.as_deref();
    let lang_code = state.menu_ctrl.committed_config().game.language.code();
    sh2_assets::formats::bink::active_subtitle_text_for_language(
        session.meta.id,
        &session.header,
        cur_frame,
        movie_path,
        lang_code,
    )
}

pub(crate) fn render_fmv_subtitles(state: &mut AppState) {
    #[cfg(feature = "dev-tools")]
    let subtitles_enabled = state.fmv_viewer.subtitles_enabled;
    #[cfg(not(feature = "dev-tools"))]
    let subtitles_enabled = state.fmv_playback.subtitles_enabled;

    if !subtitles_enabled {
        return;
    }
    let Some(ref session) = state.fmv_session else {
        return;
    };
    let cur_frame = session.stream.current_frame_index.saturating_sub(1);
    let movie_path = session.stream.path.as_deref();
    let lang_code = state.menu_ctrl.committed_config().game.language.code();
    if let Some(sub_line) = sh2_assets::formats::bink::active_subtitle_text_for_language(
        session.meta.id,
        &session.header,
        cur_frame,
        movie_path,
        lang_code,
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
