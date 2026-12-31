//! Options UI tests for `SH2-515` Video tab row 45 (`Seamless Door Streaming`).

use std::borrow::Cow;

use super::super::render::{fit_value_font_size, option_help_text, VALUE_RIGHT_MARGIN_V};
use super::super::{OptionsMenu, OptionsSoundCue, OptionsTab};
use crate::atlas_font::AtlasFont;
use sh2_core::config::{AppConfig, EnhancedPreset};

#[test]
fn video_tab_row_45_defaults_off_toggles_and_respects_presets_and_low_ram() {
    let mut menu = OptionsMenu::new(AppConfig::default());
    menu.active_tab = OptionsTab::Video;
    assert_eq!(menu.item_count(), 46);
    assert_eq!(
        menu.item_display(45),
        Some(("Seamless Door Streaming", Cow::Borrowed("OFF (PS2 Fade)")))
    );
    assert!(!menu.draft_config.video.seamless_door_streaming);

    menu.selected_index = 45;
    assert_eq!(menu.adjust_value(1), OptionsSoundCue::ValueChange);
    assert!(menu.draft_config.video.seamless_door_streaming);
    assert_eq!(
        menu.item_display(45).expect("row 45").1,
        "ON (Warm Cross-Fade)"
    );
    assert_eq!(
        menu.draft_config.detect_enhanced_preset(),
        EnhancedPreset::Custom
    );

    menu.draft_config.video.handheld_low_ram_mode = true;
    assert_eq!(
        menu.item_display(45).expect("row 45").1,
        "ON (Off in Low-RAM)"
    );

    menu.draft_config
        .apply_enhanced_preset(EnhancedPreset::Ps2Authentic);
    assert!(!menu.draft_config.video.seamless_door_streaming);
    assert_eq!(
        menu.draft_config.detect_enhanced_preset(),
        EnhancedPreset::Ps2Authentic
    );

    menu.draft_config.video.seamless_door_streaming = true;
    menu.draft_config
        .apply_enhanced_preset(EnhancedPreset::Sh2ee);
    assert!(!menu.draft_config.video.seamless_door_streaming);
    assert_eq!(
        menu.draft_config.detect_enhanced_preset(),
        EnhancedPreset::Sh2ee
    );
}

#[test]
fn video_tab_row_45_fits_options_columns() {
    let font = AtlasFont::load_embedded();
    let labels = ["Seamless Door Streaming", "* Seamless Door Streaming"];
    let values = [
        "OFF (PS2 Fade)",
        "ON (Warm Cross-Fade)",
        "ON (Off in Low-RAM)",
    ];
    let help = option_help_text(OptionsTab::Video, "Seamless Door Streaming");

    for &(w, h) in &[(1280.0f32, 720.0f32), (1920.0f32, 1440.0f32)] {
        let scale_y = h / 448.0;
        let label_size = (22.5 * scale_y).round().max(14.0) as usize;
        let min_val_size = (14.0 * scale_y).round().max(11.0) as usize;
        let max_label_w = ((240.0 - 29.0) * scale_y).round() as usize;
        let max_val_w = ((468.0 - VALUE_RIGHT_MARGIN_V - 270.0) * scale_y).round() as usize;
        let max_help_w = (400.0 * scale_y).round().max(64.0) as usize;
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
                "Value {val:?} overflowed value column ({vw} > {max_val_w} at {w}x{h})"
            );
        }
        let fitted_help =
            fit_value_font_size(&font, help, help_base_size, help_min_size, max_help_w);
        let hw = font.text_width(help, fitted_help);
        assert!(
            hw <= max_help_w,
            "Help text {help:?} overflowed footer ({hw} > {max_help_w} at {w}x{h})"
        );
    }
}
