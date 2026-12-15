use super::android_backend::{
    AndroidGamepadState, AKEYCODE_BUTTON_A, AKEYCODE_BUTTON_B, AKEYCODE_BUTTON_L1,
    AKEYCODE_BUTTON_R1, AKEYCODE_BUTTON_SELECT, AKEYCODE_BUTTON_START, AKEYCODE_BUTTON_Y,
    AKEYCODE_DPAD_UP,
};
use super::menu_repeat::{
    PadMenuRepeat, SH_PAD_REPEAT_INITIAL_DELAY_SECS, SH_PAD_REPEAT_INTERVAL_SECS,
};
use super::sdl3_backend::{
    sdl_axis_i16_to_f32, sdl_gamepad_type_to_glyph_style, sdl_trigger_i16_to_f32,
    RawBackendGamepadSample,
};
use super::*;
use gilrs::Button;
use sh2_core::config::ControllerPreset;
use sh2_ui::menu::MenuNavAction;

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
        raw_ps2_mask: 0x4000,
    };
    poller.clear_held_state();
    assert_eq!(poller.held, HeldGamepadButtons::default());
}

#[test]
fn test_sh2_279_ps2_pause_select_inventory_start_map_triangle_and_shoulders() {
    let bindings = Ps2ControllerBindings::from_preset(ControllerPreset::Type1);
    let mut held = HeldGamepadButtons::default();

    // SELECT (0x0008) -> pause_pressed (`SLUS_202.28` `shPadInit` `0x001c5320` `_DAT_0116db50`).
    let sample_select = RawBackendGamepadSample {
        connected: true,
        ps2_buttons_mask: 0x0008,
        ..Default::default()
    };
    let snap_sel = translate_raw_sample(&mut held, &sample_select, &bindings);
    assert!(snap_sel.pause_pressed, "SELECT must trigger Pause");
    assert_eq!(snap_sel.raw_ps2_bit_triggered, 0x0008);

    // Holding SELECT on the next frame must NOT re-fire rising-edge triggers.
    let snap_sel_held = translate_raw_sample(&mut held, &sample_select, &bindings);
    assert!(!snap_sel_held.pause_pressed);
    assert_eq!(snap_sel_held.raw_ps2_bit_triggered, 0);

    // START (0x0004) -> inventory_pressed, skip_pressed, start_triggered; TRIANGLE (0x1000) -> map_pressed; L1/R1 -> shoulder edges.
    let sample_multi = RawBackendGamepadSample {
        connected: true,
        ps2_buttons_mask: 0x0004 | 0x1000 | 0x10000 | 0x20000,
        ..Default::default()
    };
    let snap = translate_raw_sample(&mut held, &sample_multi, &bindings);
    assert!(snap.inventory_pressed);
    assert!(snap.skip_pressed);
    assert!(snap.start_triggered);
    assert!(snap.map_pressed);
    assert!(snap.l1_triggered);
    assert!(snap.r1_triggered);

    // Disconnect must clear all held state cleanly.
    let disconnected =
        translate_raw_sample(&mut held, &RawBackendGamepadSample::default(), &bindings);
    assert!(!disconnected.connected);
    assert_eq!(held, HeldGamepadButtons::default());
}

#[test]
fn test_sh2_279_android_ayn_thor_key_and_motion_translation() {
    let bindings = Ps2ControllerBindings::from_preset(ControllerPreset::Type1);
    let mut android = AndroidGamepadState::default();
    let mut held = HeldGamepadButtons::default();

    assert!(android.on_key_event(AKEYCODE_BUTTON_SELECT, true));
    assert!(android.on_key_event(AKEYCODE_BUTTON_START, true));
    assert!(android.on_key_event(AKEYCODE_BUTTON_Y, true));
    assert!(android.on_key_event(AKEYCODE_BUTTON_B, true));
    assert!(android.on_key_event(AKEYCODE_BUTTON_A, true));
    assert!(android.on_key_event(AKEYCODE_BUTTON_L1, true));
    assert!(android.on_key_event(AKEYCODE_BUTTON_R1, true));
    assert!(android.on_key_event(AKEYCODE_DPAD_UP, true));
    // Android stick Y is +down, so -1.0 is stick UP (+1.0 in sh2-core).
    android.on_motion_axes(0.5, -1.0, 0.0, 0.0, 0.0, 0.0, 0.65, 0.85);

    let sample = android.sample();
    assert_eq!(
        sample.detected_glyph_style,
        Some(ButtonGlyphStyle::HandheldThor)
    );
    assert!((sample.left_stick_x - 0.5).abs() < 1e-5);
    assert!((sample.left_stick_y - 1.0).abs() < 1e-5);
    assert!((sample.l2_pressure - 0.65).abs() < 1e-5);
    assert!((sample.r2_pressure - 0.85).abs() < 1e-5);

    let snap = translate_raw_sample(&mut held, &sample, &bindings);
    assert!(snap.connected);
    assert!(snap.pause_pressed);
    assert!(snap.inventory_pressed);
    assert!(snap.map_pressed);
    assert!(snap.action_triggered);
    assert!(snap.cancel_triggered);
    assert!(snap.l1_triggered);
    assert!(snap.r1_triggered);
    assert!((snap.l2_analog_pressure - 0.65).abs() < 1e-5);
    assert!((snap.r2_analog_pressure - 0.85).abs() < 1e-5);
    assert!(
        snap.search_view_pressed,
        "L2 analog > 0.25 must set search_view"
    );
    assert!(
        snap.ready_weapon_pressed,
        "R2 analog > 0.25 must set ready_weapon"
    );
    assert_eq!(snap.dpad_triggered_mask, sh2_core::events::PROG_KEY_UP);
}

#[test]
fn test_sh2_279_sdl3_axis_and_glyph_helpers() {
    assert!((sdl_axis_i16_to_f32(i16::MIN) - (-1.0)).abs() < 1e-5);
    assert!((sdl_axis_i16_to_f32(i16::MAX) - 1.0).abs() < 1e-5);
    assert_eq!(sdl_axis_i16_to_f32(0), 0.0);
    assert_eq!(sdl_trigger_i16_to_f32(-100), 0.0);
    assert!((sdl_trigger_i16_to_f32(i16::MAX) - 1.0).abs() < 1e-5);
    assert_eq!(
        sdl_gamepad_type_to_glyph_style(6),
        Some(ButtonGlyphStyle::PlayStation)
    );
    assert_eq!(
        sdl_gamepad_type_to_glyph_style(3),
        Some(ButtonGlyphStyle::Xbox)
    );
}

#[test]
fn test_sh2_279_sh_pad_repeat_matches_0_8s_initial_and_0_1s_interval() {
    let mut repeat = PadMenuRepeat::default();
    let held_down = GamepadSnapshot {
        connected: true,
        raw_left_stick_y: -0.9,
        ..Default::default()
    };

    // Frame 0: fires immediately on initial press (`shPadSet` `0x001c5450`).
    let first = repeat.step(&held_down, 0.016);
    assert_eq!(first, vec![MenuNavAction::Down]);

    // Hold for 0.70 s total (< 0.8 s delay): zero repeats.
    let mut mid_fires = 0usize;
    for _ in 0..43 {
        mid_fires += repeat.step(&held_down, 0.016).len();
    }
    assert_eq!(mid_fires, 0, "must not repeat before 0.8 s initial delay");

    // Advance past 0.8 s delay: fires repeat and decrements timer by 0.1 s.
    let mut repeats = 0usize;
    for _ in 0..20 {
        repeats += repeat.step(&held_down, 0.025).len();
    }
    assert!(
        repeats >= 4,
        "expected steady 0.1 s repeats after {} s delay (interval {} s), got {}",
        SH_PAD_REPEAT_INITIAL_DELAY_SECS,
        SH_PAD_REPEAT_INTERVAL_SECS,
        repeats
    );

    // Releasing resets timer so next press fires immediately again.
    assert!(repeat.step(&GamepadSnapshot::default(), 0.016).is_empty());
    assert_eq!(repeat.step(&held_down, 0.016), vec![MenuNavAction::Down]);
}

#[test]
fn test_sh2_279_type3_select_opens_map_not_pause() {
    let bindings = Ps2ControllerBindings::from_preset(ControllerPreset::Type3);
    let mut held = HeldGamepadButtons::default();
    let sample_select = RawBackendGamepadSample {
        connected: true,
        ps2_buttons_mask: 0x0008, // SELECT
        ..Default::default()
    };
    let snap = translate_raw_sample(&mut held, &sample_select, &bindings);
    assert!(snap.map_pressed, "Type 3 SELECT must open Map");
    assert!(
        !snap.pause_pressed,
        "Type 3 SELECT must NOT be shadowed by default Pause fallback"
    );
}

#[test]
fn test_sh2_279_controller_config_live_remap_and_key_conf_conflict_resolution() {
    let mut cfg = sh2_core::config::AppConfig::default();
    cfg.controls
        .ps2_bindings
        .apply_preset(ControllerPreset::Type1);
    let mut opts = sh2_ui::OptionsMenu::new(cfg);
    opts.sub_screen = sh2_ui::OptionsSubScreen::ControllerConfig;

    // Row 13 = Pause (actions[12], optional, starts 0 in Type1): binding SELECT (0x0008) succeeds
    // and `key_conf_check` (`0x00213840`) strips SELECT from Item (actions[8], which had 0x000c
    // START|SELECT -> now 0x0004 START, remaining non-empty).
    opts.config_row = 13;
    assert_eq!(
        opts.handle_controller_config_pad_bit(0x0008),
        sh2_ui::OptionsSoundCue::ValueChange
    );
    assert_eq!(opts.draft_config.controls.ps2_bindings.actions[12], 0x0008);
    assert_eq!(opts.draft_config.controls.ps2_bindings.actions[8], 0x0004);
    assert!(opts.is_dirty);

    // Row 1 = Enter (actions[0], required, starts 0x2000 Circle in Type1):
    // Toggling off its sole bit must be rejected.
    opts.config_row = 1;
    assert_eq!(
        opts.handle_controller_config_pad_bit(0x2000),
        sh2_ui::OptionsSoundCue::None
    );
    assert_eq!(opts.draft_config.controls.ps2_bindings.actions[0], 0x2000);

    // Binding Cross (0x4000, the SOLE Cancel bit in Type1) onto Enter must be rejected by
    // `key_conf(&cand, &Cancel, true)` (`0x002137f0`) so Cancel is never left unbound.
    assert_eq!(
        opts.handle_controller_config_pad_bit(0x4000),
        sh2_ui::OptionsSoundCue::None
    );
    assert_eq!(opts.draft_config.controls.ps2_bindings.actions[0], 0x2000);
    assert_eq!(opts.draft_config.controls.ps2_bindings.actions[1], 0x4000);

    // Binding an unused bit (0x8000 Square) onto Enter succeeds cleanly.
    assert_eq!(
        opts.handle_controller_config_pad_bit(0x8000),
        sh2_ui::OptionsSoundCue::ValueChange
    );
    assert_eq!(
        opts.draft_config.controls.ps2_bindings.actions[0],
        0x2000 | 0x8000
    );
}
