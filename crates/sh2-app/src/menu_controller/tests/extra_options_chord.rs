//! Unit tests for the keyboard `Q + E` Extra Options unlock chord in strict `Ps2Authentic` mode (`SH2-288`).

use super::*;
use sh2_core::config::EnhancedPreset;
use sh2_ui::menu::MenuSoundCue;
use sh2_ui::options::OptionsTab;

#[test]
fn test_keyboard_q_plus_e_chord_unlocks_extra_options_in_strict_vanilla_mode() {
    let cfg_path = std::env::temp_dir().join("test_sh2_288_extra_chord_cfg.json");
    let _ = std::fs::remove_file(&cfg_path);

    let mut ctrl = AppMenuController::new(&cfg_path);
    ctrl.options_menu
        .draft_config
        .apply_enhanced_preset(EnhancedPreset::Ps2Authentic);
    ctrl.options_menu.active_tab = OptionsTab::Game;

    assert!(ctrl.options_menu.is_strict_vanilla_ps2_mode());
    assert!(!ctrl.options_menu.are_extra_options_visible());

    // Holding Q alone does NOT unlock Extra Options.
    assert_eq!(
        ctrl.handle_options_extra_chord_key(true, false, true, true),
        None
    );
    assert!(!ctrl.options_menu.are_extra_options_visible());

    // Pressing E while Q is held unlocks Extra Options and returns Confirm cue.
    assert_eq!(
        ctrl.handle_options_extra_chord_key(false, true, true, true),
        Some(MenuSoundCue::Confirm)
    );
    assert!(ctrl.options_menu.are_extra_options_visible());

    // Releasing Q & E resets held state cleanly and subsequent presses return None.
    assert_eq!(
        ctrl.handle_options_extra_chord_key(true, false, false, true),
        None
    );
    assert_eq!(
        ctrl.handle_options_extra_chord_key(false, true, false, true),
        None
    );
    assert_eq!(ctrl.held_extra_chord_keys, [false, false]);

    let _ = std::fs::remove_file(&cfg_path);
}
