//! Minimal embedded 8x8 bitmap font and text rasterizer for UI menus and options.

/// 8x8 standard ASCII font patterns (32..=126).
/// Each glyph is 8 bytes, representing 8 rows of 1-bit pixels.
#[rustfmt::skip]
mod bitmap;
mod blit;

use bitmap::FONT_8X8;

/// Text overlay buffer rasterizing 8x8 font glyphs with scale, shadow, and color.
pub struct TextRasterizer {
    pub width: usize,
    pub height: usize,
    pub pixels: Vec<u8>,
}

impl TextRasterizer {
    pub fn new(width: usize, height: usize) -> Self {
        Self {
            width,
            height,
            pixels: vec![0u8; width * height * 4],
        }
    }

    pub fn clear(&mut self) {
        self.pixels.fill(0);
    }

    /// Resizes the software rasterizer buffer to `width x height` pixels and clears it to
    /// transparent black when dimensions change (`SH2-124`).
    ///
    /// Returns `true` if the dimensions actually changed.
    pub fn resize(&mut self, width: usize, height: usize) -> bool {
        let width = width.max(1);
        let height = height.max(1);
        if self.width == width && self.height == height {
            return false;
        }
        self.width = width;
        self.height = height;
        let new_len = width * height * 4;
        let shrinking = new_len < self.pixels.capacity();
        self.pixels.clear();
        self.pixels.resize(new_len, 0);
        if shrinking {
            self.pixels.shrink_to_fit();
        }
        true
    }

    /// Blends an RGBA pixel into the buffer using standard alpha compositing.
    pub fn blend_pixel(&mut self, x: usize, y: usize, color: [u8; 4]) {
        if x >= self.width || y >= self.height {
            return;
        }
        let alpha = color[3] as u32;
        if alpha == 0 {
            return;
        }
        let offset = (y * self.width + x) * 4;
        if alpha == 255 {
            self.pixels[offset..offset + 4].copy_from_slice(&color);
        } else {
            let dst_a = self.pixels[offset + 3] as u32;
            if dst_a == 0 {
                // Straight-alpha output (matching `AtlasFont::blend` and GPU `ALPHA_BLENDING`):
                // writing premultiplied RGB onto a transparent pixel would double-multiply by alpha on GPU blit.
                self.pixels[offset..offset + 4].copy_from_slice(&color);
            } else {
                let inv_alpha = 255 - alpha;
                let out_a = (alpha + (dst_a * inv_alpha) / 255).clamp(1, 255);
                let dst_weight = (dst_a * inv_alpha) / 255;
                for (c, &src) in color.iter().enumerate().take(3) {
                    let dst = self.pixels[offset + c] as u32;
                    self.pixels[offset + c] =
                        ((src as u32 * alpha + dst * dst_weight) / out_a).min(255) as u8;
                }
                self.pixels[offset + 3] = out_a as u8;
            }
        }
    }

    /// Draw string with drop shadow at (x, y) with a given scale factor.
    pub fn draw_text(
        &mut self,
        text: &str,
        x: usize,
        y: usize,
        scale: usize,
        color: [u8; 4],
        shadow: bool,
    ) {
        if shadow {
            let shadow_color = [0, 0, 0, (color[3] as f32 * 0.8) as u8];
            self.draw_string_raw(text, x + scale, y + scale, scale, shadow_color);
        }
        self.draw_string_raw(text, x, y, scale, color);
    }

    fn draw_string_raw(
        &mut self,
        text: &str,
        mut cx: usize,
        cy: usize,
        scale: usize,
        color: [u8; 4],
    ) {
        for ch in text.chars() {
            let code = ch as usize;
            if (32..=126).contains(&code) {
                let glyph = &FONT_8X8[code - 32];
                for (row_idx, &row) in glyph.iter().enumerate() {
                    for col_idx in 0..8 {
                        if (row & (0x80 >> col_idx)) != 0 {
                            for dy in 0..scale {
                                for dx in 0..scale {
                                    let px = cx + col_idx * scale + dx;
                                    let py = cy + row_idx * scale + dy;
                                    if px < self.width && py < self.height {
                                        let offset = (py * self.width + px) * 4;
                                        self.pixels[offset] = color[0];
                                        self.pixels[offset + 1] = color[1];
                                        self.pixels[offset + 2] = color[2];
                                        self.pixels[offset + 3] = color[3];
                                    }
                                }
                            }
                        }
                    }
                }
            }
            cx += 8 * scale;
        }
    }

    /// Fills a solid or semi-transparent axis-aligned rectangle `(x0, y0, w, h)`.
    ///
    /// Uses a direct row-slice fill fast path when `color[3] == 255` (opaque) and skips
    /// work entirely when `color[3] == 0`.
    pub fn fill_rect(&mut self, x0: usize, y0: usize, w: usize, h: usize, color: [u8; 4]) {
        let alpha = color[3] as u32;
        if alpha == 0 || w == 0 || h == 0 || x0 >= self.width || y0 >= self.height {
            return;
        }
        let x1 = x0.saturating_add(w).min(self.width);
        let y1 = y0.saturating_add(h).min(self.height);
        if x0 >= x1 || y0 >= y1 {
            return;
        }
        if alpha == 255 {
            if x0 == 0 && x1 == self.width {
                let start = y0 * self.width * 4;
                let end = y1 * self.width * 4;
                for px in self.pixels[start..end].as_chunks_mut::<4>().0 {
                    *px = color;
                }
            } else {
                let row_stride = self.width * 4;
                for y in y0..y1 {
                    let row_start = y * row_stride + x0 * 4;
                    let row_end = y * row_stride + x1 * 4;
                    for px in self.pixels[row_start..row_end].as_chunks_mut::<4>().0 {
                        *px = color;
                    }
                }
            }
            return;
        }

        let inv_alpha = 255 - alpha;
        let row_stride = self.width * 4;
        let src0 = color[0] as u32 * alpha;
        let src1 = color[1] as u32 * alpha;
        let src2 = color[2] as u32 * alpha;
        for y in y0..y1 {
            let row_start = y * row_stride + x0 * 4;
            let row_end = y * row_stride + x1 * 4;
            for px in self.pixels[row_start..row_end].as_chunks_mut::<4>().0 {
                let dst_a = px[3] as u32;
                if dst_a == 0 {
                    *px = color;
                } else {
                    let dst_weight = (dst_a * inv_alpha) / 255;
                    let out_a = (alpha + dst_weight).clamp(1, 255);
                    px[0] = ((src0 + px[0] as u32 * dst_weight) / out_a).min(255) as u8;
                    px[1] = ((src1 + px[1] as u32 * dst_weight) / out_a).min(255) as u8;
                    px[2] = ((src2 + px[2] as u32 * dst_weight) / out_a).min(255) as u8;
                    px[3] = out_a as u8;
                }
            }
        }
    }

    /// Draws a rectangular outline `(x0, y0, w, h)` with the given `thickness`.
    pub fn draw_rect_outline(
        &mut self,
        x0: usize,
        y0: usize,
        w: usize,
        h: usize,
        thickness: usize,
        color: [u8; 4],
    ) {
        if w == 0 || h == 0 || thickness == 0 {
            return;
        }
        let t = thickness.min(w).min(h);
        self.fill_rect(x0, y0, w, t, color);
        self.fill_rect(x0, y0 + h - t, w, t, color);
        self.fill_rect(x0, y0 + t, t, h.saturating_sub(2 * t), color);
        self.fill_rect(x0 + w - t, y0 + t, t, h.saturating_sub(2 * t), color);
    }

    /// Blits an RGBA8 texture (`src_rgba`, `src_w x src_h`) scaled into `(dst_x, dst_y, dst_w, dst_h)`.
    #[allow(clippy::too_many_arguments)]
    /// Draws an integer Bresenham line segment from `(x0, y0)` to `(x1, y1)` with `thickness` pixels.
    pub fn draw_line(
        &mut self,
        x0: i32,
        y0: i32,
        x1: i32,
        y1: i32,
        thickness: usize,
        color: [u8; 4],
    ) {
        let mut x = x0;
        let mut y = y0;
        let dx = (x1 - x0).abs();
        let dy = -(y1 - y0).abs();
        let sx = if x0 < x1 { 1 } else { -1 };
        let sy = if y0 < y1 { 1 } else { -1 };
        let mut err = dx + dy;
        let half = (thickness.max(1) / 2) as i32;
        let t = thickness.max(1);

        loop {
            let px = (x - half).max(0) as usize;
            let py = (y - half).max(0) as usize;
            if x >= -half && y >= -half {
                self.fill_rect(px, py, t, t, color);
            }
            if x == x1 && y == y1 {
                break;
            }
            let e2 = 2 * err;
            if e2 >= dy {
                err += dy;
                x += sx;
            }
            if e2 <= dx {
                err += dx;
                y += sy;
            }
        }
    }

    /// Rasterizes a solid-color 2D triangle given screen-space vertices `[(x, y); 3]`.
    pub fn fill_triangle(&mut self, verts: [(f32, f32); 3], color: [u8; 4]) {
        let [p0, p1, p2] = verts;
        let min_x = p0.0.min(p1.0).min(p2.0).floor().max(0.0) as usize;
        let max_x = (p0.0.max(p1.0).max(p2.0).ceil().max(0.0) as usize).min(self.width);
        let min_y = p0.1.min(p1.1).min(p2.1).floor().max(0.0) as usize;
        let max_y = (p0.1.max(p1.1).max(p2.1).ceil().max(0.0) as usize).min(self.height);
        if min_x >= max_x || min_y >= max_y {
            return;
        }
        let edge = |ax: f32, ay: f32, bx: f32, by: f32, px: f32, py: f32| -> f32 {
            (px - ax) * (by - ay) - (py - ay) * (bx - ax)
        };
        let area = edge(p0.0, p0.1, p1.0, p1.1, p2.0, p2.1);
        if area.abs() < 1e-4 {
            return;
        }
        let inv_area = 1.0 / area;
        for y in min_y..max_y {
            let py = (y as f32) + 0.5;
            for x in min_x..max_x {
                let px = (x as f32) + 0.5;
                let w0 = edge(p1.0, p1.1, p2.0, p2.1, px, py) * inv_area;
                let w1 = edge(p2.0, p2.1, p0.0, p0.1, px, py) * inv_area;
                let w2 = 1.0 - w0 - w1;
                if w0 >= -1e-4 && w1 >= -1e-4 && w2 >= -1e-4 {
                    self.blend_pixel(x, y, color);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests;
