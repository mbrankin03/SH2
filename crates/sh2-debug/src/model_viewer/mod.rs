//! Interactive 3D Model, Animation, and Texture Viewer / Bestiary debug controller (`SH2-36` / `SH2-37`).
//!
//! Provides a 360-degree orbit camera, smooth turntable rotation, character/enemy/boss/weapon
//! catalog hot-swapping, equipment/hand-pose preset cycling, animation frame scrubbing,
//! playback speed control, and shading/texture inspection modes.

pub mod catalog;
pub mod modes;

pub use catalog::{ModelCategory, ModelViewerEntry, BESTIARY_CATALOG};
pub use modes::{OrbitCamera, StageLightingRig, TextureSourceMode, ViewerRenderMode};

use crate::subclips::{sub_clips_for_anm, ViewerSubClip};

/// Interactive state machine for the 3D Model, Animation, and Texture Viewer room (`SH2-36` / `SH2-37`).
#[derive(Debug, Clone)]
pub struct ModelViewerState {
    /// Index into [`BESTIARY_CATALOG`].
    pub selected_model_index: usize,
    /// Index into the active model's `anm_paths` list.
    pub selected_anm_index: usize,
    /// Optional index into the active `.anm` file's named PS2 sub-clips (`None` = play entire `.anm` track).
    pub selected_subclip_index: Option<usize>,
    /// Index into the active model's discovered `PoseVariantPreset` list (`0` = default PS2 active pose set).
    pub selected_pose_preset_index: usize,
    /// Total animation frames in the currently loaded `.anm` file.
    pub total_frames: usize,
    /// Continuous animation playhead position in frames `[0.0, total_frames)`.
    pub current_frame: f32,
    /// Whether animation playback is currently paused for frame-by-frame scrubbing.
    pub is_paused: bool,
    /// Playback speed multiplier (`-2.0` to `2.0`, default `1.0`).
    pub playback_speed: f32,
    /// Base animation framerate (30.0 FPS standard PS2 animation rate, or active sub-clip FPS).
    pub base_fps: f32,
    /// Whether the pedestal turntable auto-rotates the model continuously.
    pub turntable_enabled: bool,
    /// Current turntable rotation angle in radians around the vertical axis.
    pub turntable_yaw: f32,
    /// Turntable angular velocity in radians per second.
    pub turntable_speed: f32,
    /// Active shading / geometry inspection mode.
    pub render_mode: ViewerRenderMode,
    /// Whether wireframe overlay is drawn simultaneously over textured/clay modes.
    pub wireframe_overlay: bool,
    /// Whether bone skeleton and joint axes are drawn simultaneously over the mesh.
    pub skeleton_overlay: bool,
    /// Texture comparison toggle (4K AI Master vs SH2:EE HD vs Vanilla PS2).
    pub texture_source: TextureSourceMode,
    /// Active neutral stage lighting rig preset.
    pub lighting_rig: StageLightingRig,
    /// Orbit camera controller.
    pub camera: OrbitCamera,
}

impl Default for ModelViewerState {
    fn default() -> Self {
        Self::new()
    }
}

impl ModelViewerState {
    /// Initializes the Model Viewer focused on the first catalog entry (`hhh_jms`).
    pub fn new() -> Self {
        let mut camera = OrbitCamera::default();
        camera.reset_for_entry(&BESTIARY_CATALOG[0]);

        Self {
            selected_model_index: 0,
            selected_anm_index: 0,
            selected_subclip_index: None,
            selected_pose_preset_index: 0,
            total_frames: 1,
            current_frame: 0.0,
            is_paused: false,
            playback_speed: 1.0,
            base_fps: 30.0,
            turntable_enabled: false,
            turntable_yaw: 0.0,
            turntable_speed: 0.65,
            render_mode: ViewerRenderMode::Textured,
            wireframe_overlay: false,
            skeleton_overlay: false,
            texture_source: TextureSourceMode::Ai4kMaster,
            lighting_rig: StageLightingRig::StudioNeutral,
            camera,
        }
    }

    /// Returns the currently selected [`ModelViewerEntry`].
    pub fn current_entry(&self) -> &'static ModelViewerEntry {
        &BESTIARY_CATALOG[self.selected_model_index % BESTIARY_CATALOG.len()]
    }

    /// Returns the relative path of the currently selected `.anm` file, if any.
    pub fn current_anm_path(&self) -> Option<&'static str> {
        let entry = self.current_entry();
        if entry.anm_paths.is_empty() {
            None
        } else {
            Some(entry.anm_paths[self.selected_anm_index % entry.anm_paths.len()])
        }
    }

    /// Returns the slice of named PS2 sub-clips defined for the active `(model, anm)` pair.
    pub fn available_subclips(&self) -> &'static [ViewerSubClip] {
        let entry = self.current_entry();
        if let Some(anm_path) = self.current_anm_path() {
            sub_clips_for_anm(entry.id, anm_path)
        } else {
            &[]
        }
    }

    /// Returns the currently selected [`ViewerSubClip`], if any.
    pub fn active_subclip(&self) -> Option<ViewerSubClip> {
        let idx = self.selected_subclip_index?;
        let subclips = self.available_subclips();
        subclips.get(idx).copied()
    }

    /// Cycles `selected_pose_preset_index` across `0..preset_count` and returns the new index.
    pub fn cycle_pose_preset(&mut self, preset_count: usize) -> usize {
        if preset_count <= 1 {
            self.selected_pose_preset_index = 0;
        } else {
            self.selected_pose_preset_index = (self.selected_pose_preset_index + 1) % preset_count;
        }
        self.selected_pose_preset_index
    }

    /// Returns `true` if the active `.anm` is the shared 8-weapon pose lookup table (`jms_weapon.anm`),
    /// where each frame `0..=7` belongs to a different weapon's 2-bone proportions and must stay
    /// locked to the active weapon's dedicated pose sub-clip.
    fn is_shared_weapon_pose_table(&self) -> bool {
        self.current_anm_path() == Some("data/chr/wp/jms_weapon.anm")
            && !self.available_subclips().is_empty()
    }

    fn apply_default_subclip_for_current_anm(&mut self) {
        if self.is_shared_weapon_pose_table() {
            self.selected_subclip_index = Some(0);
            if let Some(sc) = self.active_subclip() {
                self.current_frame = sc.clip.start_frame as f32;
                self.base_fps = sc.clip.fps;
            }
        } else {
            self.selected_subclip_index = None;
            self.base_fps = 30.0;
            self.current_frame = 0.0;
        }
    }

    /// Cycles to the next named PS2 sub-clip within the active `.anm` file, wrapping back to
    /// `None` ("ALL FRAMES") after the last sub-clip.
    pub fn next_subclip(&mut self) {
        let subclips = self.available_subclips();
        if subclips.is_empty() {
            self.selected_subclip_index = None;
            self.base_fps = 30.0;
            return;
        }
        if self.is_shared_weapon_pose_table() {
            self.selected_subclip_index = Some(0);
            if let Some(sc) = self.active_subclip() {
                self.current_frame = sc.clip.start_frame as f32;
                self.base_fps = sc.clip.fps;
            }
            return;
        }
        self.selected_subclip_index = match self.selected_subclip_index {
            None => Some(0),
            Some(i) if i + 1 < subclips.len() => Some(i + 1),
            Some(_) => None,
        };
        if let Some(sc) = self.active_subclip() {
            self.current_frame = sc.clip.start_frame as f32;
            self.base_fps = sc.clip.fps;
        } else {
            self.current_frame = 0.0;
            self.base_fps = 30.0;
        }
    }

    /// Cycles to the previous named PS2 sub-clip within the active `.anm` file.
    pub fn prev_subclip(&mut self) {
        let subclips = self.available_subclips();
        if subclips.is_empty() {
            self.selected_subclip_index = None;
            self.base_fps = 30.0;
            return;
        }
        if self.is_shared_weapon_pose_table() {
            self.selected_subclip_index = Some(0);
            if let Some(sc) = self.active_subclip() {
                self.current_frame = sc.clip.start_frame as f32;
                self.base_fps = sc.clip.fps;
            }
            return;
        }
        self.selected_subclip_index = match self.selected_subclip_index {
            None => Some(subclips.len() - 1),
            Some(0) => None,
            Some(i) => Some(i - 1),
        };
        if let Some(sc) = self.active_subclip() {
            self.current_frame = sc.clip.start_frame as f32;
            self.base_fps = sc.clip.fps;
        } else {
            self.current_frame = 0.0;
            self.base_fps = 30.0;
        }
    }

    /// Selects a model by matching its CLI name or substring (case-insensitive).
    /// Prioritizes exact `id` match, then `id` substring match, then `display_name` substring match.
    /// Returns `true` if a matching model was found.
    pub fn select_by_name(&mut self, query: &str) -> bool {
        let q = query.trim().to_ascii_lowercase();
        if q.is_empty() {
            return false;
        }

        // 1. Exact ID match first
        for (idx, entry) in BESTIARY_CATALOG.iter().enumerate() {
            if entry.id.eq_ignore_ascii_case(&q) {
                self.set_model_index(idx);
                return true;
            }
        }

        // 2. Substring match against ID
        for (idx, entry) in BESTIARY_CATALOG.iter().enumerate() {
            if entry.id.to_ascii_lowercase().contains(&q) {
                self.set_model_index(idx);
                return true;
            }
        }

        // 3. Substring match against display name
        for (idx, entry) in BESTIARY_CATALOG.iter().enumerate() {
            if entry.display_name.to_ascii_lowercase().contains(&q) {
                self.set_model_index(idx);
                return true;
            }
        }

        false
    }

    /// Sets the active model index and resets animation clip, pose preset, and camera framing.
    pub fn set_model_index(&mut self, index: usize) {
        self.selected_model_index = index % BESTIARY_CATALOG.len();
        self.selected_anm_index = 0;
        self.selected_pose_preset_index = 0;
        self.apply_default_subclip_for_current_anm();
        self.camera.reset_for_entry(self.current_entry());
    }

    /// Cycles to the next model in the Bestiary catalog.
    pub fn next_model(&mut self) {
        let next = (self.selected_model_index + 1) % BESTIARY_CATALOG.len();
        self.set_model_index(next);
    }

    /// Cycles to the previous model in the Bestiary catalog.
    pub fn prev_model(&mut self) {
        let prev = if self.selected_model_index == 0 {
            BESTIARY_CATALOG.len() - 1
        } else {
            self.selected_model_index - 1
        };
        self.set_model_index(prev);
    }

    /// Cycles to the next `.anm` animation file for the active model.
    pub fn next_animation_clip(&mut self) {
        let count = self.current_entry().anm_paths.len().max(1);
        self.selected_anm_index = (self.selected_anm_index + 1) % count;
        self.apply_default_subclip_for_current_anm();
    }

    /// Cycles to the previous `.anm` animation file for the active model.
    pub fn prev_animation_clip(&mut self) {
        let count = self.current_entry().anm_paths.len().max(1);
        if self.selected_anm_index == 0 {
            self.selected_anm_index = count - 1;
        } else {
            self.selected_anm_index -= 1;
        }
        self.apply_default_subclip_for_current_anm();
    }

    /// Updates total frame count when a new `.anm` file is loaded.
    pub fn set_total_frames(&mut self, frames: usize) {
        self.total_frames = frames.max(1);
        self.current_frame = self.current_frame.rem_euclid(self.total_frames as f32);
    }

    /// Toggles animation play/pause state.
    pub fn toggle_pause(&mut self) {
        self.is_paused = !self.is_paused;
    }

    /// Steps animation playhead forward or backward by `delta_frames` (automatically pauses).
    pub fn step_frame(&mut self, delta_frames: i32) {
        self.is_paused = true;
        if let Some(sc) = self.active_subclip() {
            let start = (sc.clip.start_frame as usize).min(self.total_frames.saturating_sub(1));
            let end = (sc.clip.end_frame as usize).min(self.total_frames.saturating_sub(1));
            let span = (end.saturating_sub(start) + 1).max(1) as f32;
            let rel =
                (self.current_frame.floor() - start as f32 + delta_frames as f32).rem_euclid(span);
            self.current_frame = start as f32 + rel;
        } else {
            let total = self.total_frames.max(1) as f32;
            self.current_frame =
                (self.current_frame.floor() + delta_frames as f32).rem_euclid(total);
        }
    }

    /// Adjusts playback speed multiplier within `[-2.0, 2.0]`.
    pub fn adjust_playback_speed(&mut self, delta: f32) {
        let next = ((self.playback_speed + delta) * 10.0).round() / 10.0;
        self.playback_speed = next.clamp(-2.0, 2.0);
    }

    /// Toggles reverse playback direction.
    pub fn reverse_playback(&mut self) {
        self.playback_speed = -self.playback_speed;
    }

    /// Advances animation playhead and turntable rotation by `dt` seconds.
    pub fn tick(&mut self, dt: f32) {
        if self.turntable_enabled {
            self.turntable_yaw =
                (self.turntable_yaw + self.turntable_speed * dt) % std::f32::consts::TAU;
        }

        if !self.is_paused && self.total_frames > 1 {
            if let Some(sc) = self.active_subclip() {
                let start = (sc.clip.start_frame as usize).min(self.total_frames - 1) as f32;
                let end = (sc.clip.end_frame as usize).min(self.total_frames - 1) as f32;
                let span = (end - start).max(0.0);
                if span <= f32::EPSILON {
                    self.current_frame = start;
                } else {
                    let frame_delta = sc.clip.fps * self.playback_speed * dt;
                    let rel = (self.current_frame - start + frame_delta).rem_euclid(span);
                    self.current_frame = start + rel;
                }
            } else {
                let total = self.total_frames as f32;
                let frame_delta = self.base_fps * self.playback_speed * dt;
                self.current_frame = (self.current_frame + frame_delta).rem_euclid(total);
            }
        }
    }

    /// Returns `(frame_0, frame_1, interpolation_alpha)` for sampling the active animation track.
    pub fn sample_cursor(&self) -> (usize, usize, f32) {
        if self.total_frames <= 1 {
            return (0, 0, 0.0);
        }
        if let Some(sc) = self.active_subclip() {
            let start = (sc.clip.start_frame as usize).min(self.total_frames - 1);
            let end = (sc.clip.end_frame as usize).min(self.total_frames - 1);
            let f0 = (self.current_frame.floor() as usize).clamp(start, end);
            let f1 = if f0 >= end {
                if sc.clip.looping {
                    start
                } else {
                    end
                }
            } else {
                f0 + 1
            };
            let alpha = (self.current_frame - self.current_frame.floor()).clamp(0.0, 1.0);
            (f0, f1, alpha)
        } else {
            let f0 = (self.current_frame.floor() as usize) % self.total_frames;
            let f1 = (f0 + 1) % self.total_frames;
            let alpha = (self.current_frame - self.current_frame.floor()).clamp(0.0, 1.0);
            (f0, f1, alpha)
        }
    }
}

#[cfg(test)]
mod tests;
