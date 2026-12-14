use super::*;
use sh2_core::config::{LoadingScreenStyle, WorldTextureQuality};
use sh2_ui::{options::OptionsTab, LoadingScreenMode};

#[test]
fn test_tick_with_loading_honors_all_loading_screen_styles() {
    let temp_dir = std::env::temp_dir();
    let cfg_path = temp_dir.join("test_sh2_76_loading_style_config.json");
    let _ = std::fs::remove_file(&cfg_path);

    let mut controller = AppMenuController::new(&cfg_path);

    let mut run_one = |style: LoadingScreenStyle, tex: WorldTextureQuality| {
        controller.in_game_active = false;
        controller.title_sm.phase = TitlePhase::TransitionToGame;
        controller.title_sm.fade_alpha = 1.0;
        controller.title_sm.start_fade_out();
        controller.title_sm.launch_target =
            LaunchTarget::TestRoom(sh2_ui::menu::TestRoomKind::ObservationDeck);
        controller.options_menu.draft_config.video.texture_quality = tex;
        controller
            .options_menu
            .draft_config
            .game
            .loading_screen_style = style;
        controller
            .options_menu
            .draft_config
            .debug
            .instant_room_transitions = style == LoadingScreenStyle::Instant;
        controller.options_menu.commit_changes();

        let mut ls: Option<LoadingScreen> = None;
        let step = controller.tick_with_loading(&mut ls, 1.0 / 60.0);
        (ls, step)
    };

    // 1. Original 64x64 strictly uses 64x64 even with Ai4kMaster world textures
    let (ls_orig, _) = run_one(
        LoadingScreenStyle::RetailFootstepsOriginal,
        WorldTextureQuality::Ai4kMaster,
    );
    let ls_orig = ls_orig.expect("Original style creates LoadingScreen");
    assert_eq!(ls_orig.mode, LoadingScreenMode::RetailPcFootsteps);
    assert!(!ls_orig.use_hd_footmark);
    assert!(!ls_orig.use_4k_footmark);

    // 2. SH2:EE HD uses 256x256 with Sh2eeHd and upgrades to 4K with Ai4kMaster
    let (ls_hd, _) = run_one(
        LoadingScreenStyle::RetailFootstepsSh2eeHd,
        WorldTextureQuality::Sh2eeHd,
    );
    let ls_hd = ls_hd.expect("SH2:EE HD style creates LoadingScreen");
    assert_eq!(ls_hd.mode, LoadingScreenMode::RetailPcFootsteps);
    assert!(ls_hd.use_hd_footmark);
    assert!(!ls_hd.use_4k_footmark);

    let (ls_4k, _) = run_one(
        LoadingScreenStyle::RetailFootstepsSh2eeHd,
        WorldTextureQuality::Ai4kMaster,
    );
    let ls_4k = ls_4k.expect("SH2:EE HD + Ai4kMaster upgrades to 4K");
    assert_eq!(ls_4k.mode, LoadingScreenMode::RetailPcFootsteps);
    assert!(ls_4k.use_hd_footmark);
    assert!(ls_4k.use_4k_footmark);

    // 3. PS2 Prototype ("Now loading") selects Ps2NowLoadingJitter
    let (ls_ps2, _) = run_one(
        LoadingScreenStyle::Ps2PrototypeText,
        WorldTextureQuality::OriginalPs2,
    );
    let ls_ps2 = ls_ps2.expect("Ps2PrototypeText creates LoadingScreen");
    assert_eq!(ls_ps2.mode, LoadingScreenMode::Ps2NowLoadingJitter);

    // 4. Instant skips immediately without creating LoadingScreen
    let (ls_inst, step_inst) = run_one(LoadingScreenStyle::Instant, WorldTextureQuality::Sh2eeHd);
    assert!(ls_inst.is_none());
    assert!(step_inst.entered_game);
    assert!(controller.in_game_active);

    let _ = std::fs::remove_file(&cfg_path);
}

#[test]
fn test_reopen_options_menu_preserves_sh2ee_install_and_footmark_gates() {
    let temp_dir = std::env::temp_dir();
    let cfg_path = temp_dir.join("test_sh2_76_reopen_gates_config.json");
    let _ = std::fs::remove_file(&cfg_path);

    // 1. Partial SH2:EE install (sh2e/ present, sh2e/effect/footmark.tbn2 absent)
    let mut controller = AppMenuController::new(&cfg_path);
    let partial_sh2ee = sh2_assets::Sh2eeInstallStatus {
        sh2e_dir_present: true,
        d3d8_ini_path: Some(temp_dir.join("d3d8.ini")),
        has_credits_bik: true,
        has_movie_pack: true,
        has_pic_pack: true,
        has_sound_pack: true,
        has_model_pack: false,
        has_footmark_hd: false,
        ..sh2_assets::Sh2eeInstallStatus::default()
    };
    let prefs = sh2_assets::Sh2eeD3d8IniPrefs::default();
    controller
        .options_menu
        .set_sh2ee_install_status(&partial_sh2ee, Some(prefs));
    controller.reopen_options_menu();

    assert!(controller.options_menu.sh2ee_installed);
    assert!(controller.options_menu.sh2ee_credits_bik_present);
    assert!(!controller.options_menu.sh2ee_footmark_present);
    assert!(controller.options_menu.sh2ee_d3d8_ini_prefs.is_some());
    assert_eq!(
        controller
            .options_menu
            .draft_config
            .game
            .loading_screen_style,
        LoadingScreenStyle::RetailFootstepsOriginal
    );

    controller.options_menu.active_tab = OptionsTab::Game;
    controller.options_menu.selected_index = 13;
    controller.options_menu.adjust_value(1);
    assert_eq!(
        controller
            .options_menu
            .draft_config
            .game
            .loading_screen_style,
        LoadingScreenStyle::Ps2PrototypeText
    );
    controller.options_menu.reset_to_defaults();
    assert_eq!(
        controller
            .options_menu
            .draft_config
            .game
            .loading_screen_style,
        LoadingScreenStyle::RetailFootstepsOriginal
    );

    // 2. Vanilla-only install (sh2e/ absent): gates stay locked after reopen_options_menu()
    let vanilla_only = sh2_assets::Sh2eeInstallStatus::default();
    controller
        .options_menu
        .set_sh2ee_install_status(&vanilla_only, None);
    controller.reopen_options_menu();

    assert!(!controller.options_menu.sh2ee_installed);
    assert!(!controller.options_menu.sh2ee_credits_bik_present);
    assert!(!controller.options_menu.sh2ee_footmark_present);
    assert!(controller.options_menu.sh2ee_d3d8_ini_prefs.is_none());

    controller.options_menu.active_tab = OptionsTab::Game;
    controller.options_menu.selected_index = 13;
    controller.options_menu.adjust_value(1);
    assert_eq!(
        controller
            .options_menu
            .draft_config
            .game
            .loading_screen_style,
        LoadingScreenStyle::Ps2PrototypeText
    );
    controller.options_menu.reset_to_defaults();
    assert_eq!(
        controller
            .options_menu
            .draft_config
            .game
            .loading_screen_style,
        LoadingScreenStyle::RetailFootstepsOriginal
    );

    let _ = std::fs::remove_file(&cfg_path);
}
