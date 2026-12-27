use sh2_app::menu_controller::AppMenuController;
use sh2_core::config::AppConfig;
use sh2_ui::menu::{MenuNavAction, MenuSoundCue, TitlePhase};
use sh2_ui::options::OptionsTab;
use std::fs;

#[test]
fn test_sh2_93_options_controls_sync_and_live_camera_wiring() {
    use sh2_core::config::{CameraCyclePreset, GameplayCameraMode, OtsShoulderSide, ReticleMode};
    use sh2_core::modern_camera::{OtsReticleState, PlayerMeshVisibility};
    use sh2_core::scenario::ScenarioKind;
    use sh2_core::SimulationCore;

    let test_dir = std::env::temp_dir().join("sh2_93_options_camera_wiring_test");
    let _ = fs::remove_dir_all(&test_dir);
    fs::create_dir_all(&test_dir).unwrap();
    let cfg_path = test_dir.join("camera_config.json");

    let mut controller = AppMenuController::new(&cfg_path);
    let mut sim_core = SimulationCore::new(ScenarioKind::LetterFromSilentHeaven);
    sim_core.apply_control_options(&controller.options_menu.original_config.controls);
    assert_eq!(
        sim_core.active_camera_mode(),
        GameplayCameraMode::ClassicPs2Rail
    );

    // Navigate Options -> Controls (rows 5..=10 are SH2-93 modern camera settings)
    controller.title_sm.phase = TitlePhase::OptionsMenu;
    controller.options_menu.active_tab = OptionsTab::Controls;

    // Row 5: Default Camera -> Over-the-Shoulder 3D
    controller.options_menu.selected_index = 5;
    controller.handle_nav(MenuNavAction::Right);
    // Row 6: R3 Cycle Preset -> OTS / FPS Only (`Right` x3 from `AllThree`)
    controller.options_menu.selected_index = 6;
    controller.handle_nav(MenuNavAction::Right);
    controller.handle_nav(MenuNavAction::Right);
    controller.handle_nav(MenuNavAction::Right);
    // Row 7: OTS Shoulder -> Left Shoulder
    controller.options_menu.selected_index = 7;
    controller.handle_nav(MenuNavAction::Right);
    // Row 8: Aiming Reticle -> defaults to Off (`SH2-236`), `Right` x2 -> AimOnly -> Subtle Always
    assert_eq!(
        controller.options_menu.draft_config.controls.ots_reticle,
        ReticleMode::Off
    );
    controller.options_menu.selected_index = 8;
    controller.handle_nav(MenuNavAction::Right);
    controller.handle_nav(MenuNavAction::Right);
    // Row 9: First-Person FOV -> 85° (`Right` x2 from 75°)
    controller.options_menu.selected_index = 9;
    controller.handle_nav(MenuNavAction::Right);
    controller.handle_nav(MenuNavAction::Right);
    // Row 10: First-Person Sway -> OFF (`Right` x1 from ON)
    controller.options_menu.selected_index = 10;
    controller.handle_nav(MenuNavAction::Right);

    // Commit via Confirm -> produces `config_applied_pending` just like Pause/Title menu in `sh2-app`
    assert_eq!(
        controller.handle_nav(MenuNavAction::Confirm),
        MenuSoundCue::Confirm
    );
    let committed = controller
        .config_applied_pending
        .take()
        .expect("Committed Options must populate config_applied_pending");
    assert_eq!(
        committed.controls.default_camera_mode,
        GameplayCameraMode::OverTheShoulder
    );
    assert_eq!(
        committed.controls.camera_cycle_preset,
        CameraCyclePreset::OtsAndFirstPerson
    );
    assert_eq!(committed.controls.ots_shoulder, OtsShoulderSide::Left);
    assert_eq!(committed.controls.ots_reticle, ReticleMode::AlwaysSubtle);
    assert_eq!(committed.controls.first_person_fov_deg, 85);
    assert!(!committed.controls.first_person_head_bob);

    // Apply to `SimulationCore` and step crossfade
    sim_core.apply_control_options(&committed.controls);
    for _ in 0..20 {
        sim_core.tick();
    }
    assert_eq!(
        sim_core.active_camera_mode(),
        GameplayCameraMode::OverTheShoulder
    );
    assert_eq!(
        sim_core.modern_camera.ots.shoulder_side,
        OtsShoulderSide::Left
    );
    assert!(matches!(
        sim_core.active_reticle_state(),
        OtsReticleState::SubtleDot { .. }
    ));

    // Press `V` (`press_camera_mode_cycle`) with `OtsAndFirstPerson` preset -> enters `FirstPerson` at 85° FOV!
    sim_core.input.press_camera_mode_cycle();
    for _ in 0..22 {
        sim_core.tick();
    }
    assert_eq!(
        sim_core.active_camera_mode(),
        GameplayCameraMode::FirstPerson
    );
    assert_eq!(
        sim_core.player_mesh_visibility(),
        PlayerMeshVisibility::HideHeadOnly
    );
    assert!((sim_core.active_fov_y(1.0).to_degrees() - 85.0).abs() < 0.25);
    assert!((sim_core.active_near_clip(1.0) - 8.0).abs() < 1e-3);

    let _ = fs::remove_dir_all(&test_dir);
}

#[test]
fn test_sh2_84_binaural_hrtf_options_toggle_and_persistence() {
    use sh2_core::config::SpatialAudioMode;

    let test_dir = std::env::temp_dir().join("sh2_84_binaural_hrtf_options_test");
    let _ = fs::remove_dir_all(&test_dir);
    fs::create_dir_all(&test_dir).unwrap();
    let cfg_path = test_dir.join("hrtf_config.json");

    let mut controller = AppMenuController::new(&cfg_path);
    controller.title_sm.phase = TitlePhase::OptionsMenu;
    controller.options_menu.selected_index = 2;
    controller.handle_nav(MenuNavAction::Confirm); // Enter Audio Options submenu
    assert_eq!(controller.options_menu.active_tab, OptionsTab::Audio);

    // Row 6: 3D Spatial Audio defaults to Classic PS2 Stereo
    controller.options_menu.selected_index = 6;
    let (label, val0) = controller.options_menu.item_display(6).unwrap();
    assert_eq!(label, "3D Spatial Audio");
    assert_eq!(val0, "Classic PS2 Stereo");
    assert_eq!(
        controller
            .options_menu
            .draft_config
            .audio
            .spatial_audio_mode,
        SpatialAudioMode::ClassicPs2Stereo
    );

    // Toggle Right -> Binaural HRTF (3D Headphones), live-previewing via `config_applied_pending`
    controller.handle_nav(MenuNavAction::Right);
    assert_eq!(
        controller
            .options_menu
            .draft_config
            .audio
            .spatial_audio_mode,
        SpatialAudioMode::BinauralHrtf
    );
    assert_eq!(
        controller.options_menu.item_display(6).unwrap().1,
        "Binaural HRTF (3D Headphones)"
    );
    assert!(
        controller.config_applied_pending.is_none(),
        "Audio tab live preview must NOT trigger full engine config apply (SH2-253)"
    );
    assert_eq!(
        controller
            .audio_preview_pending
            .as_ref()
            .unwrap()
            .spatial_audio_mode,
        SpatialAudioMode::BinauralHrtf
    );

    // Row 7: Wall Occlusion defaults to OFF (Original PS2) for strict 1:1 vanilla parity, toggles to ON (.cld Raycast)
    controller.options_menu.selected_index = 7;
    let (occ_label, occ_val0) = controller.options_menu.item_display(7).unwrap();
    assert_eq!(occ_label, "Wall Occlusion");
    assert_eq!(occ_val0, "OFF (Original PS2)");
    assert!(
        !controller
            .options_menu
            .draft_config
            .audio
            .enable_acoustic_occlusion
    );
    controller.handle_nav(MenuNavAction::Right);
    assert!(
        controller
            .options_menu
            .draft_config
            .audio
            .enable_acoustic_occlusion
    );
    assert_eq!(
        controller.options_menu.item_display(7).unwrap().1,
        "ON (.cld Raycast)"
    );
    assert!(
        controller.config_applied_pending.is_none(),
        "Audio tab live preview must NOT trigger full engine config apply (SH2-253)"
    );
    assert!(
        controller
            .audio_preview_pending
            .as_ref()
            .unwrap()
            .enable_acoustic_occlusion
    );

    // Commit and verify JSON persistence roundtrip for both Binaural HRTF and Wall Occlusion
    assert_eq!(
        controller.handle_nav(MenuNavAction::Confirm),
        MenuSoundCue::Confirm
    );
    let reloaded = AppConfig::load_from_file(&cfg_path);
    assert_eq!(
        reloaded.audio.spatial_audio_mode,
        SpatialAudioMode::BinauralHrtf
    );
    assert!(reloaded.audio.enable_acoustic_occlusion);

    // Toggle Left on Row 7 -> OFF (Original PS2) and Row 6 -> Classic PS2 Stereo
    controller.handle_nav(MenuNavAction::Left);
    assert!(
        !controller
            .options_menu
            .draft_config
            .audio
            .enable_acoustic_occlusion
    );
    controller.options_menu.selected_index = 6;
    controller.handle_nav(MenuNavAction::Left);
    assert_eq!(
        controller
            .options_menu
            .draft_config
            .audio
            .spatial_audio_mode,
        SpatialAudioMode::ClassicPs2Stereo
    );

    let _ = fs::remove_dir_all(&test_dir);
}

#[test]
fn test_sh2_136_aces_tonemapping_options_toggle_and_persistence() {
    use sh2_core::config::EnhancedPreset;

    let test_dir = std::env::temp_dir().join("sh2_136_aces_tonemapping_options_test");
    let _ = fs::remove_dir_all(&test_dir);
    fs::create_dir_all(&test_dir).unwrap();
    let cfg_path = test_dir.join("aces_config.json");

    let mut controller = AppMenuController::new(&cfg_path);
    controller.title_sm.phase = TitlePhase::OptionsMenu;
    assert_eq!(controller.options_menu.active_tab, OptionsTab::Root);
    controller.options_menu.selected_index = 1;
    controller.handle_nav(MenuNavAction::Confirm); // Enter Advanced Options submenu
    assert_eq!(controller.options_menu.active_tab, OptionsTab::Video);

    // Row 12 in Video tab is ACES Tonemapping (default OFF for 1:1 PS2/SH2:EE baseline, SH2-154)
    controller.options_menu.selected_index = 12;
    let (label, val0) = controller.options_menu.item_display(12).unwrap();
    assert_eq!(label, "ACES Tonemapping");
    assert_eq!(val0, "OFF (PS2 Linear)");
    assert!(!controller.options_menu.draft_config.video.aces_tonemapping);

    // Toggle ON -> Filmic HDR, commit & verify JSON roundtrip
    controller.handle_nav(MenuNavAction::Right);
    assert!(controller.options_menu.draft_config.video.aces_tonemapping);
    assert_eq!(
        controller.options_menu.item_display(12).unwrap().1,
        "ON (Filmic HDR)"
    );
    assert_eq!(
        controller.handle_nav(MenuNavAction::Confirm),
        MenuSoundCue::Confirm
    );
    let reloaded = AppConfig::load_from_file(&cfg_path);
    assert!(reloaded.video.aces_tonemapping);

    // Verify Enhanced tab row 11 toggles the same field and respects version presets
    controller.options_menu.active_tab = OptionsTab::Enhanced;
    controller.options_menu.selected_index = 0;
    controller
        .options_menu
        .draft_config
        .apply_enhanced_preset(EnhancedPreset::Ps2Authentic);
    assert!(!controller.options_menu.draft_config.video.aces_tonemapping);
    controller
        .options_menu
        .draft_config
        .apply_enhanced_preset(EnhancedPreset::Sh2ee);
    assert!(!controller.options_menu.draft_config.video.aces_tonemapping);
    controller
        .options_menu
        .draft_config
        .apply_enhanced_preset(EnhancedPreset::NativeEnhanced);
    assert!(!controller.options_menu.draft_config.video.aces_tonemapping);

    controller.options_menu.selected_index = 11;
    assert_eq!(
        controller.options_menu.item_display(11).unwrap().0,
        "ACES Tonemapping"
    );
    controller.handle_nav(MenuNavAction::Right);
    assert!(controller.options_menu.draft_config.video.aces_tonemapping);

    let _ = fs::remove_dir_all(&test_dir);
}

#[test]
fn test_sh2_236_low_health_red_cross_toggle_presets_and_persistence() {
    use sh2_core::config::EnhancedPreset;

    let test_dir = std::env::temp_dir().join("sh2_236_red_cross_options_test");
    let _ = fs::remove_dir_all(&test_dir);
    fs::create_dir_all(&test_dir).unwrap();
    let config_path = test_dir.join("sh2_config.json");
    let mut controller = AppMenuController::new(&config_path);

    // Default is false (strict 1:1 PS2 parity)
    assert!(
        !controller
            .options_menu
            .draft_config
            .game
            .show_low_health_cross
    );

    // Enhanced presets: Ps2Authentic = false, Sh2ee = true, NativeEnhanced = true
    controller
        .options_menu
        .draft_config
        .apply_enhanced_preset(EnhancedPreset::Ps2Authentic);
    assert!(
        !controller
            .options_menu
            .draft_config
            .game
            .show_low_health_cross
    );
    assert_eq!(
        controller
            .options_menu
            .draft_config
            .detect_enhanced_preset(),
        EnhancedPreset::Ps2Authentic
    );

    controller
        .options_menu
        .draft_config
        .apply_enhanced_preset(EnhancedPreset::Sh2ee);
    assert!(
        controller
            .options_menu
            .draft_config
            .game
            .show_low_health_cross
    );
    assert_eq!(
        controller
            .options_menu
            .draft_config
            .detect_enhanced_preset(),
        EnhancedPreset::Sh2ee
    );

    controller
        .options_menu
        .draft_config
        .apply_enhanced_preset(EnhancedPreset::NativeEnhanced);
    assert!(
        controller
            .options_menu
            .draft_config
            .game
            .show_low_health_cross
    );
    assert_eq!(
        controller
            .options_menu
            .draft_config
            .detect_enhanced_preset(),
        EnhancedPreset::NativeEnhanced
    );

    // Open Game tab and toggle row 13 ("Low-Health Red Cross")
    controller.title_sm.phase = TitlePhase::OptionsMenu;
    controller.options_menu.active_tab = OptionsTab::Game;
    controller.options_menu.selected_index = 12;
    let (label, val) = controller.options_menu.item_display(12).unwrap();
    assert_eq!(label, "Low-Health Red Cross");
    assert_eq!(val, "ON (PC)");

    controller.handle_nav(MenuNavAction::Right);
    assert!(
        !controller
            .options_menu
            .draft_config
            .game
            .show_low_health_cross
    );
    assert_eq!(
        controller.options_menu.item_display(12).unwrap().1,
        "OFF (PS2)"
    );

    // Confirm persists to disk and reloads cleanly
    assert_eq!(
        controller.handle_nav(MenuNavAction::Confirm),
        MenuSoundCue::Confirm
    );
    let reloaded = AppConfig::load_from_file(&config_path);
    assert!(!reloaded.game.show_low_health_cross);

    let _ = fs::remove_dir_all(&test_dir);
}
