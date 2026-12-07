use super::*;
use sh2_core::config::FmvCutsceneSource;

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
        let val_right_x = (x_offset + (468.0 - 6.0) * scale_x).round() as usize;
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
fn fit_value_font_size_clamps_long_text_and_respects_scaled_floor() {
    let font = AtlasFont::load_embedded();
    let scale_y: f32 = 2160.0 / 448.0;
    let scale_x = scale_y;
    let mods_max_w = ((408.0 - 6.0 - 270.0) * scale_x).round() as usize;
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
