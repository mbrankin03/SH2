//! Running and strafe-run state dynamics (`lower_run1_3d` / `lower_run2_3d` / `lower_run3_3d` /
//! `lower_lsrun_3d` / `lower_rsrun_3d` and 2D equivalents) with Mode-10 animation sync-blend lock
//! gating (`_DAT_003c7f6c & 4` / `DAT_01fb7d08 & 4`).
//!
//! Extracted from `locomotion/states/mod.rs` to stay well under the 500 LOC modularity target
//! (`AGENTS.md` Rule 2).

use std::f32::consts::PI;

use super::super::control_2d::STRAFE_RUN_2D_ANALOG_WATER_MULTIPLIER;
use super::super::tables::{
    state_bit, DIRECTION_OFFSET_EASE_RUN_RAD_PER_SEC, DIRECTION_OFFSET_EASE_WALK_RAD_PER_SEC,
};
use super::super::{LocomotionInput, LocomotionState, PlayerLocomotionController};
use super::StateDynamicsOutput;

impl PlayerLocomotionController {
    /// Executes `Run1`, `Run2`, and `Run3` lower-body dynamics.
    ///
    /// Ground truth:
    /// - `SLUS_202.28` `lower_run1_3d` (`0x00117ec0`, `m3_play_3d.c:1397`), `lower_run2_3d`
    ///   (`0x001183a0`, `m3_play_3d.c:1465, 1469, 1504`), `lower_run3_3d` (`0x001189d0`,
    ///   `m3_play_3d.c:1592, 1615`), and 2D equivalents `lower_run1_2d` (`0x00112370`,
    ///   `m3_play_2d.c:676`), `lower_run2_2d` (`0x001125a0`, `m3_play_2d.c:729, 733, 757`),
    ///   `lower_run3_2d` (`0x00112930`, `m3_play_2d.c:814, 826`).
    /// - `sh2pc.exe` `Run2 -> Run3` (`0x0054d5cb`) and `Run3 -> Run2` (`0x0054d94b`) gate tier
    ///   transitions on `DAT_01fb7d08 == 0` (`!self.blend_lock`).
    pub(super) fn execute_run_dynamics(
        &mut self,
        input: &LocomotionInput,
        dt: f32,
        tx: f32,
        ty: f32,
        stamina_limit: f32,
    ) -> StateDynamicsOutput {
        let top_speeds = [3.5f32, 4.0f32, 4.8f32];
        let idx = match self.state {
            LocomotionState::Run1 => 0,
            LocomotionState::Run2 => 1,
            _ => 2,
        };
        let target = if input.is_digital_input {
            top_speeds[idx]
        } else {
            top_speeds[idx] * ty
        };

        if self.state == LocomotionState::Run1 {
            // Run1 (`0x00117ec0`): ZERO stamina drain!
            self.ramp_speed(target, 3.0, 3.0, dt);
            if !input.is_digital_input {
                if self.speed_mps < 2.0 {
                    self.speed_mps = 2.0;
                }
                if self.speed_mps > target {
                    self.speed_mps = target;
                }
            }
            if self.speed_mps >= 3.5 && !self.blend_lock {
                self.allowed_states = (self.allowed_states | state_bit(LocomotionState::Run2))
                    & !state_bit(LocomotionState::Run1);
            }
        } else if self.state == LocomotionState::Run2 {
            if !input.ampoule_active {
                self.stamina_frames += dt * 30.0;
            }
            self.ramp_speed(target, 3.0, 3.0, dt);
            if !input.is_digital_input && self.speed_mps <= 3.5 && !self.blend_lock {
                self.allowed_states = (self.allowed_states | state_bit(LocomotionState::Run1))
                    & !state_bit(LocomotionState::Run2);
            }
            if self.speed_mps >= 4.0
                && !self.blend_lock
                && self.stamina_frames < stamina_limit
                && !input.in_water
            {
                self.allowed_states = (self.allowed_states | state_bit(LocomotionState::Run3))
                    & !state_bit(LocomotionState::Run2);
            }
            // `lower_run2_3d`/`lower_run2_2d` (`0x001183a0`/`0x001125a0`): `0x20000` iff `!wall_ahead`.
            if input.wall_ahead {
                self.allowed_states &= !state_bit(LocomotionState::WallF);
            } else {
                self.allowed_states |= state_bit(LocomotionState::WallF);
            }
        } else {
            if !input.ampoule_active {
                self.stamina_frames += dt * 30.0;
            }
            self.ramp_speed(target, 3.0, 3.0, dt);
            if !self.blend_lock
                && (self.stamina_frames >= stamina_limit
                    || (!input.is_digital_input && self.speed_mps <= 4.0))
            {
                self.allowed_states = (self.allowed_states | state_bit(LocomotionState::Run2))
                    & !state_bit(LocomotionState::Run3);
            }
            // `lower_run3_3d`/`lower_run3_2d` (`0x001189d0`/`0x00112930`): `0x20000` iff `!wall_ahead`.
            if input.wall_ahead {
                self.allowed_states &= !state_bit(LocomotionState::WallF);
            } else {
                self.allowed_states |= state_bit(LocomotionState::WallF);
            }
        }

        let yaw_rate = if !input.is_aiming {
            if input.is_digital_input {
                1.7
            } else {
                1.7 * tx
            }
        } else {
            0.0
        };

        StateDynamicsOutput {
            target_offset: 0.0,
            offset_ease_rate: DIRECTION_OFFSET_EASE_RUN_RAD_PER_SEC,
            snap_offset_directly: false,
            yaw_rate,
            effective_speed_mps: self.speed_mps,
        }
    }

    /// Executes `StrafeLeftRun` and `StrafeRightRun` lower-body dynamics.
    ///
    /// Ground truth: `SLUS_202.28` `lower_lsrun_3d` (`0x00118f20`) / `lower_rsrun_3d`
    /// (`0x001192f0`) / `lower_lsrun_2d` (`0x00112be0`) / `lower_rsrun_2d` (`0x00112d80`).
    pub(super) fn execute_strafe_run_dynamics(
        &mut self,
        input: &LocomotionInput,
        dt: f32,
        tx: f32,
        ty: f32,
        is_tank: bool,
    ) -> StateDynamicsOutput {
        if !input.ampoule_active {
            self.stamina_frames += dt * 30.0;
        }
        if !is_tank && !input.is_digital_input {
            let water_mul = if input.in_water {
                STRAFE_RUN_2D_ANALOG_WATER_MULTIPLIER
            } else {
                1.0
            };
            self.speed_mps = ty * 3.8 * water_mul;
        } else {
            self.ramp_speed(3.8, 6.0, 6.0, dt);
        }

        let yaw_rate = if !input.is_aiming {
            if input.is_digital_input {
                1.7
            } else {
                1.7 * tx
            }
        } else {
            0.0
        };

        // `lower_lsrun_3d` (`0x00118f20`) / `lower_rsrun_3d` (`0x001192f0`) and 2D
        // equivalents (`0x00112be0`, `0x00112d80`): enable `0x20000` iff `!wall_ahead`.
        if input.wall_ahead {
            self.allowed_states &= !state_bit(LocomotionState::WallF);
        } else {
            self.allowed_states |= state_bit(LocomotionState::WallF);
        }

        let target_offset = if self.state == LocomotionState::StrafeLeftRun {
            -PI * 0.5
        } else {
            PI * 0.5
        };

        StateDynamicsOutput {
            target_offset,
            offset_ease_rate: DIRECTION_OFFSET_EASE_WALK_RAD_PER_SEC,
            snap_offset_directly: false,
            yaw_rate,
            effective_speed_mps: self.speed_mps,
        }
    }
}
