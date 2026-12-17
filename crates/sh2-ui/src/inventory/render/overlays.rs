use std::borrow::Cow;

use crate::atlas_font::{AtlasFont, Sh2TextColor};
use crate::font::TextRasterizer;
use crate::inventory::atlas::item_icon_rect;
use crate::inventory::widgets::{
    draw_sprite_bar, Ps2Canvas, SPRITE_BAR_WIDTH, SPRITE_BAR_X0, SPRITE_BOT_BAR_CY,
};
use crate::inventory::{
    localized_strings, CornerButton, ExaminePhase, InventoryFocus, InventoryPlayerSnapshot,
    InventoryScreen,
};
use sh2_core::item_metadata;

pub(super) fn draw_item_footer(
    screen: &InventoryScreen,
    font: &AtlasFont,
    rasterizer: &mut TextRasterizer,
    c: Ps2Canvas,
) {
    // `SLUS_202.28` `font_print` (`0x001d4c00`, `Item/otn_itemmain.c:1995-2020`) + `kage_font`
    // (`0x001d6ac0`, `Item/otn_itemmain.c:2507-2528`) & retail PC `sh2pc.exe` (`sh2pc_00470000.c:2272, 2280`):
    // - Both Item Name `(0x14 = 20, 0x145 = 325)` and Description `(0x2d = 45, 0x168 = 360)` are
    //   drawn inside `fontCrushOn()` (`0x001b9f60`), selecting `FontSize[1]` (`16x24` body inside
    //   `32 * 24 / 30 = 25.6`-virtual-px cell) and `RETAIL_FONT1_WIDTHS` (`0x002fbf58`).
    // - `kage_font` draws a subtle `(+2, +2)` virtual-px gray pass (`(128 >> 2) = 32` in 7-bit
    //   PS2 RGB -> `[64, 64, 64, 255]`) followed by the white foreground at `(0, 0)` with its
    //   normal `fontFlush` `(+1, +1)` black drop shadow (`shadow: true`), separating the crisp
    //   white glyphs cleanly from the subtle outer shadow.
    let small_px = ((25.6 * c.sy).round() as usize).max(11);
    let x_scale = c.sx / c.sy;
    let name_x = c.xi(20.0);
    let name_y = c.yi(309.0).saturating_sub((small_px * 3) / 4);
    let desc_x = c.xi(45.0);
    // `sh2pc.exe` `font_print` (`0x00472a20`, `sh2pc_00470000.c:2243`): `0x154 = 340`
    // (`340 - 16 = 324.0`, matching `0x145 = 325 -> 309.0` and `0x168 = 360 -> 344.0`).
    let map_msg_y = c.yi(324.0).saturating_sub((small_px * 3) / 4);
    let desc_y = c.yi(344.0).saturating_sub((small_px * 3) / 4);
    let line_step = ((26.0 * c.sy).round() as usize).max(small_px + 2);
    let kage_dx = (2.0 * c.sx).round().max(1.0) as usize;
    let kage_dy = (2.0 * c.sy).round().max(1.0) as usize;
    let kage_shadow = Sh2TextColor::Custom {
        top: [64, 64, 64, 255],
        bottom: [64, 64, 64, 255],
    };

    let msgs = screen.localized_messages.as_deref();
    // `sh2pc.exe` `font_print` (`0x00472a20`, `sh2pc_00470000.c:2237-2246`):
    // when focus is on the bottom nav bar (`Options` / `Memo` / `Map`), item name & description
    // are suppressed; if `DAT_009419f4 == 9` (`map_too_dark_message`), draw `common_msg[2]` at
    // `(0x2d = 45, 0x154 = 340)` in white `kage_font`.
    if let Some(map_msg) = screen
        .map_too_dark_message
        .as_deref()
        .filter(|_| screen.focus == InventoryFocus::Corner(CornerButton::Map))
    {
        let mut line_y = map_msg_y;
        for line in map_msg.lines().take(3) {
            font.draw_line_small_aspect(
                rasterizer,
                line,
                (desc_x + kage_dx, line_y + kage_dy),
                small_px,
                x_scale,
                kage_shadow,
                false,
            );
            font.draw_line_small_aspect(
                rasterizer,
                line,
                (desc_x, line_y),
                small_px,
                x_scale,
                Sh2TextColor::White,
                true,
            );
            line_y += line_step;
        }
    } else if matches!(screen.focus, InventoryFocus::Corner(_)) {
        // `SLUS_202.28` `font_print` (`0x001d4c00`, `otn_itemmain.c:2002-2010`) &
        // `sh2pc.exe` (`sh2pc_00470000.c:2237-2246`): hide item name & description on bottom bar.
    } else if let Some(sys_msg) = screen.active_system_message_text() {
        let mut line_y = desc_y;
        for line in sys_msg.lines().take(3) {
            font.draw_line_small_aspect(
                rasterizer,
                line,
                (desc_x + kage_dx, line_y + kage_dy),
                small_px,
                x_scale,
                kage_shadow,
                false,
            );
            font.draw_line_small_aspect(
                rasterizer,
                line,
                (desc_x, line_y),
                small_px,
                x_scale,
                Sh2TextColor::White,
                true,
            );
            line_y += line_step;
        }
    } else if let Some(ref toast) = screen.status_toast {
        // Render inventory status feedback (e.g. combine/ammo messages) in the same `fontCrushOn`
        // footer band (`0x2d = 45, 0x154 = 340`) as `map_too_dark_message` with uncapped `small_px`
        // scaling so it stays crisp at 4K and never collides with the bottom `Options` bar (`SH2-368`).
        let mut line_y = map_msg_y;
        for line in toast.lines().take(3) {
            font.draw_line_small_aspect(
                rasterizer,
                line,
                (desc_x + kage_dx, line_y + kage_dy),
                small_px,
                x_scale,
                kage_shadow,
                false,
            );
            font.draw_line_small_aspect(
                rasterizer,
                line,
                (desc_x, line_y),
                small_px,
                x_scale,
                Sh2TextColor::White,
                true,
            );
            line_y += line_step;
        }
    } else if let Some(meta) = screen.selected_item_id().and_then(item_metadata) {
        let loc_name = localized_strings::item_name(msgs, meta.id, meta.name);
        let loc_desc = localized_strings::item_description(msgs, meta.id, meta.description);
        font.draw_line_small_aspect(
            rasterizer,
            loc_name,
            (name_x + kage_dx, name_y + kage_dy),
            small_px,
            x_scale,
            kage_shadow,
            false,
        );
        font.draw_line_small_aspect(
            rasterizer,
            loc_name,
            (name_x, name_y),
            small_px,
            x_scale,
            Sh2TextColor::White,
            true,
        );
        let mut line_y = desc_y;
        for line in loc_desc.lines().take(3) {
            font.draw_line_small_aspect(
                rasterizer,
                line,
                (desc_x + kage_dx, line_y + kage_dy),
                small_px,
                x_scale,
                kage_shadow,
                false,
            );
            font.draw_line_small_aspect(
                rasterizer,
                line,
                (desc_x, line_y),
                small_px,
                x_scale,
                Sh2TextColor::White,
                true,
            );
            line_y += line_step;
        }
    }
}

pub(super) fn draw_bottom_nav_bar(
    screen: &InventoryScreen,
    snapshot: &InventoryPlayerSnapshot,
    font: &AtlasFont,
    rasterizer: &mut TextRasterizer,
    c: Ps2Canvas,
) {
    // Retail PC `sh2pc.exe` (`0x00472c20..0x00472c50`, `fontCrushOff()` -> `FontSize[0]` = `20x30`):
    // `Options | Memo | Map` centered over each `sprite` (`0x001d8890`) 6-layer cyan-blue bar (`cy = 413`).
    let font_px = ((30.0 * c.sy).round() as usize).max(14);
    let x_scale = c.sx / c.sy;
    let y_bar = c.yi(SPRITE_BOT_BAR_CY);
    let y_text = y_bar.saturating_sub(font_px / 2);

    for (col_idx, btn) in CornerButton::ALL.iter().copied().enumerate() {
        let is_selected = screen.focus == InventoryFocus::Corner(btn);
        let disabled = btn == CornerButton::Memo && !snapshot.has_any_memo;

        draw_sprite_bar(
            rasterizer,
            c,
            SPRITE_BAR_X0[col_idx],
            SPRITE_BOT_BAR_CY,
            is_selected,
            screen.tab_pulse,
        );
        let text_color = if disabled {
            Sh2TextColor::MutedFooter
        } else if is_selected {
            Sh2TextColor::GoldSelected
        } else {
            Sh2TextColor::White
        };
        let cx = c.xi(SPRITE_BAR_X0[col_idx] + SPRITE_BAR_WIDTH * 0.5);
        font.draw_line_centered_aspect(
            rasterizer,
            localized_strings::corner_button_label(screen.localized_messages.as_deref(), btn),
            (cx, y_text),
            font_px,
            x_scale,
            text_color,
            true,
        );
    }
}

/// Computes an aspect-preserving destination rect `(dx0, dy0, dx1, dy1)` inside the inline
/// Examine popup `(x0, y0, w, h)` for `itemmenu2.tex` atlas fallback sprites (`SH2-236`).
///
/// Uses [`Ps2Canvas::width_for_height`] so non-square atlas cells (e.g., Health Drink `59x128`,
/// `0.461:1`) keep their exact physical aspect ratio on 4:3 viewports instead of stretching across
/// the full `200x200` PS2-space popup (`~1.25:1` physical in `512x480` -> `4:3`).
pub(crate) fn compute_inline_examine_atlas_rect(
    x0: usize,
    y0: usize,
    w: usize,
    h: usize,
    sprite_aspect: f32,
    c: Ps2Canvas,
) -> (f32, f32, f32, f32) {
    let box_w = w.max(1) as f32;
    let box_h = h.max(1) as f32;
    let desired_w = c.width_for_height(box_h, sprite_aspect.max(1e-3));
    let (draw_w, draw_h) = if desired_w <= box_w {
        (desired_w, box_h)
    } else {
        let scale = box_w / desired_w;
        (box_w, (box_h * scale).max(1.0))
    };
    let dx0 = x0 as f32 + (box_w - draw_w) * 0.5;
    let dy0 = y0 as f32 + (box_h - draw_h) * 0.5;
    (dx0, dy0, dx0 + draw_w, dy0 + draw_h)
}

/// Renders the inline `200x200` framed Examine popup over the Inventory screen
/// (`sh2pc.exe` `FUN_0046af30` `case 0xc` & `case 0xd`, `SLUS_202.28` `examine2_main` `0x001d4040`).
///
/// Stretches dedicated `examine_tex_rgba` (`pic/item/x_*.tex`) directly to the animated 4-edge
/// quad `screen.examine_popup_rect` (`PictureDraw` `otn_itemmain.c:1826-1839`) so dismissing
/// (`case 0xd`) collapses vertically into the 4 px horizontal slit `(201, 172)..(311, 176)` like
/// a 3D vertical card flip. When falling back to `item_atlas_rgba` (`itemmenu2.tex`), preserves
/// the sprite cell's native aspect ratio inside the popup box (`SH2-236`).
pub(super) fn draw_inline_examine_popup(
    screen: &InventoryScreen,
    item_atlas_rgba: Option<(&[u8], usize, usize)>,
    examine_tex_rgba: Option<(&[u8], usize, usize)>,
    rasterizer: &mut TextRasterizer,
    c: Ps2Canvas,
) {
    let [rx0, ry0, rx1, ry1] = screen.examine_popup_rect;
    let x0 = c.xi(rx0);
    let y0 = c.yi(ry0);
    let x1 = c.xi(rx1);
    let y1 = c.yi(ry1);
    let w = x1.saturating_sub(x0).max(1);
    let h = y1.saturating_sub(y0).max(1);
    let border = (c.sy * 0.45).round().max(1.0) as usize;

    // Opaque black popup fill (`examine2_main` `0x001d4040`)
    rasterizer.fill_rect(x0, y0, w, h, [0, 0, 0, 255]);

    if let Some((rgba, tw, th)) = examine_tex_rgba {
        // `examine2_main` (`otn_itemmain.c:1826-1839`): `PictureDraw` stretches directly to the
        // animated quad `(x0, y0)..(x1, y1)`, producing the vertical flip-collapse in `case 0xd`.
        rasterizer.blit_rgba_scaled(x0, y0, w, h, rgba, tw, th, 1.0);
    } else if let (Some((atlas, aw, ah)), Some(rect)) = (
        item_atlas_rgba,
        screen.selected_item_id().and_then(item_icon_rect),
    ) {
        let (u0, v0, u1, v1) = rect.normalized_uv();
        let dst = compute_inline_examine_atlas_rect(x0, y0, w, h, rect.aspect(), c);
        rasterizer.blit_rgba_subrect_scaled(dst, (u0, v0, u1, v1), atlas, aw, ah, 1.0);
    }

    // `examine2_main` (`SLUS_202.28` `0x001d4040`, `otn_itemmain.c:1857-1970`, `lcolor = 45` at `0x003400c8`):
    // 4 outward-expanding + 4 inward-shrinking concentric 1 px feathered gray borders with
    // `v = 45 * (3 - i) + 0x1e` (`165, 120, 75, 30`) and GS alpha `0x20` (`64 / 255`).
    const LCOLOR: usize = 45;
    for i in 0..4usize {
        let v = (LCOLOR * (3 - i) + 0x1e).min(255) as u8;
        let col = [v, v, v, 64];
        let step_x = ((i as f32) * c.sx).round() as usize;
        let step_y = ((i as f32) * c.sy).round() as usize;
        // Outward layer (`-i` / `+i`)
        let ox = x0.saturating_sub(step_x);
        let oy = y0.saturating_sub(step_y);
        let ow = w.saturating_add(step_x * 2);
        let oh = h.saturating_add(step_y * 2);
        rasterizer.draw_rect_outline(ox, oy, ow, oh, border, col);
        // Inward layer (`+i` / `-i`)
        if w > step_x * 2 + 1 && h > step_y * 2 + 1 {
            let ix = x0 + step_x;
            let iy = y0 + step_y;
            let iw = w - step_x * 2;
            let ih = h - step_y * 2;
            rasterizer.draw_rect_outline(ix, iy, iw, ih, border, col);
        }
    }
}

/// Renders the 2-phase fullscreen `examine_main` (`SLUS_202.28` `0x001d3a00`) screen:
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
        // Fullscreen `PictureDraw` (`otn_itemmain.c:1699, 1729`): fill viewport height preserving aspect
        let aspect = tw as f32 / th.max(1) as f32;
        let mut dh = h as f32;
        let mut dw = c.width_for_height(dh, aspect);
        if dw > w as f32 {
            let scale = w as f32 / dw.max(1.0);
            dw *= scale;
            dh *= scale;
        }
        let dst_w = dw.round().max(1.0) as usize;
        let dst_h = dh.round().max(1.0) as usize;
        let dx = w.saturating_sub(dst_w) / 2;
        let dy = h.saturating_sub(dst_h) / 2;
        rasterizer.blit_rgba_scaled(dx, dy, dst_w, dst_h, rgba, tw, th, 1.0);

        // Dim image smoothly from `0x80` (128) -> `0x45` (69) during Phase 1 (`otn_itemmain.c:1678-1699`)
        if screen.examine_phase == ExaminePhase::FullscreenReading {
            let brightness = (screen.examine_rgb / 128.0).clamp(0.0, 1.0);
            let dim_a = ((1.0 - brightness) * 255.0).round().clamp(0.0, 255.0) as u8;
            if dim_a > 0 {
                rasterizer.fill_rect(0, 0, w, h, [0, 0, 0, dim_a]);
            }
        }
    }

    if screen.examine_phase == ExaminePhase::FullscreenReading {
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
            let active_page = localized_strings::item_examine_page(
                msgs,
                meta.id,
                screen.examine_page,
                fallback_text,
            );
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

    // Apply `0.5` s fade-in / fade-out scrim (`item_examine_fade_out` `0x001db170` & `examine_main` `0x001d3a00:1704`)
    if screen.screen_fade_alpha > 0.001 {
        let a = (screen.screen_fade_alpha.clamp(0.0, 1.0) * 255.0).round() as u8;
        rasterizer.fill_rect(0, 0, w, h, [0, 0, 0, a]);
    }
}
