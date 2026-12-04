//! Unit tests for live Campaign gamepad D-pad/stick forwarding during interactive puzzles and
//! multi-floor elevator panels (`SH2-254`).

use crate::rooms::campaign_room::apply_campaign_gamepad_directions;
use sh2_core::campaign::CampaignTickInput;
use sh2_core::events::{PROG_KEY_DOWN, PROG_KEY_LEFT, PROG_KEY_RIGHT, PROG_KEY_UP};
use sh2_core::GamepadSnapshot;

#[test]
fn gamepad_dpad_and_stick_forward_into_puzzle_directions_and_suppress_combat_axes() {
    let mut pending = CampaignTickInput::default();
    let mut gp = GamepadSnapshot {
        connected: true,
        raw_left_stick_x: 0.85,
        raw_left_stick_y: 0.90,
        dpad_held_mask: PROG_KEY_DOWN,
        dpad_triggered_mask: PROG_KEY_DOWN,
        quick_turn_pressed: true,
        ..Default::default()
    };

    let held = apply_campaign_gamepad_directions(&mut pending, true, &mut gp);
    assert_eq!(held, PROG_KEY_DOWN | PROG_KEY_UP | PROG_KEY_RIGHT);
    assert_eq!(
        pending.prog_dir_down,
        PROG_KEY_DOWN | PROG_KEY_UP | PROG_KEY_RIGHT
    );
    assert!(!gp.quick_turn_pressed);
    assert_eq!(gp.raw_left_stick_x, 0.0);
    assert_eq!(gp.raw_left_stick_y, 0.0);

    // When no puzzle/cutaway/elevator is active, gamepad axes are left untouched.
    let mut pending_idle = CampaignTickInput::default();
    let mut gp_idle = GamepadSnapshot {
        connected: true,
        raw_left_stick_x: -0.9,
        dpad_held_mask: PROG_KEY_LEFT,
        dpad_triggered_mask: PROG_KEY_LEFT,
        quick_turn_pressed: true,
        ..Default::default()
    };
    let held_idle = apply_campaign_gamepad_directions(&mut pending_idle, false, &mut gp_idle);
    assert_eq!(held_idle, 0);
    assert_eq!(pending_idle.prog_dir_down, 0);
    assert!(gp_idle.quick_turn_pressed);
    assert!((gp_idle.raw_left_stick_x + 0.9).abs() < 1e-6);
}
