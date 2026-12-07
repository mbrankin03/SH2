use super::*;
use sh2_core::config::{LoadingScreenStyle, WorldTextureQuality};
use sh2_ui::LoadingScreenMode;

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
