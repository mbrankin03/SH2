//! Unit tests for the `SH2-298` Handheld / Low-RAM Mode toggle in `OptionsTab::Video`.

use super::super::{OptionsMenu, OptionsTab};
use sh2_core::config::{
    AppConfig, EnhancedPreset, InternalResolution, OutdoorStreamingMode, ShadowQualityMode,
    WorldTextureQuality,
};

#[test]
fn video_tab_handheld_low_ram_toggle_applies_low_vram_profile() {
    let mut cfg = AppConfig::default();
    cfg.apply_enhanced_preset(EnhancedPreset::NativeEnhanced);
    let mut menu = OptionsMenu::new(cfg);
    menu.active_tab = OptionsTab::Video;
    menu.selected_index = 38;

    let (label, value) = menu.item_display(38).expect("row 38 exists");
    assert_eq!(label, "Handheld / Low-RAM Mode");
    assert_eq!(value, "OFF (Desktop)");

    menu.adjust_value(1);
    assert!(menu.draft_config.video.handheld_low_ram_mode);
    assert_eq!(
        menu.item_display(38).expect("row 38").1,
        "ON (720p / Low-VRAM)"
    );
    assert_eq!(
        menu.draft_config.video.resolution,
        InternalResolution::Res720p
    );
    assert_eq!(
        menu.draft_config.video.outdoor_streaming_mode,
        OutdoorStreamingMode::ClassicPs2LoadBg2x2
    );
    assert_eq!(
        menu.draft_config.video.texture_quality,
        WorldTextureQuality::Sh2eeHd
    );
    assert_eq!(
        menu.draft_config.video.shadow_quality,
        ShadowQualityMode::EnhancedEditionSoft
    );
    assert_eq!(
        menu.draft_config.video.anti_aliasing,
        sh2_core::config::AntiAliasingMode::SmaaHigh
    );
    assert!(!menu.draft_config.video.clustered_lighting);
    assert!(!menu.draft_config.video.contact_gtao);
    assert!(!menu.draft_config.video.volumetric_light);
    assert!(!menu.draft_config.video.enable_water_reflections);

    // Toggling off clears the flag cleanly.
    menu.adjust_value(1);
    assert!(!menu.draft_config.video.handheld_low_ram_mode);
    assert_eq!(menu.item_display(38).expect("row 38").1, "OFF (Desktop)");
}
