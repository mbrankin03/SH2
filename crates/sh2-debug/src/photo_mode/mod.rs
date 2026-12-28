//! Real-Time 6-DOF Photo Mode & `.dds` Cutscene Director Inspector (`SH2-89`).
//!
//! Strictly gated behind `DebugOptions::enable_photo_mode` (default `false`) so 1:1 Vanilla PS2
//! gameplay and cutscenes are completely unaffected unless explicitly enabled by the user.

pub mod camera;
pub mod director;
pub mod overrides;

#[cfg(test)]
mod tests;

pub use camera::{
    focal_mm_from_fov_y, fov_y_from_focal_mm, PhotoCamera, PhotoCameraMode, RoomBoundsAabb,
    PHOTO_DEFAULT_ORBIT_DIST_MM, PHOTO_DEFAULT_SPEED_MM_PER_SEC, PHOTO_FOCAL_MAX_MM,
    PHOTO_FOCAL_MIN_MM, PHOTO_ORBIT_MAX_DIST_MM, PHOTO_ORBIT_MIN_DIST_MM, PHOTO_PITCH_MAX_RAD,
    PHOTO_ROLL_MAX_DEG, PHOTO_SENSOR_HEIGHT_MM,
};
pub use director::{
    compute_aspect_rect, compute_director_voice_sync, compute_director_voice_sync_with_seek,
    compute_safe_frame_rects, DirectorAction, DirectorActorSummary, DirectorCameraReadout,
    DirectorInspectorState, DirectorVoiceSync, SafeFrameGuide, SafeFrameRect,
};
pub use overrides::{
    PhotoAtmosphereOverrides, PHOTO_FOG_COLOR_PRESETS, PHOTO_FOG_DENSITY_MAX, PHOTO_FOG_DENSITY_MIN,
};

use glam::Vec3;
use sh2_core::cutscene::DramaDemoPlayer;

/// Duration in seconds for Photo Mode toast banners (e.g. screenshot saved confirmation).
pub const PHOTO_TOAST_DURATION_SECS: f32 = 3.0;

/// Active panel tab in the Photo Mode HUD.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PhotoModeTab {
    /// 6-DOF camera mode, focal length, roll, move speed, and optional room AABB clamp.
    #[default]
    Camera,
    /// Non-destructive fog, flashlight, film grain, vignette, and HUD visibility overrides.
    Atmosphere,
    /// `.dds` cutscene pause, `-1`/`+1` frame stepping, scrubbing, actor bone/cluster readout, and safe-frame guides.
    Director,
}

impl PhotoModeTab {
    /// Human-readable tab label.
    #[inline]
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Camera => "CAMERA",
            Self::Atmosphere => "ATMOSPHERE",
            Self::Director => "DIRECTOR",
        }
    }

    /// Cycles to the next tab (skips `Director` when not inside a `.dds` cutscene unless requested).
    #[must_use]
    pub const fn next(self, in_cutscene: bool) -> Self {
        match (self, in_cutscene) {
            (Self::Camera, _) => Self::Atmosphere,
            (Self::Atmosphere, true) => Self::Director,
            (Self::Atmosphere, false) => Self::Camera,
            (Self::Director, _) => Self::Camera,
        }
    }

    /// Cycles to the previous tab.
    #[must_use]
    pub const fn prev(self, in_cutscene: bool) -> Self {
        match (self, in_cutscene) {
            (Self::Camera, true) => Self::Director,
            (Self::Camera, false) => Self::Atmosphere,
            (Self::Atmosphere, _) => Self::Camera,
            (Self::Director, _) => Self::Atmosphere,
        }
    }
}

/// Top-level runtime state for Real-Time 6-DOF Photo Mode & Director Inspector (`SH2-89`).
#[derive(Debug, Clone, Default)]
pub struct PhotoModeState {
    /// Whether Photo Mode is currently active (`F11` toggle when `DebugOptions::enable_photo_mode` is `true`).
    pub active: bool,
    /// Active 6-DOF Photo Mode camera.
    pub camera: PhotoCamera,
    /// Snapshot of the camera on entry (for Reset Camera).
    pub initial_camera: PhotoCamera,
    /// Non-destructive live atmosphere, lighting, and post-processing overrides.
    pub overrides: PhotoAtmosphereOverrides,
    /// `.dds` cutscene Director Inspector state & telemetry.
    pub director: DirectorInspectorState,
    /// Currently selected Photo Mode control tab.
    pub active_tab: PhotoModeTab,
    /// Selected row index within `active_tab`.
    pub selected_row: usize,
    /// Whether Photo Mode was entered during an active `.dds` cutscene.
    pub in_cutscene: bool,
    /// Single-frame flag requesting an unobstructed swapchain PNG screenshot capture.
    pub pending_screenshot: bool,
    /// Transient confirmation banner text (e.g. `"Saved screenshots/photo_...png"`).
    pub toast_message: Option<String>,
    /// Remaining toast lifetime in seconds.
    pub toast_timer_secs: f32,
    /// Monotonic revision counter bumped on any UI-visible mutation.
    pub revision: u64,
}

impl PhotoModeState {
    /// Enters Photo Mode, initializing the 6-DOF camera seamlessly from the current gameplay or
    /// `.dds` cutscene camera and resetting all non-destructive overrides to clean defaults.
    pub fn enter(
        &mut self,
        eye: Vec3,
        target: Vec3,
        roll_rad: f32,
        fov_y_rad: f32,
        cutscene_player: Option<&DramaDemoPlayer>,
    ) {
        let cam = PhotoCamera::from_active_camera(eye, target, roll_rad, fov_y_rad);
        self.camera = cam;
        self.initial_camera = cam;
        self.overrides.reset();
        self.active = true;
        self.selected_row = 0;
        self.pending_screenshot = false;

        if let Some(player) = cutscene_player {
            self.in_cutscene = true;
            self.active_tab = PhotoModeTab::Director;
            self.director.show_overlay = true;
            self.director.cutscene_paused = true;
            self.director.safe_frame_guide = SafeFrameGuide::Aspect4x3;
            self.director.pending_action = None;
            self.director.voice_resync_pending = false;
            self.director.sync_from_player(player);
        } else {
            self.in_cutscene = false;
            self.active_tab = PhotoModeTab::Camera;
            self.director.show_overlay = false;
            self.director.cutscene_paused = false;
            self.director.safe_frame_guide = SafeFrameGuide::Off;
            self.director.pending_action = None;
            self.director.voice_resync_pending = false;
        }
        self.mark_dirty();
    }

    /// Exits Photo Mode cleanly, restoring all non-destructive overrides so gameplay/cutscene
    /// presentation returns 100% identically to its pre-Photo-Mode state.
    pub fn exit(&mut self) {
        self.active = false;
        self.overrides.reset();
        self.director.cutscene_paused = false;
        self.director.show_overlay = false;
        self.director.pending_action = None;
        self.pending_screenshot = false;
        self.mark_dirty();
    }

    /// Resets the 6-DOF camera back to the exact pose captured when entering Photo Mode.
    pub fn reset_camera(&mut self) {
        let clamp = self.camera.clamp_to_room_bounds;
        self.camera = self.initial_camera;
        self.camera.clamp_to_room_bounds = clamp;
        self.mark_dirty();
    }

    /// Switches to the next or previous control tab.
    pub fn cycle_tab(&mut self, forward: bool) {
        self.active_tab = if forward {
            self.active_tab.next(self.in_cutscene)
        } else {
            self.active_tab.prev(self.in_cutscene)
        };
        self.selected_row = 0;
        self.mark_dirty();
    }

    /// Number of interactive parameter rows in `active_tab`.
    #[must_use]
    pub const fn row_count(&self) -> usize {
        match self.active_tab {
            PhotoModeTab::Camera => 6,
            PhotoModeTab::Atmosphere => 7,
            PhotoModeTab::Director => 5,
        }
    }

    /// Moves row selection cursor up (`-1`) or down (`+1`) with wrap-around.
    pub fn move_selection(&mut self, delta: i32) {
        let count = self.row_count() as i32;
        if count == 0 {
            return;
        }
        let next = (self.selected_row as i32 + delta).rem_euclid(count);
        self.selected_row = next as usize;
        self.mark_dirty();
    }

    /// Adjusts the currently selected parameter row (`delta = -1` for left/dec, `+1` for right/inc).
    pub fn adjust_selected(&mut self, delta: i32, base_grain_pct: u32) {
        let forward = delta >= 0;
        let sign = if forward { 1.0 } else { -1.0 };
        match self.active_tab {
            PhotoModeTab::Camera => match self.selected_row {
                0 => self.camera.toggle_mode(),
                1 => self.camera.adjust_focal_mm(sign * 2.0),
                2 => self.camera.adjust_roll_deg(sign * 5.0),
                3 => {
                    self.camera.move_speed_mm_per_sec =
                        (self.camera.move_speed_mm_per_sec + sign * 500.0).clamp(500.0, 10000.0);
                }
                4 => self.camera.clamp_to_room_bounds = !self.camera.clamp_to_room_bounds,
                5 => self.reset_camera(),
                _ => {}
            },
            PhotoModeTab::Atmosphere => match self.selected_row {
                0 => self.overrides.adjust_fog_density(sign * 0.1),
                1 => self.overrides.cycle_fog_color_preset(forward),
                2 => self.overrides.cycle_flashlight_override(forward),
                3 => {
                    if self.overrides.flashlight_detached {
                        self.overrides.reattach_flashlight();
                    } else {
                        self.overrides
                            .place_detached_flashlight(self.camera.eye, self.camera.forward());
                    }
                }
                4 => self
                    .overrides
                    .adjust_grain_pct(if forward { 5 } else { -5 }, base_grain_pct),
                5 => self.overrides.adjust_vignette(sign * 0.05),
                6 => self.overrides.hide_hud = !self.overrides.hide_hud,
                _ => {}
            },
            PhotoModeTab::Director => match self.selected_row {
                0 => self.director.cutscene_paused = !self.director.cutscene_paused,
                1 => self.director.request_step(if forward { 1 } else { -1 }),
                2 => self.director.request_step(if forward { 15 } else { -15 }),
                3 => {
                    self.director.safe_frame_guide = self.director.safe_frame_guide.cycle(forward);
                }
                4 => self.director.show_overlay = !self.director.show_overlay,
                _ => {}
            },
        }
        self.mark_dirty();
    }

    /// Requests a clean swapchain PNG capture on the current frame.
    pub fn request_screenshot(&mut self) {
        self.pending_screenshot = true;
        self.mark_dirty();
    }

    /// Displays a transient status banner for [`PHOTO_TOAST_DURATION_SECS`].
    pub fn set_toast(&mut self, msg: impl Into<String>) {
        self.toast_message = Some(msg.into());
        self.toast_timer_secs = PHOTO_TOAST_DURATION_SECS;
        self.mark_dirty();
    }

    /// Advances the transient toast timer and clears expired messages.
    pub fn tick_toast(&mut self, dt_sec: f32) {
        if self.toast_timer_secs > 0.0 {
            self.toast_timer_secs = (self.toast_timer_secs - dt_sec).max(0.0);
            if self.toast_timer_secs <= 0.0 {
                self.toast_message = None;
                self.mark_dirty();
            }
        }
    }

    /// Bumps the UI revision counter so cached HUD rasterization redraws.
    #[inline]
    pub fn mark_dirty(&mut self) {
        self.revision = self.revision.wrapping_add(1);
    }
}
