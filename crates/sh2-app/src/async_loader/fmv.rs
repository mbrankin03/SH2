//! Non-blocking background FMV open (`ffprobe` + `ffmpeg` cold-start + frame 0 decode) (`SH2-219`).

use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver};
use std::time::Duration;

use sh2_assets::formats::bink::{BinkAudioStream, BinkHeader, BinkVideoStream};

use crate::rooms::fmv_player::{
    ActiveFmvSession, FmvPlaybackSource, FmvPlaybackState, FmvStreamMeta,
};
use crate::state::AppState;

/// Pure-CPU/process-open result for an FMV session ready to be bound to a GPU surface and audio
/// engine on the main thread (`SH2-219`).
pub(crate) struct PreparedFmvOpen {
    pub meta: FmvStreamMeta,
    pub stream: BinkVideoStream,
    pub is_hd_source: bool,
    pub audio_stream: Option<BinkAudioStream>,
    pub fmv_audio_source: Option<(PathBuf, usize)>,
    pub cutscene_bgm_start: Option<(PathBuf, bool, f32, Duration)>,
    pub cutscene_bgm_silence: Option<Duration>,
    pub stop_bgm_fallback: bool,
}

/// Handle to an in-flight background FMV open job.
pub(crate) struct PendingFmvOpen {
    pub generation: u64,
    pub rx: Receiver<PreparedFmvOpen>,
}

/// Spawns a background worker thread that resolves the FMV file path, runs `ffprobe`/`ffmpeg`
/// cold-start for video & audio, and decodes frame 0 without blocking `RedrawRequested` (`SH2-219`).
pub(crate) fn spawn_fmv_open(
    generation: u64,
    meta: FmvStreamMeta,
    source_pref: FmvPlaybackSource,
    audio_pack_source: sh2_core::AudioPackSource,
    audio_track_override: Option<usize>,
    default_audio_track: usize,
) -> PendingFmvOpen {
    let (tx, rx) = mpsc::channel();
    let _ = std::thread::Builder::new()
        .name(format!("sh2-fmv-open-{}", meta.id))
        .spawn(move || {
            let prepared = prepare_fmv_open_cpu(
                meta,
                source_pref,
                audio_pack_source,
                audio_track_override,
                default_audio_track,
            );
            let _ = tx.send(prepared);
        });
    PendingFmvOpen { generation, rx }
}

fn prepare_fmv_open_cpu(
    meta: FmvStreamMeta,
    source_pref: FmvPlaybackSource,
    audio_pack_source: sh2_core::AudioPackSource,
    audio_track_override: Option<usize>,
    default_audio_track: usize,
) -> PreparedFmvOpen {
    let resolver = sh2_assets::AssetPathResolver::resolve();
    let mut upscaled_mp4_roots: Vec<PathBuf> = Vec::new();
    if let Some(vsr_dir) = resolver.resolve_4k_vsr_fmv_dir() {
        upscaled_mp4_roots.push(vsr_dir);
    }
    for cand in sh2_assets::AssetPathResolver::DEFAULT_VSR_OUTPUT_PATHS {
        upscaled_mp4_roots.push(PathBuf::from(cand));
    }
    upscaled_mp4_roots.push(PathBuf::from("movie"));
    upscaled_mp4_roots.push(PathBuf::from("sh2e/movie"));

    let base_roots = [
        resolver.game_root.to_string_lossy().to_string(),
        "Silent-Hill-2-Restless-Dreams_Win_EN_Full-Rip/Silent Hill 2".to_string(),
    ];
    let og_hq_roots = ["sh2_enhanced_edition_og_hq_fmvs-50-1-0-1770228966/movie"];
    let mp4_cands = [
        format!("{}_4k_master.mp4", meta.id),
        format!("{}.mp4", meta.id),
    ];

    let mut chosen_path: Option<(PathBuf, bool)> = None;
    // Honor SH2:EE team credits (`sh2e/movie/credits.bik`, 145.4 s) ahead of any upscaled
    // vanilla 93 s `credits.bik` whenever SH2:EE is installed and not in Vanilla PC mode (`SH2-256`).
    if meta.filename.eq_ignore_ascii_case("credits.bik")
        && source_pref != FmvPlaybackSource::VanillaPc
    {
        if let Some((path, sh2_assets::MovieResolutionSource::Sh2eeOverride)) =
            resolver.resolve_credits_bik(true)
        {
            chosen_path = Some((path, true));
        }
    }
    if chosen_path.is_none() {
        match source_pref {
            FmvPlaybackSource::Upscaled4kMp4 => {
                for dir in &upscaled_mp4_roots {
                    for mp4_name in &mp4_cands {
                        let cand = dir.join(mp4_name);
                        if cand.exists() {
                            chosen_path = Some((cand, true));
                            break;
                        }
                    }
                    if chosen_path.is_some() {
                        break;
                    }
                }
            }
            FmvPlaybackSource::OgHqPs2Masters => {
                for dir in &og_hq_roots {
                    let cand = PathBuf::from(dir).join(meta.filename);
                    if cand.exists() {
                        chosen_path = Some((cand, true));
                        break;
                    }
                }
            }
            FmvPlaybackSource::Enhanced1080p60 => {
                if let Some((path, src)) =
                    resolver.resolve_movie_file_with_preference(meta.filename, true)
                {
                    let is_hd = src == sh2_assets::MovieResolutionSource::Sh2eeOverride;
                    chosen_path = Some((path, is_hd));
                }
            }
            FmvPlaybackSource::VanillaPc => {
                if let Some((path, _)) =
                    resolver.resolve_movie_file_with_preference(meta.filename, false)
                {
                    chosen_path = Some((path, false));
                }
            }
        }
    }

    // Strict Vanilla isolation (`SH2-256`): when `VanillaPc` is selected, never fall back
    // to 4K MP4, OG HQ, or `sh2e/movie/` overrides.
    if chosen_path.is_none() && source_pref != FmvPlaybackSource::VanillaPc {
        for dir in &upscaled_mp4_roots {
            for mp4_name in &mp4_cands {
                let cand = dir.join(mp4_name);
                if cand.exists() {
                    chosen_path = Some((cand, true));
                    break;
                }
            }
            if chosen_path.is_some() {
                break;
            }
        }
    }
    if chosen_path.is_none() && source_pref != FmvPlaybackSource::VanillaPc {
        for dir in &og_hq_roots {
            let cand = PathBuf::from(dir).join(meta.filename);
            if cand.exists() {
                chosen_path = Some((cand, true));
                break;
            }
        }
    }
    if chosen_path.is_none() && source_pref != FmvPlaybackSource::VanillaPc {
        if let Some((path, src)) = resolver.resolve_movie_file_with_preference(meta.filename, true)
        {
            let is_hd = src == sh2_assets::MovieResolutionSource::Sh2eeOverride;
            chosen_path = Some((path, is_hd));
        }
    }
    if chosen_path.is_none() {
        for base in &base_roots {
            let data_cand = PathBuf::from(base).join("data/movie").join(meta.filename);
            if data_cand.exists() {
                chosen_path = Some((data_cand, false));
                break;
            }
        }
    }

    let synth_header = BinkHeader {
        magic: *b"BIKi",
        file_size: 1920 * 1080 * 300,
        frame_count: 600,
        largest_frame_size: 65536,
        width: 1920,
        height: 1080,
        fps_num: 2997,
        fps_den: 50,
        video_flags: 0,
        audio_tracks: Vec::new(),
        indexed_frames: 600,
    };

    let mut audio_stream = None;
    let mut fmv_audio_source = None;
    let mut cutscene_bgm_start = None;
    let mut cutscene_bgm_silence = None;
    let mut stop_bgm_fallback = false;

    let (mut stream, is_hd_source) = if let Some((ref path, is_hd)) = chosen_path {
        match BinkVideoStream::open(path) {
            Ok(s) => {
                tracing::info!(
                    "[FMV Player] Opened Bink movie '{}' ({}) -> {}x{} @ {:.2} fps ({} frames, synthetic={})",
                    meta.display_name,
                    path.display(),
                    s.header.width,
                    s.header.height,
                    s.header.fps(),
                    s.header.frame_count,
                    s.path.is_none()
                );
                let track = audio_track_override.unwrap_or(default_audio_track);
                if !s.header.audio_tracks.is_empty() {
                    if let Ok(a_stream) = BinkAudioStream::open(path, &s.header, track) {
                        audio_stream = Some(a_stream);
                        fmv_audio_source = Some((path.clone(), track));
                    }
                }
                if let Some(cutscene_map) =
                    sh2_audio::cutscene_bgm::find_cutscene_audio_mapping(meta.id)
                {
                    match cutscene_map.bgm_action {
                        sh2_audio::cutscene_bgm::CutsceneBgmAction::StartNew => {
                            if let Some(rel_bgm) = cutscene_map.bgm_file {
                                for base in &base_roots {
                                    if let Some(p) =
                                        sh2_audio::cutscene_bgm::resolve_bgm_stream_path_for_source(
                                            base,
                                            rel_bgm,
                                            audio_pack_source,
                                        )
                                    {
                                        cutscene_bgm_start = Some((
                                            p,
                                            rel_bgm.ends_with(".aix"),
                                            cutscene_map.retail_master_volume,
                                            cutscene_map.fade_in,
                                        ));
                                        break;
                                    }
                                }
                            }
                        }
                        sh2_audio::cutscene_bgm::CutsceneBgmAction::KeepActive => {}
                        sh2_audio::cutscene_bgm::CutsceneBgmAction::Silence => {
                            cutscene_bgm_silence = Some(cutscene_map.fade_out);
                        }
                    }
                }
                (s, is_hd)
            }
            Err(e) => {
                tracing::warn!(
                    "[FMV Player] Failed to parse Bink header at {:?}: {:?}; using synthetic 1080p60 stream",
                    path,
                    e
                );
                (
                    BinkVideoStream::new_synthetic(synth_header.clone()),
                    source_pref != FmvPlaybackSource::VanillaPc,
                )
            }
        }
    } else {
        stop_bgm_fallback = true;
        (
            BinkVideoStream::new_synthetic(synth_header),
            source_pref != FmvPlaybackSource::VanillaPc,
        )
    };

    // Decode frame 0 on the worker thread so main-thread upload is non-blocking.
    let _ = stream.next_frame_ref();

    PreparedFmvOpen {
        meta,
        stream,
        is_hd_source,
        audio_stream,
        fmv_audio_source,
        cutscene_bgm_start,
        cutscene_bgm_silence,
        stop_bgm_fallback,
    }
}

/// Finalizes a background-opened FMV on the main thread: allocates the GPU YUV surface, uploads
/// frame 0, and starts Kira audio/BGM streams (`SH2-219`).
pub(crate) fn finalize_fmv_open(prepared: PreparedFmvOpen, state: &mut AppState) {
    let PreparedFmvOpen {
        meta,
        stream,
        is_hd_source,
        audio_stream,
        fmv_audio_source,
        cutscene_bgm_start,
        cutscene_bgm_silence,
        stop_bgm_fallback,
    } = prepared;

    let mut cutscene_bgm_data = None;
    if let Some(ref mut engine) = state.audio_engine {
        if stop_bgm_fallback {
            engine.stop_bgm(Duration::from_millis(50));
        } else {
            if let Some(a_stream) = audio_stream {
                if let Err(e) = engine.play_fmv_stream(a_stream, 1.0) {
                    tracing::warn!("[FMV Player] Audio playback warning: {:?}", e);
                }
            } else {
                engine.stop_fmv_audio(Duration::from_millis(50));
            }
            if let Some((full_bgm_path, is_aix, vol, fade_in)) = cutscene_bgm_start {
                if let Err(e) = engine.play_bgm_file_with_fade(&full_bgm_path, is_aix, vol, fade_in)
                {
                    tracing::warn!("[FMV Player] BGM playback warning: {:?}", e);
                } else {
                    cutscene_bgm_data = Some((full_bgm_path, is_aix, vol, fade_in));
                }
            } else if let Some(fade_out) = cutscene_bgm_silence {
                engine.stop_bgm(fade_out);
            }
        }
    }

    let header = stream.header.clone();
    let playback: &mut FmvPlaybackState = &mut state.fmv_playback;
    playback.video_width = header.width;
    playback.video_height = header.height;
    let gpu_surface = state.fmv_pipeline.create_video_surface(
        &state.render_ctx.device,
        header.width,
        header.height,
    );

    if let Some(first_frame) = stream.current_frame_ref() {
        state
            .fmv_pipeline
            .upload_frame_ref(&state.render_ctx.queue, &gpu_surface, first_frame);
    }

    #[cfg(feature = "dev-tools")]
    {
        if let Some(idx) = sh2_debug::FMV_CATALOG
            .iter()
            .position(|m| m.id.eq_ignore_ascii_case(meta.id))
        {
            state.fmv_viewer.selected_movie_index = idx;
            state.loaded_fmv_movie_idx = idx;
        }
        state.fmv_viewer.audio_track = state.fmv_playback.audio_track;
        state.fmv_viewer.is_paused = false;
        state.fmv_viewer.configure_stream_meta(
            header.width,
            header.height,
            header.frame_count,
            header.fps(),
        );
    }

    state.fmv_session = Some(ActiveFmvSession {
        meta,
        header,
        stream,
        gpu_surface,
        is_hd_source,
        frame_accumulator_sec: 0.0,
        audio_source: fmv_audio_source,
        bgm_stream: cutscene_bgm_data,
    });
    state.last_frame = std::time::Instant::now();
}
