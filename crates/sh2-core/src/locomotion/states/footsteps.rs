//! Locomotion footstep cadence and playable Maria (`0x10e`) lower-body SFX dispatch.
//!
//! # Ground Truth
//! - **James lower footsteps:** `SLUS_202.28` `Chacter/m3_play_efect.c` `PlayerCheckSoundLower`
//!   (`0x002843f0`) / `sh2pc.exe` `FUN_0054ad50` (`0x0054ad50`, `sh2pc_00540000.c:6790-7260`).
//! - **Playable Maria dispatcher:** `sh2pc.exe` `FUN_0054b590` (`0x0054b590`,
//!   `sh2pc_00540000.c:7264-7274`): branches on `*(short *)(player + 0x10) == 0x10e` to
//!   `FUN_00549500` + `FUN_005498b0` instead of James's `FUN_0054ad50` + `FUN_0054a1d0`.
//! - **Playable Maria lower footsteps:** `sh2pc.exe` `FUN_00549500` (`0x00549500`,
//!   `sh2pc_00540000.c:5586-5807`, jump tables `0x549810`, `0x549828`, `0x54985c`, `0x549890`).
//!   - **Retail quirk (`0x549531`):** `esi = 0xc` (default Concrete `.cld 12 -> 0x4a57`) is
//!     initialized *outside* the `0..2` foot loop; if foot `0` hits floor material `M` and foot `1`
//!     misses (`DAT_01fb7e78 != 1`), foot `1` reuses `M` instead of resetting to `0xc`.
//!   - **Dust/loud bit (`0x5497d2`, `.rdata` `0x69f38c`):** sets `DAT_01fb811c = 1` when
//!     `volume >= 0.6`.
//! - **Deferred Playable Maria upper-body SFX reference (`sh2pc.exe` `FUN_005498b0` `0x005498b0`,
//!   `sh2pc_00540000.c:5810-6200`, jump tables `0x549c80`, `0x549cc0`, `0x549cf4`, `0x549d14`):**
//!   Upper-body combat/action dispatch is deferred until live runtime consumers exist (zero dead
//!   code). Verified retail IDs/frames/volumes for follow-up wiring:
//!   - `Tired` (`0x03`): `0x4a5f`, frame `1`, vol `0.3`.
//!   - `WallF` (`0x11`): `0x2b1b` (`.cld 7`), `0x2b1c` (`.cld 9|11`), else `0x2b1a`, frame `4`, vol `0.6`.
//!   - `FallOrDown` (`0x12`/`0x13`): `.cld 1=>0x4284, 2=>0x4282, 5=>0x427f, 6=>0x4281, 8=>0x4283,
//!     10=>0x4280, else=>0x427e`, frame `1`, vol `0.5`.
//!     **Retail quirk (`0x5499a1..0x5499d1`):** when the floor-hit flag (`DAT_01fb7e78` /
//!     `DAT_01fb7e50`) is `!= 1`, `uVar5` falls back to the animation frame `uVar4` returned by
//!     `FUN_00539360(player, 1)` rather than a default material ID.
//!   - `Guard` (`0x15`): `0x4285`, frame `2`, vol `0.8`.
//!   - `Die` (`0x18`): `0x4289` + `0x2b3e`, frame `1`, vol `0.7`.
//!   - `Damage` (`0x19`): alive `0x4a60` + `0x2b3d`, dead (`DAT_01fb8117 != 0`) `0x4a61`, frame `1`, vol `0.7`.
//!   - `Attack` (`0x1c`): Revolver (`9`) `0x5275` f21 / `0x5276` f26 `0x2b15` vol `0.8`;
//!     Cleaver (`10`) `0x428a` vol `0.9` + `(0x4286 | ((rand ^ 0xff) & 1))` (+1 combo 3) vol `rand*0.7`
//!     at combo `3` (f7 hit / f11 miss) or `4` (f7 hit / f10 miss).
//!   - `Kick`/`Stomp` (`0x1d`, `DAT_01fb7d04 == 0`): `0x4288`, combo `6` f8 / `7` f4, vol `0.9`.
//!   - Loud flag (`0x549c42`, `.rdata` `0x69f38c`): sets `DAT_01fb811c = 1` when `volume > 0.6`.

use crate::locomotion::tables::{
    HEEL_STRIKE_FRAMES_GREAT_KNIFE, HEEL_STRIKE_FRAMES_STANDARD, HEEL_STRIKE_FRAMES_TURN,
    MIN_FOOTSTEP_INTERVAL_SECS,
};
use crate::locomotion::{LocomotionState, PlayerLocomotionController};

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

/// Returns playable Maria's (`0x10e`) canonical 4-slot lower-body footstep schedule (`FUN_00549500`
/// `0x00549500`, `sh2pc_00540000.c:5633-5760`, `0x5495b1..0x5495e4` floats `0x3f666666`,
/// `0x3f4ccccd`, `0x3f19999a`, `0x3ecccccd` = `[0.9, 0.8, 0.6, 0.4]`).
///
/// Never applies James's Great Knife `[3, 14]` frames.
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
                    frame: 1,
                    foot: feet[0],
                    volume: 0.9,
                }),
                Some(MariaLowerFootstepSlot {
                    frame: 3,
                    foot: feet[1],
                    volume: 0.8,
                }),
                Some(MariaLowerFootstepSlot {
                    frame: 12,
                    foot: feet[2],
                    volume: 0.6,
                }),
                Some(MariaLowerFootstepSlot {
                    frame: 16,
                    foot: feet[3],
                    volume: 0.4,
                }),
            ]
        }
        _ => [None, None, None, None],
    }
}

impl PlayerLocomotionController {
    /// Advances the 24-frame gait footstep cadence (James `PlayerCheckSoundLower` `0x002843f0` /
    /// `FUN_0054ad50`, or playable Maria `0x10e` `FUN_0054b590` -> `FUN_00549500`).
    ///
    /// - Playable Maria (`is_playable_maria == true`): consumes [`maria_lower_footstep_schedule`]
    ///   directly (single source of truth):
    ///   - `WallF`: triggers at frames `[1, 3, 12, 16]` with volumes `[0.9, 0.8, 0.6, 0.4]`;
    ///     returns `(false, 0.0)` on non-trigger ticks. Note: when the optional SH2:EE
    ///     `enable_double_footstep_fix` (`0.20 s` cooldown) is enabled, frame `3` (`0.0667 s`
    ///     after frame `1`) and frame `16` (`0.1333 s` after frame `12`) are debounced; strict
    ///     Vanilla PS2 (`false`) fires all 4.
    ///   - Moving states: always `[5, 17]` (ignores Great Knife `[3, 14]`).
    ///   - `TurnLeft` / `TurnRight`: `[6, 13]`, volume `0.5`.
    /// - James (`is_playable_maria == false`):
    ///   - `TurnLeft` / `TurnRight`: `[6, 13]`, volume `0.5`.
    ///   - Great Knife moving: `[3, 14]`.
    ///   - Standard moving: `[5, 17]`, volume `0.8` when running else `0.5`.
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
            for slot in maria_lower_footstep_schedule(self.state, self.prev_state)
                .into_iter()
                .flatten()
            {
                let frame = f32::from(slot.frame);
                if self.wall_f_prev_frame < frame && self.wall_f_frame >= frame {
                    hit_vol = Some(slot.volume);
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
            return (false, 0.0);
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

            let [frame1, frame2] = if matches!(
                dispatch_player_footstep_sfx(is_playable_maria),
                PlayerFootstepDispatch::Maria
            ) {
                let slots = maria_lower_footstep_schedule(self.state, self.prev_state);
                match (slots[0], slots[1]) {
                    (Some(s0), Some(s1)) => [f32::from(s0.frame), f32::from(s1.frame)],
                    _ => HEEL_STRIKE_FRAMES_STANDARD,
                }
            } else if is_turning_in_place {
                HEEL_STRIKE_FRAMES_TURN
            } else if is_great_knife {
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
