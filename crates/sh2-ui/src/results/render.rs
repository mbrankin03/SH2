//! Renderer for the 10-Star Post-Game Results Screen (`SH2_common/result.c` `ResultMain` `0x00293e40`).

use super::state::ResultsScreen;
use crate::atlas_font::{
    AtlasFont, Sh2TextColor, PS2_FONT_ATLAS_CELL_HEIGHT_VIRTUAL, PS2_NORMAL_FONT_HEIGHT,
};
use crate::fingerprint::UiFingerprintHasher;
use crate::font::TextRasterizer;

/// `result_message` IDs from `SLUS_202.28` (`0x0037d1b0`).
pub const RESULT_MSG_IDS: [u16; 15] = [1, 2, 6, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23];
/// Right-aligned label X in `512x480` space (`0xf0 = 240` at `0x00293e40`).
pub const RESULT_LABEL_X_512: f32 = 240.0;
/// Left-aligned value X in `512x480` space (`0x100 = 256` at `0x00293e40`).
pub const RESULT_VALUE_X_512: f32 = 256.0;
/// First row Y in `512x480` space (`0x48 = 72` at `0x00293e40`).
pub const RESULT_ROW_Y0_512: f32 = 72.0;
/// Row pitch in `512x480` space (`0x1a = 26` at `0x00293e40`).
pub const RESULT_ROW_PITCH_512: f32 = 26.0;
/// Retail star glyph code in `ResultMain` (`0x00293e40`, `SH2_common/result.c:325,332,340`: `0x138` = `312` = `'★'`).
pub const RESULT_STAR_GLYPH_ID: u16 = 0x138;
/// Unicode character mapping to [`RESULT_STAR_GLYPH_ID`] (`0x138`) in `charmap_table.rs`.
pub const RESULT_STAR_CHAR: char = '★';

/// PS2 `fontSetColor(7)` Blue->Green header gradient (`0x002baec0[7]`, `sh2pc.exe` `0x0047e7f0`).
const COLOR_HEADER_BLUE_GREEN: Sh2TextColor = Sh2TextColor::from_ps2_palette(7, true);
/// PS2 `fontSetColor(10)` White->Dark Grey label gradient (`0x002baec0[10]`, `sh2pc.exe` `0x0047e7f0`).
const COLOR_LABEL_WHITE_GREY: Sh2TextColor = Sh2TextColor::from_ps2_palette(10, true);
/// PS2 `color2()` / `fontSetColor(4)` Yellow (`0x002baec0[4]`, `sh2pc.exe` `0x0047e7f0`).
const COLOR_MAX_YELLOW: Sh2TextColor = Sh2TextColor::from_ps2_palette(4, true);

/// Computes a deterministic 64-bit state fingerprint for [`draw_results_screen`] (`SH2-177`).
#[must_use]
pub fn results_render_fingerprint(screen: &ResultsScreen, viewport: (usize, usize)) -> u64 {
    let mut h = UiFingerprintHasher::with_tag(0x5245_5355_4C54_5331);
    h.write_usize(viewport.0);
    h.write_usize(viewport.1);
    h.write_u8(screen.ui_layout_mode as u8);
    h.write_u8(screen.breakdown.total_points);
    h.write_u8(screen.ruleset as u8);
    h.write_usize(screen.rows.len());
    for row in &screen.rows {
        h.write_str(row.label);
        h.write_str(&row.value);
        h.write_bool(row.is_max_rank);
    }
    h.finish()
}

/// Renders the 1:1 PS2 `ResultMain` (`0x00293e40`) 10-Star Results screen onto `rasterizer`.
pub fn draw_results_screen(
    screen: &ResultsScreen,
    font: &AtlasFont,
    rasterizer: &mut TextRasterizer,
) {
    // `clear_screen()` (`0x00293d20`): pure black opaque fill (overwrites every pixel directly).
    rasterizer.fill_rect(0, 0, rasterizer.width, rasterizer.height, [0, 0, 0, 255]);

    // `ResultMain` (`0x00293e40`) places Big Stars at `y = 0x1b0 (432)` and Small Stars at
    // `y = 0x1ca (458)`, so map `512x480` virtual coordinates via unstretched `UiViewport` (`SH2-512`).
    let vp = crate::layout::UiViewport::new(
        rasterizer.width as f32,
        rasterizer.height as f32,
        512.0,
        480.0,
        0.0,
        screen.ui_layout_mode,
    );
    let sy = vp.sy;
    let x_scale = vp.font_x_scale();
    let xi = |x: f32| vp.x(x).round().max(0.0) as usize;
    let yi = |y: f32| vp.y(y).round().max(0.0) as usize;

    // `ResultMain` (`0x00293e40`):
    // - Header `"RESULTS"` & Big Stars use `FontSize[0]` (`20×30`, `fontCrushOff` `0x001b9f80`).
    // - All 15 stat rows & Small Stars use `FontSize[1]` (`16×24`, `fontCrushOn` `0x001b9f60`).
    let normal_cell_h = PS2_FONT_ATLAS_CELL_HEIGHT_VIRTUAL;
    let small_cell_h = PS2_FONT_ATLAS_CELL_HEIGHT_VIRTUAL * (24.0 / PS2_NORMAL_FONT_HEIGHT as f32);
    let title_px = (normal_cell_h * sy).round().max(12.0) as usize;
    let row_px = (small_cell_h * sy).round().max(10.0) as usize;

    // Header `"RESULTS"` (`fontSetColor(7)` Blue->Green gradient, `font_print(0, 0x100, 0x20, 1)`).
    font.draw_line_centered_aspect(
        rasterizer,
        "RESULTS",
        (xi(256.0), yi(32.0)),
        title_px,
        x_scale,
        COLOR_HEADER_BLUE_GREEN,
        true,
    );

    let label_x = xi(RESULT_LABEL_X_512);
    let value_x = xi(RESULT_VALUE_X_512);

    for (idx, row) in screen.rows.iter().enumerate() {
        let y = yi(RESULT_ROW_Y0_512 + (idx as f32) * RESULT_ROW_PITCH_512);
        // Right-aligned label (`fontSetColor(10)` White->Grey).
        let lw = font.text_width_aspect(row.label, row_px, x_scale);
        font.draw_line_styled_aspect(
            rasterizer,
            row.label,
            (label_x.saturating_sub(lw), y),
            row_px,
            x_scale,
            COLOR_LABEL_WHITE_GREY,
            true,
        );

        if idx < 14 {
            // `color1()` = White, `color2()` = Yellow (`fontSetColor(4)`).
            let color = if row.is_max_rank {
                COLOR_MAX_YELLOW
            } else {
                Sh2TextColor::White
            };
            font.draw_line_styled_aspect(
                rasterizer,
                &row.value,
                (value_x, y),
                row_px,
                x_scale,
                color,
                true,
            );
        }
    }

    // Row 14 (`Your Rank`): Retail glyph `0x138` (`'★'`) in `fontSetColor(4)` Yellow
    // (`ResultMain` `0x00293e40`, `SH2_common/result.c:321-345`):
    // - `total < 10`: `fontCrushOn()` (`16×24`), `y = 0x1b4` (`436`).
    // - `total >= 10`: Big Stars (`total / 10`) with `fontCrushOff()` (`20×30`) at `y = 0x1b0` (`432`),
    //   and Small Stars (`total % 10`, if non-zero) with `fontCrushOn()` (`16×24`) at `y = 0x1ca` (`458`).
    let big = screen.breakdown.big_stars() as usize;
    let small = screen.breakdown.small_stars() as usize;
    let star_ch = if font.glyph_count() > usize::from(RESULT_STAR_GLYPH_ID) {
        RESULT_STAR_CHAR
    } else {
        '*'
    };
    if screen.breakdown.total_points < 10 {
        if small > 0 {
            let stars: String = std::iter::repeat_n(star_ch, small).collect();
            font.draw_line_styled_aspect(
                rasterizer,
                &stars,
                (value_x, yi(0x1b4 as f32)),
                row_px,
                x_scale,
                COLOR_MAX_YELLOW,
                true,
            );
        }
    } else {
        if big > 0 {
            let big_stars: String = std::iter::repeat_n(star_ch, big).collect();
            font.draw_line_styled_aspect(
                rasterizer,
                &big_stars,
                (value_x, yi(0x1b0 as f32)),
                title_px,
                x_scale,
                COLOR_MAX_YELLOW,
                true,
            );
        }
        if small > 0 {
            let small_stars: String = std::iter::repeat_n(star_ch, small).collect();
            font.draw_line_styled_aspect(
                rasterizer,
                &small_stars,
                (value_x, yi(0x1ca as f32)),
                row_px,
                x_scale,
                COLOR_MAX_YELLOW,
                true,
            );
        }
    }
}
