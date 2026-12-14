use super::super::*;
use crate::atlas_font::AtlasFont;
use crate::font::TextRasterizer;
use sh2_assets::Sh2eeInstallStatus;
use sh2_core::config::{AppConfig, EnhancedPreset, LoadingScreenStyle};

#[test]
fn options_game_tab_loading_screen_cycles_and_syncs_instant() {
    let mut cfg = AppConfig::default();
    cfg.apply_enhanced_preset(EnhancedPreset::Ps2Authentic);
    let mut menu = OptionsMenu::new(cfg);

    menu.active_tab = OptionsTab::Game;
    assert_eq!(menu.item_count(), 14);
    menu.selected_index = 13;

    let (label, val) = menu.item_display(13).expect("row 13 Loading Screen");
    assert_eq!(label, "Loading Screen");
    assert_eq!(val, "Retail (64x64)");
    assert!(!menu.draft_config.debug.instant_room_transitions);

    menu.adjust_value(1);
    assert_eq!(
        menu.draft_config.game.loading_screen_style,
        LoadingScreenStyle::RetailFootstepsSh2eeHd
    );
    assert_eq!(menu.item_display(13).unwrap().1, "SH2:EE HD (256x256)");

    menu.adjust_value(1);
    assert_eq!(
        menu.draft_config.game.loading_screen_style,
        LoadingScreenStyle::Ps2PrototypeText
    );
    assert_eq!(menu.item_display(13).unwrap().1, "PS2 Prototype");

    menu.adjust_value(1);
    assert_eq!(
        menu.draft_config.game.loading_screen_style,
        LoadingScreenStyle::Instant
    );
    assert!(menu.draft_config.debug.instant_room_transitions);
    assert_eq!(menu.item_display(13).unwrap().1, "Instant (Skip)");

    // Unified Debug -> Instant Room Cuts row 0 reflects Instant and clears back to Original
    menu.active_tab = OptionsTab::Debug;
    menu.selected_index = 0;
    assert_eq!(menu.item_display(0).unwrap().1, "ON (Fast / Skip)");
    menu.adjust_value(1);
    assert_eq!(
        menu.draft_config.effective_loading_screen_style(),
        LoadingScreenStyle::RetailFootstepsOriginal
    );
    assert!(!menu.draft_config.debug.instant_room_transitions);
    assert_eq!(menu.item_display(0).unwrap().1, "OFF (Authentic)");

    if let Ok(out_dir) = std::env::var("SH2_PREVIEW_OUT") {
        let _ = std::fs::create_dir_all(&out_dir);
        menu.active_tab = OptionsTab::Game;
        menu.selected_index = 13;
        menu.scroll_offset = 4;
        let font = AtlasFont::load_embedded();
        let mut rast = TextRasterizer::new(1280, 960);
        draw_options_screen(&menu, &font, &mut rast);
        let _ = image::save_buffer(
            format!("{out_dir}/options_game_loading_screen.png"),
            &rast.pixels,
            rast.width as u32,
            rast.height as u32,
            image::ColorType::Rgba8,
        );
        menu.draft_config.game.loading_screen_style = LoadingScreenStyle::RetailFootstepsSh2eeHd;
        let mut rast_hd = TextRasterizer::new(1280, 960);
        draw_options_screen(&menu, &font, &mut rast_hd);
        let _ = image::save_buffer(
            format!("{out_dir}/options_game_loading_screen_hd.png"),
            &rast_hd.pixels,
            rast_hd.width as u32,
            rast_hd.height as u32,
            image::ColorType::Rgba8,
        );
    }
}

#[test]
fn options_game_tab_gates_sh2ee_hd_when_footmark_tbn2_absent() {
    let mut cfg = AppConfig::default();
    cfg.apply_enhanced_preset(EnhancedPreset::Sh2ee);
    assert_eq!(
        cfg.game.loading_screen_style,
        LoadingScreenStyle::RetailFootstepsSh2eeHd
    );

    let mut menu = OptionsMenu::new(cfg);
    // Even if sh2e/ directory exists, missing sh2e/effect/footmark.tbn2 gates HD footsteps
    let partial_sh2ee = Sh2eeInstallStatus {
        sh2e_dir_present: true,
        d3d8_ini_path: None,
        has_credits_bik: true,
        has_movie_pack: true,
        has_pic_pack: true,
        has_sound_pack: true,
        has_model_pack: false,
        has_footmark_hd: false,
        ..Sh2eeInstallStatus::default()
    };
    menu.set_sh2ee_install_status(&partial_sh2ee, None);
    assert!(!menu.sh2ee_footmark_present);
    assert_eq!(
        menu.draft_config.game.loading_screen_style,
        LoadingScreenStyle::RetailFootstepsOriginal
    );
    assert_eq!(
        menu.original_config.game.loading_screen_style,
        LoadingScreenStyle::RetailFootstepsOriginal
    );

    // Cycling skips RetailFootstepsSh2eeHd -> Ps2PrototypeText -> Instant -> RetailFootstepsOriginal
    menu.active_tab = OptionsTab::Game;
    menu.selected_index = 13;
    menu.adjust_value(1);
    assert_eq!(
        menu.draft_config.game.loading_screen_style,
        LoadingScreenStyle::Ps2PrototypeText
    );
    menu.adjust_value(1);
    assert_eq!(
        menu.draft_config.game.loading_screen_style,
        LoadingScreenStyle::Instant
    );
    menu.adjust_value(1);
    assert_eq!(
        menu.draft_config.game.loading_screen_style,
        LoadingScreenStyle::RetailFootstepsOriginal
    );

    // Reverse cycling also skips RetailFootstepsSh2eeHd cleanly
    menu.adjust_value(-1);
    assert_eq!(
        menu.draft_config.game.loading_screen_style,
        LoadingScreenStyle::Instant
    );
    menu.adjust_value(-1);
    assert_eq!(
        menu.draft_config.game.loading_screen_style,
        LoadingScreenStyle::Ps2PrototypeText
    );
    menu.adjust_value(-1);
    assert_eq!(
        menu.draft_config.game.loading_screen_style,
        LoadingScreenStyle::RetailFootstepsOriginal
    );
}
