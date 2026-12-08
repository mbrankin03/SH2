//! Android NDK `InputEvent` (`KeyEvent` + `MotionEvent`) gamepad backend for **AYN Thor**
//! and standard Android handheld / USB / Bluetooth controllers (`SH2-279`).
//!
//! `gilrs` compiles to a no-op on Android because sandboxed apps cannot read `/dev/input/event*`.
//! Android handhelds (AYN Thor, Odin 2, Retroid, Backbone, BT Xbox/DualSense) deliver gamepad
//! buttons via `AKEYCODE_BUTTON_*` / `AKEYCODE_DPAD_*` and analog sticks/triggers/hat via
//! `AMOTION_EVENT_AXIS_*`. All translation logic is compiled on every target so desktop CI
//! exercises Android controller parity directly.

use sh2_core::config::ButtonGlyphStyle;

use super::sdl3_backend::RawBackendGamepadSample;

/// Standard Android NDK keycodes (`android/keycodes.h`).
pub const AKEYCODE_DPAD_UP: i32 = 19;
pub const AKEYCODE_DPAD_DOWN: i32 = 20;
pub const AKEYCODE_DPAD_LEFT: i32 = 21;
pub const AKEYCODE_DPAD_RIGHT: i32 = 22;
pub const AKEYCODE_BUTTON_A: i32 = 96;
pub const AKEYCODE_BUTTON_B: i32 = 97;
pub const AKEYCODE_BUTTON_X: i32 = 99;
pub const AKEYCODE_BUTTON_Y: i32 = 100;
pub const AKEYCODE_BUTTON_L1: i32 = 102;
pub const AKEYCODE_BUTTON_R1: i32 = 103;
pub const AKEYCODE_BUTTON_L2: i32 = 104;
pub const AKEYCODE_BUTTON_R2: i32 = 105;
pub const AKEYCODE_BUTTON_THUMBL: i32 = 106;
pub const AKEYCODE_BUTTON_THUMBR: i32 = 107;
pub const AKEYCODE_BUTTON_START: i32 = 108;
pub const AKEYCODE_BUTTON_SELECT: i32 = 109;

/// Digital trigger press threshold for Android analog `AXIS_LTRIGGER`/`AXIS_RTRIGGER`.
const ANDROID_TRIGGER_DIGITAL_THRESHOLD: f32 = 0.25;
/// Hat axis threshold for Android D-pad `AXIS_HAT_X` / `AXIS_HAT_Y`.
const ANDROID_HAT_THRESHOLD: f32 = 0.5;

/// Translates an Android `AKEYCODE_BUTTON_*` to its normalized PS2 DualShock 2 bitmask
/// (`shSysKeyNormalize` `0x001be820`).
#[inline]
#[must_use]
pub const fn android_keycode_to_ps2_bit(keycode: i32) -> u32 {
    match keycode {
        AKEYCODE_BUTTON_THUMBL => 0x0001, // L3
        AKEYCODE_BUTTON_THUMBR => 0x0002, // R3
        AKEYCODE_BUTTON_START => 0x0004,  // START
        AKEYCODE_BUTTON_SELECT => 0x0008, // SELECT
        AKEYCODE_BUTTON_Y => 0x1000,      // Triangle / North
        AKEYCODE_BUTTON_B => 0x2000,      // Circle / East
        AKEYCODE_BUTTON_A => 0x4000,      // Cross / South
        AKEYCODE_BUTTON_X => 0x8000,      // Square / West
        AKEYCODE_BUTTON_L1 => 0x10000,    // L1
        AKEYCODE_BUTTON_R1 => 0x20000,    // R1
        AKEYCODE_BUTTON_L2 => 0x40000,    // L2
        AKEYCODE_BUTTON_R2 => 0x80000,    // R2
        _ => 0,
    }
}

/// Translates an Android `AKEYCODE_DPAD_*` to `sh2_core::events::PROG_KEY_*`.
#[inline]
#[must_use]
pub const fn android_keycode_to_dpad_bit(keycode: i32) -> u32 {
    match keycode {
        AKEYCODE_DPAD_UP => sh2_core::events::PROG_KEY_UP,
        AKEYCODE_DPAD_DOWN => sh2_core::events::PROG_KEY_DOWN,
        AKEYCODE_DPAD_LEFT => sh2_core::events::PROG_KEY_LEFT,
        AKEYCODE_DPAD_RIGHT => sh2_core::events::PROG_KEY_RIGHT,
        _ => 0,
    }
}

/// Stateful Android NDK gamepad accumulator driven by `KeyEvent` and `MotionEvent` callbacks.
#[derive(Debug, Clone, Default)]
pub struct AndroidGamepadState {
    connected: bool,
    ps2_buttons_mask: u32,
    key_dpad_mask: u32,
    hat_dpad_mask: u32,
    left_stick_x: f32,
    left_stick_y: f32,
    right_stick_x: f32,
    right_stick_y: f32,
    l2_pressure: f32,
    r2_pressure: f32,
}

impl AndroidGamepadState {
    /// Records an Android `KeyEvent` (`AKEYCODE_BUTTON_*` or `AKEYCODE_DPAD_*`).
    /// Returns `true` if the keycode was recognized as a gamepad input.
    pub fn on_key_event(&mut self, keycode: i32, pressed: bool) -> bool {
        let ps2_bit = android_keycode_to_ps2_bit(keycode);
        if ps2_bit != 0 {
            self.connected = true;
            if pressed {
                self.ps2_buttons_mask |= ps2_bit;
            } else {
                self.ps2_buttons_mask &= !ps2_bit;
            }
            return true;
        }
        let dpad_bit = android_keycode_to_dpad_bit(keycode);
        if dpad_bit != 0 {
            self.connected = true;
            if pressed {
                self.key_dpad_mask |= dpad_bit;
            } else {
                self.key_dpad_mask &= !dpad_bit;
            }
            return true;
        }
        false
    }

    /// Records an Android `MotionEvent` joystick axis frame (`AXIS_X`, `AXIS_Y`, `AXIS_Z`,
    /// `AXIS_RZ`, `AXIS_HAT_X`, `AXIS_HAT_Y`, `AXIS_LTRIGGER`/`BRAKE`, `AXIS_RTRIGGER`/`GAS`).
    ///
    /// Android stick/hat Y axes are `+down`; this method negates Y to match `sh2-core` (`+up`).
    #[allow(clippy::too_many_arguments)]
    pub fn on_motion_axes(
        &mut self,
        axis_x: f32,
        axis_y: f32,
        axis_z: f32,
        axis_rz: f32,
        hat_x: f32,
        hat_y: f32,
        l_trigger: f32,
        r_trigger: f32,
    ) {
        self.connected = true;
        self.left_stick_x = axis_x.clamp(-1.0, 1.0);
        self.left_stick_y = (-axis_y).clamp(-1.0, 1.0);
        self.right_stick_x = axis_z.clamp(-1.0, 1.0);
        self.right_stick_y = (-axis_rz).clamp(-1.0, 1.0);
        self.l2_pressure = l_trigger.clamp(0.0, 1.0);
        self.r2_pressure = r_trigger.clamp(0.0, 1.0);

        let mut hat = 0u32;
        if hat_y <= -ANDROID_HAT_THRESHOLD {
            hat |= sh2_core::events::PROG_KEY_UP;
        } else if hat_y >= ANDROID_HAT_THRESHOLD {
            hat |= sh2_core::events::PROG_KEY_DOWN;
        }
        if hat_x <= -ANDROID_HAT_THRESHOLD {
            hat |= sh2_core::events::PROG_KEY_LEFT;
        } else if hat_x >= ANDROID_HAT_THRESHOLD {
            hat |= sh2_core::events::PROG_KEY_RIGHT;
        }
        self.hat_dpad_mask = hat;
    }

    /// Clears all held buttons/axes (e.g. on focus loss or room exit).
    pub fn clear_held(&mut self) {
        self.ps2_buttons_mask = 0;
        self.key_dpad_mask = 0;
        self.hat_dpad_mask = 0;
        self.left_stick_x = 0.0;
        self.left_stick_y = 0.0;
        self.right_stick_x = 0.0;
        self.right_stick_y = 0.0;
        self.l2_pressure = 0.0;
        self.r2_pressure = 0.0;
    }

    /// Produces a normalized [`RawBackendGamepadSample`] for the unified gamepad poller.
    #[must_use]
    pub fn sample(&self) -> RawBackendGamepadSample {
        if !self.connected {
            return RawBackendGamepadSample::default();
        }
        let mut mask = self.ps2_buttons_mask;
        if self.l2_pressure >= ANDROID_TRIGGER_DIGITAL_THRESHOLD {
            mask |= 0x40000;
        }
        if self.r2_pressure >= ANDROID_TRIGGER_DIGITAL_THRESHOLD {
            mask |= 0x80000;
        }
        RawBackendGamepadSample {
            connected: true,
            ps2_buttons_mask: mask,
            dpad_mask: self.key_dpad_mask | self.hat_dpad_mask,
            left_stick_x: self.left_stick_x,
            left_stick_y: self.left_stick_y,
            right_stick_x: self.right_stick_x,
            right_stick_y: self.right_stick_y,
            l2_pressure: self.l2_pressure,
            r2_pressure: self.r2_pressure,
            detected_glyph_style: Some(ButtonGlyphStyle::HandheldThor),
        }
    }
}
