//! Fullscreen `examine_main` (`SLUS_202.28` `0x001d3a00`) backdrop framing, brightness, fade
//! scrim, and sparse reading-text foreground helpers (`SH2-410`).

use std::borrow::Cow;

use crate::atlas_font::{AtlasFont, Sh2TextColor};
use crate::font::TextRasterizer;
use crate::inventory::widgets::Ps2Canvas;
use crate::inventory::{localized_strings, ExaminePhase, InventoryScreen};
use sh2_core::item_metadata;

/// Computes the aspect-preserving swapchain viewport `(dx, dy, dw, dh)` for a fullscreen
/// `examine_main` (`SLUS_202.28` `0x001d3a00`, `otn_itemmain.c:1699, 1729`) backdrop texture
/// inside the centered 4:3 PS2 UI canvas `canvas_vp = (vx, vy, vw, vh)` (`ps2_ui_canvas_rect`).
///
/// Matches the exact framing of [`super::draw_inventory_screen`]'s examine overlay while allowing
/// `sh2-app` to blit the cached GPU texture directly without per-frame 4K CPU resampling (`SH2-410`).
#[must_use]
pub fn fullscreen_examine_backdrop_viewport(
    canvas_vp: (f32, f32, f32, f32),
    tex_w: usize,
    tex_h: usize,
) -> (f32, f32, f32, f32) {
    let (vx, vy, vw, vh) = canvas_vp;
    let aspect = tex_w.max(1) as f32 / tex_h.max(1) as f32;
    let mut dh = vh.max(1.0);
    let mut dw = dh * aspect;
    if dw > vw {
        let scale = vw / dw.max(1.0);
        dw *= scale;
        dh *= scale;
    }
    let dx = vx + (vw - dw) * 0.5;
    let dy = vy + (vh - dh) * 0.5;
    (dx, dy, dw, dh)
}

/// Computes the 1:1 PS2 sRGB brightness multiplier (`0.0..=1.0`) for the fullscreen examine
/// backdrop (`SLUS_202.28` `examine_main` `0x001d3a00`, `otn_itemmain.c:1678-1699`):
/// - `FullscreenInspect`: `1.0` (`_examine_rgb = 0x80 = 128`).
/// - `FullscreenReading`: `(examine_rgb / 128.0).clamp(0.0, 1.0)` (`128 -> 69` = `0x80 -> 0x45`).
#[must_use]
pub fn fullscreen_examine_backdrop_srgb_brightness(screen: &InventoryScreen) -> f32 {
    if screen.examine_phase == ExaminePhase::FullscreenReading {
        (screen.examine_rgb / 128.0).clamp(0.0, 1.0)
    } else {
        1.0
    }
}

/// Computes the 8-bit fullscreen black fade scrim alpha (`0..=255`) for `screen.screen_fade_alpha`
/// (`SLUS_202.28` `itemmain` `0x001cdb40`, `item_fade_out` `0x001db0e0`, `item_examine_fade_out`
/// `0x001db170`, `examine_main` `0x001d3a00`).
#[must_use]
pub fn fullscreen_examine_fade_scrim_alpha(screen: &InventoryScreen) -> u8 {
    if screen.screen_fade_alpha > 0.001 {
        (screen.screen_fade_alpha.clamp(0.0, 1.0) * 255.0).round() as u8
    } else {
        0
    }
}

/// Renders ONLY the sparse reading text overlay for fullscreen `examine_main` (`SLUS_202.28`
/// `0x001d3a00`) onto a transparent `rasterizer` for GPU-composited presentation (`SH2-410`).
///
/// The opaque black backdrop, `p_letterm.tex` (or other examine still), `examine_rgb` dim
/// (`128 -> 69`), and `screen_fade_alpha` scrim are rendered directly on the GPU so 4K examine
/// dimming and fading require zero per-frame CPU resampling or full-buffer alpha blends.
/// In `FullscreenInspect` (`fontClear()`), leaves `rasterizer` untouched (transparent).
pub fn draw_fullscreen_examine_foreground(
    screen: &InventoryScreen,
    font: &AtlasFont,
    rasterizer: &mut TextRasterizer,
) {
    if !screen.is_open
        || !screen.is_fullscreen_examine()
        || screen.examine_phase != ExaminePhase::FullscreenReading
    {
        return;
    }
    let c = Ps2Canvas::from_viewport_with_mode(
        rasterizer.width,
        rasterizer.height,
        screen.ui_layout_mode,
    );
    draw_fullscreen_examine_text(screen, font, rasterizer, c);
}

fn draw_fullscreen_examine_text(
    screen: &InventoryScreen,
    font: &AtlasFont,
    rasterizer: &mut TextRasterizer,
    c: Ps2Canvas,
) {
    let w = rasterizer.width;
    let h = rasterizer.height;
    // `item_msg_e.mes` byte `0x2298`: `0xFFFA` (`\a` vertical center) + `0xFF01` (`fontSetColor(1)` ->
    // `FONT_COLOR_PALETTE_PS2[1] = [96, 96, 128]` in PS2 0..128 = `RGB(192, 192, 255)` in 8-bit).
    let body_px = ((30.0 * c.sy).round() as usize).max(14);
    let x_scale = c.sx / c.sy;
    let line_pitch = ((32.0 * c.sy).round() as usize).max(body_px + 2);
    let letter_color = Sh2TextColor::Custom {
        top: [192, 192, 255, 255],
        bottom: [192, 192, 255, 255],
    };

    if let Some(meta) = screen.selected_item_id().and_then(item_metadata) {
        let msgs = screen.localized_messages.as_deref();
        let fallback_text = meta.examine_text.unwrap_or_else(|| {
            localized_strings::item_description(msgs, meta.id, meta.description)
        });
        let active_page =
            localized_strings::item_examine_page(msgs, meta.id, screen.examine_page, fallback_text);
        let mut clean_lines: [Cow<'_, str>; 6] = std::array::from_fn(|_| Cow::Borrowed(""));
        let mut line_count = 0usize;
        for l in active_page.lines().take(6) {
            clean_lines[line_count] = if l.chars().any(char::is_control) {
                Cow::Owned(l.chars().filter(|&ch| !ch.is_control()).collect())
            } else {
                Cow::Borrowed(l)
            };
            line_count += 1;
        }
        if line_count > 0 {
            // `MesAlign::BlockCenter` (`\l`): compute max line width, left-align lines at `(w - max_w)/2`,
            // vertically centered (`\a` `0xFFFA`) directly over the dimmed examine image.
            let max_w = clean_lines[..line_count]
                .iter()
                .map(|l| font.text_width_aspect(l, body_px, x_scale))
                .max()
                .unwrap_or(0);
            let block_x = w.saturating_sub(max_w) / 2;
            let total_h = line_count * line_pitch;
            let block_y0 = h.saturating_sub(total_h) / 2;
            for (i, line) in clean_lines[..line_count].iter().enumerate() {
                font.draw_line_styled_aspect(
                    rasterizer,
                    line,
                    (block_x, block_y0 + i * line_pitch),
                    body_px,
                    x_scale,
                    letter_color,
                    true,
                );
            }
        }
    }
}

/// Renders the 2-phase fullscreen `examine_main` (`SLUS_202.28` `0x001d3a00`) screen on CPU
/// (used by standalone [`super::draw_inventory_screen`] and headless preview snapshots):
/// - Phase 0 (`FullscreenInspect`): full-height `PictureDraw` at `100%` brightness (`_examine_rgb = 0x80`),
///   zero text (`fontClear()`).
/// - Phase 1 (`FullscreenReading`): smoothly dims the image to `0x45 / 0x80` (`69/128`) and overlays the
///   active `\x0c` page centered directly over the image (`0xFFFA` `\a`) in `fontSetColor(1)`
///   (`item_msg_e.mes` byte `0x2298`: `0xFF01` -> `RGB(192, 192, 255)`), left-aligned block-centered.
pub(super) fn draw_examine_overlay(
    screen: &InventoryScreen,
    examine_tex_rgba: Option<(&[u8], usize, usize)>,
    font: &AtlasFont,
    rasterizer: &mut TextRasterizer,
    c: Ps2Canvas,
) {
    let w = rasterizer.width;
    let h = rasterizer.height;
    rasterizer.fill_rect(0, 0, w, h, [0, 0, 0, 255]);

    if let Some((rgba, tw, th)) = examine_tex_rgba {
        // Fullscreen `PictureDraw` (`otn_itemmain.c:1699, 1729`): keep `IsScaled == false`
        // examine still uncropped inside the centered 4:3 core canvas (`c.layout.rect()`).
        let (cx, cy, cw, ch) = c.layout.rect();
        let (dx_f, dy_f, dw_f, dh_f) =
            fullscreen_examine_backdrop_viewport((cx, cy, cw, ch), tw, th);
        let dx = dx_f.round().max(0.0) as usize;
        let dy = dy_f.round().max(0.0) as usize;
        let dst_w = dw_f.round().max(1.0) as usize;
        let dst_h = dh_f.round().max(1.0) as usize;
        rasterizer.blit_rgba_scaled(dx, dy, dst_w, dst_h, rgba, tw, th, 1.0);

        // Dim image smoothly from `0x80` (128) -> `0x45` (69) during Phase 1 (`otn_itemmain.c:1678-1699`)
        if screen.examine_phase == ExaminePhase::FullscreenReading {
            let brightness = fullscreen_examine_backdrop_srgb_brightness(screen);
            let dim_a = ((1.0 - brightness) * 255.0).round().clamp(0.0, 255.0) as u8;
            if dim_a > 0 {
                rasterizer.fill_rect(0, 0, w, h, [0, 0, 0, dim_a]);
            }
        }
    }

    if screen.examine_phase == ExaminePhase::FullscreenReading {
        draw_fullscreen_examine_text(screen, font, rasterizer, c);
    }

    // Apply `0.5` s fade-in / fade-out scrim (`item_examine_fade_out` `0x001db170` & `examine_main` `0x001d3a00:1704`)
    let fade_a = fullscreen_examine_fade_scrim_alpha(screen);
    if fade_a > 0 {
        rasterizer.fill_rect(0, 0, w, h, [0, 0, 0, fade_a]);
    }
}
