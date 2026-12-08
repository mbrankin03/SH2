//! Platform gamepad polling and event translation using `gilrs` (`SH2-145`).
//!
//! Translates hardware `gilrs` events and axis readings into backend-agnostic
//! [`sh2_core::GamepadSnapshot`] values consumed by `sh2-core`.

use gilrs::{Axis, Button, Event, EventType, GamepadId, Gilrs};
use sh2_core::config::Ps2ControllerBindings;
use sh2_core::GamepadSnapshot;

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
    if bit == 0 {
        return;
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
    if pressed {
        if (acts[7] & bit) != 0 {
            snapshot.light_toggle_pressed = true;
        }
        if (acts[11] & bit) != 0 {
            snapshot.map_pressed = true;
        }
        if (acts[8] & bit) != 0 {
            snapshot.inventory_pressed = true;
        }
        // Native modern camera shortcuts on R3 (0x0002) / L3 (0x0001) when unbound by PS2 actions.
        let claimed_mask = acts.iter().fold(0u32, |acc, &m| acc | m);
        if button == Button::RightThumb && (claimed_mask & 0x0002) == 0 {
            snapshot.camera_mode_cycle_pressed = true;
        }
        if button == Button::LeftThumb && (claimed_mask & 0x0001) == 0 {
            snapshot.shoulder_swap_pressed = true;
        }
    }
}

/// Tracked held-button state across `gilrs` event polls.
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
            let bit = sh2_core::events::PROG_KEY_UP;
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
        (Button::DPadDown, _) => {
            let bit = sh2_core::events::PROG_KEY_DOWN;
            if pressed {
                snapshot.quick_turn_pressed = true;
                if (held.dpad_held_mask & bit) == 0 {
                    snapshot.dpad_triggered_mask |= bit;
                }
                held.dpad_held_mask |= bit;
            } else {
                held.dpad_held_mask &= !bit;
            }
            snapshot.dpad_held_mask = held.dpad_held_mask;
        }
        (Button::DPadLeft, _) => {
            let bit = sh2_core::events::PROG_KEY_LEFT;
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
        (Button::DPadRight, _) => {
            let bit = sh2_core::events::PROG_KEY_RIGHT;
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

/// Host-side `gilrs` gamepad poller and active-device tracker.
pub struct GilrsGamepadPoller {
    gilrs: Option<Gilrs>,
    active_gamepad: Option<GamepadId>,
    held: HeldGamepadButtons,
    bindings: Ps2ControllerBindings,
}

impl Default for GilrsGamepadPoller {
    fn default() -> Self {
        Self::new()
    }
}

impl GilrsGamepadPoller {
    /// Initializes `gilrs` gamepad polling. Safely falls back if no gamepad driver is present.
    pub fn new() -> Self {
        Self {
            gilrs: Gilrs::new().ok(),
            active_gamepad: None,
            held: HeldGamepadButtons::default(),
            bindings: Ps2ControllerBindings::default(),
        }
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
    }

    /// Drains pending `gilrs` events and samples the active gamepad's raw analog axes.
    pub fn poll(&mut self) -> GamepadSnapshot {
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
                self.active_gamepad = Some(id);
                match event {
                    EventType::ButtonPressed(button, _) => {
                        apply_gilrs_button_with_bindings(
                            &mut self.held,
                            &mut snapshot,
                            button,
                            true,
                            &self.bindings,
                        );
                    }
                    EventType::ButtonReleased(button, _) => {
                        apply_gilrs_button_with_bindings(
                            &mut self.held,
                            &mut snapshot,
                            button,
                            false,
                            &self.bindings,
                        );
                    }
                    _ => {}
                }
            }

            if let Some(id) = self.active_gamepad {
                let gamepad = gilrs.gamepad(id);
                snapshot.connected = true;
                snapshot.raw_left_stick_x = gamepad.value(Axis::LeftStickX);
                snapshot.raw_left_stick_y = gamepad.value(Axis::LeftStickY);
                snapshot.raw_right_stick_x = gamepad.value(Axis::RightStickX);
                snapshot.raw_right_stick_y = gamepad.value(Axis::RightStickY);
                snapshot.r2_analog_pressure = gamepad
                    .button_data(Button::RightTrigger2)
                    .map(|d| d.value().clamp(0.0, 1.0))
                    .unwrap_or_else(|| gamepad.value(Axis::RightZ).clamp(0.0, 1.0));
            }
        }

        snapshot
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_apply_gilrs_button_translates_held_and_edge_buttons() {
        let mut held = HeldGamepadButtons::default();
        let mut snap = GamepadSnapshot::default();

        for button in [
            Button::South,
            Button::East,
            Button::West,
            Button::RightTrigger2,
            Button::LeftTrigger,
            Button::RightTrigger,
            Button::North,
            Button::Select,
            Button::Start,
            Button::DPadDown,
            Button::RightThumb,
            Button::LeftThumb,
        ] {
            apply_gilrs_button(&mut held, &mut snap, button, true);
        }

        assert!(snap.action_pressed);
        assert!(snap.action_triggered);
        assert!(snap.cancel_pressed);
        assert!(snap.cancel_triggered);
        assert!(snap.guard_pressed);
        assert!(snap.guard_held);
        assert!(snap.ready_weapon_pressed);
        assert!(snap.strafe_left);
        assert!(snap.strafe_right);
        assert!(snap.light_toggle_pressed);
        assert!(snap.map_pressed);
        assert!(snap.inventory_pressed);
        assert!(snap.quick_turn_pressed);
        assert!(snap.camera_mode_cycle_pressed);
        assert!(snap.shoulder_swap_pressed);

        // Repeat press while already held must NOT re-fire rising-edge triggers.
        let mut repeat_snap = GamepadSnapshot::default();
        apply_gilrs_button(&mut held, &mut repeat_snap, Button::South, true);
        apply_gilrs_button(&mut held, &mut repeat_snap, Button::East, true);
        assert!(repeat_snap.action_pressed);
        assert!(!repeat_snap.action_triggered);
        assert!(repeat_snap.cancel_pressed);
        assert!(!repeat_snap.cancel_triggered);

        for button in [
            Button::South,
            Button::East,
            Button::West,
            Button::RightTrigger2,
            Button::LeftTrigger,
            Button::RightTrigger,
        ] {
            apply_gilrs_button(&mut held, &mut snap, button, false);
        }

        assert!(!held.action_pressed);
        assert!(!held.cancel_pressed);
        assert!(!held.guard_held);
        assert!(!held.ready_weapon_pressed);
        assert!(!held.strafe_left);
        assert!(!held.strafe_right);
        assert!(!snap.action_pressed);
        assert!(!snap.cancel_pressed);
        assert!(!snap.guard_held);
        assert!(!snap.ready_weapon_pressed);
        assert!(!snap.strafe_left);
        assert!(!snap.strafe_right);
    }

    #[test]
    fn test_sh2_277_clear_held_state_resets_all_buttons() {
        let mut poller = GilrsGamepadPoller::new();
        poller.held = HeldGamepadButtons {
            action_pressed: true,
            cancel_pressed: true,
            ready_weapon_pressed: true,
            strafe_left: true,
            strafe_right: true,
            guard_held: true,
            search_view_pressed: true,
            dpad_held_mask: sh2_core::events::PROG_KEY_UP,
        };
        poller.clear_held_state();
        assert_eq!(poller.held, HeldGamepadButtons::default());
    }
}
