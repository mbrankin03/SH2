//! Multi-aspect `4:3` / `16:9` / `21:9` / `32:9` safe-frame frustum guide renderer (`SH2-89`, `SH2-77`).

use sh2_debug::{compute_safe_frame_rects, SafeFrameGuide, SafeFrameRect};

use crate::font::TextRasterizer;

const SHADOW_COLOR: [u8; 4] = [0, 0, 0, 210];
const LABEL_BG_COLOR: [u8; 4] = [10, 12, 16, 200];

fn guide_color(rect: &SafeFrameRect) -> [u8; 4] {
    if rect.is_authored_4x3 {
        [245, 200, 95, 235] // Warm amber for original PS2 4:3 authored cutscene frame
    } else if (rect.aspect - (16.0 / 9.0)).abs() < 0.05 {
        [120, 210, 240, 215] // Cool cyan for 16:9
    } else if (rect.aspect - (64.0 / 27.0)).abs() < 0.05 {
        [130, 230, 165, 215] // Emerald for 21:9
    } else {
        [205, 160, 245, 215] // Lavender for 32:9
    }
}

/// Renders active safe-frame aspect guide rectangles with corner L-brackets and aspect badges.
pub fn draw_safe_frame_guides(rasterizer: &mut TextRasterizer, guide: SafeFrameGuide) {
    if guide == SafeFrameGuide::Off || rasterizer.width == 0 || rasterizer.height == 0 {
        return;
    }
    let w = rasterizer.width as f32;
    let h = rasterizer.height as f32;
    let viewport_aspect = w / h.max(1.0);
    let rects = compute_safe_frame_rects(viewport_aspect, guide);
    let scale = if rasterizer.width >= 2200 { 2 } else { 1 };
    let thick = 2 * scale;
    let bracket_len = 18 * scale;

    for rect in &rects {
        let x0 = (rect.x0 * w).round() as usize;
        let y0 = (rect.y0 * h).round() as usize;
        let x1 = (rect.x1 * w).round() as usize;
        let y1 = (rect.y1 * h).round() as usize;
        let rw = x1.saturating_sub(x0).max(thick * 2);
        let rh = y1.saturating_sub(y0).max(thick * 2);
        let color = guide_color(rect);

        // Outer 1px dark contrast halo + crisp guide outline
        if x0 > 0 && y0 > 0 {
            rasterizer.draw_rect_outline(
                x0.saturating_sub(1),
                y0.saturating_sub(1),
                (rw + 2).min(rasterizer.width.saturating_sub(x0.saturating_sub(1))),
                (rh + 2).min(rasterizer.height.saturating_sub(y0.saturating_sub(1))),
                1,
                SHADOW_COLOR,
            );
        }
        rasterizer.draw_rect_outline(x0, y0, rw, rh, thick, color);

        // Reinforced corner L-brackets for quick visual framing
        let bt = thick + scale;
        let bl = bracket_len.min(rw / 3).min(rh / 3);
        let rx = x0 + rw;
        let by = y0 + rh;
        // Top-left
        rasterizer.fill_rect(x0, y0, bl, bt, color);
        rasterizer.fill_rect(x0, y0, bt, bl, color);
        // Top-right
        rasterizer.fill_rect(rx.saturating_sub(bl), y0, bl, bt, color);
        rasterizer.fill_rect(rx.saturating_sub(bt), y0, bt, bl, color);
        // Bottom-left
        rasterizer.fill_rect(x0, by.saturating_sub(bt), bl, bt, color);
        rasterizer.fill_rect(x0, by.saturating_sub(bl), bt, bl, color);
        // Bottom-right
        rasterizer.fill_rect(rx.saturating_sub(bl), by.saturating_sub(bt), bl, bt, color);
        rasterizer.fill_rect(rx.saturating_sub(bt), by.saturating_sub(bl), bt, bl, color);

        // Bottom-left aspect badge (clear of top panels & bottom hotkey footer)
        let badge_w = (rect.label.len() * 8 + 10) * scale;
        let badge_h = 14 * scale;
        let bx = (x0 + 6 * scale).min(rasterizer.width.saturating_sub(badge_w + 4));
        let bottom_pad = if by + 40 * scale >= rasterizer.height {
            42 * scale
        } else {
            6 * scale
        };
        let by_badge = by.saturating_sub(badge_h + bottom_pad).max(4);
        rasterizer.fill_rect(bx, by_badge, badge_w, badge_h, LABEL_BG_COLOR);
        rasterizer.draw_rect_outline(bx, by_badge, badge_w, badge_h, 1, color);
        rasterizer.draw_text(
            rect.label,
            bx + 5 * scale,
            by_badge + 3 * scale,
            scale,
            color,
            true,
        );
    }
}
