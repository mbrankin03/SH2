//! Enhanced presets, Mod Manager tab, FMV source, and HDR Calibration Wizard tests.

use super::super::*;

#[test]
fn test_enhanced_tab_version_presets_and_custom_detection() {
    use sh2_core::config::{
        EnhancedPreset, FogQuality, LightingProfile, ShadowQualityMode, SpatialAudioMode,
        WorldTextureQuality,
    };

    let mut menu = OptionsMenu::new(AppConfig::default());
    menu.active_tab = OptionsTab::Enhanced;
    assert_eq!(menu.item_count(), 26);
    assert!(!menu.draft_config.game.enable_secondary_physics);
    assert!(!menu.draft_config.game.enable_foot_ik);
    assert!(!menu.draft_config.game.enable_hit_reaction_springs);
    assert!(!menu.draft_config.game.enable_corpse_ragdoll);
    assert!(!menu.draft_config.game.enable_persistent_blood_decals);
    assert!(!menu.draft_config.game.enable_unlimited_save_slots);
    assert!(!menu.draft_config.game.enable_quicksave_autosave);
    assert!(!menu.draft_config.game.enable_save_thumbnails);
    assert!(!menu.draft_config.game.enable_free_item_orbit);
    assert!(!menu.draft_config.audio.enable_dynamic_room_acoustics);

    // Row 0: Version Preset snaps to PS2 Authentic (1:1 Original)
    menu.selected_index = 0;
    menu.adjust_value(1);
    assert_eq!(
        menu.draft_config.detect_enhanced_preset(),
        EnhancedPreset::Ps2Authentic
    );
    assert!(!menu.draft_config.video.aces_tonemapping);
    assert!(!menu.draft_config.game.enable_secondary_physics);
    assert_eq!(
        menu.draft_config.video.texture_quality,
        WorldTextureQuality::OriginalPs2
    );
    assert_eq!(menu.draft_config.video.fog_quality, FogQuality::ClassicPs2);
    assert_eq!(
        menu.draft_config.video.shadow_quality,
        ShadowQualityMode::ClassicPs2Stencil
    );
    assert_eq!(
        menu.draft_config.video.lighting_profile,
        LightingProfile::Ps2Authentic
    );
    assert_eq!(
        menu.draft_config.audio.spatial_audio_mode,
        SpatialAudioMode::ClassicPs2Stereo
    );
    assert!(!menu.draft_config.audio.enable_acoustic_occlusion);
    assert!(!menu.draft_config.audio.enable_dynamic_room_acoustics);

    // Next preset: SH2:EE
    menu.adjust_value(1);
    assert_eq!(
        menu.draft_config.detect_enhanced_preset(),
        EnhancedPreset::Sh2ee
    );
    assert!(!menu.draft_config.video.aces_tonemapping);
    assert_eq!(
        menu.draft_config.video.shadow_quality,
        ShadowQualityMode::EnhancedEditionSoft
    );

    // Next preset: Native Enhanced (ACES Tonemapping & Contact GTAO default OFF for 1:1 lighting parity, SH2-412)
    menu.adjust_value(1);
    assert_eq!(
        menu.draft_config.detect_enhanced_preset(),
        EnhancedPreset::NativeEnhanced
    );
    assert!(!menu.draft_config.video.aces_tonemapping);
    assert!(!menu.draft_config.video.contact_gtao);
    assert_eq!(
        menu.draft_config.video.shadow_quality,
        ShadowQualityMode::NativePcss
    );
    assert_eq!(
        menu.draft_config.audio.spatial_audio_mode,
        SpatialAudioMode::BinauralHrtf
    );
    assert!(menu.draft_config.game.enable_secondary_physics);
    assert!(menu.draft_config.game.enable_foot_ik);
    assert!(menu.draft_config.game.enable_persistent_blood_decals);
    assert!(menu.draft_config.audio.enable_dynamic_room_acoustics);

    // Toggling ACES Tonemapping (row 11) switches Version Preset to Custom (Mixed)
    menu.selected_index = 11;
    assert_eq!(menu.item_display(11).unwrap().0, "ACES Tonemapping");
    menu.adjust_value(1);
    assert!(menu.draft_config.video.aces_tonemapping);
    assert_eq!(
        menu.draft_config.detect_enhanced_preset(),
        EnhancedPreset::Custom
    );
    menu.adjust_value(1);
    assert!(!menu.draft_config.video.aces_tonemapping);
    assert_eq!(
        menu.draft_config.detect_enhanced_preset(),
        EnhancedPreset::NativeEnhanced
    );

    // Toggling Dynamic Room Acoustics (row 12) switches Version Preset to Custom (Mixed)
    menu.selected_index = 12;
    assert_eq!(menu.item_display(12).unwrap().0, "Dynamic Room Acoustics");
    menu.adjust_value(1);
    assert!(!menu.draft_config.audio.enable_dynamic_room_acoustics);
    assert_eq!(
        menu.draft_config.detect_enhanced_preset(),
        EnhancedPreset::Custom
    );
    menu.adjust_value(1);
    assert!(menu.draft_config.audio.enable_dynamic_room_acoustics);
    assert_eq!(
        menu.draft_config.detect_enhanced_preset(),
        EnhancedPreset::NativeEnhanced
    );

    // Toggling Hit-Reaction Springs (row 22) switches Version Preset to Custom (Mixed)
    menu.selected_index = 22;
    assert_eq!(menu.item_display(22).unwrap().0, "Hit-Reaction Springs");
    menu.adjust_value(1);
    assert!(menu.draft_config.game.enable_hit_reaction_springs);
    assert_eq!(
        menu.draft_config.detect_enhanced_preset(),
        EnhancedPreset::Custom
    );
    menu.adjust_value(1);
    assert!(!menu.draft_config.game.enable_hit_reaction_springs);
    assert_eq!(
        menu.draft_config.detect_enhanced_preset(),
        EnhancedPreset::NativeEnhanced
    );

    // Toggling Corpse Ragdoll (Dead) (row 23) switches Version Preset to Custom (Mixed)
    menu.selected_index = 23;
    assert_eq!(menu.item_display(23).unwrap().0, "Corpse Ragdoll (Dead)");
    menu.adjust_value(1);
    assert!(menu.draft_config.game.enable_corpse_ragdoll);
    assert_eq!(
        menu.draft_config.detect_enhanced_preset(),
        EnhancedPreset::Custom
    );
    menu.adjust_value(1);
    assert!(!menu.draft_config.game.enable_corpse_ragdoll);
    assert_eq!(
        menu.draft_config.detect_enhanced_preset(),
        EnhancedPreset::NativeEnhanced
    );
    // When both audio packs are detected, rows 24 and 25 shift cleanly after row 23.
    menu.audio_pack_status.sh2ee_lossless_present = true;
    menu.audio_pack_status.ps2_original_present = true;
    assert_eq!(menu.item_display(24).unwrap().0, "Audio Pack");
    assert_eq!(menu.item_display(25).unwrap().0, "Credits & Attribution");

    // Toggling Secondary Cloth Physics (row 10) switches Version Preset to Custom (Mixed)
    menu.selected_index = 10;
    menu.adjust_value(1);
    assert!(!menu.draft_config.game.enable_secondary_physics);
    assert_eq!(
        menu.draft_config.detect_enhanced_preset(),
        EnhancedPreset::Custom
    );

    // Toggling an individual setting switches Version Preset display to Custom (Mixed)
    menu.selected_index = 4; // Shadow Mode
    menu.adjust_value(1);
    assert_eq!(
        menu.draft_config.detect_enhanced_preset(),
        EnhancedPreset::Custom
    );
}

#[test]
fn test_sh2_29_mods_tab_toggle_and_priority_reorder() {
    let mut menu = OptionsMenu::new(AppConfig::default());
    menu.set_mods(vec![
        ModUiEntry {
            id: "mod_a".into(),
            name: "Mod A".into(),
            author: "Author A".into(),
            version: "1.0".into(),
            description: "First mod".into(),
            override_count: 5,
            enabled: true,
            priority: 2,
            is_zip: false,
        },
        ModUiEntry {
            id: "mod_b".into(),
            name: "Mod B".into(),
            author: "Author B".into(),
            version: "2.0".into(),
            description: "Second mod".into(),
            override_count: 3,
            enabled: true,
            priority: 1,
            is_zip: true,
        },
    ]);

    menu.active_tab = OptionsTab::Mods;
    menu.selected_index = 0;
    assert_eq!(menu.item_count(), 2);
    let (label, val) = menu.item_display_cow(0).unwrap();
    assert_eq!(label, "Mod A");
    assert!(val.contains("ENABLED") && val.contains("#1"));

    // Toggle Mod A off
    assert_eq!(menu.adjust_value(1), OptionsSoundCue::ValueChange);
    assert!(!menu.mods[0].enabled);
    assert!(!menu.draft_config.mods.entries[0].enabled);

    // Move Mod A down in priority
    assert_eq!(menu.move_selected_mod(1), OptionsSoundCue::ValueChange);
    assert_eq!(menu.selected_index, 1);
    assert_eq!(menu.mods[0].id, "mod_b");
    assert_eq!(menu.mods[1].id, "mod_a");
    assert!(menu.mods[0].priority > menu.mods[1].priority);
}

#[test]
fn test_sh2_90_video_fmv_source_option_and_ps2_preset() {
    let mut menu = OptionsMenu::new(AppConfig::default());
    menu.active_tab = OptionsTab::Video;
    menu.selected_index = 21;
    let (label, val) = menu.item_display(21).unwrap();
    assert_eq!(label, "FMV Cutscene Source");
    assert_eq!(val, "SH2:EE 1080p60 (Bink)");

    menu.adjust_value(1);
    assert_eq!(
        menu.draft_config.video.fmv_source,
        sh2_core::config::FmvCutsceneSource::OgHqPs2Masters
    );

    let mut ps2_cfg = AppConfig::default();
    ps2_cfg.apply_enhanced_preset(sh2_core::config::EnhancedPreset::Ps2Authentic);
    assert_eq!(
        ps2_cfg.video.fmv_source,
        sh2_core::config::FmvCutsceneSource::VanillaPc
    );
}

#[test]
fn hdr_wizard_3column_renders_and_adjusts_all_rows() {
    let font = crate::atlas_font::AtlasFont::load_embedded();
    let mut menu = OptionsMenu::new(AppConfig::default());
    menu.sub_screen = OptionsSubScreen::HdrCalibrationWizard;
    menu.hdr_wizard_row = 2;

    assert!(super::super::hdr_wizard::adjust_hdr_wizard_row(
        &mut menu, 1
    ));
    assert_eq!(menu.draft_config.game.brightness_level, 4);

    menu.hdr_wizard_row = 1;
    assert!(super::super::hdr_wizard::adjust_hdr_wizard_row(
        &mut menu, 1
    ));
    assert_eq!(menu.draft_config.video.hdr_peak_nits, 1100);

    menu.hdr_wizard_row = 2;
    let mut rast = crate::font::TextRasterizer::new(1920, 1080);
    super::super::hdr_wizard::draw_hdr_calibration_wizard(&menu, &font, &mut rast);
    let non_zero = rast
        .pixels
        .as_chunks::<4>()
        .0
        .iter()
        .filter(|p| p[3] > 0)
        .count();
    assert_eq!(non_zero, 1920 * 1080);
}

#[test]
fn test_sh2_301_world_fixes_row_toggle_and_install_gating() {
    use sh2_assets::Sh2eeInstallStatus;
    use sh2_core::config::EnhancedPreset;

    // 1. Without sh2e/ installed: row 21 shows LOCKED (Requires SH2:EE) and cannot be toggled.
    let mut cfg = AppConfig::default();
    cfg.apply_enhanced_preset(EnhancedPreset::Ps2Authentic);
    let mut menu = OptionsMenu::new(cfg);
    menu.set_sh2ee_install_status(&Sh2eeInstallStatus::default(), None);
    menu.active_tab = OptionsTab::Enhanced;
    menu.selected_index = 21;

    let (label, val) = menu.item_display(21).expect("World Fixes row");
    assert_eq!(label, "World Fixes (SH2:EE)");
    assert_eq!(val, "LOCKED (Requires SH2:EE)");
    assert_eq!(menu.adjust_value(1), OptionsSoundCue::None);
    assert!(!menu.draft_config.game.enable_sh2ee_world_fixes);

    // 2. With sh2e/ installed: PS2 Authentic shows OFF (PS2 1:1), toggling enables ON (SH2:EE).
    let installed = Sh2eeInstallStatus {
        sh2e_dir_present: true,
        ..Sh2eeInstallStatus::default()
    };
    menu.set_sh2ee_install_status(&installed, None);
    let (_, val_off) = menu.item_display(21).expect("World Fixes row");
    assert_eq!(val_off, "OFF (PS2 1:1)");

    assert_eq!(menu.adjust_value(1), OptionsSoundCue::ValueChange);
    assert!(menu.draft_config.game.enable_sh2ee_world_fixes);
    let (_, val_on) = menu.item_display(21).expect("World Fixes row");
    assert_eq!(val_on, "ON (SH2:EE)");
    assert_eq!(
        menu.draft_config.detect_enhanced_preset(),
        EnhancedPreset::Custom
    );

    // Toggling back returns to OFF (PS2 1:1) and restores Ps2Authentic preset detection.
    assert_eq!(menu.adjust_value(-1), OptionsSoundCue::ValueChange);
    assert!(!menu.draft_config.game.enable_sh2ee_world_fixes);
    assert_eq!(
        menu.draft_config.detect_enhanced_preset(),
        EnhancedPreset::Ps2Authentic
    );

    // Optional Layer 4 visual proof PNG export when `SH2_PREVIEW_OUT` is set.
    if let Ok(out_dir) = std::env::var("SH2_PREVIEW_OUT") {
        let _ = std::fs::create_dir_all(&out_dir);
        let font = crate::atlas_font::AtlasFont::load_embedded();
        menu.scroll_offset = 14;
        menu.selected_index = 21;

        // Snapshot A: OFF (PS2 1:1) with sh2e/ installed
        let mut rast_off = crate::font::TextRasterizer::new(1280, 960);
        draw_options_screen(&menu, &font, &mut rast_off);
        let _ = image::save_buffer(
            format!("{out_dir}/sh2_301_world_fixes_off_ps2.png"),
            &rast_off.pixels,
            rast_off.width as u32,
            rast_off.height as u32,
            image::ColorType::Rgba8,
        );

        // Snapshot B: ON (SH2:EE)
        menu.adjust_value(1);
        let mut rast_on = crate::font::TextRasterizer::new(1280, 960);
        draw_options_screen(&menu, &font, &mut rast_on);
        let _ = image::save_buffer(
            format!("{out_dir}/sh2_301_world_fixes_on_sh2ee.png"),
            &rast_on.pixels,
            rast_on.width as u32,
            rast_on.height as u32,
            image::ColorType::Rgba8,
        );

        // Snapshot C: LOCKED (Requires SH2:EE) when sh2e/ is absent
        menu.set_sh2ee_install_status(&Sh2eeInstallStatus::default(), None);
        let mut rast_locked = crate::font::TextRasterizer::new(1280, 960);
        draw_options_screen(&menu, &font, &mut rast_locked);
        let _ = image::save_buffer(
            format!("{out_dir}/sh2_301_world_fixes_locked.png"),
            &rast_locked.pixels,
            rast_locked.width as u32,
            rast_locked.height as u32,
            image::ColorType::Rgba8,
        );
    }
}
