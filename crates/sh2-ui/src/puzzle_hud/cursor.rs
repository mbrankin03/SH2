//! Authentic `data/pic/etc/carsol.tex` interactive cutaway pointer renderer (`SH2-350`).
//!
//! Verified 1:1 against:
//! - PS2 prototype `SLUS_202.28` `EvSubPictureCursor` (`0x001ad010`, `Event/event_sub.c:723-759`).
//! - Retail PC `sh2pc.exe` `FUN_004a2a50` (`0x004a2a50`, `sh2pc_004a0000.c:1945-1968`).
//!
//! Draws the retail pointing-arrow sprite from `data/pic/etc/carsol.tex` (UV `[96..144, 64..128]`
//! inside `256×128`, or proportionally scaled in SH2:EE `1024×512`) at `(x - 5, y - 6)` with size
//! `24×32` PS2 pixels (`0x180 / 16 × 0x200 / 16`) in `[-256..+256]` cutaway sprite space, modulated
//! by the exact PS2 GS 128-unity RGB tint (`0x00808080` Gray, `0x00606080` Blue, `0x00806060` Red,
//! `0x00608060` Green).

use crate::font::TextRasterizer;

/// Relative path under `data/` (and `sh2e/`) to the shared cursor sprite sheet
/// (`SLUS_202.28` `0x003a1c20`, `sh2pc.exe` `0x0068ffc4` `PTR_s_data_pic_etc_carsol_tex_007ba6e8`).
pub const CARSOL_TEX_PATH: &str = "pic/etc/carsol.tex";

/// Normalized UV sub-rect `(u0, v0, u1, v1)` of the pointing cursor arrow inside `carsol.tex`.
///
/// Exact 12.4 fixed-point texel bounds in `SLUS_202.28` `EvSubPictureCursor` (`0x001ad010`,
/// `Event/event_sub.c:733-736`: `0x600, 0x400, 0x8f0, 0x7f0`) and `sh2pc.exe` `FUN_004a2a50`
/// (`0x004a2a50`, `sh2pc_004a0000.c:1953-1956`: `1536.0, 1024.0, 2288.0, 2032.0` -> inclusive
/// texels `[96..=143, 64..=127]` inside `256×128`).
pub const CARSOL_POINTER_UV: (f32, f32, f32, f32) =
    (96.0 / 256.0, 64.0 / 128.0, 144.0 / 256.0, 1.0);

/// Horizontal hotspot offset from `_ev_cursor_x` in PS2 pixels (`SLUS_202.28` `0x001ad010`,
/// `Event/event_sub.c:723`: `_ev_cursor_x - 5.0`).
pub const CARSOL_OFFSET_X_PX: f32 = -5.0;

/// Vertical hotspot offset from `_ev_cursor_y` in PS2 pixels (`SLUS_202.28` `0x001ad010`,
/// `Event/event_sub.c:726`: `_ev_cursor_y - 6.0`).
pub const CARSOL_OFFSET_Y_PX: f32 = -6.0;

/// Cursor quad width in PS2 pixels (`0x180 / 16 = 24.0`, `SLUS_202.28` `0x001ad010`,
/// `Event/event_sub.c:731` and `sh2pc.exe` `FUN_004a2a50` `sh2pc_004a0000.c:1952`).
pub const CARSOL_WIDTH_PX: f32 = 24.0;

/// Cursor quad height in PS2 pixels (`0x200 / 16 = 32.0`, `SLUS_202.28` `0x001ad010`,
/// `Event/event_sub.c:732` and `sh2pc.exe` `FUN_004a2a50` `sh2pc_004a0000.c:1950`).
pub const CARSOL_HEIGHT_PX: f32 = 32.0;

/// Neutral/Gray PS2 GS cursor tint (`param_1 == 0`, `0x80` = 1.0 unity modulation in
/// `sh2pc.exe` `FUN_004a2a50` `0x004a2e29`).
pub const PS2_GS_TINT_GRAY: u32 = 0x0080_8080;

/// Blue PS2 GS cursor tint (`param_1 == 1`, `SLUS_202.28` `0x001ad010`, `sh2pc.exe` `0x004a2e55`).
pub const PS2_GS_TINT_BLUE: u32 = 0x0060_6080;

/// Red PS2 GS cursor tint (`param_1 == 2`, `SLUS_202.28` `0x001ad010`, `sh2pc.exe` `0x004a2e63`).
pub const PS2_GS_TINT_RED: u32 = 0x0080_6060;

/// Green PS2 GS cursor tint (`param_1 == 4`, `SLUS_202.28` `0x001ad010`, `sh2pc.exe` `0x004a2e71`).
pub const PS2_GS_TINT_GREEN: u32 = 0x0060_8060;

/// Ratio of a `512×512` PS2/PC cutaway texture's full height (`512`) to its active `512×384`
/// (`4:3`) artwork band (`y = 64..448`, `SLUS_202.28` `PictureDraw` `0x001ae360`).
const PS2_CUTAWAY_LETTERBOX_RATIO: f32 = 512.0 / 384.0;

/// Destination rectangle of the active `512×512` PS2 `[-256..+256]` cutaway coordinate space in
/// rasterizer pixels, matching `CutawayViewportTransform` (`sh2-app::campaign_room::cutaway`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CutawayCursorRect {
    /// Left edge of `px = -256` in rasterizer pixels.
    pub offset_x: f32,
    /// Top edge of `py = -256` in rasterizer pixels (negative when baked 64 px bars are expanded).
    pub offset_y: f32,
    /// Full `512`-unit width in rasterizer pixels.
    pub draw_width: f32,
    /// Full `512`-unit height in rasterizer pixels.
    pub draw_height: f32,
}

impl CutawayCursorRect {
    /// Computes the standard `4:3` pillarbox projection of a `512×512` baked-letterbox cutaway
    /// inside a `(vp_w, vp_h)` rasterizer viewport (`PictureDraw` `0x001ae360`).
    #[must_use]
    pub fn for_ps2_4x3_viewport(vp_w: usize, vp_h: usize) -> Self {
        Self::for_viewport_with_mode(
            vp_w,
            vp_h,
            crate::layout::UiAspectLayoutMode::Authentic4x3Pillarbox,
        )
    }

    /// Computes the uncropped `4:3` core projection for `IsScaled == false` cutaway stills and
    /// cursors via [`crate::layout::UiViewport::vga_640x480`] (`SH2-512`).
    #[must_use]
    pub fn for_viewport_with_mode(
        vp_w: usize,
        vp_h: usize,
        mode: crate::layout::UiAspectLayoutMode,
    ) -> Self {
        let vp =
            crate::layout::UiViewport::vga_640x480(vp_w.max(1) as f32, vp_h.max(1) as f32, mode);
        let (canvas_left, canvas_top, canvas_w, canvas_h) = vp.rect();
        let draw_w = canvas_w;
        let draw_h = canvas_h * PS2_CUTAWAY_LETTERBOX_RATIO;
        let offset_x = canvas_left;
        let offset_y = canvas_top + (canvas_h - draw_h) * 0.5;
        Self {
            offset_x,
            offset_y,
            draw_width: draw_w,
            draw_height: draw_h,
        }
    }

    /// Maps a point `(px, py)` in PS2 `[-256..+256]` cutaway sprite space into rasterizer pixels,
    /// matching `OverlaySpriteQuad::to_viewport_triangles` 1:1.
    #[must_use]
    pub fn map_ps2_point(self, px: f32, py: f32) -> (f32, f32) {
        let sx = self.offset_x + (px + 256.0) * (self.draw_width / 512.0);
        let sy = self.offset_y + (py + 256.0) * (self.draw_height / 512.0);
        (sx, sy)
    }
}

/// Converts a PS2 GS 128-based RGB tint (`0x00RRGGBB`, where `0x80` = 1.0 unity modulation in
/// `sh2pc.exe` `FUN_004a2a50` `0x004a2e29..0x004a2e78`) into an 8-bit `[R, G, B, alpha]` color.
#[must_use]
pub const fn gs_tint_to_rgba(gs_rgb: u32, alpha: u8) -> [u8; 4] {
    const fn scale_ch(ch: u32) -> u8 {
        let v = ch * 2;
        if v > 255 {
            255
        } else {
            v as u8
        }
    }
    let r = scale_ch((gs_rgb >> 16) & 0xff);
    let g = scale_ch((gs_rgb >> 8) & 0xff);
    let b = scale_ch(gs_rgb & 0xff);
    [r, g, b, alpha]
}

/// Renders the retail `data/pic/etc/carsol.tex` pointer cursor (`SLUS_202.28` `EvSubPictureCursor`
/// `0x001ad010`, `sh2pc.exe` `FUN_004a2a50` `0x004a2a50`) at `ps2_pos` inside `cutaway_rect`,
/// modulated by `gs_tint_rgb`.
///
/// Draws nothing if `carsol_tex` is `None` or invalid (zero procedural fallback rectangles).
pub fn draw_carsol_pointer(
    rast: &mut TextRasterizer,
    carsol_tex: Option<(&[u8], usize, usize)>,
    cutaway_rect: CutawayCursorRect,
    ps2_pos: (f32, f32),
    gs_tint_rgb: u32,
) {
    let Some((src_rgba, src_w, src_h)) = carsol_tex else {
        return;
    };
    if src_w == 0 || src_h == 0 || src_rgba.len() < src_w * src_h * 4 {
        return;
    }

    let (x0_ps2, y0_ps2) = (
        ps2_pos.0 + CARSOL_OFFSET_X_PX,
        ps2_pos.1 + CARSOL_OFFSET_Y_PX,
    );
    let (x1_ps2, y1_ps2) = (x0_ps2 + CARSOL_WIDTH_PX, y0_ps2 + CARSOL_HEIGHT_PX);
    let (dx0, dy0) = cutaway_rect.map_ps2_point(x0_ps2, y0_ps2);
    let (dx1, dy1) = cutaway_rect.map_ps2_point(x1_ps2, y1_ps2);
    let dst_w = dx1 - dx0;
    let dst_h = dy1 - dy0;
    if dst_w <= 1e-4 || dst_h <= 1e-4 {
        return;
    }

    let start_x = ((dx0 - 0.5).ceil().max(0.0) as usize).min(rast.width);
    let end_x = (((dx1 - 0.5).floor() + 1.0).max(0.0) as usize).min(rast.width);
    let start_y = ((dy0 - 0.5).ceil().max(0.0) as usize).min(rast.height);
    let end_y = (((dy1 - 0.5).floor() + 1.0).max(0.0) as usize).min(rast.height);
    if start_x >= end_x || start_y >= end_y {
        return;
    }

    let (u0, v0, u1, v1) = CARSOL_POINTER_UV;
    let du_dx = (u1 - u0) / dst_w;
    let dv_dy = (v1 - v0) / dst_h;
    let src_w_f = src_w as f32;
    let src_h_f = src_h as f32;
    let src_w_max = src_w - 1;
    let src_h_max = src_h - 1;
    let tint = gs_tint_to_rgba(gs_tint_rgb, 255);

    for y in start_y..end_y {
        let py = y as f32 + 0.5;
        let v = (v0 + (py - dy0) * dv_dy).clamp(0.0, 1.0);
        let sy = ((v * src_h_f) as usize).min(src_h_max);
        let row_ofs = sy * src_w * 4;
        for x in start_x..end_x {
            let px = x as f32 + 0.5;
            let u = (u0 + (px - dx0) * du_dx).clamp(0.0, 1.0);
            let sx = ((u * src_w_f) as usize).min(src_w_max);
            let s_ofs = row_ofs + sx * 4;
            let sa = src_rgba[s_ofs + 3];
            if sa == 0 {
                continue;
            }
            let r = ((u16::from(src_rgba[s_ofs]) * u16::from(tint[0])) / 255) as u8;
            let g = ((u16::from(src_rgba[s_ofs + 1]) * u16::from(tint[1])) / 255) as u8;
            let b = ((u16::from(src_rgba[s_ofs + 2]) * u16::from(tint[2])) / 255) as u8;
            rast.blend_pixel(x, y, [r, g, b, sa]);
        }
    }
}
