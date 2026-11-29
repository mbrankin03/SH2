//! Runtime Bink/MP4 FMV playback engine shared by Campaign cutscenes, Title Attract Mode,
//! and (when `dev-tools` is enabled) the FMV Cutscene Theater room (`SH2-10`, `SH2-150`).

use std::path::PathBuf;
use std::time::Duration;

use crate::state::AppState;
use sh2_assets::formats::bink::{BinkAudioStream, BinkHeader, BinkVideoStream};
use sh2_audio::AudioEngine;
use sh2_renderer::{FmvUniforms, FmvVideoPipeline, GpuYuvVideoSurface};

/// Concrete FMV source tier resolved from [`sh2_core::FmvCutsceneSource`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum FmvPlaybackSource {
    Upscaled4kMp4,
    #[default]
    Enhanced1080p60,
    OgHqPs2Masters,
    VanillaPc,
}

impl FmvPlaybackSource {
    /// Resolves [`sh2_core::FmvCutsceneSource`] into a concrete [`FmvPlaybackSource`].
    #[must_use]
    pub(crate) fn from_config(pref: sh2_core::FmvCutsceneSource, has_4k_vsr_pack: bool) -> Self {
        match pref {
            sh2_core::FmvCutsceneSource::Auto => {
                if has_4k_vsr_pack {
                    Self::Upscaled4kMp4
                } else {
                    Self::Enhanced1080p60
                }
            }
            sh2_core::FmvCutsceneSource::Upscaled4kMp4 => Self::Upscaled4kMp4,
            sh2_core::FmvCutsceneSource::Enhanced1080p60 => Self::Enhanced1080p60,
            sh2_core::FmvCutsceneSource::OgHqPs2Masters => Self::OgHqPs2Masters,
            sh2_core::FmvCutsceneSource::VanillaPc => Self::VanillaPc,
        }
    }

    #[cfg(feature = "dev-tools")]
    #[must_use]
    pub(crate) fn from_debug_source(src: sh2_debug::FmvVideoSource) -> Self {
        match src {
            sh2_debug::FmvVideoSource::Upscaled4kMp4 => Self::Upscaled4kMp4,
            sh2_debug::FmvVideoSource::Enhanced1080p60 => Self::Enhanced1080p60,
            sh2_debug::FmvVideoSource::OgHqPs2Masters => Self::OgHqPs2Masters,
            sh2_debug::FmvVideoSource::VanillaPc => Self::VanillaPc,
        }
    }

    #[cfg(feature = "dev-tools")]
    #[must_use]
    pub(crate) fn to_debug_source(self) -> sh2_debug::FmvVideoSource {
        match self {
            Self::Upscaled4kMp4 => sh2_debug::FmvVideoSource::Upscaled4kMp4,
            Self::Enhanced1080p60 => sh2_debug::FmvVideoSource::Enhanced1080p60,
            Self::OgHqPs2Masters => sh2_debug::FmvVideoSource::OgHqPs2Masters,
            Self::VanillaPc => sh2_debug::FmvVideoSource::VanillaPc,
        }
    }
}

/// Lightweight metadata identifying a retail `.bik` FMV stream.
#[derive(Debug, Clone, Copy)]
pub(crate) struct FmvStreamMeta {
    pub id: &'static str,
    pub filename: &'static str,
    pub display_name: &'static str,
}

const RETAIL_FMV_TABLE: &[FmvStreamMeta] = &[
    FmvStreamMeta {
        id: "open",
        filename: "open.bik",
        display_name: "Opening Attract Montage (open.bik)",
    },
    FmvStreamMeta {
        id: "toilet",
        filename: "toilet.bik",
        display_name: "Prologue: Observation Deck Restroom Mirror (toilet.bik)",
    },
    FmvStreamMeta {
        id: "flash",
        filename: "flash.bik",
        display_name: "Mary's Silent Flashback (flash.bik)",
    },
    FmvStreamMeta {
        id: "hakaba",
        filename: "hakaba.bik",
        display_name: "Toluca Graveyard: Meeting Angela (hakaba.bik)",
    },
    FmvStreamMeta {
        id: "gero",
        filename: "gero.bik",
        display_name: "Wood Side Apartments: Meeting Eddie (gero.bik)",
    },
    FmvStreamMeta {
        id: "hei",
        filename: "hei.bik",
        display_name: "Blue Creek Apartments: Laura on the Wall (hei.bik)",
    },
    FmvStreamMeta {
        id: "knife",
        filename: "knife.bik",
        display_name: "Blue Creek Room 109: Angela's Mirror (knife.bik)",
    },
    FmvStreamMeta {
        id: "deai",
        filename: "deai.bik",
        display_name: "Rosewater Park: Meeting Maria (deai.bik)",
    },
    FmvStreamMeta {
        id: "saikai",
        filename: "saikai.bik",
        display_name: "Brookhaven Basement: Reunion with Maria (saikai.bik)",
    },
    FmvStreamMeta {
        id: "rouya",
        filename: "rouya.bik",
        display_name: "Labyrinth Cell: Maria Behind Bars (rouya.bik)",
    },
    FmvStreamMeta {
        id: "korosu_a",
        filename: "korosu_a.bik",
        display_name: "Hospital Corridor: Pyramid Head Pursuit (korosu_a.bik)",
    },
    FmvStreamMeta {
        id: "korosu_b",
        filename: "korosu_b.bik",
        display_name: "Hospital Elevator: Maria's Death (korosu_b.bik)",
    },
    FmvStreamMeta {
        id: "murder",
        filename: "murder.bik",
        display_name: "Lakeview Hotel Room 312: The Videotape (murder.bik)",
    },
    FmvStreamMeta {
        id: "end",
        filename: "end.bik",
        display_name: "Ending: Leave / Maria (end.bik)",
    },
    FmvStreamMeta {
        id: "water",
        filename: "water.bik",
        display_name: "Ending: In Water (water.bik)",
    },
    FmvStreamMeta {
        id: "end_dog",
        filename: "end_dog.bik",
        display_name: "Ending: Dog (end_dog.bik)",
    },
    FmvStreamMeta {
        id: "end_wish",
        filename: "end_wish.bik",
        display_name: "Born From a Wish Ending (end_wish.bik)",
    },
    FmvStreamMeta {
        id: "credits",
        filename: "credits.bik",
        display_name: "End Credits (credits.bik)",
    },
    FmvStreamMeta {
        id: "sh2e3",
        filename: "sh2e3.bik",
        display_name: "Silent Hill 2 E3 Trailer (sh2e3.bik)",
    },
    FmvStreamMeta {
        id: "sh3e3",
        filename: "sh3e3.bik",
        display_name: "Silent Hill 3 E3 Trailer (sh3e3.bik)",
    },
    FmvStreamMeta {
        id: "sh3tgs",
        filename: "sh3tgs.bik",
        display_name: "Silent Hill 3 TGS Trailer (sh3tgs.bik)",
    },
];

/// Resolves a retail FMV movie stem (e.g. `"open"`, `"toilet"`, `"murder"`) to its [`FmvStreamMeta`].
#[must_use]
pub(crate) fn lookup_retail_fmv_meta(movie_id: &str) -> Option<FmvStreamMeta> {
    RETAIL_FMV_TABLE
        .iter()
        .copied()
        .find(|m| m.id.eq_ignore_ascii_case(movie_id))
}

/// Runtime FMV playback configuration and active stream metadata (unconditional across shipping and dev builds).
#[derive(Debug, Clone)]
pub(crate) struct FmvPlaybackState {
    pub video_source: FmvPlaybackSource,
    pub audio_track: Option<usize>,
    pub enable_restored_cut_audio: bool,
    pub is_paused: bool,
    #[cfg_attr(feature = "dev-tools", allow(dead_code))]
    pub film_grain_enabled: bool,
    #[cfg_attr(feature = "dev-tools", allow(dead_code))]
    pub sharpen_level: u8,
    #[cfg_attr(feature = "dev-tools", allow(dead_code))]
    pub subtitles_enabled: bool,
    pub video_width: u32,
    pub video_height: u32,
}

impl Default for FmvPlaybackState {
    fn default() -> Self {
        Self {
            video_source: FmvPlaybackSource::Enhanced1080p60,
            audio_track: None,
            enable_restored_cut_audio: true,
            is_paused: false,
            film_grain_enabled: true,
            sharpen_level: 1,
            subtitles_enabled: true,
            video_width: 1920,
            video_height: 1080,
        }
    }
}

impl FmvPlaybackState {
    /// Returns the default Bink audio track index for `filename`, honoring restored cut audio for `murder.bik`.
    #[must_use]
    pub(crate) fn default_audio_track_for(&self, filename: &str) -> usize {
        if filename.eq_ignore_ascii_case("open.bik") {
            1
        } else if filename.eq_ignore_ascii_case("murder.bik") {
            usize::from(self.enable_restored_cut_audio)
        } else {
            0
        }
    }

    /// Computes `(uv_y_offset, uv_y_scale, target_video_aspect)` for default 16:9 widescreen framing.
    #[cfg_attr(feature = "dev-tools", allow(dead_code))]
    #[must_use]
    pub(crate) fn compute_uv_crop_and_aspect(&self) -> (f32, f32, f32) {
        if self.video_width == 1920 && self.video_height == 1230 {
            (75.0 / 1230.0, 1080.0 / 1230.0, 16.0 / 9.0)
        } else {
            (0.0, 1.0, 16.0 / 9.0)
        }
    }
}

/// Active decoded FMV movie stream, GPU planar YUV surface, and metadata.
pub(crate) struct ActiveFmvSession {
    pub meta: FmvStreamMeta,
    pub header: BinkHeader,
    pub stream: BinkVideoStream,
    pub gpu_surface: GpuYuvVideoSurface,
    #[allow(dead_code)]
    pub is_hd_source: bool,
    pub frame_accumulator_sec: f32,
    /// Source path and audio track index so theater loops/restarts can re-open the stream (`SH2-180`).
    pub audio_source: Option<(PathBuf, usize)>,
    /// Cutscene paired background music `(path, is_aix, retail_volume, fade)` to re-open on restart (`SH2-180`).
    pub bgm_stream: Option<(PathBuf, bool, f32, Duration)>,
}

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
            for base in &base_roots {
                let sh2e_cand = PathBuf::from(base).join("sh2e/movie").join(meta.filename);
                if sh2e_cand.exists() {
                    chosen_path = Some((sh2e_cand, true));
                    break;
                }
            }
        }
        FmvPlaybackSource::VanillaPc => {
            for base in &base_roots {
                let data_cand = PathBuf::from(base).join("data/movie").join(meta.filename);
                if data_cand.exists() {
                    chosen_path = Some((data_cand, false));
                    break;
                }
            }
        }
    }

    if chosen_path.is_none() {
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
    if chosen_path.is_none() {
        for dir in &og_hq_roots {
            let cand = PathBuf::from(dir).join(meta.filename);
            if cand.exists() {
                chosen_path = Some((cand, true));
                break;
            }
        }
    }
    if chosen_path.is_none() {
        for base in &base_roots {
            let sh2e_cand = PathBuf::from(base).join("sh2e/movie").join(meta.filename);
            if sh2e_cand.exists() {
                chosen_path = Some((sh2e_cand, true));
                break;
            }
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

/// Clears `state.render_ctx.ldr_output_view` to opaque black (`pssDispClear` `SLUS_202.28`
/// `0x00289ce0` / `sh2pc.exe` D3D8 clear after `_BinkClose_4`) so EOF never leaves a 1-frame
/// stale image flash (`SH2-150`).
pub(crate) fn clear_ldr_output_black(state: &AppState) {
    let mut encoder =
        state
            .render_ctx
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("FMV Black Clear Encoder"),
            });
    {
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
    }
    state
        .render_ctx
        .queue
        .submit(std::iter::once(encoder.finish()));
}

/// Smoothly fades out active FMV `.bik`/`.mp4` audio over `duration` during a skip fade-out
/// (`SH2-150`). Leaves stage BGM managed by `SeBgmManager` (`SLUS_202.28` `movie_main.c:141-143`).
pub(crate) fn fade_out_fmv_audio(state: &mut AppState, duration: Duration) {
    if let Some(ref mut engine) = state.audio_engine {
        engine.stop_fmv_audio(duration);
    }
}

/// Stops any active FMV session and its `.bik`/`.mp4` audio, optionally stopping FMV-started BGM.
pub(crate) fn stop_active_fmv_session_with_bgm_policy(state: &mut AppState, stop_bgm: bool) {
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
    #[cfg(feature = "dev-tools")]
    let is_paused = state.fmv_viewer.is_paused || state.fmv_playback.is_paused;
    #[cfg(not(feature = "dev-tools"))]
    let is_paused = state.fmv_playback.is_paused;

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

            let mut fmv_encoder =
                state
                    .render_ctx
                    .device
                    .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                        label: Some("FMV Render Encoder"),
                    });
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

    if finished_eof {
        clear_ldr_output_black(state);
        let stop_bgm = state.campaign_orchestrator.is_none();
        stop_active_fmv_session_with_bgm_policy(state, stop_bgm);
    }

    finished_eof
}

/// Draws synchronized FMV subtitles onto `state.menu_rasterizer` when `subtitles_enabled` is true.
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
    if let Some(sub_line) = sh2_assets::formats::bink::active_subtitle_text(
        session.meta.id,
        &session.header,
        cur_frame,
        movie_path,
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
