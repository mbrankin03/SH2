use super::*;
use sh2_core::config::FmvCutsceneSource;
use sh2_core::{CutsceneBorderMode, CutsceneWidescreenMode};

#[test]
fn value_right_margin_matches_arrow_gap_width_and_padding() {
    assert_eq!(VALUE_RIGHT_MARGIN_V, 21.0);
}

#[test]
fn fmv_cutscene_source_labels_fit_derived_value_column() {
    let font = AtlasFont::load_embedded();
    let all_sources = [
        FmvCutsceneSource::Auto,
        FmvCutsceneSource::Upscaled4kMp4,
        FmvCutsceneSource::Enhanced1080p60,
        FmvCutsceneSource::OgHqPs2Masters,
        FmvCutsceneSource::VanillaPc,
    ];
    for &(w, h) in &[(1280.0f32, 720.0f32), (3840.0f32, 2160.0f32)] {
        let scale_y = h / 448.0;
        let scale_x = scale_y;
        let x_offset = (w - 512.0 * scale_x) * 0.5;
        let val_left_x = (x_offset + 270.0 * scale_x).round() as usize;
        let val_right_x = (x_offset + (468.0 - VALUE_RIGHT_MARGIN_V) * scale_x).round() as usize;
        let max_val_w = val_right_x.saturating_sub(val_left_x);
        let base_size = (22.5 * scale_y).round().max(14.0) as usize;
        let min_size = (14.0 * scale_y).round().max(11.0) as usize;

        for src in all_sources {
            let fitted = fit_value_font_size(&font, src.label(), base_size, min_size, max_val_w);
            assert!(
                font.text_width(src.label(), fitted) <= max_val_w,
                "FMV label {:?} overflowed max_val_w={} at {}x{} (fitted={})",
                src.label(),
                max_val_w,
                w,
                h,
                fitted
            );
        }
    }
}

#[test]
fn cutscene_framing_and_letterbox_labels_fit_derived_value_column() {
    let font = AtlasFont::load_embedded();
    let all_widescreen = [
        CutsceneWidescreenMode::Pillarbox4x3,
        CutsceneWidescreenMode::Sh2eeZoom16x9,
        CutsceneWidescreenMode::UltrawideHorPlusSmartCull,
    ];
    let all_borders = [
        CutsceneBorderMode::Enabled,
        CutsceneBorderMode::Auto,
        CutsceneBorderMode::Disabled,
    ];
    for &(w, h) in &[(1280.0f32, 720.0f32), (3840.0f32, 2160.0f32)] {
        let scale_y = h / 448.0;
        let scale_x = scale_y;
        let x_offset = (w - 512.0 * scale_x) * 0.5;
        let val_left_x = (x_offset + 270.0 * scale_x).round() as usize;
        let val_right_x = (x_offset + (468.0 - VALUE_RIGHT_MARGIN_V) * scale_x).round() as usize;
        let max_val_w = val_right_x.saturating_sub(val_left_x);
        let base_size = (22.5 * scale_y).round().max(14.0) as usize;
        let min_size = (14.0 * scale_y).round().max(11.0) as usize;

        for label in all_widescreen
            .iter()
            .map(|m| m.label())
            .chain(all_borders.iter().map(|b| b.label()))
        {
            let fitted = fit_value_font_size(&font, label, base_size, min_size, max_val_w);
            assert!(
                font.text_width(label, fitted) <= max_val_w,
                "Cutscene option label {:?} overflowed max_val_w={} at {}x{} (fitted={})",
                label,
                max_val_w,
                w,
                h,
                fitted
            );
        }
    }
}

#[test]
fn cutscene_framing_and_letterbox_have_dedicated_help_text() {
    assert_ne!(
        option_help_text(OptionsTab::Video, "Cutscene Framing"),
        "Adjust option settings"
    );
    assert_ne!(
        option_help_text(OptionsTab::Video, "Cutscene Letterbox"),
        "Adjust option settings"
    );
}

#[test]
fn low_latency_pacing_label_values_and_help_fit_options_columns() {
    let font = AtlasFont::load_embedded();
    let help = option_help_text(OptionsTab::Video, "Low-Latency Pacing");
    assert_ne!(help, "Adjust option settings");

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
        let max_val_w = ((468.0 - VALUE_RIGHT_MARGIN_V - 270.0) * scale_x).round() as usize;
        let max_help_w = (400.0 * scale_x).round().max(64.0) as usize;
        let help_base_size = (19.0 * scale_y).round().max(12.0) as usize;
        let help_min_size = (11.0 * scale_y).round().max(9.0) as usize;

        for label in ["Low-Latency Pacing", "* Low-Latency Pacing"] {
            assert!(
                font.text_width(label, label_size) <= max_label_w,
                "Label {label:?} overflowed left column at {w}x{h}"
            );
        }
        for val in ["ON", "OFF"] {
            let fitted = fit_value_font_size(&font, val, label_size, min_val_size, max_val_w);
            assert!(
                font.text_width(val, fitted) <= max_val_w,
                "Value {val:?} overflowed value column at {w}x{h}"
            );
        }
        let fitted_help =
            fit_value_font_size(&font, help, help_base_size, help_min_size, max_help_w);
        assert!(
            font.text_width(help, fitted_help) <= max_help_w,
            "Help text {help:?} overflowed footer at {w}x{h}"
        );
    }
}

#[test]
fn fit_value_font_size_clamps_long_text_and_respects_scaled_floor() {
    let font = AtlasFont::load_embedded();
    let scale_y: f32 = 2160.0 / 448.0;
    let scale_x = scale_y;
    let mods_max_w = ((408.0 - VALUE_RIGHT_MARGIN_V - 270.0) * scale_x).round() as usize;
    let base_size = (22.5 * scale_y).round().max(14.0) as usize;
    let min_size = (14.0 * scale_y).round().max(11.0) as usize;

    let fitted = fit_value_font_size(&font, "ENABLED  Load #12", base_size, min_size, mods_max_w);
    assert!(fitted >= min_size);
    assert!(font.text_width("ENABLED  Load #12", fitted) <= mods_max_w);

    let extreme = fit_value_font_size(
        &font,
        "Extremely Long Value String That Exceeds Even Minimum Font Width",
        base_size,
        min_size,
        mods_max_w,
    );
    assert_eq!(extreme, min_size);
}

#[test]
fn all_option_help_descriptions_fit_inside_footer_panel() {
    let font = AtlasFont::load_embedded();
    let mut menu = OptionsMenu::new(sh2_core::AppConfig::default());
    let tabs = [
        OptionsTab::Root,
        OptionsTab::Video,
        OptionsTab::Audio,
        OptionsTab::Controls,
        OptionsTab::Game,
        OptionsTab::Enhanced,
    ];
    for &(w, h) in &[(1280.0f32, 720.0f32), (1920.0f32, 1440.0f32)] {
        let scale_y = h / 448.0;
        let scale_x = scale_y;
        let max_help_w = (400.0 * scale_x).round().max(64.0) as usize;
        let base_size = (19.0 * scale_y).round().max(12.0) as usize;
        let min_size = (11.0 * scale_y).round().max(9.0) as usize;
        for tab in tabs {
            menu.active_tab = tab;
            for idx in 0..menu.item_count() {
                if let Some((label, _)) = menu.item_display(idx) {
                    let text = option_help_text(tab, label);
                    let fitted = fit_value_font_size(&font, text, base_size, min_size, max_help_w);
                    assert!(
                        font.text_width(text, fitted) <= max_help_w,
                        "Help text for {tab:?}/{label:?} overflowed footer box ({} > {max_help_w} at {w}x{h}): {text:?}",
                        font.text_width(text, fitted),
                    );
                }
            }
        }
    }
}

fn count_lavender_pixels_in_rect(
    rast: &TextRasterizer,
    x0: usize,
    y0: usize,
    x1: usize,
    y1: usize,
) -> usize {
    let mut count = 0usize;
    let x_end = x1.min(rast.width);
    let y_end = y1.min(rast.height);
    for y in y0.min(y_end)..y_end {
        for x in x0.min(x_end)..x_end {
            let idx = (y * rast.width + x) * 4;
            let r = rast.pixels[idx];
            let g = rast.pixels[idx + 1];
            let b = rast.pixels[idx + 2];
            // `allow_l`/`allow_r` lavender `RGB(0xb0, 0xa0, 0xff)` blended on dark panel:
            // blue channel clearly dominates red & green.
            if b >= 0x60 && b > r.saturating_add(12) && b > g.saturating_add(16) {
                count += 1;
            }
        }
    }
    count
}

#[test]
fn selected_discrete_option_and_slider_render_lavender_arrows_while_submenu_omits_them() {
    let font = AtlasFont::load_embedded();
    let (w, h) = (1280usize, 960usize);
    let scale_x = w as f32 / 512.0;
    let scale_y = h as f32 / 448.0;

    // Helper: compute pixel band `[y0, y1)` for a Root row index (`base_y = 74`, `step_y = 25`)
    let row_y_band = |row: usize| -> (usize, usize) {
        let cy = (74.0 + row as f32 * 25.0 + 12.0) * scale_y;
        (
            (cy - 20.0 * scale_y).max(0.0) as usize,
            (cy + 20.0 * scale_y).min(h as f32) as usize,
        )
    };

    // 1. Discrete adjustable option: Root row 5 (`Vibration: Hard`)
    let mut menu = OptionsMenu::new(sh2_core::AppConfig::default());
    menu.active_tab = OptionsTab::Root;
    menu.selected_index = 5;
    menu.anim_frame = 20; // Peak pulse alpha
    let mut rast = TextRasterizer::new(w, h);
    rast.fill_rect(0, 0, w, h, [0, 0, 0, 255]);
    draw_options_screen(&menu, &font, &mut rast);
    let (y0, y1) = row_y_band(5);
    let left_x0 = (248.0 * scale_x) as usize;
    let left_x1 = (266.0 * scale_x) as usize;
    let right_x0 = (290.0 * scale_x) as usize;
    let right_x1 = (468.0 * scale_x) as usize;
    assert!(
        count_lavender_pixels_in_rect(&rast, left_x0, y0, left_x1, y1) > 40,
        "Expected left lavender arrow (`allow_l` 0x002196c0) on selected discrete option Vibration"
    );
    assert!(
        count_lavender_pixels_in_rect(&rast, right_x0, y0, right_x1, y1) > 40,
        "Expected right lavender arrow (`allow_r` 0x00219bd0) on selected discrete option Vibration"
    );

    // 2. Volume slider: Root row 8 (`Master Volume`)
    menu.selected_index = 8;
    let mut rast_slider = TextRasterizer::new(w, h);
    rast_slider.fill_rect(0, 0, w, h, [0, 0, 0, 255]);
    draw_options_screen(&menu, &font, &mut rast_slider);
    let (sy0, sy1) = row_y_band(8);
    let slider_r_x0 = (438.0 * scale_x) as usize;
    let slider_r_x1 = (456.0 * scale_x) as usize;
    assert!(
        count_lavender_pixels_in_rect(&rast_slider, left_x0, sy0, left_x1, sy1) > 40,
        "Expected left lavender arrow (`allow_l` -5) on selected Master Volume slider"
    );
    assert!(
        count_lavender_pixels_in_rect(&rast_slider, slider_r_x0, sy0, slider_r_x1, sy1) > 40,
        "Expected right lavender arrow (`allow_r` 197) on selected Master Volume slider"
    );

    // 3. Submenu launcher row: Root row 0 (`Game Options`) must NOT render `< >` arrows
    menu.selected_index = 0;
    let mut rast_sub = TextRasterizer::new(w, h);
    rast_sub.fill_rect(0, 0, w, h, [0, 0, 0, 255]);
    draw_options_screen(&menu, &font, &mut rast_sub);
    let (gy0, gy1) = row_y_band(0);
    assert_eq!(
        count_lavender_pixels_in_rect(&rast_sub, left_x0, gy0, left_x1, gy1),
        0,
        "Submenu launcher row `Game Options` must not draw left directional arrow"
    );
    assert_eq!(
        count_lavender_pixels_in_rect(&rast_sub, right_x0, gy0, right_x1, gy1),
        0,
        "Submenu launcher row `Game Options` must not draw right directional arrow"
    );
}

#[test]
fn options_render_fingerprint_varies_across_arrow_pulse_cycle() {
    let mut menu = OptionsMenu::new(sh2_core::AppConfig::default());
    menu.active_tab = OptionsTab::Root;
    menu.selected_index = 5;
    menu.anim_frame = 0;
    let fp0 = options_render_fingerprint(&menu, (1280, 960));
    menu.anim_frame = 10;
    let fp10 = options_render_fingerprint(&menu, (1280, 960));
    menu.anim_frame = 20;
    let fp20 = options_render_fingerprint(&menu, (1280, 960));
    menu.anim_frame = 40;
    let fp40 = options_render_fingerprint(&menu, (1280, 960));

    assert_ne!(fp0, fp10);
    assert_ne!(fp10, fp20);
    assert_eq!(fp0, fp40, "40-frame pulse cycle must wrap at frame 40");
}

#[test]
fn selected_row_omits_detached_bright_grey_ghost_pass() {
    let font = AtlasFont::load_embedded();
    let (w, h) = (1280usize, 960usize);
    let scale_x = w as f32 / 512.0;
    let scale_y = h as f32 / 448.0;
    let pop_dx = (2.0 * scale_x).round().max(1.0) as usize;
    let pop_dy = (2.0 * scale_y).round().max(1.0) as usize;

    let mut menu = OptionsMenu::new(sh2_core::AppConfig::default());
    menu.active_tab = OptionsTab::Root;
    menu.selected_index = 0; // "Game Options" centered row

    let mut rast = TextRasterizer::new(w, h);
    rast.fill_rect(0, 0, w, h, [0, 0, 0, 255]);
    draw_options_screen(&menu, &font, &mut rast);

    // Measure the row 0 text region: find bright white pixels of the selected pass (`r > 180`),
    // then verify that pixels shifted by `(+pop_dx, +pop_dy)` that are NOT themselves part of
    // the white glyph are NOT bright grey (`>= 0x45` luma) from a detached unselected ghost pass.
    let y0 = (68.0 * scale_y) as usize;
    let y1 = (102.0 * scale_y) as usize;
    let x0 = (150.0 * scale_x) as usize;
    let x1 = (360.0 * scale_x) as usize;
    let mut white_px = 0usize;
    let mut bright_ghost_px = 0usize;
    for y in y0..y1 {
        for x in x0..x1 {
            let idx = (y * w + x) * 4;
            if rast.pixels[idx] > 180 && rast.pixels[idx + 1] > 180 && rast.pixels[idx + 2] > 180 {
                white_px += 1;
                let gx = x + pop_dx;
                let gy = y + pop_dy;
                if gx < w && gy < h {
                    let gidx = (gy * w + gx) * 4;
                    let gr = rast.pixels[gidx];
                    let gg = rast.pixels[gidx + 1];
                    let gb = rast.pixels[gidx + 2];
                    // If this shifted pixel is NOT part of the white foreground glyph itself
                    // (`< 120`), it should stay dark panel/shadow (`< 0x45`), not a bright grey ghost!
                    if (0x45..120).contains(&gr) && gg >= 0x45 && gb >= 0x45 {
                        bright_ghost_px += 1;
                    }
                }
            }
        }
    }
    assert!(white_px > 100, "Expected crisp white selected label pixels");
    assert!(
        bright_ghost_px * 10 < white_px,
        "Detected detached bright-grey ghost behind selected row ({bright_ghost_px} ghost px vs {white_px} white px)"
    );
}

#[test]
fn dump_sh2_272_visual_proof_pngs_when_requested() {
    let Ok(out_dir) = std::env::var("SH2_272_PROOF_DIR") else {
        return;
    };
    let font = AtlasFont::shared(None);
    let (w, h) = (1280usize, 960usize);

    // 1. Discrete adjustable option selected (`Vibration: Hard`)
    let mut menu = OptionsMenu::new(sh2_core::AppConfig::default());
    menu.active_tab = OptionsTab::Root;
    menu.selected_index = 5;
    menu.anim_frame = 20;
    let mut rast = TextRasterizer::new(w, h);
    rast.fill_rect(0, 0, w, h, [0, 0, 0, 255]);
    draw_options_screen(&menu, font, &mut rast);
    let discrete_path = std::path::Path::new(&out_dir).join("sh2_272_options_discrete.png");
    image::save_buffer(
        &discrete_path,
        &rast.pixels,
        w as u32,
        h as u32,
        image::ColorType::Rgba8,
    )
    .expect("save sh2_272_options_discrete.png");

    // 2. Volume slider selected (`Master Volume`)
    menu.selected_index = 8;
    let mut rast_slider = TextRasterizer::new(w, h);
    rast_slider.fill_rect(0, 0, w, h, [0, 0, 0, 255]);
    draw_options_screen(&menu, font, &mut rast_slider);
    let slider_path = std::path::Path::new(&out_dir).join("sh2_272_options_slider.png");
    image::save_buffer(
        &slider_path,
        &rast_slider.pixels,
        w as u32,
        h as u32,
        image::ColorType::Rgba8,
    )
    .expect("save sh2_272_options_slider.png");
}
