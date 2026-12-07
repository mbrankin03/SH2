//! Layer 3 & Layer 4 multi-language `.mes` + 15k-cell lazy `AtlasFont` verification (`SH2-262`).
//!
//! Renders real decoded retail `letter_msg_{e,f,g,i,s,j}.mes` and `m_card_x_msg_{f,j}.mes` text
//! through `sh2e/font/font000.png` (and verifies `AtlasFont::load_embedded()` fallback safety).
//! Set `SH2_VISUAL_PROOF_OUT=<dir>` to emit PNG visual proof artifacts for side-by-side inspection.

use sh2_assets::formats::mes::{load_localized_mes_table, SH2_FONT_HALF_GLYPH_COUNT};
use sh2_ui::atlas_font::{AtlasFont, Sh2TextColor};
use sh2_ui::font::TextRasterizer;
use std::path::{Path, PathBuf};

fn find_retail_root() -> Option<PathBuf> {
    [
        PathBuf::from("Silent-Hill-2-Restless-Dreams_Win_EN_Full-Rip/Silent Hill 2"),
        PathBuf::from("../../Silent-Hill-2-Restless-Dreams_Win_EN_Full-Rip/Silent Hill 2"),
    ]
    .into_iter()
    .find(|p| p.join("data/etc/message").is_dir() && p.join("sh2e/font/font000.png").is_file())
}

fn save_rasterizer_png(rast: &TextRasterizer, path: &Path) {
    let img =
        image::RgbaImage::from_raw(rast.width as u32, rast.height as u32, rast.pixels.clone())
            .expect("valid RGBA image buffer");
    img.save(path).expect("save visual proof PNG");
}

fn count_bright_pixels(rast: &TextRasterizer, y0: usize, y1: usize) -> usize {
    let mut count = 0usize;
    let y1 = y1.min(rast.height);
    for y in y0..y1 {
        for x in 0..rast.width {
            let o = (y * rast.width + x) * 4;
            if rast.pixels[o] > 80 || rast.pixels[o + 1] > 80 || rast.pixels[o + 2] > 80 {
                count += 1;
            }
        }
    }
    count
}

#[test]
fn test_embedded_fallback_handles_japanese_without_panicking() {
    let font = AtlasFont::load_embedded();
    assert_eq!(font.glyph_count(), 224);
    assert_eq!(font.lazy_glyph_cache_len(), 0);

    let mut rast = TextRasterizer::new(512, 96);
    rast.fill_rect(0, 0, 512, 96, [12, 12, 16, 255]);
    font.draw_line_styled_aspect(
        &mut rast,
        "あいまいな眠りの中で　サイレントヒル",
        (16, 12),
        28,
        1.0,
        Sh2TextColor::White,
        true,
    );
    font.draw_line_small_aspect(
        &mut rast,
        "あいまいな眠りの中で",
        (16, 52),
        20,
        1.0,
        Sh2TextColor::SilverUnselected,
        true,
    );
    assert!(count_bright_pixels(&rast, 0, 96) > 50);
}

#[test]
fn test_sh2_262_retail_6lang_lazy_font_and_visual_proof() {
    let Some(root) = find_retail_root() else {
        return;
    };

    let font_path = AtlasFont::retail_font_path(&root);
    let font = AtlasFont::load_png(&font_path).expect("load retail sh2e/font/font000.png");

    // Verify full 7,500 normal-font glyph addressability and lazy zero-work startup.
    assert_eq!(font.glyph_count(), SH2_FONT_HALF_GLYPH_COUNT);
    assert_eq!(
        font.lazy_glyph_cache_len(),
        0,
        "Japanese cells must be extracted lazily on demand, not eagerly at startup"
    );

    // 1. Render 6-language subtitle / letter showcase from real retail `letter_msg_<lang>.mes`.
    let langs: [(&str, char); 6] = [
        ("EN (_e)", 'e'),
        ("FR (_f)", 'f'),
        ("DE (_g)", 'g'),
        ("IT (_i)", 'i'),
        ("ES (_s)", 's'),
        ("JA (_j)", 'j'),
    ];
    let mut sub_rast = TextRasterizer::new(1120, 620);
    sub_rast.fill_rect(0, 0, 1120, 620, [14, 16, 20, 255]);
    font.draw_line_styled(
        &mut sub_rast,
        "SH2-262: 6-Language Retail .mes & Lazy 15k-Cell AtlasFont (letter_msg)",
        (28, 18),
        28,
        Sh2TextColor::GoldSelected,
        true,
    );

    for (idx, &(label, code)) in langs.iter().enumerate() {
        let tbl = load_localized_mes_table(
            &[root.as_path()],
            "etc/message/letter_msg_e.mes",
            code,
            false,
        )
        .unwrap_or_else(|| panic!("load letter_msg_{code}.mes"));
        let raw_line = tbl.get_text(0).expect("letter message 0");
        let single_line = raw_line.replace('\n', " / ");
        assert!(
            !single_line.contains('?'),
            "letter_msg_{code}.mes leaked '?': {single_line}"
        );

        let row_y = 74 + idx * 88;
        sub_rast.fill_rect(24, row_y - 6, 1072, 76, [24, 28, 34, 255]);
        font.draw_line_styled(
            &mut sub_rast,
            label,
            (36, row_y),
            24,
            Sh2TextColor::AmberHeader,
            true,
        );
        font.draw_line_styled(
            &mut sub_rast,
            &single_line,
            (156, row_y + 26),
            30,
            Sh2TextColor::White,
            true,
        );
        assert!(
            count_bright_pixels(&sub_rast, row_y, row_y + 70) > 100,
            "expected visible rendered glyphs for {label}"
        );
    }

    assert!(
        font.lazy_glyph_cache_len() >= 10,
        "expected lazy extraction of Japanese glyphs after rendering JA line, got {}",
        font.lazy_glyph_cache_len()
    );

    // 2. Render Save/Load menu strings in French (accented Latin) and Japanese (normal + small font).
    let mut menu_rast = TextRasterizer::new(1120, 420);
    menu_rast.fill_rect(0, 0, 1120, 420, [14, 16, 20, 255]);
    font.draw_line_styled(
        &mut menu_rast,
        "SH2-262: Localized Save/Load Strings (m_card_x_msg) — Normal & Small Font",
        (28, 18),
        28,
        Sh2TextColor::GoldSelected,
        true,
    );

    for (col_idx, (title, code)) in [("French (_f)", 'f'), ("Japanese (_j)", 'j')]
        .into_iter()
        .enumerate()
    {
        let tbl = load_localized_mes_table(
            &[root.as_path()],
            "etc/message/m_card_x_msg_e.mes",
            code,
            true,
        )
        .unwrap_or_else(|| panic!("load m_card_x_msg_{code}.mes"));
        let x0 = 28 + col_idx * 540;
        menu_rast.fill_rect(x0, 68, 516, 326, [24, 28, 34, 255]);
        font.draw_line_styled(
            &mut menu_rast,
            title,
            (x0 + 16, 80),
            26,
            Sh2TextColor::AmberHeader,
            true,
        );
        for (row_i, &msg_id) in [0x67usize, 0x9A, 0x9F, 0xA0, 0xA2, 0xD8].iter().enumerate() {
            let line = tbl.get_text(msg_id).unwrap_or("").replace('\n', " ");
            let y = 122 + row_i * 42;
            if row_i % 2 == 0 {
                font.draw_line_styled(
                    &mut menu_rast,
                    &line,
                    (x0 + 16, y),
                    28,
                    Sh2TextColor::White,
                    true,
                );
            } else {
                font.draw_line_small_aspect(
                    &mut menu_rast,
                    &line,
                    (x0 + 16, y + 4),
                    22,
                    1.0,
                    Sh2TextColor::SilverUnselected,
                    true,
                );
            }
        }
    }
    assert!(count_bright_pixels(&menu_rast, 70, 390) > 500);

    if let Ok(out_dir) = std::env::var("SH2_VISUAL_PROOF_OUT") {
        let dir = PathBuf::from(out_dir);
        std::fs::create_dir_all(&dir).expect("create visual proof output dir");
        save_rasterizer_png(&sub_rast, &dir.join("sh2_262_subtitles_6lang.png"));
        save_rasterizer_png(&menu_rast, &dir.join("sh2_262_save_load_fr_ja.png"));
    }
}
