//! Authentic Silent Hill 2 locomotion dynamics, turning speeds, and state machine (PS2 1:1 parity).
//!
//! # Parity & Ground Truth Reference
//! - Derived directly from PlayStation 2 / PC `sh2pc.exe` Director's Cut (`move.c`, `move.h`):
//!   - `0x52e110`: Analog cross dead-zone filter and tilt thresholds.
//!   - `0x54e0f0`: Lower-body movement state selection & transition permissions (`STATE_NEXT`).
//!   - `0x8bf6d8`: State movers (turn on spot, walk, back, strafe, run 1/2/3, strafe run, quick 180° turn).
//!   - `FUN_00548fa0` (`0x00548fa0`) / `FUN_0054f2c0` (`0x0054f2c0`): World velocity scaling: $500\text{ units/s}$ base scalar, water wading $0.65\times$ (`FUN_005348e0`), playable Maria (`0x10e`) at $0.8\times$.
//!   - `FUN_0054b590` (`0x0054b590`): Playable Maria (`0x10e`) vs James footstep & upper-body SFX dispatch.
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
#[cfg(test)]
mod sh2_482_tests;
#[cfg(test)]
mod sh2_495_tests;
#[cfg(test)]
mod sh2_496_tests;
mod states;
mod tables;
#[cfg(test)]
mod tests;
mod transitions;
mod types;
pub mod wall_probe;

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

pub use states::{
    dispatch_player_footstep_sfx, maria_footstep_se_id_for_cld_material,
    maria_lower_footstep_schedule, maria_wall_f_foot_slots, MariaLowerFootstepSlot,
    PlayerFootstepDispatch,
};

pub use tables::{
    filter_tank_stick_3d, LocomotionState, DIRECTION_OFFSET_EASE_RUN_RAD_PER_SEC,
    DIRECTION_OFFSET_EASE_WALK_RAD_PER_SEC, GREAT_KNIFE_BACK_SPEEDS,
    GREAT_KNIFE_QUICK_TURN_SPEED_RAD_PER_SEC, GREAT_KNIFE_STRAFE_SPEEDS, GREAT_KNIFE_WALK_SPEEDS,
    HEEL_STRIKE_FRAMES_GREAT_KNIFE, HEEL_STRIKE_FRAMES_STANDARD, HEEL_STRIKE_FRAMES_TURN,
    MARIA_PLAYABLE_SPEED_MULTIPLIER, MIN_FOOTSTEP_INTERVAL_SECS, QUICK_TURN_SPEED_RAD_PER_SEC,
    SH2_WORLD_UNIT_SCALE, SYNC_BLEND_COMPLETE_Q12, SYNC_BLEND_STEP_Q12_PER_60HZ_TICK,
    WALL_F_MIN_ACTION_DIFFICULTY_CODE, WALL_F_MIN_RUN_DURATION_SECS, WALL_F_NORMAL_DOT_THRESHOLD,
    WATER_SPEED_MULTIPLIER, WATER_TURN_MULTIPLIER,
};
use tables::{get_allowed_transitions, state_bit};
use transitions::WallFStopPhase;

pub use types::{LocomotionInput, LocomotionOutput};
pub use wall_probe::{
    probe_locomotion_wall, LocomotionWallProbe, WallProbeQuery,
    PLAYER_STRAIGHT_LINE_HEAD_Y_OFFSET_MM,
};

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
    /// Continuous running duration in seconds (`SLUS_202.28` `PlayerUpdateStatus` `0x0021c050`
    /// `_DAT_003c83d4` / `sh2pc.exe` `FUN_00556840` `0x00556840` `DAT_01fb80d8`).
    ///
    /// Incremented by `dt` while in `Run1 | Run2 | Run3 | StrafeLeftRun | StrafeRightRun`
    /// (`0x0c..=0x10`) and reset to `0.0` in all other states or during demo/cutscene events
    /// (`m3_play.c:4304`). Must reach `>= 3.0 s` (`WALL_F_MIN_RUN_DURATION_SECS`) to trigger `WallF`.
    pub continuous_run_duration: f32,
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
    /// Previous tick's `WallF` frame (starts at `-1.0` so frame `1` fires cleanly on crossing).
    pub(crate) wall_f_prev_frame: f32,
    /// Tracks whether `WallF`'s frame-4 stop already zeroed `speed_mps`.
    pub(crate) wall_f_stop_phase: WallFStopPhase,
    /// Elapsed 30 fps frame counter while in `LocomotionState::Fall` (`lower_fall` `0x0021f5c0`).
    pub(crate) fall_frame: f32,
    /// Latches `20.0 m/s^2` post-run deceleration (`PlayerSpeedDownToStand` `0x0021c560`) across
    /// brief `Run -> Stand -> TurnLeft/TurnRight`, `Run -> Walk -> Stand`, or `Run -> Fall` chains
    /// until stopped (`speed_mps == 0.0`) or genuine walk speed (`<= 1.5 m/s`).
    pub(crate) decelerating_from_run: bool,
    /// Lower-body Mode-10 animation sync-blend accumulator in Q12 fixed-point (`0.0..4096.0`,
    /// advancing by `128.0` = `0x80` per 60 Hz tick per `Chacter/anime.c:1463-1465`).
    pub(crate) blend_q12: f32,
    /// Lower-body Mode-10 animation sync-blend lock (`_DAT_003c7f6c & 4` / `DAT_01fb7d08 & 4`).
    ///
    /// Armed on gait-to-gait transitions (`PlayerCheckAnimeLower` `0x0010c600` / `FUN_00531db0`
    /// `0x00531db0`, `sh2pc_00530000.c:330-462`) and cleared after `execute_state_dynamics` once
    /// `blend_q12 >= 4096.0` (matching `PlayerCheckAnime` running after `PlayerCheckControl3D` in
    /// `PlayerFunction` `0x0010ede0`, `m3_play.c:4277-4284`).
    pub(crate) blend_lock: bool,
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
            continuous_run_duration: 0.0,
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
            wall_f_prev_frame: -1.0,
            wall_f_stop_phase: WallFStopPhase::Pending,
            fall_frame: 0.0,
            decelerating_from_run: false,
            blend_q12: 0.0,
            blend_lock: false,
        }
    }

    /// Reset internal controller state.
    pub fn reset(&mut self) {
        *self = Self::new();
    }

    /// Resets locomotion state and velocity to `Stand` while refreshing `allowed_states`
    /// (`lower_flg_on` `SLUS_202.28` `0x00106400` / `sh2pc.exe` `0x005395a0`).
    pub fn reset_to_stand(&mut self) {
        self.prev_state = self.state;
        self.state = LocomotionState::Stand;
        self.speed_mps = 0.0;
        self.direction_offset = 0.0;
        self.continuous_run_duration = 0.0;
        self.decelerating_from_run = false;
        self.blend_q12 = 0.0;
        self.blend_lock = false;
        self.allowed_states = get_allowed_transitions(LocomotionState::Stand);
    }

    /// Synchronizes locomotion state and speed from an external scripted driver (`PlayerEventMove`)
    /// while keeping `allowed_states` (`lower_flg_on` `0x00106400`) consistent with `state`.
    pub fn sync_external_state(&mut self, state: LocomotionState, speed_mps: f32) {
        if self.state != state {
            self.prev_state = self.state;
            self.state = state;
            self.blend_q12 = 0.0;
            self.blend_lock = false;
        }
        self.allowed_states = get_allowed_transitions(state);
        self.speed_mps = speed_mps;
        if !state.is_running() {
            self.continuous_run_duration = 0.0;
        }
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

        // 1. Analog Stick Filtering: 3D/Tank (`sh2pc.exe` `FUN_0052e4c0` `0x0052e4c0`) vs 2D (`0x00547fa0`).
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
            (
                tx,
                ty,
                turn_dir,
                signed_ty > 0.0,
                signed_ty < 0.0,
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

        // 1b. Update continuous-run timer (`SLUS_202.28` `PlayerUpdateStatus` `0x0021c050`,
        //     `m3_play_common.c:154-159` `_DAT_003c83d4` / `sh2pc.exe` `FUN_00556840`
        //     `0x00556840`, `sh2pc_00550000.c:3557-3562` `DAT_01fb80d8`) BEFORE state resolution.
        if self.state.is_running() {
            self.continuous_run_duration += dt;
        } else {
            self.continuous_run_duration = 0.0;
        }

        // 2. State Resolution & Permissions (`PlayerUpdateStatusLower3D` 0x0011a430 / `Lower2D` 0x00113470)
        let chosen_state = self.resolve_desired_state(
            input,
            *current_yaw,
            stamina_limit,
            run_held,
            turn_dir,
            fwd,
            back,
            sl,
            sr,
            quick_turn,
        );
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

        // 3b. Advance Mode-10 lower-body animation sync-blend (`Chacter/anime.c:1463-1465`,
        //     `+0x80` = `128.0` per 60 Hz tick, completes at `>= 0x1000` = `4096.0`) AFTER
        //     `execute_state_dynamics` (matching `PlayerCheckAnime` `0x0010ec10` running after
        //     `PlayerCheckControl3D` / `PlayerCheckControl2D` in `PlayerFunction` `0x0010ede0`,
        //     `m3_play.c:4277-4284`).
        if self.blend_lock {
            self.blend_q12 += SYNC_BLEND_STEP_Q12_PER_60HZ_TICK * (dt * 60.0);
            if self.blend_q12 >= SYNC_BLEND_COMPLETE_Q12 {
                self.blend_q12 = 0.0;
                self.blend_lock = false;
            }
        }
        let mut effective_speed_mps = dyn_out.effective_speed_mps;

        // Apply turning rate in Tank controls (`lower_back_3d` `0x00116c70`, `DAT_0122b391`).
        if is_tank && turn_dir != 0.0 && !self.state.is_quick_turn() {
            let effective_turn_dir =
                if self.state == LocomotionState::Back && input.retreat_turn_reverse {
                    -turn_dir
                } else {
                    turn_dir
                };
            *current_yaw += effective_turn_dir * dyn_out.yaw_rate * dt;
        }

        // Direction-offset easing: 2.0 rad/s for walk/strafe, 4.0 rad/s for Run1/2/3 (`m3_play_3d.c`)
        if dyn_out.snap_offset_directly {
            self.direction_offset = dyn_out.target_offset;
        } else if self.state.is_moving() && self.prev_state.is_moving() {
            let diff = wrap_angle(dyn_out.target_offset - self.direction_offset);
            let max_ease = dyn_out.offset_ease_rate * dt;
            self.direction_offset += diff.clamp(-max_ease, max_ease);
        } else if self.state.is_moving() {
            self.direction_offset = dyn_out.target_offset;
        }

        *current_yaw = wrap_angle(*current_yaw);

        // Water wading 0.65x speed scalar (`PlayerUpdatePosition3D` 0x0011c340 & `2D` 0x001153d0)
        if input.in_water {
            effective_speed_mps *= WATER_SPEED_MULTIPLIER;
        }

        // Playable Maria (`0x10e`) 0.8x scalar applied after water 0.65x (`FUN_00548fa0` / `FUN_0054f2c0`).
        let speed_multiplier = if input.is_playable_maria {
            MARIA_PLAYABLE_SPEED_MULTIPLIER
        } else {
            1.0
        };
        let final_speed_units_per_sec =
            (effective_speed_mps * speed_multiplier) * SH2_WORLD_UNIT_SCALE;

        // `PlayerUpdatePosition2D` (`0x001153d0`) / `FUN_00548fa0` (`0x00548fa0`):
        // - `WallF` (`0x11`): translates along `current_yaw` in Vanilla 2D, or `current_yaw + direction_offset`
        //   when `use_3d_wall_f_recoil` is set (modern First-Person matches 3D Tank bounce-back).
        // - `Fall` / `QuickTurn`: translates along `current_yaw + direction_offset`.
        // - Aiming (`is_aiming`): translates along `move_world_angle` without rotating yaw.
        // - Normal 2D: converges `current_yaw` via `PlayerChangeAngleToCameraY`, translates along `current_yaw`.
        let move_angle = if let Some(res_2d) = resolved_2d {
            if self.state == LocomotionState::WallF {
                if input.use_3d_wall_f_recoil {
                    *current_yaw + self.direction_offset
                } else {
                    *current_yaw
                }
            } else if is_2d_yaw_locked_state(self.state) {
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
        let delta_y = input.fall_velocity * SH2_WORLD_UNIT_SCALE;
        let delta_position = Vec3::new(delta_x, delta_y, delta_z);

        let (footstep_triggered, footstep_volume) = self.step_footsteps(
            dt,
            input.is_great_knife,
            input.is_playable_maria,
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
