//! Tracked voice lifecycle, pause/resume, stop-by-ID, `SeAllStop`, and `SeCheck` queries on
//! [`MenuAudioBank`] (`SLUS_202.28` `SeStop` `0x00193a80`; `sh2pc.exe` `FUN_00517c00` `0x00517c00`,
//! `FUN_00517c80` `0x00517c80`, `FUN_00517df0` `0x00517df0`, `FUN_00515f10` `0x00515f10`,
//! `FUN_00515550` `0x00515550`, `SH2-452`).

use std::time::Duration;

use kira::sound::static_sound::StaticSoundHandle;
use kira::sound::PlaybackState;
use kira::tween::{Easing, Tween};

use super::{MenuAudioBank, SE_2D_VOICE_TABLE_CAP};
use crate::engine::set_static_handle_paused_idempotent;

impl MenuAudioBank {
    /// Prunes finished (`PlaybackState::Stopped`) handles from `active_2d_se_handles` and
    /// `active_looping_2d_handles` (`sh2pc.exe` `FUN_00517cd0` `0x00517cd0`).
    pub fn prune_stopped_2d_se_handles(&mut self) {
        self.active_2d_se_handles
            .retain(|_, h| h.state() != PlaybackState::Stopped);
        self.active_looping_2d_handles
            .retain(|_, h| h.state() != PlaybackState::Stopped);
    }

    /// Prunes completed (`PlaybackState::Stopped`) 2D/panned handles and finished 3D spatial voices
    /// so one-shot handles never accumulate across rooms (`SH2-176`).
    pub fn prune_stopped_spatial_handles(&mut self) {
        self.active_spatial_handles
            .retain(|_, h| h.state() != PlaybackState::Stopped);
        self.active_spatial_voices.retain(|_, v| !v.is_finished());
    }

    /// Stops any existing handle for `se_id` in `active_2d_se_handles` or
    /// `active_looping_2d_handles` before re-triggering (`sh2pc.exe` `FUN_00518620` `0x00518620`
    /// -> `FUN_00517c80` `0x00517c80` + vtable `+0x48`).
    pub(super) fn stop_prior_2d_handle_for_restart(&mut self, se_id: u32) {
        let tween = Tween {
            duration: Duration::from_millis(25),
            easing: Easing::Linear,
            ..Default::default()
        };
        if let Some(mut prev) = self.active_2d_se_handles.remove(&se_id) {
            prev.stop(tween);
        }
        if let Some(mut prev) = self.active_looping_2d_handles.remove(&se_id) {
            prev.stop(tween);
        }
    }

    /// Registers a gameplay 2D SE handle in `active_looping_2d_handles` (when `is_looping`) or
    /// `active_2d_se_handles` (when one-shot), enforcing duplicate replacement across both maps
    /// (`FUN_00518620`), the unified 32-slot cap ([`SE_2D_VOICE_TABLE_CAP`], `FUN_00518570`:
    /// `DAT_01d7f350..0x01d7f4d0`), and current pause state.
    pub(super) fn track_2d_se_handle(
        &mut self,
        se_id: u32,
        mut handle: StaticSoundHandle,
        is_looping: bool,
    ) -> bool {
        self.prune_stopped_2d_se_handles();
        self.stop_prior_2d_handle_for_restart(se_id);
        let combined_len = self.active_2d_se_handles.len() + self.active_looping_2d_handles.len();
        if combined_len >= SE_2D_VOICE_TABLE_CAP {
            handle.stop(Tween::default());
            return false;
        }
        if self.spatial_handles_paused {
            handle.pause(Tween::default());
        }
        if is_looping {
            self.active_looping_2d_handles.insert(se_id, handle);
        } else {
            self.active_2d_se_handles.insert(se_id, handle);
        }
        true
    }

    /// Returns `true` when `active_2d_se_handles` + `active_looping_2d_handles` has room to
    /// allocate a slot for `se_id` after pruning stopped entries and accounting for duplicate
    /// replacement across both maps (`FUN_00518620` / `FUN_00518570`, unified 32-slot cap).
    pub(super) fn has_2d_se_slot_for(&mut self, se_id: u32) -> bool {
        self.prune_stopped_2d_se_handles();
        self.active_2d_se_handles.contains_key(&se_id)
            || self.active_looping_2d_handles.contains_key(&se_id)
            || (self.active_2d_se_handles.len() + self.active_looping_2d_handles.len())
                < SE_2D_VOICE_TABLE_CAP
    }

    /// Smoothly fades out and stops a single looping or tracked 2D gameplay SE by `se_id`
    /// (`SLUS_202.28` `SeStop` `0x00193a80` / `sh2pc.exe` `FUN_00515f10` `0x00515f10` ->
    /// `FUN_00517df0` `0x00517df0`). Returns `true` if `se_id` was active.
    pub fn stop_looping_se_id(&mut self, se_id: u32) -> bool {
        let tween = Tween {
            duration: Duration::from_millis(40),
            easing: Easing::Linear,
            ..Default::default()
        };
        let mut stopped = false;
        if let Some(mut handle) = self.active_looping_2d_handles.remove(&se_id) {
            handle.stop(tween);
            stopped = true;
        }
        if let Some(mut handle) = self.active_2d_se_handles.remove(&se_id) {
            handle.stop(tween);
            stopped = true;
        }
        stopped
    }

    /// Smoothly fades out and stops all active looping 2D ambient SE handles (e.g. on stage or
    /// room transition, without cutting off one-shot door SFX in `active_2d_se_handles`).
    pub fn stop_all_looping_se(&mut self) {
        let tween = Tween {
            duration: Duration::from_millis(40),
            easing: Easing::Linear,
            ..Default::default()
        };
        for (_, mut handle) in self.active_looping_2d_handles.drain() {
            handle.stop(tween);
        }
    }

    /// Smoothly fades out and stops all active non-looping 2D gameplay SE handles
    /// (`sh2pc.exe` `FUN_00517c00` `0x00517c00`, `DAT_01d7f350..0x01d7f4d0`).
    pub fn stop_all_2d_se_handles(&mut self) {
        let tween = Tween {
            duration: Duration::from_millis(40),
            easing: Easing::Linear,
            ..Default::default()
        };
        for (_, mut handle) in self.active_2d_se_handles.drain() {
            handle.stop(tween);
        }
    }

    /// Stops the active footstep tail handle if present (`25 ms` fade matching `0x518270` in
    /// [`Self::play_footstep`]).
    pub fn stop_last_footstep(&mut self) {
        if let Some(mut handle) = self.last_footstep_handle.take() {
            handle.stop(Tween {
                duration: Duration::from_millis(25),
                easing: Easing::Linear,
                ..Default::default()
            });
        }
    }

    /// Stops a single tracked 3D spatial sound handle or voice by `se_id` (`SeStop` `0x00193a80`).
    pub fn stop_spatial_se(&mut self, se_id: u32) {
        let tween = Tween {
            duration: Duration::from_millis(40),
            easing: Easing::Linear,
            ..Default::default()
        };
        if let Some(mut handle) = self.active_spatial_handles.remove(&se_id) {
            handle.stop(tween);
        }
        if let Some(voice) = self.active_spatial_voices.remove(&se_id) {
            voice.stop();
        }
    }

    /// Stops all tracked 3D spatial sound handles (`SH2-47` & `SH2-84`).
    pub fn stop_all_spatial_handles(&mut self) {
        let tween = Tween {
            duration: Duration::from_millis(40),
            easing: Easing::Linear,
            ..Default::default()
        };
        for (_, mut handle) in self.active_spatial_handles.drain() {
            handle.stop(tween);
        }
        for (_, voice) in self.active_spatial_voices.drain() {
            voice.stop();
        }
    }

    /// Stops all tracked gameplay SE voices unconditionally while leaving standalone menu chimes
    /// played via [`super::play_menu_sound`] untouched (`sh2pc.exe` `SeAllStop` `FUN_00515550`
    /// `0x00515550` -> `FUN_00515110(0)` -> `FUN_00517c00`).
    pub fn stop_all_gameplay_se(&mut self) {
        self.stop_all_looping_se();
        self.stop_all_2d_se_handles();
        self.stop_all_spatial_handles();
        self.stop_last_footstep();
        self.stop_active_cut_audio();
    }

    /// Returns `true` if `se_id` is currently playing as a tracked looping 2D ambient SE.
    pub fn is_looping_2d_se_playing(&self, se_id: u32) -> bool {
        self.active_looping_2d_handles
            .get(&se_id)
            .is_some_and(|h| h.state() != PlaybackState::Stopped)
    }

    /// Returns `true` if a tracked 2D/panned handle for `se_id` in `active_spatial_handles` is
    /// still playing (`!Stopped`).
    pub fn is_2d_se_playing(&self, se_id: u32) -> bool {
        self.active_spatial_handles
            .get(&se_id)
            .is_some_and(|h| h.state() != PlaybackState::Stopped)
    }

    /// Returns `true` if a tracked 2D gameplay handle for `se_id` in `active_2d_se_handles` is
    /// still playing (`!Stopped`).
    pub fn is_active_2d_se_playing(&self, se_id: u32) -> bool {
        self.active_2d_se_handles
            .get(&se_id)
            .is_some_and(|h| h.state() != PlaybackState::Stopped)
    }

    /// Returns `true` if `se_id` is currently playing in any tracked 2D looping, 2D gameplay,
    /// 2D panned, or 3D spatial handle (`SeCheck` `sh2pc.exe` `0x00515890`).
    pub fn is_any_se_playing(&self, se_id: u32) -> bool {
        self.is_looping_2d_se_playing(se_id)
            || self.is_active_2d_se_playing(se_id)
            || self.is_2d_se_playing(se_id)
            || self
                .active_spatial_voices
                .get(&se_id)
                .is_some_and(|v| !v.is_finished())
    }

    /// Appends all currently playing tracked `se_id`s (2D looping, 2D gameplay, 2D panned, and
    /// 3D spatial) into `out` without duplicates (`SeCheck` `sh2pc.exe` `0x00515890`).
    pub fn collect_active_se_ids(&self, out: &mut Vec<u32>) {
        for (&se_id, handle) in &self.active_looping_2d_handles {
            if handle.state() != PlaybackState::Stopped && !out.contains(&se_id) {
                out.push(se_id);
            }
        }
        for (&se_id, handle) in &self.active_2d_se_handles {
            if handle.state() != PlaybackState::Stopped && !out.contains(&se_id) {
                out.push(se_id);
            }
        }
        for (&se_id, handle) in &self.active_spatial_handles {
            if handle.state() != PlaybackState::Stopped && !out.contains(&se_id) {
                out.push(se_id);
            }
        }
        for (&se_id, voice) in &self.active_spatial_voices {
            if !voice.is_finished() && !out.contains(&se_id) {
                out.push(se_id);
            }
        }
    }

    /// Idempotently pauses or resumes all tracked 2D looping, 2D gameplay, footstep, and 3D
    /// spatial sound handles (e.g., when Pause Menu, Bug Reporter, or Dev Console is open)
    /// (`SH2-84`, `SH2-261`, `SH2-452`).
    ///
    /// Checks each Kira handle's live [`PlaybackState`] before calling `pause`/`resume` so
    /// per-frame modal synchronization never retriggers `30 ms` fade tweens, and records
    /// `spatial_handles_paused` so handles started while paused immediately enter the paused state.
    pub fn set_spatial_handles_paused(&mut self, paused: bool) {
        self.spatial_handles_paused = paused;
        let tween = Tween {
            duration: Duration::from_millis(30),
            easing: Easing::Linear,
            ..Default::default()
        };
        for handle in self.active_looping_2d_handles.values_mut() {
            set_static_handle_paused_idempotent(handle, paused, tween);
        }
        for handle in self.active_2d_se_handles.values_mut() {
            set_static_handle_paused_idempotent(handle, paused, tween);
        }
        for handle in self.active_spatial_handles.values_mut() {
            set_static_handle_paused_idempotent(handle, paused, tween);
        }
        if let Some(ref mut handle) = self.last_footstep_handle {
            set_static_handle_paused_idempotent(handle, paused, tween);
        }
        for voice in self.active_spatial_voices.values() {
            voice.set_paused(paused);
        }
    }

    /// Returns `true` if tracked 2D looping, 2D gameplay, and 3D spatial handles are currently
    /// hard-paused (`SH2-261`).
    #[must_use]
    pub fn is_spatial_handles_paused(&self) -> bool {
        self.spatial_handles_paused
    }
}
