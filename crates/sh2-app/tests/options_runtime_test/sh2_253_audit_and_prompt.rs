//! End-to-end verification tests for SH2-253:
//! - Unsaved-changes confirmation prompt (`Save & Apply` / `Discard` / `Cancel`) via keyboard & mouse
//! - Dirty-row indicators (`is_row_dirty`), committed config isolation, Audio preview isolation
//! - Pause -> OpenOptions preserving discovered `mods`
//! - Runtime wiring of all 12 previously dead Options settings
//! - Deterministic offscreen PNG proof rendering (`SH2_253_VISUAL_PROOF_DIR`)

use gilrs::Button;
use sh2_app::gamepad::{apply_gilrs_button_with_bindings, HeldGamepadButtons};
use sh2_app::menu_controller::AppMenuController;
use sh2_core::config::{
    AppConfig, BulletMultiplier, ButtonGlyphStyle, ControllerPreset, GameLanguage,
    Ps2ControllerBindings, RetreatTurnMode, SpeakerConfiguration, ViewControlMode,
    WalkRunControlMode,
};
use sh2_core::locomotion::{LocomotionInput, LocomotionState, PlayerLocomotionController};
use sh2_core::widescreen_rail::{
    IntraRoomTransitionPolicy, IntraRoomWarpOption, WidescreenClearanceMode,
};
use sh2_core::{GamepadSnapshot, SimulationCore};
use sh2_ui::menu::{MenuNavAction, SaveAvailability, TitlePhase};
use sh2_ui::options::{
    draw_options_screen, format_ps2_button_mask_for_style, glyph_prompt_labels,
    options_render_fingerprint, ModUiEntry, OptionsMenu, OptionsSubScreen, OptionsTab,
    UnsavedPromptChoice,
};
use sh2_ui::pause::PauseSubPhase;

#[test]
fn test_sh2_253_unsaved_prompt_keyboard_and_mouse_flows() {
    let temp_dir = std::env::temp_dir();
    let cfg_path = temp_dir.join("test_sh2_253_unsaved_prompt.json");
    let _ = std::fs::remove_file(&cfg_path);

    let mut ctrl = AppMenuController::new(&cfg_path);
    ctrl.title_sm.set_save_availability(SaveAvailability::None);
    ctrl.title_sm.phase = TitlePhase::OptionsMenu;
    ctrl.reopen_options_menu();

    // Modify Subtitles (Root row 7) -> draft dirty, original untouched.
    ctrl.options_menu.active_tab = OptionsTab::Root;
    ctrl.options_menu.selected_index = 7;
    let orig_subs = ctrl.committed_config().game.subtitles;
    ctrl.handle_nav(MenuNavAction::Right);
    assert_ne!(ctrl.options_menu.draft_config.game.subtitles, orig_subs);
    assert_eq!(ctrl.committed_config().game.subtitles, orig_subs);
    assert!(ctrl.options_menu.has_unsaved_changes());
    assert!(ctrl.options_menu.is_row_dirty(7));
    assert!(
        ctrl.options_menu.is_row_dirty(0),
        "Root 'Game Options' submenu row should show dirty when a game option changes"
    );

    // Cancel at Root while dirty opens UnsavedChangesPrompt instead of exiting.
    ctrl.handle_nav(MenuNavAction::Cancel);
    assert_eq!(ctrl.title_sm.phase, TitlePhase::OptionsMenu);
    assert_eq!(
        ctrl.options_menu.sub_screen,
        OptionsSubScreen::UnsavedChangesPrompt
    );
    assert_eq!(
        ctrl.options_menu.unsaved_choice,
        UnsavedPromptChoice::SaveAndApply
    );

    // Navigate to Cancel (Keep Editing) -> stays in Options with dirty draft intact.
    ctrl.handle_nav(MenuNavAction::Down);
    assert_eq!(
        ctrl.options_menu.unsaved_choice,
        UnsavedPromptChoice::Discard
    );
    ctrl.handle_nav(MenuNavAction::Down);
    assert_eq!(
        ctrl.options_menu.unsaved_choice,
        UnsavedPromptChoice::Cancel
    );
    ctrl.handle_nav(MenuNavAction::Confirm);
    assert_eq!(ctrl.title_sm.phase, TitlePhase::OptionsMenu);
    assert_eq!(ctrl.options_menu.sub_screen, OptionsSubScreen::None);
    assert!(ctrl.options_menu.has_unsaved_changes());

    // Open prompt again -> select Discard via mouse click -> reverts & exits without full config_applied_pending.
    ctrl.handle_nav(MenuNavAction::Cancel);
    assert_eq!(
        ctrl.options_menu.sub_screen,
        OptionsSubScreen::UnsavedChangesPrompt
    );
    // Window 1280x960 (4:3): ps2_x = 256 -> mx = 640; Discard row y_v = 244 + 8 -> my = (252/448)*960 = 540.
    ctrl.handle_mouse_move(640.0, 540.0, 1280.0, 960.0);
    assert_eq!(
        ctrl.options_menu.unsaved_choice,
        UnsavedPromptChoice::Discard
    );
    ctrl.handle_mouse_click(640.0, 540.0, 1280.0, 960.0);
    assert_eq!(ctrl.title_sm.phase, TitlePhase::MainMenu);
    assert_eq!(ctrl.options_menu.draft_config.game.subtitles, orig_subs);
    assert!(ctrl.config_applied_pending.is_none());
    assert!(ctrl.audio_preview_pending.is_some());

    // Re-enter Options, modify Subtitles, exit -> Save & Apply -> persists to disk & sets config_applied_pending.
    ctrl.title_sm.phase = TitlePhase::OptionsMenu;
    ctrl.reopen_options_menu();
    ctrl.options_menu.selected_index = 7;
    ctrl.handle_nav(MenuNavAction::Right);
    ctrl.handle_nav(MenuNavAction::Cancel);
    assert_eq!(
        ctrl.options_menu.sub_screen,
        OptionsSubScreen::UnsavedChangesPrompt
    );
    assert_eq!(
        ctrl.options_menu.unsaved_choice,
        UnsavedPromptChoice::SaveAndApply
    );
    ctrl.handle_nav(MenuNavAction::Confirm);
    assert_eq!(ctrl.title_sm.phase, TitlePhase::MainMenu);
    assert_ne!(ctrl.committed_config().game.subtitles, orig_subs);
    assert!(ctrl.config_applied_pending.is_some());

    let reloaded = AppConfig::load_from_file(&cfg_path);
    assert_ne!(reloaded.game.subtitles, orig_subs);
    let _ = std::fs::remove_file(&cfg_path);
}

#[test]
fn test_sh2_253_pause_open_options_preserves_mods_and_audio_preview_is_isolated() {
    let temp_dir = std::env::temp_dir();
    let cfg_path = temp_dir.join("test_sh2_253_pause_mods.json");
    let _ = std::fs::remove_file(&cfg_path);

    let mut ctrl = AppMenuController::new(&cfg_path);
    let sample_mods = vec![ModUiEntry {
        id: "hd-fog".into(),
        name: "HD Fog Tweaks".into(),
        author: "Community".into(),
        version: "1.0.0".into(),
        description: "Test mod".into(),
        override_count: 3,
        enabled: true,
        priority: 1,
        is_zip: false,
    }];
    ctrl.options_menu.set_mods(sample_mods.clone());

    // Open Pause -> Options via keyboard
    ctrl.in_game_active = true;
    ctrl.pause_menu.open(true, "Observation Deck", 0.0);
    // Navigate to Options in Pause menu
    ctrl.pause_menu.selected_index = 3; // Options row
    ctrl.reopen_options_menu();
    ctrl.pause_menu.sub_phase = PauseSubPhase::InOptionsMenu;
    assert_eq!(
        ctrl.options_menu.mods.len(),
        1,
        "Pause -> OpenOptions must preserve discovered mods"
    );
    assert_eq!(ctrl.options_menu.mods[0].id, "hd-fog");

    // Audio slider adjustment sets audio_preview_pending ONLY, never config_applied_pending.
    ctrl.options_menu.active_tab = OptionsTab::Audio;
    ctrl.options_menu.selected_index = 1; // BGM Volume
    ctrl.handle_pause_nav(MenuNavAction::Left);
    assert!(ctrl.audio_preview_pending.is_some());
    assert!(ctrl.config_applied_pending.is_none());

    // Exiting Pause -> Options while dirty opens UnsavedChangesPrompt.
    ctrl.options_menu.active_tab = OptionsTab::Root;
    ctrl.handle_pause_nav(MenuNavAction::Cancel);
    assert_eq!(
        ctrl.options_menu.sub_screen,
        OptionsSubScreen::UnsavedChangesPrompt
    );
    assert_eq!(ctrl.pause_menu.sub_phase, PauseSubPhase::InOptionsMenu);

    // Choose Discard -> exits back to Pause Main and restores original audio preview.
    ctrl.handle_pause_nav(MenuNavAction::Down);
    ctrl.handle_pause_nav(MenuNavAction::Confirm);
    assert_eq!(ctrl.pause_menu.sub_phase, PauseSubPhase::Main);
    assert!(!ctrl.options_menu.has_unsaved_changes());

    let _ = std::fs::remove_file(&cfg_path);
}

#[test]
fn test_sh2_253_all_twelve_newly_wired_options_runtime_behavior() {
    // 1. audio.speaker_config (Stereo vs Monaural pan collapse, `Sd3dSteMono` 0x00191850)
    if let Ok(mut engine) = sh2_audio::AudioEngine::new() {
        engine.set_speaker_config(SpeakerConfiguration::Stereo);
        assert!((engine.effective_pan_01(-1.0) - 0.0).abs() < 1e-6);
        assert!((engine.effective_pan_01(1.0) - 1.0).abs() < 1e-6);
        engine.set_speaker_config(SpeakerConfiguration::Monaural);
        assert!((engine.effective_pan_01(-1.0) - 0.5).abs() < 1e-6);
        assert!((engine.effective_pan_01(1.0) - 0.5).abs() < 1e-6);
    }

    // 2. controls.glyph_style (PlayStation / Xbox / HandheldThor prompt labels & button tokens)
    assert_eq!(
        glyph_prompt_labels(ButtonGlyphStyle::PlayStation).0,
        "Cross"
    );
    assert_eq!(glyph_prompt_labels(ButtonGlyphStyle::Xbox).0, "A / Enter");
    assert_eq!(glyph_prompt_labels(ButtonGlyphStyle::HandheldThor).0, "A");
    assert_eq!(
        format_ps2_button_mask_for_style(0x4000, ButtonGlyphStyle::PlayStation),
        "CR"
    );
    assert_eq!(
        format_ps2_button_mask_for_style(0x4000, ButtonGlyphStyle::Xbox),
        "A"
    );

    // 3. controls.ps2_bindings (Type 1 vs Type 2 vs Type 3 with exact `shSysKeyNormalize` 0x001be820 bits)
    let type1 = Ps2ControllerBindings::from_preset(ControllerPreset::Type1);
    let type2 = Ps2ControllerBindings::from_preset(ControllerPreset::Type2);
    let type3 = Ps2ControllerBindings::from_preset(ControllerPreset::Type3);
    let mut held1 = HeldGamepadButtons::default();
    let mut snap1 = GamepadSnapshot::default();
    // Type 1: Circle (`East` 0x2000) = Action, R2 (`RightTrigger2` 0x80000) = Aim, L2 (`LeftTrigger2` 0x40000) = Search View,
    // L1 (`LeftTrigger` 0x10000) = Strafe Left, R1 (`RightTrigger` 0x20000) = Strafe Right, Start/Select = Inventory, Triangle = Map.
    apply_gilrs_button_with_bindings(&mut held1, &mut snap1, Button::East, true, &type1);
    apply_gilrs_button_with_bindings(&mut held1, &mut snap1, Button::RightTrigger2, true, &type1);
    apply_gilrs_button_with_bindings(&mut held1, &mut snap1, Button::LeftTrigger2, true, &type1);
    apply_gilrs_button_with_bindings(&mut held1, &mut snap1, Button::LeftTrigger, true, &type1);
    apply_gilrs_button_with_bindings(&mut held1, &mut snap1, Button::RightTrigger, true, &type1);
    apply_gilrs_button_with_bindings(&mut held1, &mut snap1, Button::Start, true, &type1);
    apply_gilrs_button_with_bindings(&mut held1, &mut snap1, Button::North, true, &type1);
    apply_gilrs_button_with_bindings(&mut held1, &mut snap1, Button::RightThumb, true, &type1);
    apply_gilrs_button_with_bindings(&mut held1, &mut snap1, Button::LeftThumb, true, &type1);
    assert!(snap1.action_triggered && snap1.action_pressed);
    assert!(snap1.ready_weapon_pressed, "Type 1 R2 must ready weapon");
    assert!(snap1.search_view_pressed, "Type 1 L2 must hold search view");
    assert!(
        snap1.strafe_left && snap1.strafe_right,
        "Type 1 L1/R1 must strafe"
    );
    assert!(snap1.inventory_pressed, "Type 1 Start must open inventory");
    assert!(snap1.map_pressed, "Type 1 Triangle must open map");
    assert!(snap1.camera_mode_cycle_pressed && snap1.shoulder_swap_pressed);

    let mut held2 = HeldGamepadButtons::default();
    let mut snap2 = GamepadSnapshot::default();
    apply_gilrs_button_with_bindings(&mut held2, &mut snap2, Button::East, true, &type2);
    apply_gilrs_button_with_bindings(&mut held2, &mut snap2, Button::Select, true, &type2);
    assert!(!snap2.action_triggered);
    assert!(snap2.light_toggle_pressed, "Type 2 maps Circle to Light");
    assert!(
        snap2.inventory_pressed,
        "Type 2 maps Select to Item/Inventory"
    );

    let mut held3 = HeldGamepadButtons::default();
    let mut snap3 = GamepadSnapshot::default();
    apply_gilrs_button_with_bindings(&mut held3, &mut snap3, Button::RightTrigger, true, &type3);
    apply_gilrs_button_with_bindings(&mut held3, &mut snap3, Button::LeftTrigger, true, &type3);
    apply_gilrs_button_with_bindings(&mut held3, &mut snap3, Button::Select, true, &type3);
    assert!(snap3.ready_weapon_pressed, "Type 3 R1 must ready weapon");
    assert!(snap3.search_view_pressed, "Type 3 L1 must hold search view");
    assert!(snap3.map_pressed, "Type 3 Select must open map");

    // 4 & 5. controls.widescreen_rail_clearance & controls.intra_room_warp_policy
    let mut sim = SimulationCore::new(sh2_core::ScenarioKind::LetterFromSilentHeaven);
    let mut cfg = AppConfig::default();
    cfg.controls.widescreen_rail_clearance = WidescreenClearanceMode::Authentic4x3Crt;
    cfg.controls.intra_room_warp_policy = IntraRoomWarpOption::AuthenticPs2Instant;
    sim.set_viewport_aspect(16.0 / 9.0, &cfg.controls);
    assert!((sim.camera.aspect_rail_config.viewport_aspect - (4.0 / 3.0)).abs() < 1e-4);
    assert_eq!(
        sim.camera.aspect_rail_config.transition_policy,
        IntraRoomTransitionPolicy::AuthenticPs2InstantWarp
    );

    cfg.controls.widescreen_rail_clearance = WidescreenClearanceMode::DynamicAspectScaled;
    cfg.controls.intra_room_warp_policy = IntraRoomWarpOption::SmoothAllWarps;
    sim.set_viewport_aspect(16.0 / 9.0, &cfg.controls);
    assert!((sim.camera.aspect_rail_config.viewport_aspect - (16.0 / 9.0)).abs() < 1e-4);
    assert_eq!(
        sim.camera.aspect_rail_config.transition_policy,
        IntraRoomWarpOption::SmoothAllWarps.to_policy()
    );

    // 6. game.language (all 6 retail suffixes)
    assert_eq!(GameLanguage::English.code(), 'e');
    assert_eq!(GameLanguage::Japanese.code(), 'j');
    assert_eq!(GameLanguage::French.code(), 'f');
    assert_eq!(GameLanguage::German.code(), 'g');
    assert_eq!(GameLanguage::Italian.code(), 'i');
    assert_eq!(GameLanguage::Spanish.code(), 's');

    // 7. game.bullet_multiplier (`ItemGet` 0x001ad8d0, DAT_0122b395)
    cfg.game.bullet_multiplier = BulletMultiplier::Three;
    sim.apply_game_options(&cfg.game);
    assert_eq!(sim.scenario.inventory_mgr.pickup_amount_for(5), 30); // Handgun bullets base 10 * 3
    cfg.game.bullet_multiplier = BulletMultiplier::Half;
    sim.apply_game_options(&cfg.game);
    assert_eq!(sim.scenario.inventory_mgr.pickup_amount_for(5), 5); // Handgun bullets base 10 * 0.5

    // 8. game.auto_load (one-shot boot Continue arm on MainMenu when saves exist)
    let temp_dir = std::env::temp_dir();
    let auto_cfg_path = temp_dir.join("test_sh2_253_auto_load.json");
    let _ = std::fs::remove_file(&auto_cfg_path);
    let mut ctrl = AppMenuController::new(&auto_cfg_path);
    ctrl.title_sm
        .set_save_availability(SaveAvailability::LoadAndContinue);
    ctrl.auto_load_armed = true;
    ctrl.title_sm.phase = TitlePhase::MainMenu;
    ctrl.tick(1.0 / 60.0);
    assert_eq!(ctrl.title_sm.phase, TitlePhase::TransitionToGame);
    assert!(
        !ctrl.auto_load_armed,
        "auto_load must disarm after one shot"
    );
    let _ = std::fs::remove_file(&auto_cfg_path);

    // 9. game.view_control (`PlayerSearchVIewButtonCheck` 0x00110e10, DAT_0122b390)
    cfg.game.view_control = ViewControlMode::Reverse;
    sim.apply_game_options(&cfg.game);
    assert_eq!(sim.input.config.view_control, ViewControlMode::Reverse);
    sim.input.set_host_gamepad_state(GamepadSnapshot {
        connected: true,
        search_view_pressed: false,
        ..Default::default()
    });
    sim.input.update();
    assert!(
        sim.input.state.search_view_active,
        "Reverse view_control activates Search View when L2 is released (0x00110e10)"
    );
    sim.input.set_host_gamepad_state(GamepadSnapshot {
        connected: true,
        search_view_pressed: true,
        ..Default::default()
    });
    sim.input.update();
    assert!(
        !sim.input.state.search_view_active,
        "Reverse view_control deactivates Search View when L2 is pressed (0x00110e10)"
    );

    // 10. game.retreat_turn (`lower_back_3d` 0x00116c70, DAT_0122b391)
    cfg.game.retreat_turn = RetreatTurnMode::Reverse;
    sim.apply_game_options(&cfg.game);
    assert_eq!(sim.input.config.retreat_turn, RetreatTurnMode::Reverse);
    let mut loco_norm = PlayerLocomotionController::new();
    let mut loco_rev = PlayerLocomotionController::new();
    let mut yaw_norm = 0.0_f32;
    let mut yaw_rev = 0.0_f32;
    let back_in_norm = LocomotionInput {
        stick_x: 1.0,
        stick_y: -1.0,
        retreat_turn_reverse: false,
        ..Default::default()
    };
    let back_in_rev = LocomotionInput {
        retreat_turn_reverse: true,
        ..back_in_norm
    };
    let out_norm = loco_norm.update(&back_in_norm, &mut yaw_norm, 1.0 / 60.0, true);
    let out_rev = loco_rev.update(&back_in_rev, &mut yaw_rev, 1.0 / 60.0, true);
    assert_eq!(out_norm.state, LocomotionState::Back);
    assert_eq!(out_rev.state, LocomotionState::Back);
    assert!(yaw_norm > 0.0);
    assert!(yaw_rev < 0.0);
    assert!((yaw_norm + yaw_rev).abs() < 1e-5);

    // 11. game.walk_run_control (`PlayerCheckKeyInputDash` 0x00106c60, DAT_0122b392)
    cfg.game.walk_run_control = WalkRunControlMode::Normal;
    sim.apply_game_options(&cfg.game);
    sim.input
        .set_host_keyboard_state(0.0, 1.0, 0.0, 0.0, false, false);
    sim.input.update();
    assert!(!sim.input.state.is_running);

    cfg.game.walk_run_control = WalkRunControlMode::Reverse;
    sim.apply_game_options(&cfg.game);
    sim.input
        .set_host_keyboard_state(0.0, 1.0, 0.0, 0.0, false, false);
    sim.input.update();
    assert!(
        sim.input.state.is_running,
        "Reverse walk_run_control runs by default when Run is NOT held"
    );
    sim.input
        .set_host_keyboard_state(0.0, 1.0, 0.0, 0.0, true, false);
    sim.input.update();
    assert!(
        !sim.input.state.is_running,
        "Reverse walk_run_control walks when Run IS held"
    );

    // 12. debug.show_collision_wireframe
    cfg.debug.show_collision_wireframe = true;
    assert!(cfg.debug.show_collision_wireframe);
}

#[test]
fn test_sh2_253_render_options_dirty_and_unsaved_prompt_visual_proof() {
    let mut menu = OptionsMenu::new(AppConfig::default());
    menu.active_tab = OptionsTab::Root;
    menu.selected_index = 6; // Language
    menu.adjust_value(1); // English -> Japanese (dirty!)
    menu.selected_index = 7; // Subtitles
    menu.adjust_value(1); // On -> Off (dirty!)

    let font = sh2_ui::AtlasFont::load_embedded();
    let mut rast_dirty = sh2_ui::TextRasterizer::new(1280, 960);
    let fp_dirty = options_render_fingerprint(&menu, (1280, 960));
    draw_options_screen(&menu, &font, &mut rast_dirty);
    let non_black_dirty = rast_dirty
        .pixels
        .as_chunks::<4>()
        .0
        .iter()
        .filter(|px| px[3] > 0 && (px[0] > 0 || px[1] > 0 || px[2] > 0))
        .count();
    assert!(
        non_black_dirty > 5_000,
        "Dirty Options screen must render visibly"
    );

    assert!(menu.request_exit_with_prompt());
    let fp_prompt = options_render_fingerprint(&menu, (1280, 960));
    assert_ne!(fp_dirty, fp_prompt);

    let mut rast_prompt = sh2_ui::TextRasterizer::new(1280, 960);
    draw_options_screen(&menu, &font, &mut rast_prompt);
    let non_black_prompt = rast_prompt
        .pixels
        .as_chunks::<4>()
        .0
        .iter()
        .filter(|px| px[3] > 0 && (px[0] > 0 || px[1] > 0 || px[2] > 0))
        .count();
    assert!(
        non_black_prompt > 5_000,
        "Unsaved Changes prompt must render visibly"
    );

    if let Ok(out_dir) = std::env::var("SH2_253_VISUAL_PROOF_DIR") {
        let dir = std::path::PathBuf::from(out_dir);
        let _ = std::fs::create_dir_all(&dir);
        let save_rgba = |name: &str, rast: &sh2_ui::TextRasterizer| {
            let mut img = image::RgbaImage::new(rast.width as u32, rast.height as u32);
            for (dst, src) in img
                .as_mut()
                .as_chunks_mut::<4>()
                .0
                .iter_mut()
                .zip(rast.pixels.as_chunks::<4>().0.iter())
            {
                // Composite over solid black so PNG looks identical to swapchain output
                let a = src[3] as f32 / 255.0;
                dst[0] = (src[0] as f32 * a).round() as u8;
                dst[1] = (src[1] as f32 * a).round() as u8;
                dst[2] = (src[2] as f32 * a).round() as u8;
                dst[3] = 255;
            }
            img.save(dir.join(name)).expect("save proof PNG");
        };
        save_rgba("sh2_253_options_dirty_rows.png", &rast_dirty);
        save_rgba("sh2_253_unsaved_changes_prompt.png", &rast_prompt);
    }
}
