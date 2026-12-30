//! Runtime Bink/MP4 FMV playback engine shared by Campaign cutscenes, Title Attract Mode,
//! and (when `dev-tools` is enabled) the FMV Cutscene Theater room (`SH2-10`, `SH2-150`).

mod catalog;
mod open;
mod playback;

use std::path::PathBuf;
use std::time::Duration;

use sh2_assets::formats::bink::{BinkHeader, BinkVideoStream};
use sh2_renderer::GpuYuvVideoSurface;

pub(crate) use catalog::{lookup_retail_fmv_meta, FmvStreamMeta};
pub(crate) use open::open_fmv_session;
pub(crate) use playback::{
    active_fmv_subtitle_text, clear_ldr_output_black, fade_out_fmv_audio, render_fmv_subtitles,
    stop_active_fmv_session, stop_active_fmv_session_with_bgm_policy, tick_and_render_fmv_frame,
};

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

/// Runtime FMV playback configuration and active stream metadata (unconditional across shipping and dev builds).
#[derive(Debug, Clone)]
pub(crate) struct FmvPlaybackState {
    pub video_source: FmvPlaybackSource,
    pub audio_track: Option<usize>,
    pub enable_restored_cut_audio: bool,
    pub is_paused: bool,
    pub film_grain_enabled: bool,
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
            // Match `EnhancedPreset::Ps2Authentic` / `VideoOptions::default()` (1:1 PS2/PC parity).
            film_grain_enabled: false,
            sharpen_level: 0,
            subtitles_enabled: true,
            video_width: 1920,
            video_height: 1080,
        }
    }
}

impl FmvPlaybackState {
    /// Synchronizes runtime FMV settings from committed [`sh2_core::config::AppConfig`].
    pub(crate) fn sync_from_config(
        &mut self,
        cfg: &sh2_core::config::AppConfig,
        video_source: FmvPlaybackSource,
    ) {
        self.video_source = video_source;
        self.subtitles_enabled = cfg.game.subtitles;
        self.enable_restored_cut_audio = cfg.audio.enable_restored_cut_audio;
        self.film_grain_enabled = cfg.video.fmv_film_grain_enabled;
        self.sharpen_level = cfg.video.fmv_sharpen_level.tier();
    }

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
    pub video_source: FmvPlaybackSource,
    #[allow(dead_code)]
    pub is_hd_source: bool,
    pub fallback_clock_sec: f64,
    /// Source path and audio track index so theater loops/restarts can re-open the stream (`SH2-180`).
    pub audio_source: Option<(PathBuf, usize)>,
    /// Cutscene paired background music `(path, is_aix, retail_volume, fade)` to re-open on restart (`SH2-180`).
    pub bgm_stream: Option<(PathBuf, bool, f32, Duration)>,
}
