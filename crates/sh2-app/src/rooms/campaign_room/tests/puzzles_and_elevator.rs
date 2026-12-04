//! Unit tests for live Campaign gamepad D-pad/stick forwarding during interactive puzzles and
//! multi-floor elevator panels (`SH2-254`).

use crate::rooms::campaign_room::apply_campaign_gamepad_directions;
use sh2_core::campaign::CampaignTickInput;
use sh2_core::events::{PROG_KEY_DOWN, PROG_KEY_LEFT, PROG_KEY_RIGHT, PROG_KEY_UP};
use sh2_core::GamepadSnapshot;

#[test]
fn gamepad_dpad_and_stick_forward_into_puzzle_directions_and_suppress_combat_axes() {
    let mut pending = CampaignTickInput::default();
    let mut prev_stick_mask = 0u32;
    let mut gp = GamepadSnapshot {
        connected: true,
        raw_left_stick_x: 0.85,
        raw_left_stick_y: 0.90,
        dpad_held_mask: PROG_KEY_DOWN,
        dpad_triggered_mask: PROG_KEY_DOWN,
        quick_turn_pressed: true,
        ..Default::default()
    };

    let held = apply_campaign_gamepad_directions(&mut pending, &mut prev_stick_mask, true, &mut gp);
    assert_eq!(held, PROG_KEY_DOWN | PROG_KEY_UP | PROG_KEY_RIGHT);
    assert_eq!(
        pending.prog_dir_down,
        PROG_KEY_DOWN | PROG_KEY_UP | PROG_KEY_RIGHT
    );
    assert!(!gp.quick_turn_pressed);
    assert_eq!(gp.raw_left_stick_x, 0.0);
    assert_eq!(gp.raw_left_stick_y, 0.0);

    // When no puzzle/cutaway/elevator is active, gamepad axes are left untouched and stick memory clears.
    let mut pending_idle = CampaignTickInput::default();
    let mut gp_idle = GamepadSnapshot {
        connected: true,
        raw_left_stick_x: -0.9,
        dpad_held_mask: PROG_KEY_LEFT,
        dpad_triggered_mask: PROG_KEY_LEFT,
        quick_turn_pressed: true,
        ..Default::default()
    };
    let held_idle = apply_campaign_gamepad_directions(
        &mut pending_idle,
        &mut prev_stick_mask,
        false,
        &mut gp_idle,
    );
    assert_eq!(held_idle, 0);
    assert_eq!(prev_stick_mask, 0);
    assert_eq!(pending_idle.prog_dir_down, 0);
    assert!(gp_idle.quick_turn_pressed);
    assert!((gp_idle.raw_left_stick_x + 0.9).abs() < 1e-6);
}

#[test]
fn held_gamepad_left_stick_emits_rising_edge_once_across_multiple_frames() {
    let mut prev_stick_mask = 0u32;

    // Frame 1: deflect stick right beyond FUN_004a2a50 deadzone (27/128 ~= 0.2109)
    let mut f1_pending = CampaignTickInput::default();
    let mut f1_gp = GamepadSnapshot {
        connected: true,
        raw_left_stick_x: 0.75,
        ..Default::default()
    };
    let f1_held =
        apply_campaign_gamepad_directions(&mut f1_pending, &mut prev_stick_mask, true, &mut f1_gp);
    assert_eq!(f1_pending.prog_dir_down, PROG_KEY_RIGHT);
    assert_eq!(f1_held, PROG_KEY_RIGHT);

    // Frame 2: stick still held right -> held remains set, but rising-edge prog_dir_down MUST be 0
    let mut f2_pending = CampaignTickInput::default();
    let mut f2_gp = GamepadSnapshot {
        connected: true,
        raw_left_stick_x: 0.75,
        ..Default::default()
    };
    let f2_held =
        apply_campaign_gamepad_directions(&mut f2_pending, &mut prev_stick_mask, true, &mut f2_gp);
    assert_eq!(
        f2_pending.prog_dir_down, 0,
        "Holding left stick must not spam rising-edge prog_dir_down every frame"
    );
    assert_eq!(f2_held, PROG_KEY_RIGHT);

    // Frame 3: stick released inside deadzone (0.15 < 27/128) -> clears prev_stick_mask
    let mut f3_pending = CampaignTickInput::default();
    let mut f3_gp = GamepadSnapshot {
        connected: true,
        raw_left_stick_x: 0.15,
        ..Default::default()
    };
    let f3_held =
        apply_campaign_gamepad_directions(&mut f3_pending, &mut prev_stick_mask, true, &mut f3_gp);
    assert_eq!(f3_pending.prog_dir_down, 0);
    assert_eq!(f3_held, 0);

    // Frame 4: deflect stick right again -> fires rising edge once again
    let mut f4_pending = CampaignTickInput::default();
    let mut f4_gp = GamepadSnapshot {
        connected: true,
        raw_left_stick_x: 0.60,
        ..Default::default()
    };
    let f4_held =
        apply_campaign_gamepad_directions(&mut f4_pending, &mut prev_stick_mask, true, &mut f4_gp);
    assert_eq!(f4_pending.prog_dir_down, PROG_KEY_RIGHT);
    assert_eq!(f4_held, PROG_KEY_RIGHT);
}
