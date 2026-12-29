//! Unit tests for `SH2-471` Options UI toggles: `outdoor_streaming_mode` (row 40)
//! and `enable_spark_flash_lights` (row 41) in `OptionsTab::Video`.
//!
//! Parity references:
//! - `outdoor_streaming_mode`: `OutdoorStreamingMode::ClassicPs2LoadBg2x2` matches
//!   `SLUS_202.28` `loadBg2x2_ResetSectFileList` (`0x0026f910`), `loadBgAll_Init` (`0x00270ad0`),
//!   and `loadBgAll_SetLoadRequestOutdoor2x2` (`0x00270dd0`).
//! - `enable_spark_flash_lights`: `false` matches `SLUS_202.28` `Effect/ef_sparks.c`
//!   (`DrawSparks` `0x00232920`, `MoveSparks` `0x00232c00`), which emits spark quads without
//!   dynamic micro-point lights.

use std::borrow::Cow;

use super::super::{draw_options_screen, OptionsMenu, OptionsSoundCue, OptionsTab};
use crate::atlas_font::AtlasFont;
use crate::font::TextRasterizer;
use sh2_core::config::{AppConfig, EnhancedPreset, OutdoorStreamingMode};

#[test]
fn video_tab_exposes_rows_40_and_41_with_ps2_defaults() {
    let mut menu = OptionsMenu::new(AppConfig::default());
    menu.active_tab = OptionsTab::Video;

    assert_eq!(menu.item_count(), 42);
    assert_eq!(
        menu.item_display(40),
        Some((
            "Outdoor Tile Streaming",
            Cow::Borrowed("Classic PS2 (2x2 LoadBg)")
        ))
    );
    assert_eq!(
        menu.item_display(41),
        Some(("Bullet Spark Flash Lights", Cow::Borrowed("OFF (PS2 1:1)")))
    );
    assert_eq!(
        menu.draft_config.video.outdoor_streaming_mode,
        OutdoorStreamingMode::ClassicPs2LoadBg2x2
    );
    assert!(!menu.draft_config.video.enable_spark_flash_lights);
    assert!(menu.item_display(42).is_none());
}

#[test]
fn video_tab_row_40_cycles_outdoor_streaming_mode_forward_and_reverse() {
    let mut menu = OptionsMenu::new(AppConfig::default());
    menu.active_tab = OptionsTab::Video;
    menu.selected_index = 40;

    // Forward cycle: ClassicPs2LoadBg2x2 -> Native5x5Grid -> NativeWholeTown -> ClassicPs2LoadBg2x2
    assert_eq!(menu.adjust_value(1), OptionsSoundCue::ValueChange);
    assert_eq!(
        menu.draft_config.video.outdoor_streaming_mode,
        OutdoorStreamingMode::Native5x5Grid
    );
    assert_eq!(
        menu.item_display(40).expect("row 40").1,
        "Native 5x5 Tile Grid"
    );
    assert!(menu.is_dirty);
    assert!(menu.is_row_dirty(40));

    assert_eq!(menu.adjust_value(1), OptionsSoundCue::ValueChange);
    assert_eq!(
        menu.draft_config.video.outdoor_streaming_mode,
        OutdoorStreamingMode::NativeWholeTown
    );
    assert_eq!(
        menu.item_display(40).expect("row 40").1,
        "Native Whole-Town Residency"
    );

    assert_eq!(menu.adjust_value(1), OptionsSoundCue::ValueChange);
    assert_eq!(
        menu.draft_config.video.outdoor_streaming_mode,
        OutdoorStreamingMode::ClassicPs2LoadBg2x2
    );
    assert!(!menu.is_dirty);

    // Reverse cycle: ClassicPs2LoadBg2x2 -> NativeWholeTown -> Native5x5Grid -> ClassicPs2LoadBg2x2
    assert_eq!(menu.adjust_value(-1), OptionsSoundCue::ValueChange);
    assert_eq!(
        menu.draft_config.video.outdoor_streaming_mode,
        OutdoorStreamingMode::NativeWholeTown
    );
    assert_eq!(menu.adjust_value(-1), OptionsSoundCue::ValueChange);
    assert_eq!(
        menu.draft_config.video.outdoor_streaming_mode,
        OutdoorStreamingMode::Native5x5Grid
    );
    assert_eq!(menu.adjust_value(-1), OptionsSoundCue::ValueChange);
    assert_eq!(
        menu.draft_config.video.outdoor_streaming_mode,
        OutdoorStreamingMode::ClassicPs2LoadBg2x2
    );
}

#[test]
fn video_tab_row_41_toggles_spark_flash_lights() {
    let mut menu = OptionsMenu::new(AppConfig::default());
    menu.active_tab = OptionsTab::Video;
    menu.selected_index = 41;

    assert_eq!(menu.adjust_value(1), OptionsSoundCue::ValueChange);
    assert!(menu.draft_config.video.enable_spark_flash_lights);
    assert_eq!(menu.item_display(41).expect("row 41").1, "ON (Native)");
    assert!(menu.is_dirty);
    assert!(menu.is_row_dirty(41));

    assert_eq!(menu.adjust_value(-1), OptionsSoundCue::ValueChange);
    assert!(!menu.draft_config.video.enable_spark_flash_lights);
    assert_eq!(menu.item_display(41).expect("row 41").1, "OFF (PS2 1:1)");
    assert!(!menu.is_dirty);
}

#[test]
fn ps2_authentic_preset_reset_and_custom_detection_cover_both_toggles() {
    let mut cfg = AppConfig::default();
    cfg.apply_enhanced_preset(EnhancedPreset::NativeEnhanced);
    assert_eq!(
        cfg.video.outdoor_streaming_mode,
        OutdoorStreamingMode::NativeWholeTown
    );
    assert!(cfg.video.enable_spark_flash_lights);

    cfg.apply_enhanced_preset(EnhancedPreset::Ps2Authentic);
    assert_eq!(
        cfg.video.outdoor_streaming_mode,
        OutdoorStreamingMode::ClassicPs2LoadBg2x2
    );
    assert!(!cfg.video.enable_spark_flash_lights);
    assert_eq!(cfg.detect_enhanced_preset(), EnhancedPreset::Ps2Authentic);

    let mut menu = OptionsMenu::new(cfg);
    menu.active_tab = OptionsTab::Video;

    // Deviating row 40 switches detected preset to Custom.
    menu.selected_index = 40;
    menu.adjust_value(1);
    assert_eq!(
        menu.draft_config.detect_enhanced_preset(),
        EnhancedPreset::Custom
    );
    menu.adjust_value(-1);
    assert_eq!(
        menu.draft_config.detect_enhanced_preset(),
        EnhancedPreset::Ps2Authentic
    );

    // Deviating row 41 switches detected preset to Custom.
    menu.selected_index = 41;
    menu.adjust_value(1);
    assert_eq!(
        menu.draft_config.detect_enhanced_preset(),
        EnhancedPreset::Custom
    );
    menu.adjust_value(-1);
    assert_eq!(
        menu.draft_config.detect_enhanced_preset(),
        EnhancedPreset::Ps2Authentic
    );

    // Applying Ps2Authentic again resets both fields from a mixed state.
    menu.selected_index = 40;
    menu.adjust_value(1);
    menu.selected_index = 41;
    menu.adjust_value(1);
    menu.draft_config
        .apply_enhanced_preset(EnhancedPreset::Ps2Authentic);
    assert_eq!(
        menu.draft_config.video.outdoor_streaming_mode,
        OutdoorStreamingMode::ClassicPs2LoadBg2x2
    );
    assert!(!menu.draft_config.video.enable_spark_flash_lights);
    assert_eq!(
        menu.draft_config.detect_enhanced_preset(),
        EnhancedPreset::Ps2Authentic
    );
}

#[test]
fn app_config_serde_round_trip_for_outdoor_streaming_and_spark_flashes() {
    let unique = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .expect("system clock")
        .as_nanos();
    let tmp_dir = std::env::temp_dir().join(format!("sh2_471_cfg_{}_{unique}", std::process::id()));
    let path = tmp_dir.join("config.json");

    let mut cfg = AppConfig::default();
    cfg.video.outdoor_streaming_mode = OutdoorStreamingMode::Native5x5Grid;
    cfg.video.enable_spark_flash_lights = true;

    cfg.save_to_file(&path).expect("save AppConfig JSON");
    let raw = std::fs::read_to_string(&path).expect("read saved config JSON");
    assert!(raw.contains("\"outdoor_streaming_mode\": \"Native5x5Grid\""));
    assert!(raw.contains("\"enable_spark_flash_lights\": true"));

    let decoded = AppConfig::load_from_file(&path);
    assert_eq!(
        decoded.video.outdoor_streaming_mode,
        OutdoorStreamingMode::Native5x5Grid
    );
    assert!(decoded.video.enable_spark_flash_lights);

    let default_path = tmp_dir.join("config_default.json");
    AppConfig::default()
        .save_to_file(&default_path)
        .expect("save default AppConfig JSON");
    let decoded_default = AppConfig::load_from_file(&default_path);
    assert_eq!(
        decoded_default.video.outdoor_streaming_mode,
        OutdoorStreamingMode::ClassicPs2LoadBg2x2
    );
    assert!(!decoded_default.video.enable_spark_flash_lights);

    let _ = std::fs::remove_dir_all(&tmp_dir);

    // Optional Layer 4 preview PNG when `SH2_PREVIEW_OUT` is set.
    if let Ok(out_dir) = std::env::var("SH2_PREVIEW_OUT") {
        let _ = std::fs::create_dir_all(&out_dir);
        let mut menu = OptionsMenu::new(AppConfig::default());
        menu.active_tab = OptionsTab::Video;
        menu.scroll_offset = 32;
        menu.selected_index = 40;
        let font = AtlasFont::load_embedded();
        let mut rast = TextRasterizer::new(1280, 960);
        rast.fill_rect(0, 0, 1280, 960, [0, 0, 0, 255]);
        draw_options_screen(&menu, &font, &mut rast);
        image::save_buffer(
            std::path::Path::new(&out_dir).join("SH2-471_options_video.png"),
            &rast.pixels,
            rast.width as u32,
            rast.height as u32,
            image::ColorType::Rgba8,
        )
        .expect("save SH2-471_options_video.png");
    }
}
