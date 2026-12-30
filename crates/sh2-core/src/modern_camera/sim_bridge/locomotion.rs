//! Locomotion input builders bridging [`super::super::ModernCameraRig`] and [`SimulationCore`].
//!
//! Extracted from `modern_camera/sim_bridge/mod.rs` so both files remain comfortably under
//! 400 LOC (`AGENTS.md` Rule 2).

use crate::input::ControlScheme;
use crate::locomotion::LocomotionInput;
use crate::simulation::SimulationCore;
use crate::timing::lerp_angle_shortest;

use super::GameplayCameraMode;

impl SimulationCore {
    /// Builds per-tick `(LocomotionInput, is_tank)` and pre-aligns `player_yaw` for `FirstPerson`
    /// and weapon-readied `OverTheShoulder` so strafe and backpedal never fight free-look (`SH2-93`).
    pub(crate) fn prepare_locomotion_for_camera(&mut self) -> (LocomotionInput, bool) {
        let mode = self.modern_camera.active_mode;
        let external_or_event_locked = self.modern_camera.handoff.locks_camera_controls()
            || self.event_move.is_active()
            || self.camera.on_boat;
        let body_locked_strafe = !external_or_event_locked
            && (mode == GameplayCameraMode::FirstPerson
                || (mode == GameplayCameraMode::OverTheShoulder
                    && self.input.state.ready_weapon_pressed));

        let is_playable_maria =
            self.scenario.character == crate::scenario::PlayableCharacter::Maria;
        let lx = self.input.state.left_stick_x;
        let ly = self.input.state.left_stick_y;
        let modern_fps_strafe = self.modern_camera.enable_modern_fps_aiming
            && mode == GameplayCameraMode::FirstPerson
            && !external_or_event_locked;

        if body_locked_strafe
            && !self.locomotion.state.is_quick_turn()
            && !self.input.state.quick_turn_pressed
        {
            if mode == GameplayCameraMode::FirstPerson {
                let diag_offset = if modern_fps_strafe {
                    0.0
                } else if ly > 0.21 && lx.abs() > 0.21 {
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

        if modern_fps_strafe {
            // Smooth 2D analog strafe in `look_yaw` basis (`PlayerUpdatePosition2D` `0x001153d0`)
            // without `diag_offset` body twist or digital `PlayerSideStep` snapping (`SH2-312`).
            // Enables `use_3d_wall_f_recoil` so First-Person `WallF` bounces backward like 3D Tank
            // (`lower_wall_f_3d` `0x0011a170` / `FUN_0054e310` `0x0054e310`).
            self.locomotion.unlock_2d_camera_latch();
            let forward_only_sprint = !self.input.state.ready_weapon_pressed
                && self.input.state.is_running
                && ly > 0.21
                && lx.abs() <= 0.21;
            let camera_yaw = self.modern_camera.first_person.look_yaw;
            let wall_probe = self.probe_locomotion_wall_for_tick(
                camera_yaw,
                lx,
                ly,
                false,
                false,
                false,
                is_playable_maria,
            );
            let input = LocomotionInput {
                stick_x: lx,
                stick_y: ly,
                run_held: self.input.state.is_running,
                strafe_left: false,
                strafe_right: false,
                quick_turn_pressed: self.input.state.quick_turn_pressed,
                wall_ahead: wall_probe.wall_ahead,
                wall_head_hit: wall_probe.wall_head_hit,
                wall_normal_dot: wall_probe.wall_normal_dot,
                lower_anim_finished: self.is_lower_state_anim_finished(),
                enemy_near: false,
                health_fraction: self.scenario.health / 100.0,
                is_playable_maria,
                floor_normal: self.active_floor_normal,
                camera_yaw,
                camera_move_smooth: true,
                search_view_active: false,
                is_aiming: !forward_only_sprint,
                is_digital_input: self.input.state.is_digital_input,
                retreat_turn_reverse: self.input.config.retreat_turn
                    == crate::config::RetreatTurnMode::Reverse,
                use_3d_wall_f_recoil: true,
                action_difficulty: self.scenario.action_difficulty,
                ..Default::default()
            };
            (input, false)
        } else if body_locked_strafe {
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
            let wall_probe = self.probe_locomotion_wall_for_tick(
                self.scenario.player_yaw,
                0.0,
                stick_y,
                strafe_left,
                strafe_right,
                true,
                is_playable_maria,
            );

            let input = LocomotionInput {
                stick_x: 0.0,
                stick_y,
                run_held: self.input.state.is_running,
                strafe_left,
                strafe_right,
                quick_turn_pressed: self.input.state.quick_turn_pressed,
                wall_ahead: wall_probe.wall_ahead,
                wall_head_hit: wall_probe.wall_head_hit,
                wall_normal_dot: wall_probe.wall_normal_dot,
                lower_anim_finished: self.is_lower_state_anim_finished(),
                enemy_near: false,
                health_fraction: self.scenario.health / 100.0,
                is_playable_maria,
                floor_normal: self.active_floor_normal,
                camera_yaw: self.scenario.player_yaw,
                is_digital_input: self.input.state.is_digital_input,
                action_difficulty: self.scenario.action_difficulty,
                ..Default::default()
            };
            (input, true)
        } else {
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
            let wall_probe = self.probe_locomotion_wall_for_tick(
                camera_yaw,
                lx,
                ly,
                self.input.state.strafe_left,
                self.input.state.strafe_right,
                is_tank,
                is_playable_maria,
            );
            let input = LocomotionInput {
                stick_x: lx,
                stick_y: ly,
                run_held: self.input.state.is_running,
                strafe_left: self.input.state.strafe_left,
                strafe_right: self.input.state.strafe_right,
                quick_turn_pressed: self.input.state.quick_turn_pressed,
                wall_ahead: wall_probe.wall_ahead,
                wall_head_hit: wall_probe.wall_head_hit,
                wall_normal_dot: wall_probe.wall_normal_dot,
                lower_anim_finished: self.is_lower_state_anim_finished(),
                enemy_near: false,
                health_fraction: self.scenario.health / 100.0,
                is_playable_maria,
                floor_normal: self.active_floor_normal,
                camera_yaw,
                camera_move_smooth: mode != GameplayCameraMode::ClassicPs2Rail
                    || self.camera.last_move_smooth,
                search_view_active: mode == GameplayCameraMode::ClassicPs2Rail
                    && self.input.state.search_view_active,
                is_aiming: self.input.state.ready_weapon_pressed,
                is_digital_input: self.input.state.is_digital_input,
                retreat_turn_reverse: self.input.config.retreat_turn
                    == crate::config::RetreatTurnMode::Reverse,
                action_difficulty: self.scenario.action_difficulty,
                ..Default::default()
            };
            (input, is_tank)
        }
    }
}
