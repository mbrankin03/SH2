//! Character animation state controller (`CharacterAnimationController`) with PS2/PC
//! Mode 2 / Mode 4 / Mode 6 / Mode 10 crossfade timing parity.

use std::time::Duration;

use super::clip::{
    AnimationClip, AnimationStateKind, BlendMode, BlendedFrameCursor, FrameCursor,
    MODE4_POSE_BLEND_DURATION_SECS, PS2_VBLANK_HZ,
};
use super::gait_sync::LocomotionAnimCommand;
use super::tables::JamesBasicClips;

/// Previous state snapshot during an active crossfade transition.
#[derive(Debug, Clone, Copy)]
struct PreviousTransitionState {
    /// Outgoing state kind.
    _state: AnimationStateKind,
    /// Outgoing animation clip.
    clip: AnimationClip,
    /// Outgoing playhead time in seconds (frozen at transition start in Mode 4/6, phase-locked in Mode 10).
    time: f32,
    /// Whether this transition is Mode 10 gait phase-locked (`0x531a00`), where the outgoing clip
    /// stays locked to the incoming clip's relative frame offset `(0..len)` across 32 VBlanks.
    gait_phase_sync: bool,
}

/// Runtime animation state machine driving character skeletal pose evaluation.
#[derive(Debug, Clone)]
pub struct CharacterAnimationController {
    /// Current active state kind.
    current_state: AnimationStateKind,
    /// Clip configuration associated with current state.
    current_clip: AnimationClip,
    /// Playhead time in seconds within the active clip.
    clip_time: f32,
    /// Dynamic playback speed multiplier (`1.0` = clip's base FPS; scaled by stick tilt/speed for Walk/Back/Turn).
    playback_rate_scale: f32,
    /// Previous state during a crossfade transition, if blending.
    previous_state: Option<PreviousTransitionState>,
    /// Transition blend factor in `[0.0, 1.0]`, where `1.0` is fully transitioned to current state.
    blend_factor: f32,
    /// Default duration used by [`Self::transition_to`] (mutated only by [`Self::set_transition_duration`]).
    ///
    /// Kept separate from `active_blend_duration` so explicit Mode 10 (`32 / 60s`) or Mode 6
    /// (`1 / 60s`) transitions never leak their duration into subsequent `transition_to` calls.
    default_transition_duration: f32,
    /// Duration of the currently active crossfade transition in seconds.
    active_blend_duration: f32,
}

impl Default for CharacterAnimationController {
    fn default() -> Self {
        Self::new(AnimationStateKind::Idle, JamesBasicClips::IDLE)
    }
}

impl CharacterAnimationController {
    /// Creates a new character animation controller with the initial state and clip.
    ///
    /// Defaults both `default_transition_duration` and `active_blend_duration` to
    /// [`MODE4_POSE_BLEND_DURATION_SECS`] (`8 / 60.0s`), matching `SLUS_202.28`
    /// `shCharacterPlayingAnimeExecMain` (`0x00101f30`, `Chacter/anime.c:1349-1359`) and
    /// `sh2pc.exe` `FUN_00551bd0` (`0x00551bd0`, `sh2pc_00550000.c:1344-1356`,
    /// `case 3`: `0x200 * shGetDF()` to `0x1000` => 8 VBlanks).
    pub fn new(initial_state: AnimationStateKind, initial_clip: AnimationClip) -> Self {
        Self {
            current_state: initial_state,
            current_clip: initial_clip,
            clip_time: 0.0,
            playback_rate_scale: 1.0,
            previous_state: None,
            blend_factor: 1.0,
            default_transition_duration: MODE4_POSE_BLEND_DURATION_SECS,
            active_blend_duration: MODE4_POSE_BLEND_DURATION_SECS,
        }
    }

    /// Current active animation state.
    #[inline]
    pub fn state(&self) -> AnimationStateKind {
        self.current_state
    }

    /// Current active animation clip.
    #[inline]
    pub fn current_clip(&self) -> AnimationClip {
        self.current_clip
    }

    /// Current playhead position in seconds within active clip.
    #[inline]
    pub fn clip_time(&self) -> f32 {
        self.clip_time
    }

    /// Current playback rate multiplier (`1.0` = clip's base FPS).
    #[inline]
    pub fn playback_rate_scale(&self) -> f32 {
        self.playback_rate_scale
    }

    /// Effective playback rate in frames per second (`current_clip.fps * playback_rate_scale`).
    #[inline]
    pub fn effective_fps(&self) -> f32 {
        self.current_clip.fps * self.playback_rate_scale
    }

    /// Current relative frame offset (`0.0 .. frame_count`) within the active clip.
    #[inline]
    pub fn relative_frame_offset(&self) -> f32 {
        let abs_fps = self.current_clip.fps.abs();
        if abs_fps > 0.0 {
            let total = self.current_clip.frame_count() as f32;
            let raw = self.clip_time * abs_fps;
            if self.current_clip.looping && total > 0.0 {
                raw.rem_euclid(total)
            } else {
                raw.clamp(0.0, (total - 1.0).max(0.0))
            }
        } else {
            0.0
        }
    }

    /// Whether a pose/gait crossfade transition is currently active (`SLUS_202.28`
    /// `l_anime_flg_on(2)` checked by `PlayerEventMoveIsEnd` at `0x00283ed0`).
    #[inline]
    pub fn is_transitioning(&self) -> bool {
        self.previous_state.is_some()
    }

    /// Whether the active crossfade is currently using PS2 Mode 10 gait phase synchronization.
    #[inline]
    pub fn is_gait_phase_synced_blend(&self) -> bool {
        self.previous_state
            .as_ref()
            .is_some_and(|prev| prev.gait_phase_sync)
    }

    /// Returns `true` when a non-looping clip has reached the end of its duration
    /// (`shCharacterAnimeIsEnd` in `SLUS_202.28` `EventExecItem` `0x001aa260` case `5`
    /// and `EvSubItemGetAndAnim` `0x001ac470` step `8`).
    #[inline]
    pub fn is_clip_finished(&self) -> bool {
        if self.current_clip.looping {
            return false;
        }
        let clip_dur = self.current_clip.duration_seconds();
        clip_dur <= 0.0 || self.clip_time >= clip_dur
    }

    /// Sets the dynamic playback rate multiplier (`>= 0.0`).
    #[inline]
    pub fn set_playback_rate_scale(&mut self, scale: f32) {
        self.playback_rate_scale = scale.max(0.0);
    }

    /// Sets the default crossfade duration used by [`Self::transition_to`] (e.g. `0.1333s - 0.5333s`).
    #[inline]
    pub fn set_transition_duration(&mut self, duration_seconds: f32) {
        self.default_transition_duration = duration_seconds.max(0.001);
    }

    /// Transitions to a new animation state and clip using `default_transition_duration`.
    ///
    /// If the new state and clip match the current state, this is a no-op.
    pub fn transition_to(&mut self, new_state: AnimationStateKind, new_clip: AnimationClip) {
        let mode = BlendMode::PoseCrossfade {
            duration_secs: self.default_transition_duration,
        };
        self.transition_to_with_mode(new_state, new_clip, mode);
    }

    /// Transitions to a new animation state and clip using an explicit PS2 `BlendMode`
    /// (`Mode 2` Cut, `Mode 4`/`Mode 6` Pose Crossfade, or `Mode 10` Gait Phase Sync).
    pub fn transition_to_with_mode(
        &mut self,
        new_state: AnimationStateKind,
        new_clip: AnimationClip,
        blend_mode: BlendMode,
    ) {
        if self.current_state == new_state && self.current_clip == new_clip {
            return;
        }
        self.force_transition_to_with_mode(new_state, new_clip, blend_mode);
    }

    /// Transitions to `new_state` and `new_clip`, restarting playback from frame 0 even when
    /// `new_state` and `new_clip` match the currently active clip (used for consecutive attacks
    /// and damage flinches).
    pub fn force_transition_to_with_mode(
        &mut self,
        new_state: AnimationStateKind,
        new_clip: AnimationClip,
        blend_mode: BlendMode,
    ) {
        let old_state = self.current_state;
        let old_clip = self.current_clip;
        let old_time = self.clip_time;
        let old_rel_frame = self.relative_frame_offset();

        self.current_state = new_state;
        self.current_clip = new_clip;
        self.playback_rate_scale = 1.0;

        match blend_mode {
            BlendMode::Cut => {
                // Mode 2 (0x531a00): Immediate cut with zero crossfade
                self.previous_state = None;
                self.clip_time = 0.0;
                self.blend_factor = 1.0;
            }
            BlendMode::GaitPhaseSync { duration_secs }
                if old_clip.frame_count() == new_clip.frame_count() && new_clip.fps > 0.0 =>
            {
                // Mode 10 (0x531a00): 32-VBlank crossfade keeping identical stride phase across 24-frame gaits
                self.active_blend_duration = duration_secs.max(0.001);
                self.clip_time = old_rel_frame / new_clip.fps;
                self.blend_factor = 0.0;
                self.previous_state = Some(PreviousTransitionState {
                    _state: old_state,
                    clip: old_clip,
                    time: old_time,
                    gait_phase_sync: true,
                });
            }
            BlendMode::PoseCrossfade { duration_secs }
            | BlendMode::GaitPhaseSync { duration_secs } => {
                // Mode 4 / Mode 6 (`SLUS_202.28` `0x00101f30` `anime.c:1349-1439`):
                // snapshots outgoing pose at transition start and crossfades into incoming clip frame 0.
                self.active_blend_duration = duration_secs.max(0.001);
                self.clip_time = 0.0;
                self.blend_factor = 0.0;
                self.previous_state = Some(PreviousTransitionState {
                    _state: old_state,
                    clip: old_clip,
                    time: old_time,
                    gait_phase_sync: false,
                });
            }
        }
    }

    /// Applies a resolved `LocomotionAnimCommand` from [`super::LocomotionAnimationSync::resolve`].
    #[inline]
    pub fn apply_locomotion_command(&mut self, cmd: LocomotionAnimCommand) {
        self.transition_to_with_mode(cmd.state, cmd.clip, cmd.blend_mode);
        self.set_playback_rate_scale(cmd.playback_rate_scale);
    }

    /// Returns whether a pose-hold crossfade (`!gait_phase_sync`) is currently active.
    ///
    /// Covers both Mode 4 (`case '\x03'`, `8.0 / 60.0s`) and Mode 6 (`case '\x05'`,
    /// `MODE6_WEAPON_BLEND_DURATION_SECS = 1.0 / 60.0s`, `weapon_tables/resolver.rs:129-131`).
    #[inline]
    fn is_pose_hold_blend_active(&self) -> bool {
        self.previous_state
            .as_ref()
            .is_some_and(|prev| !prev.gait_phase_sync)
    }

    /// Computes `(effective_blend, post_blend_dt_wall)` for advancing `dt_wall` seconds.
    ///
    /// In Mode 4 (`case '\x03'`) and Mode 6 (`case '\x05'`) (`SLUS_202.28`
    /// `shCharacterPlayingAnimeExecMain` `0x00101f30`, `Chacter/anime.c:1349-1394`;
    /// `sh2pc.exe` `FUN_00551bd0` `0x00551bd0`, `sh2pc_00550000.c:1344-1523`), incoming
    /// playback stays held at frame 0 (`end_frame` for reverse clips) while `blend_factor < 1.0`
    /// and only advances by the post-blend wall-clock remainder once the blend completes.
    /// Mode 6 skips the `ctrl[6]` reset on completion in the binary, which is identical here
    /// because `clip_time` is already initialized and held at `0.0`.
    fn compute_blend_step(&self, dt_wall: f32) -> (f32, f32) {
        if self.blend_factor >= 1.0 {
            return (1.0, dt_wall);
        }
        let effective_blend = if self.active_blend_duration > 0.0 {
            (self.blend_factor + dt_wall / self.active_blend_duration).min(1.0)
        } else {
            1.0
        };
        if !self.is_pose_hold_blend_active() {
            return (effective_blend, dt_wall);
        }
        if effective_blend < 1.0 {
            (effective_blend, 0.0)
        } else {
            let remaining_blend_secs =
                (1.0 - self.blend_factor).max(0.0) * self.active_blend_duration.max(0.0);
            (effective_blend, (dt_wall - remaining_blend_secs).max(0.0))
        }
    }

    /// Advances the animation playhead by the specified delta time.
    pub fn update(&mut self, dt: Duration) {
        let dt_sec = dt.as_secs_f32();
        let pose_hold_active = self.is_pose_hold_blend_active();
        let (new_blend, advance_dt_wall) = self.compute_blend_step(dt_sec);

        // Advance blend factor in wall-clock time; on Mode 4/6 completion reset `clip_time` to 0.0
        // before applying any post-blend remainder, mirroring `anime.c:1376-1394` /
        // `sh2pc_00550000.c:1489-1515`. Note: `anime.c:1385` / `sh2pc_00550000.c:1498` also zero
        // `speed_add` (`*(short *)(ctrl + 9)`) on `case '\x03'` completion; Rust intentionally
        // preserves `playback_rate_scale` because callers set it per tick or right after `transition_to`.
        self.blend_factor = new_blend;
        if pose_hold_active {
            self.clip_time = 0.0;
        }
        if self.blend_factor >= 1.0 {
            self.previous_state = None;
        }

        // Advance active clip time scaled by playback_rate_scale:
        // - Mode 4/6 (`!gait_phase_sync`): `advance_dt_wall` is `0.0` until the blend finishes,
        //   then equals only the post-blend remainder.
        // - Mode 10 (`gait_phase_sync`) & unblended playback: advances by full `dt_sec`.
        let clip_dur = self.current_clip.duration_seconds();
        if clip_dur > 0.0 && advance_dt_wall > 0.0 {
            self.clip_time += advance_dt_wall * self.playback_rate_scale;
            if self.current_clip.looping {
                self.clip_time %= clip_dur;
            } else if self.clip_time >= clip_dur {
                self.clip_time = clip_dur;
            }
        }

        // Update previous clip time during blend:
        // - Mode 10 (`gait_phase_sync`, `anime.c:1441-1500`): lock outgoing clip's relative frame
        //   to active clip's relative frame across the 32-VBlank stride blend.
        // - Mode 4/6 (`!gait_phase_sync`, `anime.c:1359-1367,1403-1439`): freeze outgoing snapshot
        //   pose at transition start (`prev.time` stays constant) so run legs do not keep cycling
        //   while decelerating to Stand.
        let current_rel_frame = self.relative_frame_offset();
        if let Some(ref mut prev) = self.previous_state {
            if prev.gait_phase_sync && prev.clip.fps > 0.0 {
                prev.time = current_rel_frame / prev.clip.fps;
            }
        }
    }

    /// Computes the active track sampling frame indices and sub-frame interpolation alpha:
    /// returns `(frame_0, frame_1, alpha)`.
    pub fn evaluate_sample_cursor(&self) -> FrameCursor {
        Self::calc_cursor(&self.current_clip, self.clip_time)
    }

    /// Computes the continuous sub-tick sampling cursor `(frame_0, frame_1, alpha)` for
    /// high-refresh rendering (120–240 Hz+) given the simulation clock remainder `sim_alpha` in `[0.0, 1.0]`.
    pub fn evaluate_sample_cursor_at_alpha(&self, sim_alpha: f32) -> FrameCursor {
        let clamped_alpha = sim_alpha.clamp(0.0, 1.0);
        let sub_dt_wall = clamped_alpha * (1.0 / PS2_VBLANK_HZ);
        let pose_hold_active = self.is_pose_hold_blend_active();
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

    /// Computes sampling cursor for a given clip and playback time.
    ///
    /// When `clip.fps < 0.0` (negative PS2 `_AnimeInfo` speed such as weapon Lower or melee
    /// wall-bounce rebound), playback runs in reverse from `end_frame` down to `start_frame`.
    fn calc_cursor(clip: &AnimationClip, time: f32) -> FrameCursor {
        let total_frames = clip.frame_count();
        let abs_fps = clip.fps.abs();
        if total_frames <= 1 || abs_fps <= 0.0 {
            let f = if clip.is_reverse() {
                clip.end_frame
            } else {
                clip.start_frame
            };
            return (f, f, 0.0);
        }

        let raw_frame = (time * abs_fps).max(0.0);
        let frame_offset = raw_frame.floor() as u32;
        let alpha = raw_frame - raw_frame.floor();

        if clip.is_reverse() {
            if clip.looping {
                let off0 = frame_offset % total_frames;
                let off1 = (frame_offset + 1) % total_frames;
                let f0 = clip.end_frame - off0;
                let f1 = clip.end_frame - off1;
                (f0, f1, alpha)
            } else {
                let f0 = clip
                    .end_frame
                    .saturating_sub(frame_offset)
                    .max(clip.start_frame);
                let f1 = clip
                    .end_frame
                    .saturating_sub(frame_offset + 1)
                    .max(clip.start_frame);
                (f0, f1, alpha)
            }
        } else if clip.looping {
            let f0 = clip.start_frame + (frame_offset % total_frames);
            let f1 = clip.start_frame + ((frame_offset + 1) % total_frames);
            (f0, f1, alpha)
        } else {
            let f0 = (clip.start_frame + frame_offset).min(clip.end_frame);
            let f1 = (clip.start_frame + frame_offset + 1).min(clip.end_frame);
            (f0, f1, alpha)
        }
    }

    /// Returns the transition blending factor `(previous_cursor, current_cursor, blend_factor)`.
    ///
    /// When `blend_factor == 1.0`, only `current_cursor` is needed.
    pub fn evaluate_blended_cursor(&self) -> BlendedFrameCursor {
        let cur = self.evaluate_sample_cursor();
        let prev = self
            .previous_state
            .as_ref()
            .map(|prev| Self::calc_cursor(&prev.clip, prev.time));

        (prev, cur, self.blend_factor)
    }

    /// Returns the continuous sub-tick transition blending cursor `(previous_cursor, current_cursor, blend_factor)`
    /// interpolated by `sim_alpha` (`0.0..1.0`) between 60 Hz simulation ticks for 120–240 Hz+ rendering.
    pub fn evaluate_blended_cursor_at_alpha(&self, sim_alpha: f32) -> BlendedFrameCursor {
        let clamped_alpha = sim_alpha.clamp(0.0, 1.0);
        if clamped_alpha <= 0.0 {
            return self.evaluate_blended_cursor();
        }
        let sub_dt_wall = clamped_alpha * (1.0 / PS2_VBLANK_HZ);
        let cur = self.evaluate_sample_cursor_at_alpha(clamped_alpha);
        let (effective_blend, _) = self.compute_blend_step(sub_dt_wall);
        let prev = if effective_blend < 1.0 {
            self.previous_state.as_ref().map(|prev| {
                if prev.gait_phase_sync {
                    // In Mode 10 gait phase sync, outgoing relative frame is identical to current relative frame
                    let rel_frame = (cur.0 - self.current_clip.start_frame) as f32 + cur.2;
                    let total = prev.clip.frame_count();
                    let offset = (rel_frame.floor() as u32) % total.max(1);
                    let f0 = prev.clip.start_frame + offset;
                    let f1 = prev.clip.start_frame + ((offset + 1) % total.max(1));
                    (f0, f1, cur.2)
                } else {
                    // Mode 4/6 (`anime.c:1359-1367,1403-1439`): outgoing snapshot pose stays frozen.
                    Self::calc_cursor(&prev.clip, prev.time)
                }
            })
        } else {
            None
        };
        (prev, cur, effective_blend)
    }
}
