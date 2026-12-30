//! State entry, transition resolution, and speed ramping (`m3_play_3d.c` / `m3_play_2d.c`).
//!
//! Extracted from `locomotion/mod.rs` to keep the controller orchestration modular (`AGENTS.md` Rule 2).

use std::f32::consts::PI;

use super::tables::{
    get_allowed_transitions, LocomotionState, WALL_F_MIN_ACTION_DIFFICULTY_CODE,
    WALL_F_MIN_RUN_DURATION_SECS, WALL_F_NORMAL_DOT_THRESHOLD,
};
use super::{wrap_angle, LocomotionInput, PlayerLocomotionController};

/// Tracks whether `WallF`'s frame-4 velocity stop has already executed so variable `dt` steps that
/// jump directly across frame `4` (`< 4 -> >= 5`) still zero sprint velocity before recoiling.
///
/// Ground truth: `SLUS_202.28` `lower_wall_f_2d` (`0x001132c0`) / `lower_wall_f_3d` (`0x0011a170`)
/// and `sh2pc.exe` `FUN_00547eb0` (`0x00547eb0`) / `FUN_0054e310` (`0x0054e310`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum WallFStopPhase {
    /// Frames `0..=3` prior to the frame-4 stop.
    #[default]
    Pending,
    /// Frame `>= 4` stop has been executed at least once for the current `WallF` entry.
    Zeroed,
}

impl PlayerLocomotionController {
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

        // Arm Mode-10 lower-body animation sync-blend lock (`_DAT_003c7f6c |= 4` /
        // `DAT_01fb7d08 |= 4`) on gait-to-gait transitions (`0x09..=0x10`, `PlayerCheckAnimeLower`
        // `0x0010c600`, `m3_play.c:3185-3261`; `sh2pc.exe` `FUN_00531db0` `0x00531db0`,
        // `sh2pc_00530000.c:330-462`).
        if self.state.is_sync_blend_gait() && new_state.is_sync_blend_gait() {
            self.blend_q12 = 0.0;
            self.blend_lock = true;
        } else {
            self.blend_q12 = 0.0;
            self.blend_lock = false;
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
                self.wall_f_prev_frame = -1.0;
                self.wall_f_stop_phase = WallFStopPhase::Pending;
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

    /// Resolves the next lower-body [`LocomotionState`] for the current tick.
    ///
    /// Ground truth:
    /// - `SLUS_202.28` `PlayerUpdateStatusLower3D` (`0x0011a430`) / `PlayerUpdateStatusLower2D` (`0x00113470`).
    /// - `sh2pc.exe` `FUN_0054e4a0` (`0x0054e4a0`) / `FUN_00547fa0` (`0x00547fa0`).
    ///
    /// # Prototype vs. Retail Drift Note (`WallF` Entry)
    /// Both binaries test `*(player + 400) == 1` (`SLUS`) / `*(player + 0x160) == 1` (`sh2pc`)
    /// (`wall_head_hit`), `wall_normal_dot <= -0.85` excluding `NaN` (`_DAT_003c7f34` /
    /// `_DAT_01fb7cc8`, x86 `0x005484da..0x005484eb`), `3.0 <= _DAT_003c83d4` / `DAT_01fb80d8`
    /// (`continuous_run_duration >= 3.0 s`, `.rdata` `0x0062ede0`), and `lower_flg_on(0x20000)`
    /// (`can_transition_to(WallF)`). Retail PC `sh2pc.exe` (`0x005484c8`, `0x0054e6d8`)
    /// additionally gates `WallF` behind `DAT_01dbbff4 >= 3` (`ActionDifficulty::Hard`), which
    /// `SLUS_202.28` omits. This controller enforces full retail PC 1:1 parity.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn resolve_desired_state(
        &mut self,
        input: &LocomotionInput,
        current_yaw: f32,
        stamina_limit: f32,
        run_held: bool,
        turn_dir: f32,
        fwd: bool,
        back: bool,
        sl: bool,
        sr: bool,
        quick_turn: bool,
    ) -> LocomotionState {
        // `SLUS_202.28` `lower_stand` (`0x0021d220`, `Chacter/m3_play_common.c:632`) /
        // `lower_flg_on` (`0x00106400`): every tick in `Stand` keeps all standing transitions enabled (`SH2-363`).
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
            desired_state = Some(if input.lower_anim_finished {
                LocomotionState::Stand
            } else {
                LocomotionState::Fall
            });
        } else if self.state == LocomotionState::WallF {
            // `lower_wall_f_3d` (`0x0011a170`) / `lower_wall_f_2d` (`0x001132c0`): exits on `lower_anim_finished`
            desired_state = Some(if input.lower_anim_finished {
                LocomotionState::Stand
            } else {
                LocomotionState::WallF
            });
        } else if input.action_difficulty.to_retail_code() >= WALL_F_MIN_ACTION_DIFFICULTY_CODE
            && self.can_transition_to(LocomotionState::WallF)
            && input.wall_head_hit
            && input.wall_normal_dot <= WALL_F_NORMAL_DOT_THRESHOLD
            && self.continuous_run_duration >= WALL_F_MIN_RUN_DURATION_SECS
        {
            // Head-on sprint collision -> WallF recoil (`sh2pc.exe` `0x00547fa0` / `0x0054e4a0`,
            // x86 `0x005484c8..0x00548510`; `SLUS_202.28` `0x00113470` / `0x0011a430`)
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
            self.quick_turn_target_yaw = wrap_angle(current_yaw + PI);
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

        desired_state.unwrap_or(LocomotionState::Stand)
    }
}
