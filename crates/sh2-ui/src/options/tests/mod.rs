mod cutscene_framing;
mod enhanced_and_mods;
mod extra_options_and_remap;
mod fmv_post_filters;
mod handheld_profile;
mod loading_screen;
mod seamless_door;
mod sh2_312_controls_ui;
mod video_native_toggles;

use super::*;
use crate::atlas_font::AtlasFont;
use crate::font::TextRasterizer;
use sh2_core::config::InternalResolution;

#[test]
fn test_options_tab_switching_and_editing() {
    let original = AppConfig::default();
    let mut menu = OptionsMenu::new(original);

    assert_eq!(menu.active_tab, OptionsTab::Root);
    assert_eq!(menu.item_count(), 11);
    menu.navigate_vertical(1); // Advanced Options
    assert!(menu.enter_submenu());
    assert_eq!(menu.active_tab, OptionsTab::Video);
    assert_eq!(menu.item_count(), 46);

    // Verify Low-Latency Pacing toggle (index 4, `SH2-329`: default OFF)
    menu.selected_index = 4;
    assert_eq!(
        menu.item_display(4),
        Some(("Low-Latency Pacing", std::borrow::Cow::Borrowed("OFF")))
    );
    assert!(!menu.draft_config.video.low_latency_mode);
    menu.adjust_value(1);
    assert!(menu.draft_config.video.low_latency_mode);
    assert_eq!(
        menu.item_display(4),
        Some(("Low-Latency Pacing", std::borrow::Cow::Borrowed("ON")))
    );
    menu.adjust_value(-1);
    assert!(!menu.draft_config.video.low_latency_mode);

    // Verify Font Renderer toggle (index 35, `SH2-124`)
    menu.selected_index = 35;
    assert_eq!(
        menu.draft_config.video.font_renderer,
        sh2_core::config::UiFontRenderer::AuthenticBitmap
    );
    menu.adjust_value(1);
    assert_eq!(
        menu.draft_config.video.font_renderer,
        sh2_core::config::UiFontRenderer::HdVectorPalatino
    );
    menu.adjust_value(-1);
    assert_eq!(
        menu.draft_config.video.font_renderer,
        sh2_core::config::UiFontRenderer::AuthenticBitmap
    );

    // Verify Clustered Multi-Light & Atlas toggle (index 34, `SH2-11`)
    menu.selected_index = 34;
    assert!(!menu.draft_config.video.clustered_lighting);
    menu.adjust_value(1);
    assert!(menu.draft_config.video.clustered_lighting);
    menu.adjust_value(-1);
    assert!(!menu.draft_config.video.clustered_lighting);

    // Verify 3-Column HDR & Display Calibration Wizard launch & row navigation (index 33, `SH2-97`)
    menu.selected_index = 33;
    assert_eq!(menu.adjust_value(1), OptionsSoundCue::CursorMove);
    assert_eq!(menu.sub_screen, OptionsSubScreen::HdrCalibrationWizard);
    assert_eq!(menu.hdr_wizard_row, 0);
    assert_eq!(menu.navigate_vertical(1), OptionsSoundCue::CursorMove);
    assert_eq!(menu.hdr_wizard_row, 1);
    assert!(menu.close_sub_screen());
    assert_eq!(menu.sub_screen, OptionsSubScreen::None);

    // Verify HDR & QD-OLED Care toggles (indices 28..=32, `SH2-97`)
    menu.selected_index = 28;
    assert!(!menu.draft_config.video.hdr_output);
    menu.adjust_value(1);
    assert!(menu.draft_config.video.hdr_output);
    menu.adjust_value(-1);
    assert!(!menu.draft_config.video.hdr_output);

    menu.selected_index = 29;
    assert_eq!(menu.draft_config.video.hdr_peak_nits, 1000);
    menu.adjust_value(1);
    assert_eq!(menu.draft_config.video.hdr_peak_nits, 1100);
    menu.adjust_value(-1);
    assert_eq!(menu.draft_config.video.hdr_peak_nits, 1000);

    menu.selected_index = 30;
    assert_eq!(menu.draft_config.video.hdr_paper_white_nits, 200);
    menu.adjust_value(1);
    assert_eq!(menu.draft_config.video.hdr_paper_white_nits, 225);
    menu.adjust_value(-1);
    assert_eq!(menu.draft_config.video.hdr_paper_white_nits, 200);

    menu.selected_index = 31;
    assert!(!menu.draft_config.video.oled_care_mode);
    menu.adjust_value(1);
    assert!(menu.draft_config.video.oled_care_mode);
    menu.adjust_value(-1);
    assert!(!menu.draft_config.video.oled_care_mode);

    menu.selected_index = 32;
    assert!(!menu.draft_config.video.oled_pillarbar_guard);
    menu.adjust_value(1);
    assert!(menu.draft_config.video.oled_pillarbar_guard);
    menu.adjust_value(-1);
    assert!(!menu.draft_config.video.oled_pillarbar_guard);

    // Verify Pre-Grain SMAA / 4x MSAA + A2C & Film Grain Style toggles (indices 26 & 27, `SH2-86`, `SH2-433`)
    menu.selected_index = 26;
    assert_eq!(
        menu.draft_config.video.anti_aliasing,
        sh2_core::config::AntiAliasingMode::Off
    );
    menu.adjust_value(1);
    assert_eq!(
        menu.draft_config.video.anti_aliasing,
        sh2_core::config::AntiAliasingMode::SmaaLow
    );
    menu.adjust_value(1);
    assert_eq!(
        menu.draft_config.video.anti_aliasing,
        sh2_core::config::AntiAliasingMode::SmaaHigh
    );
    menu.adjust_value(1);
    assert_eq!(
        menu.draft_config.video.anti_aliasing,
        sh2_core::config::AntiAliasingMode::SmaaUltra
    );
    menu.adjust_value(1);
    assert_eq!(
        menu.draft_config.video.anti_aliasing,
        sh2_core::config::AntiAliasingMode::Msaa4x
    );
    menu.adjust_value(1);
    assert_eq!(
        menu.draft_config.video.anti_aliasing,
        sh2_core::config::AntiAliasingMode::Msaa8x
    );
    menu.adjust_value(1);
    assert_eq!(
        menu.draft_config.video.anti_aliasing,
        sh2_core::config::AntiAliasingMode::Off
    );
    menu.adjust_value(-1);
    assert_eq!(
        menu.draft_config.video.anti_aliasing,
        sh2_core::config::AntiAliasingMode::Msaa8x
    );
    menu.adjust_value(-1);
    assert_eq!(
        menu.draft_config.video.anti_aliasing,
        sh2_core::config::AntiAliasingMode::Msaa4x
    );
    menu.adjust_value(-1);
    menu.adjust_value(-1);
    menu.adjust_value(-1);
    menu.adjust_value(-1);
    assert_eq!(
        menu.draft_config.video.anti_aliasing,
        sh2_core::config::AntiAliasingMode::Off
    );

    menu.selected_index = 27;
    assert_eq!(
        menu.draft_config.video.film_grain_style,
        sh2_core::config::FilmGrainStyle::Ps2Classic448p
    );
    menu.adjust_value(1);
    assert_eq!(
        menu.draft_config.video.film_grain_style,
        sh2_core::config::FilmGrainStyle::Sh2EeVirtualScaled
    );
    menu.adjust_value(1);
    assert_eq!(
        menu.draft_config.video.film_grain_style,
        sh2_core::config::FilmGrainStyle::Sh2EeNative128px
    );
    menu.adjust_value(1);
    assert_eq!(
        menu.draft_config.video.film_grain_style,
        sh2_core::config::FilmGrainStyle::Ps2Classic448p
    );

    // Verify Contact GTAO toggle (index 25, `SH2-102`: default OFF for strict 1:1 PS2/SH2:EE)
    menu.selected_index = 25;
    assert!(!menu.draft_config.video.contact_gtao);
    menu.adjust_value(1);
    assert!(menu.draft_config.video.contact_gtao);
    menu.adjust_value(-1);
    assert!(!menu.draft_config.video.contact_gtao);

    // Verify Forward Fog Drift toggle (index 24, `SH2-229`: default OFF for strict 1:1 PS2)
    menu.selected_index = 24;
    assert!(!menu.draft_config.video.enable_forward_fog_parallax);
    menu.adjust_value(1);
    assert!(menu.draft_config.video.enable_forward_fog_parallax);
    menu.adjust_value(-1);
    assert!(!menu.draft_config.video.enable_forward_fog_parallax);

    // Verify Water Quality 3-tier selector (index 22, `SH2-104`) and Rain Particles toggle (index 23, `SH2-119`)
    menu.selected_index = 22;
    assert_eq!(
        menu.draft_config.video.water_quality,
        sh2_core::config::WaterQualityMode::ClassicPs2
    );
    menu.adjust_value(1);
    assert_eq!(
        menu.draft_config.video.water_quality,
        sh2_core::config::WaterQualityMode::EnhancedEdition
    );
    menu.adjust_value(-1);
    assert_eq!(
        menu.draft_config.video.water_quality,
        sh2_core::config::WaterQualityMode::ClassicPs2
    );
    menu.selected_index = 23;
    assert!(!menu.draft_config.video.enable_enhanced_rain);
    menu.adjust_value(1);
    assert!(menu.draft_config.video.enable_enhanced_rain);
    menu.adjust_value(-1);
    assert!(!menu.draft_config.video.enable_enhanced_rain);

    // Verify Cutaway & Puzzle Quality 3-tier selector (index 19) and Aspect Scaling (index 20)
    menu.selected_index = 19;
    assert_eq!(
        menu.item_display(19),
        Some((
            "Cutaway & Puzzle Quality",
            std::borrow::Cow::Borrowed("SH2:EE HD (2048x2048)")
        ))
    );
    menu.adjust_value(1);
    assert_eq!(
        menu.draft_config.video.cutaway_quality,
        sh2_core::CutawayQuality::OriginalPs2
    );
    menu.adjust_value(1);
    assert_eq!(
        menu.draft_config.video.cutaway_quality,
        sh2_core::CutawayQuality::Ai4kMaster
    );
    menu.selected_index = 20;
    menu.adjust_value(1);
    assert_eq!(
        menu.draft_config.video.cutaway_aspect_mode,
        sh2_core::CutawayAspectMode::Fit4x3Pillarbox
    );
    menu.discard_changes();
    menu.selected_index = 0;

    // Adjust Resolution (Native -> 720p -> 1080p)
    menu.adjust_value(1);
    assert_eq!(
        menu.draft_config.video.resolution,
        InternalResolution::Res720p
    );
    menu.adjust_value(1);
    assert_eq!(
        menu.draft_config.video.resolution,
        InternalResolution::Res1080p
    );
    assert!(menu.is_dirty);

    // Switch to Audio Tab
    menu.switch_tab(true);
    assert_eq!(menu.active_tab, OptionsTab::Audio);
    assert_eq!(menu.selected_index, 0);

    // Adjust Master Volume: 16 discrete PS2 levels (15 -> 14 = 14/15)
    menu.adjust_value(-1);
    assert!((menu.draft_config.audio.master_volume - (14.0 / 15.0)).abs() < 0.001);

    // Discard changes
    menu.discard_changes();
    assert!(!menu.is_dirty);
    assert_eq!(
        menu.draft_config.video.resolution,
        InternalResolution::Native
    );
}

#[test]
fn test_ps2_options_subscreens_and_extra_options() {
    use sh2_core::config::{BloodColor, RetreatTurnMode, ViewControlMode, WalkRunControlMode};

    let mut menu = OptionsMenu::new(AppConfig::default());
    let font = AtlasFont::load_embedded();
    let mut rast = TextRasterizer::new(640, 480);

    // 1. Brightness Calibration (`bright_main` 0x00212ec0, 0..=7, default 3)
    menu.open_sub_screen(OptionsSubScreen::BrightnessCalibration);
    assert_eq!(menu.draft_config.game.brightness_level, 3);
    menu.adjust_value(1);
    assert_eq!(menu.draft_config.game.brightness_level, 4);
    draw_options_screen(&menu, &font, &mut rast);
    assert!(rast.pixels.chunks(4).any(|p| p[3] > 0));
    menu.handle_subscreen_confirm();
    assert_eq!(menu.sub_screen, OptionsSubScreen::None);

    // 2. Controller Config (`config_main` 0x00213a50, Type 1/2/3 + conflict check; defaults to US/EU Type 2)
    menu.open_sub_screen(OptionsSubScreen::ControllerConfig);
    menu.adjust_value(1); // Type 2 -> Type 3
    menu.handle_subscreen_confirm();
    assert_eq!(
        menu.draft_config.controls.ps2_bindings.preset,
        ControllerPreset::Type3
    );
    rast.clear();
    draw_options_screen(&menu, &font, &mut rast);
    assert!(rast.pixels.chunks(4).any(|p| p[3] > 0));
    assert!(menu.close_sub_screen());

    // 3. PS2 Extra Options in Game tab (Auto Load, Blood Color, View Control, Retreat Turn, Walk/Run)
    menu.active_tab = OptionsTab::Game;
    menu.selected_index = 7;
    menu.adjust_value(1);
    assert!(menu.draft_config.game.auto_load);
    menu.selected_index = 8;
    menu.adjust_value(1);
    assert_eq!(menu.draft_config.game.blood_color, BloodColor::Green);
    menu.selected_index = 9;
    menu.adjust_value(1);
    assert_eq!(
        menu.draft_config.game.view_control,
        ViewControlMode::Reverse
    );
    menu.selected_index = 10;
    menu.adjust_value(1);
    assert_eq!(
        menu.draft_config.game.retreat_turn,
        RetreatTurnMode::Reverse
    );
    menu.selected_index = 11;
    menu.adjust_value(1);
    assert_eq!(
        menu.draft_config.game.walk_run_control,
        WalkRunControlMode::Reverse
    );
}

#[test]
fn test_options_rendering_with_atlas_font() {
    let original = AppConfig::default();
    let menu = OptionsMenu::new(original);
    let font = AtlasFont::load_embedded();
    let mut rast = TextRasterizer::new(640, 480);

    draw_options_screen(&menu, &font, &mut rast);
    assert!(rast.pixels.chunks(4).any(|p| p[3] > 0));

    let _ = image::save_buffer(
        "/tmp/rendered_options_test.png",
        &rast.pixels,
        640,
        480,
        image::ExtendedColorType::Rgba8,
    );
}

#[test]
fn test_sh2_93_controls_tab_camera_mode_fov_and_sway_options() {
    use sh2_core::config::{CameraCyclePreset, GameplayCameraMode, OtsShoulderSide};

    let mut menu = OptionsMenu::new(AppConfig::default());
    menu.active_tab = OptionsTab::Controls;
    assert_eq!(menu.item_count(), 18);

    // Camera Mode: ClassicPs2Rail -> OverTheShoulder -> FirstPerson
    menu.selected_index = 5;
    menu.adjust_value(1);
    assert_eq!(
        menu.draft_config.controls.default_camera_mode,
        GameplayCameraMode::OverTheShoulder
    );
    menu.adjust_value(1);
    assert_eq!(
        menu.draft_config.controls.default_camera_mode,
        GameplayCameraMode::FirstPerson
    );

    // R3 Cycle Preset & OTS Shoulder
    menu.selected_index = 6;
    menu.adjust_value(1);
    assert_eq!(
        menu.draft_config.controls.camera_cycle_preset,
        CameraCyclePreset::ClassicAndOts
    );
    menu.selected_index = 7;
    menu.adjust_value(1);
    assert_eq!(
        menu.draft_config.controls.ots_shoulder,
        OtsShoulderSide::Left
    );

    // First-Person FOV (75 -> 80) & Sway toggle
    menu.selected_index = 9;
    menu.adjust_value(1);
    assert_eq!(menu.draft_config.controls.first_person_fov_deg, 80);
    menu.selected_index = 10;
    menu.adjust_value(1);
    assert!(!menu.draft_config.controls.first_person_head_bob);

    // Widescreen Rail Clearance (`SH2-169`)
    menu.selected_index = 15;
    menu.adjust_value(1);
    assert_eq!(
        menu.draft_config.controls.widescreen_rail_clearance,
        sh2_core::widescreen_rail::WidescreenClearanceMode::DynamicAspectScaled
    );
}
