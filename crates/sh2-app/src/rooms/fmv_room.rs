//! 1080p60 FMV Cutscene Player & Theater room controller (`SH2-10`, `dev-tools` only).

use std::time::Duration;
use winit::keyboard::KeyCode;

use crate::rooms::fmv_player::{
    open_fmv_session, render_fmv_subtitles, tick_and_render_fmv_frame, ActiveFmvSession,
    FmvPlaybackSource, FmvPlaybackState, FmvStreamMeta,
};
use crate::rooms::RoomController;
use crate::state::AppState;
use sh2_audio::AudioEngine;
use sh2_debug::{FmvCatalogEntry, FmvVideoSource, FmvViewerState, FMV_CATALOG};
use sh2_renderer::FmvVideoPipeline;
use sh2_ui::menu::TitlePhase;

/// Opens an FMV session for the Theater viewer and synchronizes [`FmvViewerState`] stream metadata.
#[allow(clippy::too_many_arguments)]
pub(crate) fn open_viewer_fmv_session(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    fmv_pipeline: &FmvVideoPipeline,
    audio_engine: &mut Option<AudioEngine>,
    fmv_viewer: &mut FmvViewerState,
    fmv_playback: &mut FmvPlaybackState,
    entry: &'static FmvCatalogEntry,
    source_pref: FmvVideoSource,
    audio_pack_source: sh2_core::AudioPackSource,
) -> Option<ActiveFmvSession> {
    fmv_playback.video_source = FmvPlaybackSource::from_debug_source(source_pref);
    fmv_playback.audio_track = fmv_viewer.audio_track;
    fmv_playback.enable_restored_cut_audio = fmv_viewer.enable_restored_cut_audio;

    let meta = FmvStreamMeta {
        id: entry.id,
        filename: entry.filename,
        display_name: entry.display_name,
    };
    let session = open_fmv_session(
        device,
        queue,
        fmv_pipeline,
        audio_engine,
        fmv_playback,
        meta,
        fmv_playback.video_source,
        audio_pack_source,
    );
    if let Some(ref s) = session {
        fmv_viewer.configure_stream_meta(
            s.header.width,
            s.header.height,
            s.header.frame_count,
            s.header.fps(),
        );
    }
    session
}

pub(crate) struct FmvRoomController;

impl RoomController for FmvRoomController {
    fn handle_key_input(state: &mut AppState, key_code: KeyCode, pressed: bool, _repeat: bool) {
        if !pressed {
            return;
        }
        match key_code {
            KeyCode::Escape | KeyCode::Backspace => {
                state.exit_room_to_menu(TitlePhase::TestRoomsSelect);
                tracing::info!("Returned from FMV Cutscene Player to Test Rooms menu.");
            }
            KeyCode::KeyN | KeyCode::PageDown | KeyCode::ArrowRight | KeyCode::KeyD => {
                state.fmv_viewer.audio_track = None;
                state.fmv_viewer.next_movie();
                tracing::info!(
                    "[FMV Player] Selected cutscene [{}/{}]: {}",
                    state.fmv_viewer.selected_movie_index + 1,
                    FMV_CATALOG.len(),
                    state.fmv_viewer.current_entry().display_name
                );
            }
            KeyCode::KeyP | KeyCode::PageUp | KeyCode::ArrowLeft | KeyCode::KeyA => {
                state.fmv_viewer.audio_track = None;
                state.fmv_viewer.prev_movie();
                tracing::info!(
                    "[FMV Player] Selected cutscene [{}/{}]: {}",
                    state.fmv_viewer.selected_movie_index + 1,
                    FMV_CATALOG.len(),
                    state.fmv_viewer.current_entry().display_name
                );
            }
            KeyCode::Space => {
                state.fmv_viewer.toggle_pause();
                state.fmv_playback.is_paused = state.fmv_viewer.is_paused;
                if let Some(ref mut engine) = state.audio_engine {
                    engine.set_bgm_paused(state.fmv_viewer.is_paused);
                }
                tracing::info!(
                    "[FMV Player] Playback {}",
                    if state.fmv_viewer.is_paused {
                        "PAUSED"
                    } else {
                        "PLAYING"
                    }
                );
            }
            KeyCode::KeyT => {
                let n = state
                    .fmv_session
                    .as_ref()
                    .map(|x| x.header.audio_tracks.len())
                    .unwrap_or(1)
                    .max(1);
                let cur = state.fmv_viewer.audio_track.unwrap_or(
                    state
                        .fmv_viewer
                        .default_audio_track_for(state.fmv_viewer.current_entry().filename),
                );
                state.fmv_viewer.audio_track = Some((cur + 1) % n);
                state.fmv_viewer.is_paused = false;
                state.fmv_playback.is_paused = false;
                let entry = state.fmv_viewer.current_entry();
                let source_pref = state.fmv_viewer.video_source;
                let audio_pack = state.bgm_manager.audio_pack_source;
                state.fmv_session = open_viewer_fmv_session(
                    &state.render_ctx.device,
                    &state.render_ctx.queue,
                    &state.fmv_pipeline,
                    &mut state.audio_engine,
                    &mut state.fmv_viewer,
                    &mut state.fmv_playback,
                    entry,
                    source_pref,
                    audio_pack,
                );
            }
            KeyCode::KeyU => {
                state.fmv_viewer.sharpen_level = (state.fmv_viewer.sharpen_level + 1) % 4;
                tracing::info!(
                    "[FMV Player] Upscale sharpening level: {}",
                    state.fmv_viewer.sharpen_level
                );
            }
            KeyCode::KeyR => {
                state.fmv_viewer.is_paused = false;
                state.fmv_playback.is_paused = false;
                let entry = state.fmv_viewer.current_entry();
                let source_pref = state.fmv_viewer.video_source;
                let audio_pack = state.bgm_manager.audio_pack_source;
                state.fmv_session = open_viewer_fmv_session(
                    &state.render_ctx.device,
                    &state.render_ctx.queue,
                    &state.fmv_pipeline,
                    &mut state.audio_engine,
                    &mut state.fmv_viewer,
                    &mut state.fmv_playback,
                    entry,
                    source_pref,
                    audio_pack,
                );
                tracing::info!(
                    "[FMV Player] Restarted cutscene: {}",
                    state.fmv_viewer.current_entry().display_name
                );
            }
            KeyCode::KeyH => {
                state.fmv_viewer.toggle_hd_source();
                tracing::info!(
                    "[FMV Player] Switched video source preference: {}",
                    if state.fmv_viewer.prefer_hd_source {
                        "SH2:EE 1080p60 (sh2e/movie/)"
                    } else {
                        "Vanilla PC 30fps (data/movie/)"
                    }
                );
            }
            KeyCode::KeyV => {
                state.fmv_viewer.aspect_mode = state.fmv_viewer.aspect_mode.next();
                tracing::info!(
                    "[FMV Player] Aspect ratio mode: {}",
                    state.fmv_viewer.aspect_mode.label()
                );
            }
            KeyCode::KeyG => {
                state.fmv_viewer.film_grain_enabled = !state.fmv_viewer.film_grain_enabled;
                tracing::info!(
                    "[FMV Player] Film grain over cutscene: {}",
                    state.fmv_viewer.film_grain_enabled
                );
            }
            KeyCode::KeyS => {
                state.fmv_viewer.subtitles_enabled = !state.fmv_viewer.subtitles_enabled;
                tracing::info!(
                    "[FMV Player] Cutscene subtitles: {}",
                    state.fmv_viewer.subtitles_enabled
                );
            }
            KeyCode::Tab => {
                state.fmv_viewer.show_hud = !state.fmv_viewer.show_hud;
            }
            _ => {}
        }
    }

    fn tick_and_render_3d(
        state: &mut AppState,
        _dt: Duration,
        dt_sec: f32,
        aspect: f32,
        grain_pct: u32,
        _is_paused: bool,
        _is_in_game: bool,
    ) {
        let _ = tick_and_render_fmv_frame(state, dt_sec, aspect, grain_pct, true);
    }

    fn render_hud(
        state: &mut AppState,
        encoder: &mut wgpu::CommandEncoder,
        surface_view: &wgpu::TextureView,
    ) {
        state.begin_hud_overlay();

        let white = [235, 235, 235, 255];
        let yellow = [245, 210, 65, 255];
        let cyan = [105, 215, 235, 255];
        let green = [120, 230, 150, 255];
        let muted = [165, 165, 170, 255];

        render_fmv_subtitles(state);

        if let Some(ref session) = state.fmv_session {
            let cur_frame = session.stream.current_frame_index.saturating_sub(1);
            let total_frames = session.header.frame_count.max(1);
            let fps = session.header.fps();
            let cur_sec = (cur_frame as f64) / fps.max(1.0);
            let tot_sec = session.header.duration_secs();

            if state.fmv_viewer.show_hud {
                let total_movies = FMV_CATALOG.len();
                let cur_idx = state.fmv_viewer.selected_movie_index + 1;
                let catalog_desc = FMV_CATALOG
                    .iter()
                    .find(|m| m.id.eq_ignore_ascii_case(session.meta.id))
                    .map(|m| m.description)
                    .unwrap_or("");
                let src_label = if session.stream.path.is_none() {
                    "SYNTHETIC 1080P60 STREAM"
                } else {
                    state.fmv_viewer.video_source.label()
                };
                let play_str = if state.fmv_viewer.is_paused {
                    "PAUSED"
                } else {
                    "PLAYING"
                };

                state.menu_rasterizer.draw_text(
                    "SILENT HILL 2 - 1080P60 FMV CUTSCENE THEATER [SH2-10]",
                    24,
                    18,
                    2,
                    yellow,
                    true,
                );
                state.menu_rasterizer.draw_text(
                    &format!(
                        "CUTSCENE [{}/{}] : {} ({}) - {}",
                        cur_idx,
                        total_movies,
                        session.meta.display_name,
                        session.meta.filename,
                        catalog_desc
                    ),
                    24,
                    46,
                    2,
                    white,
                    true,
                );
                let audio_label = state.fmv_viewer.audio_track_label(
                    session.meta.filename,
                    session.header.audio_tracks.len().max(1),
                );
                let is_vanilla_pc = !session.is_hd_source
                    || session.video_source
                        == crate::rooms::fmv_player::FmvPlaybackSource::VanillaPc;
                let sharpen_owned;
                let sharpen_label: &str = if is_vanilla_pc {
                    "OFF (Vanilla)"
                } else {
                    let level = sh2_core::config::FmvSharpenLevel::from_tier(
                        state.fmv_viewer.sharpen_level,
                    );
                    match level {
                        sh2_core::config::FmvSharpenLevel::Off => "OFF",
                        sh2_core::config::FmvSharpenLevel::Soft => {
                            sharpen_owned = format!("SOFT ({:.2})", level.strength());
                            &sharpen_owned
                        }
                        sh2_core::config::FmvSharpenLevel::Medium => {
                            sharpen_owned = format!("MEDIUM ({:.2})", level.strength());
                            &sharpen_owned
                        }
                        sh2_core::config::FmvSharpenLevel::Strong => {
                            sharpen_owned = format!("STRONG ({:.2})", level.strength());
                            &sharpen_owned
                        }
                    }
                };
                let grain_label = if is_vanilla_pc {
                    "OFF (Vanilla)"
                } else if state.fmv_viewer.film_grain_enabled {
                    "ON"
                } else {
                    "OFF"
                };

                state.menu_rasterizer.draw_text(
                    &format!(
                        "STREAM : {} | {}x{} @ {:.2} FPS | {} | {:05.1}s / {:05.1}s (FRAME {}/{})",
                        src_label,
                        session.header.width,
                        session.header.height,
                        fps,
                        play_str,
                        cur_sec,
                        tot_sec,
                        cur_frame,
                        total_frames
                    ),
                    24,
                    74,
                    1,
                    green,
                    true,
                );
                state.menu_rasterizer.draw_text(
                    &format!("AUDIO  : {}", audio_label),
                    24,
                    92,
                    1,
                    yellow,
                    true,
                );
                let cutscene_map =
                    sh2_audio::cutscene_bgm::find_cutscene_audio_mapping(session.meta.id);
                let bgm_desc = cutscene_map.map(|m| m.description).unwrap_or("None");
                let bgm_file = cutscene_map.and_then(|m| m.bgm_file);
                let bgm_label = state.fmv_viewer.bgm_stream_label(bgm_file, bgm_desc);
                state.menu_rasterizer.draw_text(
                    &format!("MUSIC  : {}", bgm_label),
                    24,
                    108,
                    1,
                    yellow,
                    true,
                );
                state.menu_rasterizer.draw_text(
                    &format!(
                        "ASPECT : {} | CAS SHARPEN : {} | GRAIN : {} | SUBS : {}",
                        state.fmv_viewer.aspect_mode.label(),
                        sharpen_label,
                        grain_label,
                        if state.fmv_viewer.subtitles_enabled {
                            "ON"
                        } else {
                            "OFF"
                        }
                    ),
                    24,
                    126,
                    1,
                    cyan,
                    true,
                );
                state.menu_rasterizer.draw_text(
                    "[N/P or Left/Right] Movie  [Space] Pause  [R] Restart  [H] Source (1080p60/OG-HQ/PC)  [T] Audio Track  [U] Sharpen  [V] Aspect  [G] Grain  [S] Subs  [Tab] HUD  [Esc] Options",
                    24,
                    688,
                    1,
                    muted,
                    true,
                );
            }
        }

        state.finish_hud_overlay(encoder, surface_view);
    }
}
