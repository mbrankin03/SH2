//! Unit tests for SH2-288 UI/Options cleanup:
//! - Canonical deduplicated `key_conf` (`0x002137f0`) / `key_conf_check` (`0x00213840`)
//! - Strict Vanilla PS2 `L1 + R1` (`0x10000 | 0x20000`) Extra Options chord gate (`otn_option.c:206-209`)

use super::*;
use sh2_core::config::{BloodColor, EnhancedPreset, Ps2ControllerBindings};

#[test]
fn test_strict_vanilla_ps2_gates_extra_options_behind_l1_r1_chord() {
    let mut cfg = AppConfig::default();
    cfg.apply_enhanced_preset(EnhancedPreset::Ps2Authentic);
    let mut menu = OptionsMenu::new(cfg);

    assert!(menu.is_strict_vanilla_ps2_mode());
    assert!(!menu.are_extra_options_visible());

    menu.active_tab = OptionsTab::Game;
    assert_eq!(menu.item_count(), 14);
    assert_eq!(menu.item_display(7).unwrap().1, "LOCKED (Hold L1+R1)");
    assert_eq!(menu.item_display(8).unwrap().1, "LOCKED (Hold L1+R1)");

    // Attempting to adjust a gated Extra Option before L1+R1 is blocked.
    menu.selected_index = 8;
    assert_eq!(menu.adjust_value(1), OptionsSoundCue::None);
    assert_eq!(menu.draft_config.game.blood_color, BloodColor::Normal);

    // Pressing only L1 or only R1 does NOT unlock the chord.
    assert_eq!(
        menu.try_unlock_extra_options_chord(PS2_EXTRA_OPTIONS_L1_BIT),
        OptionsSoundCue::None
    );
    assert_eq!(
        menu.try_unlock_extra_options_chord(PS2_EXTRA_OPTIONS_R1_BIT),
        OptionsSoundCue::None
    );
    assert!(!menu.are_extra_options_visible());

    // Holding L1 + R1 (`0x10000 | 0x20000`) unlocks Extra Options immediately.
    assert_eq!(
        menu.try_unlock_extra_options_chord(PS2_EXTRA_OPTIONS_CHORD_MASK),
        OptionsSoundCue::ValueChange
    );
    assert!(menu.are_extra_options_visible());
    assert_eq!(menu.item_display(7).unwrap().1, "OFF");
    assert_eq!(menu.item_display(8).unwrap().1, BloodColor::Normal.label());

    menu.selected_index = 8;
    assert_eq!(menu.adjust_value(1), OptionsSoundCue::ValueChange);
    assert_eq!(menu.draft_config.game.blood_color, BloodColor::Green);
}

#[test]
fn test_non_vanilla_mode_exposes_extra_options_without_chord() {
    let mut menu = OptionsMenu::new(AppConfig::default());
    assert!(!menu.is_strict_vanilla_ps2_mode());
    assert!(menu.are_extra_options_visible());
    menu.active_tab = OptionsTab::Game;
    assert_eq!(menu.item_count(), 14);
    assert_eq!(menu.item_display(8).unwrap().0, "Blood Color");
    assert_eq!(menu.item_display(8).unwrap().1, BloodColor::Normal.label());
}

#[test]
fn test_canonical_key_conf_and_key_conf_check_reexports_match() {
    let mut bindings = Ps2ControllerBindings::from_preset(ControllerPreset::Type1);
    let target = subscreens::PS2_REMAPPABLE_BUTTON_BITS[0];
    assert!(subscreens::key_conf_check(
        10,
        target,
        &mut bindings.actions
    ));
    assert_eq!(bindings.actions[10], target);

    let mut cand = 0x4000;
    let mut req_other = 0x4000;
    subscreens::key_conf(&mut cand, &mut req_other, true);
    assert_eq!(cand, 0);
    assert_eq!(req_other, 0x4000);
}
