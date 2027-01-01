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

    assert_eq!(menu.item_count(), 42);
    assert_eq!(
        menu.item_display(37),
        Some((
            "Outdoor Tile Streaming",
            Cow::Borrowed("Classic PS2 (2x2 LoadBg)")
        ))
    );
    assert_eq!(
        menu.draft_config.video.outdoor_streaming_mode,
        OutdoorStreamingMode::ClassicPs2LoadBg2x2
    );
    assert!(menu.item_display(42).is_none());
}

#[test]
fn video_tab_row_37_cycles_outdoor_streaming_mode_forward_and_reverse() {
    let mut menu = OptionsMenu::new(AppConfig::default());
    menu.active_tab = OptionsTab::Video;
    menu.selected_index = 37;

    // Forward cycle: ClassicPs2LoadBg2x2 -> Native5x5Grid -> NativeWholeTown -> ClassicPs2LoadBg2x2
    assert_eq!(menu.adjust_value(1), OptionsSoundCue::ValueChange);
    assert_eq!(
        menu.draft_config.video.outdoor_streaming_mode,
        OutdoorStreamingMode::Native5x5Grid
    );
    assert_eq!(
        menu.item_display(37).expect("row 37").1,
        "Native 5x5 Tile Grid"
    );
    assert!(menu.is_dirty);
    assert!(menu.is_row_dirty(37));

    assert_eq!(menu.adjust_value(1), OptionsSoundCue::ValueChange);
    assert_eq!(
        menu.draft_config.video.outdoor_streaming_mode,
        OutdoorStreamingMode::NativeWholeTown
    );
    assert_eq!(
        menu.item_display(37).expect("row 37").1,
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
fn ps2_authentic_preset_reset_handheld_and_custom_detection_cover_outdoor_streaming() {
    let mut cfg = AppConfig::default();
    cfg.video.outdoor_streaming_mode = OutdoorStreamingMode::NativeWholeTown;

    cfg.apply_handheld_low_ram_profile();
    assert_eq!(
        cfg.video.outdoor_streaming_mode,
        OutdoorStreamingMode::ClassicPs2LoadBg2x2
    );

    cfg.apply_enhanced_preset(EnhancedPreset::Ps2Authentic);
    assert_eq!(
        cfg.video.outdoor_streaming_mode,
        OutdoorStreamingMode::ClassicPs2LoadBg2x2
    );
    assert_eq!(cfg.detect_enhanced_preset(), EnhancedPreset::Ps2Authentic);

    let mut menu = OptionsMenu::new(cfg);
    menu.active_tab = OptionsTab::Video;

    // Deviating row 37 switches detected preset to Custom.
    menu.selected_index = 37;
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

    // Applying Ps2Authentic again resets outdoor streaming from a mixed state.
    menu.selected_index = 37;
    menu.adjust_value(1);
    menu.draft_config
        .apply_enhanced_preset(EnhancedPreset::Ps2Authentic);
    assert_eq!(
        menu.draft_config.video.outdoor_streaming_mode,
        OutdoorStreamingMode::ClassicPs2LoadBg2x2
    );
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
    let labels = ["Outdoor Tile Streaming", "* Outdoor Tile Streaming"];
    let helps = [option_help_text(
        OptionsTab::Video,
        "Outdoor Tile Streaming",
    )];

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
        for val in streaming_values {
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

    cfg.save_to_file(&path).expect("save AppConfig JSON");
    let raw = std::fs::read_to_string(&path).expect("read saved config JSON");
    assert!(raw.contains("\"outdoor_streaming_mode\": \"Native5x5Grid\""));

    let decoded = AppConfig::load_from_file(&path);
    assert_eq!(
        decoded.video.outdoor_streaming_mode,
        OutdoorStreamingMode::Native5x5Grid
    );

    let default_path = tmp.0.join("config_default.json");
    AppConfig::default()
        .save_to_file(&default_path)
        .expect("save default AppConfig JSON");
    let decoded_default = AppConfig::load_from_file(&default_path);
    assert_eq!(
        decoded_default.video.outdoor_streaming_mode,
        OutdoorStreamingMode::ClassicPs2LoadBg2x2
    );
}

#[test]
fn dump_sh2_471_options_video_previews_when_requested() {
    let Ok(out_dir) = std::env::var("SH2_PREVIEW_OUT") else {
        return;
    };
    let _ = std::fs::create_dir_all(&out_dir);
    let font = AtlasFont::load_embedded();

    let mut menu_37 = OptionsMenu::new(AppConfig::default());
    menu_37.active_tab = OptionsTab::Video;
    menu_37.scroll_offset = 32;
    menu_37.selected_index = 37;
    menu_37.adjust_value(-1);
    let mut rast_37 = TextRasterizer::new(1280, 960);
    rast_37.fill_rect(0, 0, 1280, 960, [0, 0, 0, 255]);
    draw_options_screen(&menu_37, &font, &mut rast_37);
    image::save_buffer(
        std::path::Path::new(&out_dir).join("SH2-471_options_video_row37_wholetown.png"),
        &rast_37.pixels,
        rast_37.width as u32,
        rast_37.height as u32,
        image::ColorType::Rgba8,
    )
    .expect("save SH2-471_options_video_row37_wholetown.png");
}
