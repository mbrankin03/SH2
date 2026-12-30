//! Skeletal animation clips, state synchronization, root motion extraction,
//! and hit/particle window tracking for creatures and companions (SH2-57).
//!
//! # Ground Truth:
//! - PS2 prototype unstripped (`SLUS_202.28`): `src/Enemy/en_scu.c`, `src/Enemy/en_mkn.c`,
//!   `src/Enemy/en_nse.c`, `src/Enemy/en_common.c` (`enSetTransWalk` `0x00146850`,
//!   `EnSkeletonData` `0x002a9b60`, `enARMTrans` `0x00144730`), `src/Chacter/m3_maria_sub.c`
//! - PC executable `sh2pc.exe` Director's Cut: `SH2_ATTACK_LIST` (`0x00629000` / `0x006ec380`)
//!   and retail `.mdl` + `.anm` clip tables in `clips`.

pub use crate::ai::npcs::{
    AngelaAnimClips, EdbState, EddieBossAnimClips, EddieNpcAnimClips, LauraAnimClips,
    MaryNpcAnimClips, NpcAnimState,
};
use crate::animation::{
    AnimationClip, BlendedFrameCursor, FrameCursor, MODE4_POSE_BLEND_DURATION_SECS, PS2_VBLANK_HZ,
};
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
    /// Mode 4 crossfade duration in seconds (default [`MODE4_POSE_BLEND_DURATION_SECS`] = `8/60s`).
    /// `SLUS_202.28` `shCharacterPlayingAnimeExecMain` (`0x00101f30`, `Chacter/anime.c:1349-1394`)
    /// via `shCharacterPlayingExecAnimeOne` (`0x0011e290`, `m3_sc.c:942-944`); `sh2pc.exe`
    /// `FUN_00551bd0` (`0x00551bd0`, `sh2pc_00550000.c:1344-1523`).
    transition_duration: f32,
    /// Root motion displacement accumulated in the most recent update tick (world units).
    root_motion_delta: Vec3,
    /// Root motion forward velocity per frame for the current clip.
    root_motion_per_frame: f32,
    /// Optional hit window bounds `(start_frame, end_frame)` for attack states.
    hit_window: Option<(u32, u32)>,
    /// Optional particle spawn window `(start_frame, end_frame)` (e.g. acid spray).
    particle_window: Option<(u32, u32)>,
    /// Active Q12 playback rate scale (`work+0xc / 4096.0`, default `1.0`) so sub-tick
    /// `evaluate_*_cursor_at_alpha` interpolation matches the real tick rate (`SH2-408`).
    playback_rate_scale: f32,
    /// Last observed `EddieController::turn_restart_seq` so `enEDBAnimeReset(4 | 5)` in
    /// `Escape sub 5` (`sh2pc 0x004b3034` / `0x004b3064`) triggers `restart_transition_to`.
    pub(crate) eddie_turn_restart_seq: u32,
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
            transition_duration: MODE4_POSE_BLEND_DURATION_SECS,
            root_motion_delta: Vec3::ZERO,
            root_motion_per_frame,
            hit_window: None,
            particle_window: None,
            playback_rate_scale: 1.0,
            eddie_turn_restart_seq: 0,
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

    /// Factory for Twin Pyramid Head (`chr/oni`, `oni.anm`) controller.
    pub fn new_twin_pyramid_head() -> Self {
        Self::new(
            CreatureAnimStateKind::Idle,
            TwinPyramidHeadAnimClips::STAND,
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

    /// Sets the Mode 4 crossfade duration in seconds; non-finite values fall back to
    /// [`MODE4_POSE_BLEND_DURATION_SECS`].
    pub fn set_transition_duration(&mut self, duration_seconds: f32) {
        self.transition_duration = if duration_seconds.is_finite() {
            duration_seconds.max(0.001)
        } else {
            MODE4_POSE_BLEND_DURATION_SECS
        };
    }

    /// Returns the active Mode 4 crossfade duration in seconds.
    pub fn transition_duration(&self) -> f32 {
        self.transition_duration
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

    /// Mode 4 step `(effective_blend, post_blend_dt_wall)` (`0x00101f30`, `0x00551bd0`):
    /// holds incoming at frame 0 until `blend >= 1.0`, then yields post-blend remainder.
    fn compute_blend_step(&self, dt_wall: f32) -> (f32, f32) {
        let dt_wall = if dt_wall.is_finite() {
            dt_wall.max(0.0)
        } else {
            0.0
        };
        if self.blend_factor >= 1.0 {
            return (1.0, dt_wall);
        }
        let dur = self.transition_duration.max(0.0);
        let eff = if dur > 0.0 {
            (self.blend_factor + dt_wall / dur).min(1.0)
        } else {
            1.0
        };
        if self.previous_state.is_none() {
            return (eff, dt_wall);
        }
        if eff < 1.0 {
            (eff, 0.0)
        } else {
            let rem = (1.0 - self.blend_factor).max(0.0) * dur;
            (eff, (dt_wall - rem).max(0.0))
        }
    }

    /// Advance by wall-clock `dt_wall` seconds with Mode 4 hold semantics (`SLUS_202.28` `0x00101f30`,
    /// `m3_sc.c:942-944`; `sh2pc.exe` `FUN_00551bd0` `0x00551bd0`): Mode 4 blend always advances by
    /// unscaled `dt_wall` (`sVar8 = shGetDF()`), freezes `prev_time`, holds `clip_time` at `0.0`
    /// until completion, then scales only the post-blend remainder by `playback_rate_scale`.
    pub fn update(&mut self, dt_wall: f32, yaw: f32) {
        let dt_wall = if dt_wall.is_finite() {
            dt_wall.max(0.0)
        } else {
            0.0
        };
        let pose_hold_active = self.previous_state.is_some();
        let (new_blend, advance_dt_wall) = self.compute_blend_step(dt_wall);
        let advance_dt = advance_dt_wall * self.playback_rate_scale;
        self.blend_factor = new_blend;
        if pose_hold_active {
            self.clip_time = 0.0;
        }
        if self.blend_factor >= 1.0 {
            self.previous_state = None;
        }
        let prev_clip_time = self.clip_time;
        let clip_dur = self.current_clip.duration_seconds();
        if clip_dur > 0.0 && advance_dt > 0.0 {
            self.clip_time += advance_dt;
            if self.current_clip.looping {
                self.clip_time %= clip_dur;
            } else if self.clip_time >= clip_dur {
                self.clip_time = clip_dur;
            }
        }
        if self.root_motion_per_frame > 0.0 && self.current_clip.fps > 0.0 && advance_dt > 0.0 {
            let effective_frames = if self.current_clip.looping {
                advance_dt * self.current_clip.fps
            } else {
                (self.clip_time - prev_clip_time).max(0.0) * self.current_clip.fps
            };
            let dist = effective_frames * self.root_motion_per_frame;
            let (sy, cy) = yaw.sin_cos();
            self.root_motion_delta = Vec3::new(sy * dist, 0.0, cy * dist);
        } else {
            self.root_motion_delta = Vec3::ZERO;
        }
    }

    /// Set the active Q12 playback rate multiplier (`work+0xc / 4096.0`) applied to sub-tick
    /// `evaluate_*_cursor_at_alpha` extrapolation so slow-motion states (e.g. Pyramid Head `0.25×`
    /// endurance slowdown) interpolate smoothly at 120–240 FPS without sawtooth stutter (`SH2-408`).
    #[inline]
    pub fn set_playback_rate_scale(&mut self, scale: f32) {
        self.playback_rate_scale = scale.max(0.0);
    }

    /// Returns the active sub-tick playback rate multiplier (`1.0` at normal speed).
    #[inline]
    pub fn playback_rate_scale(&self) -> f32 {
        self.playback_rate_scale
    }

    /// Seek playhead directly to a relative keyframe offset within `current_clip`.
    /// Leaves `previous_state` and `blend_factor` intact (`shCharacterAnimeFrameSet_`
    /// `0x0011f3f0`, `m3_sc.c:1624-1648`); use [`Self::cut_to_relative_frame`] for an immediate cut.
    pub fn seek_relative_frame(&mut self, rel_frame: u32) {
        if self.current_clip.fps > 0.0 {
            let max_t = self.current_clip.duration_seconds();
            let target = (rel_frame as f32) / self.current_clip.fps;
            self.clip_time = if max_t > 0.0 { target.min(max_t) } else { 0.0 };
        }
    }

    /// Immediate cut (`enAnimeSetDirectFrame` `0x001462b0`, `en_common.c:3364-3375`): clears active
    /// blend state, zeroes `root_motion_delta`, and seeks `current_clip` to `rel_frame`.
    pub fn cut_to_relative_frame(&mut self, rel_frame: u32) {
        self.previous_state = None;
        self.blend_factor = 1.0;
        self.root_motion_delta = Vec3::ZERO;
        self.seek_relative_frame(rel_frame);
    }

    /// Evaluates current sampling frame cursor `(frame_0, frame_1, alpha)`.
    pub fn evaluate_sample_cursor(&self) -> FrameCursor {
        Self::calc_cursor(&self.current_clip, self.clip_time)
    }

    /// Sub-tick cursor at `sim_alpha` (`0.0..1.0`); Mode 4 blend uses wall-clock `1/PS2_VBLANK_HZ`
    /// (`0x00101f30`, `0x00551bd0`) while post-blend remainder scales by `playback_rate_scale`.
    pub fn evaluate_sample_cursor_at_alpha(&self, sim_alpha: f32) -> FrameCursor {
        let sub_dt_wall = sim_alpha.clamp(0.0, 1.0) * (1.0 / PS2_VBLANK_HZ);
        let pose_hold_active = self.previous_state.is_some();
        let (_, advance_dt_wall) = self.compute_blend_step(sub_dt_wall);
        let base_time = if pose_hold_active {
            0.0
        } else {
            self.clip_time
        };
        let sub_dt = advance_dt_wall * self.playback_rate_scale;
        let clip_dur = self.current_clip.duration_seconds();
        let effective_time = if clip_dur > 0.0 {
            let t = base_time + sub_dt;
            if self.current_clip.looping {
                t % clip_dur
            } else {
                t.min(clip_dur)
            }
        } else {
            base_time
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

    /// Sub-tick blended cursor at `sim_alpha` (`0.0..1.0`); advances Mode 4 blend in wall-clock
    /// `1/PS2_VBLANK_HZ` and freezes outgoing `prev` until completion (`0x00101f30`, `0x00551bd0`).
    pub fn evaluate_blended_cursor_at_alpha(&self, sim_alpha: f32) -> BlendedFrameCursor {
        let clamped_alpha = sim_alpha.clamp(0.0, 1.0);
        let sub_dt_wall = clamped_alpha * (1.0 / PS2_VBLANK_HZ);
        let cur = self.evaluate_sample_cursor_at_alpha(clamped_alpha);
        let (effective_blend, _) = self.compute_blend_step(sub_dt_wall);
        let prev = if effective_blend < 1.0 {
            self.previous_state
                .as_ref()
                .map(|(_, prev_clip, prev_time)| Self::calc_cursor(prev_clip, *prev_time))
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
