use super::*;
use crate::font::TextRasterizer;
use crate::inventory::atlas::item_icon_rect;

/// Renders the `SLUS_202.28` `item_allay` (`0x001d7640`) pulsing double-chevron L/R arrows
/// flanking the center carousel reticle.
///
/// Geometry in centered `512x448` PS2 space:
/// - Right pair: `(78, ±11)-(95, 0)` and `(95, ±11)-(112, 0)` (`0x4e, 0x5f, 0x70`, `±0xb`).
/// - Left pair: `(-78, ±11)-(-95, 0)` and `(-95, ±11)-(-112, 0)` (`-0x4e, -0x5f, -0x70`, `±0xb`).
/// - Fill: grayscale triangle-wave `50..199` at `180/s`, GS alpha `fade` (`0..32` -> `0..64` in 8-bit).
/// - Outline: `0x808080` (`RGB(128, 128, 128)`), GS alpha `fade * 5` (`0..160` -> `0..255` in 8-bit).
pub fn draw_item_allay(rasterizer: &mut TextRasterizer, c: Ps2Canvas, pulse_phase: f32, fade: f32) {
    if (fade as i32) <= 0 {
        return;
    }
    let lum = item_allay_brightness(pulse_phase);
    // PS2 GS alpha `0..0x80` maps linearly to 8-bit `0..255` (`* 2`).
    let fill_a = (fade * 2.0).round().clamp(0.0, 255.0) as u8;
    let outline_a = (fade * 5.0 * 2.0).round().clamp(0.0, 255.0) as u8;
    let fill_rgba = [lum, lum, lum, fill_a];
    let outline_rgba = [
        ITEM_ALLAY_OUTLINE_RGB[0],
        ITEM_ALLAY_OUTLINE_RGB[1],
        ITEM_ALLAY_OUTLINE_RGB[2],
        outline_a,
    ];

    let chevrons: [[(f32, f32); 3]; 4] = [
        // Right inner & outer (`0x001d7720..0x001d7850`)
        [(78.0, -11.0), (78.0, 11.0), (95.0, 0.0)],
        [(95.0, -11.0), (95.0, 11.0), (112.0, 0.0)],
        // Left inner & outer (`0x001d7900..0x001d7a10`)
        [(-78.0, -11.0), (-78.0, 11.0), (-95.0, 0.0)],
        [(-95.0, -11.0), (-95.0, 11.0), (-112.0, 0.0)],
    ];

    let thickness = (c.sy * 0.75).round().max(1.0) as usize;
    for tri in chevrons {
        let p0 = c.centered(tri[0].0, tri[0].1);
        let p1 = c.centered(tri[1].0, tri[1].1);
        let p2 = c.centered(tri[2].0, tri[2].1);
        rasterizer.fill_triangle([p0, p1, p2], fill_rgba);
        draw_segment(rasterizer, p0, p1, thickness, outline_rgba);
        draw_segment(rasterizer, p1, p2, thickness, outline_rgba);
        draw_segment(rasterizer, p2, p0, thickness, outline_rgba);
    }
}

/// Renders the `SLUS_202.28` `lookline` (`0x001d6c30`) electric-blue selection reticle:
/// - **One** closed 4-vertex rectangle in `0x00f06030` (`RGB(48, 96, 240)`).
/// - When `show_corner_brackets` is true (active `Carousel`, `alpha == 0xff`, not mid-transition /
///   combine / examine), adds **two outer L-bracket corner accents** at `(-6, -6)` (TL) and
///   `(+6, +5)` (BR) spanning half-width and half-height (`0x001d6fb0..0x001d7630`).
#[allow(clippy::too_many_arguments)]
pub fn draw_lookline(
    rasterizer: &mut TextRasterizer,
    c: Ps2Canvas,
    rx: usize,
    ry: usize,
    ret_w: usize,
    ret_h: usize,
    alpha: u8,
    show_corner_brackets: bool,
) {
    let [r, g, b] = SH2_BLUE_LINE_RGB;
    // Retail PC `sh2pc.exe` `FUN_004707b0` (`0x004707b0:508`): `iVar7 << 0x18 | 0x3060f0` passes
    // PS2's `0..0x80` alpha unshifted into D3D8 `0..0xFF` (`0x80` = 50% opacity) as a crisp 1 px hairline.
    let d3d_alpha = (alpha as u16 / 2) as u8;
    let color = [r, g, b, d3d_alpha];
    let border = (c.sy * 0.45).round().max(1.0) as usize;

    // 1. Single closed rectangle (`lookline` `0x001d6d2c..0x001d6f8c`)
    rasterizer.draw_rect_outline(rx, ry, ret_w, ret_h, border, color);

    // 2. Outer L-bracket corner accents when active (`lookline` `0x001d6fb0..0x001d7630`)
    if !show_corner_brackets || alpha != 0xff {
        return;
    }

    let x0 = rx as f32;
    let y0 = ry as f32;
    let x1 = (rx + ret_w) as f32;
    let y1 = (ry + ret_h) as f32;
    let half_w = ret_w as f32 * 0.5;
    let half_h = ret_h as f32 * 0.5;
    let ox6 = 6.0 * c.sx;
    let oy6 = 6.0 * c.sy;
    let oy5 = 5.0 * c.sy;

    // Top-left L-bracket: `(x0 - 6, y0 + h/2) -> (x0 - 6, y0 - 6) -> (x0 + w/2, y0 - 6)`
    let tl_mid_y = (x0 - ox6, y0 + half_h);
    let tl_corner = (x0 - ox6, y0 - oy6);
    let tl_mid_x = (x0 + half_w, y0 - oy6);
    draw_segment(rasterizer, tl_mid_y, tl_corner, border, color);
    draw_segment(rasterizer, tl_corner, tl_mid_x, border, color);

    // Bottom-right L-bracket: `(x0 + w/2, y1 + 5) -> (x1 + 6, y1 + 5) -> (x1 + 6, y0 + h/2)`
    let br_mid_x = (x0 + half_w, y1 + oy5);
    let br_corner = (x1 + ox6, y1 + oy5);
    let br_mid_y = (x1 + ox6, y0 + half_h);
    draw_segment(rasterizer, br_mid_x, br_corner, border, color);
    draw_segment(rasterizer, br_corner, br_mid_y, border, color);
}

/// Renders the `SLUS_202.28` `look_zanzo` (`0x001daab0`, `Item/otn_itemmain.c:3588-3659`,
/// `sh2pc.exe` `FUN_004707b0`) 4-edge filled `TRISTRIP` motion-trail quads connecting
/// `prev_rect_512` to `cur_rect_512` with exact PS2 ABGR `0xf06030` (`RGB(0x30, 0x60, 0xf0)`).
pub fn draw_look_zanzo(
    rasterizer: &mut TextRasterizer,
    c: Ps2Canvas,
    prev_rect_512: [f32; 4],
    cur_rect_512: [f32; 4],
) {
    draw_look_zanzo_anchored(rasterizer, c, UiAnchor::Center, prev_rect_512, cur_rect_512);
}

/// Anchored variant of [`draw_look_zanzo`] (`SH2-512`).
pub fn draw_look_zanzo_anchored(
    rasterizer: &mut TextRasterizer,
    c: Ps2Canvas,
    anchor: UiAnchor,
    prev_rect_512: [f32; 4],
    cur_rect_512: [f32; 4],
) {
    let f = anchor.horiz_factor();
    draw_look_zanzo_transition(rasterizer, c, f, prev_rect_512, f, cur_rect_512);
}

/// Cross-anchor variant of [`draw_look_zanzo`] projecting `prev_rect_512` at `prev_anchor_t` and
/// `cur_rect_512` at `cur_anchor_t` (`-1.0` = `Left`, `0.0` = `Center`, `+1.0` = `Right`) so motion
/// trails remain attached to the origin widget during `ResponsiveWidescreen` focus transitions
/// (`SH2-512`). Collapses identically to `4:3` in `Authentic4x3Pillarbox`.
pub fn draw_look_zanzo_transition(
    rasterizer: &mut TextRasterizer,
    c: Ps2Canvas,
    prev_anchor_t: f32,
    prev_rect_512: [f32; 4],
    cur_anchor_t: f32,
    cur_rect_512: [f32; 4],
) {
    let p_corners = [
        (
            c.layout.anchor_x_factor(prev_anchor_t, prev_rect_512[0]),
            c.y(prev_rect_512[1]),
        ),
        (
            c.layout.anchor_x_factor(prev_anchor_t, prev_rect_512[2]),
            c.y(prev_rect_512[1]),
        ),
        (
            c.layout.anchor_x_factor(prev_anchor_t, prev_rect_512[2]),
            c.y(prev_rect_512[3]),
        ),
        (
            c.layout.anchor_x_factor(prev_anchor_t, prev_rect_512[0]),
            c.y(prev_rect_512[3]),
        ),
    ];
    let c_corners = [
        (
            c.layout.anchor_x_factor(cur_anchor_t, cur_rect_512[0]),
            c.y(cur_rect_512[1]),
        ),
        (
            c.layout.anchor_x_factor(cur_anchor_t, cur_rect_512[2]),
            c.y(cur_rect_512[1]),
        ),
        (
            c.layout.anchor_x_factor(cur_anchor_t, cur_rect_512[2]),
            c.y(cur_rect_512[3]),
        ),
        (
            c.layout.anchor_x_factor(cur_anchor_t, cur_rect_512[0]),
            c.y(cur_rect_512[3]),
        ),
    ];
    let moved = p_corners
        .iter()
        .zip(c_corners.iter())
        .any(|(a, b)| (a.0 - b.0).abs() > 0.5 || (a.1 - b.1).abs() > 0.5);
    if !moved {
        return;
    }
    // Exact `look_zanzo` (`0x001daab0:3622`): `0xf06030` (ABGR) -> `RGB(0x30, 0x60, 0xf0)`, translucent alpha.
    let trail_color = [0x30, 0x60, 0xf0, 48];
    // 4 `look_zanzo` calls (`otn_itemmain.c:381-384`), each emitting a 4-vertex `TRISTRIP`
    // `(p[e], p[(e+1)%4], c[e], c[(e+1)%4])` = 2 filled triangles per edge.
    for edge in 0..4 {
        let next = (edge + 1) % 4;
        let v0 = p_corners[edge];
        let v1 = p_corners[next];
        let v2 = c_corners[edge];
        let v3 = c_corners[next];
        rasterizer.fill_triangle([v0, v1, v2], trail_color);
        rasterizer.fill_triangle([v1, v3, v2], trail_color);
    }
}

/// Computes the exact `SLUS_202.28` `sprite` (`0x001d8890`) RGB color for layer `layer` (`0..6`).
///
/// - `c = scolor - layer * (scolor / 6)` with `scolor = 60` (`0x003400d0`).
/// - Inactive: `R = 0, G = c, B = 3 * c`.
/// - Active: pulses via triangle wave `p = if tab_pulse < 1.0 { tab_pulse } else { 2.0 - tab_pulse }`:
///   `R = 4 * c * p`, `G = c + 3 * c * p`, `B = 3 * c + c * p` (white-cyan at `p = 1.0`).
pub fn sprite_layer_rgb(layer: usize, active: bool, tab_pulse: f32) -> [u8; 3] {
    let c = (SPRITE_SCOLOR as f32 - layer as f32 * (SPRITE_SCOLOR as f32 / 6.0)) as i32;
    let c = c.max(0);
    if !active {
        return [0, c.clamp(0, 255) as u8, (c * 3).clamp(0, 255) as u8];
    }
    let p = if tab_pulse < 1.0 {
        tab_pulse.clamp(0.0, 1.0)
    } else {
        (2.0 - tab_pulse).clamp(0.0, 1.0)
    };
    let r = (p * (c * 4) as f32).clamp(0.0, 255.0) as u8;
    let g = (c as f32 + p * (c * 3) as f32).clamp(0.0, 255.0) as u8;
    let b = ((c * 3) as f32 + p * c as f32).clamp(0.0, 255.0) as u8;
    [r, g, b]
}

/// Renders one 6-layer tapering cyan-blue header/footer bar (`SLUS_202.28` `sprite` `0x001d8890`).
///
/// Each layer `i = 0..6` tapers X inward by `(i * i) / 10` px and draws two 1px horizontal strips
/// at `cy_448 + i` and `cy_448 - i - 1` (non-overlapping opaque `PRIM = 6` sprites on PS2).
pub fn draw_sprite_bar(
    rasterizer: &mut TextRasterizer,
    c: Ps2Canvas,
    x0_512: f32,
    cy_448: f32,
    active: bool,
    tab_pulse: f32,
) {
    draw_sprite_bar_anchored(
        rasterizer,
        c,
        UiAnchor::Center,
        x0_512,
        cy_448,
        active,
        tab_pulse,
    );
}

/// Anchored variant of [`draw_sprite_bar`] (`SH2-512`).
pub fn draw_sprite_bar_anchored(
    rasterizer: &mut TextRasterizer,
    c: Ps2Canvas,
    anchor: UiAnchor,
    x0_512: f32,
    cy_448: f32,
    active: bool,
    tab_pulse: f32,
) {
    let strip_h = c.sy.ceil().max(1.0) as usize;
    for i in 0..GLOW_BAR_LAYERS {
        let [r, g, b] = sprite_layer_rgb(i, active, tab_pulse);
        let taper = ((i * i) / 10) as f32;
        let lx0 = c.anchor_xi(anchor, x0_512 + taper);
        let lx1 = c.anchor_xi(anchor, x0_512 + SPRITE_BAR_WIDTH - taper);
        let w = lx1.saturating_sub(lx0);
        if w == 0 {
            continue;
        }
        let rgba = [r, g, b, 255];
        let y_pos = c.yi(cy_448 + i as f32);
        let y_neg = c.yi(cy_448 - i as f32 - 1.0);
        rasterizer.fill_rect(lx0, y_pos, w, strip_h, rgba);
        rasterizer.fill_rect(lx0, y_neg, w, strip_h, rgba);
    }
}

/// Computes the exact `SLUS_202.28` `look_command` (`0x001d8f50`) green-teal RGB for layer `layer` (`0..6`).
///
/// `R = 0, G = (v / 2) * (6 - layer), B = (v / 4) * (6 - layer)` where `v` is `_DAT_0116e3d8` (`0..=40`).
pub fn look_command_layer_rgb(layer: usize, glow: f32) -> [u8; 3] {
    let v = (glow.round() as i32).clamp(0, LOOK_COMMAND_MAX_GLOW as i32);
    let weight = (GLOW_BAR_LAYERS as i32 - layer as i32).max(0);
    let g = ((v / 2) * weight).clamp(0, 255) as u8;
    let b = ((v / 4) * weight).clamp(0, 255) as u8;
    [0, g, b]
}

/// Renders the `SLUS_202.28` `look_command` (`0x001d8f50`) 6-layer green-teal command highlight bar
/// spanning the full 140px Command column (`x = 90..230` centered = `346..486` in `512x448`).
pub fn draw_look_command(
    rasterizer: &mut TextRasterizer,
    c: Ps2Canvas,
    center_y_448: f32,
    glow: f32,
) {
    if (glow.round() as i32) <= 0 {
        return;
    }
    let strip_h = c.sy.ceil().max(1.0) as usize;
    for i in 0..GLOW_BAR_LAYERS {
        let [r, g, b] = look_command_layer_rgb(i, glow);
        if g == 0 && b == 0 {
            continue;
        }
        let taper = ((i * i) / 10) as f32;
        let lx0 = c.anchor_xi(UiAnchor::Right, LOOK_COMMAND_X0 + taper);
        let lx1 = c.anchor_xi(UiAnchor::Right, LOOK_COMMAND_X1 - taper);
        let w = lx1.saturating_sub(lx0);
        if w == 0 {
            continue;
        }
        let rgba = [r, g, b, 255];
        let y_pos = c.yi(center_y_448 + i as f32);
        let y_neg = c.yi(center_y_448 - i as f32 - 1.0);
        rasterizer.fill_rect(lx0, y_pos, w, strip_h, rgba);
        rasterizer.fill_rect(lx0, y_neg, w, strip_h, rgba);
    }
}

/// Returns the `SLUS_202.28` `font_print` (`0x001d4c00` lines 2449–2460) `stock_line` width
/// parameter (`0x1f` / `0x2d` / `0x3b`) for a 1-, 2-, or 3+-digit count.
pub const fn stock_line_width_for_count(count: u32) -> f32 {
    if count < 10 {
        STOCK_LINE_WIDTH_1DIGIT
    } else if count < 100 {
        STOCK_LINE_WIDTH_2DIGIT
    } else {
        STOCK_LINE_WIDTH_3DIGIT
    }
}

/// Renders the `SLUS_202.28` `stock_line` (`0x001da170`) pair of 2px-tall `0xffa0a0a0` horizontal
/// flanking bars and returns the centered `(mid_x_512, mid_y_448)` text anchor between them.
///
/// - `equipment_mode == false` (`param_2 == 0`, carousel item count or Flashlight/Radio ON/OFF):
///   right bar `[294..306]`, left bar `[294 - width .. 306 - width]`, `y = [274..276]` (`0x32..0x34` centered).
/// - `equipment_mode == true` (`param_2 == 1`, equipped firearm magazine count):
///   right bar `[320..332]`, left bar `[320 - width .. 332 - width]`, `y = [144..146]` (`-0x50..-0x4e` centered).
pub fn draw_stock_line(
    rasterizer: &mut TextRasterizer,
    c: Ps2Canvas,
    width_512: f32,
    equipment_mode: bool,
) -> (f32, f32) {
    let (base_left, base_right, y_top, y_bot) = if equipment_mode {
        // `0x40..0x4c` (+256 = 320..332), `-0x50..-0x4e` (+224 = 144..146)
        (320.0, 332.0, 144.0, 146.0)
    } else {
        // `0x26..0x32` (+256 = 294..306), `0x32..0x34` (+224 = 274..276)
        (294.0, 306.0, 274.0, 276.0)
    };
    let bar_h = ((y_bot - y_top) * c.sy).round().max(1.0) as usize;
    let py = c.yi(y_top);
    for i in 0..2 {
        let shift = (i as f32) * width_512;
        let x0 = c.xi(base_left - shift);
        let x1 = c.xi(base_right - shift);
        let w = x1.saturating_sub(x0).max(1);
        rasterizer.fill_rect(x0, py, w, bar_h, STOCK_LINE_RGBA);
    }
    // Midpoint of the inner gap `[base_right - width_512 .. base_left]`
    let gap_mid_x = ((base_right - width_512) + base_left) * 0.5;
    let gap_mid_y = (y_top + y_bot) * 0.5;
    (gap_mid_x, gap_mid_y)
}

/// Renders the `SLUS_202.28` `look_combine` (`0x001da490` / `sh2pc 0x004700c0`) 3 green-tinted
/// combine preview slots at bottom-right (`x = [100 + i*50 .. 140 + i*50]`, `y = [45..95]` centered)
/// with `0.4`-scale item icons.
pub fn draw_look_combine(
    rasterizer: &mut TextRasterizer,
    c: Ps2Canvas,
    slots: [Option<u8>; 3],
    fade: f32,
    item_atlas_rgba: Option<(&[u8], usize, usize)>,
) {
    if fade <= 0.001 {
        return;
    }
    // PS2 GS alpha `(fade * 80.0)` in `0..128` -> `(fade * 160.0)` in `0..255`.
    let alpha = (fade * 160.0).round().clamp(0.0, 255.0) as u8;
    let fill_rgba = [
        LOOK_COMBINE_FILL_RGB_PS2[0],
        LOOK_COMBINE_FILL_RGB_PS2[1],
        LOOK_COMBINE_FILL_RGB_PS2[2],
        alpha,
    ];
    let border_rgba = [
        LOOK_COMBINE_BORDER_RGB[0],
        LOOK_COMBINE_BORDER_RGB[1],
        LOOK_COMBINE_BORDER_RGB[2],
        alpha,
    ];
    let border = (c.sy * 0.85).round().max(1.0) as usize;

    for (i, slot_item) in slots.iter().copied().enumerate() {
        let sx0 = 100.0 + (i as f32) * 50.0 + PS2_CENTER_X;
        let sx1 = 140.0 + (i as f32) * 50.0 + PS2_CENTER_X;
        let sy0 = 45.0 + PS2_CENTER_Y;
        let sy1 = 95.0 + PS2_CENTER_Y;

        let x0 = c.anchor_xi(UiAnchor::Right, sx0);
        let y0 = c.yi(sy0);
        let w = c.anchor_xi(UiAnchor::Right, sx1).saturating_sub(x0).max(1);
        let h = c.yi(sy1).saturating_sub(y0).max(1);
        rasterizer.fill_rect(x0, y0, w, h, fill_rgba);
        rasterizer.draw_rect_outline(x0, y0, w, h, border, border_rgba);

        if let (Some(item_id), Some((atlas, aw, ah))) = (slot_item, item_atlas_rgba) {
            if let Some(rect) = item_icon_rect(item_id) {
                let cx = c.anchor_x(UiAnchor::Right, (sx0 + sx1) * 0.5);
                let cy = c.y((sy0 + sy1) * 0.5);
                let icon_h = (105.0 * LOOK_COMBINE_ICON_SCALE) * c.sy;
                let icon_w = c.width_for_height(icon_h, rect.aspect());
                let (u0, v0, u1, v1) = rect.normalized_uv();
                let ix0 = cx - icon_w * 0.5;
                let iy0 = cy - icon_h * 0.5;
                let ix1 = cx + icon_w * 0.5;
                let iy1 = cy + icon_h * 0.5;
                rasterizer.blit_rgba_subrect_scaled(
                    (ix0, iy0, ix1, iy1),
                    (u0, v0, u1, v1),
                    atlas,
                    aw,
                    ah,
                    fade,
                );
            }
        }
    }
}

/// Renders the `SLUS_202.28` `look_volume` (`0x001d9480` / `sh2pc 0x0046e9e0`) 16-bar green Radio
/// volume meter inside the Command column:
/// - `i = 0..16`, `x = [105 + i*7 .. 109 + i*7]` centered (`361 + i*7 .. 365 + i*7` in `512x448`),
/// - `y = [-120 .. -100]` centered (`104..124` in `512x448`),
/// - Active (`i <= radio_volume`): `RGB(0, 176, 0)` (`0x2000b000`); inactive: `RGB(0, 48, 0)` (`0x20003000`).
pub fn draw_look_volume(rasterizer: &mut TextRasterizer, c: Ps2Canvas, radio_volume: u8) {
    let vol = radio_volume.min((RADIO_VOLUME_BARS - 1) as u8) as usize;
    let y0 = c.yi(-120.0 + PS2_CENTER_Y);
    let y1 = c.yi(-100.0 + PS2_CENTER_Y);
    let h = y1.saturating_sub(y0).max(1);

    for i in 0..RADIO_VOLUME_BARS {
        let cx0 = 105.0 + (i as f32) * 7.0 + PS2_CENTER_X;
        let cx1 = 109.0 + (i as f32) * 7.0 + PS2_CENTER_X;
        let x0 = c.anchor_xi(UiAnchor::Right, cx0);
        let w = c.anchor_xi(UiAnchor::Right, cx1).saturating_sub(x0).max(1);
        let rgb = if i <= vol {
            RADIO_VOLUME_ACTIVE_RGB
        } else {
            RADIO_VOLUME_INACTIVE_RGB
        };
        rasterizer.fill_rect(x0, y0, w, h, [rgb[0], rgb[1], rgb[2], 255]);
    }
}
