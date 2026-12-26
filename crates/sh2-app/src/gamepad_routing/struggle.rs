//! Controller grab-escape struggle trigger detection (`PlayerCheckHuggingButton`
//! `SLUS_202.28` `0x0021c360` / `sh2pc.exe` `FUN_00556970` `0x00556970`, and
//! `PlayerCheckKeyLStickTrg` `SLUS_202.28` `0x0021c260` / `sh2pc.exe` `0x0052e260`).
//!
//! Counts rising-edge triggers across Action (`actions[5]`), Run/Guard (`actions[6]`),
//! D-pad cardinal directions (`PROG_KEY_{UP,DOWN,LEFT,RIGHT}`), Step/Strafe Left & Right
//! (`actions[4]` / `actions[3]`), and left-stick cardinal sign crossings past the PS2
//! `0x26 / 127.0` (`Chacter/m3_play.c:576-588`) threshold.

use sh2_core::events::{PROG_KEY_DOWN, PROG_KEY_LEFT, PROG_KEY_RIGHT, PROG_KEY_UP};
use sh2_core::GamepadSnapshot;

/// Exact PS2 left-stick deadzone threshold (`0x26 / 127.0 ≈ 0.2992`, `SLUS_202.28`
/// `Chacter/m3_play.c:576-588` `PlayerMove` L-stick byte quantization -> `PlayerCheckKeyLStickTrg`
/// `0x0021c260` / `sh2pc.exe` `0x0052e260`).
pub(crate) const PS2_LSTICK_TRG_DEADZONE: f32 = 38.0 / 127.0;

/// Quantizes a normalized stick axis in `[-1.0, 1.0]` to `{-1, 0, +1}` using the PS2 `0x26`
/// (`38 / 127`) deadzone (`Chacter/m3_play.c:576-588`).
#[inline]
#[must_use]
const fn quantize_stick_sign(axis: f32) -> i8 {
    if axis >= PS2_LSTICK_TRG_DEADZONE {
        1
    } else if axis <= -PS2_LSTICK_TRG_DEADZONE {
        -1
    } else {
        0
    }
}

/// Stateful edge detector for controller grapple struggle inputs (`SH2-408`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct GamepadStruggleTracker {
    prev_stick_x_sign: i8,
    prev_stick_y_sign: i8,
    prev_strafe_left: bool,
    prev_strafe_right: bool,
}

impl GamepadStruggleTracker {
    /// Resets edge-tracking memory (called when not held, unfocused, disconnected, or exiting a room).
    #[inline]
    pub(crate) fn reset(&mut self) {
        self.prev_stick_x_sign = 0;
        self.prev_stick_y_sign = 0;
        self.prev_strafe_left = false;
        self.prev_strafe_right = false;
    }

    /// Samples one frame's [`GamepadSnapshot`] and returns the number of struggle triggers fired
    /// on this frame per `PlayerCheckHuggingButton` (`SLUS_202.28` `0x0021c360` / `sh2pc.exe`
    /// `FUN_00556970` `0x00556970`) and `PlayerCheckKeyLStickTrg` (`0x0021c260` / `0x0052e260`).
    ///
    /// - `ps2_action_bindings`: `ControlsConfig::ps2_bindings.actions` (`[3]` = Strafe Right,
    ///   `[4]` = Strafe Left, `[5]` = Action, `[6]` = Run/Guard).
    #[must_use]
    pub(crate) fn sample_struggle_triggers(
        &mut self,
        gp: &GamepadSnapshot,
        ps2_action_bindings: &[u32; 13],
    ) -> u32 {
        let mut triggers = 0u32;

        // 1. Action (`_DAT_0116db34` / `DAT_00932c9c`, `actions[5]`).
        if gp.action_triggered || (gp.raw_ps2_bit_triggered & ps2_action_bindings[5]) != 0 {
            triggers += 1;
        }
        // 2. Run / Guard (`_DAT_0116db3c` / `DAT_00932ca4`, `actions[6]`).
        if gp.guard_pressed || (gp.raw_ps2_bit_triggered & ps2_action_bindings[6]) != 0 {
            triggers += 1;
        }
        // 3. D-pad cardinal rising edges (`0x400` Up, `0x100` Down, `0x800` Left, `0x200` Right).
        for mask in [PROG_KEY_UP, PROG_KEY_DOWN, PROG_KEY_LEFT, PROG_KEY_RIGHT] {
            if (gp.dpad_triggered_mask & mask) != 0 {
                triggers += 1;
            }
        }
        // 4. Step / Strafe Right (`_DAT_0116db2c` / `DAT_00932c94`, `actions[3]`).
        let strafe_right_rising = (gp.strafe_right && !self.prev_strafe_right)
            || (gp.raw_ps2_bit_triggered & ps2_action_bindings[3]) != 0;
        if strafe_right_rising {
            triggers += 1;
        }
        // 5. Step / Strafe Left (`_DAT_0116db30` / `DAT_00932c98`, `actions[4]`).
        let strafe_left_rising = (gp.strafe_left && !self.prev_strafe_left)
            || (gp.raw_ps2_bit_triggered & ps2_action_bindings[4]) != 0;
        if strafe_left_rising {
            triggers += 1;
        }
        self.prev_strafe_right = gp.strafe_right;
        self.prev_strafe_left = gp.strafe_left;

        // 6. Left-stick cardinal sign crossings (`PlayerCheckKeyLStickTrg` `0x0021c260` /
        //    `sh2pc.exe` `0x0052e260`: modes `2`/`4`/`6`/`8` trigger on entering `+1` from `<= 0`
        //    or `-1` from `>= 0` on either axis).
        let cur_x = quantize_stick_sign(gp.raw_left_stick_x);
        let cur_y = quantize_stick_sign(gp.raw_left_stick_y);
        if cur_x > 0 && self.prev_stick_x_sign <= 0 {
            triggers += 1;
        }
        if cur_x < 0 && self.prev_stick_x_sign >= 0 {
            triggers += 1;
        }
        if cur_y > 0 && self.prev_stick_y_sign <= 0 {
            triggers += 1;
        }
        if cur_y < 0 && self.prev_stick_y_sign >= 0 {
            triggers += 1;
        }
        self.prev_stick_x_sign = cur_x;
        self.prev_stick_y_sign = cur_y;

        triggers
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sh2_core::config::Ps2ControllerBindings;

    #[test]
    fn test_sh2_408_gamepad_struggle_buttons_dpad_strafe_and_stick_crossings() {
        let bindings = Ps2ControllerBindings::default().actions;
        let mut tracker = GamepadStruggleTracker::default();

        // Neutral frame -> 0 triggers.
        assert_eq!(
            tracker.sample_struggle_triggers(&GamepadSnapshot::default(), &bindings),
            0
        );

        // Action + Run/Guard + D-pad Up + Strafe Left + Strafe Right on rising edge -> 5 triggers.
        let mut mash = GamepadSnapshot {
            action_triggered: true,
            guard_pressed: true,
            dpad_triggered_mask: PROG_KEY_UP,
            strafe_left: true,
            strafe_right: true,
            ..GamepadSnapshot::default()
        };
        assert_eq!(tracker.sample_struggle_triggers(&mash, &bindings), 5);

        // Holding strafe without a new rising edge -> 0 triggers.
        mash.action_triggered = false;
        mash.guard_pressed = false;
        mash.dpad_triggered_mask = 0;
        assert_eq!(tracker.sample_struggle_triggers(&mash, &bindings), 0);

        // Left stick below PS2 `0x26 / 127` deadzone -> 0 triggers.
        let sub_dz = GamepadSnapshot {
            raw_left_stick_x: 0.25,
            raw_left_stick_y: -0.25,
            ..GamepadSnapshot::default()
        };
        assert_eq!(tracker.sample_struggle_triggers(&sub_dz, &bindings), 0);

        // Rock left stick full circle: +X -> +Y -> -X -> -Y fires 4 distinct crossings.
        let circle = [
            (0.9, 0.0),
            (0.9, 0.9),
            (-0.9, 0.9),
            (-0.9, -0.9),
            (0.9, -0.9),
        ];
        let mut total = 0u32;
        for (x, y) in circle {
            let gp = GamepadSnapshot {
                raw_left_stick_x: x,
                raw_left_stick_y: y,
                ..GamepadSnapshot::default()
            };
            total += tracker.sample_struggle_triggers(&gp, &bindings);
        }
        assert_eq!(total, 5);

        // Holding stick steady in the same quadrant fires 0 additional triggers.
        let hold = GamepadSnapshot {
            raw_left_stick_x: 0.9,
            raw_left_stick_y: -0.9,
            ..GamepadSnapshot::default()
        };
        assert_eq!(tracker.sample_struggle_triggers(&hold, &bindings), 0);
    }
}
