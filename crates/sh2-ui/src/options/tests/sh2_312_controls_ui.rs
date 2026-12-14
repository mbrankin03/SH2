//! Controls tab UI clarity & SH2-312 modern FPS toggle tests + offscreen visual proof snapshots.

use super::super::*;
use crate::atlas_font::AtlasFont;
use crate::font::TextRasterizer;
use sh2_core::config::{AppConfig, EnhancedPreset};

#[test]
fn sh2_312_controls_tab_labels_and_fps_toggles() {
    let mut cfg = AppConfig::default();
    cfg.apply_enhanced_preset(EnhancedPreset::Ps2Authentic);
    let mut menu = OptionsMenu::new(cfg);

    // 1. Root Options row 4 preserves 1:1 PS2 label ("Control Type") for localized `.mes` 0x54..0x57
    menu.active_tab = OptionsTab::Root;
    let (root_lbl, _) = menu.item_display(4).expect("Root row 4");
    assert_eq!(root_lbl, "Control Type");

    // 2. Controls tab row 0 clarifies 3D Tank vs 2D Modern
    menu.active_tab = OptionsTab::Controls;
    assert_eq!(menu.item_count(), 18);
    menu.selected_index = 0;
    let (lbl0, val0) = menu.item_display(0).expect("Controls row 0");
    assert_eq!(lbl0, "Movement Style");
    assert_eq!(val0, "3D Tank (Character-Relative)");
    menu.adjust_value(1);
    assert!(!menu.draft_config.controls.tank_controls);
    assert_eq!(
        menu.item_display(0).unwrap().1,
        "2D Modern (Camera-Relative)"
    );
    menu.adjust_value(1);
    assert!(menu.draft_config.controls.tank_controls);

    // 3. Rows 16 & 17 default OFF in strict Vanilla PS2 preset and toggle cleanly
    assert!(!menu.draft_config.controls.enable_modern_fps_aiming);
    assert!(
        !menu
            .draft_config
            .controls
            .first_person_track_event_anim_head
    );

    menu.selected_index = 16;
    assert_eq!(menu.item_display(16).unwrap().0, "Modern FPS Aiming");
    assert_eq!(menu.item_display(16).unwrap().1, "OFF (Classic PS2)");
    menu.adjust_value(1);
    assert!(menu.draft_config.controls.enable_modern_fps_aiming);
    assert_eq!(menu.item_display(16).unwrap().1, "ON (L2/R2 + Pitch)");

    menu.selected_index = 17;
    assert_eq!(menu.item_display(17).unwrap().0, "FPS Event Head Tracking");
    assert_eq!(menu.item_display(17).unwrap().1, "OFF (Classic PS2)");
    menu.adjust_value(1);
    assert!(
        menu.draft_config
            .controls
            .first_person_track_event_anim_head
    );
    assert_eq!(menu.item_display(17).unwrap().1, "ON (Follow Crouch)");

    // Optional Layer 4 visual proof snapshot rendering when `SH2_PREVIEW_OUT` is set
    if let Ok(out_dir) = std::env::var("SH2_PREVIEW_OUT") {
        let _ = std::fs::create_dir_all(&out_dir);
        let font = AtlasFont::load_embedded();

        // Snapshot A: Top of Controls tab showing Movement Style ("3D Tank (Character-Relative)")
        menu.selected_index = 0;
        menu.scroll_offset = 0;
        let mut rast_top = TextRasterizer::new(1280, 960);
        draw_options_screen(&menu, &font, &mut rast_top);
        let _ = image::save_buffer(
            format!("{out_dir}/sh2_312_controls_tab_top.png"),
            &rast_top.pixels,
            rast_top.width as u32,
            rast_top.height as u32,
            image::ColorType::Rgba8,
        );

        // Snapshot B: Bottom of Controls tab showing Modern FPS Aiming & FPS Event Head Tracking
        menu.selected_index = 16;
        menu.scroll_offset = 8;
        let mut rast_fps = TextRasterizer::new(1280, 960);
        draw_options_screen(&menu, &font, &mut rast_fps);
        let _ = image::save_buffer(
            format!("{out_dir}/sh2_312_controls_tab_fps.png"),
            &rast_fps.pixels,
            rast_fps.width as u32,
            rast_fps.height as u32,
            image::ColorType::Rgba8,
        );
    }
}
