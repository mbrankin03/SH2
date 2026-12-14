//! Bridge methods and locomotion/flashlight coupling connecting `ModernCameraRig` to [`SimulationCore`] (`SH2-93`).

mod handoffs;
mod queries;

use crate::config::ControlOptions;
use crate::input::ControlScheme;
use crate::locomotion::{LocomotionInput, LocomotionOutput};
use crate::simulation::SimulationCore;
use crate::timing::lerp_angle_shortest;

use super::{
    beam_quat_from_direction, GameplayCameraMode, ModernCameraTickInput, PlayerMeshVisibility,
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
                floor_normal: self.active_floor_normal,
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
                GameplayCameraMode::OverTheShoulder | GameplayCameraMode::FirstPerson
                    if external_or_event_locked =>
                {
                    // When yielding FPS/OTS to an authored `.cam` `RoadType::Event` cut (`SH2-260`),
                    // orient 2D directional input against the active rail snapshot rather than the
                    // suppressed modern look yaw.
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
                floor_normal: self.active_floor_normal,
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
        self.sync_cam_event_road_handoff_for_tick();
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

    /// Supplies evaluated character model-space bone matrices (`SH2-8`/`SH2-12`, row-major
    /// `[[f32; 4]; 4]`) to anchor First-Person view (`SH2-93`) and PS2 bone-8 `vcMakeHeroHeadPos`
    /// (`SLUS_202.28` `0x0019e320`, `SH2-286`).
    pub fn set_player_skeleton_pose(&mut self, pose_matrices: Option<&[[[f32; 4]; 4]]>) {
        self.modern_camera
            .first_person
            .update_from_skeleton_pose(self.scenario.character, pose_matrices);
        // `pose_matrices` are row-major (`m[row][col]`); transpose into column-major `glam::Mat4`.
        self.hero_head_bone_model = pose_matrices
            .and_then(|mats| mats.get(crate::camera::HERO_HEAD_BONE_INDEX))
            .map(|m| glam::Mat4::from_cols_array_2d(m).transpose());
        self.sync_camera_crouch_and_head_bone();
    }

    /// Returns the current foreground character mesh visibility directive (`FullBody` vs `HideHeadOnly`) (`SH2-93`).
    #[inline]
    pub fn player_mesh_visibility(&self) -> PlayerMeshVisibility {
        self.modern_camera.curr_frame.player_visibility
    }
}

#[cfg(test)]
mod sim_bridge_tests;
