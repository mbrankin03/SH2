use super::super::subscreens::viewport_512_448;
use crate::font::TextRasterizer;

/// Draws a convex polygon with optional fill and outline colors directly onto `rast`.
pub fn draw_polygon(
    rast: &mut TextRasterizer,
    points: &[(i32, i32)],
    fill: Option<[u8; 4]>,
    outline: Option<[u8; 4]>,
) {
    if points.len() < 3 {
        return;
    }

    let min_y = points.iter().map(|p| p.1).min().unwrap_or(0).max(0) as usize;
    let max_y = points
        .iter()
        .map(|p| p.1)
        .max()
        .unwrap_or(0)
        .min(rast.height as i32 - 1) as usize;

    if let Some(fill_color) = fill {
        let src_a = fill_color[3] as u32;
        if src_a > 0 && rast.width > 0 && rast.height > 0 {
            let inv_a = 255 - src_a;
            let src_r = fill_color[0] as u32 * src_a;
            let src_g = fill_color[1] as u32 * src_a;
            let src_b = fill_color[2] as u32 * src_a;
            let row_stride = rast.width * 4;

            // `native-upgrade` stack scratch capacity for scanline edge intersections:
            // covers all Options UI polygons (3-vertex arrows, 4-vertex quads, 8-vertex octagons)
            // without per-row heap allocation; larger polygons spill to `nodes_heap`.
            const STACK_NODE_CAP: usize = 16;
            let n = points.len();
            let mut nodes_stack = [0.0f32; STACK_NODE_CAP];
            let mut nodes_heap = if n > STACK_NODE_CAP {
                Vec::with_capacity(n)
            } else {
                Vec::new()
            };

            for y in min_y..=max_y {
                let py = y as f32 + 0.5;
                let nodes: &mut [f32] = if n <= STACK_NODE_CAP {
                    let mut count = 0usize;
                    for i in 0..n {
                        let j = (i + 1) % n;
                        let (x0, y0) = (points[i].0 as f32, points[i].1 as f32);
                        let (x1, y1) = (points[j].0 as f32, points[j].1 as f32);

                        if (y0 < py && y1 >= py) || (y1 < py && y0 >= py) {
                            nodes_stack[count] = x0 + (py - y0) / (y1 - y0) * (x1 - x0);
                            count += 1;
                        }
                    }
                    &mut nodes_stack[..count]
                } else {
                    nodes_heap.clear();
                    for i in 0..n {
                        let j = (i + 1) % n;
                        let (x0, y0) = (points[i].0 as f32, points[i].1 as f32);
                        let (x1, y1) = (points[j].0 as f32, points[j].1 as f32);

                        if (y0 < py && y1 >= py) || (y1 < py && y0 >= py) {
                            let intersect_x = x0 + (py - y0) / (y1 - y0) * (x1 - x0);
                            nodes_heap.push(intersect_x);
                        }
                    }
                    nodes_heap.as_mut_slice()
                };
                nodes.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
                let row_base = y * row_stride;
                for chunk in nodes.chunks(2) {
                    if chunk.len() == 2 && chunk[1] >= 0.0 {
                        let start_x = chunk[0].round().max(0.0) as usize;
                        let end_x = (chunk[1].round() as usize).min(rast.width - 1);
                        if start_x > end_x {
                            continue;
                        }
                        let span_start = row_base + start_x * 4;
                        let span_end = row_base + (end_x + 1) * 4;
                        if src_a == 255 {
                            for px in rast.pixels[span_start..span_end].as_chunks_mut::<4>().0 {
                                *px = fill_color;
                            }
                        } else {
                            // Fast path (`SH2-530`): direct 4-byte copy on transparent pixels
                            // (`dst_a == 0`, hitting 100% of ~4.48M chamfered panel pixels after
                            // `clear()`) + integer Porter-Duff over non-empty pixels (matching
                            // `TextRasterizer::fill_rect`, eliminating 5 `f32` divisions/pixel).
                            for px in rast.pixels[span_start..span_end].as_chunks_mut::<4>().0 {
                                let dst_a = px[3] as u32;
                                if dst_a == 0 {
                                    *px = fill_color;
                                } else {
                                    let dst_weight = (dst_a * inv_a) / 255;
                                    let out_a = (src_a + dst_weight).clamp(1, 255);
                                    px[0] = ((src_r + px[0] as u32 * dst_weight) / out_a).min(255)
                                        as u8;
                                    px[1] = ((src_g + px[1] as u32 * dst_weight) / out_a).min(255)
                                        as u8;
                                    px[2] = ((src_b + px[2] as u32 * dst_weight) / out_a).min(255)
                                        as u8;
                                    px[3] = out_a as u8;
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    if let Some(outline_color) = outline {
        let n = points.len();
        for i in 0..n {
            let j = (i + 1) % n;
            draw_thick_line(
                rast,
                points[i].0,
                points[i].1,
                points[j].0,
                points[j].1,
                1,
                outline_color,
            );
        }
    }
}

/// Bresenham's line algorithm with thickness.
pub(super) fn draw_thick_line(
    rast: &mut TextRasterizer,
    x0: i32,
    y0: i32,
    x1: i32,
    y1: i32,
    thickness: i32,
    color: [u8; 4],
) {
    let dx = (x1 - x0).abs();
    let dy = (y1 - y0).abs();
    let sx = if x0 < x1 { 1 } else { -1 };
    let sy = if y0 < y1 { 1 } else { -1 };
    let mut err = dx - dy;

    let mut cx = x0;
    let mut cy = y0;
    let radius = thickness / 2;

    loop {
        for oy in -radius..=radius {
            for ox in -radius..=radius {
                let px = cx + ox;
                let py = cy + oy;
                if px >= 0 && px < rast.width as i32 && py >= 0 && py < rast.height as i32 {
                    let idx = (py as usize * rast.width + px as usize) * 4;
                    let s_a = color[3] as f32 / 255.0;
                    let d_a = rast.pixels[idx + 3] as f32 / 255.0;
                    let out_a = s_a + d_a * (1.0 - s_a);
                    if out_a > 0.0 {
                        let r = (color[0] as f32 * s_a
                            + rast.pixels[idx] as f32 * d_a * (1.0 - s_a))
                            / out_a;
                        let g = (color[1] as f32 * s_a
                            + rast.pixels[idx + 1] as f32 * d_a * (1.0 - s_a))
                            / out_a;
                        let b = (color[2] as f32 * s_a
                            + rast.pixels[idx + 2] as f32 * d_a * (1.0 - s_a))
                            / out_a;
                        rast.pixels[idx] = r.clamp(0.0, 255.0) as u8;
                        rast.pixels[idx + 1] = g.clamp(0.0, 255.0) as u8;
                        rast.pixels[idx + 2] = b.clamp(0.0, 255.0) as u8;
                        rast.pixels[idx + 3] = (out_a * 255.0).clamp(0.0, 255.0) as u8;
                    }
                }
            }
        }

        if cx == x1 && cy == y1 {
            break;
        }
        let e2 = 2 * err;
        if e2 > -dy {
            err -= dy;
            cx += sx;
        }
        if e2 < dx {
            err += dx;
            cy += sy;
        }
    }
}

/// Draws an authentic PS2 volume bar (`Item/otn_option.c` `look_bgm` `0x002159d0`, `look_se`
/// `0x00216500`):
/// - Active (`lit == true`): `9×23` outer bevel (`top-left 0xb0`, `bottom-right 0x40`) with
///   `5×19` inner face (`0x80`).
/// - Inactive (`lit == false`): `5×19` inner rect only (`0x50`), inset by `(2, 2)`.
/// - When the row is unselected, alpha is halved (`0x40` in PS2 GS 0..128 = `128` in 8-bit).
pub(super) fn draw_volume_block(
    rast: &mut TextRasterizer,
    x: i32,
    y: i32,
    scale_x: f32,
    scale_y: f32,
    lit: bool,
    row_selected: bool,
) {
    let w = (9.0 * scale_x).round().max(4.0) as i32;
    let h = (23.0 * scale_y).round().max(8.0) as i32;
    let bx = (2.0 * scale_x).round().max(1.0) as i32;
    let by = (2.0 * scale_y).round().max(1.0) as i32;
    let a = if row_selected { 255u8 } else { 128u8 };

    if !lit {
        // Inactive bar: inner 5×19 rect only (`0x40505050`)
        let ix = (x + bx).max(0) as usize;
        let iy = (y + by).max(0) as usize;
        let iw = (w - 2 * bx).max(1) as usize;
        let ih = (h - 2 * by).max(1) as usize;
        rast.fill_rect(ix, iy, iw, ih, [0x50, 0x50, 0x50, a]);
        return;
    }

    let bevel_tl = [0xb0, 0xb0, 0xb0, a];
    let bevel_br = [0x40, 0x40, 0x40, a];
    let inner_fill = [0x80, 0x80, 0x80, a];

    // Clip signed rect `(rx, ry, rw, rh)` to rasterizer bounds and fill via row-slice `fill_rect`
    // (`SH2-530`), avoiding per-pixel `blend_pixel` loops while keeping 5 non-overlapping regions
    // (zero double-blending when `a == 128`).
    let fill_clipped =
        |rast: &mut TextRasterizer, rx: i32, ry: i32, rw: i32, rh: i32, c: [u8; 4]| {
            if rw <= 0 || rh <= 0 {
                return;
            }
            let x0 = rx.max(0);
            let y0 = ry.max(0);
            let x1 = (rx + rw).min(rast.width as i32);
            let y1 = (ry + rh).min(rast.height as i32);
            if x0 < x1 && y0 < y1 {
                rast.fill_rect(
                    x0 as usize,
                    y0 as usize,
                    (x1 - x0) as usize,
                    (y1 - y0) as usize,
                    c,
                );
            }
        };

    let bx_eff = bx.min(w / 2);
    let by_eff = by.min(h / 2);
    let mid_w = w - 2 * bx_eff;
    let mid_h = h - 2 * by_eff;

    // Top bevel: `[0..w, 0..by]`
    fill_clipped(rast, x, y, w, by_eff, bevel_tl);
    // Left bevel below top: `[0..bx, by..h]`
    fill_clipped(rast, x, y + by_eff, bx_eff, h - by_eff, bevel_tl);
    // Right bevel below top: `[w - bx..w, by..h]`
    fill_clipped(
        rast,
        x + w - bx_eff,
        y + by_eff,
        bx_eff,
        h - by_eff,
        bevel_br,
    );
    // Bottom bevel between left & right: `[bx..w - bx, h - by..h]`
    fill_clipped(rast, x + bx_eff, y + h - by_eff, mid_w, by_eff, bevel_br);
    // Inner face: `[bx..w - bx, by..h - by]`
    fill_clipped(rast, x + bx_eff, y + by_eff, mid_w, mid_h, inner_fill);
}

/// Draws the PS2 dark gradient row selection highlight bar (`look_cur` `0x002184e0`):
/// 15 pairs of 1px horizontal strips above & below `cy` spanning `x ∈ [-226, +226]`,
/// pure black with alpha tapering from `15` at center to `1` at `±14px`.
pub(super) fn draw_look_cur_bar(rast: &mut TextRasterizer, cy_512: f32) {
    let (x_off, sx, sy) = viewport_512_448(rast);
    let x0 = (x_off + (-226.0 + 256.0) * sx).round().max(0.0) as usize;
    let x1 = (x_off + (226.0 + 256.0) * sx)
        .round()
        .min(rast.width as f32) as usize;
    let bar_w = x1.saturating_sub(x0);
    if bar_w == 0 {
        return;
    }
    let strip_h = sy.ceil().max(1.0) as usize;
    for i in 0..15i32 {
        // PS2 alpha `(15 - i)` in 0..128 scale -> `((15 - i) * 2)` in 0..255
        let alpha = ((15 - i) * 2).min(255) as u8;
        let color = [0, 0, 0, alpha];
        let y_up = ((cy_512 - i as f32 + 224.0) * sy).round().max(0.0) as usize;
        let y_dn = ((cy_512 + i as f32 + 224.0) * sy).round().max(0.0) as usize;
        rast.fill_rect(x0, y_up, bar_w, strip_h, color);
        if i > 0 {
            rast.fill_rect(x0, y_dn, bar_w, strip_h, color);
        }
    }
}
