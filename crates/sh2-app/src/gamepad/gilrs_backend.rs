//! `gilrs` fallback backend and button translation helpers (`SH2-145`, `SH2-279`).
//!
//! Used automatically on desktop hosts where `libSDL3` is not installed.

use gilrs::{Axis, Button, Event, EventType, GamepadId, Gilrs};
use sh2_core::config::Ps2ControllerBindings;
use sh2_core::GamepadSnapshot;

use super::{apply_dpad_bit, apply_ps2_bit_with_bindings, HeldGamepadButtons};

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

/// Drains `gilrs` events (handling connect/disconnect resets) and samples analog axes.
#[cfg(not(target_os = "android"))]
pub(super) fn poll_gilrs_backend(
    gilrs: &mut Gilrs,
    active_gamepad: &mut Option<GamepadId>,
    held: &mut HeldGamepadButtons,
    bindings: &Ps2ControllerBindings,
) -> GamepadSnapshot {
    let mut snapshot = GamepadSnapshot {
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

    while let Some(Event { id, event, .. }) = gilrs.next_event() {
        match event {
            EventType::Disconnected => {
                if *active_gamepad == Some(id) {
                    *active_gamepad = gilrs
                        .gamepads()
                        .find(|(other_id, pad)| *other_id != id && pad.is_connected())
                        .map(|(other_id, _)| other_id);
                    *held = HeldGamepadButtons::default();
                    snapshot = GamepadSnapshot::default();
                }
            }
            EventType::Connected => {
                if active_gamepad.is_none() {
                    *active_gamepad = Some(id);
                }
            }
            EventType::ButtonPressed(button, _) => {
                *active_gamepad = Some(id);
                apply_gilrs_button_with_bindings(held, &mut snapshot, button, true, bindings);
            }
            EventType::ButtonReleased(button, _) => {
                *active_gamepad = Some(id);
                apply_gilrs_button_with_bindings(held, &mut snapshot, button, false, bindings);
            }
            _ => {
                if active_gamepad.is_none() {
                    *active_gamepad = Some(id);
                }
            }
        }
    }

    if let Some(id) = *active_gamepad {
        let gamepad = gilrs.gamepad(id);
        if gamepad.is_connected() {
            snapshot.connected = true;
            snapshot.raw_left_stick_x = gamepad.value(Axis::LeftStickX);
            snapshot.raw_left_stick_y = gamepad.value(Axis::LeftStickY);
            snapshot.raw_right_stick_x = gamepad.value(Axis::RightStickX);
            snapshot.raw_right_stick_y = gamepad.value(Axis::RightStickY);
            snapshot.l2_analog_pressure = gamepad
                .button_data(Button::LeftTrigger2)
                .map(|d| d.value().clamp(0.0, 1.0))
                .unwrap_or_else(|| gamepad.value(Axis::LeftZ).clamp(0.0, 1.0));
            // Analog trigger fallback matching `sdl3_backend.rs` (`SDL_TRIGGER_DIGITAL_THRESHOLD`
            // = `0.25`, `SLUS_202.28` `Item/otn_option.c:139` `0x40 / 255.0`): some controllers
            // report L2 only on `Axis::LeftZ` without emitting `ButtonPressed(LeftTrigger2)`.
            const TRIGGER_DIGITAL_THRESHOLD: f32 = 0.25;
            if (bindings.actions[9] & 0x40000) != 0
                && snapshot.l2_analog_pressure >= TRIGGER_DIGITAL_THRESHOLD
            {
                snapshot.search_view_pressed = true;
            }
            snapshot.r2_analog_pressure = gamepad
                .button_data(Button::RightTrigger2)
                .map(|d| d.value().clamp(0.0, 1.0))
                .unwrap_or_else(|| gamepad.value(Axis::RightZ).clamp(0.0, 1.0));
        } else {
            *active_gamepad = None;
            *held = HeldGamepadButtons::default();
            snapshot = GamepadSnapshot::default();
        }
    }

    snapshot
}
