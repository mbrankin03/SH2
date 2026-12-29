//! Authentic Silent Hill 2 locomotion dynamics, turning speeds, and state machine (PS2 1:1 parity).
//!
//! # Parity & Ground Truth Reference
//! - Derived directly from PlayStation 2 / PC `sh2pc.exe` Director's Cut (`move.c`, `move.h`):
//!   - `0x52e110`: Analog cross dead-zone filter and tilt thresholds.
//!   - `0x54e0f0`: Lower-body movement state selection & transition permissions (`STATE_NEXT`).
//!   - `0x8bf6d8`: State movers (turn on spot, walk, back, strafe, run 1/2/3, strafe run, quick 180° turn).
//!   - `FUN_00548fa0` (`0x00548fa0`) / `FUN_0054f2c0` (`0x0054f2c0`): World velocity scaling: $500\text{ units/s}$ base scalar, water wading $0.65\times$ (`FUN_005348e0`), playable Maria (`0x10e`) at $0.8\times$.
//!   - `0x531a00`: Locomotion animation clip mapping and crossfading.
//!   - `0x533ad0`: Stamina counter: 600 frames at full HP, run 3 stamina limit, stamina recovery when standing/walking.
//!   - `0x5567b0`: Halting deceleration ($10\text{ m/s}^2$ normal, $20\text{ m/s}^2$ post-run).

pub mod control_2d;
#[cfg(test)]
mod control_2d_tests;
pub mod event_move;
#[cfg(test)]
mod sh2_338_tests;
#[cfg(test)]
mod sh2_462_maria_tests;
mod states;
mod tables;
#[cfg(test)]
mod tests;
mod types;

use glam::Vec3;
use std::f32::consts::PI;

pub use control_2d::{
    classify_aim_quadrant_2d, is_2d_yaw_locked_state, player_change_angle_to_camera_y,
    step_guard_2d_speed, AimQuadrant2D, Control2DResolved, Control2DState, AIM_QUADRANT_BACK_RAD,
    AIM_QUADRANT_STRAFE_RAD, CAMERA_YAW_TURN_SCALE, GREAT_KNIFE_WALK_2D_SPEEDS,
    GUARD_2D_PUSHBACK_END_FRAME, GUARD_2D_PUSHBACK_SPEED_MPS, PC_STICK_UNLOCK_ANGLE_RAD,
    STRAFE_RUN_2D_ANALOG_WATER_MULTIPLIER, STRAFE_WALK_2D_AIM_RUN_CAP_MPS,
};

pub use event_move::{
    close_to_angle_target, EventMoveState, PlayerEventMoveController,
    BOUNDARY_WALKBACK_DISTANCE_MM, CLOSE_TO_ANGLE_INV_DENOM, EVENT_MOVE_ANIM_RUN,
    EVENT_MOVE_ANIM_STAND, EVENT_MOVE_ANIM_WALK, EVENT_MOVE_RUN_THRESHOLD_MM,
    EVENT_MOVE_STOP_RADIUS_MM, EVENT_RUN_ACCEL_MPS2, EVENT_RUN_TARGET_SPEED_MPS,
    EVENT_RUN_TURN_GAIN, EVENT_STAND_DECEL_RUN_MPS2, EVENT_STAND_DECEL_WALK_MPS2,
    EVENT_WALK_ACCEL_MPS2, EVENT_WALK_DECEL_MPS2, EVENT_WALK_TARGET_SPEED_MPS,
    EVENT_WALK_TURN_GAIN,
};

pub use tables::{
    filter_tank_stick_3d, LocomotionState, DIRECTION_OFFSET_EASE_RUN_RAD_PER_SEC,
    DIRECTION_OFFSET_EASE_WALK_RAD_PER_SEC, GREAT_KNIFE_BACK_SPEEDS,
    GREAT_KNIFE_QUICK_TURN_SPEED_RAD_PER_SEC, GREAT_KNIFE_STRAFE_SPEEDS, GREAT_KNIFE_WALK_SPEEDS,
    HEEL_STRIKE_FRAMES_GREAT_KNIFE, HEEL_STRIKE_FRAMES_STANDARD, HEEL_STRIKE_FRAMES_TURN,
    MARIA_PLAYABLE_SPEED_MULTIPLIER, MIN_FOOTSTEP_INTERVAL_SECS, QUICK_TURN_SPEED_RAD_PER_SEC,
    SH2_WORLD_UNIT_SCALE, WALL_F_MIN_SPEED_MPS, WALL_F_NORMAL_DOT_THRESHOLD,
    WATER_SPEED_MULTIPLIER, WATER_TURN_MULTIPLIER,
};
use tables::{get_allowed_transitions, state_bit};

pub use types::{LocomotionInput, LocomotionOutput};

/// Full PS2/PC 1:1 authentic player locomotion and turning controller.
#[derive(Debug, Clone)]
pub struct PlayerLocomotionController {
    /// Active locomotion state.
    pub state: LocomotionState,
    /// Previous tick locomotion state.
    pub prev_state: LocomotionState,
    /// Current speed in m/s (multiply by `SH2_WORLD_UNIT_SCALE` for units/s).
    pub speed_mps: f32,
    /// Direction offset relative to character facing yaw (radians).
    pub direction_offset: f32,
    /// Running stamina accumulated (measured in 30 fps frame equivalents, up to 600).
    pub stamina_frames: f32,
    /// Duration in seconds standing completely still (triggers relax after 10.0s).
    pub still_duration: f32,
    /// Quick 180° turn progress angle in radians.
    pub quick_turn_progress: f32,
    /// Target yaw for quick turn completion.
    pub quick_turn_target_yaw: f32,
    /// Camera lock yaw for 2D/Directional control across camera transitions.
    pub cam_lock_yaw: f32,
    /// Stick angle at camera lock.
    pub stick_at_lock: f32,
    /// Whether 2D camera lock is currently engaged (mirrors `control_2d.latched`).
    pub cam_locked: bool,
    /// Full 1:1 PS2/PC 2D control double-buffered camera-cut yaw latch & aiming quadrant state (`m3_play_2d.c`).
    pub control_2d: Control2DState,
    /// Dynamic allowed state transition bitmask.
    pub(crate) allowed_states: u32,
    /// Footstep phase counter (0.0 to 1.0 cycle).
    pub(crate) footstep_phase: f32,
    /// Minimum inter-step debounce timer in seconds (`SH2:EE DoubleFootstepFix.cpp` mitigation).
    pub(crate) footstep_cooldown: f32,
    /// When `true`, gates `MIN_FOOTSTEP_INTERVAL_SECS` (`SH2:EE DoubleFootstepFix.cpp`) active.
    /// Defaults to `false` (strict 1:1 Vanilla PS2 `PlayerCheckSoundLower` `0x002843f0`).
    pub enable_double_footstep_fix: bool,
    /// Elapsed 30 fps frame counter while in `LocomotionState::WallF` (`lower_wall_f_3d` `0x0011a170`).
    pub(crate) wall_f_frame: f32,
    /// Elapsed 30 fps frame counter while in `LocomotionState::Fall` (`lower_fall` `0x0021f5c0`).
    pub(crate) fall_frame: f32,
    /// Latches `20.0 m/s^2` post-run deceleration (`PlayerSpeedDownToStand` `0x0021c560`) across
    /// brief `Run -> Stand -> TurnLeft/TurnRight`, `Run -> Walk -> Stand`, or `Run -> Fall` chains
    /// until stopped (`speed_mps == 0.0`) or genuine walk speed (`<= 1.5 m/s`).
    ///
    /// Parity note: raw `SLUS_202.28` (`0x0021c560`) / `sh2pc.exe` (`0x00556b60`) only inspect
    /// `prev_state` (`DAT_003c7f59` / `DAT_01fb7cf4`); latching across halting/walk-decel transitions
    /// is an intentional fix for `SH2-338` preventing 1-tick transitions from halving decel to `10 m/s^2`
    /// while preserving `10.0 m/s^2` on `Run -> Back`/`StrafeWalk`/`QuickTurn`/`WallF`.
    pub(crate) decelerating_from_run: bool,
}

impl Default for PlayerLocomotionController {
    fn default() -> Self {
        Self::new()
    }
}

impl PlayerLocomotionController {
    /// Creates a new player locomotion controller initialized to standing state.
    pub fn new() -> Self {
        Self {
            state: LocomotionState::Stand,
            prev_state: LocomotionState::Stand,
            speed_mps: 0.0,
            direction_offset: 0.0,
            stamina_frames: 0.0,
            still_duration: 0.0,
            quick_turn_progress: 0.0,
            quick_turn_target_yaw: 0.0,
            cam_lock_yaw: 0.0,
            stick_at_lock: 0.0,
            cam_locked: false,
            control_2d: Control2DState::new(),
            allowed_states: get_allowed_transitions(LocomotionState::Stand),
            footstep_phase: 0.0,
            footstep_cooldown: 0.0,
            enable_double_footstep_fix: false,
            wall_f_frame: 0.0,
            fall_frame: 0.0,
            decelerating_from_run: false,
        }
    }

    /// Reset internal controller state.
    pub fn reset(&mut self) {
        *self = Self::new();
    }

    /// Resets locomotion state and velocity to `Stand` while refreshing `allowed_states`
    /// (`lower_flg_on` `SLUS_202.28` `0x00106400` / `sh2pc.exe` `0x005395a0`) so turning and
    /// backing transitions are immediately available after cutscenes or event locks (`SH2-356`, `SH2-363`).
    pub fn reset_to_stand(&mut self) {
        self.prev_state = self.state;
        self.state = LocomotionState::Stand;
        self.speed_mps = 0.0;
        self.direction_offset = 0.0;
        self.decelerating_from_run = false;
        self.allowed_states = get_allowed_transitions(LocomotionState::Stand);
    }

    /// Synchronizes locomotion state and speed from an external scripted driver (`PlayerEventMove`)
    /// while keeping `allowed_states` (`lower_flg_on` `0x00106400`) consistent with `state`.
    pub fn sync_external_state(&mut self, state: LocomotionState, speed_mps: f32) {
        if self.state != state {
            self.prev_state = self.state;
            self.state = state;
        }
        self.allowed_states = get_allowed_transitions(state);
        self.speed_mps = speed_mps;
        if state == LocomotionState::Stand {
            self.decelerating_from_run = false;
        }
    }

    /// Unlocks the 2D camera-cut yaw latch (used by free-orbit modern camera modes).
    #[inline]
    pub fn unlock_2d_camera_latch(&mut self) {
        self.control_2d.unlock();
        self.cam_locked = false;
    }

    /// Check if transition to target state is currently valid (`lower_flg_on` `0x00106400`).
    #[inline]
    pub fn can_transition_to(&self, target: LocomotionState) -> bool {
        (self.allowed_states & state_bit(target)) != 0
    }

    /// Enter a new locomotion state and initialize starting entry velocity (`0x54e0f0`).
    pub(crate) fn enter_state(&mut self, new_state: LocomotionState) {
        if new_state == self.state {
            return;
        }

        let keeps_run_decel = matches!(
            new_state,
            LocomotionState::Stand
                | LocomotionState::Relax
                | LocomotionState::Tired
                | LocomotionState::Alert
                | LocomotionState::TurnLeft
                | LocomotionState::TurnRight
                | LocomotionState::Walk
                | LocomotionState::Fall
        );
        if self.state.is_running() && keeps_run_decel {
            self.decelerating_from_run = true;
        } else if !keeps_run_decel {
            self.decelerating_from_run = false;
        }

        self.prev_state = self.state;
        self.state = new_state;
        self.still_duration = 0.0;
        self.allowed_states = get_allowed_transitions(new_state);

        // PS2 authentic entry velocities (m/s)
        match new_state {
            LocomotionState::Back => {
                self.speed_mps = 0.6;
            }
            LocomotionState::Walk
            | LocomotionState::StrafeLeftWalk
            | LocomotionState::StrafeRightWalk => {
                if self.speed_mps < 0.6 {
                    self.speed_mps = 0.6;
                }
            }
            LocomotionState::Run1 => {
                if self.speed_mps < 1.5 {
                    self.speed_mps = 1.5;
                }
            }
            LocomotionState::Run2 => {
                if self.speed_mps < 2.5 {
                    self.speed_mps = 2.5;
                }
            }
            LocomotionState::Run3 => {
                if self.speed_mps < 3.0 {
                    self.speed_mps = 3.0;
                }
            }
            LocomotionState::StrafeLeftRun | LocomotionState::StrafeRightRun => {
                self.speed_mps = 2.0;
            }
            LocomotionState::WallF => {
                self.wall_f_frame = 0.0;
            }
            LocomotionState::Fall => {
                self.fall_frame = 0.0;
            }
            _ => {}
        }
    }

    /// Accelerate or decelerate `speed_mps` toward target at specified rates.
    pub(crate) fn ramp_speed(&mut self, target: f32, accel: f32, decel: f32, dt: f32) {
        if self.speed_mps < target {
            self.speed_mps += accel * dt;
            if self.speed_mps > target {
                self.speed_mps = target;
            }
        } else if self.speed_mps > target {
            self.speed_mps -= decel * dt;
            if self.speed_mps < target {
                self.speed_mps = target;
            }
        }
    }

    /// Step player locomotion and turning dynamics by delta time `dt` (seconds).
    ///
    /// Modifies `current_yaw` in place and returns position displacement and metadata.
    pub fn update(
        &mut self,
        input: &LocomotionInput,
        current_yaw: &mut f32,
        dt: f32,
        is_tank: bool,
    ) -> LocomotionOutput {
        let initial_yaw = *current_yaw;
        let hp_clamped = input.health_fraction.clamp(0.0, 1.0);
        let stamina_limit = 600.0 * hp_clamped;

        // 1. Analog Stick Filtering: 3D/Tank (`sh2pc.exe` `FUN_0052e4c0` `0x0052e4c0`, `DAT_01dbc008 == 0`)
        //    vs. 2D/Directional (`m3_play_2d.c` / `sh2pc.exe` `0x00547fa0`, `DAT_01dbc008 == 1`).
        let run_held = input.run_held;
        let (tx, ty, turn_dir, fwd, back, sl, sr, resolved_2d) = if is_tank {
            let (signed_tx, signed_ty) = filter_tank_stick_3d(input.stick_x, input.stick_y);
            let tx = signed_tx.abs();
            let ty = signed_ty.abs();
            let turn_dir = if signed_tx > 0.0 {
                1.0
            } else if signed_tx < 0.0 {
                -1.0
            } else {
                0.0
            };
            let fwd = signed_ty > 0.0;
            let back = signed_ty < 0.0;
            (
                tx,
                ty,
                turn_dir,
                fwd,
                back,
                input.strafe_left,
                input.strafe_right,
                None,
            )
        } else {
            let res = self
                .control_2d
                .resolve_tick(input, *current_yaw, self.state);
            self.cam_locked = self.control_2d.latched;
            self.cam_lock_yaw = self.control_2d.active_read_yaw();
            self.stick_at_lock = self.control_2d.stick_angle_at_latch;
            (
                0.0,
                res.stick_mag,
                0.0,
                res.fwd,
                res.back,
                res.strafe_left,
                res.strafe_right,
                Some(res),
            )
        };
        let quick_turn = input.quick_turn_pressed || (sl && sr);

        // 2. State Resolution & Permissions (`PlayerUpdateStatusLower3D` 0x0011a430 / `Lower2D` 0x00113470)
        // `SLUS_202.28` `lower_stand` (`0x0021d220`, `Chacter/m3_play_common.c:632`) /
        // `lower_flg_on` (`0x00106400`): every tick in `Stand` keeps all standing transitions
        // (`TurnLeft`, `TurnRight`, `Back`, `Walk`, `Run1`, `QuickTurn*`, `Strafe*`) enabled
        // (`SH2-363`).
        if self.state == LocomotionState::Stand {
            self.allowed_states = get_allowed_transitions(LocomotionState::Stand);
        }
        let can_run = run_held && !input.wall_ahead && !input.is_great_knife && !input.is_aiming;

        let mut desired_state = None;

        // `PlayerSetHeight` (`0x00107aa0`) Fall trigger (> 250 mm drop)
        if input.trigger_fall && self.state != LocomotionState::Fall {
            desired_state = Some(LocomotionState::Fall);
        } else if self.state == LocomotionState::Fall {
            // `lower_fall` (`0x0021f5c0`): exits to Stand when `(_DAT_003c7f70 & 1) != 0` (`lower_anim_finished`)
            if input.lower_anim_finished {
                desired_state = Some(LocomotionState::Stand);
            } else {
                desired_state = Some(LocomotionState::Fall);
            }
        } else if self.state == LocomotionState::WallF {
            // `lower_wall_f_3d` (`0x0011a170`): exits to Stand when `(_DAT_003c7f70 & 1) != 0` (`lower_anim_finished`)
            if input.lower_anim_finished {
                desired_state = Some(LocomotionState::Stand);
            } else {
                desired_state = Some(LocomotionState::WallF);
            }
        } else if matches!(
            self.state,
            LocomotionState::Run2
                | LocomotionState::Run3
                | LocomotionState::StrafeLeftRun
                | LocomotionState::StrafeRightRun
        ) && input.wall_head_hit
            && input.wall_normal_dot <= WALL_F_NORMAL_DOT_THRESHOLD
            && self.speed_mps >= WALL_F_MIN_SPEED_MPS
        {
            // Head-on sprint collision -> WallF recoil (`0x0011a430` line 2416)
            desired_state = Some(LocomotionState::WallF);
        } else if self.state.is_quick_turn() {
            desired_state = Some(self.state);
        } else if quick_turn && self.can_transition_to(LocomotionState::QuickTurnLeft) {
            desired_state = Some(if turn_dir > 0.0 {
                LocomotionState::QuickTurnRight
            } else {
                LocomotionState::QuickTurnLeft
            });
            self.quick_turn_progress = 0.0;
            self.quick_turn_target_yaw = wrap_angle(*current_yaw + PI);
        } else if fwd {
            if can_run {
                if self.can_transition_to(LocomotionState::Run3) {
                    desired_state = Some(LocomotionState::Run3);
                } else if self.can_transition_to(LocomotionState::Run2) {
                    desired_state = Some(LocomotionState::Run2);
                } else if self.can_transition_to(LocomotionState::Run1) {
                    desired_state = Some(LocomotionState::Run1);
                }
            }
            if desired_state.is_none() && self.can_transition_to(LocomotionState::Walk) {
                desired_state = Some(LocomotionState::Walk);
            }
        } else if back && self.can_transition_to(LocomotionState::Back) {
            desired_state = Some(LocomotionState::Back);
        } else if sl != sr {
            let walk_s = if sl {
                LocomotionState::StrafeLeftWalk
            } else {
                LocomotionState::StrafeRightWalk
            };
            let run_s = if sl {
                LocomotionState::StrafeLeftRun
            } else {
                LocomotionState::StrafeRightRun
            };
            if can_run && self.can_transition_to(run_s) {
                desired_state = Some(run_s);
            } else if self.can_transition_to(walk_s) {
                desired_state = Some(walk_s);
            }
        }

        if desired_state.is_none() && turn_dir != 0.0 && !back {
            let turn_state = if turn_dir < 0.0 {
                LocomotionState::TurnLeft
            } else {
                LocomotionState::TurnRight
            };
            if self.can_transition_to(turn_state) {
                desired_state = Some(turn_state);
            }
        }

        if desired_state.is_none() {
            if (self.state == LocomotionState::Relax || self.state == LocomotionState::Alert)
                && self.still_duration < 3.0
            {
                desired_state = Some(self.state);
            } else if self.stamina_frames > stamina_limit / 3.0 {
                desired_state = Some(LocomotionState::Tired);
            } else if self.state == LocomotionState::Stand && self.still_duration >= 10.0 {
                desired_state = Some(if input.enemy_near {
                    LocomotionState::Alert
                } else {
                    LocomotionState::Relax
                });
            } else {
                desired_state = Some(LocomotionState::Stand);
            }
        }

        let chosen_state = desired_state.unwrap_or(LocomotionState::Stand);
        self.enter_state(chosen_state);

        // 3. Execute State Dynamics & Speeds (`m3_play_3d.c` / `m3_play_2d.c` / `m3_play_common.c`)
        let dyn_out = self.execute_state_dynamics(
            input,
            current_yaw,
            dt,
            tx,
            ty,
            run_held,
            stamina_limit,
            is_tank,
        );
        let target_offset = dyn_out.target_offset;
        let offset_ease_rate = dyn_out.offset_ease_rate;
        let snap_offset_directly = dyn_out.snap_offset_directly;
        let yaw_rate = dyn_out.yaw_rate;
        let mut effective_speed_mps = dyn_out.effective_speed_mps;

        // Apply turning rate in Tank controls (`lower_back_3d` `0x00116c70`, `DAT_0122b391`:
        // when `RetreatTurnMode::Reverse` is active and walking backward, negate turn direction).
        if is_tank && turn_dir != 0.0 && !self.state.is_quick_turn() {
            let effective_turn_dir =
                if self.state == LocomotionState::Back && input.retreat_turn_reverse {
                    -turn_dir
                } else {
                    turn_dir
                };
            *current_yaw += effective_turn_dir * yaw_rate * dt;
        }

        // Direction-offset easing: 2.0 rad/s for walk/strafe, 4.0 rad/s for Run1/2/3 (`m3_play_3d.c`)
        if snap_offset_directly {
            self.direction_offset = target_offset;
        } else if self.state.is_moving() && self.prev_state.is_moving() {
            let diff = wrap_angle(target_offset - self.direction_offset);
            let max_ease = offset_ease_rate * dt;
            self.direction_offset += diff.clamp(-max_ease, max_ease);
        } else if self.state.is_moving() {
            self.direction_offset = target_offset;
        }

        *current_yaw = wrap_angle(*current_yaw);

        // Water wading 0.65x speed scalar (`PlayerUpdatePosition3D` 0x0011c340 & `2D` 0x001153d0)
        if input.in_water {
            effective_speed_mps *= WATER_SPEED_MULTIPLIER;
        }

        // Playable Maria (`0x10e`, *Born From a Wish*) `0.8x` scalar, applied after water `0.65x`
        // (`sh2pc.exe` `FUN_00548fa0` `0x00548fa0` & `FUN_0054f2c0` `0x0054f2c0`): keep `speed_mps`
        // unscaled (`+0xa8`), scale `effective_speed_mps` (`+0xac`) before multiplying by `500.0`.
        let speed_multiplier = if input.is_playable_maria {
            MARIA_PLAYABLE_SPEED_MULTIPLIER
        } else {
            1.0
        };
        let final_speed_units_per_sec =
            (effective_speed_mps * speed_multiplier) * SH2_WORLD_UNIT_SCALE;
        // `PlayerUpdatePosition2D` (`SLUS_202.28` `0x001153d0` / `sh2pc.exe` `0x00548fa0`):
        // - Locked states (`WallF`, `Fall`, `QuickTurn`): skip `PlayerChangeAngleToCameraY`, move along `yaw + offset`.
        // - Aiming (`is_aiming`): skip `PlayerChangeAngleToCameraY`, translate directly along `move_world_angle` (`+0xb8`).
        // - Normal 2D: converge `current_yaw` via `PlayerChangeAngleToCameraY`, then translate along `current_yaw` (`+0x34`).
        let move_angle = if let Some(res_2d) = resolved_2d {
            if is_2d_yaw_locked_state(self.state) {
                *current_yaw + self.direction_offset
            } else if input.is_aiming {
                res_2d.move_world_angle
            } else {
                if res_2d.stick_mag > 0.0 {
                    player_change_angle_to_camera_y(current_yaw, res_2d.move_world_angle, dt);
                }
                *current_yaw
            }
        } else {
            *current_yaw + self.direction_offset
        };

        // Slope cos^2 scaling (`PlayerUpdatePosition3D` 0x0011c340 lines 3039-3042)
        let cos_nx = input.floor_normal.x.cos();
        let cos_nz = input.floor_normal.z.cos();
        let delta_x = move_angle.sin() * final_speed_units_per_sec * dt * cos_nx * cos_nx;
        let delta_z = move_angle.cos() * final_speed_units_per_sec * dt * cos_nz * cos_nz;
        // Freefall vertical displacement (`PlayerUpdatePosition3D` 0x0011c340 lines 3038, 3044):
        // `chara+0x44 = chara+0xb4` (`fall_velocity`), `_DAT_003c7f14 = (chara+0x44) * 500.0`.
        let delta_y = input.fall_velocity * SH2_WORLD_UNIT_SCALE;
        let delta_position = Vec3::new(delta_x, delta_y, delta_z);

        let (footstep_triggered, footstep_volume) = self.step_footsteps(
            dt,
            input.is_great_knife,
            self.enable_double_footstep_fix || input.enable_double_footstep_fix,
        );

        let turn_speed = if dt > 0.0 {
            wrap_angle(*current_yaw - initial_yaw) / dt
        } else {
            0.0
        };

        LocomotionOutput {
            delta_position,
            turn_speed_rad_per_sec: turn_speed,
            state: self.state,
            linear_speed: final_speed_units_per_sec,
            footstep_triggered,
            footstep_volume,
        }
    }
}

/// Helper to wrap angles within `[-PI, PI]`.
#[inline]
pub fn wrap_angle(mut angle: f32) -> f32 {
    while angle > PI {
        angle -= 2.0 * PI;
    }
    while angle < -PI {
        angle += 2.0 * PI;
    }
    angle
}
