use super::TextRasterizer;

impl TextRasterizer {
    #[allow(clippy::too_many_arguments)]
    pub fn blit_rgba_scaled(
        &mut self,
        dst_x: usize,
        dst_y: usize,
        dst_w: usize,
        dst_h: usize,
        src_rgba: &[u8],
        src_w: usize,
        src_h: usize,
        alpha_mul: f32,
    ) {
        if dst_w == 0 || dst_h == 0 {
            return;
        }
        self.blit_rgba_subrect_scaled(
            (
                dst_x as f32,
                dst_y as f32,
                (dst_x + dst_w) as f32,
                (dst_y + dst_h) as f32,
            ),
            (0.0, 0.0, 1.0, 1.0),
            src_rgba,
            src_w,
            src_h,
            alpha_mul,
        );
    }

    /// Fast-path axis-aligned sub-rectangle RGBA8 blitter mapping normalized source UVs
    /// `(u0, v0, u1, v1)` into destination screen rect `(dst_x0, dst_y0, dst_x1, dst_y1)`.
    ///
    /// Uses a direct-write fast path when `alpha_mul >= 1.0` and the sampled source pixel is
    /// fully opaque (`alpha == 255`), avoiding per-pixel triangle barycentric evaluation.
    /// Produces pixel-identical output to [`Self::blit_overlay_triangles`] for axis-aligned quads.
    #[allow(clippy::too_many_arguments)]
    pub fn blit_rgba_subrect_scaled(
        &mut self,
        dst_rect: (f32, f32, f32, f32),
        uv_rect: (f32, f32, f32, f32),
        src_rgba: &[u8],
        src_w: usize,
        src_h: usize,
        alpha_mul: f32,
    ) {
        let (x0, y0, x1, y1) = dst_rect;
        let (u0, v0, u1, v1) = uv_rect;
        let dst_w = x1 - x0;
        let dst_h = y1 - y0;
        if dst_w <= 1e-4
            || dst_h <= 1e-4
            || src_w == 0
            || src_h == 0
            || src_rgba.len() < src_w * src_h * 4
            || alpha_mul <= 0.0
        {
            return;
        }

        let start_x = ((x0 - 0.5).ceil().max(0.0) as usize).min(self.width);
        let end_x = (((x1 - 0.5).floor() + 1.0).max(0.0) as usize).min(self.width);
        let start_y = ((y0 - 0.5).ceil().max(0.0) as usize).min(self.height);
        let end_y = (((y1 - 0.5).floor() + 1.0).max(0.0) as usize).min(self.height);
        if start_x >= end_x || start_y >= end_y {
            return;
        }

        let a_scale = alpha_mul.clamp(0.0, 1.0);
        let opaque_mul = a_scale >= 1.0 - 1e-6;
        let du_dx = (u1 - u0) / dst_w;
        let dv_dy = (v1 - v0) / dst_h;
        let src_w_f = src_w as f32;
        let src_h_f = src_h as f32;
        let src_w_max = src_w - 1;
        let src_h_max = src_h - 1;
        let dst_stride = self.width * 4;
        let src_stride = src_w * 4;

        for y in start_y..end_y {
            let py = y as f32 + 0.5;
            let v = (v0 + (py - y0) * dv_dy).clamp(0.0, 1.0);
            let sy = ((v * src_h_f) as usize).min(src_h_max);
            let src_row = &src_rgba[sy * src_stride..(sy + 1) * src_stride];
            let dst_row = &mut self.pixels[y * dst_stride..(y + 1) * dst_stride];

            for x in start_x..end_x {
                let px = x as f32 + 0.5;
                let u = (u0 + (px - x0) * du_dx).clamp(0.0, 1.0);
                let sx = ((u * src_w_f) as usize).min(src_w_max);
                let s_ofs = sx * 4;
                let raw_a = src_row[s_ofs + 3];
                if raw_a == 0 {
                    continue;
                }
                let d_ofs = x * 4;
                if opaque_mul && raw_a == 255 {
                    dst_row[d_ofs..d_ofs + 4].copy_from_slice(&src_row[s_ofs..s_ofs + 4]);
                    continue;
                }
                let sa = if opaque_mul {
                    raw_a
                } else {
                    (f32::from(raw_a) * a_scale).round() as u8
                };
                if sa == 0 {
                    continue;
                }
                let alpha = u32::from(sa);
                if alpha == 255 {
                    dst_row[d_ofs] = src_row[s_ofs];
                    dst_row[d_ofs + 1] = src_row[s_ofs + 1];
                    dst_row[d_ofs + 2] = src_row[s_ofs + 2];
                    dst_row[d_ofs + 3] = 255;
                } else {
                    let dst_a = u32::from(dst_row[d_ofs + 3]);
                    if dst_a == 0 {
                        dst_row[d_ofs] = src_row[s_ofs];
                        dst_row[d_ofs + 1] = src_row[s_ofs + 1];
                        dst_row[d_ofs + 2] = src_row[s_ofs + 2];
                        dst_row[d_ofs + 3] = sa;
                    } else {
                        let inv_alpha = 255 - alpha;
                        let dst_weight = (dst_a * inv_alpha) / 255;
                        let out_a = (alpha + dst_weight).clamp(1, 255);
                        dst_row[d_ofs] = ((u32::from(src_row[s_ofs]) * alpha
                            + u32::from(dst_row[d_ofs]) * dst_weight)
                            / out_a)
                            .min(255) as u8;
                        dst_row[d_ofs + 1] = ((u32::from(src_row[s_ofs + 1]) * alpha
                            + u32::from(dst_row[d_ofs + 1]) * dst_weight)
                            / out_a)
                            .min(255) as u8;
                        dst_row[d_ofs + 2] = ((u32::from(src_row[s_ofs + 2]) * alpha
                            + u32::from(dst_row[d_ofs + 2]) * dst_weight)
                            / out_a)
                            .min(255) as u8;
                        dst_row[d_ofs + 3] = out_a as u8;
                    }
                }
            }
        }
    }

    /// Rasterizes a 6-vertex triangle pair `[(x, y, u, v); 6]` (such as produced by
    /// `OverlaySpriteQuad::to_viewport_triangles`) sampling from `src_rgba` (`src_w x src_h`).
    pub fn blit_overlay_triangles(
        &mut self,
        tris: &[(f32, f32, f32, f32); 6],
        src_rgba: &[u8],
        src_w: usize,
        src_h: usize,
        alpha_mul: f32,
    ) {
        let clip = [0.0, 0.0, self.width as f32, self.height as f32];
        self.blit_overlay_triangles_clipped(tris, src_rgba, src_w, src_h, alpha_mul, clip);
    }

    /// Rasterizes a 6-vertex triangle pair `[(x, y, u, v); 6]` (including arbitrarily rotated quads
    /// such as the Grandfather Clock hands or Safe Dial) clipped per-pixel to `clip_rect`
    /// `[min_x, min_y, max_x, max_y]`.
    pub fn blit_overlay_triangles_clipped(
        &mut self,
        tris: &[(f32, f32, f32, f32); 6],
        src_rgba: &[u8],
        src_w: usize,
        src_h: usize,
        alpha_mul: f32,
        clip_rect: [f32; 4],
    ) {
        self.rasterize_textured_triangle_clipped(
            tris[0], tris[1], tris[2], src_rgba, src_w, src_h, alpha_mul, clip_rect,
        );
        self.rasterize_textured_triangle_clipped(
            tris[3], tris[4], tris[5], src_rgba, src_w, src_h, alpha_mul, clip_rect,
        );
    }

    /// Rasterizes a single textured 2D triangle `p0, p1, p2` where each vertex is `(x, y, u, v)`.
    #[allow(clippy::too_many_arguments)]
    pub fn rasterize_textured_triangle(
        &mut self,
        p0: (f32, f32, f32, f32),
        p1: (f32, f32, f32, f32),
        p2: (f32, f32, f32, f32),
        src_rgba: &[u8],
        src_w: usize,
        src_h: usize,
        alpha_mul: f32,
    ) {
        let clip = [0.0, 0.0, self.width as f32, self.height as f32];
        self.rasterize_textured_triangle_clipped(
            p0, p1, p2, src_rgba, src_w, src_h, alpha_mul, clip,
        );
    }

    /// Rasterizes a single textured 2D triangle `p0, p1, p2` clipped to `clip_rect`
    /// `[clip_x0, clip_y0, clip_x1, clip_y1]`.
    #[allow(clippy::too_many_arguments)]
    pub fn rasterize_textured_triangle_clipped(
        &mut self,
        p0: (f32, f32, f32, f32),
        p1: (f32, f32, f32, f32),
        p2: (f32, f32, f32, f32),
        src_rgba: &[u8],
        src_w: usize,
        src_h: usize,
        alpha_mul: f32,
        clip_rect: [f32; 4],
    ) {
        if src_w == 0 || src_h == 0 || src_rgba.len() < src_w * src_h * 4 || alpha_mul <= 0.0 {
            return;
        }
        let [cx0, cy0, cx1, cy1] = clip_rect;
        let min_x = p0.0.min(p1.0).min(p2.0).max(cx0).floor().max(0.0) as usize;
        let max_x = (p0.0.max(p1.0).max(p2.0).min(cx1).ceil().max(0.0) as usize).min(self.width);
        let min_y = p0.1.min(p1.1).min(p2.1).max(cy0).floor().max(0.0) as usize;
        let max_y = (p0.1.max(p1.1).max(p2.1).min(cy1).ceil().max(0.0) as usize).min(self.height);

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
        let a_scale = alpha_mul.clamp(0.0, 1.0);

        for y in min_y..max_y {
            let py = (y as f32) + 0.5;
            if py < cy0 || py >= cy1 {
                continue;
            }
            for x in min_x..max_x {
                let px = (x as f32) + 0.5;
                if px < cx0 || px >= cx1 {
                    continue;
                }
                let w0 = edge(p1.0, p1.1, p2.0, p2.1, px, py) * inv_area;
                let w1 = edge(p2.0, p2.1, p0.0, p0.1, px, py) * inv_area;
                let w2 = 1.0 - w0 - w1;
                if w0 >= -1e-4 && w1 >= -1e-4 && w2 >= -1e-4 {
                    let u = (w0 * p0.2 + w1 * p1.2 + w2 * p2.2).clamp(0.0, 1.0);
                    let v = (w0 * p0.3 + w1 * p1.3 + w2 * p2.3).clamp(0.0, 1.0);
                    let sx = ((u * (src_w as f32)).floor() as usize).min(src_w - 1);
                    let sy = ((v * (src_h as f32)).floor() as usize).min(src_h - 1);
                    let s_ofs = (sy * src_w + sx) * 4;
                    let sa = ((src_rgba[s_ofs + 3] as f32) * a_scale).round() as u8;
                    if sa > 0 {
                        self.blend_pixel(
                            x,
                            y,
                            [
                                src_rgba[s_ofs],
                                src_rgba[s_ofs + 1],
                                src_rgba[s_ofs + 2],
                                sa,
                            ],
                        );
                    }
                }
            }
        }
    }
}
