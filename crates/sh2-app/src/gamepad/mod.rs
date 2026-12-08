//! Cross-platform gamepad polling and PS2 button translation (`SH2-145`, `SH2-279`).
//!
//! Backends (selected automatically per platform):
//! 1. **Desktop (Linux / Windows / macOS):** Dynamic SDL3 Gamepad backend ([`sdl3_backend`])
//!    supporting **XInput**, **DirectInput**, **PlayStation raw HID (DS4/DualSense)**,
//!    **Nintendo Switch**, and **SInput (`SDL_JOYSTICK_HIDAPI_SINPUT`)**, with automatic
//!    graceful fallback to `gilrs` if `libSDL3` is not installed.
//! 2. **Android (AYN Thor & USB/BT controllers):** Native Android NDK `KeyEvent` + `MotionEvent`
//!    backend ([`android_backend`]).
//!
//! All backends produce the exact same backend-agnostic [`sh2_core::GamepadSnapshot`] consumed
//! by `gamepad_routing` and `sh2-core`.

pub mod android_backend;
pub mod menu_repeat;
pub mod sdl3_backend;
#[cfg(test)]
mod tests;

use gilrs::{Axis, Button, Event, EventType, GamepadId, Gilrs};
use sh2_core::config::{ButtonGlyphStyle, Ps2ControllerBindings};
use sh2_core::GamepadSnapshot;

use android_backend::AndroidGamepadState;
use sdl3_backend::{RawBackendGamepadSample, Sdl3GamepadBackend};

/// Active host gamepad backend kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GamepadBackendKind {
    /// Dynamic SDL3 Gamepad backend (XInput, DirectInput, PlayStation HID, Switch, SInput).
    Sdl3,
    /// `gilrs` fallback backend (`evdev` on Linux, XInput on Windows).
    Gilrs,
    /// Android NDK `KeyEvent` + `MotionEvent` backend (AYN Thor & Android USB/BT pads).
    AndroidNdk,
    /// No gamepad driver available.
    None,
}

/// Exact `SLUS_202.28` `shPadInit` (`0x001c5320`, `SH2_common/pad.c:36`) default Pause bit (`SELECT`).
pub const PS2_DEFAULT_PAUSE_BIT: u32 = 0x0008;

/// All 12 normalized PS2 DualShock 2 non-D-pad button bits (`shSysKeyNormalize` `0x001be820`).
const ALL_PS2_BUTTON_BITS: [u32; 12] = [
    0x0001, 0x0002, 0x0004, 0x0008, 0x1000, 0x2000, 0x4000, 0x8000, 0x10000, 0x20000, 0x40000,
    0x80000,
];

/// Maps a hardware `gilrs::Button` to its 1:1 PS2 DualShock 2 normalized pad bitmask
/// (`SLUS_202.28` `Multi_thr/pad/keydata.c` `shSysKeyNormalize` `0x001be820`,
/// `SH2_common/pad.c` `shPadSet` `0x001c5450`, and `Item/otn_option.c` `key_type1/2/3` `0x00213610..0x00213750`).
#[must_use]
pub const fn gilrs_button_to_ps2_bit(button: Button) -> u32 {
    match button {
        Button::LeftThumb => 0x0001,      // L3
        Button::RightThumb => 0x0002,     // R3
        Button::Start => 0x0004,          // Start
        Button::Select => 0x0008,         // Select
        Button::North => 0x1000,          // Triangle
        Button::East => 0x2000,           // Circle
        Button::South => 0x4000,          // Cross
        Button::West => 0x8000,           // Square
        Button::LeftTrigger => 0x10000,   // L1
        Button::RightTrigger => 0x20000,  // R1
        Button::LeftTrigger2 => 0x40000,  // L2
        Button::RightTrigger2 => 0x80000, // R2
        _ => 0,
    }
}

/// Applies a single normalized PS2 DualShock 2 button bit (`0x0001..0x80000`) using the user's
/// configured [`Ps2ControllerBindings`] (`SLUS_202.28` `config_main` `0x00213a50`, `SH2-253`, `SH2-279`).
pub fn apply_ps2_bit_with_bindings(
    held: &mut HeldGamepadButtons,
    snapshot: &mut GamepadSnapshot,
    bit: u32,
    pressed: bool,
    bindings: &Ps2ControllerBindings,
) {
    if bit == 0 {
        return;
    }
    let was_pressed = (held.raw_ps2_mask & bit) != 0;
    let rising_edge = pressed && !was_pressed;
    if pressed {
        held.raw_ps2_mask |= bit;
    } else {
        held.raw_ps2_mask &= !bit;
    }
    if rising_edge {
        snapshot.raw_ps2_bit_triggered |= bit;
        if bit == 0x0004 {
            snapshot.start_triggered = true;
        }
        if bit == 0x10000 {
            snapshot.l1_triggered = true;
        }
        if bit == 0x20000 {
            snapshot.r1_triggered = true;
        }
    }

    let acts = &bindings.actions;
    // [0=Enter, 1=Cancel, 2=Skip, 3=StepRight, 4=StepLeft, 5=Action, 6=RunGuard, 7=Light, 8=Item, 9=SearchView, 10=Aim, 11=Map, 12=Pause]
    if ((acts[5] | acts[0]) & bit) != 0 {
        if pressed && !held.action_pressed {
            snapshot.action_triggered = true;
        }
        held.action_pressed = pressed;
        snapshot.action_pressed = pressed;
    }
    if (acts[1] & bit) != 0 {
        if pressed && !held.cancel_pressed {
            snapshot.cancel_triggered = true;
        }
        held.cancel_pressed = pressed;
        snapshot.cancel_pressed = pressed;
    }
    if (acts[6] & bit) != 0 {
        if pressed && !held.guard_held {
            snapshot.guard_pressed = true;
        }
        held.guard_held = pressed;
        snapshot.guard_held = pressed;
    }
    if (acts[9] & bit) != 0 {
        held.search_view_pressed = pressed;
        snapshot.search_view_pressed = pressed;
    }
    if (acts[10] & bit) != 0 {
        held.ready_weapon_pressed = pressed;
        snapshot.ready_weapon_pressed = pressed;
    }
    if (acts[3] & bit) != 0 {
        held.strafe_right = pressed;
        snapshot.strafe_right = pressed;
    }
    if (acts[4] & bit) != 0 {
        held.strafe_left = pressed;
        snapshot.strafe_left = pressed;
    }
    if rising_edge {
        if (acts[2] & bit) != 0 {
            snapshot.skip_pressed = true;
        }
        if (acts[7] & bit) != 0 {
            snapshot.light_toggle_pressed = true;
        }
        if (acts[11] & bit) != 0 {
            snapshot.map_pressed = true;
        }
        if (acts[8] & bit) != 0 {
            snapshot.inventory_pressed = true;
        }
        // `SLUS_202.28` `shPadInit` (`0x001c5320`) sets `_DAT_0116db50 = 0x0008` (`SELECT`) for
        // Pause (`gamemain.c:462`), while `key_type1/2/3` leaves `acts[12] == 0`. Honor explicit
        // user remaps in `acts[12]` when non-zero, otherwise fall back to `SELECT` (`0x0008`).
        let pause_mask = if acts[12] != 0 {
            acts[12]
        } else {
            PS2_DEFAULT_PAUSE_BIT
        };
        if (pause_mask & bit) != 0 {
            snapshot.pause_pressed = true;
        }
        // Native modern camera shortcuts on R3 (0x0002) / L3 (0x0001) when unbound by PS2 actions.
        let claimed_mask = acts.iter().fold(0u32, |acc, &m| acc | m);
        if bit == 0x0002 && (claimed_mask & 0x0002) == 0 {
            snapshot.camera_mode_cycle_pressed = true;
        }
        if bit == 0x0001 && (claimed_mask & 0x0001) == 0 {
            snapshot.shoulder_swap_pressed = true;
        }
    }
}

/// Applies a pressed or released `gilrs` [`Button`] using the user's configured
/// [`Ps2ControllerBindings`] (`SLUS_202.28` `config_main` `0x00213a50`, `SH2-253`).
pub fn apply_gilrs_button_with_bindings(
    held: &mut HeldGamepadButtons,
    snapshot: &mut GamepadSnapshot,
    button: Button,
    pressed: bool,
    bindings: &Ps2ControllerBindings,
) {
    // D-pad directions always map directly (non-remappable on PS2).
    if matches!(
        button,
        Button::DPadUp | Button::DPadDown | Button::DPadLeft | Button::DPadRight
    ) {
        apply_gilrs_button(held, snapshot, button, pressed);
        return;
    }

    let bit = gilrs_button_to_ps2_bit(button);
    apply_ps2_bit_with_bindings(held, snapshot, bit, pressed, bindings);
}

/// Tracked held-button state across gamepad polls.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct HeldGamepadButtons {
    /// Action / Inspect / Attack button (`South`).
    pub action_pressed: bool,
    /// Cancel / Walk modifier button (`East`).
    pub cancel_pressed: bool,
    /// Ready weapon / Aim button (`RightTrigger2`).
    pub ready_weapon_pressed: bool,
    /// Strafe left button (`LeftTrigger`).
    pub strafe_left: bool,
    /// Strafe right button (`RightTrigger`).
    pub strafe_right: bool,
    /// Run / Guard button (`West`, PS2 Type 2 Square `0x8000` / `_DAT_0116db3c`).
    pub guard_held: bool,
    /// Search View button (`LeftTrigger2`, PS2 Type 1/2 L2 `0x40000` / `DAT_003c8213`).
    pub search_view_pressed: bool,
    /// D-pad directional held bitmask (`PROG_KEY_UP/DOWN/LEFT/RIGHT`, `SH2-254`).
    pub dpad_held_mask: u32,
    /// Raw normalized PS2 DualShock 2 button bitmask currently held (`SH2-279`).
    pub raw_ps2_mask: u32,
}

/// Translates a single `gilrs` [`EventType`] into held-button state and edge-triggered
/// [`GamepadSnapshot`] flags, preserving 1:1 mapping parity with the PS2/PC controller layout.
pub fn apply_gilrs_event(
    held: &mut HeldGamepadButtons,
    snapshot: &mut GamepadSnapshot,
    event: &EventType,
) {
    match event {
        EventType::ButtonPressed(button, _) => {
            apply_gilrs_button(held, snapshot, *button, true);
        }
        EventType::ButtonReleased(button, _) => {
            apply_gilrs_button(held, snapshot, *button, false);
        }
        _ => {}
    }
}

/// Applies a pressed or released `gilrs` [`Button`] to held-button state and [`GamepadSnapshot`].
pub fn apply_gilrs_button(
    held: &mut HeldGamepadButtons,
    snapshot: &mut GamepadSnapshot,
    button: Button,
    pressed: bool,
) {
    match (button, pressed) {
        (Button::South, _) => {
            if pressed && !held.action_pressed {
                snapshot.action_triggered = true;
            }
            held.action_pressed = pressed;
            snapshot.action_pressed = pressed;
        }
        (Button::East, _) => {
            if pressed && !held.cancel_pressed {
                snapshot.cancel_triggered = true;
            }
            held.cancel_pressed = pressed;
            snapshot.cancel_pressed = pressed;
        }
        (Button::West, _) => {
            if pressed && !held.guard_held {
                snapshot.guard_pressed = true;
            }
            held.guard_held = pressed;
            snapshot.guard_held = pressed;
        }
        (Button::RightTrigger2, _) => {
            held.ready_weapon_pressed = pressed;
            snapshot.ready_weapon_pressed = pressed;
        }
        (Button::North, true) => {
            snapshot.light_toggle_pressed = true;
        }
        (Button::Select, true) => {
            snapshot.map_pressed = true;
        }
        (Button::Start, true) => {
            snapshot.inventory_pressed = true;
        }
        (Button::DPadUp, _) => {
            apply_dpad_bit(held, snapshot, sh2_core::events::PROG_KEY_UP, pressed);
        }
        (Button::DPadDown, _) => {
            if pressed {
                snapshot.quick_turn_pressed = true;
            }
            apply_dpad_bit(held, snapshot, sh2_core::events::PROG_KEY_DOWN, pressed);
        }
        (Button::DPadLeft, _) => {
            apply_dpad_bit(held, snapshot, sh2_core::events::PROG_KEY_LEFT, pressed);
        }
        (Button::DPadRight, _) => {
            apply_dpad_bit(held, snapshot, sh2_core::events::PROG_KEY_RIGHT, pressed);
        }
        (Button::LeftTrigger, _) => {
            held.strafe_left = pressed;
            snapshot.strafe_left = pressed;
        }
        (Button::RightTrigger, _) => {
            held.strafe_right = pressed;
            snapshot.strafe_right = pressed;
        }
        (Button::RightThumb, true) => {
            snapshot.camera_mode_cycle_pressed = true;
        }
        (Button::LeftThumb, true) => {
            snapshot.shoulder_swap_pressed = true;
        }
        _ => {}
    }
}

fn apply_dpad_bit(
    held: &mut HeldGamepadButtons,
    snapshot: &mut GamepadSnapshot,
    bit: u32,
    pressed: bool,
) {
    if pressed && (held.dpad_held_mask & bit) == 0 {
        snapshot.dpad_triggered_mask |= bit;
    }
    if pressed {
        held.dpad_held_mask |= bit;
    } else {
        held.dpad_held_mask &= !bit;
    }
    snapshot.dpad_held_mask = held.dpad_held_mask;
}

/// Converts a polled [`RawBackendGamepadSample`] (from SDL3 or Android NDK) into a
/// [`GamepadSnapshot`] using `held` edge-tracking and `bindings`.
pub fn translate_raw_sample(
    held: &mut HeldGamepadButtons,
    sample: &RawBackendGamepadSample,
    bindings: &Ps2ControllerBindings,
) -> GamepadSnapshot {
    if !sample.connected {
        *held = HeldGamepadButtons::default();
        return GamepadSnapshot::default();
    }

    let mut snapshot = GamepadSnapshot {
        connected: true,
        raw_left_stick_x: sample.left_stick_x,
        raw_left_stick_y: sample.left_stick_y,
        raw_right_stick_x: sample.right_stick_x,
        raw_right_stick_y: sample.right_stick_y,
        r2_analog_pressure: sample.r2_pressure.clamp(0.0, 1.0),
        action_pressed: held.action_pressed,
        cancel_pressed: held.cancel_pressed,
        ready_weapon_pressed: held.ready_weapon_pressed,
        strafe_left: held.strafe_left,
        strafe_right: held.strafe_right,
        guard_held: held.guard_held,
        search_view_pressed: held.search_view_pressed,
        dpad_held_mask: held.dpad_held_mask,
        ..Default::default()
    };

    for &bit in &ALL_PS2_BUTTON_BITS {
        let now = (sample.ps2_buttons_mask & bit) != 0;
        let prev = (held.raw_ps2_mask & bit) != 0;
        if now != prev {
            apply_ps2_bit_with_bindings(held, &mut snapshot, bit, now, bindings);
        }
    }

    for &dir in &[
        sh2_core::events::PROG_KEY_UP,
        sh2_core::events::PROG_KEY_DOWN,
        sh2_core::events::PROG_KEY_LEFT,
        sh2_core::events::PROG_KEY_RIGHT,
    ] {
        let now = (sample.dpad_mask & dir) != 0;
        let prev = (held.dpad_held_mask & dir) != 0;
        if now != prev {
            if dir == sh2_core::events::PROG_KEY_DOWN && now {
                snapshot.quick_turn_pressed = true;
            }
            apply_dpad_bit(held, &mut snapshot, dir, now);
        }
    }

    snapshot
}

/// Unified cross-platform gamepad poller (SDL3 on Desktop with `gilrs` fallback; Android NDK on Android).
pub struct GilrsGamepadPoller {
    sdl3: Option<Sdl3GamepadBackend>,
    gilrs: Option<Gilrs>,
    android: AndroidGamepadState,
    active_gamepad: Option<GamepadId>,
    held: HeldGamepadButtons,
    bindings: Ps2ControllerBindings,
    detected_glyph_style: Option<ButtonGlyphStyle>,
}

impl Default for GilrsGamepadPoller {
    fn default() -> Self {
        Self::new()
    }
}

impl GilrsGamepadPoller {
    /// Initializes the best available gamepad backend for the current platform:
    /// - Android: native NDK `InputEvent` accumulator (AYN Thor & USB/BT pads).
    /// - Desktop: dynamic SDL3 Gamepad (`XInput` / `DirectInput` / `PlayStation HID` / `Switch` / `SInput`),
    ///   falling back to `gilrs` if `libSDL3` is not installed.
    pub fn new() -> Self {
        #[cfg(target_os = "android")]
        let (sdl3, gilrs) = (None, None);

        #[cfg(not(target_os = "android"))]
        let (sdl3, gilrs) = match Sdl3GamepadBackend::try_open() {
            Some(sdl) => (Some(sdl), None),
            None => (None, Gilrs::new().ok()),
        };

        let active_gamepad = gilrs.as_ref().and_then(|g| {
            g.gamepads()
                .find(|(_, pad)| pad.is_connected())
                .map(|(id, _)| id)
        });

        Self {
            sdl3,
            gilrs,
            android: AndroidGamepadState::default(),
            active_gamepad,
            held: HeldGamepadButtons::default(),
            bindings: Ps2ControllerBindings::default(),
            detected_glyph_style: None,
        }
    }

    /// Returns which platform gamepad backend is currently active.
    #[must_use]
    pub fn backend_kind(&self) -> GamepadBackendKind {
        #[cfg(target_os = "android")]
        {
            GamepadBackendKind::AndroidNdk
        }
        #[cfg(not(target_os = "android"))]
        {
            if self.sdl3.is_some() {
                GamepadBackendKind::Sdl3
            } else if self.gilrs.is_some() {
                GamepadBackendKind::Gilrs
            } else {
                GamepadBackendKind::None
            }
        }
    }

    /// Mutable access to the Android NDK gamepad accumulator (`KeyEvent` / `MotionEvent`).
    pub fn android_state_mut(&mut self) -> &mut AndroidGamepadState {
        &mut self.android
    }

    /// Returns the automatically detected controller glyph family, if known.
    #[must_use]
    pub fn detected_glyph_style(&self) -> Option<ButtonGlyphStyle> {
        self.detected_glyph_style
    }

    /// Updates the active PS2 controller preset & custom button bindings (`SH2-253`).
    pub fn set_bindings(&mut self, bindings: Ps2ControllerBindings) {
        self.bindings = bindings;
    }

    /// Returns the active [`Ps2ControllerBindings`].
    #[must_use]
    pub fn bindings(&self) -> &Ps2ControllerBindings {
        &self.bindings
    }

    /// Clears all tracked held-button flags (e.g. on room exit or phase transition, `SH2-277`).
    pub fn clear_held_state(&mut self) {
        self.held = HeldGamepadButtons::default();
        self.android.clear_held();
    }

    /// Triggers hardware rumble on the active controller when supported (`SDL3`).
    pub fn rumble(&mut self, low_freq: f32, high_freq: f32, duration_ms: u32) {
        if let Some(ref mut sdl) = self.sdl3 {
            sdl.rumble(low_freq, high_freq, duration_ms);
        }
    }

    /// Polls the active gamepad backend and returns a translated [`GamepadSnapshot`].
    pub fn poll(&mut self) -> GamepadSnapshot {
        #[cfg(target_os = "android")]
        {
            let sample = self.android.sample();
            self.detected_glyph_style = sample.detected_glyph_style;
            return translate_raw_sample(&mut self.held, &sample, &self.bindings);
        }

        #[cfg(not(target_os = "android"))]
        {
            if let Some(ref mut sdl) = self.sdl3 {
                let sample = sdl.poll_raw();
                self.detected_glyph_style = sample.detected_glyph_style;
                return translate_raw_sample(&mut self.held, &sample, &self.bindings);
            }

            let mut snapshot = GamepadSnapshot {
                action_pressed: self.held.action_pressed,
                cancel_pressed: self.held.cancel_pressed,
                ready_weapon_pressed: self.held.ready_weapon_pressed,
                strafe_left: self.held.strafe_left,
                strafe_right: self.held.strafe_right,
                guard_held: self.held.guard_held,
                search_view_pressed: self.held.search_view_pressed,
                dpad_held_mask: self.held.dpad_held_mask,
                ..Default::default()
            };

            if let Some(ref mut gilrs) = self.gilrs {
                while let Some(Event { id, event, .. }) = gilrs.next_event() {
                    match event {
                        EventType::Disconnected => {
                            if self.active_gamepad == Some(id) {
                                self.active_gamepad = gilrs
                                    .gamepads()
                                    .find(|(other_id, pad)| *other_id != id && pad.is_connected())
                                    .map(|(other_id, _)| other_id);
                                self.held = HeldGamepadButtons::default();
                                snapshot = GamepadSnapshot::default();
                            }
                        }
                        EventType::Connected => {
                            if self.active_gamepad.is_none() {
                                self.active_gamepad = Some(id);
                            }
                        }
                        EventType::ButtonPressed(button, _) => {
                            self.active_gamepad = Some(id);
                            apply_gilrs_button_with_bindings(
                                &mut self.held,
                                &mut snapshot,
                                button,
                                true,
                                &self.bindings,
                            );
                        }
                        EventType::ButtonReleased(button, _) => {
                            self.active_gamepad = Some(id);
                            apply_gilrs_button_with_bindings(
                                &mut self.held,
                                &mut snapshot,
                                button,
                                false,
                                &self.bindings,
                            );
                        }
                        _ => {
                            if self.active_gamepad.is_none() {
                                self.active_gamepad = Some(id);
                            }
                        }
                    }
                }

                if let Some(id) = self.active_gamepad {
                    let gamepad = gilrs.gamepad(id);
                    if gamepad.is_connected() {
                        snapshot.connected = true;
                        snapshot.raw_left_stick_x = gamepad.value(Axis::LeftStickX);
                        snapshot.raw_left_stick_y = gamepad.value(Axis::LeftStickY);
                        snapshot.raw_right_stick_x = gamepad.value(Axis::RightStickX);
                        snapshot.raw_right_stick_y = gamepad.value(Axis::RightStickY);
                        snapshot.r2_analog_pressure = gamepad
                            .button_data(Button::RightTrigger2)
                            .map(|d| d.value().clamp(0.0, 1.0))
                            .unwrap_or_else(|| gamepad.value(Axis::RightZ).clamp(0.0, 1.0));
                    } else {
                        self.active_gamepad = None;
                        self.held = HeldGamepadButtons::default();
                        snapshot = GamepadSnapshot::default();
                    }
                }
            }

            snapshot
        }
    }
}
