//! Unit tests for `SH2-471` Options UI toggles: `outdoor_streaming_mode` (row 40)
//! and `enable_spark_flash_lights` (row 41) in `OptionsTab::Video`.
//!
//! Parity references:
//! - `outdoor_streaming_mode`: `OutdoorStreamingMode::ClassicPs2LoadBg2x2` matches
//!   `SLUS_202.28` `loadBgAll_PrepareAround` (`0x002715d0`, `2x2` outdoor quadrant selection and
//!   indoor cleanup) and `loadBgAll_SetLoadRequestOutdoor2x2` (`0x00270dd0`, 7 distance priority
//!   bands + `17,500 mm` prefetch cutoff); `loadBg2x2_ResetSectFileList` (`0x0026f910`) clears
//!   `0x10`-byte section file-list entries and `loadBgAll_Init` (`0x00270ad0`) initializes work via
//!   `loadBg2x2_CheckLoadWork`.
//! - `enable_spark_flash_lights`: `false` matches `SLUS_202.28` `Effect/ef_sparks.c`
//!   (`DrawSparks` `0x00232920`, `MoveSparks` `0x00232c00`), which emits spark quads without
//!   dynamic micro-point lights. Note: on PS2, `DrawSparks` is called solely by
//!   `Effect/ef_flame.c:435` (ambient flame sparks), while retail PC `sh2pc.exe` separately
//!   references `data/etc/effect/spark.tbn2` (`0x00692eb8`). `enable_spark_flash_lights` is a
//!   `native-upgrade` effect with no PS2/PC counterpart and requires `clustered_lighting == true`.

use std::borrow::Cow;
use std::path::PathBuf;

use super::super::render::{fit_value_font_size, option_help_text, VALUE_RIGHT_MARGIN_V};
use super::super::{draw_options_screen, OptionsMenu, OptionsSoundCue, OptionsTab};
use crate::atlas_font::AtlasFont;
use crate::font::TextRasterizer;
use sh2_core::config::{AppConfig, EnhancedPreset, OutdoorStreamingMode};

struct TempDirGuard(PathBuf);

impl Drop for TempDirGuard {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn video_tab_exposes_rows_40_and_41_with_ps2_defaults() {
    let mut menu = OptionsMenu::new(AppConfig::default());
    menu.active_tab = OptionsTab::Video;

    assert_eq!(menu.item_count(), 48);
    assert_eq!(
        menu.item_display(41),
        Some((
            "Outdoor Tile Streaming",
            Cow::Borrowed("Classic PS2 (2x2 LoadBg)")
        ))
    );
    assert_eq!(
        menu.item_display(42),
        Some(("Bullet Spark Flash Lights", Cow::Borrowed("OFF (PS2 1:1)")))
    );
    assert_eq!(
        menu.draft_config.video.outdoor_streaming_mode,
        OutdoorStreamingMode::ClassicPs2LoadBg2x2
    );
    assert!(!menu.draft_config.video.enable_spark_flash_lights);
    assert_eq!(
        menu.item_display(47),
        Some((
            "Decouple Baked Map Lighting",
            Cow::Borrowed("OFF (PS2 1:1)")
        ))
    );
    assert!(menu.item_display(48).is_none());
}

#[test]
fn video_tab_row_40_cycles_outdoor_streaming_mode_forward_and_reverse() {
    let mut menu = OptionsMenu::new(AppConfig::default());
    menu.active_tab = OptionsTab::Video;
    menu.selected_index = 41;

    // Forward cycle: ClassicPs2LoadBg2x2 -> Native5x5Grid -> NativeWholeTown -> ClassicPs2LoadBg2x2
    assert_eq!(menu.adjust_value(1), OptionsSoundCue::ValueChange);
    assert_eq!(
        menu.draft_config.video.outdoor_streaming_mode,
        OutdoorStreamingMode::Native5x5Grid
    );
    assert_eq!(
        menu.item_display(41).expect("row 41").1,
        "Native 5x5 Tile Grid"
    );
    assert!(menu.is_dirty);
    assert!(menu.is_row_dirty(41));

    assert_eq!(menu.adjust_value(1), OptionsSoundCue::ValueChange);
    assert_eq!(
        menu.draft_config.video.outdoor_streaming_mode,
        OutdoorStreamingMode::NativeWholeTown
    );
    assert_eq!(
        menu.item_display(41).expect("row 41").1,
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
fn video_tab_row_41_toggles_and_flags_clustered_lighting_dependency() {
    let mut menu = OptionsMenu::new(AppConfig::default());
    menu.active_tab = OptionsTab::Video;
    menu.selected_index = 42;

    // Default: both off -> OFF (PS2 1:1).
    assert!(!menu.draft_config.video.clustered_lighting);
    assert_eq!(menu.item_display(42).expect("row 42").1, "OFF (PS2 1:1)");

    // Enabling spark flashes without clustered lighting flags the silent no-op dependency.
    assert_eq!(menu.adjust_value(1), OptionsSoundCue::ValueChange);
    assert!(menu.draft_config.video.enable_spark_flash_lights);
    assert_eq!(
        menu.item_display(42).expect("row 42").1,
        "ON (Needs Clustered)"
    );
    assert!(menu.is_dirty);
    assert!(menu.is_row_dirty(42));

    // Enabling clustered lighting (row 34) switches row 42 display to active ON (Native).
    menu.selected_index = 34;
    assert_eq!(menu.adjust_value(1), OptionsSoundCue::ValueChange);
    assert!(menu.draft_config.video.clustered_lighting);
    assert_eq!(menu.item_display(42).expect("row 42").1, "ON (Native)");

    // Disabling spark flashes returns to OFF (PS2 1:1).
    menu.selected_index = 42;
    assert_eq!(menu.adjust_value(-1), OptionsSoundCue::ValueChange);
    assert!(!menu.draft_config.video.enable_spark_flash_lights);
    assert_eq!(menu.item_display(42).expect("row 42").1, "OFF (PS2 1:1)");
}

#[test]
fn ps2_authentic_preset_reset_handheld_and_custom_detection_cover_both_toggles() {
    let mut cfg = AppConfig::default();
    cfg.apply_enhanced_preset(EnhancedPreset::NativeEnhanced);
    assert_eq!(
        cfg.video.outdoor_streaming_mode,
        OutdoorStreamingMode::NativeWholeTown
    );
    assert!(cfg.video.enable_spark_flash_lights);

    // Handheld / Low-RAM profile disables clustered_lighting and must also reset spark flashes.
    cfg.apply_handheld_low_ram_profile();
    assert!(!cfg.video.clustered_lighting);
    assert!(!cfg.video.enable_spark_flash_lights);
    assert_eq!(
        cfg.video.outdoor_streaming_mode,
        OutdoorStreamingMode::ClassicPs2LoadBg2x2
    );

    cfg.apply_enhanced_preset(EnhancedPreset::Ps2Authentic);
    assert_eq!(
        cfg.video.outdoor_streaming_mode,
        OutdoorStreamingMode::ClassicPs2LoadBg2x2
    );
    assert!(!cfg.video.enable_spark_flash_lights);
    assert_eq!(cfg.detect_enhanced_preset(), EnhancedPreset::Ps2Authentic);

    let mut menu = OptionsMenu::new(cfg);
    menu.active_tab = OptionsTab::Video;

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

    // Deviating row 42 switches detected preset to Custom.
    menu.selected_index = 42;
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
    menu.selected_index = 41;
    menu.adjust_value(1);
    menu.selected_index = 42;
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
fn video_native_toggles_labels_values_and_help_fit_options_columns() {
    let font = AtlasFont::load_embedded();
    let streaming_values = [
        OutdoorStreamingMode::ClassicPs2LoadBg2x2.label(),
        OutdoorStreamingMode::Native5x5Grid.label(),
        OutdoorStreamingMode::NativeWholeTown.label(),
    ];
    let spark_values = ["OFF (PS2 1:1)", "ON (Native)", "ON (Needs Clustered)"];
    let labels = [
        "Outdoor Tile Streaming",
        "* Outdoor Tile Streaming",
        "Bullet Spark Flash Lights",
        "* Bullet Spark Flash Lights",
    ];
    let helps = [
        option_help_text(OptionsTab::Video, "Outdoor Tile Streaming"),
        option_help_text(OptionsTab::Video, "Bullet Spark Flash Lights"),
    ];
    assert!(
        helps[1].contains("Clustered"),
        "row 41 help text must disclose Clustered Multi-Light requirement: {:?}",
        helps[1]
    );

    for &(w, h) in &[(1280.0f32, 720.0f32), (1920.0f32, 1440.0f32)] {
        let scale_y = h / 448.0;
        let scale_x = scale_y;
        let label_size = (22.5 * scale_y).round().max(14.0) as usize;
        let min_val_size = (14.0 * scale_y).round().max(11.0) as usize;
        // Mirrors `options/render/rows.rs` (`240.0 - 29.0` main panel inner left margin,
        // `468.0 - VALUE_RIGHT_MARGIN_V - 270.0` value column, `400.0` help footer).
        let max_label_w = ((240.0 - 29.0) * scale_x).round() as usize;
        let max_val_w = ((468.0 - VALUE_RIGHT_MARGIN_V - 270.0) * scale_x).round() as usize;
        let max_help_w = (400.0 * scale_x).round().max(64.0) as usize;
        let help_base_size = (19.0 * scale_y).round().max(12.0) as usize;
        let help_min_size = (11.0 * scale_y).round().max(9.0) as usize;

        for label in labels {
            let lw = font.text_width(label, label_size);
            assert!(
                lw <= max_label_w,
                "Label {label:?} overflowed left column ({lw} > {max_label_w} at {w}x{h})"
            );
        }
        for val in streaming_values.into_iter().chain(spark_values) {
            let fitted = fit_value_font_size(&font, val, label_size, min_val_size, max_val_w);
            let vw = font.text_width(val, fitted);
            assert!(
                vw <= max_val_w,
                "Value {val:?} overflowed value column ({vw} > {max_val_w} at {w}x{h}, fitted={fitted})"
            );
        }
        for text in helps {
            let fitted =
                fit_value_font_size(&font, text, help_base_size, help_min_size, max_help_w);
            let hw = font.text_width(text, fitted);
            assert!(
                hw <= max_help_w,
                "Help text {text:?} overflowed footer ({hw} > {max_help_w} at {w}x{h})"
            );
        }
    }
}

#[test]
fn app_config_serde_round_trip_for_outdoor_streaming_and_spark_flashes() {
    let unique = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .expect("system clock")
        .as_nanos();
    let tmp = TempDirGuard(
        std::env::temp_dir().join(format!("sh2_471_cfg_{}_{unique}", std::process::id())),
    );
    let path = tmp.0.join("config.json");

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

    let default_path = tmp.0.join("config_default.json");
    AppConfig::default()
        .save_to_file(&default_path)
        .expect("save default AppConfig JSON");
    let decoded_default = AppConfig::load_from_file(&default_path);
    assert_eq!(
        decoded_default.video.outdoor_streaming_mode,
        OutdoorStreamingMode::ClassicPs2LoadBg2x2
    );
    assert!(!decoded_default.video.enable_spark_flash_lights);
}

#[test]
fn dump_sh2_471_options_video_previews_when_requested() {
    let Ok(out_dir) = std::env::var("SH2_PREVIEW_OUT") else {
        return;
    };
    let _ = std::fs::create_dir_all(&out_dir);
    let font = AtlasFont::load_embedded();

    // 1. Row 40 selected with longest value (`Native Whole-Town Residency`).
    let mut menu_40 = OptionsMenu::new(AppConfig::default());
    menu_40.active_tab = OptionsTab::Video;
    menu_40.scroll_offset = 33;
    menu_40.selected_index = 41;
    menu_40.adjust_value(-1);
    let mut rast_40 = TextRasterizer::new(1280, 960);
    rast_40.fill_rect(0, 0, 1280, 960, [0, 0, 0, 255]);
    draw_options_screen(&menu_40, &font, &mut rast_40);
    image::save_buffer(
        std::path::Path::new(&out_dir).join("SH2-471_options_video_row40_wholetown.png"),
        &rast_40.pixels,
        rast_40.width as u32,
        rast_40.height as u32,
        image::ColorType::Rgba8,
    )
    .expect("save SH2-471_options_video_row40_wholetown.png");

    // 2. Row 41 selected with `ON (Needs Clustered)` (dirty `*` label + dependency warning).
    let mut menu_41 = OptionsMenu::new(AppConfig::default());
    menu_41.active_tab = OptionsTab::Video;
    menu_41.scroll_offset = 33;
    menu_41.selected_index = 42;
    menu_41.adjust_value(1);
    let mut rast_41 = TextRasterizer::new(1280, 960);
    rast_41.fill_rect(0, 0, 1280, 960, [0, 0, 0, 255]);
    draw_options_screen(&menu_41, &font, &mut rast_41);
    image::save_buffer(
        std::path::Path::new(&out_dir).join("SH2-471_options_video_row41_needs_clustered.png"),
        &rast_41.pixels,
        rast_41.width as u32,
        rast_41.height as u32,
        image::ColorType::Rgba8,
    )
    .expect("save SH2-471_options_video_row41_needs_clustered.png");
}
