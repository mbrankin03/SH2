//! 1:1 PS2 / SH2:EE Memo List & Display renderer (`Event/memo.c`).
//!
//! # Ground Truth Citations (`SLUS_202.28` & `sh2pc.exe`)
//! - `MemoSelect` (`0x00230810` / `0x0049a0c0`):
//!   - `MemoPictureBaseDraw(0x60)` (`0x60 / 0x80 = 0.75` brightness)
//!   - `< 12` memos: centered vertically at `y = 256 - count * 16 + i * 32` (`512x512` space), alpha `0x80`
//!   - `>= 12` memos: 13 circular rows at `y = 48 + row * 32`, edge alpha fade `0x10 / 0x20 / 0x40 / 0x80`
//! - `MemoSelectBarDraw` (`0x002315c0` / `0x00499180`):
//!   - Green highlight bar `RGBA(0x20, 0x60, 0x20, 0x40)` (`0x40 / 0x80 = 50%` alpha = `128/255`),
//!     half-width `text_width / 2 + 4`, height `32` in `512x512` virtual space.
//! - `MemoDisplay` (`0x00230c70` / `0x0049a750`) & `MemoFix.cpp` (`0x0049914d`):
//!   - Synchronized brightness `(dim_alpha * 64.0) as u8 + 0x40` (`0x80 -> 0x40`) across both
//!     `MemoPictureBaseDraw` and `MemoPictureLayerDraw`.

use std::borrow::Cow;

use crate::atlas_font::{AtlasFont, Sh2TextColor};
use crate::fingerprint::UiFingerprintHasher;
use crate::font::TextRasterizer;
use crate::map::MapCanvasClipper;
use crate::memo::overlays::{apply_memo_dynamic_codes, build_memo_layer_quads, MemoLayerQuad};
use crate::memo::{MemoPhase, MemoReader};
use sh2_assets::formats::mes::MessageTable;
use sh2_core::config::RiddleDifficulty;
use sh2_core::events::{EventFlags, PuzzleState};
use sh2_core::{CutawayAspectMode, FullscreenImageLayout};

/// PS2 Normal font (`20x30`) glyph height in virtual pixels (`Font/font.c` `0x001b3730`, `0x1e`).
const PS2_FONT_GLYPH_HEIGHT: f32 = 30.0;
/// PS2 font line stride in virtual pixels (`Font/font.c` `0x001b3730` `_DAT_011591bc = 0x20`,
/// `Event/memo.c` `MemoSelect` `0x00230810` row stride `0x20` and `MemoSelectBarDraw` `0x002315c0`).
const PS2_FONT_LINE_STEP: f32 = 32.0;
/// PS2 NTSC virtual framebuffer height (`512x448`) used for `fontMessageNum` text rendering.
const PS2_VIRTUAL_HEIGHT: f32 = 448.0;
/// `MemoSelect` / `MemoSelectBarDraw` virtual coordinate grid extent (`512x512`).
const PS2_MEMO_GRID_SIZE: f32 = 512.0;

/// Optional decoded retail RGBA textures for the active memo view.
#[derive(Debug, Clone, Copy, Default)]
pub struct MemoRenderTextures<'a> {
    /// Decoded backdrop `.tex` (`pic/etc/p_memo.tex` or entry-specific inspection still).
    pub backdrop_rgba: Option<(&'a [u8], usize, usize)>,
    /// Decoded puzzle overlay layer `.tex` (e.g. `p_safe_close2.tex`, `p_boxnumber_2.tex`, etc.).
    pub layer_rgba: Option<(&'a [u8], usize, usize)>,
}

/// Optional puzzle/flag context for `MemoPictureLayerDraw*` overlays and wallet/keypad substitution.
#[derive(Debug, Clone, Copy)]
pub struct MemoRenderContext<'a> {
    /// Active `EventFlags` (used for SafeLock, Hair, AngelRing, Tablet overlays).
    pub flags: &'a EventFlags,
    /// Active `PuzzleState` (used for Guruguru overlay, Wallet safe code, Keypad code).
    pub puzzle: &'a PuzzleState,
    /// Active riddle difficulty (used for `MemoMessageWallet`).
    pub riddle: RiddleDifficulty,
}

/// Computes a deterministic 64-bit state fingerprint for [`draw_memo_reader`] (`SH2-177`).
#[must_use]
pub fn memo_render_fingerprint(
    reader: &MemoReader,
    has_mes_table: bool,
    textures: MemoRenderTextures<'_>,
    ctx: Option<MemoRenderContext<'_>>,
    viewport: (usize, usize),
) -> u64 {
    let mut h = UiFingerprintHasher::with_tag(0x4D45_4D4F_5244_5231);
    h.write_usize(viewport.0);
    h.write_usize(viewport.1);
    h.write_bool(reader.is_open);
    h.write_u8(reader.phase as u8);
    h.write_usize(reader.selected_index);
    h.write_i32(reader.disp_point);
    h.write_usize(reader.current_page);
    h.write_f32(reader.dim_alpha);
    h.write_f32(reader.screen_fade_alpha);
    h.write_usize(reader.entries.len());
    for entry in &reader.entries {
        h.write_usize(entry.index);
    }
    h.write_bool(has_mes_table);
    h.write_opt_texture(textures.backdrop_rgba);
    h.write_opt_texture(textures.layer_rgba);
    match ctx {
        Some(c) => {
            h.write_u8(1);
            h.write_bytes(c.flags.as_bytes());
            h.write_bytes(c.puzzle.raw());
            h.write_u8(c.riddle as u8);
        }
        None => h.write_u8(0),
    }
    h.finish()
}

/// Computes a deterministic 64-bit fingerprint for the GPU-composited Memo Reader foreground pass
/// ([`draw_memo_reader_foreground`], `SH2-308`).
///
/// Unlike [`memo_render_fingerprint`], excludes `screen_fade_alpha` (handled on GPU via
/// `draw_fullscreen_dim_scrim`) and omits `dim_alpha` whenever `layer_rgba` is `None` (the 4K
/// backdrop brightness is modulated on GPU via `SurfaceBlitter` uniform tint, so `MemoDisplay`
/// dimming `0x80 -> 0x40` triggers zero CPU re-rasterization or texture uploads).
#[must_use]
pub fn memo_foreground_render_fingerprint(
    reader: &MemoReader,
    has_mes_table: bool,
    layer_rgba: Option<(&[u8], usize, usize)>,
    ctx: Option<MemoRenderContext<'_>>,
    viewport: (usize, usize),
) -> u64 {
    let mut h = UiFingerprintHasher::with_tag(0x4D45_4D4F_4647_3330);
    h.write_usize(viewport.0);
    h.write_usize(viewport.1);
    h.write_bool(reader.is_open);
    h.write_u8(reader.phase as u8);
    h.write_usize(reader.selected_index);
    h.write_i32(reader.disp_point);
    h.write_usize(reader.current_page);
    if layer_rgba.is_some() {
        h.write_u8(reader.backdrop_brightness_ps2());
    }
    h.write_usize(reader.entries.len());
    for entry in &reader.entries {
        h.write_usize(entry.index);
    }
    h.write_bool(has_mes_table);
    h.write_opt_texture(layer_rgba);
    match ctx {
        Some(c) => {
            h.write_u8(1);
            h.write_bytes(c.flags.as_bytes());
            h.write_bytes(c.puzzle.raw());
            h.write_u8(c.riddle as u8);
        }
        None => h.write_u8(0),
    }
    h.finish()
}

/// Renders ONLY the Memo Reader foreground (list rows + selection bar, or puzzle overlay layer
/// quads + `.mes` text page) onto a transparent 4:3 `rasterizer` for GPU-composited presentation
/// (`SH2-308`), avoiding per-frame CPU resampling of the 4K backdrop texture.
pub fn draw_memo_reader_foreground(
    reader: &MemoReader,
    mes_table: Option<&MessageTable>,
    layer_rgba: Option<(&[u8], usize, usize)>,
    ctx: Option<MemoRenderContext<'_>>,
    font: &AtlasFont,
    rasterizer: &mut TextRasterizer,
) {
    if !reader.is_open {
        return;
    }
    let cw = rasterizer.width as f32;
    let ch = rasterizer.height as f32;
    let brightness_mul = (reader.backdrop_brightness_ps2() as f32) / 128.0;
    draw_memo_foreground_in_rect(
        reader,
        mes_table,
        layer_rgba,
        ctx,
        (0.0, 0.0, cw, ch),
        (0.0, 0.0, cw, ch),
        brightness_mul,
        font,
        rasterizer,
    );
}

/// Renders ONLY the Memo Reader foreground onto a full-viewport `rasterizer` using explicit
/// `FullscreenImageLayout` coordinates for puzzle overlay layer quads (`layer_rect`) while
/// keeping text pages and list rows inside the 4:3 safe canvas (`text_canvas`) (`SH2-372`).
#[allow(clippy::too_many_arguments)]
pub fn draw_memo_reader_foreground_with_layout(
    reader: &MemoReader,
    mes_table: Option<&MessageTable>,
    layer_rgba: Option<(&[u8], usize, usize)>,
    ctx: Option<MemoRenderContext<'_>>,
    text_canvas: (f32, f32, f32, f32),
    layer_rect: (f32, f32, f32, f32),
    font: &AtlasFont,
    rasterizer: &mut TextRasterizer,
) {
    if !reader.is_open {
        return;
    }
    let brightness_mul = (reader.backdrop_brightness_ps2() as f32) / 128.0;
    draw_memo_foreground_in_rect(
        reader,
        mes_table,
        layer_rgba,
        ctx,
        text_canvas,
        layer_rect,
        brightness_mul,
        font,
        rasterizer,
    );
}

/// Renders the 1:1 PS2 / SH2:EE Memo List or Multi-Page Memo Reader onto `rasterizer` using
/// authentic 4:3 pillarboxed framing (`CutawayAspectMode::Fit4x3Pillarbox`).
pub fn draw_memo_reader(
    reader: &MemoReader,
    mes_table: Option<&MessageTable>,
    textures: MemoRenderTextures<'_>,
    ctx: Option<MemoRenderContext<'_>>,
    font: &AtlasFont,
    rasterizer: &mut TextRasterizer,
) {
    draw_memo_reader_with_aspect(
        reader,
        mes_table,
        textures,
        ctx,
        crate::memo::DEFAULT_MEMO_BACKDROP_TEX,
        CutawayAspectMode::Fit4x3Pillarbox,
        font,
        rasterizer,
    );
}

/// Renders the 1:1 PS2 / SH2:EE Memo List or Multi-Page Memo Reader onto `rasterizer`, honoring
/// [`CutawayAspectMode`] via [`FullscreenImageLayout::compute`] (`FullscreenImages.cpp:553..578`,
/// `FullscreenImages.h:107,278`, `SH2-372`).
#[allow(clippy::too_many_arguments)]
pub fn draw_memo_reader_with_aspect(
    reader: &MemoReader,
    mes_table: Option<&MessageTable>,
    textures: MemoRenderTextures<'_>,
    ctx: Option<MemoRenderContext<'_>>,
    backdrop_path: &str,
    aspect_mode: CutawayAspectMode,
    font: &AtlasFont,
    rasterizer: &mut TextRasterizer,
) {
    if !reader.is_open {
        return;
    }

    let vw = rasterizer.width as f32;
    let vh = rasterizer.height as f32;
    let fs_layout = FullscreenImageLayout::compute(vw, vh, backdrop_path, aspect_mode);
    let clipper = MapCanvasClipper::new_4x3(vw, vh);
    let cl = clipper.layout.canvas_left;
    let ct = clipper.layout.canvas_top;
    let cw = clipper.layout.canvas_right - clipper.layout.canvas_left;
    let ch = clipper.layout.canvas_bottom - clipper.layout.canvas_top;
    let layer_rect = (
        fs_layout.draw_x,
        fs_layout.draw_y,
        fs_layout.draw_w,
        fs_layout.draw_h,
    );

    // 1. sh2gfw_Black_Clear()
    rasterizer.fill_rect(0, 0, rasterizer.width, rasterizer.height, [0, 0, 0, 255]);

    // 2. Synchronized base brightness (`0x60` in List; `(dim_alpha * 64) + 0x40` in Display)
    let brightness_ps2 = reader.backdrop_brightness_ps2();
    let brightness_mul = (brightness_ps2 as f32) / 128.0;

    // 3. MemoPictureBaseDraw(brightness_ps2) using `FullscreenImageLayout` (`SH2-372`)
    if let Some((rgba, bw, bh)) = textures.backdrop_rgba {
        let u0 = (fs_layout.canvas.canvas_left - fs_layout.draw_x) / fs_layout.draw_w.max(1.0);
        let v0 = (fs_layout.canvas.canvas_top - fs_layout.draw_y) / fs_layout.draw_h.max(1.0);
        let u1 = (fs_layout.canvas.canvas_right - fs_layout.draw_x) / fs_layout.draw_w.max(1.0);
        let v1 = (fs_layout.canvas.canvas_bottom - fs_layout.draw_y) / fs_layout.draw_h.max(1.0);
        rasterizer.blit_rgba_subrect_scaled(
            (
                fs_layout.canvas.canvas_left,
                fs_layout.canvas.canvas_top,
                fs_layout.canvas.canvas_right,
                fs_layout.canvas.canvas_bottom,
            ),
            (u0, v0, u1, v1),
            rgba,
            bw,
            bh,
            brightness_mul,
        );
    }

    // 4-5. List / Layer overlays (in `layer_rect`) / Text pages (in 4:3 safe `canvas`)
    draw_memo_foreground_in_rect(
        reader,
        mes_table,
        textures.layer_rgba,
        ctx,
        (cl, ct, cw, ch),
        layer_rect,
        brightness_mul,
        font,
        rasterizer,
    );

    // 6. Enforce pure black pillarboxes outside the active `FullscreenImageLayout` canvas
    for bar in fs_layout.black_bars {
        let bw = bar.width().round().max(0.0) as usize;
        let bh = bar.height().round().max(0.0) as usize;
        if bw > 0 && bh > 0 {
            rasterizer.fill_rect(
                bar.x0.round().max(0.0) as usize,
                bar.y0.round().max(0.0) as usize,
                bw,
                bh,
                [0, 0, 0, 255],
            );
        }
    }

    // 7. `Event/memo.c:130` (`ScreenEffectFadeStart(0, 4)`) fade-in scrim
    if reader.screen_fade_alpha > 0.001 {
        let a = (reader.screen_fade_alpha.clamp(0.0, 1.0) * 255.0).round() as u8;
        rasterizer.fill_rect(0, 0, rasterizer.width, rasterizer.height, [0, 0, 0, a]);
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_memo_foreground_in_rect(
    reader: &MemoReader,
    mes_table: Option<&MessageTable>,
    layer_rgba: Option<(&[u8], usize, usize)>,
    ctx: Option<MemoRenderContext<'_>>,
    canvas: (f32, f32, f32, f32),
    layer_rect: (f32, f32, f32, f32),
    brightness_mul: f32,
    font: &AtlasFont,
    rasterizer: &mut TextRasterizer,
) {
    let (cl, ct, cw, ch) = canvas;
    let (ll, lt, lw_rect, lh_rect) = layer_rect;
    let scale_x = cw / PS2_MEMO_GRID_SIZE;
    let scale_y = ch / PS2_MEMO_GRID_SIZE;
    // PS2 20x30 Normal font scaled into 512x512 MemoSelect grid (`Font/font.c` 0x001b3730)
    let list_text_px = (PS2_FONT_GLYPH_HEIGHT * scale_y).round().max(1.0) as usize;
    // PS2 20x30 Normal font scaled onto 512x448 NTSC height (`fontMessageNum` / `Font/font.c`)
    let page_scale_y = ch / PS2_VIRTUAL_HEIGHT;
    let page_text_px = (PS2_FONT_GLYPH_HEIGHT * page_scale_y).round().max(1.0) as usize;
    let page_line_step = (PS2_FONT_LINE_STEP * page_scale_y).round().max(1.0) as usize;

    match reader.phase {
        MemoPhase::List => {
            draw_memo_select_list(
                reader,
                mes_table,
                cl,
                ct,
                cw,
                scale_x,
                scale_y,
                list_text_px,
                font,
                rasterizer,
            );
        }
        MemoPhase::ViewingImage | MemoPhase::ViewingText => {
            let Some(entry) = reader.selected_entry() else {
                return;
            };
            // 4. MemoPictureLayerDraw(brightness_ps2) (synchronized brightness per MemoFix.cpp)
            if let (Some(c), Some((lrgba, lw, lh))) = (ctx, layer_rgba) {
                let (nat_w, nat_h) = match entry.index {
                    0x12 => (128.0, 128.0),        // p_safe_close2.tex
                    0x20 => (512.0, 256.0),        // p_boxnumber_2.tex
                    0x21 => (256.0, 64.0),         // p_hair_hair.tex
                    0x23 => (64.0, 64.0),          // p_female_ring.tex
                    0x29 => (256.0, 256.0),        // p_tablet_plate.tex
                    0x35 | 0x36 => (512.0, 512.0), // maker.tex / teien2.tex
                    _ => (lw.max(1) as f32, lh.max(1) as f32),
                };
                let quads = build_memo_layer_quads(entry.index, c.flags, c.puzzle);
                for q in &quads {
                    draw_layer_quad(
                        q,
                        ll,
                        lt,
                        lw_rect,
                        lh_rect,
                        lrgba,
                        lw,
                        lh,
                        nat_w,
                        nat_h,
                        brightness_mul,
                        rasterizer,
                    );
                }
            }
            // 5. Text pages (only in ViewingText; ViewingImage shows pure still + overlays)
            if reader.phase == MemoPhase::ViewingText {
                let pages = MemoReader::entry_pages(entry, mes_table);
                let page_idx = reader.current_page.min(pages.len().saturating_sub(1));
                let raw_text = &pages[page_idx];
                let page_text: Cow<'_, str> = if let Some(c) = ctx {
                    Cow::Owned(apply_memo_dynamic_codes(
                        entry.index,
                        raw_text,
                        c.puzzle,
                        c.riddle,
                    ))
                } else {
                    Cow::Borrowed(raw_text.as_str())
                };
                draw_memo_text_page(
                    page_text.as_ref(),
                    cl,
                    ct,
                    cw,
                    ch,
                    page_text_px,
                    page_line_step,
                    font,
                    rasterizer,
                );
            }
        }
    }
}

/// Renders `MemoSelect` (`0x00230810` / `0x0049a0c0`) 11-row centered or 13-row circular list
/// with exact edge alpha fade (`0x10 / 0x20 / 0x40 / 0x80`) and green `MemoSelectBarDraw`
/// (`0x002315c0`, `RGBA(0x20, 0x60, 0x20, 0x40)`).
#[allow(clippy::too_many_arguments)]
fn draw_memo_select_list(
    reader: &MemoReader,
    mes_table: Option<&MessageTable>,
    cl: f32,
    ct: f32,
    cw: f32,
    scale_x: f32,
    scale_y: f32,
    text_px: usize,
    font: &AtlasFont,
    rasterizer: &mut TextRasterizer,
) {
    let count = reader.entries.len();
    if count == 0 {
        return;
    }
    let center_x = (cl + cw * 0.5).round() as usize;
    // MemoSelectBarDraw (0x002315c0): height 0x20 (32) and horizontal half-width padding +4 in 512x512 space
    let bar_h = (PS2_FONT_LINE_STEP * scale_y).round().max(1.0) as usize;
    let pad_x = (4.0 * scale_x).round().max(1.0) as usize;

    let rows = reader.visible_list_rows();
    for row in rows {
        let entry = reader.entries[row.entry_idx];
        let title = MemoReader::entry_title(entry, mes_table);
        let vy = (ct + (row.y_ps2 as f32) * scale_y).round().max(0.0) as usize;

        if row.is_selected {
            // MemoSelectBarDraw (0x002315c0): green bar RGBA(0x20, 0x60, 0x20, 0x40 -> alpha 128/255)
            let tw = font.text_width(title, text_px);
            let half_w = tw / 2 + pad_x;
            let bx = center_x.saturating_sub(half_w);
            rasterizer.fill_rect(bx, vy, half_w * 2, bar_h, [0x20, 0x60, 0x20, 128]);
        }

        // Convert PS2 0..0x80 alpha to 0..255 RGBA alpha; MemoSelect uses fontClear default white
        // (`Font/font.c` 0x001b3a10) + `fontSetAlpha` (0x001b74a0) with full RGB [255, 255, 255].
        let rgba_a = ((row.alpha_ps2 as u16 * 255) / 128).min(255) as u8;
        let tw = font.text_width(title, text_px);
        let tx = center_x.saturating_sub(tw / 2);
        let ty = vy + bar_h.saturating_sub(text_px) / 2;
        font.draw_line(
            rasterizer,
            title,
            (tx, ty),
            text_px,
            [255, 255, 255, rgba_a],
            true,
        );
    }
}

/// Blits a single `MemoLayerQuad` onto `rasterizer` in the active 4:3 canvas.
#[allow(clippy::too_many_arguments)]
fn draw_layer_quad(
    quad: &MemoLayerQuad,
    cl: f32,
    ct: f32,
    cw: f32,
    ch: f32,
    layer_rgba: &[u8],
    lw: usize,
    lh: usize,
    nat_w: f32,
    nat_h: f32,
    brightness_mul: f32,
    rasterizer: &mut TextRasterizer,
) {
    let mut v = [(0.0f32, 0.0f32); 4];
    for (i, (px, py)) in quad.corners_ps2.iter().enumerate() {
        v[i] = (
            cl + ((*px + 256.0) / 512.0) * cw,
            ct + ((*py + 256.0) / 512.0) * ch,
        );
    }
    let u0 = quad.uv_px[0] / nat_w;
    let v0 = quad.uv_px[1] / nat_h;
    let u1 = quad.uv_px[2] / nat_w;
    let v1 = quad.uv_px[3] / nat_h;
    let axis_aligned = (v[0].0 - v[2].0).abs() <= 1e-3
        && (v[1].0 - v[3].0).abs() <= 1e-3
        && (v[0].1 - v[1].1).abs() <= 1e-3
        && (v[2].1 - v[3].1).abs() <= 1e-3
        && v[1].0 > v[0].0
        && v[2].1 > v[0].1;
    if axis_aligned {
        rasterizer.blit_rgba_subrect_scaled(
            (v[0].0, v[0].1, v[1].0, v[2].1),
            (u0, v0, u1, v1),
            layer_rgba,
            lw,
            lh,
            brightness_mul,
        );
    } else {
        let tris = [
            (v[0].0, v[0].1, u0, v0),
            (v[1].0, v[1].1, u1, v0),
            (v[3].0, v[3].1, u1, v1),
            (v[0].0, v[0].1, u0, v0),
            (v[3].0, v[3].1, u1, v1),
            (v[2].0, v[2].1, u0, v1),
        ];
        rasterizer.blit_overlay_triangles(&tris, layer_rgba, lw, lh, brightness_mul);
    }
}

/// Draws centered multi-line `.mes` memo page text over the dimmed backdrop (`fontMessageNum`,
/// `Font/font.c` `0x001b9ba0`, `30.0` px glyph height / `32.0` px line step in `512x448` space).
#[allow(clippy::too_many_arguments)]
fn draw_memo_text_page(
    page_text: &str,
    cl: f32,
    ct: f32,
    cw: f32,
    ch: f32,
    text_px: usize,
    line_step: usize,
    font: &AtlasFont,
    rasterizer: &mut TextRasterizer,
) {
    let line_count = page_text.lines().count();
    if line_count == 0 {
        return;
    }
    let total_h = line_count * line_step;
    let start_y = (ct + (ch - total_h as f32).max(0.0) * 0.5).round() as usize;
    let center_x = (cl + cw * 0.5).round() as usize;
    for (i, line) in page_text.lines().enumerate() {
        font.draw_line_centered(
            rasterizer,
            line,
            (center_x, start_y + i * line_step),
            text_px,
            Sh2TextColor::White,
            true,
        );
    }
}
