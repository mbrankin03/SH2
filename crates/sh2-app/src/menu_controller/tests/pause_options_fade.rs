//! Unit tests for Pause -> Options `1.0` s fade-in/fade-out and arrow pulse ticking (`SH2-272`,
//! `SLUS_202.28` `Item/otn_option.c` `fade_in` `0x002170c0` / `fade_out` `0x00217120`).

use super::*;
use sh2_ui::menu::{MenuNavAction, MenuSoundCue};
use sh2_ui::pause::{PauseAction, PauseSubPhase};

#[test]
fn pause_options_fade_in_and_fade_out_transitions_and_anim_tick() {
    let cfg_path = std::env::temp_dir().join("test_sh2_272_pause_fade_config.json");
    let _ = std::fs::remove_file(&cfg_path);

    let mut ctrl = AppMenuController::new(&cfg_path);
    ctrl.in_game_active = true;
    ctrl.pause_menu.open(true, "Observation Deck", 42.0);
    ctrl.pause_menu.selected_index = 3; // Options

    // Confirm Options -> enters InOptionsMenu with 1.0 s fade-in from solid black (`fade_in` `0x002170c0`)
    let (cue, action) = ctrl.handle_pause_nav(MenuNavAction::Confirm);
    assert_eq!(cue, MenuSoundCue::Confirm);
    assert_eq!(action, PauseAction::OpenOptions);
    assert_eq!(ctrl.pause_menu.sub_phase, PauseSubPhase::InOptionsMenu);
    assert!((ctrl.pause_options_fade_alpha - 1.0).abs() < 1e-6);
    assert!(!ctrl.pause_options_closing);

    // Tick 0.5 s -> fade_alpha drops to ~0.5 and anim_frame advances at authentic 60 Hz
    // (`SLUS_202.28` `option_main` `0x002108c0`, `shGetDF()`: 0.5 s * 60 Hz = 30 ticks).
    let start_frame = ctrl.options_menu.anim_frame;
    for _ in 0..5 {
        ctrl.tick_with_loading(&mut None, 0.1);
    }
    assert!((ctrl.pause_options_fade_alpha - 0.5).abs() < 1e-4);
    assert_eq!(ctrl.options_menu.anim_frame, start_frame + 30);

    // Tick remaining 0.5 s -> fully visible (`fade_alpha == 0.0`)
    for _ in 0..5 {
        ctrl.tick_with_loading(&mut None, 0.1);
    }
    assert_eq!(ctrl.pause_options_fade_alpha, 0.0);

    // Cancel -> triggers 1.0 s fade-out (`fade_out` `0x00217120`) while keeping sub_phase InOptionsMenu
    let (cue, _) = ctrl.handle_pause_nav(MenuNavAction::Cancel);
    assert_eq!(cue, MenuSoundCue::Cancel);
    assert!(ctrl.pause_options_closing);
    assert_eq!(ctrl.pause_menu.sub_phase, PauseSubPhase::InOptionsMenu);

    // Input during fade-out is ignored (`otn_option.c:179`), including tab switch, mouse move & wheel
    let (ignored_cue, _) = ctrl.handle_pause_nav(MenuNavAction::Down);
    assert_eq!(ignored_cue, MenuSoundCue::None);
    assert_eq!(ctrl.switch_options_tab(true), MenuSoundCue::None);
    assert_eq!(
        ctrl.handle_mouse_move(640.0, 360.0, 1280.0, 720.0),
        MenuSoundCue::None
    );
    assert_eq!(
        ctrl.handle_mouse_wheel(1, Some((640.0, 360.0)), 1280.0, 720.0),
        MenuSoundCue::None
    );

    // Tick 0.5 s -> halfway to black, still in InOptionsMenu
    for _ in 0..5 {
        ctrl.tick_with_loading(&mut None, 0.1);
    }
    assert!((ctrl.pause_options_fade_alpha - 0.5).abs() < 1e-4);
    assert_eq!(ctrl.pause_menu.sub_phase, PauseSubPhase::InOptionsMenu);

    // Tick remaining 0.5 s -> completes fade-out and returns cleanly to Pause Main
    for _ in 0..5 {
        ctrl.tick_with_loading(&mut None, 0.1);
    }
    assert!(!ctrl.pause_options_closing);
    assert_eq!(ctrl.pause_options_fade_alpha, 0.0);
    assert_eq!(ctrl.pause_menu.sub_phase, PauseSubPhase::Main);

    let _ = std::fs::remove_file(&cfg_path);
}
