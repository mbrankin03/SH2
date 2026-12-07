use super::cache::{CachedGlyphMask, GlyphCacheKey};
use super::{
    AtlasFont, Glyph, Sh2TextColor, CELL_H, CELL_W, FULLWIDTH_ADVANCE,
    PS2_FONT_ATLAS_CELL_HEIGHT_VIRTUAL, RETAIL_FONT1_WIDTHS, SMALL_FULLWIDTH_ADVANCE_VIRTUAL,
    SPACE_ADVANCE,
};
use crate::font::TextRasterizer;
use std::sync::Arc;

impl AtlasFont {
    /// Computes a quantized Q12 (`0..=4096`) coverage mask for `g` at `(px_height, x_scale)`.
    fn rasterize_glyph_mask(g: &Glyph, px_height: usize, x_scale: f32) -> CachedGlyphMask {
        if g.min_x > g.max_x {
            return CachedGlyphMask {
                width: 0,
                height: 0,
                coverage: Vec::new(),
            };
        }
        let step_y = CELL_H as f32 / px_height as f32;
        let step_x = step_y / x_scale.max(0.25);
        let w = ((g.max_x - g.min_x + 1) as f32 / step_x).ceil() as usize;
        let mut coverage = vec![0u16; w * px_height];
        for dy in 0..px_height {
            let sy0 = dy as f32 * step_y;
            let sy1 = sy0 + step_y;
            let row_ofs = dy * w;
            for dx in 0..w {
                let sx0 = g.min_x as f32 + dx as f32 * step_x;
                let sx1 = sx0 + step_x;
                let mut sum = 0.0f32;
                let mut area = 0.0f32;
                let mut sy = sy0.floor() as usize;
                while (sy as f32) < sy1 && sy < CELL_H {
                    let wy = (sy1.min(sy as f32 + 1.0) - sy0.max(sy as f32)).max(0.0);
                    let mut sx = sx0.floor() as usize;
                    while (sx as f32) < sx1 {
                        let wx = (sx1.min(sx as f32 + 1.0) - sx0.max(sx as f32)).max(0.0);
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
                if sum > 0.0 && area > 0.0 {
                    coverage[row_ofs + dx] = ((sum / area).clamp(0.0, 1.0) * 4096.0).round() as u16;
                }
            }
        }
        CachedGlyphMask {
            width: w,
            height: px_height,
            coverage,
        }
    }

    /// Looks up or computes and caches the resampled coverage mask for `(glyph_id, px_height, x_scale)`.
    fn cached_mask(&self, glyph_id: usize, px_height: usize, x_scale: f32) -> Arc<CachedGlyphMask> {
        let clamped_scale = x_scale.max(0.25);
        let use_vector = self.renderer().is_vector();
        let key = GlyphCacheKey::new(glyph_id, px_height, clamped_scale, use_vector);
        if let Ok(mut cache) = self.mask_cache.lock() {
            if let Some(hit) = cache.get(key) {
                return hit;
            }
        }
        let rasterize_bitmap = || -> CachedGlyphMask {
            if let Some(g) = self.glyphs.get(glyph_id) {
                Self::rasterize_glyph_mask(g, px_height, clamped_scale)
            } else if let Some(g) = self.lazy_glyph_by_id(glyph_id) {
                Self::rasterize_glyph_mask(&g, px_height, clamped_scale)
            } else {
                CachedGlyphMask {
                    width: 0,
                    height: 0,
                    coverage: Vec::new(),
                }
            }
        };
        let mask_val = if use_vector {
            super::vector::rasterize_palatino_glyph_mask(
                glyph_id,
                px_height,
                clamped_scale,
                self.vertical_metrics,
            )
            .unwrap_or_else(rasterize_bitmap)
        } else {
            rasterize_bitmap()
        };
        let mask = Arc::new(mask_val);
        if let Ok(mut cache) = self.mask_cache.lock() {
            cache.insert(key, Arc::clone(&mask));
        }
        mask
    }

    /// Advance of one character in atlas pixels (`SLUS_202.28` `fontPrintStrMain` `0x001b4a10:668-680`).
    pub fn advance(&self, ch: char) -> usize {
        if ch == ' ' {
            return SPACE_ADVANCE;
        }
        if ch == '\u{3000}' {
            return FULLWIDTH_ADVANCE;
        }
        match self.glyph_index(ch) {
            Some(id) if id < self.glyphs.len() => self.glyphs[id].advance,
            Some(_) => FULLWIDTH_ADVANCE,
            None => SPACE_ADVANCE,
        }
    }

    /// Width in destination pixels of `text` (one line) rendered `px_height` tall.
    pub fn text_width(&self, text: &str, px_height: usize) -> usize {
        self.text_width_aspect(text, px_height, 1.0)
    }

    /// Width in destination pixels of `text` rendered `px_height` tall with horizontal pixel aspect `x_scale`
    /// (e.g. `c.sx / c.sy = 7/6` when rasterizing PS2 `512x448` UI into a square-pixel `4:3` buffer).
    pub fn text_width_aspect(&self, text: &str, px_height: usize, x_scale: f32) -> usize {
        let x_scale = x_scale.max(0.25);
        let adv: f32 = text
            .chars()
            .map(|c| (self.advance(c) as f32 * px_height as f32 / CELL_H as f32) * x_scale)
            .sum();
        adv.round() as usize
    }

    /// Integer fixed-point alpha over-blend of `color` modulated by Q12 `cov_q12` (`0..=4096`).
    #[inline]
    fn blend_fixed_row(dst_row: &mut [u8], x: usize, color: [u8; 4], cov_q12: u16) {
        const FULL_Q12_255: u32 = 4096 * 255;
        let src_w = u32::from(cov_q12) * u32::from(color[3]);
        if src_w == 0 {
            return;
        }
        let o = x * 4;
        if src_w >= FULL_Q12_255 {
            dst_row[o] = color[0];
            dst_row[o + 1] = color[1];
            dst_row[o + 2] = color[2];
            dst_row[o + 3] = 255;
            return;
        }
        let dst_a = u32::from(dst_row[o + 3]);
        if dst_a == 0 {
            dst_row[o] = color[0];
            dst_row[o + 1] = color[1];
            dst_row[o + 2] = color[2];
            dst_row[o + 3] = ((src_w + 2048) / 4096).min(255) as u8;
            return;
        }
        let dst_w = ((FULL_Q12_255 - src_w) * dst_a + 127) / 255;
        let out_w = src_w + dst_w;
        let src_w64 = u64::from(src_w);
        let dst_w64 = u64::from(dst_w);
        let out_w64 = u64::from(out_w);
        let half_w64 = out_w64 / 2;
        dst_row[o] = ((u64::from(color[0]) * src_w64 + u64::from(dst_row[o]) * dst_w64 + half_w64)
            / out_w64)
            .min(255) as u8;
        dst_row[o + 1] =
            ((u64::from(color[1]) * src_w64 + u64::from(dst_row[o + 1]) * dst_w64 + half_w64)
                / out_w64)
                .min(255) as u8;
        dst_row[o + 2] =
            ((u64::from(color[2]) * src_w64 + u64::from(dst_row[o + 2]) * dst_w64 + half_w64)
                / out_w64)
                .min(255) as u8;
        dst_row[o + 3] = ((out_w + 2048) / 4096).min(255) as u8;
    }

    fn blit_cached_mask_solid(
        mask: &CachedGlyphMask,
        rast: &mut TextRasterizer,
        x: usize,
        y: usize,
        color: [u8; 4],
    ) {
        if mask.width == 0 || mask.height == 0 || color[3] == 0 {
            return;
        }
        let max_dy = mask.height.min(rast.height.saturating_sub(y));
        let max_dx = mask.width.min(rast.width.saturating_sub(x));
        if max_dy == 0 || max_dx == 0 {
            return;
        }
        let stride = rast.width * 4;
        for dy in 0..max_dy {
            let src_row = &mask.coverage[dy * mask.width..dy * mask.width + max_dx];
            let dst_row = &mut rast.pixels[(y + dy) * stride..(y + dy + 1) * stride];
            for (dx, &cov) in src_row.iter().enumerate() {
                if cov != 0 {
                    Self::blend_fixed_row(dst_row, x + dx, color, cov);
                }
            }
        }
    }

    /// Blits a cached solid-color glyph mask at signed `(x, y)` coordinates, cleanly clipping
    /// against `[0, rast.width) × [0, rast.height)` so large scrolling glyphs (e.g. `mcDrawBGWord`
    /// `0x00247630` / `mcPutBigFont` `0x00245620`) never wrap or clamp when partially off-screen.
    fn blit_cached_mask_solid_signed(
        mask: &CachedGlyphMask,
        rast: &mut TextRasterizer,
        x: i32,
        y: i32,
        color: [u8; 4],
    ) {
        if mask.width == 0 || mask.height == 0 || color[3] == 0 {
            return;
        }
        let rw = rast.width as i32;
        let rh = rast.height as i32;
        let mw = mask.width as i32;
        let mh = mask.height as i32;
        if x >= rw || y >= rh || x + mw <= 0 || y + mh <= 0 {
            return;
        }
        let src_x0 = (-x).max(0) as usize;
        let src_y0 = (-y).max(0) as usize;
        let dst_x0 = x.max(0) as usize;
        let dst_y0 = y.max(0) as usize;
        let draw_w = ((x + mw).min(rw) - x.max(0)) as usize;
        let draw_h = ((y + mh).min(rh) - y.max(0)) as usize;
        let stride = rast.width * 4;
        for row in 0..draw_h {
            let src_off = (src_y0 + row) * mask.width + src_x0;
            let src_row = &mask.coverage[src_off..src_off + draw_w];
            let dst_y = dst_y0 + row;
            let dst_row = &mut rast.pixels[dst_y * stride..(dst_y + 1) * stride];
            for (col, &cov) in src_row.iter().enumerate() {
                if cov != 0 {
                    Self::blend_fixed_row(dst_row, dst_x0 + col, color, cov);
                }
            }
        }
    }

    fn blit_cached_mask_gradient(
        mask: &CachedGlyphMask,
        rast: &mut TextRasterizer,
        x: usize,
        y: usize,
        top_color: [u8; 4],
        bottom_color: [u8; 4],
    ) {
        if mask.width == 0 || mask.height == 0 {
            return;
        }
        if top_color == bottom_color {
            Self::blit_cached_mask_solid(mask, rast, x, y, top_color);
            return;
        }
        let max_dy = mask.height.min(rast.height.saturating_sub(y));
        let max_dx = mask.width.min(rast.width.saturating_sub(x));
        if max_dy == 0 || max_dx == 0 {
            return;
        }
        let max_row_f = (mask.height.saturating_sub(1)).max(1) as f32;
        let stride = rast.width * 4;
        for dy in 0..max_dy {
            let t = (dy as f32 / max_row_f).clamp(0.0, 1.0);
            let row_color = [
                (top_color[0] as f32 * (1.0 - t) + bottom_color[0] as f32 * t).round() as u8,
                (top_color[1] as f32 * (1.0 - t) + bottom_color[1] as f32 * t).round() as u8,
                (top_color[2] as f32 * (1.0 - t) + bottom_color[2] as f32 * t).round() as u8,
                (top_color[3] as f32 * (1.0 - t) + bottom_color[3] as f32 * t).round() as u8,
            ];
            if row_color[3] == 0 {
                continue;
            }
            let src_row = &mask.coverage[dy * mask.width..dy * mask.width + max_dx];
            let dst_row = &mut rast.pixels[(y + dy) * stride..(y + dy + 1) * stride];
            for (dx, &cov) in src_row.iter().enumerate() {
                if cov != 0 {
                    Self::blend_fixed_row(dst_row, x + dx, row_color, cov);
                }
            }
        }
    }

    /// Draws a string styled with an authentic SH2 text color (with vertical two-tone gradient and drop shadow).
    pub fn draw_line_styled(
        &self,
        rast: &mut TextRasterizer,
        text: &str,
        pos: (usize, usize),
        px_height: usize,
        style: Sh2TextColor,
        shadow: bool,
    ) {
        self.draw_line_styled_aspect(rast, text, pos, px_height, 1.0, style, shadow);
    }

    /// Draws a styled `FONT_SMALL` (`fontCrushOn()` `0x001b9f60`, `FontSize[1] = 16x24`) string
    /// using the exact `SLUS_202.28` `RETAIL_FONT1_WIDTHS` (`0x002fbf58`) advance table
    /// (`Font/font.c:668-676`: `space = 7` virtual px, `glyph = width + 3` virtual px).
    ///
    /// `px_height` is the destination pixel height of the `24`-virtual-px small font cell, and
    /// `x_scale` is `c.sx / c.sy`.
    #[allow(clippy::too_many_arguments)]
    pub fn draw_line_small_aspect(
        &self,
        rast: &mut TextRasterizer,
        text: &str,
        pos: (usize, usize),
        px_height: usize,
        x_scale: f32,
        style: Sh2TextColor,
        shadow: bool,
    ) {
        let (top_color, bottom_color) = style.to_gradient();
        let (x, y) = pos;
        let px_height = px_height.max(4);
        let x_scale = x_scale.max(0.25);
        // `FontSize[1] = 16x24` inside `32 * (24/30) = 25.6`-virtual-px full atlas cell:
        // 1 virtual `512x480` pixel = `px_height / 25.6` vertically, and `virtual_px_y * x_scale` horizontally.
        let virtual_px_y = px_height as f32 / (PS2_FONT_ATLAS_CELL_HEIGHT_VIRTUAL * (24.0 / 30.0));
        let virtual_px_x = virtual_px_y * x_scale;
        let off_x = virtual_px_x.round().max(1.0) as usize;
        let off_y = virtual_px_y.round().max(1.0) as usize;

        let small_advance_px = |ch: char| -> f32 {
            if ch == ' ' {
                return 7.0 * virtual_px_x;
            }
            if ch == '\u{3000}' {
                return SMALL_FULLWIDTH_ADVANCE_VIRTUAL * virtual_px_x;
            }
            if let Some(id) = self.glyph_index(ch) {
                if let Some(&w) = RETAIL_FONT1_WIDTHS.get(id) {
                    if w > 0 {
                        return (f32::from(w) + 3.0) * virtual_px_x;
                    }
                } else {
                    return SMALL_FULLWIDTH_ADVANCE_VIRTUAL * virtual_px_x;
                }
            }
            7.0 * virtual_px_x
        };

        if shadow {
            let shadow_alpha = top_color[3].max(bottom_color[3]);
            let shadow_col = [0, 0, 0, shadow_alpha];
            let mut cx = (x + off_x) as f32;
            let cy = y + off_y;
            for ch in text.chars() {
                if ch != ' ' && ch != '\u{3000}' {
                    if let Some(id) = self.glyph_index(ch) {
                        let mask = self.cached_mask(id, px_height, x_scale);
                        Self::blit_cached_mask_solid(
                            &mask,
                            rast,
                            cx.round() as usize,
                            cy,
                            shadow_col,
                        );
                    }
                }
                cx += small_advance_px(ch);
            }
        }

        let mut cx = x as f32;
        for ch in text.chars() {
            if ch != ' ' && ch != '\u{3000}' {
                if let Some(id) = self.glyph_index(ch) {
                    let mask = self.cached_mask(id, px_height, x_scale);
                    Self::blit_cached_mask_gradient(
                        &mask,
                        rast,
                        cx.round() as usize,
                        y,
                        top_color,
                        bottom_color,
                    );
                }
            }
            cx += small_advance_px(ch);
        }
    }

    /// Draws a styled string with horizontal pixel aspect ratio `x_scale`.
    #[allow(clippy::too_many_arguments)]
    pub fn draw_line_styled_aspect(
        &self,
        rast: &mut TextRasterizer,
        text: &str,
        pos: (usize, usize),
        px_height: usize,
        x_scale: f32,
        style: Sh2TextColor,
        shadow: bool,
    ) {
        let gradient = style.to_gradient();
        self.draw_line_gradient_aspect(rast, text, pos, px_height, x_scale, gradient, shadow);
    }

    /// Draws a string centered horizontally at `center_x` with top edge at `y`.
    pub fn draw_line_centered(
        &self,
        rast: &mut TextRasterizer,
        text: &str,
        pos: (usize, usize),
        px_height: usize,
        style: Sh2TextColor,
        shadow: bool,
    ) {
        self.draw_line_centered_aspect(rast, text, pos, px_height, 1.0, style, shadow);
    }

    /// Draws a horizontally centered string with horizontal pixel aspect ratio `x_scale`.
    #[allow(clippy::too_many_arguments)]
    pub fn draw_line_centered_aspect(
        &self,
        rast: &mut TextRasterizer,
        text: &str,
        pos: (usize, usize),
        px_height: usize,
        x_scale: f32,
        style: Sh2TextColor,
        shadow: bool,
    ) {
        let (center_x, y) = pos;
        let w = self.text_width_aspect(text, px_height, x_scale);
        let x = center_x.saturating_sub(w / 2);
        self.draw_line_styled_aspect(rast, text, (x, y), px_height, x_scale, style, shadow);
    }

    /// Draws a solid-color string horizontally centered at signed `center_x` with top edge at
    /// signed `y`, cleanly clipping any off-screen glyphs against the rasterizer bounds.
    ///
    /// Used by `mcDrawBGWord` (`SLUS_202.28` `0x00247630`) / `mcPutBigFont` (`0x00245620`) where
    /// `180px` tall scrolling location watermarks extend beyond both horizontal and vertical edges.
    pub fn draw_line_centered_signed_aspect(
        &self,
        rast: &mut TextRasterizer,
        text: &str,
        pos: (i32, i32),
        px_height: usize,
        x_scale: f32,
        color: [u8; 4],
    ) {
        let (center_x, y) = pos;
        let px_height = px_height.max(4);
        let x_scale = x_scale.max(0.25);
        if y >= rast.height as i32 || y + (px_height as i32) <= 0 || color[3] == 0 {
            return;
        }
        let total_w = self.text_width_aspect(text, px_height, x_scale) as i32;
        let mut cx = (center_x - total_w / 2) as f32;
        for ch in text.chars() {
            if ch != ' ' && ch != '\u{3000}' {
                if let Some(id) = self.glyph_index(ch) {
                    let mask = self.cached_mask(id, px_height, x_scale);
                    Self::blit_cached_mask_solid_signed(&mask, rast, cx.round() as i32, y, color);
                }
            }
            cx += (self.advance(ch) as f32 * px_height as f32 / CELL_H as f32) * x_scale;
        }
    }

    /// Draws one line of text with its top-left at `pos`; optional drop shadow like the menus.
    pub fn draw_line(
        &self,
        rast: &mut TextRasterizer,
        text: &str,
        pos: (usize, usize),
        px_height: usize,
        color: [u8; 4],
        shadow: bool,
    ) {
        self.draw_line_gradient_aspect(rast, text, pos, px_height, 1.0, (color, color), shadow);
    }

    /// Draws one line of text with its top-left at `pos` with vertical two-tone gradient shading
    /// (interpolating from `gradient.0` at the top edge to `gradient.1` at the bottom edge)
    /// and optional drop shadow (`shadow`).
    pub fn draw_line_gradient(
        &self,
        rast: &mut TextRasterizer,
        text: &str,
        pos: (usize, usize),
        px_height: usize,
        gradient: ([u8; 4], [u8; 4]),
        shadow: bool,
    ) {
        self.draw_line_gradient_aspect(rast, text, pos, px_height, 1.0, gradient, shadow);
    }

    /// Draws one line of gradient-shaded text with horizontal pixel aspect ratio `x_scale`.
    #[allow(clippy::too_many_arguments)]
    pub fn draw_line_gradient_aspect(
        &self,
        rast: &mut TextRasterizer,
        text: &str,
        pos: (usize, usize),
        px_height: usize,
        x_scale: f32,
        gradient: ([u8; 4], [u8; 4]),
        shadow: bool,
    ) {
        let (top_color, bottom_color) = gradient;
        let (x, y) = pos;
        let px_height = px_height.max(4);
        let x_scale = x_scale.max(0.25);
        // 1:1 PS2/PC drop shadow (`SLUS_202.28` `fontFlush` `0x001b7530`, `sh2pc.exe`
        // `FUN_00482160` `0x00482160`): `+0x10` Q4 subpixels = `(+1, +1)` virtual pixels in
        // `512×480` space, pure black (`_DAT_01157cc4 = 0x000000`) at 100% foreground alpha.
        let virtual_px_y = px_height as f32 / PS2_FONT_ATLAS_CELL_HEIGHT_VIRTUAL;
        let off_x = (virtual_px_y * x_scale).round().max(1.0) as usize;
        let off_y = virtual_px_y.round().max(1.0) as usize;

        // Pass 0: drop shadow (if enabled) — populates glyph coverage mask cache
        if shadow {
            let shadow_alpha = top_color[3].max(bottom_color[3]);
            let shadow_col = [0, 0, 0, shadow_alpha];
            let mut cx = (x + off_x) as f32;
            let cy = y + off_y;
            for ch in text.chars() {
                if ch != ' ' && ch != '\u{3000}' {
                    if let Some(id) = self.glyph_index(ch) {
                        let mask = self.cached_mask(id, px_height, x_scale);
                        Self::blit_cached_mask_solid(
                            &mask,
                            rast,
                            cx.round() as usize,
                            cy,
                            shadow_col,
                        );
                    }
                }
                cx += (self.advance(ch) as f32 * px_height as f32 / CELL_H as f32) * x_scale;
            }
        }

        // Pass 1: gradient text — reuses cached coverage masks from Pass 0
        let mut cx = x as f32;
        for ch in text.chars() {
            if ch != ' ' && ch != '\u{3000}' {
                if let Some(id) = self.glyph_index(ch) {
                    let mask = self.cached_mask(id, px_height, x_scale);
                    Self::blit_cached_mask_gradient(
                        &mask,
                        rast,
                        cx.round() as usize,
                        y,
                        top_color,
                        bottom_color,
                    );
                }
            }
            cx += (self.advance(ch) as f32 * px_height as f32 / CELL_H as f32) * x_scale;
        }
    }
}
