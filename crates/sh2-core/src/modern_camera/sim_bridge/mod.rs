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

/// Normalized PS2 `R2` button bit (`shSysKeyNormalize` `SLUS_202.28` `0x001be820`).
const PS2_R2_BIT: u32 = 0x80000;

/// Analog trigger digital-activation threshold (`0.25`, matching `SDL_TRIGGER_DIGITAL_THRESHOLD`,
/// `ANDROID_TRIGGER_DIGITAL_THRESHOLD`, and PS2 DualShock 2 `0x40 / 255.0` from `SLUS_202.28`
/// `Item/otn_option.c:139` `0x3f < lVar3`) for modern FPS `L2` ADS / `R2` Fire (`SH2-312`).
const FPS_TRIGGER_THRESHOLD: f32 = 0.25;

/// Remaps gamepad `L2 -> ADS (ready_weapon_pressed)` and `R2 -> Fire (action_pressed /
/// action_triggered)` when `enabled` (`ControlOptions::enable_modern_fps_aiming`), `camera_mode`
/// is [`GameplayCameraMode::FirstPerson`], and the player is `armed` (`SH2-312`).
///
/// Under `ControllerPreset::Type3` (`SLUS_202.28` `Item/otn_option.c` `key_type3` `0x00213750`),
/// physical `L2`/`R2` are bound to `StepLeft`/`StepRight` (`strafe_left`/`strafe_right`) rather
/// than `SearchView`/`Aim`; when `L2`/`R2` analog pressure or trigger bits drive modern FPS
/// ADS/Fire, `strafe_left`/`strafe_right` are cleared so Type 3 players do not trigger accidental
/// digital sidesteps while aiming or firing.
///
/// Leaves unarmed interact, Vanilla PS2 controls, `ClassicPs2Rail`, and `OverTheShoulder`
/// completely untouched.
pub fn remap_gamepad_for_modern_fps_aiming(
    snapshot: &mut crate::input::GamepadSnapshot,
    prev_r2_held: &mut bool,
    enabled: bool,
    camera_mode: GameplayCameraMode,
    armed: bool,
) {
    let r2_now = snapshot.ready_weapon_pressed
        || snapshot.r2_analog_pressure > FPS_TRIGGER_THRESHOLD
        || (snapshot.raw_ps2_bit_triggered & PS2_R2_BIT) != 0;
    let r2_rising =
        ((snapshot.raw_ps2_bit_triggered & PS2_R2_BIT) != 0) || (r2_now && !*prev_r2_held);
    *prev_r2_held = r2_now;

    if !enabled || camera_mode != GameplayCameraMode::FirstPerson || !armed {
        return;
    }

    let l2_held =
        snapshot.search_view_pressed || snapshot.l2_analog_pressure > FPS_TRIGGER_THRESHOLD;
    snapshot.ready_weapon_pressed = l2_held;
    snapshot.search_view_pressed = false;
    if l2_held || r2_now {
        snapshot.strafe_left = false;
        snapshot.strafe_right = false;
    }
    snapshot.action_pressed |= r2_now;
    snapshot.action_triggered |= r2_rising;
}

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
            // Diagonal forward+run deliberately keeps `is_aiming = true` (capped at Aim+Run
            // 2.25 m/s) so `PlayerChangeAngleToCameraY` never twists James's torso away from
            // `look_yaw`, while pure-forward sprint (`|lx| <= 0.21`) unlocks full `Run1..3`.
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
        let external_or_event_locked = self.modern_camera.handoff.locks_camera_controls()
            || self.event_move.is_active()
            || self.camera.on_boat;
        if mode == GameplayCameraMode::FirstPerson && !external_or_event_locked {
            // The FP body always faces the view (including mid quick-turn and after diagonal strafe
            // pre-alignment), matching the camera rig's model-space anchor placement. Never overwrite
            // `player_yaw` while a cutscene, scripted event camera, or `PlayerEventMove` owns the
            // player transform (`SH2-212`).
            self.scenario.player_yaw = self.modern_camera.first_person.look_yaw;
        }
        // Only couple `flashlight_sweep` to camera `aim_dir` in First-Person mode (where James's
        // body yaw is locked to `first_person.look_yaw`). In Over-the-Shoulder mode, James can face
        // any direction relative to the camera (including toward it), so `FlashlightSweepState::tick`
        // (`simulation/mod.rs:381`, driven by `player_yaw` per `shGetJamesLightPos_Calc_Chest`
        // `0x0010f0f0`) owns the chest-pocket flashlight origin and direction (`SH2-359`).
        if mode == GameplayCameraMode::FirstPerson && !external_or_event_locked {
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

    /// Applies modern FPS gamepad trigger remapping (`L2` -> ADS, `R2` -> Fire) when
    /// `ControlOptions::enable_modern_fps_aiming` is active in `FirstPerson` while armed (`SH2-312`).
    pub fn remap_gamepad_snapshot_for_fps(
        &mut self,
        snapshot: &mut crate::input::GamepadSnapshot,
        armed: bool,
    ) {
        remap_gamepad_for_modern_fps_aiming(
            snapshot,
            &mut self.modern_camera.prev_fps_r2_held,
            self.modern_camera.enable_modern_fps_aiming,
            self.modern_camera.active_mode,
            armed,
        );
    }

    /// Steps the First-Person head-bone anchor while the simulation is locked in a scripted player
    /// event animation (`PlayerEventAnimState::Playing`, e.g. `ITEM_PICKUP_CROUCH` `0x4e21` in
    /// `EventExecItem` `0x001aa260` / `EvSubItemGetAndAnim` `0x001ac470`, `SH2-312`).
    ///
    /// Only active when `ControlOptions::first_person_track_event_anim_head` is enabled, the
    /// active camera mode is [`GameplayCameraMode::FirstPerson`], an event animation is playing,
    /// and no external cutscene/cutaway handoff locks the camera. Steps `first_person` with zero
    /// look/stick input from `external_model_head`.
    pub fn step_first_person_head_follow_while_locked(&mut self, dt_sec: f32) -> bool {
        if !self.modern_camera.first_person_track_event_anim_head
            || self.modern_camera.active_mode != GameplayCameraMode::FirstPerson
            || !matches!(
                self.event_anim,
                crate::animation::PlayerEventAnimState::Playing { .. }
            )
            || self.modern_camera.handoff.locks_camera_controls()
            || !dt_sec.is_finite()
            || dt_sec <= 0.0
        {
            return false;
        }

        let zero_in = ModernCameraTickInput {
            character: self.scenario.character,
            player_pos: self.scenario.player_position,
            player_yaw: self.scenario.player_yaw,
            linear_speed: 0.0,
            right_stick_x: 0.0,
            right_stick_y: 0.0,
            extra_yaw_delta_rad: 0.0,
            extra_pitch_delta_rad: 0.0,
            sensitivity: self.stick_sensitivity,
            ready_weapon: false,
            quick_turn_pressed: false,
            shoulder_swap_pressed: false,
            in_bug_room: false,
        };
        let (snap, orig, dir, reticle) = self.modern_camera.first_person.tick_with_dt(
            &zero_in,
            &self.collision,
            &self.modern_camera.spring_config,
            dt_sec,
        );
        self.modern_camera.curr_frame.snapshot = snap;
        self.modern_camera.curr_frame.near_clip =
            self.modern_camera.first_person.config.near_clip_units;
        self.modern_camera.curr_frame.player_visibility = PlayerMeshVisibility::HideHeadOnly;
        self.modern_camera.curr_frame.reticle = reticle;
        self.modern_camera.curr_frame.aim_origin = orig;
        self.modern_camera.curr_frame.aim_dir = dir;
        self.modern_camera.curr_frame.aim_convergence_point = None;
        // Because this runs at display rate with `dt_sec` while `sim_core.clock` is frozen,
        // snap `prev_frame = curr_frame` AFTER updating so any residual `interpolation_alpha()`
        // yields zero 1-frame lag (`SH2-312`).
        self.modern_camera.prev_frame = self.modern_camera.curr_frame;
        true
    }

    /// Returns the current foreground character mesh visibility directive (`FullBody` vs `HideHeadOnly`) (`SH2-93`).
    #[inline]
    pub fn player_mesh_visibility(&self) -> PlayerMeshVisibility {
        self.modern_camera.curr_frame.player_visibility
    }
}

#[cfg(test)]
mod sim_bridge_tests;
