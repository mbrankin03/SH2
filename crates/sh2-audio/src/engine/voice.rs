//! `.mes`-synchronized dialogue and `voice.afs` cutscene voice streams on [`AudioEngine`].
//!
//! Cutscene BGM ducking (`0.7` for non-exempt `DramaDemo` cutscenes, `0.5` for pause/menus,
//! ramped at `±dt * 0.5`) is owned exclusively by [`crate::BgmManager`] (`SeBgmManager`
//! `SLUS_202.28` `0x00194300` / `sh2pc.exe` `0x00516430`); voice playback does not apply a
//! secondary BGM ducking multiplier (`SH2-167`).

use std::sync::Arc;
use std::time::Duration;

use kira::{
    sound::static_sound::{StaticSoundData, StaticSoundSettings},
    tween::{Easing, Tween},
    Volume,
};
use sh2_assets::{DecodedAdx, DialogueMessage, WavEntry};

use super::{adx_to_frames_48k, wav_entry_to_frames_48k, ActiveDialogue, AudioEngine, AudioError};

impl AudioEngine {
    /// Triggers a dialogue voice clip synchronized with `.mes` subtitles.
    pub fn play_dialogue(
        &mut self,
        voice_adx: &DecodedAdx,
        message: DialogueMessage,
        voice_id: Option<u32>,
    ) -> Result<(), AudioError> {
        self.stop_voice(Duration::from_millis(20));

        let voice_track = self
            .voice_track
            .as_ref()
            .ok_or_else(|| AudioError::InitError("No voice track".into()))?;
        let (play_rate, frames) = adx_to_frames_48k(voice_adx);
        let total_samples = voice_adx.frames.len();
        let duration_secs = total_samples as f64 / voice_adx.header.sample_rate as f64;
        let total_duration = Duration::from_secs_f64(duration_secs);

        // `voice_track` already applies `(self.voice_volume * self.master_volume)`; keep the
        // per-sound gain at unity (`1.0`) so lowering sliders never double-attenuates dialogue (`SH2-188`).
        let settings = StaticSoundSettings::new()
            .output_destination(voice_track)
            .volume(Volume::Amplitude(1.0));

        let sound_data = StaticSoundData {
            sample_rate: play_rate,
            frames: Arc::from(frames),
            settings,
            slice: None,
        };

        let manager = self
            .manager
            .as_mut()
            .ok_or_else(|| AudioError::InitError("No manager".into()))?;
        let handle = manager
            .play(sound_data)
            .map_err(|e| AudioError::PlaybackError(e.to_string()))?;
        self.active_voice_handle = Some(handle);
        self.voice_paused = false;
        self.pending_voice_seek_secs.set(None);

        self.active_dialogue = Some(ActiveDialogue {
            message,
            voice_id,
            total_duration,
            elapsed: Duration::ZERO,
            page_elapsed: Duration::ZERO,
            current_page_index: 0,
            is_finished: false,
        });

        Ok(())
    }

    /// Plays a decoded cutscene voice stream (`WavEntry` from `voice.afs` entry `stream_no - 60000`
    /// per `sh2pc.exe` `FUN_00514b40` `0x00514b40` / `DramaDemoMain` `0x004a2110`, e.g. `60117 -> 117`
    /// for `first_toilet` at `sh2pc.exe` `0x008e7ed0`) on the dedicated voice track (`SH2-63`, `SH2-167`, `SH2-188`).
    ///
    /// BGM ducking during cutscenes is handled solely by [`crate::BgmManager`] (`0.7` `DramaDemo`,
    /// with `first_toilet` `demo_no == 1` exempt at `1.0` per `SeBgmManager` `0x00194300` / `0x00516430`).
    /// Output volume scaling (`voice_volume * master_volume`) is applied once on `voice_track`.
    pub fn play_cutscene_voice(&mut self, wav: &WavEntry) -> Result<(), AudioError> {
        self.play_cutscene_voice_at(wav, 0.0)
    }

    /// Plays a decoded cutscene voice stream (`WavEntry` from `voice.afs`) starting at `start_secs`
    /// seconds into the clip (`SH2-63`, `SH2-89`).
    ///
    /// If `start_secs` is at or beyond the clip duration, any active voice stream is stopped and
    /// `Ok(())` is returned without playing trailing silence.
    pub fn play_cutscene_voice_at(
        &mut self,
        wav: &WavEntry,
        start_secs: f64,
    ) -> Result<(), AudioError> {
        self.stop_voice(Duration::from_millis(20));

        let voice_track = self
            .voice_track
            .as_ref()
            .ok_or_else(|| AudioError::InitError("No voice track".into()))?;
        let (play_rate, frames) = wav_entry_to_frames_48k(wav);
        let start_secs = start_secs.max(0.0);
        let duration_secs = frames.len() as f64 / play_rate.max(1) as f64;
        if start_secs >= duration_secs {
            return Ok(());
        }

        // `voice_track` already applies `(self.voice_volume * self.master_volume)`; keep the
        // per-sound gain at unity (`1.0`) so lowering sliders never double-attenuates dialogue (`SH2-188`).
        let mut settings = StaticSoundSettings::new()
            .output_destination(voice_track)
            .volume(Volume::Amplitude(1.0));
        if start_secs > 0.0 {
            settings = settings.start_position(kira::sound::PlaybackPosition::Seconds(start_secs));
        }

        let sound_data = StaticSoundData {
            sample_rate: play_rate,
            frames: Arc::from(frames),
            settings,
            slice: None,
        };

        let manager = self
            .manager
            .as_mut()
            .ok_or_else(|| AudioError::InitError("No manager".into()))?;
        let handle = manager
            .play(sound_data)
            .map_err(|e| AudioError::PlaybackError(e.to_string()))?;
        self.active_voice_handle = Some(handle);
        self.voice_paused = false;
        self.pending_voice_seek_secs.set(None);
        Ok(())
    }

    /// Seeks the currently active (playing or paused) cutscene/dialogue voice stream to
    /// `position_secs` seconds (`SH2-89`).
    ///
    /// Returns `true` if an active `StaticSoundHandle` accepted the seek command, or `false` if no
    /// live voice handle exists (e.g. voice has not started yet or already stopped).
    pub fn seek_voice(&mut self, position_secs: f64) -> bool {
        if let Some(ref mut handle) = self.active_voice_handle {
            if !matches!(
                handle.state(),
                kira::sound::PlaybackState::Stopped | kira::sound::PlaybackState::Stopping
            ) {
                let target = position_secs.max(0.0);
                handle.seek_to(target);
                self.pending_voice_seek_secs.set(Some(target));
                return true;
            }
        }
        false
    }

    /// Stops any currently playing voice stream (`SeCall(0x3F4)` on cutscene skip).
    pub fn stop_voice(&mut self, fade_out: Duration) {
        if let Some(mut handle) = self.active_voice_handle.take() {
            handle.stop(Tween {
                duration: fade_out,
                easing: Easing::Linear,
                ..Default::default()
            });
        }
        self.voice_paused = false;
        self.pending_voice_seek_secs.set(None);
        self.active_dialogue = None;
    }

    /// Idempotently pauses the active cutscene/dialogue voice stream (e.g., when Bug Reporter,
    /// Dev Console, or Pause Menu opens during a `DramaDemo` cutscene, `SH2-242`).
    pub fn pause_voice(&mut self) {
        if let Some(ref mut handle) = self.active_voice_handle {
            if !self.voice_paused
                && !matches!(
                    handle.state(),
                    kira::sound::PlaybackState::Stopped | kira::sound::PlaybackState::Stopping
                )
            {
                handle.pause(Tween::default());
                self.voice_paused = true;
            }
        }
    }

    /// Idempotently resumes a paused cutscene/dialogue voice stream from its exact paused timestamp
    /// (`SH2-242`).
    pub fn resume_voice(&mut self) {
        if let Some(ref mut handle) = self.active_voice_handle {
            if self.voice_paused {
                handle.resume(Tween::default());
                self.voice_paused = false;
            }
        } else {
            self.voice_paused = false;
        }
    }

    /// Returns whether an active voice stream is currently paused (`SH2-242`).
    pub fn is_voice_paused(&self) -> bool {
        self.active_voice_handle.is_some() && self.voice_paused
    }

    /// Returns whether a voice stream is currently actively playing (and not paused).
    pub fn is_voice_playing(&self) -> bool {
        !self.voice_paused
            && self
                .active_voice_handle
                .as_ref()
                .is_some_and(|h| h.state() == kira::sound::PlaybackState::Playing)
    }

    /// Returns the current playback position in seconds of the active cutscene voice stream, if
    /// playing and not paused (`SH2-63`, `SH2-242`).
    pub fn voice_playback_position_secs(&self) -> Option<f32> {
        if self.voice_paused {
            return None;
        }
        let handle = self.active_voice_handle.as_ref().filter(|h| {
            !matches!(
                h.state(),
                kira::sound::PlaybackState::Stopped | kira::sound::PlaybackState::Stopping
            )
        })?;
        let pos = handle.position();
        if let Some(target) = self.pending_voice_seek_secs.get() {
            // Suppress stale pre-seek audio-thread timestamps until Kira commits `seek_to`.
            if (pos - target).abs() > 0.25 {
                return None;
            }
            self.pending_voice_seek_secs.set(None);
        }
        Some(pos as f32)
    }

    /// Per-frame update step: advances active dialogue subtitle triggers while voice is unpaused.
    pub fn update(&mut self, dt: Duration) {
        if self.is_voice_paused() {
            return;
        }
        if let Some(ref mut dialogue) = self.active_dialogue {
            dialogue.update(dt);
        }

        if let Some(ref dialogue) = self.active_dialogue {
            if dialogue.is_finished {
                self.active_dialogue = None;
            }
        }
    }

    /// Returns the currently active dialogue and subtitle text, if playing.
    pub fn active_dialogue(&self) -> Option<&ActiveDialogue> {
        self.active_dialogue.as_ref()
    }

    /// Manually advances the active dialogue to the next `.mes` page (`SLUS_202.28`
    /// `fontPushButton` `0x001b9900`) and clears `active_dialogue` if the final page completes.
    pub fn advance_dialogue_page(&mut self) {
        if let Some(ref mut dialogue) = self.active_dialogue {
            dialogue.advance_page();
        }
        if self
            .active_dialogue
            .as_ref()
            .is_some_and(|dialogue| dialogue.is_finished)
        {
            self.active_dialogue = None;
        }
    }
}
