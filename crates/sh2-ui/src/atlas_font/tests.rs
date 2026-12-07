use super::*;
use crate::font::TextRasterizer;

fn synthetic_atlas() -> (usize, usize, Vec<u8>) {
    let (w, h) = (CELL_W * 10, CELL_H * 10);
    let mut px = vec![0u8; w * h * 4];
    // glyph id 33 ('A'): a 10 px wide opaque block at x=5..15
    let (col, row) = (33 % 10, 33 / 10);
    for y in 10..50 {
        for x in 5..15 {
            px[((row * CELL_H + y) * w + col * CELL_W + x) * 4 + 3] = 255;
        }
    }
    (w, h, px)
}

#[test]
fn proportional_widths_and_draw() {
    let (w, h, px) = synthetic_atlas();
    let f = AtlasFont::from_image_bytes(w, h, 4, &px).unwrap();
    // 'A' has retail width 13, scaled 2x = 26, plus LETTER_SPACING = 30
    assert_eq!(f.advance('A'), 13 * 2 + LETTER_SPACING);
    assert_eq!(f.advance(' '), SPACE_ADVANCE);
    let mut r = TextRasterizer::new(64, 64);
    f.draw_line(&mut r, "A", (4, 4), 32, [255, 255, 255, 255], false);
    assert!(r.pixels.chunks(4).any(|p| p[3] > 200));
}

#[test]
fn test_embedded_font_renders() {
    let font = AtlasFont::load_embedded();
    assert!(font.advance('i') < font.advance('W'));
    let mut r = TextRasterizer::new(400, 60);
    font.draw_line(&mut r, "Mary...", (4, 4), 32, [255; 4], true);
    assert!(r.pixels.chunks(4).any(|p| p[3] != 0));
}

#[test]
fn test_gradient_and_styled_text() {
    let font = AtlasFont::load_embedded();
    let mut r = TextRasterizer::new(300, 60);
    font.draw_line_styled(
        &mut r,
        "NEW GAME",
        (20, 10),
        32,
        Sh2TextColor::GoldSelected,
        true,
    );
    assert!(r.pixels.chunks(4).any(|p| p[3] > 0));

    // Test centered drawing
    let mut r2 = TextRasterizer::new(400, 60);
    font.draw_line_centered(
        &mut r2,
        "SILENT HILL 2",
        (200, 10),
        28,
        Sh2TextColor::AmberHeader,
        true,
    );
    assert!(r2.pixels.chunks(4).any(|p| p[3] > 0));
}

/// Uncached f32 reference resampling matching the pre-cache `AtlasFont` algorithm.
#[allow(clippy::too_many_arguments)]
fn reference_draw_line_gradient_uncached(
    font: &AtlasFont,
    rast: &mut TextRasterizer,
    text: &str,
    pos: (usize, usize),
    px_height: usize,
    x_scale: f32,
    gradient: ([u8; 4], [u8; 4]),
    shadow: bool,
) {
    fn blend_ref(rast: &mut TextRasterizer, x: usize, y: usize, color: [u8; 4], cover: f32) {
        if x >= rast.width || y >= rast.height || cover <= 0.0 {
            return;
        }
        let a = (cover * color[3] as f32 / 255.0).clamp(0.0, 1.0);
        let o = (y * rast.width + x) * 4;
        let da = rast.pixels[o + 3] as f32 / 255.0;
        let out_a = a + da * (1.0 - a);
        if out_a <= 0.0 {
            return;
        }
        for (c, &src) in color.iter().enumerate().take(3) {
            let d = rast.pixels[o + c] as f32;
            let v = (src as f32 * a + d * da * (1.0 - a)) / out_a;
            rast.pixels[o + c] = v.round().clamp(0.0, 255.0) as u8;
        }
        rast.pixels[o + 3] = (out_a * 255.0).round() as u8;
    }

    let (top_color, bottom_color) = gradient;
    let (x, y) = pos;
    let px_height = px_height.max(4);
    let x_scale = x_scale.max(0.25);
    let virtual_px_y = px_height as f32 / PS2_FONT_ATLAS_CELL_HEIGHT_VIRTUAL;
    let off_x = (virtual_px_y * x_scale).round().max(1.0) as usize;
    let off_y = virtual_px_y.round().max(1.0) as usize;
    let step_y = CELL_H as f32 / px_height as f32;
    let step_x = step_y / x_scale;

    let draw_pass = |rast: &mut TextRasterizer,
                     start_x: usize,
                     start_y: usize,
                     top_c: [u8; 4],
                     bot_c: [u8; 4]| {
        let max_dy = (px_height.saturating_sub(1)).max(1) as f32;
        let mut cx = start_x as f32;
        for ch in text.chars() {
            if ch != ' ' {
                if let Some(g) = font.glyph(ch) {
                    if g.min_x <= g.max_x {
                        let w = ((g.max_x - g.min_x + 1) as f32 / step_x).ceil() as usize;
                        for dy in 0..px_height {
                            let t = (dy as f32 / max_dy).clamp(0.0, 1.0);
                            let row_c = [
                                (top_c[0] as f32 * (1.0 - t) + bot_c[0] as f32 * t).round() as u8,
                                (top_c[1] as f32 * (1.0 - t) + bot_c[1] as f32 * t).round() as u8,
                                (top_c[2] as f32 * (1.0 - t) + bot_c[2] as f32 * t).round() as u8,
                                (top_c[3] as f32 * (1.0 - t) + bot_c[3] as f32 * t).round() as u8,
                            ];
                            let sy0 = dy as f32 * step_y;
                            let sy1 = sy0 + step_y;
                            for dx in 0..w {
                                let sx0 = g.min_x as f32 + dx as f32 * step_x;
                                let sx1 = sx0 + step_x;
                                let mut sum = 0.0;
                                let mut area = 0.0;
                                let mut sy = sy0.floor() as usize;
                                while (sy as f32) < sy1 && sy < CELL_H {
                                    let wy =
                                        (sy1.min(sy as f32 + 1.0) - sy0.max(sy as f32)).max(0.0);
                                    let mut sx = sx0.floor() as usize;
                                    while (sx as f32) < sx1 {
                                        let wx = (sx1.min(sx as f32 + 1.0) - sx0.max(sx as f32))
                                            .max(0.0);
                                        let a = if sx < CELL_W {
                                            g.alpha[sy * CELL_W + sx] as f32 / 255.0
                                        } else {
                                            0.0
                                        };
                                        sum += a * wx * wy;
                                        area += wx * wy;
                                        sx += 1;
                                    }
                                    sy += 1;
                                }
                                if area > 0.0 {
                                    blend_ref(
                                        rast,
                                        cx.round() as usize + dx,
                                        start_y + dy,
                                        row_c,
                                        sum / area,
                                    );
                                }
                            }
                        }
                    }
                }
            }
            cx += (font.advance(ch) as f32 * px_height as f32 / CELL_H as f32) * x_scale;
        }
    };

    if shadow {
        let shadow_a = top_color[3].max(bottom_color[3]);
        let shadow_c = [0, 0, 0, shadow_a];
        draw_pass(rast, x + off_x, y + off_y, shadow_c, shadow_c);
    }
    draw_pass(rast, x, y, top_color, bottom_color);
}

#[test]
fn cached_atlas_font_pixel_parity_against_uncached() {
    let font = AtlasFont::load_embedded();
    font.clear_glyph_cache();

    let text = "SILENT HILL 2: Restless Dreams";
    let mut cached = TextRasterizer::new(512, 80);
    let mut uncached = TextRasterizer::new(512, 80);
    // Non-transparent dark slate background to exercise full alpha compositing
    cached.fill_rect(0, 0, 512, 80, [36, 42, 48, 220]);
    uncached.fill_rect(0, 0, 512, 80, [36, 42, 48, 220]);

    font.draw_line_styled_aspect(
        &mut cached,
        text,
        (12, 16),
        34,
        1.25,
        Sh2TextColor::GoldSelected,
        true,
    );
    reference_draw_line_gradient_uncached(
        &font,
        &mut uncached,
        text,
        (12, 16),
        34,
        1.25,
        Sh2TextColor::GoldSelected.to_gradient(),
        true,
    );

    let mut max_diff = 0u8;
    for (&a, &b) in cached.pixels.iter().zip(uncached.pixels.iter()) {
        max_diff = max_diff.max(a.abs_diff(b));
    }
    assert!(
        max_diff <= 1,
        "cached AtlasFont diverged from uncached float reference by {max_diff} LSB (expected <= 1)"
    );
}

#[test]
fn vector_palatino_4k_renders_with_retail_widths_and_distinct_cache_keys() {
    use sh2_core::config::UiFontRenderer;

    let font = AtlasFont::load_embedded();
    font.clear_glyph_cache();

    let text = "In my restless dreams, I see that town.";
    // Verify text_width_aspect is strictly 1:1 identical across both modes (`RETAIL_FONT0_WIDTHS`).
    font.set_renderer(UiFontRenderer::AuthenticBitmap);
    let w_bmp = font.text_width_aspect(text, 144, 1.0);
    font.set_renderer(UiFontRenderer::HdVectorPalatino);
    let w_vec = font.text_width_aspect(text, 144, 1.0);
    assert_eq!(w_bmp, w_vec);

    let mut rast_bmp = TextRasterizer::new(2048, 200);
    let mut rast_vec = TextRasterizer::new(2048, 200);

    font.set_renderer(UiFontRenderer::AuthenticBitmap);
    font.draw_line_styled(
        &mut rast_bmp,
        text,
        (24, 24),
        144,
        Sh2TextColor::GoldSelected,
        true,
    );
    let count_after_bmp = font.glyph_cache_len();
    assert!(count_after_bmp > 0);

    font.set_renderer(UiFontRenderer::HdVectorPalatino);
    font.draw_line_styled(
        &mut rast_vec,
        text,
        (24, 24),
        144,
        Sh2TextColor::GoldSelected,
        true,
    );
    let count_after_vec = font.glyph_cache_len();
    assert!(
        count_after_vec >= count_after_bmp * 2,
        "vector and bitmap modes must occupy distinct cache keys (bmp={count_after_bmp}, total={count_after_vec})"
    );

    let bmp_lit = rast_bmp
        .pixels
        .as_chunks::<4>()
        .0
        .iter()
        .filter(|p| p[3] > 128)
        .count();
    let vec_lit = rast_vec
        .pixels
        .as_chunks::<4>()
        .0
        .iter()
        .filter(|p| p[3] > 128)
        .count();
    assert!(
        vec_lit > 1000,
        "4K vector Palatino should rasterize visible glyphs"
    );
    // Ensure vector Palatino ink coverage stays in the same ballpark as retail font000.png
    let ratio = vec_lit as f32 / bmp_lit.max(1) as f32;
    assert!(
        (0.65..=1.45).contains(&ratio),
        "vector Palatino ink ratio vs bitmap out of expected range: {ratio:.3} (vec={vec_lit}, bmp={bmp_lit})"
    );
    // Vector and bitmap pixels must actually differ (not silently falling back to bitmap)
    assert_ne!(rast_bmp.pixels, rast_vec.pixels);
}

#[test]
fn text_rasterizer_resize_updates_dimensions_and_clears_buffer() {
    let mut rast = TextRasterizer::new(128, 64);
    rast.fill_rect(0, 0, 128, 64, [255, 128, 64, 255]);
    assert!(!rast.resize(128, 64), "same-size resize must be a no-op");
    assert_eq!(rast.pixels[0], 255);

    assert!(rast.resize(256, 128));
    assert_eq!((rast.width, rast.height), (256, 128));
    assert_eq!(rast.pixels.len(), 256 * 128 * 4);
    assert!(rast.pixels.iter().all(|&b| b == 0));
}
