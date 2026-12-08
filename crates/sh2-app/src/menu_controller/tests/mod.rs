mod extra_options_chord;
mod loading_style;
mod pause_options_fade;

use super::*;
use sh2_ui::menu::{MenuNavAction, MenuSoundCue};
use sh2_ui::pause::{PauseAction, PauseSubPhase};

#[test]
fn test_menu_controller_lifecycle_and_persistence() {
    let temp_dir = std::env::temp_dir();
    let cfg_path = temp_dir.join("test_sh2_config.json");
    let _ = std::fs::remove_file(&cfg_path);

    let mut controller = AppMenuController::new(&cfg_path);
    controller
        .title_sm
        .set_save_availability(sh2_ui::menu::SaveAvailability::None);
    assert_eq!(controller.title_sm.phase, TitlePhase::SplashIntro);
    assert!(!controller.in_game_active);

    // Default boot profile is RetailPc (`sh2pc.exe` `0x00405e80`) and skips 1 logo per press/click
    assert_eq!(
        controller.title_sm.boot_sequence.profile,
        sh2_ui::menu::BootProfile::RetailPc
    );
    controller.handle_mouse_click(640.0, 360.0, 1280.0, 720.0);
    assert_eq!(controller.title_sm.phase, TitlePhase::SplashIntro);
    assert_eq!(controller.title_sm.boot_sequence.logo_index, 1);
    controller.handle_mouse_click(640.0, 360.0, 1280.0, 720.0);
    assert_eq!(controller.title_sm.phase, TitlePhase::TitleLogo);

    // Enter main menu via single click
    controller.handle_mouse_click(640.0, 360.0, 1280.0, 720.0);
    assert_eq!(controller.title_sm.phase, TitlePhase::MainMenu);

    // Navigate to Options (SaveAvailability::None -> [NewGame=0, Options=1, Movies=2, Exit=3])
    controller.handle_nav(MenuNavAction::Down); // Options
    controller.handle_nav(MenuNavAction::Confirm);
    assert_eq!(controller.title_sm.phase, TitlePhase::OptionsMenu);

    // Enter Advanced Options (row 1 on 10-row Root), change resolution, and commit
    controller.handle_nav(MenuNavAction::Down); // Advanced Options
    controller.handle_nav(MenuNavAction::Confirm);
    controller.handle_nav(MenuNavAction::Right);
    assert!(controller.options_menu.is_dirty);
    controller.handle_nav(MenuNavAction::Confirm);
    assert!(!controller.options_menu.is_dirty);
    assert!(cfg_path.exists());

    // Return to Root Options, then to main menu
    controller.handle_nav(MenuNavAction::Cancel);
    controller.handle_nav(MenuNavAction::Cancel);
    assert_eq!(controller.title_sm.phase, TitlePhase::MainMenu);

    // Start new game
    controller.title_sm.main_menu_index = 0;
    controller.handle_nav(MenuNavAction::Confirm); // Scenario
    controller.handle_nav(MenuNavAction::Confirm); // Action diff
    controller.handle_nav(MenuNavAction::Confirm); // Riddle diff
    controller.handle_nav(MenuNavAction::Confirm); // Transition to game

    assert_eq!(controller.title_sm.phase, TitlePhase::TransitionToGame);

    // Simulate fade out finish
    controller.title_sm.fade_alpha = 0.0;
    controller.title_sm.is_fading_out = false;
    controller.tick(0.016);
    assert!(controller.in_game_active);

    let _ = std::fs::remove_file(&cfg_path);
}

#[test]
fn test_menu_controller_in_game_pause_flow() {
    let temp_dir = std::env::temp_dir();
    let cfg_path = temp_dir.join("test_sh2_pause_config.json");
    let _ = std::fs::remove_file(&cfg_path);

    let mut controller = AppMenuController::new(&cfg_path);
    controller.in_game_active = true;
    assert!(!controller.pause_menu.is_open);

    // Open pause menu
    controller.pause_menu.open(false, "Toluca Lake", 120.0);
    assert!(controller.pause_menu.is_open);

    // Navigate Down (skips Save) -> Load (index 2)
    let (cue, action) = controller.handle_pause_nav(MenuNavAction::Down);
    assert_eq!(cue, MenuSoundCue::CursorMove);
    assert_eq!(action, PauseAction::None);
    assert_eq!(controller.pause_menu.selected_index, 2);

    // Down -> Options (index 3)
    controller.handle_pause_nav(MenuNavAction::Down);
    assert_eq!(controller.pause_menu.selected_index, 3);

    // Confirm -> Open Options sub-phase
    let (cue, action) = controller.handle_pause_nav(MenuNavAction::Confirm);
    assert_eq!(cue, MenuSoundCue::Confirm);
    assert_eq!(action, PauseAction::OpenOptions);
    assert_eq!(
        controller.pause_menu.sub_phase,
        PauseSubPhase::InOptionsMenu
    );

    // In options, test tab switching
    let tab_cue = controller.switch_options_tab(true);
    assert_eq!(tab_cue, MenuSoundCue::CursorMove);

    // In options, cancel starts 1.0 s fade-out back to pause menu Main sub-phase
    let (cue, action) = controller.handle_pause_nav(MenuNavAction::Cancel);
    assert_eq!(cue, MenuSoundCue::Cancel);
    assert_eq!(action, PauseAction::None);
    assert!(controller.pause_options_closing);
    for _ in 0..10 {
        controller.tick_with_loading(&mut None, 0.1);
    }
    assert_eq!(controller.pause_menu.sub_phase, PauseSubPhase::Main);

    // Navigate to Quit (index 4)
    controller.handle_pause_nav(MenuNavAction::Down);
    assert_eq!(controller.pause_menu.selected_index, 4);

    // Confirm Quit -> QuitConfirm sub-phase
    controller.handle_pause_nav(MenuNavAction::Confirm);
    assert_eq!(controller.pause_menu.sub_phase, PauseSubPhase::QuitConfirm);

    // Toggle to YES and confirm -> QuitToTitle
    controller.handle_pause_nav(MenuNavAction::Left);
    let (cue, action) = controller.handle_pause_nav(MenuNavAction::Confirm);
    assert_eq!(cue, MenuSoundCue::Confirm);
    assert_eq!(action, PauseAction::QuitToTitle);
    assert!(!controller.pause_menu.is_open);
    assert!(!controller.in_game_active);
    assert_eq!(controller.title_sm.phase, TitlePhase::MainMenu);

    let _ = std::fs::remove_file(&cfg_path);
}

#[test]
fn test_loading_screen_transition_no_38x_reset_loop_and_preload() {
    let temp_dir = std::env::temp_dir();
    let cfg_path = temp_dir.join("test_sh2_loading_lifecycle_config.json");
    let _ = std::fs::remove_file(&cfg_path);

    let mut controller = AppMenuController::new(&cfg_path);
    controller
        .options_menu
        .draft_config
        .debug
        .min_loading_screen_seconds = 2;
    controller
        .options_menu
        .draft_config
        .debug
        .require_press_to_continue = false;
    controller
        .options_menu
        .draft_config
        .debug
        .instant_room_transitions = false;
    controller.options_menu.commit_changes();

    // Enter TransitionToGame with active fade_out (fade_alpha = 1.0, is_fading_out = true)
    controller.title_sm.phase = TitlePhase::TransitionToGame;
    controller.title_sm.fade_alpha = 1.0;
    controller.title_sm.start_fade_out();
    controller.title_sm.launch_target =
        LaunchTarget::TestRoom(sh2_ui::menu::TestRoomKind::ObservationDeck);

    let mut loading_screen: Option<LoadingScreen> = None;
    let mut instantiations = 0usize;
    let mut preload_requests = 0usize;
    let mut footsteps_triggered = 0usize;
    let mut entered_game_ticks = 0usize;

    // Simulate 200 frames at 60 Hz (~3.33s)
    for _ in 0..200 {
        let was_none = loading_screen.is_none();
        let step = controller.tick_with_loading(&mut loading_screen, 1.0 / 60.0);
        if was_none && loading_screen.is_some() {
            instantiations += 1;
        }
        if step.footstep_spawned.is_some() {
            footsteps_triggered += 1;
        }
        if step.needs_room_preload {
            preload_requests += 1;
            if let Some(ref mut ls) = loading_screen {
                ls.mark_completed();
            }
        }
        if step.entered_game {
            entered_game_ticks += 1;
        }
    }

    // LoadingScreen must be instantiated EXACTLY ONCE (never 38x reset loop)
    assert_eq!(instantiations, 1);
    assert_eq!(preload_requests, 1);
    assert!(footsteps_triggered >= 2);
    assert_eq!(entered_game_ticks, 1);
    assert!(controller.in_game_active);
    assert!(loading_screen.is_none());
    assert_eq!(controller.title_sm.fade_alpha, 0.0);
    assert!(!controller.title_sm.is_fading_out);

    let _ = std::fs::remove_file(&cfg_path);
}

#[test]
fn test_loading_screen_instant_transition_completes_immediately() {
    let temp_dir = std::env::temp_dir();
    let cfg_path = temp_dir.join("test_sh2_loading_instant_config.json");
    let _ = std::fs::remove_file(&cfg_path);

    let mut controller = AppMenuController::new(&cfg_path);
    controller
        .options_menu
        .draft_config
        .debug
        .instant_room_transitions = true;
    controller.options_menu.commit_changes();
    controller.title_sm.phase = TitlePhase::TransitionToGame;
    controller.title_sm.fade_alpha = 1.0;
    controller.title_sm.start_fade_out();
    controller.title_sm.launch_target =
        LaunchTarget::TestRoom(sh2_ui::menu::TestRoomKind::ObservationDeck);

    let mut loading_screen: Option<LoadingScreen> = None;
    let step = controller.tick_with_loading(&mut loading_screen, 1.0 / 60.0);
    assert!(step.entered_game);
    assert!(controller.in_game_active);
    assert!(loading_screen.is_none());

    let _ = std::fs::remove_file(&cfg_path);
}

#[test]
fn test_loading_screen_require_press_to_continue_confirm_transitions_once() {
    let temp_dir = std::env::temp_dir();
    let cfg_path = temp_dir.join("test_sh2_loading_press_confirm_config.json");
    let _ = std::fs::remove_file(&cfg_path);

    let mut controller = AppMenuController::new(&cfg_path);
    controller
        .options_menu
        .draft_config
        .debug
        .min_loading_screen_seconds = 1;
    controller
        .options_menu
        .draft_config
        .debug
        .require_press_to_continue = true;
    controller
        .options_menu
        .draft_config
        .debug
        .instant_room_transitions = false;
    controller.options_menu.commit_changes();
    controller.title_sm.phase = TitlePhase::TransitionToGame;
    controller.title_sm.fade_alpha = 1.0;
    controller.title_sm.start_fade_out();
    controller.title_sm.launch_target =
        LaunchTarget::TestRoom(sh2_ui::menu::TestRoomKind::ObservationDeck);

    let mut loading_screen: Option<LoadingScreen> = None;

    // Tick 90 frames at 60 Hz (1.5s > min_duration 1.0s), preloading on Frame 2
    for _ in 0..90 {
        let step = controller.tick_with_loading(&mut loading_screen, 1.0 / 60.0);
        if step.needs_room_preload {
            if let Some(ref mut ls) = loading_screen {
                ls.mark_completed();
            }
        }
        assert!(!step.entered_game);
    }
    // Still waiting for user confirm
    assert!(!controller.in_game_active);
    assert!(loading_screen.is_some());

    // User presses Confirm -> `handle_confirm()` marks `transition_ready = true`
    assert!(loading_screen.as_mut().unwrap().handle_confirm());

    // Next tick completes transition cleanly into `in_game_active = true` without looping
    let final_step = controller.tick_with_loading(&mut loading_screen, 1.0 / 60.0);
    assert!(final_step.entered_game);
    assert!(controller.in_game_active);
    assert!(loading_screen.is_none());

    // Subsequent ticks never re-instantiate `LoadingScreen`
    for _ in 0..30 {
        let post_step = controller.tick_with_loading(&mut loading_screen, 1.0 / 60.0);
        assert!(!post_step.entered_game);
        assert!(loading_screen.is_none());
    }

    let _ = std::fs::remove_file(&cfg_path);
}

#[test]
fn test_new_game_skips_loading_screen_straight_to_black_and_fmv() {
    let temp_dir = std::env::temp_dir();
    let cfg_path = temp_dir.join("test_sh2_new_game_no_loading_config.json");
    let _ = std::fs::remove_file(&cfg_path);

    let mut controller = AppMenuController::new(&cfg_path);
    controller
        .options_menu
        .draft_config
        .debug
        .instant_room_transitions = false;
    controller.options_menu.commit_changes();
    controller
        .options_menu
        .draft_config
        .debug
        .min_loading_screen_seconds = 3;
    controller.title_sm.phase = TitlePhase::TransitionToGame;
    controller.title_sm.fade_alpha = 1.0;
    controller.title_sm.launch_target = LaunchTarget::Campaign {
        scenario: sh2_core::ScenarioKind::LetterFromSilentHeaven,
        is_continue: false,
    };

    let mut loading_screen: Option<LoadingScreen> = None;
    let step = controller.tick_with_loading(&mut loading_screen, 1.0 / 60.0);
    assert!(step.entered_game);
    assert!(controller.in_game_active);
    assert!(
        loading_screen.is_none(),
        "New Game must go straight to black screen + opening FMV with no loading screen"
    );

    let _ = std::fs::remove_file(&cfg_path);
}

#[test]
fn test_sh2_219_new_game_fades_out_2s_before_entering_game() {
    let temp_dir = std::env::temp_dir();
    let cfg_path = temp_dir.join("test_sh2_new_game_fadeout_2s_config.json");
    let _ = std::fs::remove_file(&cfg_path);

    let mut controller = AppMenuController::new(&cfg_path);
    controller
        .options_menu
        .draft_config
        .debug
        .instant_room_transitions = false;
    controller.options_menu.commit_changes();
    controller.title_sm.phase = TitlePhase::TransitionToGame;
    controller.title_sm.fade_alpha = 1.0;
    controller.title_sm.launch_target = LaunchTarget::Campaign {
        scenario: sh2_core::ScenarioKind::LetterFromSilentHeaven,
        is_continue: false,
    };
    controller.title_sm.start_fade_out();

    let mut loading_screen: Option<LoadingScreen> = None;
    // After 1.0s (half of `TITLE_FADE_DURATION_SECS = 2.0` from `titleFadeOutNewGame` 0x001c2ec0),
    // the difficulty screen must still be fading out with no loading screen.
    let mid = controller.tick_with_loading(&mut loading_screen, 1.0);
    assert!(!mid.entered_game);
    assert!(!controller.in_game_active);
    assert!(loading_screen.is_none());
    assert!(controller.title_sm.fade_alpha > 0.4 && controller.title_sm.fade_alpha < 0.6);

    // After the remaining 1.0s, fade completes and transitions straight into gameplay/FMV.
    let end = controller.tick_with_loading(&mut loading_screen, 1.05);
    assert!(end.entered_game);
    assert!(controller.in_game_active);
    assert!(loading_screen.is_none());
    assert_eq!(controller.title_sm.fade_alpha, 0.0);

    let _ = std::fs::remove_file(&cfg_path);
}

#[test]
fn test_sh2_215_test_rooms_mouse_hover_click_wheel_and_cancel() {
    use sh2_ui::menu::{
        test_rooms_header_next_rect, test_rooms_header_prev_rect, test_rooms_row_rect,
        TestRoomKind, TEST_ROOMS_VIRTUAL_H, TEST_ROOMS_VIRTUAL_W,
    };

    let temp_dir = std::env::temp_dir();
    let cfg_path = temp_dir.join("test_sh2_215_test_rooms_mouse.json");
    let _ = std::fs::remove_file(&cfg_path);

    let to_window = |vx: f32, vy: f32, win_w: f32, win_h: f32| -> (f32, f32) {
        let (ox, oy, cw, ch) = sh2_ui::inventory::ps2_ui_canvas_rect(win_w, win_h);
        (
            ox + vx * cw / TEST_ROOMS_VIRTUAL_W,
            oy + vy * ch / TEST_ROOMS_VIRTUAL_H,
        )
    };

    let mut ctrl = AppMenuController::new(&cfg_path);
    ctrl.title_sm
        .show_phase_immediately(TitlePhase::TestRoomsSelect);
    let rev0 = ctrl.revision;

    // 1. 16:9 viewport (1920x1080): hover row 5 (ModelAndTextureViewer)
    let (r5_vx, r5_vy) = test_rooms_row_rect(5).unwrap().center();
    let (mx, my) = to_window(r5_vx, r5_vy, 1920.0, 1080.0);
    assert_eq!(
        ctrl.handle_mouse_move(mx, my, 1920.0, 1080.0),
        MenuSoundCue::CursorMove
    );
    assert_eq!(ctrl.title_sm.test_room_index, 5);
    assert!(ctrl.revision > rev0);

    // Re-hovering the same row emits None
    assert_eq!(
        ctrl.handle_mouse_move(mx, my, 1920.0, 1080.0),
        MenuSoundCue::None
    );

    // 2. Click `<` and `>` header arrows on 4:3 HiDPI viewport (1280x960)
    let (prev_vx, prev_vy) = test_rooms_header_prev_rect().center();
    let (pmx, pmy) = to_window(prev_vx, prev_vy, 1280.0, 960.0);
    assert_eq!(
        ctrl.handle_mouse_click(pmx, pmy, 1280.0, 960.0),
        MenuSoundCue::CursorMove
    );
    assert_eq!(ctrl.title_sm.test_room_index, 4);
    assert_eq!(ctrl.title_sm.phase, TitlePhase::TestRoomsSelect);

    let (next_vx, next_vy) = test_rooms_header_next_rect().center();
    let (nmx, nmy) = to_window(next_vx, next_vy, 1280.0, 960.0);
    assert_eq!(
        ctrl.handle_mouse_click(nmx, nmy, 1280.0, 960.0),
        MenuSoundCue::CursorMove
    );
    assert_eq!(ctrl.title_sm.test_room_index, 5);

    // 3. Mouse wheel down advances selection
    assert_eq!(
        ctrl.handle_mouse_wheel(1, None, 1920.0, 1080.0),
        MenuSoundCue::CursorMove
    );
    assert_eq!(ctrl.title_sm.test_room_index, 6);

    // 4. Clicking pillarbox margin is a no-op (does NOT launch a room)
    assert_eq!(
        ctrl.handle_mouse_click(12.0, 540.0, 1920.0, 1080.0),
        MenuSoundCue::None
    );
    assert_eq!(ctrl.title_sm.phase, TitlePhase::TestRoomsSelect);

    // 5. Left-click row 10 (AudioDebugRoom) launches it
    let (r10_vx, r10_vy) = test_rooms_row_rect(10).unwrap().center();
    let (mx10, my10) = to_window(r10_vx, r10_vy, 1920.0, 1080.0);
    assert_eq!(
        ctrl.handle_mouse_click(mx10, my10, 1920.0, 1080.0),
        MenuSoundCue::GameStartTransition
    );
    assert_eq!(ctrl.title_sm.test_room_index, 10);
    assert_eq!(
        ctrl.title_sm.selected_test_room,
        TestRoomKind::AudioDebugRoom
    );
    assert_eq!(
        ctrl.title_sm.launch_target,
        LaunchTarget::TestRoom(TestRoomKind::AudioDebugRoom)
    );
    assert_eq!(ctrl.title_sm.phase, TitlePhase::TransitionToGame);

    // 6. Right-click / Back (Cancel) returns to MainMenu
    ctrl.title_sm
        .show_phase_immediately(TitlePhase::TestRoomsSelect);
    assert_eq!(ctrl.handle_nav(MenuNavAction::Cancel), MenuSoundCue::Cancel);
    assert_eq!(ctrl.title_sm.phase, TitlePhase::MainMenu);

    let _ = std::fs::remove_file(&cfg_path);
}
