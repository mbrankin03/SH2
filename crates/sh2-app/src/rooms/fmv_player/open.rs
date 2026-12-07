//! FMV `.bik`/`.mp4` file resolution, audio/BGM stream setup, and GPU surface allocation.

use std::path::PathBuf;
use std::time::Duration;

use sh2_assets::formats::bink::{BinkAudioStream, BinkHeader, BinkVideoStream};
use sh2_audio::AudioEngine;
use sh2_renderer::FmvVideoPipeline;

use super::{ActiveFmvSession, FmvPlaybackSource, FmvPlaybackState, FmvStreamMeta};

/// Locate and open a `.bik`/`.mp4` movie stream for the requested [`FmvStreamMeta`] and source preference.
#[allow(clippy::too_many_arguments)]
pub(crate) fn open_fmv_session(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    fmv_pipeline: &FmvVideoPipeline,
    audio_engine: &mut Option<AudioEngine>,
    playback: &mut FmvPlaybackState,
    meta: FmvStreamMeta,
    source_pref: FmvPlaybackSource,
    audio_pack_source: sh2_core::AudioPackSource,
) -> Option<ActiveFmvSession> {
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

    let mut fmv_audio_source: Option<(PathBuf, usize)> = None;
    let mut cutscene_bgm_data: Option<(PathBuf, bool, f32, Duration)> = None;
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
                if let Some(ref mut engine) = audio_engine {
                    let default_track = playback.default_audio_track_for(meta.filename);
                    let track = playback.audio_track.unwrap_or(default_track);
                    tracing::info!(
                        "[FMV Player] Audio track {} of {}",
                        track,
                        s.header.audio_tracks.len()
                    );
                    match BinkAudioStream::open(path, &s.header, track) {
                        Ok(audio_stream) if !s.header.audio_tracks.is_empty() => {
                            if let Err(e) = engine.play_fmv_stream(audio_stream, 1.0) {
                                tracing::warn!("[FMV Player] Audio playback warning: {:?}", e);
                            }
                            fmv_audio_source = Some((path.clone(), track));
                        }
                        _ => {
                            engine.stop_fmv_audio(Duration::from_millis(50));
                        }
                    }

                    if let Some(cutscene_map) =
                        sh2_audio::cutscene_bgm::find_cutscene_audio_mapping(meta.id)
                    {
                        match cutscene_map.bgm_action {
                            sh2_audio::cutscene_bgm::CutsceneBgmAction::StartNew => {
                                if let Some(rel_bgm) = cutscene_map.bgm_file {
                                    let mut resolved_bgm: Option<PathBuf> = None;
                                    for base in &base_roots {
                                        if let Some(p) =
                                            sh2_audio::cutscene_bgm::resolve_bgm_stream_path_for_source(
                                                base,
                                                rel_bgm,
                                                audio_pack_source,
                                            )
                                        {
                                            resolved_bgm = Some(p);
                                            break;
                                        }
                                    }
                                    if let Some(full_bgm_path) = resolved_bgm {
                                        let is_aix = rel_bgm.ends_with(".aix");
                                        tracing::info!(
                                            "[FMV Player] Streaming cutscene BGM '{}' (vol {:.2}, fade {:?})",
                                            rel_bgm,
                                            cutscene_map.retail_master_volume,
                                            cutscene_map.fade_in
                                        );
                                        if let Err(e) = engine.play_bgm_file_with_fade(
                                            &full_bgm_path,
                                            is_aix,
                                            cutscene_map.retail_master_volume,
                                            cutscene_map.fade_in,
                                        ) {
                                            tracing::warn!(
                                                "[FMV Player] BGM playback warning: {:?}",
                                                e
                                            );
                                        } else {
                                            cutscene_bgm_data = Some((
                                                full_bgm_path,
                                                is_aix,
                                                cutscene_map.retail_master_volume,
                                                cutscene_map.fade_in,
                                            ));
                                        }
                                    }
                                }
                            }
                            sh2_audio::cutscene_bgm::CutsceneBgmAction::KeepActive => {
                                tracing::info!(
                                    "[FMV Player] Cutscene '{}' keeps active ambient BGM (retail parity)",
                                    meta.id
                                );
                            }
                            sh2_audio::cutscene_bgm::CutsceneBgmAction::Silence => {
                                tracing::info!(
                                    "[FMV Player] Cutscene '{}' silences BGM track (self-contained mix)",
                                    meta.id
                                );
                                engine.stop_bgm(cutscene_map.fade_out);
                            }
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
        tracing::info!(
            "[FMV Player] Movie '{}' not found on disk; launching synthetic 1080p60 test stream",
            meta.filename
        );
        if let Some(ref mut engine) = audio_engine {
            engine.stop_bgm(Duration::from_millis(50));
        }
        (
            BinkVideoStream::new_synthetic(synth_header),
            source_pref != FmvPlaybackSource::VanillaPc,
        )
    };

    let header = stream.header.clone();
    playback.video_width = header.width;
    playback.video_height = header.height;
    let gpu_surface = fmv_pipeline.create_video_surface(device, header.width, header.height);

    if let Some(first_frame) = stream.next_frame_ref() {
        fmv_pipeline.upload_frame_ref(queue, &gpu_surface, first_frame);
    }

    Some(ActiveFmvSession {
        meta,
        header,
        stream,
        gpu_surface,
        is_hd_source,
        frame_accumulator_sec: 0.0,
        audio_source: fmv_audio_source,
        bgm_stream: cutscene_bgm_data,
    })
}
