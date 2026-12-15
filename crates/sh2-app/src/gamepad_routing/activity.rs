//! Gamepad activity detection for software menu cursor auto-hide (`SH2-336`).

use sh2_core::input::GamepadSnapshot;

/// Analog trigger press threshold matching `SLUS_202.28` `titleCheckPad` (`0x001c2270`,
/// `0x20 / 0x80 = 0.25`) and `sdl3_backend.rs` / `gilrs_backend.rs` (`TRIGGER_DIGITAL_THRESHOLD`).
const GAMEPAD_TRIGGER_ACTIVITY_THRESHOLD: f32 = 0.25;

/// Returns `true` when the polled [`GamepadSnapshot`] contains any genuine button, D-pad,
/// trigger, or stick deflection beyond `deadzone` (`SH2-336`).
///
/// Used to auto-hide the software menu mouse cursor on active controller input without reacting
/// to idle stick drift inside the configured deadzone.
#[must_use]
pub(crate) fn has_gamepad_activity(gp: &GamepadSnapshot, deadzone: f32) -> bool {
    gp.raw_ps2_bit_triggered != 0
        || gp.dpad_held_mask != 0
        || gp.dpad_triggered_mask != 0
        || gp.action_triggered
        || gp.action_pressed
        || gp.cancel_triggered
        || gp.cancel_pressed
        || gp.ready_weapon_pressed
        || gp.strafe_left
        || gp.strafe_right
        || gp.light_toggle_pressed
        || gp.map_pressed
        || gp.inventory_pressed
        || gp.quick_turn_pressed
        || gp.camera_mode_cycle_pressed
        || gp.shoulder_swap_pressed
        || gp.guard_pressed
        || gp.guard_held
        || gp.search_view_pressed
        || gp.pause_pressed
        || gp.skip_pressed
        || gp.start_triggered
        || gp.l1_triggered
        || gp.r1_triggered
        || gp.l2_analog_pressure >= GAMEPAD_TRIGGER_ACTIVITY_THRESHOLD
        || gp.r2_analog_pressure >= GAMEPAD_TRIGGER_ACTIVITY_THRESHOLD
        || sh2_core::input::filter_radial_deadzone(
            gp.raw_left_stick_x,
            gp.raw_left_stick_y,
            deadzone,
        ) != (0.0, 0.0)
        || sh2_core::input::filter_radial_deadzone(
            gp.raw_right_stick_x,
            gp.raw_right_stick_y,
            deadzone,
        ) != (0.0, 0.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sh2_336_has_gamepad_activity_ignores_idle_and_drift_but_detects_real_input() {
        let idle = GamepadSnapshot {
            connected: true,
            ..GamepadSnapshot::default()
        };
        assert!(!has_gamepad_activity(&idle, 0.15));

        // Stick drift inside radial deadzone (r = sqrt(0.09^2 + 0.10^2) = 0.1345 <= 0.15)
        // + light trigger noise below 0.25 stay idle.
        let drift = GamepadSnapshot {
            connected: true,
            raw_left_stick_x: 0.09,
            raw_left_stick_y: -0.10,
            raw_right_stick_x: 0.08,
            l2_analog_pressure: 0.10,
            r2_analog_pressure: 0.20,
            ..GamepadSnapshot::default()
        };
        assert!(!has_gamepad_activity(&drift, 0.15));

        // Stick past deadzone counts as activity.
        let stick_active = GamepadSnapshot {
            raw_left_stick_y: -0.40,
            ..drift
        };
        assert!(has_gamepad_activity(&stick_active, 0.15));

        // Button / D-pad / trigger press counts as activity.
        assert!(has_gamepad_activity(
            &GamepadSnapshot {
                action_triggered: true,
                ..idle
            },
            0.15
        ));
        assert!(has_gamepad_activity(
            &GamepadSnapshot {
                dpad_triggered_mask: 1,
                ..idle
            },
            0.15
        ));
        assert!(has_gamepad_activity(
            &GamepadSnapshot {
                r2_analog_pressure: 0.30,
                ..idle
            },
            0.15
        ));
    }
}
