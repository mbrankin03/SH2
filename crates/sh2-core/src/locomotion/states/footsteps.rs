//! Locomotion footstep cadence and playable Maria (`0x10e`) lower/upper SFX dispatch.
//!
//! # Ground Truth
//! - **James lower footsteps:** `SLUS_202.28` `Chacter/m3_play_efect.c` `PlayerCheckSoundLower`
//!   (`0x002843f0`) / `sh2pc.exe` `FUN_0054ad50` (`0x0054ad50`, `sh2pc_00540000.c:6790-7260`).
//! - **Playable Maria dispatcher:** `sh2pc.exe` `FUN_0054b590` (`0x0054b590`,
//!   `sh2pc_00540000.c:7264-7274`): branches on `*(short *)(player + 0x10) == 0x10e` to
//!   [`FUN_00549500`] + [`FUN_005498b0`] instead of James's `FUN_0054ad50` + `FUN_0054a1d0`.
//! - **Playable Maria lower footsteps:** `sh2pc.exe` `FUN_00549500` (`0x00549500`,
//!   `sh2pc_00540000.c:5586-5807`, jump tables `0x549810`, `0x549828`, `0x54985c`, `0x549890`).
//! - **Playable Maria upper SFX:** `sh2pc.exe` `FUN_005498b0` (`0x005498b0`,
//!   `sh2pc_00540000.c:5810-6200`, jump tables `0x549c80`, `0x549cc0`, `0x549cf4`, `0x549d14`).

use crate::locomotion::tables::{
    HEEL_STRIKE_FRAMES_GREAT_KNIFE, HEEL_STRIKE_FRAMES_STANDARD, HEEL_STRIKE_FRAMES_TURN,
    MIN_FOOTSTEP_INTERVAL_SECS,
};
use crate::locomotion::{LocomotionState, PlayerLocomotionController};

/// Playable Maria (`0x10e`) `WallF` lower-body footstep frames (30 Hz animation frames `1, 3, 12, 16`).
///
/// Ground truth: `sh2pc.exe` `FUN_00549500` (`0x00549500`, `0x5495b1..0x5495c4`).
pub const MARIA_WALL_F_FOOTSTEP_FRAMES: [f32; 4] = [1.0, 3.0, 12.0, 16.0];

/// Playable Maria (`0x10e`) `WallF` lower-body footstep volumes matching [`MARIA_WALL_F_FOOTSTEP_FRAMES`].
///
/// Ground truth: `sh2pc.exe` `FUN_00549500` (`0x00549500`, `0x5495c5..0x5495e4`:
/// `0x3f666666`, `0x3f4ccccd`, `0x3f19999a`, `0x3ecccccd` = `[0.9, 0.8, 0.6, 0.4]`).
pub const MARIA_WALL_F_FOOTSTEP_VOLUMES: [f32; 4] = [0.9, 0.8, 0.6, 0.4];

/// Footstep / upper-SFX volume threshold (`0.6`, `.rdata` `0x69f38c`) setting `DAT_01fb811c = 1`
/// (dust/splash alert bit). Checked as `>= 0.6` in `FUN_00549500` (`0x5497d2`) and `> 0.6` in
/// `FUN_005498b0` (`0x549c42`).
pub const MARIA_FOOTSTEP_DUST_VOLUME_THRESHOLD: f32 = 0.6;

/// Single slot in playable Maria's 4-entry `local_128` lower-body footstep schedule (`FUN_00549500`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MariaLowerFootstepSlot {
    /// 30 Hz lower-body animation frame at which this step fires.
    pub frame: u8,
    /// Foot selector (`1` = `local_10c` / `DAT_01fb7e50` bone `0x1a`/`0x16`, `2` = `local_108` / `DAT_01fb7e78` bone `0x18`/`0x14`).
    pub foot: u8,
    /// Linear playback volume (`0.0..=1.0`).
    pub volume: f32,
}

/// Top-level player SFX dispatcher result mirroring `sh2pc.exe` `FUN_0054b590` (`0x0054b590`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlayerFootstepDispatch {
    /// Playable Maria (`0x10e`): routes to `FUN_00549500` + `FUN_005498b0`.
    Maria,
    /// James (`!= 0x10e`): routes to `FUN_0054ad50` + `FUN_0054a1d0`.
    James,
}

/// Selects the player footstep/action SFX path (`sh2pc.exe` `FUN_0054b590` `0x0054b590`).
#[inline]
pub const fn dispatch_player_footstep_sfx(is_playable_maria: bool) -> PlayerFootstepDispatch {
    if is_playable_maria {
        PlayerFootstepDispatch::Maria
    } else {
        PlayerFootstepDispatch::James
    }
}

/// Maps a raw `.cld` `FloorTriangle::material` ID (`0..=12`, or fallback `12`) to Maria's exact
/// `se_id` (`0x4a57..=0x4a5e` -> `sddata[177..=184]`).
///
/// Ground truth: `sh2pc.exe` `FUN_00549500` (`0x00549500`, switch at `0x549618`, jump table
/// `0x549828`). Verified directly against `sh2pc.exe` bytes:
/// - `1 => 0x4a5b` (`sddata[182]`)
/// - `2 => 0x4a58` (`sddata[179]`)
/// - `5 => 0x4a5e` (`sddata[180]`)
/// - `6 => 0x4a5d` (`sddata[183]`)
/// - `7 => 0x4a5c` (`sddata[184]`)
/// - `8 => 0x4a59` (`sddata[181]`)
/// - `10 => 0x4a5a` (`sddata[178]`)
/// - `0 | 3 | 4 | 9 | 11 | 12 | _ => 0x4a57` (`sddata[177]`, default initialized `esi = 0xc`)
#[inline]
pub const fn maria_footstep_se_id_for_cld_material(raw_cld_material: u32) -> u16 {
    match raw_cld_material {
        1 => 0x4a5b,
        2 => 0x4a58,
        5 => 0x4a5e,
        6 => 0x4a5d,
        7 => 0x4a5c,
        8 => 0x4a59,
        10 => 0x4a5a,
        _ => 0x4a57,
    }
}

/// Returns Maria's 4-slot `WallF` foot assignment (`1` vs `2`) indexed by `prev_state`
/// (`DAT_01fb7cf4`, `sh2pc.exe` `FUN_00549500` `0x549695`, jump table `0x549890`).
#[inline]
pub const fn maria_wall_f_foot_slots(prev_state: LocomotionState) -> [u8; 4] {
    match prev_state {
        LocomotionState::Run1 | LocomotionState::Run2 | LocomotionState::Run3 => [1, 2, 1, 2],
        LocomotionState::StrafeLeftRun => [2, 1, 1, 2],
        LocomotionState::StrafeRightRun => [1, 2, 2, 1],
        _ => [0, 0, 0, 0],
    }
}

/// Returns playable Maria's (`0x10e`) 4-slot lower-body footstep schedule (`FUN_00549500`
/// `0x00549500`, `sh2pc_00540000.c:5633-5760`). Never applies James's Great Knife `[3, 14]` frames.
pub const fn maria_lower_footstep_schedule(
    state: LocomotionState,
    prev_state: LocomotionState,
) -> [Option<MariaLowerFootstepSlot>; 4] {
    match state {
        LocomotionState::TurnLeft => [
            Some(MariaLowerFootstepSlot {
                frame: 6,
                foot: 2,
                volume: 0.5,
            }),
            Some(MariaLowerFootstepSlot {
                frame: 13,
                foot: 1,
                volume: 0.5,
            }),
            None,
            None,
        ],
        LocomotionState::TurnRight => [
            Some(MariaLowerFootstepSlot {
                frame: 6,
                foot: 1,
                volume: 0.5,
            }),
            Some(MariaLowerFootstepSlot {
                frame: 13,
                foot: 2,
                volume: 0.5,
            }),
            None,
            None,
        ],
        LocomotionState::Back
        | LocomotionState::Walk
        | LocomotionState::StrafeLeftWalk
        | LocomotionState::StrafeRightWalk
        | LocomotionState::Run1
        | LocomotionState::Run2
        | LocomotionState::Run3
        | LocomotionState::StrafeLeftRun
        | LocomotionState::StrafeRightRun => {
            let vol = if matches!(
                state,
                LocomotionState::Run1
                    | LocomotionState::Run2
                    | LocomotionState::Run3
                    | LocomotionState::StrafeLeftRun
                    | LocomotionState::StrafeRightRun
            ) {
                0.8
            } else {
                0.5
            };
            [
                Some(MariaLowerFootstepSlot {
                    frame: 5,
                    foot: 1,
                    volume: vol,
                }),
                Some(MariaLowerFootstepSlot {
                    frame: 17,
                    foot: 2,
                    volume: vol,
                }),
                None,
                None,
            ]
        }
        LocomotionState::WallF => {
            let feet = maria_wall_f_foot_slots(prev_state);
            [
                Some(MariaLowerFootstepSlot {
                    frame: MARIA_WALL_F_FOOTSTEP_FRAMES[0] as u8,
                    foot: feet[0],
                    volume: MARIA_WALL_F_FOOTSTEP_VOLUMES[0],
                }),
                Some(MariaLowerFootstepSlot {
                    frame: MARIA_WALL_F_FOOTSTEP_FRAMES[1] as u8,
                    foot: feet[1],
                    volume: MARIA_WALL_F_FOOTSTEP_VOLUMES[1],
                }),
                Some(MariaLowerFootstepSlot {
                    frame: MARIA_WALL_F_FOOTSTEP_FRAMES[2] as u8,
                    foot: feet[2],
                    volume: MARIA_WALL_F_FOOTSTEP_VOLUMES[2],
                }),
                Some(MariaLowerFootstepSlot {
                    frame: MARIA_WALL_F_FOOTSTEP_FRAMES[3] as u8,
                    foot: feet[3],
                    volume: MARIA_WALL_F_FOOTSTEP_VOLUMES[3],
                }),
            ]
        }
        _ => [None, None, None, None],
    }
}

/// Upper-body action states handled by playable Maria's `FUN_005498b0` (`0x005498b0`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum MariaUpperSfxState {
    /// `upper_st == 0x03`: exhausted / tired breath.
    Tired,
    /// `upper_st == 0x11`: wall impact stumble (`WallF`).
    WallF,
    /// `upper_st == 0x12` / `0x13`: knockdown / fall body thud.
    FallOrDown,
    /// `upper_st == 0x15`: guard brace.
    Guard,
    /// `upper_st == 0x18`: death fall.
    Die,
    /// `upper_st == 0x19`: hit reaction (`is_dead == false` vs `true` / `DAT_01fb8117`).
    Damage {
        /// `DAT_01fb8117 != 0` when Maria is already dead/dying on the ground.
        is_dead: bool,
    },
    /// `upper_st == 0x1c` with Revolver (`weapon == 9`, anim `0x5275` / `0x5276`).
    RevolverReload {
        /// Upper animation clip ID (`0x5275` or `0x5276`).
        anim_id: u16,
    },
    /// `upper_st == 0x1c` with Cleaver/Knife (`weapon == 10`, `combo_step` `3` or `4`).
    CleaverAttack {
        /// Attack combo stage (`DAT_01fb8112`: `3` or `4`).
        combo_step: u8,
        /// `DAT_01fb8119 != 0` when the swing hit a target.
        hit_target: bool,
        /// Low bit of `FUN_00448670()` (`rand_byte`) selecting `0x4286` vs `0x4287`.
        rand_byte: u8,
        /// `FUN_00448690()` random float in `[0.0, 1.0]` scaled by `0.7`.
        rand_unit: f32,
        /// `true` when `(short)puVar3[2] > 0` (clip has valid hit window).
        has_swing_frames: bool,
    },
    /// `upper_st == 0x1d` when `DAT_01fb7d04 == 0` (`combo_step` `6` or `7`).
    KickOrStomp {
        /// Action sub-type (`DAT_01fb8112`: `6` = frame `8`, `7` = frame `4`).
        combo_step: u8,
    },
}

/// Query passed to [`maria_upper_sfx_events`].
#[derive(Debug, Clone, Copy)]
pub struct MariaUpperSfxQuery {
    /// Active upper-body SFX state.
    pub state: MariaUpperSfxState,
    /// Raw `.cld` material ID (`0..=12`) beneath Maria's active foot/body contact.
    pub raw_cld_material: u32,
}

/// Scheduled upper-body SFX cue emitted by playable Maria's `FUN_005498b0` (`0x005498b0`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MariaUpperSfxEvent {
    /// `se_id` passed to `FUN_00516e90`.
    pub se_id: u16,
    /// 30 Hz upper-body animation frame at which this cue triggers.
    pub frame: u8,
    /// Linear playback volume (`0.0..=1.0`).
    pub volume: f32,
    /// `true` when `volume > 0.6` (`0x549c42`, sets `DAT_01fb811c = 1`).
    pub sets_loud_flag: bool,
}

/// Evaluates playable Maria's (`0x10e`) upper-body SFX slots (`sh2pc.exe` `FUN_005498b0`
/// `0x005498b0`, `sh2pc_00540000.c:5810-6200`).
pub fn maria_upper_sfx_events(query: MariaUpperSfxQuery) -> [Option<MariaUpperSfxEvent>; 2] {
    let event = |se_id: u16, frame: u8, volume: f32| {
        Some(MariaUpperSfxEvent {
            se_id,
            frame,
            volume,
            sets_loud_flag: volume > MARIA_FOOTSTEP_DUST_VOLUME_THRESHOLD,
        })
    };

    match query.state {
        MariaUpperSfxState::Tired => [event(0x4a5f, 1, 0.3), None],
        MariaUpperSfxState::WallF => {
            let se_id = match query.raw_cld_material {
                7 => 0x2b1b,
                9 | 11 => 0x2b1c,
                _ => 0x2b1a,
            };
            [event(se_id, 4, 0.6), None]
        }
        MariaUpperSfxState::FallOrDown => {
            // Jump table `0x549cc0` (`0x5499d1..0x549a1c`)
            let se_id = match query.raw_cld_material {
                1 => 0x4284,
                2 => 0x4282,
                5 => 0x427f,
                6 => 0x4281,
                8 => 0x4283,
                10 => 0x4280,
                _ => 0x427e,
            };
            [event(se_id, 1, 0.5), None]
        }
        MariaUpperSfxState::Guard => [event(0x4285, 2, 0.8), None],
        MariaUpperSfxState::Die => [event(0x4289, 1, 0.7), event(0x2b3e, 1, 0.7)],
        MariaUpperSfxState::Damage { is_dead } => {
            if is_dead {
                [event(0x4a61, 1, 0.7), None]
            } else {
                [event(0x4a60, 1, 0.7), event(0x2b3d, 1, 0.7)]
            }
        }
        MariaUpperSfxState::RevolverReload { anim_id } => match anim_id {
            0x5275 => [event(0x2b15, 21, 0.8), None],
            0x5276 => [event(0x2b15, 26, 0.8), None],
            _ => [None, None],
        },
        MariaUpperSfxState::CleaverAttack {
            combo_step,
            hit_target,
            rand_byte,
            rand_unit,
            has_swing_frames,
        } => {
            if !has_swing_frames {
                return [None, None];
            }
            let base_secondary = 0x4286 | u16::from((rand_byte ^ 0xff) & 1);
            let sec_vol = rand_unit * 0.7;
            match combo_step {
                3 => {
                    let frame = if hit_target { 7 } else { 11 };
                    [
                        event(0x428a, frame, 0.9),
                        event(base_secondary + 1, frame, sec_vol),
                    ]
                }
                4 => {
                    let frame = if hit_target { 7 } else { 10 };
                    [
                        event(0x428a, frame, 0.9),
                        event(base_secondary, frame, sec_vol),
                    ]
                }
                _ => [None, None],
            }
        }
        MariaUpperSfxState::KickOrStomp { combo_step } => match combo_step {
            6 => [event(0x4288, 8, 0.9), None],
            7 => [event(0x4288, 4, 0.9), None],
            _ => [None, None],
        },
    }
}

impl PlayerLocomotionController {
    /// Advances the 24-frame gait footstep cadence (James `PlayerCheckSoundLower` `0x002843f0` /
    /// `FUN_0054ad50`, or playable Maria `0x10e` `FUN_0054b590` -> `FUN_00549500`).
    ///
    /// - Playable Maria (`is_playable_maria == true`):
    ///   - `WallF`: triggers at frames `[1, 3, 12, 16]` with volumes `[0.9, 0.8, 0.6, 0.4]`.
    ///   - Moving states: always `[5, 17]` (ignores Great Knife `[3, 14]`).
    ///   - `TurnLeft` / `TurnRight`: `[6, 13]`, volume `0.5`.
    /// - James (`is_playable_maria == false`):
    ///   - `TurnLeft` / `TurnRight`: `[6, 13]`, volume `0.5`.
    ///   - Great Knife moving: `[3, 14]`.
    ///   - Standard moving: `[5, 17]`, volume `0.8` when running else `0.5`.
    /// - `enable_double_footstep_fix`: gates the `0.20 s` `SH2:EE DoubleFootstepFix.cpp` cooldown
    ///   (off in strict 1:1 Vanilla PS2 mode).
    pub(crate) fn step_footsteps(
        &mut self,
        dt: f32,
        is_great_knife: bool,
        is_playable_maria: bool,
        enable_double_footstep_fix: bool,
    ) -> (bool, f32) {
        self.footstep_cooldown = (self.footstep_cooldown - dt).max(0.0);

        if matches!(
            dispatch_player_footstep_sfx(is_playable_maria),
            PlayerFootstepDispatch::Maria
        ) && self.state == LocomotionState::WallF
        {
            self.footstep_phase = 0.0;
            let mut hit_vol = None;
            for (frame, vol) in MARIA_WALL_F_FOOTSTEP_FRAMES
                .into_iter()
                .zip(MARIA_WALL_F_FOOTSTEP_VOLUMES)
            {
                if self.wall_f_prev_frame < frame && self.wall_f_frame >= frame {
                    hit_vol = Some(vol);
                }
            }
            if let Some(vol) = hit_vol {
                let cooldown_ok = !enable_double_footstep_fix || self.footstep_cooldown <= 0.0;
                if cooldown_ok {
                    if enable_double_footstep_fix {
                        self.footstep_cooldown = MIN_FOOTSTEP_INTERVAL_SECS;
                    }
                    return (true, vol);
                }
            }
            return (false, MARIA_WALL_F_FOOTSTEP_VOLUMES[3]);
        }

        let mut footstep_triggered = false;
        let footstep_volume = if self.state.is_running() { 0.8 } else { 0.5 };
        let is_turning_in_place = matches!(
            self.state,
            LocomotionState::TurnLeft | LocomotionState::TurnRight
        );

        if (self.state.is_moving() && self.speed_mps > 0.1) || is_turning_in_place {
            let effective_anim_fps = match self.state {
                LocomotionState::Walk => {
                    let ty = (self.speed_mps / 1.5).clamp(0.0, 1.0);
                    (512.0 + 896.0 * ty) / 2048.0 * 30.0
                }
                LocomotionState::Back => {
                    let ty = (self.speed_mps / 1.2).clamp(0.0, 1.0);
                    (512.0 + 1024.0 * ty) / 2048.0 * 30.0
                }
                LocomotionState::StrafeLeftWalk | LocomotionState::StrafeRightWalk => 22.5,
                LocomotionState::Run1 => 22.5,
                LocomotionState::Run2 => 26.25,
                LocomotionState::Run3
                | LocomotionState::StrafeLeftRun
                | LocomotionState::StrafeRightRun => 30.0,
                _ => 20.625,
            };
            let stride_freq = effective_anim_fps / 24.0;
            let prev_phase = self.footstep_phase;
            self.footstep_phase += dt * stride_freq;

            let [frame1, frame2] = if is_turning_in_place {
                HEEL_STRIKE_FRAMES_TURN
            } else if !is_playable_maria && is_great_knife {
                HEEL_STRIKE_FRAMES_GREAT_KNIFE
            } else {
                HEEL_STRIKE_FRAMES_STANDARD
            };
            let heel_strike_1 = frame1 / 24.0;
            let heel_strike_2 = frame2 / 24.0;

            let crossed_heel_strike = (prev_phase < heel_strike_1
                && self.footstep_phase >= heel_strike_1)
                || (prev_phase < heel_strike_2 && self.footstep_phase >= heel_strike_2)
                || (self.footstep_phase >= 1.0 + heel_strike_1);

            if self.footstep_phase >= 1.0 {
                self.footstep_phase %= 1.0;
            }

            let cooldown_ok = !enable_double_footstep_fix || self.footstep_cooldown <= 0.0;
            if crossed_heel_strike && cooldown_ok {
                footstep_triggered = true;
                if enable_double_footstep_fix {
                    self.footstep_cooldown = MIN_FOOTSTEP_INTERVAL_SECS;
                }
            }
        } else {
            self.footstep_phase = 0.0;
        }

        (footstep_triggered, footstep_volume)
    }
}
