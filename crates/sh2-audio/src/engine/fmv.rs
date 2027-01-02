//! Streaming and static `.bik` FMV cutscene audio playback methods on [`AudioEngine`].

use std::sync::Arc;
use std::time::Duration;

use kira::{
    sound::{
        static_sound::{StaticSoundData, StaticSoundSettings},
        PlaybackState,
    },
    tween::{Easing, Tween},
    Volume,
};
use sh2_assets::BinkAudioStream;

use crate::streaming::StreamingFmvSoundData;

use super::{set_static_handle_paused_idempotent, AudioEngine, AudioError};

impl AudioEngine {
    /// Returns whether FMV cutscene audio is currently actively playing.
    pub fn is_fmv_audio_playing(&self) -> bool {
        self.active_fmv_stream
            .as_ref()
            .is_some_and(|h| !h.is_finished())
            || self.active_fmv_handle.is_some()
    }

    /// Returns elapsed playback time in seconds for the active FMV audio stream, or `None` once
    /// playback finishes or when no stream is active.
    ///
    /// Aligns with `SLUS_202.28` `MovieMain` (`0x002877b0`), `readMpeg` (`0x0028b130`),
    /// `pssMpegPlayStart` (`0x0028b540`), `audioDecIsPreset` (`0x00288130`), `audioDecPause`
    /// (`0x00287d80`), `vblankHandler` (`0x00289dd0`), and `sh2pc.exe` `FUN_0043dd10`
    /// (`0x0043dd10`, `sh2pc_00430000.c:7750, 7786, 7791`) calling `_BinkWait@4` (`0x0056fc76`,
    /// IAT `0x024a6bd0`) and `_BinkDoFrame@4` (`0x0056fc70`, IAT `0x024a6bcc`).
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

        // `fmv_track` applies live `bgm_volume * master_volume` scaling (`SH2-544`).
        let effective_vol = volume.max(0.0);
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

    /// Plays decoded 16-bit signed little-endian stereo PCM audio for an FMV cutscene on the
    /// dedicated FMV track.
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
        // `fmv_track` applies live `bgm_volume * master_volume` scaling (`SH2-544`).
        let settings = StaticSoundSettings::new()
            .output_destination(fmv_track)
            .volume(Volume::Amplitude(volume.max(0.0) as f64));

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
