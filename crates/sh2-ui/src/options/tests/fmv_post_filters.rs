//! Unit tests for `SH2-492` shipping Options UI toggles: `fmv_film_grain_enabled` (row 42)
//! and `fmv_sharpen_level` (row 43) in `OptionsTab::Video`.
//!
//! Parity references:
//! - Retail PS2 `SLUS_202.28` `MovieMain` (`0x002877b0`, `movie/movie_main.c`) and PC `sh2pc.exe`
//!   `FUN_0043dd10` (`0x0043dd10`) / `_BinkDoFrame@4` (`0x0056fc70`, IAT `0x024a6bcc`) apply
//!   zero procedural film grain and zero CAS sharpening over FMVs.
//! - Defaults, `EnhancedPreset::Ps2Authentic`, and `EnhancedPreset::Sh2ee` keep both off;
//!   `EnhancedPreset::NativeEnhanced` enables `fmv_film_grain_enabled = true` and
//!   `fmv_sharpen_level = FmvSharpenLevel::Soft` (`1`).

use std::borrow::Cow;
use std::path::PathBuf;

use super::super::render::{fit_value_font_size, option_help_text, VALUE_RIGHT_MARGIN_V};
use super::super::{draw_options_screen, OptionsMenu, OptionsSoundCue, OptionsTab};
use crate::atlas_font::AtlasFont;
use crate::font::TextRasterizer;
use sh2_core::config::{AppConfig, EnhancedPreset, FmvCutsceneSource, FmvSharpenLevel};

struct TempDirGuard(PathBuf);

impl Drop for TempDirGuard {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn video_tab_exposes_fmv_post_filter_rows_42_and_43_with_ps2_defaults() {
    let mut menu = OptionsMenu::new(AppConfig::default());
    menu.active_tab = OptionsTab::Video;

    assert_eq!(menu.item_count(), 48);
    assert_eq!(
        menu.item_display(43),
        Some(("FMV Film Grain", Cow::Borrowed("OFF (PS2 1:1)")))
    );
    assert_eq!(
        menu.item_display(44),
        Some(("FMV Sharpening", Cow::Borrowed("OFF (PS2 1:1)")))
    );
    assert!(!menu.draft_config.video.fmv_film_grain_enabled);
    assert_eq!(
        menu.draft_config.video.fmv_sharpen_level,
        FmvSharpenLevel::Off
    );
    assert_eq!(
        menu.item_display(47),
        Some((
            "Decouple Baked Map Lighting",
            Cow::Borrowed("OFF (PS2 1:1)")
        ))
    );
    assert!(!menu.draft_config.video.decouple_baked_vertex_lighting);
    assert!(menu.item_display(48).is_none());
}

#[test]
fn fmv_film_grain_and_sharpening_cycle_and_disclose_runtime_bypasses() {
    let mut menu = OptionsMenu::new(AppConfig::default());
    menu.active_tab = OptionsTab::Video;
    menu.draft_config.video.fmv_source = FmvCutsceneSource::Enhanced1080p60;
    menu.draft_config.video.grain_intensity = 100;

    // Row 43: FMV Film Grain toggle + grain 0% + VanillaPc bypass warnings.
    menu.selected_index = 43;
    assert_eq!(menu.adjust_value(1), OptionsSoundCue::ValueChange);
    assert!(menu.draft_config.video.fmv_film_grain_enabled);
    assert_eq!(menu.item_display(43).expect("row 43").1, "ON (Native)");
    assert!(menu.is_row_dirty(43));

    menu.draft_config.video.grain_intensity = 0;
    assert_eq!(menu.item_display(43).expect("row 43").1, "ON (Grain 0%)");

    menu.draft_config.video.fmv_source = FmvCutsceneSource::VanillaPc;
    assert_eq!(
        menu.item_display(43).expect("row 43").1,
        "ON (Off on PC FMV)"
    );

    menu.draft_config.video.grain_intensity = 100;
    menu.draft_config.video.fmv_source = FmvCutsceneSource::Enhanced1080p60;
    assert_eq!(menu.adjust_value(-1), OptionsSoundCue::ValueChange);
    assert!(!menu.draft_config.video.fmv_film_grain_enabled);
    assert_eq!(menu.item_display(43).expect("row 43").1, "OFF (PS2 1:1)");
    assert!(!menu.is_dirty);

    // Row 44: FMV Sharpening forward & reverse cycling across all 4 tiers.
    menu.selected_index = 44;
    for (expected_tier, expected_label) in [
        (FmvSharpenLevel::Soft, "Soft (0.35)"),
        (FmvSharpenLevel::Medium, "Medium (0.70)"),
        (FmvSharpenLevel::Strong, "Strong (1.00)"),
        (FmvSharpenLevel::Off, "OFF (PS2 1:1)"),
    ] {
        assert_eq!(menu.adjust_value(1), OptionsSoundCue::ValueChange);
        assert_eq!(menu.draft_config.video.fmv_sharpen_level, expected_tier);
        assert_eq!(menu.item_display(44).expect("row 44").1, expected_label);
    }

    // Reverse cycling + VanillaPc bypass labels.
    assert_eq!(menu.adjust_value(-1), OptionsSoundCue::ValueChange);
    assert_eq!(
        menu.draft_config.video.fmv_sharpen_level,
        FmvSharpenLevel::Strong
    );
    menu.draft_config.video.fmv_source = FmvCutsceneSource::VanillaPc;
    assert_eq!(
        menu.item_display(44).expect("row 44").1,
        "Strong (PC 1:1 Off)"
    );
    assert_eq!(menu.adjust_value(-1), OptionsSoundCue::ValueChange);
    assert_eq!(
        menu.draft_config.video.fmv_sharpen_level,
        FmvSharpenLevel::Medium
    );
    assert_eq!(
        menu.item_display(44).expect("row 44").1,
        "Medium (PC 1:1 Off)"
    );
    assert_eq!(menu.adjust_value(-1), OptionsSoundCue::ValueChange);
    assert_eq!(
        menu.draft_config.video.fmv_sharpen_level,
        FmvSharpenLevel::Soft
    );
    assert_eq!(
        menu.item_display(44).expect("row 44").1,
        "Soft (PC 1:1 Off)"
    );
    assert_eq!(menu.adjust_value(-1), OptionsSoundCue::ValueChange);
    assert_eq!(
        menu.draft_config.video.fmv_sharpen_level,
        FmvSharpenLevel::Off
    );
    assert_eq!(menu.item_display(44).expect("row 44").1, "OFF (PS2 1:1)");
}

#[test]
fn presets_handheld_and_custom_detection_cover_fmv_post_filters() {
    let mut cfg = AppConfig::default();
    cfg.apply_enhanced_preset(EnhancedPreset::NativeEnhanced);
    assert!(cfg.video.fmv_film_grain_enabled);
    assert_eq!(cfg.video.fmv_sharpen_level, FmvSharpenLevel::Soft);
    assert_eq!(cfg.detect_enhanced_preset(), EnhancedPreset::NativeEnhanced);

    // Handheld profile does not disturb FMV post-filter choices (cheap fragment shader ops).
    cfg.apply_handheld_low_ram_profile();
    assert!(cfg.video.fmv_film_grain_enabled);
    assert_eq!(cfg.video.fmv_sharpen_level, FmvSharpenLevel::Soft);

    for preset in [EnhancedPreset::Sh2ee, EnhancedPreset::Ps2Authentic] {
        cfg.video.fmv_film_grain_enabled = true;
        cfg.video.fmv_sharpen_level = FmvSharpenLevel::Strong;
        cfg.apply_enhanced_preset(preset);
        assert!(!cfg.video.fmv_film_grain_enabled);
        assert_eq!(cfg.video.fmv_sharpen_level, FmvSharpenLevel::Off);
        assert_eq!(cfg.detect_enhanced_preset(), preset);

        // Flipping either toggle marks the preset as Custom.
        let mut custom_grain = cfg.clone();
        custom_grain.video.fmv_film_grain_enabled = true;
        assert_eq!(
            custom_grain.detect_enhanced_preset(),
            EnhancedPreset::Custom
        );

        let mut custom_sharpen = cfg.clone();
        custom_sharpen.video.fmv_sharpen_level = FmvSharpenLevel::Medium;
        assert_eq!(
            custom_sharpen.detect_enhanced_preset(),
            EnhancedPreset::Custom
        );
    }

    // NativeEnhanced also falls back to Custom if either field deviates.
    cfg.apply_enhanced_preset(EnhancedPreset::NativeEnhanced);
    cfg.video.fmv_sharpen_level = FmvSharpenLevel::Strong;
    assert_eq!(cfg.detect_enhanced_preset(), EnhancedPreset::Custom);
    cfg.video.fmv_sharpen_level = FmvSharpenLevel::Soft;
    cfg.video.fmv_film_grain_enabled = false;
    assert_eq!(cfg.detect_enhanced_preset(), EnhancedPreset::Custom);
}

#[test]
fn fmv_post_filter_serde_round_trip_and_tier_clamping() {
    assert_eq!(FmvSharpenLevel::from_tier(0), FmvSharpenLevel::Off);
    assert_eq!(FmvSharpenLevel::from_tier(1), FmvSharpenLevel::Soft);
    assert_eq!(FmvSharpenLevel::from_tier(2), FmvSharpenLevel::Medium);
    assert_eq!(FmvSharpenLevel::from_tier(3), FmvSharpenLevel::Strong);
    assert_eq!(FmvSharpenLevel::from_tier(99), FmvSharpenLevel::Strong);
    for (idx, level) in FmvSharpenLevel::ALL.into_iter().enumerate() {
        assert_eq!(level.tier() as usize, idx);
        assert_eq!(FmvSharpenLevel::from_tier(level.tier()), level);
    }

    let unique = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .expect("system clock")
        .as_nanos();
    let tmp = TempDirGuard(
        std::env::temp_dir().join(format!("sh2_492_cfg_{}_{unique}", std::process::id())),
    );
    let path = tmp.0.join("config.json");

    let mut cfg = AppConfig::default();
    cfg.video.fmv_film_grain_enabled = true;
    cfg.video.fmv_sharpen_level = FmvSharpenLevel::Medium;
    cfg.save_to_file(&path).expect("save AppConfig JSON");

    let raw = std::fs::read_to_string(&path).expect("read saved config JSON");
    assert!(raw.contains("\"fmv_film_grain_enabled\": true"));
    assert!(raw.contains("\"fmv_sharpen_level\": \"Medium\""));

    let decoded = AppConfig::load_from_file(&path);
    assert!(decoded.video.fmv_film_grain_enabled);
    assert_eq!(decoded.video.fmv_sharpen_level, FmvSharpenLevel::Medium);

    let default_path = tmp.0.join("config_default.json");
    AppConfig::default()
        .save_to_file(&default_path)
        .expect("save default AppConfig JSON");
    let decoded_default = AppConfig::load_from_file(&default_path);
    assert!(!decoded_default.video.fmv_film_grain_enabled);
    assert_eq!(
        decoded_default.video.fmv_sharpen_level,
        FmvSharpenLevel::Off
    );
}

#[test]
fn fmv_post_filter_labels_values_and_help_fit_options_columns() {
    let font = AtlasFont::load_embedded();
    let labels = [
        "FMV Film Grain",
        "* FMV Film Grain",
        "FMV Sharpening",
        "* FMV Sharpening",
    ];
    let values = [
        "OFF (PS2 1:1)",
        "ON (Native)",
        "ON (Grain 0%)",
        "ON (Off on PC FMV)",
        FmvSharpenLevel::Off.label(),
        FmvSharpenLevel::Soft.label(),
        FmvSharpenLevel::Medium.label(),
        FmvSharpenLevel::Strong.label(),
        FmvSharpenLevel::Soft.bypassed_pc_label(),
        FmvSharpenLevel::Medium.bypassed_pc_label(),
        FmvSharpenLevel::Strong.bypassed_pc_label(),
    ];
    let helps = [
        option_help_text(OptionsTab::Video, "FMV Film Grain"),
        option_help_text(OptionsTab::Video, "FMV Sharpening"),
    ];
    assert!(helps[0].contains("Film Grain %"));
    assert!(helps[0].contains("2001 PC"));
    assert!(helps[1].contains("2001 PC"));

    for &(w, h) in &[
        (1280.0f32, 720.0f32),
        (1920.0f32, 1440.0f32),
        (3840.0f32, 2160.0f32),
    ] {
        let scale_y = h / 448.0;
        let scale_x = scale_y;
        let label_size = (22.5 * scale_y).round().max(14.0) as usize;
        let min_val_size = (14.0 * scale_y).round().max(11.0) as usize;
        let max_label_w = ((240.0 - 29.0) * scale_x).round() as usize;
        // Match the single-source-of-truth value-column right margin from `options/render/rows.rs`.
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
        for val in values {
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
fn dump_sh2_492_options_video_previews_when_requested() {
    let Ok(out_dir) = std::env::var("SH2_PREVIEW_OUT") else {
        return;
    };
    let _ = std::fs::create_dir_all(&out_dir);
    let font = AtlasFont::load_embedded();

    // 1. Default strict PS2 1:1 bottom rows (rows 42 & 43 OFF).
    let mut menu_ps2 = OptionsMenu::new(AppConfig::default());
    menu_ps2.active_tab = OptionsTab::Video;
    menu_ps2.scroll_offset = 35;
    menu_ps2.selected_index = 43;
    let mut rast_ps2 = TextRasterizer::new(1280, 960);
    rast_ps2.fill_rect(0, 0, 1280, 960, [0, 0, 0, 255]);
    draw_options_screen(&menu_ps2, &font, &mut rast_ps2);
    image::save_buffer(
        std::path::Path::new(&out_dir).join("SH2-492_options_video_fmv_defaults.png"),
        &rast_ps2.pixels,
        rast_ps2.width as u32,
        rast_ps2.height as u32,
        image::ColorType::Rgba8,
    )
    .expect("save SH2-492_options_video_fmv_defaults.png");

    // 2. NativeEnhanced active values (row 42 ON Native, row 43 Medium 0.70 selected).
    let mut menu_native = OptionsMenu::new(AppConfig::default());
    menu_native.active_tab = OptionsTab::Video;
    menu_native.scroll_offset = 35;
    menu_native.selected_index = 43;
    menu_native.adjust_value(1);
    menu_native.selected_index = 44;
    menu_native.adjust_value(1);
    menu_native.adjust_value(1);
    let mut rast_native = TextRasterizer::new(1280, 960);
    rast_native.fill_rect(0, 0, 1280, 960, [0, 0, 0, 255]);
    draw_options_screen(&menu_native, &font, &mut rast_native);
    image::save_buffer(
        std::path::Path::new(&out_dir).join("SH2-492_options_video_fmv_active.png"),
        &rast_native.pixels,
        rast_native.width as u32,
        rast_native.height as u32,
        image::ColorType::Rgba8,
    )
    .expect("save SH2-492_options_video_fmv_active.png");

    // 3. VanillaPc bypass disclosure (row 42 ON (Off on PC FMV), row 43 Medium (PC 1:1 Off)).
    let mut cfg_pc = AppConfig::default();
    cfg_pc.video.fmv_source = FmvCutsceneSource::VanillaPc;
    let mut menu_pc = OptionsMenu::new(cfg_pc);
    menu_pc.active_tab = OptionsTab::Video;
    menu_pc.scroll_offset = 35;
    menu_pc.selected_index = 43;
    menu_pc.adjust_value(1);
    menu_pc.selected_index = 44;
    menu_pc.adjust_value(1);
    menu_pc.adjust_value(1);
    let mut rast_pc = TextRasterizer::new(1280, 960);
    rast_pc.fill_rect(0, 0, 1280, 960, [0, 0, 0, 255]);
    draw_options_screen(&menu_pc, &font, &mut rast_pc);
    image::save_buffer(
        std::path::Path::new(&out_dir).join("SH2-492_options_video_fmv_pc_bypass.png"),
        &rast_pc.pixels,
        rast_pc.width as u32,
        rast_pc.height as u32,
        image::ColorType::Rgba8,
    )
    .expect("save SH2-492_options_video_fmv_pc_bypass.png");
}
