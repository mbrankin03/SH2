//! Single-stream ADX, multi-layer AIX interactive BGM, and `.bik` FMV PCM playback methods on [`AudioEngine`].

use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use kira::{
    sound::{
        static_sound::{StaticSoundData, StaticSoundHandle, StaticSoundSettings},
        EndPosition, PlaybackPosition, PlaybackState, Region,
    },
    tween::{Easing, Tween},
    Volume,
};
use sh2_assets::{AdxStreamDecoder, AixStreamDecoder, BinkAudioStream, DecodedAdx};

use crate::streaming::{StreamingBgmSoundData, StreamingBgmSource, StreamingFmvSoundData};

use super::{adx_to_frames_48k, AudioEngine, AudioError, LoopRegionSamples};

/// Idempotently pauses or resumes a Kira [`StaticSoundHandle`] by inspecting its live
/// [`PlaybackState`] so per-frame modal sync never retriggers pause/resume tweens (`SH2-261`).
pub(crate) fn set_static_handle_paused_idempotent(
    handle: &mut StaticSoundHandle,
    paused: bool,
    tween: Tween,
) {
    if paused {
        if handle.state() == PlaybackState::Playing {
            handle.pause(tween);
        }
    } else if matches!(
        handle.state(),
        PlaybackState::Paused | PlaybackState::Pausing
    ) {
        handle.resume(tween);
    }
}

impl AudioEngine {
    /// Streams a background music or ambient track from a decoded ADX stream.
    pub fn play_bgm(&mut self, adx: &DecodedAdx, volume: f32) -> Result<(), AudioError> {
        self.play_bgm_with_fade(adx, volume, Duration::from_millis(250))
    }

    /// Plays decoded ADX audio stream with explicit master volume scaling and optional fade-in.
    pub fn play_bgm_with_fade(
        &mut self,
        adx: &DecodedAdx,
        master_volume_factor: f32,
        fade_in: Duration,
    ) -> Result<(), AudioError> {
        self.stop_bgm(Duration::from_millis(50));

        let manager = self
            .manager
            .as_mut()
            .ok_or_else(|| AudioError::InitError("No manager".into()))?;
        let bgm_track = self
            .bgm_track
            .as_ref()
            .ok_or_else(|| AudioError::InitError("No bgm track".into()))?;

        let (sample_rate, frames) = adx_to_frames_48k(adx);
        self.output_ringbuffer
            .push_frames(&frames[..frames.len().min(1024)]);

        let target_vol = (master_volume_factor * self.bgm_volume * self.master_volume) as f64;
        let mut settings = StaticSoundSettings::new().output_destination(bgm_track);

        if fade_in.is_zero() {
            settings = settings.volume(Volume::Amplitude(target_vol));
        } else {
            settings = settings.volume(Volume::Amplitude(0.0));
        }

        if adx.header.has_loop {
            if let Some(region) = LoopRegionSamples::from_source_samples(
                adx.header.loop_start_sample,
                adx.header.loop_end_sample,
                adx.header.sample_rate,
                sample_rate,
                frames.len(),
            ) {
                settings = settings.loop_region(region.to_kira_region());
            }
        }

        let sound_data = StaticSoundData {
            sample_rate,
            frames: Arc::from(frames),
            settings,
            slice: None,
        };

        let mut handle = manager
            .play(sound_data)
            .map_err(|e| AudioError::PlaybackError(e.to_string()))?;

        if !fade_in.is_zero() {
            handle.set_volume(
                Volume::Amplitude(target_vol),
                Tween {
                    duration: fade_in,
                    easing: Easing::Linear,
                    ..Default::default()
                },
            );
        }

        if self.bgm_paused {
            handle.pause(Tween::default());
        }
        self.active_bgm_handle = Some(handle);
        Ok(())
    }

    /// Starts synchronized playback of a multi-layer AIX stream (or single-layer ADX stream)
    /// with independent per-layer volume controls (`active_bgm_layers`).
    pub fn play_bgm_layers(
        &mut self,
        layers: &[DecodedAdx],
        initial_gains: &[f32],
        loop_whole_stream: bool,
    ) -> Result<(), AudioError> {
        self.stop_bgm(Duration::from_millis(40));

        let manager = self
            .manager
            .as_mut()
            .ok_or_else(|| AudioError::InitError("No manager".into()))?;
        let bgm_track = self
            .bgm_track
            .as_ref()
            .ok_or_else(|| AudioError::InitError("No bgm track".into()))?;

        let mut handles = Vec::with_capacity(layers.len());
        for (idx, layer) in layers.iter().enumerate() {
            let (sample_rate, frames) = adx_to_frames_48k(layer);
            let gain = initial_gains.get(idx).copied().unwrap_or(0.0).max(0.0);
            let mut settings = StaticSoundSettings::new()
                .output_destination(bgm_track)
                .volume(Volume::Amplitude(gain as f64));

            if layer.header.has_loop
                && layer.header.loop_end_sample > layer.header.loop_start_sample
            {
                if let Some(region) = LoopRegionSamples::from_source_samples(
                    layer.header.loop_start_sample,
                    layer.header.loop_end_sample,
                    layer.header.sample_rate,
                    sample_rate,
                    frames.len(),
                ) {
                    settings = settings.loop_region(region.to_kira_region());
                }
            } else if loop_whole_stream {
                settings = settings.loop_region(Region {
                    start: PlaybackPosition::Seconds(0.0),
                    end: EndPosition::EndOfAudio,
                });
            }

            let sound_data = StaticSoundData {
                sample_rate,
                frames: Arc::from(frames),
                settings,
                slice: None,
            };

            let mut handle = manager
                .play(sound_data)
                .map_err(|e| AudioError::PlaybackError(e.to_string()))?;
            if self.bgm_paused {
                handle.pause(Tween::default());
            }
            handles.push(handle);
        }

        self.active_bgm_layers = handles;
        Ok(())
    }

    /// Starts sample-accurate streaming playback of an incremental ADX or multi-layer AIX source
    /// without materializing the full PCM buffer in RAM (`SH2-180`).
    pub fn play_bgm_stream(
        &mut self,
        source: StreamingBgmSource,
        initial_gains: &[f32],
    ) -> Result<(), AudioError> {
        self.stop_bgm(Duration::from_millis(40));

        let manager = self
            .manager
            .as_mut()
            .ok_or_else(|| AudioError::InitError("No manager".into()))?;
        let bgm_track_id = self
            .bgm_track
            .as_ref()
            .ok_or_else(|| AudioError::InitError("No bgm track".into()))?
            .id();

        let sound_data = StreamingBgmSoundData {
            source,
            initial_gains: initial_gains.to_vec(),
            initial_master_gain: 1.0,
            target_master_gain: 1.0,
            fade_in: Duration::ZERO,
            destination: bgm_track_id,
        };

        let handle = manager
            .play(sound_data)
            .map_err(|e| AudioError::PlaybackError(e.to_string()))?;
        if self.bgm_paused {
            handle.set_paused(true);
        }
        self.active_bgm_stream = Some(handle);
        Ok(())
    }

    /// Streams an `.adx` or `.aix` BGM file directly from disk with master volume scaling and
    /// optional fade-in (`SH2-180`).
    pub fn play_bgm_file_with_fade(
        &mut self,
        path: &Path,
        is_aix: bool,
        master_volume_factor: f32,
        fade_in: Duration,
    ) -> Result<(), AudioError> {
        self.stop_bgm(Duration::from_millis(50));

        let (source, initial_gains) = if is_aix {
            let dec = AixStreamDecoder::open(path).map_err(|e| {
                AudioError::AssetError(format!("Failed to open AIX {}: {e}", path.display()))
            })?;
            let count = dec.layer_count().max(1);
            let weight = 1.0 / (count as f32).sqrt();
            (StreamingBgmSource::Aix(dec), vec![weight; count])
        } else {
            let dec = AdxStreamDecoder::open(path).map_err(|e| {
                AudioError::AssetError(format!("Failed to open ADX {}: {e}", path.display()))
            })?;
            (StreamingBgmSource::Adx(Box::new(dec)), vec![1.0])
        };

        let manager = self
            .manager
            .as_mut()
            .ok_or_else(|| AudioError::InitError("No manager".into()))?;
        let bgm_track_id = self
            .bgm_track
            .as_ref()
            .ok_or_else(|| AudioError::InitError("No bgm track".into()))?
            .id();

        let target_vol = (master_volume_factor * self.bgm_volume * self.master_volume).max(0.0);
        let initial_master = if fade_in.is_zero() { target_vol } else { 0.0 };

        let sound_data = StreamingBgmSoundData {
            source,
            initial_gains,
            initial_master_gain: initial_master,
            target_master_gain: target_vol,
            fade_in,
            destination: bgm_track_id,
        };

        let handle = manager
            .play(sound_data)
            .map_err(|e| AudioError::PlaybackError(e.to_string()))?;
        if self.bgm_paused {
            handle.set_paused(true);
        }
        self.active_bgm_stream = Some(handle);
        Ok(())
    }

    /// Updates the linear amplitude gain (`0.0..=1.0`, relative to the BGM sub-track) of a single
    /// active BGM layer (`layer_idx` in `0..active_bgm_layer_count()`).
    pub fn set_bgm_layer_gain(&mut self, layer_idx: usize, gain: f32, fade_duration: Duration) {
        if let Some(ref stream_handle) = self.active_bgm_stream {
            stream_handle.set_layer_gain(layer_idx, gain.max(0.0), fade_duration);
            return;
        }
        let tween = Tween {
            duration: fade_duration,
            easing: Easing::Linear,
            ..Default::default()
        };
        if let Some(handle) = self.active_bgm_layers.get_mut(layer_idx) {
            handle.set_volume(Volume::Amplitude(gain.max(0.0) as f64), tween);
        } else if layer_idx == 0 {
            if let Some(ref mut handle) = self.active_bgm_handle {
                handle.set_volume(Volume::Amplitude(gain.max(0.0) as f64), tween);
            }
        }
    }

    /// Returns the number of currently active multi-layer BGM tracks.
    pub fn active_bgm_layer_count(&self) -> usize {
        if let Some(ref stream_handle) = self.active_bgm_stream {
            if !stream_handle.is_finished() {
                return stream_handle.layer_count();
            }
        }
        if !self.active_bgm_layers.is_empty() {
            self.active_bgm_layers.len()
        } else if self.active_bgm_handle.is_some() {
            1
        } else {
            0
        }
    }

    /// Returns whether background music is currently actively playing.
    pub fn is_bgm_playing(&self) -> bool {
        self.active_bgm_stream
            .as_ref()
            .is_some_and(|h| !h.is_finished())
            || self.active_bgm_handle.is_some()
            || !self.active_bgm_layers.is_empty()
    }

    /// Returns whether FMV cutscene audio is currently actively playing.
    pub fn is_fmv_audio_playing(&self) -> bool {
        self.active_fmv_stream
            .as_ref()
            .is_some_and(|h| !h.is_finished())
            || self.active_fmv_handle.is_some()
    }

    /// Returns elapsed playback time in seconds for the active FMV audio stream, or `None` once
    /// playback finishes or when no stream is active (`SLUS_202.28` `MovieMain` `0x002877b0` /
    /// `sh2pc.exe` `_BinkWait@4` `0x0056fc76`, IAT `0x024a707a`).
    #[must_use]
    pub fn fmv_audio_elapsed_secs(&self) -> Option<f64> {
        if let Some(ref stream) = self.active_fmv_stream {
            return stream.elapsed_secs();
        }
        self.active_fmv_handle.as_ref().and_then(|h| {
            (!matches!(h.state(), PlaybackState::Stopped | PlaybackState::Stopping))
                .then(|| h.position())
        })
    }

    /// Stops currently playing background music (streaming or static) with a fade out.
    pub fn stop_bgm(&mut self, fade_out: Duration) {
        if let Some(stream_handle) = self.active_bgm_stream.take() {
            stream_handle.stop(fade_out);
        }
        let tween = Tween {
            duration: fade_out,
            easing: Easing::Linear,
            ..Default::default()
        };
        if let Some(mut handle) = self.active_bgm_handle.take() {
            handle.stop(tween);
        }
        for mut handle in self.active_bgm_layers.drain(..) {
            handle.stop(tween);
        }
    }

    /// Stops currently playing FMV cutscene audio stream (streaming or static).
    pub fn stop_fmv_audio(&mut self, fade_out: Duration) {
        if let Some(stream_handle) = self.active_fmv_stream.take() {
            stream_handle.stop(fade_out);
        }
        if let Some(mut handle) = self.active_fmv_handle.take() {
            handle.stop(Tween {
                duration: fade_out,
                easing: Easing::Linear,
                ..Default::default()
            });
        }
    }

    /// Streams FMV cutscene audio directly from a [`BinkAudioStream`] (`ffmpeg` stdout) via a
    /// bounded lock-free ringbuffer without materializing the full PCM track in RAM (`SH2-180`).
    pub fn play_fmv_stream(
        &mut self,
        stream: BinkAudioStream,
        volume: f32,
    ) -> Result<(), AudioError> {
        self.stop_fmv_audio(Duration::from_millis(50));

        let manager = self
            .manager
            .as_mut()
            .ok_or_else(|| AudioError::InitError("No manager".into()))?;
        let fmv_track_id = self
            .fmv_track
            .as_ref()
            .or(self.bgm_track.as_ref())
            .ok_or_else(|| AudioError::InitError("No fmv/bgm track".into()))?
            .id();

        let effective_vol = (volume * self.bgm_volume * self.master_volume).max(0.0);
        let sound_data =
            StreamingFmvSoundData::from_bink_stream(stream, effective_vol, fmv_track_id);

        let handle = manager
            .play(sound_data)
            .map_err(|e| AudioError::PlaybackError(e.to_string()))?;
        if self.bgm_paused {
            handle.set_paused(true);
        }
        self.active_fmv_stream = Some(handle);
        Ok(())
    }

    /// Plays decoded 16-bit signed little-endian stereo PCM audio for an FMV cutscene on the dedicated FMV track.
    pub fn play_fmv_pcm(
        &mut self,
        sample_rate: u32,
        pcm_s16le: &[u8],
        volume: f32,
    ) -> Result<(), AudioError> {
        self.stop_fmv_audio(Duration::from_millis(50));

        let manager = self
            .manager
            .as_mut()
            .ok_or_else(|| AudioError::InitError("No manager".into()))?;
        let fmv_track = self
            .fmv_track
            .as_ref()
            .or(self.bgm_track.as_ref())
            .ok_or_else(|| AudioError::InitError("No fmv/bgm track".into()))?;

        let sample_rate = sample_rate.max(8000);
        let frames: Vec<kira::Frame> = pcm_s16le
            .as_chunks::<4>()
            .0
            .iter()
            .map(|c| {
                let l = i16::from_le_bytes([c[0], c[1]]) as f32 / 32768.0;
                let r = i16::from_le_bytes([c[2], c[3]]) as f32 / 32768.0;
                kira::Frame::new(l, r)
            })
            .collect();
        let settings = StaticSoundSettings::new()
            .output_destination(fmv_track)
            .volume(Volume::Amplitude(
                (volume * self.bgm_volume * self.master_volume) as f64,
            ));

        let sound_data = StaticSoundData {
            sample_rate,
            frames: Arc::from(frames),
            settings,
            slice: None,
        };

        let mut handle = manager
            .play(sound_data)
            .map_err(|e| AudioError::PlaybackError(e.to_string()))?;
        if self.bgm_paused {
            handle.pause(Tween::default());
        }
        self.active_fmv_handle = Some(handle);
        Ok(())
    }

    /// Idempotently pauses or resumes active FMV / BGM audio playback (`SH2-261`).
    ///
    /// Inspects each Kira handle's [`PlaybackState`] before issuing `pause`/`resume` so per-frame
    /// synchronization never retriggers `40 ms` fade tweens, and records `bgm_paused` so any newly
    /// started BGM/FMV stream while paused immediately enters the paused state.
    pub fn set_bgm_paused(&mut self, paused: bool) {
        self.bgm_paused = paused;
        if let Some(ref stream_handle) = self.active_bgm_stream {
            stream_handle.set_paused(paused);
        }
        if let Some(ref fmv_stream) = self.active_fmv_stream {
            fmv_stream.set_paused(paused);
        }
        let tween = Tween {
            duration: Duration::from_millis(40),
            easing: Easing::Linear,
            ..Default::default()
        };
        if let Some(ref mut handle) = self.active_bgm_handle {
            set_static_handle_paused_idempotent(handle, paused, tween);
        }
        for handle in &mut self.active_bgm_layers {
            set_static_handle_paused_idempotent(handle, paused, tween);
        }
        if let Some(ref mut handle) = self.active_fmv_handle {
            set_static_handle_paused_idempotent(handle, paused, tween);
        }
    }

    /// Returns `true` if BGM/FMV playback is currently hard-paused (`SH2-261`).
    #[must_use]
    pub fn is_bgm_paused(&self) -> bool {
        self.bgm_paused
    }

    /// Idempotently pauses or resumes only the active FMV cutscene audio stream (`SH2-242`).
    pub fn set_fmv_audio_paused(&mut self, paused: bool) {
        if let Some(ref fmv_stream) = self.active_fmv_stream {
            fmv_stream.set_paused(paused);
        }
        if let Some(ref mut handle) = self.active_fmv_handle {
            set_static_handle_paused_idempotent(handle, paused, Tween::default());
        }
    }
}
