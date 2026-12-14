//! 1:1 PS2 `shPadSet` (`SLUS_202.28` `0x001c5450`, `SH2_common/pad.c:82-101`) directional menu
//! repeat tracker for D-pad and left analog stick navigation (`SH2-279`).

use sh2_core::events::{PROG_KEY_DOWN, PROG_KEY_LEFT, PROG_KEY_RIGHT, PROG_KEY_UP};
use sh2_core::GamepadSnapshot;
use sh2_ui::menu::MenuNavAction;

/// Exact PS2 `shPadSet` (`0x001c5450`, `SH2_common/pad.c:95`) initial hold delay before repeat (`0.8 s`).
pub const SH_PAD_REPEAT_INITIAL_DELAY_SECS: f32 = 0.8;

/// Exact PS2 `shPadSet` (`0x001c5450`, `SH2_common/pad.c:97`) steady-state repeat interval (`0.1 s`).
pub const SH_PAD_REPEAT_INTERVAL_SECS: f32 = 0.1;

/// Left analog stick engagement threshold for discrete menu Up/Down/Left/Right navigation
/// (`SLUS_202.28` `itemmainmain` `0x001cddd0`, `Item/otn_itemmain.c:146-177`: `0x40 / 0x80 = 0.5`).
pub const MENU_STICK_THRESHOLD: f32 = 0.5;

/// Left analog stick release threshold (hysteresis band) so 1-frame analog jitter around `0.5`
/// at high refresh rates (144–240 Hz) cannot reset the repeat timer and double-fire a direction
/// (`SLUS_202.28` `titleCheckPad` `0x001c2270` inner deadzone `0x20 / 0x80 = 0.25`).
pub const MENU_STICK_RELEASE_THRESHOLD: f32 = 0.25;

/// Tracks per-direction hold state and timers `[Up, Down, Left, Right]` matching `padf` in
/// `shPadSet` (`0x001c5450`). Preserves independent 4-axis evaluation (`SH2-279`); in Inventory,
/// mechanical opposite-axis stick snapback is additionally swallowed by the 1:1 `DAT_0116e3e7`
/// scroll-in-flight lock (`SH2-318`).
#[derive(Debug, Clone, Default)]
pub struct PadMenuRepeat {
    /// Whether each direction `[Up, Down, Left, Right]` was active on the previous `step()`.
    /// Tracked explicitly so a `dt_sec == 0.0` frame still engages hysteresis and never double-fires.
    held_prev: [bool; 4],
    /// Hold timers in seconds for `[Up, Down, Left, Right]`.
    timers: [f32; 4],
}

impl PadMenuRepeat {
    /// Resets all directional hold timers (call on menu/phase transitions so held sticks
    /// or D-pad directions never double-fire into the next screen).
    pub fn reset(&mut self) {
        self.held_prev = [false; 4];
        self.timers = [0.0; 4];
    }

    /// Evaluates active D-pad + Left Stick directions for the current frame (`dt_sec`) and
    /// returns the list of discrete [`MenuNavAction`] pulses fired this frame (`0..=2`).
    pub fn step(&mut self, gp: &GamepadSnapshot, dt_sec: f32) -> Vec<MenuNavAction> {
        let stick_axes = [
            gp.raw_left_stick_y,
            -gp.raw_left_stick_y,
            -gp.raw_left_stick_x,
            gp.raw_left_stick_x,
        ];
        let dpad_masks = [PROG_KEY_UP, PROG_KEY_DOWN, PROG_KEY_LEFT, PROG_KEY_RIGHT];
        let held = std::array::from_fn::<bool, 4, _>(|i| {
            let thresh = if self.held_prev[i] {
                MENU_STICK_RELEASE_THRESHOLD
            } else {
                MENU_STICK_THRESHOLD
            };
            (gp.dpad_held_mask & dpad_masks[i]) != 0 || stick_axes[i] >= thresh
        });
        const ACTIONS: [MenuNavAction; 4] = [
            MenuNavAction::Up,
            MenuNavAction::Down,
            MenuNavAction::Left,
            MenuNavAction::Right,
        ];

        let dt = dt_sec.clamp(0.0, 0.25);
        let mut fired = Vec::with_capacity(2);
        for i in 0..4 {
            if !held[i] {
                self.held_prev[i] = false;
                self.timers[i] = 0.0;
                continue;
            }
            if !self.held_prev[i] {
                fired.push(ACTIONS[i]);
                self.held_prev[i] = true;
            }
            self.timers[i] += dt;
            if self.timers[i] > SH_PAD_REPEAT_INITIAL_DELAY_SECS {
                fired.push(ACTIONS[i]);
                self.timers[i] -= SH_PAD_REPEAT_INTERVAL_SECS;
            }
        }
        fired
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_stick_hysteresis_suppresses_threshold_jitter() {
        let mut rep = PadMenuRepeat::default();
        let dt = 1.0 / 144.0;
        let gp_high = GamepadSnapshot {
            raw_left_stick_x: -0.51,
            ..Default::default()
        };
        let gp_jitter = GamepadSnapshot {
            raw_left_stick_x: -0.49,
            ..Default::default()
        };
        let gp_released = GamepadSnapshot {
            raw_left_stick_x: -0.20,
            ..Default::default()
        };

        assert_eq!(rep.step(&gp_high, dt), vec![MenuNavAction::Left]);
        // Dipping to `-0.49` stays above `MENU_STICK_RELEASE_THRESHOLD` (`0.25`), so hold state
        // does NOT reset and returning to `-0.51` does NOT double-fire.
        assert!(rep.step(&gp_jitter, dt).is_empty());
        assert!(rep.step(&gp_high, dt).is_empty());
        // Returning inside `0.25` releases cleanly; next deflection fires again.
        assert!(rep.step(&gp_released, dt).is_empty());
        assert_eq!(rep.step(&gp_high, dt), vec![MenuNavAction::Left]);
    }

    #[test]
    fn test_zero_dt_frame_does_not_double_fire_or_drop_hysteresis() {
        let mut rep = PadMenuRepeat::default();
        let gp_high = GamepadSnapshot {
            raw_left_stick_x: -0.51,
            ..Default::default()
        };
        let gp_jitter = GamepadSnapshot {
            raw_left_stick_x: -0.49,
            ..Default::default()
        };

        assert_eq!(rep.step(&gp_high, 0.0), vec![MenuNavAction::Left]);
        assert!(rep.step(&gp_jitter, 0.0).is_empty());
        assert!(rep.step(&gp_high, 1.0 / 60.0).is_empty());
    }
}
