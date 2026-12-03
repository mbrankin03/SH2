//! Interactive Creature Grapple Animation & Elevation Debug Room (`SH2-57`).
//!
//! Provides a dedicated inspection room to view and debug pairwise creature grapple
//! animations (James Sunderland vs. Flesh Lips, Mary Boss, Pyramid Head, Abstract Daddy,
//! Lying Figure, and Creeper). Features a 360-degree free orbit / flying perspective
//! identical to the 3D Model Viewer, frame scrubbing, playback speed control, interactive
//! real-time James elevation adjustments, and bone skeleton / wireframe overlays.

use glam::Vec3;
use sh2_core::animation::AnimationClip;

use crate::model_viewer::OrbitCamera;

mod catalog;
mod sources;
#[cfg(test)]
mod tests;

pub use catalog::{GrapplePairEntry, GRAPPLE_CATALOG, JAMES_MASTER_CLIP_CATALOG};
pub use sources::{generate_clips_for_source, JamesAnmSource};

/// Interactive state controller for the Grapple Animation Room.
#[derive(Debug, Clone)]
pub struct GrappleViewerState {
    /// Index into [`GRAPPLE_CATALOG`].
    pub selected_index: usize,
    /// Orbit / flight camera centered on the grapple contact point.
    pub camera: OrbitCamera,
    /// Whether animation playback is paused for frame-by-frame scrubbing.
    pub is_paused: bool,
    /// Playback speed multiplier (default 1.0, e.g. 0.25x, 0.5x, 1.0x, 2.0x).
    pub playback_speed: f32,
    /// Continuous playhead time for creature animation (in seconds).
    pub enemy_time: f32,
    /// Continuous playhead time for James animation (in seconds).
    pub james_time: f32,
    /// Interactive vertical elevation adjustment for James (in mm, where $-Y$ is up).
    pub james_y_offset: f32,
    /// Interactive vertical elevation adjustment for Creature (in mm).
    pub enemy_y_offset: f32,
    /// Interactive horizontal $Z$ distance offset between characters (in mm).
    pub relative_z_offset: f32,
    /// Active alternative creature clip index (0 = default).
    pub alt_enemy_clip_idx: usize,
    /// Active alternative James clip index (0 = default).
    pub alt_james_clip_idx: usize,
    /// Active ANM source file for James Sunderland.
    pub active_anm_source: JamesAnmSource,
    /// Active clip index within the active ANM source file.
    pub active_clip_idx: usize,
    /// Index into [`JAMES_MASTER_CLIP_CATALOG`] for full browser cycling.
    pub james_catalog_idx: usize,
    /// Whether free timeline scrubbing mode is currently active.
    pub is_free_scrubbing: bool,
    /// Start frame for free timeline scrubbing.
    pub scrub_start_frame: u32,
    /// Window duration for free timeline scrubbing (in frames).
    pub scrub_window_len: u32,
    /// Manual ANM source override (None = use clip's source).
    pub anm_source_override: Option<JamesAnmSource>,
    /// Cached clip list for the active ANM source to avoid per-frame heap allocations.
    cached_source_clips: Vec<(String, AnimationClip)>,
    /// Whether wireframe mesh overlay is displayed.
    pub wireframe_overlay: bool,
    /// Whether bone skeleton overlay is displayed.
    pub skeleton_overlay: bool,
}

impl Default for GrappleViewerState {
    fn default() -> Self {
        Self::new()
    }
}

impl GrappleViewerState {
    /// Initialize with the first catalog entry (Flesh Lips overhead choke).
    pub fn new() -> Self {
        let initial_src = GRAPPLE_CATALOG[0].james_anm_source;
        let mut state = Self {
            selected_index: 0,
            camera: OrbitCamera::default(),
            is_paused: false,
            playback_speed: 1.0,
            enemy_time: 0.0,
            james_time: 0.0,
            james_y_offset: 0.0,
            enemy_y_offset: 0.0,
            relative_z_offset: 0.0,
            alt_enemy_clip_idx: 0,
            alt_james_clip_idx: 0,
            active_anm_source: initial_src,
            active_clip_idx: 0,
            james_catalog_idx: 0,
            is_free_scrubbing: false,
            scrub_start_frame: 0,
            scrub_window_len: 25,
            anm_source_override: None,
            cached_source_clips: Vec::new(),
            wireframe_overlay: false,
            skeleton_overlay: false,
        };
        state.reset_for_current_entry();
        state
    }

    /// Reset camera framing and elevation offsets when selecting a new encounter.
    pub fn reset_for_current_entry(&mut self) {
        let entry = self.current_entry();
        self.camera.yaw = 0.0;
        self.camera.pitch = 0.12;
        self.camera.distance = entry.camera_distance;
        self.camera.target = Vec3::new(0.0, entry.camera_target_y, 0.0);
        self.james_y_offset = entry.default_james_y_offset;
        self.enemy_y_offset = entry.default_enemy_y_offset;
        self.relative_z_offset = 0.0;
        self.enemy_time = 0.0;
        self.james_time = 0.0;
        self.alt_enemy_clip_idx = 0;
        self.alt_james_clip_idx = 0;
        self.is_free_scrubbing = false;
        self.scrub_start_frame = 0;
        self.anm_source_override = None;

        // Auto-select the entry's declared authentic James ANM source and matching clip
        self.active_anm_source = entry.james_anm_source;
        self.cached_source_clips = generate_clips_for_source(self.active_anm_source);
        self.active_clip_idx = self
            .cached_source_clips
            .iter()
            .position(|(_, c)| {
                c.start_frame == entry.james_clip.start_frame
                    && c.end_frame == entry.james_clip.end_frame
            })
            .unwrap_or(0);
        self.james_catalog_idx = self.active_clip_idx;
    }

    /// Current grapple entry descriptor.
    pub fn current_entry(&self) -> &'static GrapplePairEntry {
        &GRAPPLE_CATALOG[self.selected_index % GRAPPLE_CATALOG.len()]
    }

    /// Active creature animation clip (taking alternative selection into account).
    pub fn active_enemy_clip(&self) -> AnimationClip {
        let entry = self.current_entry();
        if self.alt_enemy_clip_idx == 0 || entry.alt_enemy_clips.is_empty() {
            entry.enemy_clip
        } else {
            entry.alt_enemy_clips[(self.alt_enemy_clip_idx - 1) % entry.alt_enemy_clips.len()].0
        }
    }

    /// Active creature clip label.
    pub fn active_enemy_clip_name(&self) -> &'static str {
        let entry = self.current_entry();
        if self.alt_enemy_clip_idx == 0 || entry.alt_enemy_clips.is_empty() {
            entry.enemy_clip_name
        } else {
            entry.alt_enemy_clips[(self.alt_enemy_clip_idx - 1) % entry.alt_enemy_clips.len()].1
        }
    }

    /// Active James animation clip (taking active ANM file clips or free scrub window into account).
    pub fn active_james_clip(&self) -> AnimationClip {
        if self.is_free_scrubbing {
            AnimationClip::new(
                self.scrub_start_frame,
                self.scrub_start_frame + self.scrub_window_len.max(1) - 1,
                15.0,
                true,
            )
        } else {
            let clips = self.active_source_clips();
            if clips.is_empty() {
                AnimationClip::new(0, 20, 15.0, true)
            } else {
                clips[self.active_clip_idx % clips.len()].1
            }
        }
    }

    /// Active James clip label.
    pub fn active_james_clip_name(&self) -> String {
        if self.is_free_scrubbing {
            format!(
                "[Free Scrub] Frames {}..={} (Win: {})",
                self.scrub_start_frame,
                self.scrub_start_frame + self.scrub_window_len.max(1) - 1,
                self.scrub_window_len
            )
        } else {
            let clips = self.active_source_clips();
            if clips.is_empty() {
                "No clips".to_string()
            } else {
                let idx = self.active_clip_idx % clips.len();
                let (ref name, clip) = clips[idx];
                format!(
                    "[{}/{}] {} ({}..={})",
                    idx + 1,
                    clips.len(),
                    name,
                    clip.start_frame,
                    clip.end_frame
                )
            }
        }
    }

    /// All animation clips available in the currently selected James ANM file (zero-allocation cached slice).
    pub fn active_source_clips(&self) -> &[(String, AnimationClip)] {
        &self.cached_source_clips
    }

    /// Active James ANM source (basic vs hospital vs hotel vs other stage files).
    pub fn active_james_anm_source(&self) -> JamesAnmSource {
        if let Some(src) = self.anm_source_override {
            src
        } else {
            self.active_anm_source
        }
    }

    /// Cycle to next creature grapple encounter.
    pub fn next_entry(&mut self) {
        self.selected_index = (self.selected_index + 1) % GRAPPLE_CATALOG.len();
        self.reset_for_current_entry();
    }

    /// Cycle to previous creature grapple encounter.
    pub fn prev_entry(&mut self) {
        if self.selected_index == 0 {
            self.selected_index = GRAPPLE_CATALOG.len() - 1;
        } else {
            self.selected_index -= 1;
        }
        self.reset_for_current_entry();
    }

    /// Cycle creature clip variant.
    pub fn cycle_enemy_clip(&mut self) {
        let entry = self.current_entry();
        let total_variants = 1 + entry.alt_enemy_clips.len();
        self.alt_enemy_clip_idx = (self.alt_enemy_clip_idx + 1) % total_variants;
        self.enemy_time = 0.0;
    }

    /// Cycle James clip forward in the active ANM file.
    pub fn next_james_clip(&mut self) {
        let count = self.active_source_clips().len();
        if count > 0 {
            self.active_clip_idx = (self.active_clip_idx + 1) % count;
        }
        self.james_catalog_idx = self.active_clip_idx;
        self.james_time = 0.0;
        if self.is_free_scrubbing {
            self.scrub_start_frame = self.active_james_clip().start_frame;
        }
    }

    /// Cycle James clip backward in the active ANM file.
    pub fn prev_james_clip(&mut self) {
        let count = self.active_source_clips().len();
        if count > 0 {
            if self.active_clip_idx == 0 {
                self.active_clip_idx = count - 1;
            } else {
                self.active_clip_idx -= 1;
            }
        }
        self.james_catalog_idx = self.active_clip_idx;
        self.james_time = 0.0;
        if self.is_free_scrubbing {
            self.scrub_start_frame = self.active_james_clip().start_frame;
        }
    }

    /// Cycle James clip variant (calls next_james_clip).
    pub fn cycle_james_clip(&mut self) {
        self.next_james_clip();
    }

    /// Cycle active ANM source through all 15 major files.
    pub fn cycle_anm_source(&mut self, forward: bool) {
        let all = JamesAnmSource::all();
        let cur = all
            .iter()
            .position(|&s| s == self.active_james_anm_source())
            .unwrap_or(0);
        let next = if forward {
            (cur + 1) % all.len()
        } else if cur == 0 {
            all.len() - 1
        } else {
            cur - 1
        };
        self.anm_source_override = Some(all[next]);
        self.active_anm_source = all[next];
        self.cached_source_clips = generate_clips_for_source(all[next]);
        self.active_clip_idx = 0;
        self.james_catalog_idx = 0;
        self.james_time = 0.0;
        if self.is_free_scrubbing {
            self.scrub_start_frame = 0;
        }
    }

    /// Toggle free timeline scrubbing mode.
    pub fn toggle_scrub_mode(&mut self) {
        self.is_free_scrubbing = !self.is_free_scrubbing;
        if self.is_free_scrubbing {
            self.scrub_start_frame = self.active_james_clip().start_frame;
        }
        self.james_time = 0.0;
    }

    /// Shift free scrubbing window by `frames`.
    pub fn scrub_shift(&mut self, frames: i32) {
        if frames < 0 {
            self.scrub_start_frame = self.scrub_start_frame.saturating_sub((-frames) as u32);
        } else {
            self.scrub_start_frame = (self.scrub_start_frame + frames as u32).min(3000);
        }
        self.james_time = 0.0;
    }

    /// Jump free scrub window to frame 0.
    pub fn scrub_jump_start(&mut self) {
        self.scrub_start_frame = 0;
        self.james_time = 0.0;
    }

    /// Jump free scrub window towards end of file.
    pub fn scrub_jump_end(&mut self, max_frame: u32) {
        self.scrub_start_frame = max_frame.saturating_sub(self.scrub_window_len);
        self.james_time = 0.0;
    }

    /// Adjust free scrub window length.
    pub fn scrub_adjust_window(&mut self, delta: i32) {
        if delta < 0 {
            self.scrub_window_len = self.scrub_window_len.saturating_sub((-delta) as u32).max(5);
        } else {
            self.scrub_window_len = (self.scrub_window_len + delta as u32).min(200);
        }
        self.james_time = 0.0;
    }

    /// Toggle play / pause state.
    pub fn toggle_pause(&mut self) {
        self.is_paused = !self.is_paused;
    }

    /// Step playback by one frame forward or backward.
    pub fn step_frame(&mut self, forward: bool) {
        self.is_paused = true;
        let e_clip = self.active_enemy_clip();
        let j_clip = self.active_james_clip();
        let e_dt = 1.0 / e_clip.fps.max(1.0);
        let j_dt = 1.0 / j_clip.fps.max(1.0);

        if forward {
            self.enemy_time += e_dt;
            self.james_time += j_dt;
        } else {
            self.enemy_time = (self.enemy_time - e_dt).max(0.0);
            self.james_time = (self.james_time - j_dt).max(0.0);
        }
    }

    /// Adjust playback speed multiplier.
    pub fn adjust_speed(&mut self, increase: bool) {
        let speeds = [0.1, 0.25, 0.5, 1.0, 1.5, 2.0];
        let cur_idx = speeds
            .iter()
            .position(|&s| (s - self.playback_speed).abs() < 0.05)
            .unwrap_or(3);
        if increase && cur_idx + 1 < speeds.len() {
            self.playback_speed = speeds[cur_idx + 1];
        } else if !increase && cur_idx > 0 {
            self.playback_speed = speeds[cur_idx - 1];
        }
    }

    /// Interactively adjust James's vertical elevation (in mm).
    pub fn adjust_james_elevation(&mut self, delta_y: f32) {
        self.james_y_offset += delta_y;
    }

    /// Interactively adjust horizontal distance between characters (in mm).
    pub fn adjust_relative_distance(&mut self, delta_z: f32) {
        self.relative_z_offset += delta_z;
    }

    /// Advance playheads by `dt_sec`.
    pub fn tick(&mut self, dt_sec: f32) {
        if !self.is_paused {
            let eff_dt = dt_sec * self.playback_speed;
            self.enemy_time += eff_dt;
            self.james_time += eff_dt;
        }
    }

    /// Sample interpolated frame cursor for creature animation.
    pub fn sample_enemy_cursor(&self, total_frames: usize) -> (usize, usize, f32) {
        let clip = self.active_enemy_clip();
        self.sample_clip_cursor(&clip, self.enemy_time, total_frames)
    }

    /// Sample interpolated frame cursor for James animation.
    pub fn sample_james_cursor(&self, total_frames: usize) -> (usize, usize, f32) {
        let clip = self.active_james_clip();
        self.sample_clip_cursor(&clip, self.james_time, total_frames)
    }

    fn sample_clip_cursor(
        &self,
        clip: &AnimationClip,
        time: f32,
        total_frames: usize,
    ) -> (usize, usize, f32) {
        if total_frames == 0 {
            return (0, 0, 0.0);
        }
        let frame_span = clip.frame_count() as f32;
        if frame_span <= 1.0 {
            let f = (clip.start_frame as usize) % total_frames;
            return (f, f, 0.0);
        }

        let raw_frame_offset = time * clip.fps;
        let local_frame = if clip.looping {
            raw_frame_offset % frame_span
        } else {
            raw_frame_offset.min(frame_span - 1.0)
        };

        let abs_frame = clip.start_frame as f32 + local_frame;
        let f0 = (abs_frame.floor() as usize) % total_frames;
        let f1 = if clip.looping {
            (clip.start_frame as usize
                + (((abs_frame.floor() as u32).saturating_sub(clip.start_frame) + 1)
                    % (frame_span as u32)) as usize)
                % total_frames
        } else {
            ((abs_frame.floor() as usize + 1).min(clip.end_frame as usize)) % total_frames
        };
        let alpha = abs_frame.fract();

        (f0, f1, alpha)
    }

    /// Current fractional frame index of the creature animation.
    pub fn enemy_current_frame(&self) -> f32 {
        let clip = self.active_enemy_clip();
        let frame_span = clip.frame_count() as f32;
        if frame_span <= 1.0 {
            clip.start_frame as f32
        } else {
            let raw_offset = self.enemy_time * clip.fps;
            let local_frame = if clip.looping {
                raw_offset % frame_span
            } else {
                raw_offset.min(frame_span - 1.0)
            };
            clip.start_frame as f32 + local_frame
        }
    }

    /// Current fractional frame index of James's animation.
    pub fn james_current_frame(&self) -> f32 {
        let clip = self.active_james_clip();
        let frame_span = clip.frame_count() as f32;
        if frame_span <= 1.0 {
            clip.start_frame as f32
        } else {
            let raw_offset = self.james_time * clip.fps;
            let local_frame = if clip.looping {
                raw_offset % frame_span
            } else {
                raw_offset.min(frame_span - 1.0)
            };
            clip.start_frame as f32 + local_frame
        }
    }
}
