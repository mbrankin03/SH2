//! Thin `sh2-app` runtime wiring for Real-Time 6-DOF Photo Mode & Director Inspector (`SH2-89`).

pub(crate) mod input;
pub(crate) mod render;

pub(crate) use input::{
    handle_photo_mode_key, handle_photo_mode_mouse_delta, handle_photo_mode_scroll,
};
pub(crate) use render::render_photo_mode_if_active;

use std::path::PathBuf;

use glam::Vec3;
use sh2_debug::RoomBoundsAabb;

use crate::bug_reporter_hud::capture::CapturedFrame;
use crate::state::AppState;

/// Lazy GPU overlay surface + held camera movement keys for Photo Mode (`SH2-89`).
#[derive(Default)]
pub(crate) struct PhotoModeHudState {
    pub surface: Option<render::PhotoModeOverlaySurface>,
    pub key_w: bool,
    pub key_s: bool,
    pub key_a: bool,
    pub key_d: bool,
    pub key_q: bool,
    pub key_e: bool,
    pub key_shift: bool,
    pub key_z: bool,
    pub key_c: bool,
}

impl PhotoModeHudState {
    pub fn clear_held_keys(&mut self) {
        self.key_w = false;
        self.key_s = false;
        self.key_a = false;
        self.key_d = false;
        self.key_q = false;
        self.key_e = false;
        self.key_shift = false;
        self.key_z = false;
        self.key_c = false;
    }

    /// Drops the fullscreen GPU overlay surface + CPU rasterizer when Photo Mode exits (`SH2-294`).
    pub fn release_surface(&mut self) {
        self.surface = None;
    }
}

/// Enters or exits Photo Mode (`F11`) when `DebugOptions::enable_photo_mode` is enabled.
pub(crate) fn toggle_photo_mode(state: &mut AppState) {
    let enabled = state
        .menu_ctrl
        .options_menu
        .original_config
        .debug
        .enable_photo_mode;
    if !enabled && !state.photo_mode.active {
        return;
    }

    if state.photo_mode.active {
        state.photo_mode.exit();
        state.photo_mode_hud.clear_held_keys();
        state.photo_mode_hud.release_surface();
        tracing::info!("[PhotoMode] Exited Photo Mode; restored stage camera & atmosphere.");
        return;
    }

    state.clear_held_gameplay_keys();
    state.photo_mode_hud.clear_held_keys();

    let alpha = state.sim_core.interpolation_alpha();
    if let Some(ref session) = state.drama_demo_session {
        if session.player.locks_gameplay_input() {
            let cam = session.player.camera;
            state.photo_mode.enter(
                cam.eye,
                cam.interest,
                cam.roll_radians,
                cam.fov_y_radians,
                Some(&session.player),
            );
            tracing::info!(
                "[PhotoMode] Entered Cutscene Director Mode (demo #{}, frame {:.1}/{:.0}).",
                session.player.info.demo_no,
                session.player.scene_frame,
                session.player.max_scene_frame(),
            );
            return;
        }
    }

    let eye = state.sim_core.active_camera_eye(alpha);
    let view = state.sim_core.active_view_matrix(alpha);
    let inv_view = view.inverse();
    let forward = (-inv_view.z_axis.truncate()).normalize_or_zero();
    let target = eye
        + if forward.length_squared() > 1e-6 {
            forward * 1500.0
        } else {
            Vec3::new(0.0, 0.0, 1500.0)
        };
    let fov_y = state.sim_core.active_fov_y(alpha);
    state.photo_mode.enter(eye, target, 0.0, fov_y, None);
    tracing::info!(
        "[PhotoMode] Entered 6-DOF Photo Mode at ({:.0}, {:.0}, {:.0}).",
        eye.x,
        eye.y,
        eye.z,
    );
}

/// Steps 6-DOF Photo Mode camera navigation, roll, toast timer, and `.dds` Director actions.
pub(crate) fn step_photo_mode_frame(state: &mut AppState, real_dt_sec: f32) {
    state.photo_mode.tick_toast(real_dt_sec);
    if !state.photo_mode.active {
        return;
    }

    // If Photo Mode was disabled in Options while active, exit cleanly.
    if !state
        .menu_ctrl
        .options_menu
        .original_config
        .debug
        .enable_photo_mode
    {
        state.photo_mode.exit();
        state.photo_mode_hud.clear_held_keys();
        state.photo_mode_hud.release_surface();
        return;
    }

    let bounds = state
        .sim_core
        .collision
        .room_bounds_aabb()
        .map(|(min, max)| RoomBoundsAabb::new(min, max));

    let hud = &state.photo_mode_hud;
    let fwd = (hud.key_w as i8 - hud.key_s as i8) as f32;
    let right = (hud.key_d as i8 - hud.key_a as i8) as f32;
    let up = (hud.key_e as i8 - hud.key_q as i8) as f32;
    let roll_axis = (hud.key_c as i8 - hud.key_z as i8) as f32;
    let speed_mult = if hud.key_shift { 2.5 } else { 1.0 };

    if fwd != 0.0 || right != 0.0 || up != 0.0 {
        state
            .photo_mode
            .camera
            .apply_move(fwd, right, up, real_dt_sec, speed_mult, bounds);
        state.photo_mode.mark_dirty();
    }
    if roll_axis != 0.0 {
        state
            .photo_mode
            .camera
            .adjust_roll_deg(roll_axis * 45.0 * real_dt_sec);
        state.photo_mode.mark_dirty();
    }

    // Apply queued `.dds` Director frame-step / scrub actions and refresh telemetry
    let subs_enabled = state.menu_ctrl.options_menu.original_config.game.subtitles;
    if let Some(ref mut session) = state.drama_demo_session {
        if session.player.locks_gameplay_input() {
            state.photo_mode.in_cutscene = true;
            if state
                .photo_mode
                .director
                .apply_pending_to_player(&mut session.player, subs_enabled)
            {
                state.photo_mode.mark_dirty();
            } else {
                state.photo_mode.director.sync_from_player(&session.player);
            }
        }
    }
}

/// Resolves the active flashlight ray, substituting the detached Photo Mode anchor when active.
pub(crate) fn resolve_photo_flashlight_ray(state: &AppState, alpha: f32) -> (Vec3, Vec3) {
    if state.photo_mode.active && state.photo_mode.overrides.flashlight_detached {
        (
            state.photo_mode.overrides.flashlight_pos,
            state.photo_mode.overrides.flashlight_dir,
        )
    } else {
        state.sim_core.interpolated_flashlight_ray(alpha)
    }
}

/// Resolves whether the flashlight is active, applying any Photo Mode forced on/off override.
pub(crate) fn resolve_photo_flashlight_active(state: &AppState) -> bool {
    if state.photo_mode.active {
        state
            .photo_mode
            .overrides
            .flashlight_override
            .unwrap_or_else(|| state.sim_core.scenario.is_flashlight_active())
    } else {
        state.sim_core.scenario.is_flashlight_active()
    }
}

/// Saves a captured Photo Mode RGBA8 framebuffer as a lossless PNG under `screenshots/`.
pub(crate) fn save_photo_screenshot(frame: &CapturedFrame) -> Result<String, String> {
    let dir = PathBuf::from("screenshots");
    std::fs::create_dir_all(&dir).map_err(|e| format!("mkdir screenshots failed: {e}"))?;
    let ts = sh2_debug::UtcTimestamp::now();
    let filename = format!(
        "photo_{:04}{:02}{:02}_{:02}{:02}{:02}.png",
        ts.year, ts.month, ts.day, ts.hour, ts.minute, ts.second
    );
    let path = dir.join(&filename);
    let img = image::RgbaImage::from_raw(frame.width, frame.height, frame.rgba.clone())
        .ok_or_else(|| "invalid RGBA capture dimensions".to_string())?;
    img.save(&path)
        .map_err(|e| format!("failed to write {}: {e}", path.display()))?;
    Ok(format!("Saved screenshots/{filename}"))
}
