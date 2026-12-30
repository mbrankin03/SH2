//! Scripted player event animation helpers (`PlayerEventAnimeSet` / pause / restart / overlay
//! query) for [`SimulationCore`].

use std::time::Duration;

use crate::animation::{
    AnimationStateKind, BlendMode, JamesStageClips, PlayerEventAnimState,
    MODE4_POSE_BLEND_DURATION_SECS,
};

use super::super::SimulationCore;

impl SimulationCore {
    /// Starts a scripted player event animation (`PlayerEventAnimeSet` `SLUS_202.28` `0x00283950`
    /// in `EventExecItem` `0x001aa260` and `EvSubItemGetAndAnim` `0x001ac470`).
    ///
    /// - `0x4e21` ([`JamesStageClips::ITEM_PICKUP_CROUCH_ANIM_ID`]): plays
    ///   [`JamesStageClips::ITEM_PICKUP_CROUCH`] (frames `0..=19` @ `15.0 fps`, non-looping)
    ///   from [`JamesStageClips::STAGE_COMMON_ANM_REL_PATH`] with an immediate cut so
    ///   crossfading never samples mismatched frames across `.anm` files.
    /// - `0x4e22` ([`JamesStageClips::APART_E2F_SCREAM_REACT_ANIM_ID`], `EvProgAnyoneCry`
    ///   `sh2pc.exe` `0x0059b1f0` at `0x0059b22a`): plays
    ///   [`JamesStageClips::APART_E2F_SCREAM_REACT`] (frames `20..=87` @ `30.0 fps`, non-looping,
    ///   `sh2pc.exe` `0x008e15dc`) from [`JamesStageClips::APART_E2F_ANM_REL_PATH`] with an
    ///   immediate cut.
    /// - `0x0065` ([`JamesStageClips::ITEM_PICKUP_STAND_ANIM_ID`]) or any other ID: plays
    ///   the character's standing idle clip (`JamesBasicClips::IDLE`).
    pub fn start_event_anim(&mut self, anim_id: u16) {
        self.locomotion.reset_to_stand();
        self.event_anim = PlayerEventAnimState::Playing {
            anim_id,
            paused: false,
        };
        self.animation_locked = true;
        if anim_id == JamesStageClips::ITEM_PICKUP_CROUCH_ANIM_ID {
            self.animation.force_transition_to_with_mode(
                AnimationStateKind::EventAction,
                JamesStageClips::ITEM_PICKUP_CROUCH,
                BlendMode::Cut,
            );
        } else if anim_id == JamesStageClips::APART_E2F_SCREAM_REACT_ANIM_ID {
            self.animation.force_transition_to_with_mode(
                AnimationStateKind::EventAction,
                JamesStageClips::APART_E2F_SCREAM_REACT,
                BlendMode::Cut,
            );
        } else {
            self.animation.transition_to_with_mode(
                AnimationStateKind::Idle,
                self.locomotion_clips.idle,
                BlendMode::PoseCrossfade {
                    duration_secs: MODE4_POSE_BLEND_DURATION_SECS,
                },
            );
        }
    }

    /// Pauses the active scripted player event animation (`shCharacterAnimePause(_sh2jms)` in
    /// `EventExecItem` `0x001aa260` case `4` and `EvSubItemGetAndAnim` `0x001ac470` step `9`),
    /// freezing James crouched at [`JamesStageClips::ITEM_PICKUP_CROUCH_SUCCESS_FRAME_PC`] while
    /// the item-acquired message is displayed.
    pub fn pause_event_anim(&mut self) {
        if let PlayerEventAnimState::Playing { ref mut paused, .. } = self.event_anim {
            *paused = true;
            self.animation.set_playback_rate_scale(0.0);
        }
    }

    /// Resumes a paused scripted player event animation (`shCharacterAnimeRestart()` in
    /// `EventExecItem` `0x001aa260` case `2` and `EvSubItemGetAndAnim` `0x001ac470` step `3`)
    /// so James stands back up from frame `9` to frame `19`.
    pub fn restart_event_anim(&mut self) {
        if let PlayerEventAnimState::Playing { ref mut paused, .. } = self.event_anim {
            *paused = false;
            self.animation.set_playback_rate_scale(1.0);
        }
    }

    /// Advances the active scripted player event animation by `dt_sec` seconds when unpaused.
    ///
    /// Called by `run_active_gameplay` even while `*player_locked == true` (when `allow_gameplay_sim`
    /// is `false` and `SimulationCore::update` is paused) so James smoothly crouches and stands
    /// back up during `EventExecItem`.
    pub fn step_event_anim(&mut self, dt_sec: f32) {
        if let PlayerEventAnimState::Playing { paused: false, .. } = self.event_anim {
            if dt_sec > 0.0 {
                self.animation.set_playback_rate_scale(1.0);
                self.animation.update(Duration::from_secs_f32(dt_sec));
            }
        }
    }

    /// Evaluates `PlayerEventAnimeSuccessFrame` (`SLUS_202.28` `0x002838c0`, `Chacter/m3_play_event.c:120-136`):
    /// returns `true` when playing `0x4e21` (`ITEM_PICKUP_CROUCH`) and the current relative frame
    /// has reached retail PC `b11 = 9` ([`JamesStageClips::ITEM_PICKUP_CROUCH_SUCCESS_FRAME_PC`]).
    #[must_use]
    pub fn is_event_anim_at_success_frame(&self) -> bool {
        matches!(
            self.event_anim,
            PlayerEventAnimState::Playing {
                anim_id: JamesStageClips::ITEM_PICKUP_CROUCH_ANIM_ID,
                ..
            }
        ) && (self.animation.relative_frame_offset().floor() as u32)
            >= JamesStageClips::ITEM_PICKUP_CROUCH_SUCCESS_FRAME_PC
    }

    /// Evaluates `shCharacterAnimeIsEnd(_sh2jms)` (`EventExecItem` `0x001aa260` case `5` and
    /// `EvSubItemGetAndAnim` `0x001ac470` step `8`): returns `true` once the non-looping crouch
    /// pickup clip (`0x4e21`) has finished playing through frame `19` (or when no crouch pickup
    /// override is active).
    #[must_use]
    pub fn is_event_anim_finished(&self) -> bool {
        match self.event_anim {
            PlayerEventAnimState::Playing {
                anim_id:
                    JamesStageClips::ITEM_PICKUP_CROUCH_ANIM_ID
                    | JamesStageClips::APART_E2F_SCREAM_REACT_ANIM_ID,
                ..
            } => self.animation.is_clip_finished(),
            _ => true,
        }
    }

    /// Returns the stage `.anm` overlay relative path required by the active scripted event
    /// animation (`Some("data/chr/jms/jms_stg_town_east.anm")` during `0x4e21` crouch pickup,
    /// `Some("data/chr/jms/jms_stg_apart_e2f.anm")` during `0x4e22` Wood Side 2F scream reaction;
    /// `None` otherwise), matching `PlayerGetStageAnime` (`SLUS_202.28` `0x00109f30`).
    #[must_use]
    pub fn active_event_anim_overlay_path(&self) -> Option<&'static str> {
        match self.event_anim {
            PlayerEventAnimState::Playing {
                anim_id: JamesStageClips::ITEM_PICKUP_CROUCH_ANIM_ID,
                ..
            } => Some(JamesStageClips::STAGE_COMMON_ANM_REL_PATH),
            PlayerEventAnimState::Playing {
                anim_id: JamesStageClips::APART_E2F_SCREAM_REACT_ANIM_ID,
                ..
            } => Some(JamesStageClips::APART_E2F_ANM_REL_PATH),
            _ => None,
        }
    }

    /// Clears any active scripted player event animation override, unlocks animation control,
    /// and returns James cleanly to his standing idle clip (`SCNowPlayableEventSwitch(_sh2jms, 0)`).
    pub fn clear_event_anim(&mut self) {
        if self.event_anim != PlayerEventAnimState::None {
            let was_stage_overlay = self.active_event_anim_overlay_path().is_some();
            self.event_anim = PlayerEventAnimState::None;
            self.animation_locked = false;
            self.animation.set_playback_rate_scale(1.0);
            let mode = if was_stage_overlay {
                BlendMode::Cut
            } else {
                BlendMode::PoseCrossfade {
                    duration_secs: MODE4_POSE_BLEND_DURATION_SECS,
                }
            };
            self.animation.force_transition_to_with_mode(
                AnimationStateKind::Idle,
                self.locomotion_clips.idle,
                mode,
            );
        }
    }
}
