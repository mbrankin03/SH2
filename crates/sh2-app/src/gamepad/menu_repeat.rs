//! 1:1 PS2 `shPadSet` (`SLUS_202.28` `0x001c5450`, `SH2_common/pad.c:82-101`) directional menu
//! repeat tracker for D-pad and left analog stick navigation (`SH2-279`).

use sh2_core::events::{PROG_KEY_DOWN, PROG_KEY_LEFT, PROG_KEY_RIGHT, PROG_KEY_UP};
use sh2_core::GamepadSnapshot;
use sh2_ui::menu::MenuNavAction;

/// Exact PS2 `shPadSet` (`0x001c5450`, `SH2_common/pad.c:95`) initial hold delay before repeat (`0.8 s`).
pub const SH_PAD_REPEAT_INITIAL_DELAY_SECS: f32 = 0.8;

/// Exact PS2 `shPadSet` (`0x001c5450`, `SH2_common/pad.c:97`) steady-state repeat interval (`0.1 s`).
pub const SH_PAD_REPEAT_INTERVAL_SECS: f32 = 0.1;

/// Left analog stick deflection threshold for discrete menu Up/Down/Left/Right navigation
/// (`titleCheckPad` `0x001c2270` uses `(0x80 ± 0x20) / 0x80 = 0.25..0.5`; `0.5` prevents accidental
/// diagonal drift on worn sticks while remaining snappy).
pub const MENU_STICK_THRESHOLD: f32 = 0.5;

/// Tracks per-direction hold timers `[Up, Down, Left, Right]` matching `padf` in `shPadSet` (`0x001c5450`).
#[derive(Debug, Clone, Default)]
pub struct PadMenuRepeat {
    /// Hold timers in seconds for `[Up, Down, Left, Right]`.
    timers: [f32; 4],
}

impl PadMenuRepeat {
    /// Resets all directional hold timers (call on menu/phase transitions so held sticks
    /// or D-pad directions never double-fire into the next screen).
    pub fn reset(&mut self) {
        self.timers = [0.0; 4];
    }

    /// Evaluates active D-pad + Left Stick directions for the current frame (`dt_sec`) and
    /// returns the list of discrete [`MenuNavAction`] pulses fired this frame (`0..=2`).
    pub fn step(&mut self, gp: &GamepadSnapshot, dt_sec: f32) -> Vec<MenuNavAction> {
        let held = [
            (gp.dpad_held_mask & PROG_KEY_UP) != 0 || gp.raw_left_stick_y >= MENU_STICK_THRESHOLD,
            (gp.dpad_held_mask & PROG_KEY_DOWN) != 0
                || gp.raw_left_stick_y <= -MENU_STICK_THRESHOLD,
            (gp.dpad_held_mask & PROG_KEY_LEFT) != 0
                || gp.raw_left_stick_x <= -MENU_STICK_THRESHOLD,
            (gp.dpad_held_mask & PROG_KEY_RIGHT) != 0
                || gp.raw_left_stick_x >= MENU_STICK_THRESHOLD,
        ];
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
                self.timers[i] = 0.0;
                continue;
            }
            if self.timers[i] == 0.0 {
                fired.push(ACTIONS[i]);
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
