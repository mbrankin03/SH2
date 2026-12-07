//! Headless 4K (`3840x2160` & `2880x2160`) visual parity & regression tests for `SH2-124`.

use std::path::PathBuf;

use sh2_core::config::{AppConfig, UiFontRenderer};
use sh2_ui::atlas_font::{draw_subtitle_ps2, AtlasFont, Sh2TextColor, PS2_SUBTITLE_COLOR_WHITE};
use sh2_ui::options::{OptionsMenu, OptionsTab};
use sh2_ui::{draw_options_screen, TextRasterizer};

fn save_preview_if_requested(filename: &str, rast: &TextRasterizer) {
    let Ok(dir) = std::env::var("SH2_PREVIEW_OUT") else {
        return;
    };
    let out_dir = PathBuf::from(dir);
    std::fs::create_dir_all(&out_dir).expect("create SH2_PREVIEW_OUT directory");
    let img =
        image::RgbaImage::from_raw(rast.width as u32, rast.height as u32, rast.pixels.clone())
            .expect("valid RGBA rasterizer buffer");
    img.save(out_dir.join(filename))
        .expect("write SH2-124 visual proof PNG");
}

#[test]
fn sh2_124_render_4k_vanilla_and_vector_palatino_snapshots() {
    let font = AtlasFont::load_embedded();

    // 1. 4K (`3840x2160`) native subtitle & menu sample in both AuthenticBitmap and HdVectorPalatino
    for (mode, filename) in [
        (
            UiFontRenderer::AuthenticBitmap,
            "sh2_124_rust_4k_bitmap.png",
        ),
        (
            UiFontRenderer::HdVectorPalatino,
            "sh2_124_rust_4k_vector_palatino.png",
        ),
    ] {
        font.set_renderer(mode);
        AtlasFont::shared(None).set_renderer(mode);
        let mut rast = TextRasterizer::new(3840, 2160);
        rast.fill_rect(0, 0, 3840, 2160, [16, 20, 22, 255]);

        // Render 4K menu item + authentic PS2 subtitle at true 4K scale
        font.draw_line_centered(
            &mut rast,
            "NEW GAME",
            (1920, 620),
            128,
            Sh2TextColor::GoldSelected,
            true,
        );
        font.draw_line_centered(
            &mut rast,
            "OPTIONS",
            (1920, 790),
            128,
            Sh2TextColor::SilverUnselected,
            true,
        );
        draw_subtitle_ps2(
            &mut rast,
            None,
            "In my restless dreams,\nI see that town.",
            PS2_SUBTITLE_COLOR_WHITE,
        );

        let lit = rast
            .pixels
            .as_chunks::<4>()
            .0
            .iter()
            .filter(|p| p[0] > 40 || p[1] > 40 || p[2] > 40)
            .count();
        assert!(
            lit > 50_000,
            "4K render for {mode:?} must have visible text"
        );
        save_preview_if_requested(filename, &rast);
    }

    // 2. 4K 4:3 (`2880x2160`) Options -> Video screen showing the live Font Renderer row
    let mut cfg = AppConfig::default();
    cfg.video.font_renderer = UiFontRenderer::HdVectorPalatino;
    let mut menu = OptionsMenu::new(cfg);
    menu.active_tab = OptionsTab::Video;
    menu.selected_index = 34; // "Font Renderer"
    menu.scroll_offset = 25;

    font.set_renderer(UiFontRenderer::HdVectorPalatino);
    let mut opt_rast = TextRasterizer::new(2880, 2160);
    opt_rast.fill_rect(0, 0, 2880, 2160, [8, 10, 12, 255]);
    draw_options_screen(&menu, &font, &mut opt_rast);
    let opt_lit = opt_rast
        .pixels
        .as_chunks::<4>()
        .0
        .iter()
        .filter(|p| p[0] > 40 || p[1] > 40 || p[2] > 40)
        .count();
    assert!(
        opt_lit > 50_000,
        "4K Options screen must render visible text"
    );
    save_preview_if_requested("sh2_124_rust_4k_options_video.png", &opt_rast);

    // Restore default Vanilla PS2 bitmap mode on process-wide shared font
    AtlasFont::shared(None).set_renderer(UiFontRenderer::AuthenticBitmap);
}
