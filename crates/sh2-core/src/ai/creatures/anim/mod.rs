//! Skeletal animation clips, state synchronization, root motion extraction,
//! and hit/particle window tracking for creatures and companions (SH2-57).
//!
//! # Ground Truth:
//! - PS2 prototype unstripped: `src/Enemy/en_scu.c`, `src/Enemy/en_mkn.c`, `src/Enemy/en_nse.c`, `src/Chacter/m3_maria_sub.c`
//! - PC executable `sh2pc.exe` Director's Cut:
//!   - `0x893130`: Lying Figure animation table (scu, 30 bones, 779 retail frames):
//!     - Stand (idle): frames 0..=14 (loop, 15 fps)
//!     - Walk: frames 15..=45 (loop, 30 fps, authentic root motion 13.4 units/frame = 402 units/s)
//!     - Prone Crawl: frames 46..=62 (loop, 30 fps, authentic root motion 50.0 units/frame = 1500 units/s)
//!     - Acid Spray Attack: frames 77..=100 (single-shot, 30 fps; particle spawn window 84..=92, damage window 85..=94)
//!     - Flinch (light): frames 101..=120 (single-shot, 30 fps)
//!     - Knockdown / Writhing: frames 315..=500 (single-shot, 30 fps; writhing loop 400..=500)
//!     - Recovery: frames 501..=583 (single-shot, 30 fps)
//!   - `0x893070`: Mannequin animation table (mkn, 17 bones, 720 retail frames):
//!     - Stand / Stay: frames 0..=23 (loop, 15 fps)
//!     - Walk: frames 24..=54 (loop, 30 fps, authentic root motion 19.2 units/frame = 576 units/s)
//!     - Arm Swing Attack: frames 55..=89 (single-shot, 30 fps; hit window 65..=75)
//!     - Kick Attack: frames 90..=124 (single-shot, 30 fps; hit window 100..=112)
//!     - Flinch / Stagger: frames 125..=155 (single-shot, 30 fps)
//!     - Knockdown / Writhing: frames 324..=470 (single-shot, 30 fps)
//!     - Recovery / Writhing loop: frames 646..=677 (loop, 30 fps)
//!   - Bubble Head Nurse animation table (nse, 30 bones, 658 retail frames):
//!     - Stand (idle): frames 0..=17 (loop, 15 fps)
//!     - Twitch Walk / Advance: frames 18..=48 (loop, 30 fps, erratic root motion avg 16.0 units/frame = 480 units/s)
//!     - Pipe Swing Attack: frames 62..=98 (single-shot, 30 fps; hit window 74..=86)
//!     - Flinch: frames 99..=125 (single-shot, 30 fps)
//!     - Knockdown: frames 210..=310 (single-shot, 30 fps)
//!   - Maria Companion animation table (mar, 36 bones, 851 retail frames in `lll_mar.anm`):
//!     - Stand (idle): frames 0..=29 (loop, 15 fps)
//!     - Walk: frames 30..=60 (loop, 30 fps, root motion 10.0 units/frame = 300 units/s)
//!     - Run: frames 61..=85 (loop, 30 fps, root motion 20.0 units/frame = 600 units/s)
//!     - Cower / Panic: frames 86..=120 (loop, 20 fps)
//!     - Flinch / Downed: frames 121..=165 (single-shot, 30 fps)

pub use crate::ai::npcs::{
    AngelaAnimClips, EdbState, EddieBossAnimClips, EddieNpcAnimClips, LauraAnimClips,
    MaryNpcAnimClips, NpcAnimState,
};
use crate::animation::{AnimationClip, BlendedFrameCursor, FrameCursor};
use glam::Vec3;
use serde::{Deserialize, Serialize};

mod clips;
mod sync;
#[cfg(test)]
mod tests;

pub use clips::*;

/// Generalized creature animation state synchronized with AI FSMs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum CreatureAnimStateKind {
    Idle,
    Locomotion,
    ProneCrawl,
    AttackPrimary,
    AttackSecondary,
    Flinch,
    Knockdown,
    Recovery,
    Cower,
}

/// Runtime creature animation controller with smooth cross-fading,
/// root motion displacement extraction, and hit/particle window triggers.
#[derive(Debug, Clone)]
pub struct CreatureAnimationController {
    /// Active animation state kind.
    state_kind: CreatureAnimStateKind,
    /// Active animation clip.
    current_clip: AnimationClip,
    /// Current playhead position in seconds within active clip.
    clip_time: f32,
    /// Previous clip during crossfades: `(state, clip, time)`.
    previous_state: Option<(CreatureAnimStateKind, AnimationClip, f32)>,
    /// Transition blend factor in `[0.0, 1.0]`.
    blend_factor: f32,
    /// Crossfade duration in seconds (default 0.15s = 150ms).
    transition_duration: f32,
    /// Root motion displacement accumulated in the most recent update tick (world units).
    root_motion_delta: Vec3,
    /// Root motion forward velocity per frame for the current clip.
    root_motion_per_frame: f32,
    /// Optional hit window bounds `(start_frame, end_frame)` for attack states.
    hit_window: Option<(u32, u32)>,
    /// Optional particle spawn window `(start_frame, end_frame)` (e.g. acid spray).
    particle_window: Option<(u32, u32)>,
}

impl CreatureAnimationController {
    /// Creates a controller with an initial clip and state.
    pub fn new(
        state_kind: CreatureAnimStateKind,
        clip: AnimationClip,
        root_motion_per_frame: f32,
    ) -> Self {
        Self {
            state_kind,
            current_clip: clip,
            clip_time: 0.0,
            previous_state: None,
            blend_factor: 1.0,
            transition_duration: 0.15,
            root_motion_delta: Vec3::ZERO,
            root_motion_per_frame,
            hit_window: None,
            particle_window: None,
        }
    }

    /// Factory for Lying Figure controller.
    pub fn new_lying_figure() -> Self {
        Self::new(
            CreatureAnimStateKind::Idle,
            LyingFigureAnimClips::STAND,
            0.0,
        )
    }

    /// Factory for Mannequin controller.
    pub fn new_mannequin() -> Self {
        Self::new(CreatureAnimStateKind::Idle, MannequinAnimClips::STAY, 0.0)
    }

    /// Factory for Bubble Head Nurse controller.
    pub fn new_nurse() -> Self {
        Self::new(CreatureAnimStateKind::Idle, NurseAnimClips::STAND, 0.0)
    }

    /// Factory for Maria companion controller.
    pub fn new_maria() -> Self {
        Self::new(CreatureAnimStateKind::Idle, MariaAnimClips::STAND, 0.0)
    }

    /// Factory for Pyramid Head controller.
    pub fn new_pyramid_head() -> Self {
        Self::new(
            CreatureAnimStateKind::Idle,
            PyramidHeadAnimClips::STAND,
            0.0,
        )
    }

    /// Factory for Abstract Daddy controller.
    pub fn new_abstract_daddy() -> Self {
        Self::new(
            CreatureAnimStateKind::Idle,
            AbstractDaddyAnimClips::STAND,
            0.0,
        )
    }

    /// Factory for Flesh Lips controller.
    pub fn new_flesh_lips() -> Self {
        Self::new(
            CreatureAnimStateKind::Idle,
            FleshLipsAnimClips::HANG_IDLE,
            0.0,
        )
    }

    /// Factory for Mandarin controller.
    pub fn new_mandarin() -> Self {
        Self::new(
            CreatureAnimStateKind::Idle,
            MandarinAnimClips::HANG_IDLE,
            0.0,
        )
    }

    /// Factory for Creeper controller (`enTYUInitData` `0x00165000` L103: `enTYUAnimeSet(work, 1)`).
    pub fn new_creeper() -> Self {
        Self::new(
            CreatureAnimStateKind::Locomotion,
            CreeperAnimClips::SCUTTLE,
            CreeperAnimClips::SCUTTLE_ROOT_MOTION_PER_FRAME,
        )
    }

    /// Factory for a dead-spawned Creeper (`enTYUInitData` `0x00165000` L82-85, `subtype == 5`):
    /// stays paused on slot `0` (`aid 5201`, frame `0..=0`) without calling `enTYUAnimeSet(work, 1)`.
    pub fn new_creeper_dead() -> Self {
        Self::new(CreatureAnimStateKind::Idle, CreeperAnimClips::IDLE, 0.0)
    }

    /// Factory for Mary Boss controller.
    pub fn new_mary_boss() -> Self {
        Self::new(
            CreatureAnimStateKind::Idle,
            MaryBossAnimClips::HOVER_IDLE,
            0.0,
        )
    }

    pub fn state(&self) -> CreatureAnimStateKind {
        self.state_kind
    }

    pub fn current_clip(&self) -> AnimationClip {
        self.current_clip
    }

    pub fn clip_time(&self) -> f32 {
        self.clip_time
    }

    pub fn blend_factor(&self) -> f32 {
        self.blend_factor
    }

    pub fn root_motion_delta(&self) -> Vec3 {
        self.root_motion_delta
    }

    pub fn set_transition_duration(&mut self, duration_seconds: f32) {
        self.transition_duration = duration_seconds.max(0.001);
    }

    /// Crossfade transition to a new animation state and clip.
    pub fn transition_to(
        &mut self,
        new_state: CreatureAnimStateKind,
        new_clip: AnimationClip,
        root_motion_per_frame: f32,
        hit_window: Option<(u32, u32)>,
        particle_window: Option<(u32, u32)>,
    ) {
        if self.state_kind == new_state && self.current_clip == new_clip {
            return;
        }
        self.restart_transition_to(
            new_state,
            new_clip,
            root_motion_per_frame,
            hit_window,
            particle_window,
        );
    }

    /// Force-restarts an animation state and clip from frame 0 even if `(new_state, new_clip)`
    /// matches the current state (`enSCUAnimeReset` `0x00164240`, `enMKNAnimeReset` `0x00156ee0`,
    /// `enNSEAnimeReset` `0x001597a0`).
    pub fn restart_transition_to(
        &mut self,
        new_state: CreatureAnimStateKind,
        new_clip: AnimationClip,
        root_motion_per_frame: f32,
        hit_window: Option<(u32, u32)>,
        particle_window: Option<(u32, u32)>,
    ) {
        self.previous_state = Some((self.state_kind, self.current_clip, self.clip_time));
        self.state_kind = new_state;
        self.current_clip = new_clip;
        self.clip_time = 0.0;
        self.blend_factor = 0.0;
        self.root_motion_per_frame = root_motion_per_frame;
        self.hit_window = hit_window;
        self.particle_window = particle_window;
    }

    /// Restarts the currently active clip from frame 0 while preserving its hit/particle windows
    /// (`enAttackStart` `0x00142830` -> `en*AnimeReset` on back-to-back swings).
    pub fn restart_current_clip(&mut self) {
        self.previous_state = Some((self.state_kind, self.current_clip, self.clip_time));
        self.clip_time = 0.0;
        self.blend_factor = 0.0;
    }

    /// Advance the animation by `dt` seconds and calculate root motion displacement along `yaw`.
    pub fn update(&mut self, dt: f32, yaw: f32) {
        // 1. Advance crossfade blend factor
        if self.blend_factor < 1.0 {
            self.blend_factor = (self.blend_factor + dt / self.transition_duration).min(1.0);
            if self.blend_factor >= 1.0 {
                self.previous_state = None;
            }
        }

        // 2. Advance active clip time
        let prev_clip_time = self.clip_time;
        let clip_dur = self.current_clip.duration_seconds();
        if clip_dur > 0.0 {
            self.clip_time += dt;
            if self.current_clip.looping {
                self.clip_time %= clip_dur;
            } else if self.clip_time >= clip_dur {
                self.clip_time = clip_dur;
            }
        }

        // 3. Advance previous clip time during blend to prevent frozen poses
        if let Some((_, prev_clip, ref mut prev_time)) = self.previous_state {
            let prev_dur = prev_clip.duration_seconds();
            if prev_dur > 0.0 {
                *prev_time += dt;
                if prev_clip.looping {
                    *prev_time %= prev_dur;
                } else if *prev_time >= prev_dur {
                    *prev_time = prev_dur;
                }
            }
        }

        // 4. Calculate root motion translation delta for this tick
        if self.root_motion_per_frame > 0.0 && self.current_clip.fps > 0.0 {
            let frames_elapsed = (self.clip_time - prev_clip_time).max(0.0) * self.current_clip.fps;
            // When looping wraps around, use dt * fps
            let effective_frames = if self.current_clip.looping && self.clip_time < prev_clip_time {
                dt * self.current_clip.fps
            } else {
                frames_elapsed
            };

            let dist = effective_frames * self.root_motion_per_frame;
            let (sy, cy) = yaw.sin_cos();
            self.root_motion_delta = Vec3::new(sy * dist, 0.0, cy * dist);
        } else {
            self.root_motion_delta = Vec3::ZERO;
        }
    }

    /// Evaluates current sampling frame cursor `(frame_0, frame_1, alpha)`.
    pub fn evaluate_sample_cursor(&self) -> FrameCursor {
        Self::calc_cursor(&self.current_clip, self.clip_time)
    }

    /// Evaluates continuous sub-tick sampling frame cursor `(frame_0, frame_1, alpha)`
    /// interpolated by `sim_alpha` (`0.0..1.0`) between 60 Hz simulation ticks for 120–240 Hz+ rendering.
    pub fn evaluate_sample_cursor_at_alpha(&self, sim_alpha: f32) -> FrameCursor {
        let sub_dt = sim_alpha.clamp(0.0, 1.0) * (1.0 / 60.0);
        let clip_dur = self.current_clip.duration_seconds();
        let effective_time = if clip_dur > 0.0 {
            let t = self.clip_time + sub_dt;
            if self.current_clip.looping {
                t % clip_dur
            } else {
                t.min(clip_dur)
            }
        } else {
            self.clip_time
        };
        Self::calc_cursor(&self.current_clip, effective_time)
    }

    /// Evaluates blended frame cursor `(previous_cursor, current_cursor, blend_factor)`.
    pub fn evaluate_blended_cursor(&self) -> BlendedFrameCursor {
        let cur = self.evaluate_sample_cursor();
        let prev = self
            .previous_state
            .as_ref()
            .map(|(_, prev_clip, prev_time)| Self::calc_cursor(prev_clip, *prev_time));
        (prev, cur, self.blend_factor)
    }

    /// Evaluates continuous sub-tick blended frame cursor `(previous_cursor, current_cursor, blend_factor)`
    /// interpolated by `sim_alpha` (`0.0..1.0`) between 60 Hz simulation ticks for 120–240 Hz+ rendering.
    pub fn evaluate_blended_cursor_at_alpha(&self, sim_alpha: f32) -> BlendedFrameCursor {
        let clamped_alpha = sim_alpha.clamp(0.0, 1.0);
        if clamped_alpha <= 0.0 {
            return self.evaluate_blended_cursor();
        }
        let sub_dt = clamped_alpha * (1.0 / 60.0);
        let cur = self.evaluate_sample_cursor_at_alpha(clamped_alpha);
        let effective_blend = if self.blend_factor < 1.0 {
            (self.blend_factor + sub_dt / self.transition_duration).min(1.0)
        } else {
            1.0
        };
        let prev = if effective_blend < 1.0 {
            self.previous_state
                .as_ref()
                .map(|(_, prev_clip, prev_time)| {
                    let prev_dur = prev_clip.duration_seconds();
                    let t = if prev_dur > 0.0 {
                        let raw = *prev_time + sub_dt;
                        if prev_clip.looping {
                            raw % prev_dur
                        } else {
                            raw.min(prev_dur)
                        }
                    } else {
                        *prev_time
                    };
                    Self::calc_cursor(prev_clip, t)
                })
        } else {
            None
        };
        (prev, cur, effective_blend)
    }

    /// Current integer frame index in playback.
    pub fn current_frame_index(&self) -> u32 {
        let (f0, _, _) = self.evaluate_sample_cursor();
        f0
    }

    /// Checks if the current playback frame is within the active attack hit window.
    pub fn is_in_hit_window(&self) -> bool {
        if let Some((start, end)) = self.hit_window {
            let f = self.current_frame_index();
            f >= start && f <= end
        } else {
            false
        }
    }

    /// Checks if the current playback frame is within the active particle spawn window.
    pub fn is_in_particle_window(&self) -> bool {
        if let Some((start, end)) = self.particle_window {
            let f = self.current_frame_index();
            f >= start && f <= end
        } else {
            false
        }
    }

    /// Checks if a non-looping animation clip has finished playing its full duration.
    pub fn is_clip_finished(&self) -> bool {
        if self.current_clip.looping {
            false
        } else {
            let dur = self.current_clip.duration_seconds();
            dur > 0.0 && self.clip_time >= dur - 0.001
        }
    }

    /// Helper for calculating sampling frame cursor given clip and current time.
    fn calc_cursor(clip: &AnimationClip, time: f32) -> FrameCursor {
        let total_frames = clip.frame_count();
        if total_frames <= 1 || clip.fps <= 0.0 {
            return (clip.start_frame, clip.start_frame, 0.0);
        }

        let raw_frame = time * clip.fps;
        let frame_offset = raw_frame.floor() as u32;
        let alpha = raw_frame - raw_frame.floor();

        if clip.looping {
            let f0 = clip.start_frame + (frame_offset % total_frames);
            let f1 = clip.start_frame + ((frame_offset + 1) % total_frames);
            (f0, f1, alpha)
        } else {
            let f0 = (clip.start_frame + frame_offset).min(clip.end_frame);
            let f1 = (clip.start_frame + frame_offset + 1).min(clip.end_frame);
            (f0, f1, alpha)
        }
    }
}
