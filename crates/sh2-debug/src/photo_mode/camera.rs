//! 6-DOF Free-Fly & Orbit camera mathematics for Real-Time Photo Mode (`SH2-89`).
//!
//! Coordinate convention matches PS2 Silent Hill 2 world space (`VbSetCameraMatrix` in
//! `SLUS_202.28` `Event/demoview.c` `0x001b0f00` and `sh2-core/src/cutscene/player/sync.rs`):
//! - Units: PS2 world millimeters (`mm`).
//! - Up axis: `-Y` (`(0.0, -1.0, 0.0)` is world up; `+Y` is downward).
//! - View matrix: Right-handed `Mat4::look_at_rh` with camera roll applied around the view forward axis.
//! - Focal length: Full-frame 35mm film standard vertical gate height (`24.0 mm`), converting
//!   `focal_mm` (`18.0..=135.0 mm`) to vertical FOV via `2.0 * atan(24.0 / (2.0 * focal_mm))`.

use glam::{Mat4, Vec3};

/// Standard 35mm full-frame vertical sensor height in millimeters (`24.0 mm`, ISO 1007).
pub const PHOTO_SENSOR_HEIGHT_MM: f32 = 24.0;

/// Minimum Photo Mode lens focal length in millimeters (`18.0 mm` ultra-wide, `SH2-89`).
pub const PHOTO_FOCAL_MIN_MM: f32 = 18.0;

/// Maximum Photo Mode lens focal length in millimeters (`135.0 mm` telephoto, `SH2-89`).
pub const PHOTO_FOCAL_MAX_MM: f32 = 135.0;

/// Maximum camera roll magnitude in degrees (`±90.0°`, `SH2-89`).
pub const PHOTO_ROLL_MAX_DEG: f32 = 90.0;

/// Maximum camera pitch magnitude in radians (`88.0°`) to avoid gimbal lock at world zenith.
pub const PHOTO_PITCH_MAX_RAD: f32 = 88.0 * std::f32::consts::PI / 180.0;

/// Default free-fly movement speed in PS2 world mm/s (`2500.0 mm/s` = `2.5 m/s`).
pub const PHOTO_DEFAULT_SPEED_MM_PER_SEC: f32 = 2500.0;

/// Minimum orbit distance from focus target in PS2 world mm (`250.0 mm`).
pub const PHOTO_ORBIT_MIN_DIST_MM: f32 = 250.0;

/// Maximum orbit distance from focus target in PS2 world mm (`25000.0 mm`).
pub const PHOTO_ORBIT_MAX_DIST_MM: f32 = 25000.0;

/// Default fallback orbit distance when camera eye and target coincide (`1500.0 mm`).
pub const PHOTO_DEFAULT_ORBIT_DIST_MM: f32 = 1500.0;

/// Converts a 35mm full-frame equivalent focal length (`mm`) into vertical field-of-view in radians.
///
/// Exact thin-lens pinhole formula: `fov_y = 2 * atan(24.0 / (2.0 * focal_mm))`.
#[inline]
#[must_use]
pub fn fov_y_from_focal_mm(focal_mm: f32) -> f32 {
    let clamped = focal_mm.clamp(PHOTO_FOCAL_MIN_MM, PHOTO_FOCAL_MAX_MM);
    2.0 * (PHOTO_SENSOR_HEIGHT_MM / (2.0 * clamped)).atan()
}

/// Converts a vertical field-of-view in radians into its 35mm full-frame equivalent focal length (`mm`).
///
/// Exact inverse: `focal_mm = 24.0 / (2.0 * tan(fov_y / 2.0))`, unclamped for telemetry display.
#[inline]
#[must_use]
pub fn focal_mm_from_fov_y(fov_y_rad: f32) -> f32 {
    let half_tan = (fov_y_rad.clamp(0.05, std::f32::consts::PI - 0.05) * 0.5).tan();
    if half_tan <= 1e-6 {
        PHOTO_FOCAL_MAX_MM
    } else {
        PHOTO_SENSOR_HEIGHT_MM / (2.0 * half_tan)
    }
}

/// Photo Mode 6-DOF camera navigation mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PhotoCameraMode {
    /// Unrestricted 6-DOF free-fly camera (`WASD` + `Q/E` + mouse/stick look + roll).
    #[default]
    FreeFly,
    /// Orbit camera revolving around `orbit_target` at `orbit_distance`.
    Orbit,
}

impl PhotoCameraMode {
    /// Human-readable label for the Photo Mode HUD.
    #[inline]
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::FreeFly => "FREE-FLY",
            Self::Orbit => "ORBIT",
        }
    }

    /// Toggles between `FreeFly` and `Orbit`.
    #[inline]
    #[must_use]
    pub const fn toggle(self) -> Self {
        match self {
            Self::FreeFly => Self::Orbit,
            Self::Orbit => Self::FreeFly,
        }
    }
}

/// Axis-aligned 3D room bounding box in PS2 world mm for optional camera clamping (`SH2-89`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RoomBoundsAabb {
    /// Minimum `(x, y, z)` corner in PS2 world mm.
    pub min: Vec3,
    /// Maximum `(x, y, z)` corner in PS2 world mm.
    pub max: Vec3,
}

impl RoomBoundsAabb {
    /// Constructs a normalized AABB from two corner points in PS2 world mm.
    #[inline]
    #[must_use]
    pub fn new(a: Vec3, b: Vec3) -> Self {
        Self {
            min: a.min(b),
            max: a.max(b),
        }
    }

    /// Clamps a world-space point `p` inside `[min, max]`.
    #[inline]
    #[must_use]
    pub fn clamp_point(&self, p: Vec3) -> Vec3 {
        p.clamp(self.min, self.max)
    }
}

/// 6-DOF Photo Mode camera state in PS2 world coordinates (mm, Y-down).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PhotoCamera {
    /// Active navigation mode (`FreeFly` or `Orbit`).
    pub mode: PhotoCameraMode,
    /// Camera eye position in PS2 world mm.
    pub eye: Vec3,
    /// Focus target in PS2 world mm (used as pivot in `Orbit` mode).
    pub orbit_target: Vec3,
    /// Distance from `orbit_target` to `eye` in PS2 world mm.
    pub orbit_distance: f32,
    /// Horizontal heading angle in radians (`atan2(forward.x, forward.z)`).
    pub yaw: f32,
    /// Vertical elevation angle in radians (`+pitch` looks upward toward `-Y` in PS2 space).
    pub pitch: f32,
    /// Roll angle around the forward view axis in degrees (`-90.0..=+90.0`).
    pub roll_deg: f32,
    /// 35mm full-frame equivalent focal length in millimeters (`18.0..=135.0`).
    pub focal_mm: f32,
    /// Free-fly movement speed in PS2 world mm/s.
    pub move_speed_mm_per_sec: f32,
    /// Optional room bounding-box clamp (`false` by default for unrestricted free-fly, `SH2-89`).
    pub clamp_to_room_bounds: bool,
}

impl Default for PhotoCamera {
    fn default() -> Self {
        Self {
            mode: PhotoCameraMode::FreeFly,
            eye: Vec3::ZERO,
            orbit_target: Vec3::new(0.0, 0.0, PHOTO_DEFAULT_ORBIT_DIST_MM),
            orbit_distance: PHOTO_DEFAULT_ORBIT_DIST_MM,
            yaw: 0.0,
            pitch: 0.0,
            roll_deg: 0.0,
            focal_mm: 24.0,
            move_speed_mm_per_sec: PHOTO_DEFAULT_SPEED_MM_PER_SEC,
            clamp_to_room_bounds: false,
        }
    }
}

impl PhotoCamera {
    /// Initializes a Photo Mode camera seamlessly from the active gameplay or `.dds` cutscene camera.
    ///
    /// Preserves exact eye position, look direction, roll angle, and equivalent 35mm focal length.
    #[must_use]
    pub fn from_active_camera(eye: Vec3, target: Vec3, roll_rad: f32, fov_y_rad: f32) -> Self {
        let to_target = target - eye;
        let dist = to_target.length();
        let (fwd, orbit_target, orbit_distance) = if dist > 1e-3 {
            (
                to_target / dist,
                target,
                dist.clamp(PHOTO_ORBIT_MIN_DIST_MM, PHOTO_ORBIT_MAX_DIST_MM),
            )
        } else {
            (
                Vec3::Z,
                eye + Vec3::Z * PHOTO_DEFAULT_ORBIT_DIST_MM,
                PHOTO_DEFAULT_ORBIT_DIST_MM,
            )
        };

        let yaw = fwd.x.atan2(fwd.z);
        // In PS2 Y-down space, looking up means `fwd.y < 0`, so `pitch = (-fwd.y).asin()`.
        let pitch = (-fwd.y)
            .clamp(-1.0, 1.0)
            .asin()
            .clamp(-PHOTO_PITCH_MAX_RAD, PHOTO_PITCH_MAX_RAD);
        let roll_deg = roll_rad
            .to_degrees()
            .clamp(-PHOTO_ROLL_MAX_DEG, PHOTO_ROLL_MAX_DEG);
        let focal_mm = focal_mm_from_fov_y(fov_y_rad).clamp(PHOTO_FOCAL_MIN_MM, PHOTO_FOCAL_MAX_MM);

        Self {
            mode: PhotoCameraMode::FreeFly,
            eye,
            orbit_target,
            orbit_distance,
            yaw,
            pitch,
            roll_deg,
            focal_mm,
            move_speed_mm_per_sec: PHOTO_DEFAULT_SPEED_MM_PER_SEC,
            clamp_to_room_bounds: false,
        }
    }

    /// Unit forward look vector in PS2 world space (Y-down).
    #[inline]
    #[must_use]
    pub fn forward(&self) -> Vec3 {
        let (sp, cp) = self.pitch.sin_cos();
        let (sy, cy) = self.yaw.sin_cos();
        Vec3::new(sy * cp, -sp, cy * cp).normalize_or_zero()
    }

    /// Unit right vector in PS2 world space (Y-down), rolled by `roll_deg`.
    #[inline]
    #[must_use]
    pub fn right(&self) -> Vec3 {
        let fwd = self.forward();
        let up = self.up();
        fwd.cross(up).normalize_or_zero()
    }

    /// Unit up vector in PS2 world space (`(0, -1, 0)` base up), rolled by `roll_deg` around `forward`.
    #[inline]
    #[must_use]
    pub fn up(&self) -> Vec3 {
        let fwd = self.forward();
        let base_up = Vec3::new(0.0, -1.0, 0.0);
        let rot_roll = Mat4::from_axis_angle(fwd, self.roll_deg.to_radians());
        let rolled = rot_roll.transform_vector3(base_up).normalize_or_zero();
        if rolled.length_squared() > 1e-6 {
            rolled
        } else {
            base_up
        }
    }

    /// Vertical field-of-view in radians derived from `focal_mm`.
    #[inline]
    #[must_use]
    pub fn fov_y_radians(&self) -> f32 {
        fov_y_from_focal_mm(self.focal_mm)
    }

    /// Look-at interest point in PS2 world mm (`eye + forward * orbit_distance`).
    #[inline]
    #[must_use]
    pub fn look_target(&self) -> Vec3 {
        match self.mode {
            PhotoCameraMode::FreeFly => self.eye + self.forward() * self.orbit_distance,
            PhotoCameraMode::Orbit => self.orbit_target,
        }
    }

    /// Builds the right-handed view matrix transforming PS2 world space (Y-down) into view space,
    /// matching [`sh2_core::CutsceneCameraSnapshot::view_matrix`].
    #[must_use]
    pub fn view_matrix(&self) -> Mat4 {
        let fwd = self.forward();
        let up = self.up();
        Mat4::look_at_rh(self.eye, self.eye + fwd * 1000.0, up)
    }

    /// Toggles between `FreeFly` and `Orbit`, preserving current camera eye and view direction.
    pub fn toggle_mode(&mut self) {
        self.mode = self.mode.toggle();
        if self.mode == PhotoCameraMode::Orbit {
            self.orbit_target = self.eye + self.forward() * self.orbit_distance;
        }
    }

    /// Translates the camera (or orbit pivot in `Orbit` mode) along local forward/right and world-up axes.
    pub fn apply_move(
        &mut self,
        forward_axis: f32,
        right_axis: f32,
        up_axis: f32,
        dt_sec: f32,
        speed_mult: f32,
        bounds: Option<RoomBoundsAabb>,
    ) {
        if dt_sec <= 0.0 {
            return;
        }
        let fwd = self.forward();
        let right = self.right();
        let world_up = Vec3::new(0.0, -1.0, 0.0);
        let delta = (fwd * forward_axis + right * right_axis + world_up * up_axis)
            * (self.move_speed_mm_per_sec * speed_mult.max(0.1) * dt_sec);

        match self.mode {
            PhotoCameraMode::FreeFly => {
                self.eye += delta;
                self.apply_bounds(bounds);
                self.orbit_target = self.eye + fwd * self.orbit_distance;
            }
            PhotoCameraMode::Orbit => {
                self.orbit_target += delta;
                self.recompute_orbit_eye();
                self.apply_bounds(bounds);
            }
        }
    }

    /// Rotates camera yaw and pitch (in radians). In `Orbit` mode, revolves around `orbit_target`.
    pub fn apply_look_delta(
        &mut self,
        delta_yaw_rad: f32,
        delta_pitch_rad: f32,
        bounds: Option<RoomBoundsAabb>,
    ) {
        self.yaw = (self.yaw + delta_yaw_rad).rem_euclid(std::f32::consts::TAU);
        self.pitch =
            (self.pitch + delta_pitch_rad).clamp(-PHOTO_PITCH_MAX_RAD, PHOTO_PITCH_MAX_RAD);
        if self.mode == PhotoCameraMode::Orbit {
            self.recompute_orbit_eye();
            self.apply_bounds(bounds);
        } else {
            self.orbit_target = self.eye + self.forward() * self.orbit_distance;
        }
    }

    /// Adjusts orbit distance in PS2 world mm (`Orbit` mode) or nudges forward (`FreeFly`).
    pub fn apply_orbit_zoom(&mut self, delta_mm: f32, bounds: Option<RoomBoundsAabb>) {
        self.orbit_distance = (self.orbit_distance + delta_mm)
            .clamp(PHOTO_ORBIT_MIN_DIST_MM, PHOTO_ORBIT_MAX_DIST_MM);
        if self.mode == PhotoCameraMode::Orbit {
            self.recompute_orbit_eye();
            self.apply_bounds(bounds);
        }
    }

    /// Adjusts camera roll in degrees (`-90.0..=+90.0`).
    pub fn adjust_roll_deg(&mut self, delta_deg: f32) {
        self.roll_deg = (self.roll_deg + delta_deg).clamp(-PHOTO_ROLL_MAX_DEG, PHOTO_ROLL_MAX_DEG);
    }

    /// Resets camera roll to `0.0°`.
    pub fn reset_roll(&mut self) {
        self.roll_deg = 0.0;
    }

    /// Adjusts 35mm focal length in millimeters (`18.0..=135.0`).
    pub fn adjust_focal_mm(&mut self, delta_mm: f32) {
        self.focal_mm = (self.focal_mm + delta_mm).clamp(PHOTO_FOCAL_MIN_MM, PHOTO_FOCAL_MAX_MM);
    }

    /// Clamps `self.eye` to `bounds` if `self.clamp_to_room_bounds` is enabled.
    pub fn apply_bounds(&mut self, bounds: Option<RoomBoundsAabb>) {
        if self.clamp_to_room_bounds {
            if let Some(aabb) = bounds {
                self.eye = aabb.clamp_point(self.eye);
            }
        }
    }

    fn recompute_orbit_eye(&mut self) {
        self.eye = self.orbit_target - self.forward() * self.orbit_distance;
    }
}
