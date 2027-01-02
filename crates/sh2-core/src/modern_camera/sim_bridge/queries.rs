//! Sub-frame camera snapshot, view/projection matrix, audio listener, and reticle queries (`SH2-93`).

use glam::{Mat4, Vec3};

use crate::camera::CameraSnapshot;
use crate::simulation::SimulationCore;

use super::super::{
    ExternalCameraHandoff, GameplayCameraMode, ModeTransitionState, OtsReticleState,
};

impl SimulationCore {
    /// Evaluates the active sub-frame [`CameraSnapshot`] across `ClassicPs2Rail`, `OverTheShoulder`,
    /// `FirstPerson`, crossfades, and external handoffs (`SH2-93`).
    #[inline]
    pub fn active_camera_snapshot(&self, alpha: f32) -> CameraSnapshot {
        let snap = if self.modern_camera.active_mode == GameplayCameraMode::ClassicPs2Rail
            && matches!(self.modern_camera.transition, ModeTransitionState::Settled)
            && matches!(
                self.modern_camera.handoff,
                ExternalCameraHandoff::GameplayActive
            ) {
            let t = alpha.clamp(0.0, 1.0);
            let prev = &self.camera.prev_snapshot;
            let curr = &self.camera.curr_snapshot;
            CameraSnapshot {
                eye: prev.eye.lerp(curr.eye, t),
                target: prev.target.lerp(curr.target, t),
                up: prev
                    .up
                    .lerp(curr.up, t)
                    .normalize_or(Vec3::new(0.0, -1.0, 0.0)),
                fov_y: prev.fov_y + (curr.fov_y - prev.fov_y) * t,
            }
        } else {
            self.modern_camera.interpolated_snapshot(alpha)
        };
        self.camera_quake.apply_to_snapshot(snap)
    }

    /// Evaluates the active sub-frame camera eye position in SH2 world units (`SH2-93`).
    #[inline]
    pub fn active_camera_eye(&self, alpha: f32) -> Vec3 {
        self.active_camera_snapshot(alpha).eye
    }

    /// Evaluates the active audio listener `(yaw_rad, pitch_rad)` in SH2 `+Y`-down world space
    /// (`yaw = 0` -> `+Z`, `yaw = +PI/2` -> `+X`; `pitch > 0` -> looking down `+Y`, `pitch < 0` -> looking up `-Y`)
    /// from [`Self::active_camera_snapshot`], matching `SLUS_202.28` `SeCallPosDirection` (`0x00192990`,
    /// which transforms 3D SFX emitters by the active camera's `VbWvsMatrix` `0x010e59d0`) across
    /// `ClassicPs2Rail`, `OverTheShoulder`, `FirstPerson`, and `.dds` cutscene handoffs (`SH2-84` & `SH2-93`).
    #[inline]
    pub fn active_listener_yaw_pitch(&self, alpha: f32) -> (f32, f32) {
        let snap = self.active_camera_snapshot(alpha);
        let d = snap.target - snap.eye;
        let len_sq = d.length_squared();
        let fallback_yaw = match self.modern_camera.active_mode {
            GameplayCameraMode::FirstPerson => self.modern_camera.first_person.look_yaw,
            GameplayCameraMode::OverTheShoulder => self.modern_camera.ots.orbit_yaw,
            GameplayCameraMode::ClassicPs2Rail => self.scenario.player_yaw,
        };
        if !d.is_finite() || !len_sq.is_finite() || len_sq <= 1e-6 {
            return (fallback_yaw, 0.0);
        }
        let u = d * len_sq.sqrt().recip();
        let pitch = u.y.clamp(-1.0, 1.0).asin();
        let horiz_sq = u.x * u.x + u.z * u.z;
        let yaw = if horiz_sq > 1e-6 {
            u.x.atan2(u.z)
        } else {
            fallback_yaw
        };
        (yaw, pitch)
    }

    /// Evaluates the active sub-frame view matrix across `ClassicPs2Rail`, `OverTheShoulder`, `FirstPerson`, and handoffs (`SH2-93`).
    #[inline]
    pub fn active_view_matrix(&self, alpha: f32) -> Mat4 {
        if self.camera_quake.is_active() {
            let snap = self.active_camera_snapshot(alpha);
            return Mat4::look_at_rh(snap.eye, snap.target, snap.up);
        }
        if self.modern_camera.active_mode == GameplayCameraMode::ClassicPs2Rail
            && matches!(self.modern_camera.transition, ModeTransitionState::Settled)
            && matches!(
                self.modern_camera.handoff,
                ExternalCameraHandoff::GameplayActive
            )
        {
            self.camera.interpolated_view_matrix(alpha)
        } else {
            self.modern_camera.interpolated_view_matrix(alpha)
        }
    }

    /// Evaluates the active sub-frame PS2 `VbWvsMatrix` (`+X` right, `+Y` down, `+Z` forward;
    /// `SLUS_202.28` `0x010e59d0` / `sh2pc.exe` `0x01f80e00`) for `SeCallPosDirection` (`0x00192990` /
    /// `0x00515e60`) and `RadioNoise` (`0x001ab300`) across all camera modes (`SH2-167`).
    #[inline]
    pub fn active_ps2_wvs_matrix(&self, alpha: f32) -> Mat4 {
        let snap = self.active_camera_snapshot(alpha);
        crate::camera::ps2_wvs_matrix_from_look_at(snap.eye, snap.target, snap.up)
    }

    /// Evaluates the active sub-frame vertical FOV in radians (`SH2-93`).
    #[inline]
    pub fn active_fov_y(&self, alpha: f32) -> f32 {
        if self.modern_camera.active_mode == GameplayCameraMode::ClassicPs2Rail
            && matches!(self.modern_camera.transition, ModeTransitionState::Settled)
            && matches!(
                self.modern_camera.handoff,
                ExternalCameraHandoff::GameplayActive
            )
        {
            self.camera.interpolated_fov(alpha)
        } else {
            self.modern_camera.interpolated_fov(alpha)
        }
    }

    /// Evaluates the active sub-frame perspective near-clip distance in SH2 world units (`SH2-93`).
    #[inline]
    pub fn active_near_clip(&self, alpha: f32) -> f32 {
        self.modern_camera.interpolated_near_clip(alpha)
    }

    /// Evaluates the active sub-frame right-handed perspective projection matrix using
    /// [`Self::active_fov_y`] and [`Self::active_near_clip`] (`SH2-119`).
    #[inline]
    pub fn active_projection_matrix(&self, alpha: f32, aspect: f32, far_clip_mm: f32) -> Mat4 {
        Mat4::perspective_rh(
            self.active_fov_y(alpha),
            aspect.max(0.1),
            self.active_near_clip(alpha).max(1.0),
            far_clip_mm.max(100.0),
        )
    }

    /// Returns the active ranged weapon aiming `(origin, unit_direction)` in SH2 world space (`SH2-93`).
    #[inline]
    pub fn active_aim_ray(&self) -> (Vec3, Vec3) {
        (
            self.modern_camera.curr_frame.aim_origin,
            self.modern_camera.curr_frame.aim_dir,
        )
    }

    /// Returns a parallax-free unit aim direction from `muzzle_pos` to the active First-Person
    /// `.cld` center-ray convergence point when `ControlOptions::enable_modern_fps_aiming` is
    /// enabled in `FirstPerson` (`SH2-312`), or `None` otherwise.
    #[inline]
    pub fn converged_fps_aim_dir(&self, muzzle_pos: Vec3) -> Option<Vec3> {
        if !self.modern_camera.enable_modern_fps_aiming
            || self.modern_camera.active_mode != GameplayCameraMode::FirstPerson
        {
            return None;
        }
        let conv_pt = self.modern_camera.curr_frame.aim_convergence_point?;
        let forward = self.modern_camera.first_person.view_forward();
        Some(
            super::super::FirstPersonCameraRig::converged_muzzle_direction(
                muzzle_pos, conv_pt, forward,
            ),
        )
    }

    /// Returns the active subtle aiming reticle state (`SH2-93`).
    #[inline]
    pub fn active_reticle_state(&self) -> OtsReticleState {
        self.modern_camera.curr_frame.reticle
    }

    /// Evaluates per-frame modern-camera (OTS / First-Person) depth-fog compensation (`SH2-339`).
    ///
    /// Steps [`Self::modern_camera_fog_damper`] against the live background `Ps2CameraController`
    /// rail eye (`d_rail`), compares it against the instantaneous active camera eye (`d_active`),
    /// and returns [`crate::fog::ModernCameraFogCompensation::NONE`] unconditionally whenever
    /// compensation is disabled, a cutscene/external handoff is active, or the camera is settled
    /// in strict 1:1 `ClassicPs2Rail`.
    pub fn evaluate_modern_camera_fog_compensation(
        &mut self,
        alpha: f32,
        dt_secs: f32,
        cutscene_active: bool,
        enabled: bool,
    ) -> crate::fog::ModernCameraFogCompensation {
        let t = alpha.clamp(0.0, 1.0);
        let rail_eye = self
            .camera
            .prev_snapshot
            .eye
            .lerp(self.camera.curr_snapshot.eye, t);
        let player_pos = self
            .prev_player_position
            .lerp(self.scenario.player_position, t);
        let d_rail_smoothed = self.modern_camera_fog_damper.step(
            &self.scenario.current_room,
            player_pos,
            rail_eye,
            dt_secs,
        );

        let is_settled_classic_rail = self.modern_camera.active_mode
            == GameplayCameraMode::ClassicPs2Rail
            && matches!(self.modern_camera.transition, ModeTransitionState::Settled)
            && matches!(
                self.modern_camera.handoff,
                ExternalCameraHandoff::GameplayActive
            );
        let is_external_override = !matches!(
            self.modern_camera.handoff,
            ExternalCameraHandoff::GameplayActive
        );
        let in_cutscene_or_override =
            cutscene_active || self.demo_event_active || is_external_override;
        let exit_blend = self
            .modern_camera_fog_damper
            .step_cutscene_exit_blend(in_cutscene_or_override, dt_secs);

        if !enabled || in_cutscene_or_override || is_settled_classic_rail {
            return crate::fog::ModernCameraFogCompensation::NONE;
        }

        let active_eye = self.active_camera_eye(alpha);
        let d_active_xz = crate::fog::horizontal_camera_distance_mm(active_eye, player_pos);
        let head_pos = player_pos + Vec3::new(0.0, crate::fog::MODERN_CAMERA_HEAD_ANCHOR_Y_MM, 0.0);
        let d_active_3d = (active_eye - head_pos).length();
        let delta_d_mm = (d_rail_smoothed - d_active_xz).max(0.0) * exit_blend;
        // Avoid a discontinuous radial->planar background fog pop when returning from OTS/FPS to
        // `ClassicPs2Rail` (`SH2-527`, `ca12` `note_20270101_123338` -> `123345`): keep planar
        // `view_z` (`use_radial_distance = false`) while settling back onto the PS2 rail so
        // off-axis landmarks never snap ~30-40% clearer on the frame `ModeTransitionState` settles.
        let use_radial_distance =
            self.modern_camera.active_mode != GameplayCameraMode::ClassicPs2Rail;
        crate::fog::ModernCameraFogCompensation {
            delta_d_mm,
            min_near_mm: crate::fog::modern_camera_min_near_mm(d_active_3d),
            use_radial_distance,
        }
    }
}
