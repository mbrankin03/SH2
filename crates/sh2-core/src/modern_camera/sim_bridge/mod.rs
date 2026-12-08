//! Bridge methods and locomotion/flashlight coupling connecting `ModernCameraRig` to [`SimulationCore`] (`SH2-93`).

use glam::{Mat4, Vec3};

use crate::camera::CameraSnapshot;
use crate::config::ControlOptions;
use crate::cutaway::CutawayOverlayEngine;
use crate::cutscene::DramaDemoPlayer;
use crate::input::ControlScheme;
use crate::locomotion::{LocomotionInput, LocomotionOutput};
use crate::simulation::SimulationCore;
use crate::timing::lerp_angle_shortest;

use super::{
    beam_quat_from_direction, ExternalCameraHandoff, GameplayCameraMode, ModeTransitionState,
    ModernCameraTickInput, OtsReticleState, PlayerMeshVisibility,
};

/// Mouse motion conversion scalar in radians per raw pointer dot at `1.0x` sensitivity (`SH2-93`).
pub const MOUSE_LOOK_RAD_PER_DOT: f32 = 0.0022;

impl SimulationCore {
    /// Builds per-tick `(LocomotionInput, is_tank)` and pre-aligns `player_yaw` for `FirstPerson`
    /// and weapon-readied `OverTheShoulder` so strafe and backpedal never fight free-look (`SH2-93`).
    pub(crate) fn prepare_locomotion_for_camera(&mut self) -> (LocomotionInput, bool) {
        if self.input.state.camera_mode_cycle_pressed {
            self.modern_camera.cycle_mode_r3(
                &self.camera.curr_snapshot,
                self.scenario.character,
                self.scenario.player_position,
                self.scenario.player_yaw,
            );
        }

        let mode = self.modern_camera.active_mode;
        let external_or_event_locked =
            self.modern_camera.handoff.locks_camera_controls() || self.event_move.is_active();
        let body_locked_strafe = !external_or_event_locked
            && (mode == GameplayCameraMode::FirstPerson
                || (mode == GameplayCameraMode::OverTheShoulder
                    && self.input.state.ready_weapon_pressed));

        let lx = self.input.state.left_stick_x;
        let ly = self.input.state.left_stick_y;

        if body_locked_strafe
            && !self.locomotion.state.is_quick_turn()
            && !self.input.state.quick_turn_pressed
        {
            if mode == GameplayCameraMode::FirstPerson {
                let diag_offset = if ly > 0.21 && lx.abs() > 0.21 {
                    lx.atan2(ly)
                } else if ly < -0.21 && lx.abs() > 0.21 {
                    -lx.atan2(-ly)
                } else {
                    0.0
                };
                self.scenario.player_yaw = self.modern_camera.first_person.look_yaw + diag_offset;
            } else {
                self.scenario.player_yaw = lerp_angle_shortest(
                    self.scenario.player_yaw,
                    self.modern_camera.ots.orbit_yaw,
                    0.35,
                );
            }
        }

        if body_locked_strafe {
            let dominant_lateral = lx.abs() > 0.21 && lx.abs() > ly.abs();
            let stick_y = if dominant_lateral { 0.0 } else { ly };
            let strafe_left = if dominant_lateral {
                lx < 0.0
            } else {
                self.input.state.strafe_left
            };
            let strafe_right = if dominant_lateral {
                lx > 0.0
            } else {
                self.input.state.strafe_right
            };

            let input = LocomotionInput {
                stick_x: 0.0,
                stick_y,
                run_held: self.input.state.is_running,
                strafe_left,
                strafe_right,
                quick_turn_pressed: self.input.state.quick_turn_pressed,
                wall_ahead: false,
                enemy_near: false,
                health_fraction: self.scenario.health / 100.0,
                is_maria_follower: false,
                camera_yaw: self.scenario.player_yaw,
                ..Default::default()
            };
            (input, true)
        } else {
            // In OverTheShoulder exploration, WASD / left stick always moves relative to `ots.orbit_yaw`
            // and refreshes `cam_locked` each tick so continuous mouse/stick steering curves smoothly.
            let is_tank = match mode {
                GameplayCameraMode::ClassicPs2Rail => {
                    self.input.config.scheme == ControlScheme::Tank
                }
                GameplayCameraMode::OverTheShoulder | GameplayCameraMode::FirstPerson => {
                    self.locomotion.unlock_2d_camera_latch();
                    false
                }
            };
            let camera_yaw = match mode {
                GameplayCameraMode::ClassicPs2Rail => {
                    // Use camera facing yaw (`(target - eye)` / `cam_mat_ang[1]`) instead of world origin azimuth
                    // (`eye.x.atan2(eye.z)`), matching `SLUS_202.28` `vcWork.cam_mat_ang[1]` for 2D directional controls.
                    let fwd = self.camera.curr_snapshot.target - self.camera.curr_snapshot.eye;
                    if fwd.x * fwd.x + fwd.z * fwd.z > 1e-6 {
                        fwd.x.atan2(fwd.z)
                    } else {
                        self.camera.raw_state.cam_mat_ang[1]
                    }
                }
                GameplayCameraMode::OverTheShoulder => self.modern_camera.ots.orbit_yaw,
                GameplayCameraMode::FirstPerson => self.modern_camera.first_person.look_yaw,
            };
            let input = LocomotionInput {
                stick_x: lx,
                stick_y: ly,
                run_held: self.input.state.is_running,
                strafe_left: self.input.state.strafe_left,
                strafe_right: self.input.state.strafe_right,
                quick_turn_pressed: self.input.state.quick_turn_pressed,
                wall_ahead: false,
                enemy_near: false,
                health_fraction: self.scenario.health / 100.0,
                is_maria_follower: false,
                camera_yaw,
                camera_move_smooth: mode != GameplayCameraMode::ClassicPs2Rail
                    || self.camera.last_move_smooth,
                search_view_active: mode == GameplayCameraMode::ClassicPs2Rail
                    && self.input.state.search_view_active,
                is_aiming: self.input.state.ready_weapon_pressed,
                retreat_turn_reverse: self.input.config.retreat_turn
                    == crate::config::RetreatTurnMode::Reverse,
                ..Default::default()
            };
            (input, is_tank)
        }
    }

    /// Steps [`super::ModernCameraRig`] after the PS2 rail tick and couples the flashlight beam (`SH2-93`).
    pub(crate) fn step_modern_camera_after_ps2_rail(&mut self, locomotion_out: &LocomotionOutput) {
        let mode = self.modern_camera.active_mode;
        let extra_yaw = self.input.state.mouse_look_delta_x + self.input.state.gyro_look_delta_yaw;
        let extra_pitch =
            self.input.state.mouse_look_delta_y + self.input.state.gyro_look_delta_pitch;
        let modern_in = ModernCameraTickInput {
            character: self.scenario.character,
            player_pos: self.scenario.player_position,
            player_yaw: self.scenario.player_yaw,
            linear_speed: locomotion_out.linear_speed,
            right_stick_x: self.input.state.right_stick_x,
            right_stick_y: self.input.state.right_stick_y,
            extra_yaw_delta_rad: extra_yaw,
            extra_pitch_delta_rad: extra_pitch,
            sensitivity: self.stick_sensitivity,
            ready_weapon: self.input.state.ready_weapon_pressed,
            quick_turn_pressed: self.input.state.quick_turn_pressed,
            shoulder_swap_pressed: self.input.state.shoulder_swap_pressed,
            in_bug_room: false,
        };
        let frame = self.modern_camera.tick(
            &modern_in,
            &self.camera.curr_snapshot,
            &self.collision,
            &self.timing,
        );
        let external_or_event_locked =
            self.modern_camera.handoff.locks_camera_controls() || self.event_move.is_active();
        if mode == GameplayCameraMode::FirstPerson && !external_or_event_locked {
            // The FP body always faces the view (including mid quick-turn and after diagonal strafe
            // pre-alignment), matching the camera rig's model-space anchor placement. Never overwrite
            // `player_yaw` while a cutscene, scripted event camera, or `PlayerEventMove` owns the
            // player transform (`SH2-212`).
            self.scenario.player_yaw = self.modern_camera.first_person.look_yaw;
        }
        if mode.is_modern() && !external_or_event_locked {
            self.flashlight_sweep.curr_origin = frame.flashlight_origin;
            self.flashlight_sweep.curr_orientation =
                beam_quat_from_direction(frame.flashlight_dir, self.scenario.player_yaw);
        }
    }

    /// Synchronizes input sensitivity, control scheme, and modern camera settings from [`ControlOptions`] (`SH2-93`).
    pub fn apply_control_options(&mut self, opts: &ControlOptions) {
        self.input.config.scheme = if opts.tank_controls {
            ControlScheme::Tank
        } else {
            ControlScheme::AnalogDirectional
        };
        self.input.config.stick_deadzone = opts.stick_deadzone.clamp(0.0, 0.5);
        self.input.config.vibration_intensity = opts.vibration_intensity.clamp(0.0, 1.0);
        self.stick_sensitivity = opts.stick_sensitivity.clamp(0.2, 4.0);
        self.camera.set_aspect_rail_config(
            opts.aspect_rail_config(self.camera.aspect_rail_config.viewport_aspect),
        );
        self.modern_camera.apply_control_options(
            opts,
            &self.camera.curr_snapshot,
            self.scenario.character,
            self.scenario.player_position,
            self.scenario.player_yaw,
        );
    }

    /// Updates the camera controller's live viewport aspect ratio (`W / H`) while honoring the
    /// active `controls.widescreen_rail_clearance` (`SH2-253`).
    pub fn set_viewport_aspect(&mut self, viewport_aspect: f32, opts: &ControlOptions) {
        self.camera
            .set_aspect_rail_config(opts.aspect_rail_config(viewport_aspect));
    }

    /// Synchronizes Extra Options gameplay settings (`bullet_multiplier`, `view_control`,
    /// `retreat_turn`, `walk_run_control`) into the active simulation (`SH2-253`).
    ///
    /// - `bullet_multiplier`: `SLUS_202.28` `Event/item.c` `ItemGet` (`0x001ad8d0`, `DAT_0122b395`).
    /// - `view_control`: `SLUS_202.28` `Chacter/m3_play.c` `PlayerSearchVIewButtonCheck` (`0x00110e10`, `DAT_0122b390`).
    /// - `retreat_turn`: `SLUS_202.28` `Chacter/m3_play_3d.c` `lower_back_3d` (`0x00116c70`, `DAT_0122b391`).
    /// - `walk_run_control`: `SLUS_202.28` `Chacter/m3_play.c` `PlayerCheckKeyInputDash` (`0x00106c60`, `DAT_0122b392`).
    pub fn apply_game_options(&mut self, opts: &crate::config::GameOptions) {
        self.scenario
            .inventory_mgr
            .set_bullet_multiplier(opts.bullet_multiplier);
        self.input.config.view_control = opts.view_control;
        self.input.config.retreat_turn = opts.retreat_turn;
        self.input.config.walk_run_control = opts.walk_run_control;
    }

    /// Returns the currently active gameplay camera mode (`SH2-93`).
    #[inline]
    pub fn active_camera_mode(&self) -> GameplayCameraMode {
        self.modern_camera.active_mode
    }

    /// Smoothly switches to `mode` (`ClassicPs2Rail`, `OverTheShoulder`, or `FirstPerson`) (`SH2-93`).
    pub fn set_camera_mode(&mut self, mode: GameplayCameraMode) {
        self.modern_camera.set_mode_smooth(
            mode,
            &self.camera.curr_snapshot,
            self.scenario.character,
            self.scenario.player_position,
            self.scenario.player_yaw,
        );
    }

    /// Supplies evaluated character model-space bone matrices (`SH2-8`/`SH2-12`) to anchor First-Person view (`SH2-93`).
    pub fn set_player_skeleton_pose(&mut self, pose_matrices: Option<&[[[f32; 4]; 4]]>) {
        self.modern_camera
            .first_person
            .update_from_skeleton_pose(self.scenario.character, pose_matrices);
    }

    /// Returns the current foreground character mesh visibility directive (`FullBody` vs `HideHeadOnly`) (`SH2-93`).
    #[inline]
    pub fn player_mesh_visibility(&self) -> PlayerMeshVisibility {
        self.modern_camera.curr_frame.player_visibility
    }

    /// Synchronizes scripted `.dds` cutscene camera blending/lock (`SH2-63` / `SH2-93`).
    pub fn sync_cutscene_handoff(&mut self, demo_player: Option<&DramaDemoPlayer>) {
        self.modern_camera.sync_cutscene(demo_player);
    }

    /// Synchronizes scripted stage / `.mes` event camera overrides (`vcSetEventCamParamRefView`
    /// `0x0019db10` / `0x0051d280`, `vcReturnPreAutoCamWork` `0x00195ea0` / `0x0051d520`,
    /// `SH2-212`).
    ///
    /// On release (`active_shot == None`), re-seeds `OverTheShoulder` and `FirstPerson` to the
    /// player's current post-cutscene `(position, yaw)` before restoring gameplay control so the
    /// active modern camera cleanly resumes without snapping to a stale pre-cutscene look angle.
    pub fn sync_scripted_event_camera(
        &mut self,
        active_shot: Option<(CameraSnapshot, bool)>,
        hard_restore: bool,
    ) {
        let exiting_scripted = active_shot.is_none()
            && matches!(
                self.modern_camera.handoff,
                ExternalCameraHandoff::ScriptedEventLocked { .. }
            );
        if exiting_scripted {
            let pos = self.scenario.player_position;
            let yaw = self.scenario.player_yaw;
            if hard_restore {
                self.camera.reset_to_player(pos, yaw);
                self.camera.prev_snapshot = self.camera.curr_snapshot;
                self.modern_camera.reset_to_player(
                    self.scenario.character,
                    pos,
                    yaw,
                    &self.camera.curr_snapshot,
                );
                return;
            }
            self.modern_camera.ots.reset_to_player(pos, yaw);
            self.modern_camera
                .first_person
                .reset_to_player(self.scenario.character, pos, yaw);
        }
        self.modern_camera
            .sync_scripted_event(active_shot, hard_restore);
    }

    /// Synchronizes 2D interactive puzzle/memo cutaway camera lock (`SH2-15` / `SH2-93`).
    pub fn sync_cutaway_handoff(&mut self, cutaway: &CutawayOverlayEngine) {
        self.modern_camera.sync_cutaway(cutaway);
    }

    /// Converts raw desktop mouse motion `(dx_dots, dy_dots)` into sensitivity-scaled yaw/pitch radians
    /// when an active modern camera (`OverTheShoulder` or `FirstPerson`) is unlocked (`SH2-93`).
    pub fn accumulate_mouse_motion_dots(&mut self, dx_dots: f32, dy_dots: f32) {
        if !self.modern_camera.active_mode.is_modern()
            || self.modern_camera.handoff.locks_camera_controls()
        {
            return;
        }
        let aim_scale = if self.input.state.ready_weapon_pressed {
            0.68
        } else {
            1.0
        };
        let rad_per_dot =
            MOUSE_LOOK_RAD_PER_DOT * self.stick_sensitivity.clamp(0.2, 4.0) * aim_scale;
        self.input
            .accumulate_mouse_look(dx_dots * rad_per_dot, dy_dots * rad_per_dot);
    }

    /// Resets both `Ps2CameraController` and `ModernCameraRig` immediately to `(pos, yaw)` on room cuts
    /// or debug teleports (`SH2-93`).
    pub fn reset_cameras_to_player(&mut self, pos: Vec3, yaw: f32) {
        self.camera.reset_to_player(pos, yaw);
        self.modern_camera.reset_to_player(
            self.scenario.character,
            pos,
            yaw,
            &self.camera.curr_snapshot,
        );
    }

    /// Snaps the player to `(pos, yaw)` at the end of a `.dds` cutscene while grounding
    /// root-bone vertical `.dds` offsets (e.g., `first_toilet.dds` `hhh_jms_pos` `Y = -543.2`)
    /// onto the `.cld` floor and smoothly blending `ModernCameraRig` out of the final cutscene
    /// shot back into `active_mode` (`SH2-63` / `SH2-65` / `SH2-93`).
    pub fn handoff_player_after_cutscene(&mut self, pos: Vec3, yaw: f32) {
        let floor_y = self
            .collision
            .sample_floor_height(pos.x, pos.z, pos.y, 1500.0, 1500.0)
            .or_else(|| self.collision.floors.first().map(|tri| tri.v[0][1]))
            .unwrap_or(pos.y);
        let grounded_pos = Vec3::new(pos.x, floor_y, pos.z);
        self.snap_player_transform(grounded_pos, yaw);
        self.camera.reset_to_player(grounded_pos, yaw);
        self.modern_camera.ots.reset_to_player(grounded_pos, yaw);
        self.modern_camera
            .first_person
            .reset_to_player(self.scenario.character, grounded_pos, yaw);
        self.modern_camera.sync_cutscene(None);
    }

    /// Evaluates the active sub-frame [`CameraSnapshot`] across `ClassicPs2Rail`, `OverTheShoulder`,
    /// `FirstPerson`, crossfades, and external handoffs (`SH2-93`).
    #[inline]
    pub fn active_camera_snapshot(&self, alpha: f32) -> CameraSnapshot {
        if self.modern_camera.active_mode == GameplayCameraMode::ClassicPs2Rail
            && matches!(self.modern_camera.transition, ModeTransitionState::Settled)
            && matches!(
                self.modern_camera.handoff,
                ExternalCameraHandoff::GameplayActive
            )
        {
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
        }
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

    /// Returns the active subtle aiming reticle state (`SH2-93`).
    #[inline]
    pub fn active_reticle_state(&self) -> OtsReticleState {
        self.modern_camera.curr_frame.reticle
    }
}

#[cfg(test)]
mod sim_bridge_tests;
