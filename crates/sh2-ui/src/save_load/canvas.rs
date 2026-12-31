//! 4:3 aspect-preserving `512 × 512` → `512 × 480` coordinate projection for `MC/mc_menu.c`.
//!
//! # Ground Truth References
//! - **PS2 Prototype (`SLUS_202.28`):** `MC/mc_menu.c` emits all GS primitives in `512 × 512`
//!   virtual space (`x = 0..512`, `y = 0..512`, GS origin `0x700` with center at `0x800 = 256`).
//! - **Retail PC (`sh2pc.exe`):** `FUN_0044de20` (`0x0044de20`) and `FUN_00450770` (`0x00450770`)
//!   project `512 × 512` coordinates into a centered `512 × 480` 4:3 frame via:
//!   - `x_px = w * 0.5 + (x_512 - 256.0) * w * (1.0 / 512.0) = x_512 * (w / 512.0)`
//!   - `y_px = h * 0.5 + (y_512 - 256.0) * h * (1.0 / 480.0) = (y_512 - 16.0) * (h / 480.0)`
//!
//! On arbitrary widescreen, ultrawide, or portrait viewports, [`McCanvas`] contain-fits the
//! centered 4:3 UI box inside `(viewport_w, viewport_h)` so the Save/Load folder, text, and
//! highlight bars preserve exact 4:3 proportions without clipping or stretching.

/// Virtual horizontal coordinate space of `MC/mc_menu.c` (`sh2pc.exe` `0.001953125 = 1/512`).
pub const MC_VIRTUAL_W: f32 = 512.0;

/// Retail PC vertical projection height of `MC/mc_menu.c` (`sh2pc.exe` `0.0020833334 = 1/480`).
pub const MC_VIRTUAL_H: f32 = 480.0;

/// Vertical centering offset `(512 - 480) / 2 = 16.0` when projecting `MC/mc_menu.c`'s
/// `512 × 512` coordinate space into `512 × 480` (`FUN_00450770`: `y_512 - 256 + 240 = y_512 - 16`).
pub const MC_Y_CENTER_OFFSET: f32 = 16.0;

/// Authentic 4:3 UI aspect ratio (`4.0 / 3.0`).
pub const MC_UI_ASPECT: f32 = 4.0 / 3.0;

/// Converts a PS2 GS `0x00..=0x80` unity channel (or `0x90` overbright) into 8-bit `0..=255`.
///
/// On PS2 GS, `0x80` (`128`) represents `1.0` unity modulation (`mcDrawBG`, `mcDrawSlot`,
/// `mcDrawFrame`, `fontSetColorDirect`). Values above `0x80` (e.g. `fontSetColor(10)` top `0x90`)
/// saturate cleanly to `255`.
#[inline]
#[must_use]
pub const fn gs_channel_to_u8(gs_val: u8) -> u8 {
    let scaled = (gs_val as u32 * 255 + 64) / 128;
    if scaled > 255 {
        255
    } else {
        scaled as u8
    }
}

/// Contain-fit 4:3 UI projection for the Save/Load screen (`MC/mc_menu.c` & `sh2pc.exe`).
///
/// Separates **position** mapping ([`Self::x`], [`Self::y`], which applies the `-16.0` vertical
/// centering offset) from **size/delta** mapping ([`Self::w`], [`Self::h`], which scales purely
/// by `sx` / `sy` with zero offset).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct McCanvas {
    /// Full viewport width in physical pixels.
    pub viewport_w: f32,
    /// Full viewport height in physical pixels.
    pub viewport_h: f32,
    /// Width of the centered 4:3 UI box in physical pixels.
    pub ui_w: f32,
    /// Height of the centered 4:3 UI box in physical pixels.
    pub ui_h: f32,
    /// Horizontal letterbox/pillarbox offset of the 4:3 UI box in physical pixels.
    pub x_off: f32,
    /// Vertical letterbox/pillarbox offset of the 4:3 UI box in physical pixels.
    pub y_off: f32,
    /// Horizontal scale factor `ui_w / 512.0`.
    pub sx: f32,
    /// Vertical scale factor `ui_h / 480.0`.
    pub sy: f32,
}

impl McCanvas {
    /// Builds a contain-fit 4:3 [`McCanvas`] for integer viewport dimensions `(w, h)`.
    #[must_use]
    pub fn from_viewport(w: usize, h: usize) -> Self {
        Self::from_viewport_with_mode(
            w,
            h,
            crate::layout::UiAspectLayoutMode::Authentic4x3Pillarbox,
        )
    }

    /// Builds an [`McCanvas`] for integer viewport dimensions `(w, h)` honoring `mode` (`SH2-512`).
    #[must_use]
    pub fn from_viewport_with_mode(
        w: usize,
        h: usize,
        mode: crate::layout::UiAspectLayoutMode,
    ) -> Self {
        Self::from_viewport_f32_with_mode(w.max(1) as f32, h.max(1) as f32, mode)
    }

    /// Builds a contain-fit 4:3 [`McCanvas`] for floating-point viewport dimensions `(wf, hf)`.
    #[must_use]
    pub fn from_viewport_f32(wf: f32, hf: f32) -> Self {
        Self::from_viewport_f32_with_mode(
            wf,
            hf,
            crate::layout::UiAspectLayoutMode::Authentic4x3Pillarbox,
        )
    }

    /// Builds an [`McCanvas`] for floating-point viewport dimensions `(wf, hf)` backed by
    /// [`crate::layout::UiViewport::mc_512x480`] (`SH2-512`).
    #[must_use]
    pub fn from_viewport_f32_with_mode(
        wf: f32,
        hf: f32,
        mode: crate::layout::UiAspectLayoutMode,
    ) -> Self {
        let vp = crate::layout::UiViewport::mc_512x480(wf.max(1.0), hf.max(1.0), mode);
        Self {
            viewport_w: vp.viewport_w,
            viewport_h: vp.viewport_h,
            ui_w: vp.core_w,
            ui_h: vp.core_h,
            x_off: vp.core_x,
            y_off: vp.core_y,
            sx: vp.sx,
            sy: vp.sy,
        }
    }

    /// Maps an `MC/mc_menu.c` `512`-space X position into viewport pixels.
    #[inline]
    #[must_use]
    pub fn x(&self, px: f32) -> f32 {
        self.x_off + px * self.sx
    }

    /// Maps an `MC/mc_menu.c` `512`-space Y position into viewport pixels
    /// (`y_480 = py - 16.0`, matching `sh2pc.exe` `FUN_0044de20` / `FUN_00450770`).
    #[inline]
    #[must_use]
    pub fn y(&self, py: f32) -> f32 {
        self.y_off + (py - MC_Y_CENTER_OFFSET) * self.sy
    }

    /// Maps an `MC/mc_menu.c` `512`-space X position to a clamped `usize` pixel index.
    #[inline]
    #[must_use]
    pub fn xi(&self, px: f32) -> usize {
        self.x(px).round().clamp(0.0, self.viewport_w - 1.0) as usize
    }

    /// Maps an `MC/mc_menu.c` `512`-space Y position to a clamped `usize` pixel index.
    #[inline]
    #[must_use]
    pub fn yi(&self, py: f32) -> usize {
        self.y(py).round().clamp(0.0, self.viewport_h - 1.0) as usize
    }

    /// Maps an `MC/mc_menu.c` `512`-space X position to a signed `i32` pixel coordinate
    /// (unclamped, for clipped drawing such as `mcDrawBGWord`).
    #[inline]
    #[must_use]
    pub fn x_i32(&self, px: f32) -> i32 {
        self.x(px).round() as i32
    }

    /// Maps an `MC/mc_menu.c` `512`-space Y position to a signed `i32` pixel coordinate
    /// (unclamped, for clipped drawing such as `mcDrawBGWord`).
    #[inline]
    #[must_use]
    pub fn y_i32(&self, py: f32) -> i32 {
        self.y(py).round() as i32
    }

    /// Scales a horizontal delta/width in `512`-space into viewport pixels (no offset).
    #[inline]
    #[must_use]
    pub fn w(&self, dx: f32) -> f32 {
        dx * self.sx
    }

    /// Scales a vertical delta/height in `512`-space into viewport pixels (no `-16.0` offset).
    #[inline]
    #[must_use]
    pub fn h(&self, dy: f32) -> f32 {
        dy * self.sy
    }

    /// Scales a horizontal width into a non-zero `usize` pixel extent.
    #[inline]
    #[must_use]
    pub fn wi(&self, dx: f32) -> usize {
        self.w(dx).round().max(1.0) as usize
    }

    /// Scales a vertical height into a non-zero `usize` pixel extent.
    #[inline]
    #[must_use]
    pub fn hi(&self, dy: f32) -> usize {
        self.h(dy).round().max(1.0) as usize
    }

    /// Horizontal pixel aspect ratio `sx / sy` for `AtlasFont` (`(4/3) * (480/512) = 1.25`).
    #[inline]
    #[must_use]
    pub fn font_x_scale(&self) -> f32 {
        self.sx / self.sy
    }

    /// Converts window pixel coordinates `(mx, my)` back into `MC/mc_menu.c` `512 × 512` space.
    #[inline]
    #[must_use]
    pub fn window_to_virtual(&self, mx: f32, my: f32) -> (f32, f32) {
        let vx = (mx - self.x_off) / self.sx;
        let vy = (my - self.y_off) / self.sy + MC_Y_CENTER_OFFSET;
        (vx, vy)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEST_RESOLUTIONS: &[(usize, usize)] = &[
        (640, 480),   // 4:3 SD
        (1920, 1440), // 4:3 HD
        (1280, 720),  // 16:9 720p
        (1920, 1080), // 16:9 1080p
        (3840, 2160), // 16:9 4K
        (1920, 1200), // 16:10
        (2560, 1080), // 21:9 ultrawide
        (3440, 1440), // 21:9 ultrawide QHD
        (720, 1280),  // 9:16 portrait
    ];

    #[test]
    fn mc_canvas_exact_4x3_projection_and_row_geometry() {
        let c = McCanvas::from_viewport(640, 480);
        assert!((c.x_off).abs() < 1e-4);
        assert!((c.y_off).abs() < 1e-4);
        assert!((c.sx - 1.25).abs() < 1e-5);
        assert!((c.sy - 1.0).abs() < 1e-5);
        assert!((c.font_x_scale() - 1.25).abs() < 1e-5);

        // Exact `sh2pc.exe` `FUN_00450770` row 0 mapping: `y_512 = 150 -> y_480 = 134`.
        assert!((c.y(150.0) - 134.0).abs() < 1e-4);
        assert!((c.h(39.0) - 39.0).abs() < 1e-4);
        assert_eq!(c.hi(39.0), 39);
        assert_eq!(c.yi(150.0), 134);
        assert_eq!(c.yi(190.0), 174);
        // Row 0 highlight bottom (`134 + 39 = 173`) strictly precedes Row 1 top (`174`).
        assert!(c.yi(150.0) + c.hi(39.0) <= c.yi(190.0));
    }

    #[test]
    fn mc_canvas_all_resolutions_fit_inside_viewport_with_zero_row_overlap() {
        for &(w, h) in TEST_RESOLUTIONS {
            let c = McCanvas::from_viewport(w, h);
            let wf = w as f32;
            let hf = h as f32;

            // 4:3 UI box must fit inside viewport and preserve 4:3 aspect.
            assert!(c.x_off >= -1e-4 && c.y_off >= -1e-4, "{w}x{h}");
            assert!(c.x_off + c.ui_w <= wf + 1e-3, "{w}x{h}");
            assert!(c.y_off + c.ui_h <= hf + 1e-3, "{w}x{h}");
            assert!(((c.ui_w / c.ui_h) - (4.0 / 3.0)).abs() < 1e-4, "{w}x{h}");
            assert!((c.font_x_scale() - 1.25).abs() < 1e-4, "{w}x{h}");

            // Outer folder (`x=21..491, y=60..370`) and status lines (`y=404..466`) fit inside [0, w]×[0, h].
            assert!(c.x(21.0) >= 0.0 && c.x(491.0) <= wf + 1e-3, "{w}x{h}");
            assert!(c.y(60.0) >= 0.0 && c.y(466.0) <= hf + 1e-3, "{w}x{h}");

            // 5 visible rows (`y = 150 + vis*40`, `h = 39`) never overlap each other.
            let row_h = c.hi(39.0);
            for vis in 0..4 {
                let y_cur = c.yi(150.0 + (vis as f32) * 40.0);
                let y_next = c.yi(150.0 + ((vis + 1) as f32) * 40.0);
                assert!(
                    y_cur + row_h <= y_next,
                    "{w}x{h}: row {vis} ({y_cur}..{}) overlaps row {} ({y_next})",
                    y_cur + row_h,
                    vis + 1
                );
            }

            // Round-trip window_to_virtual inversion at key anchor points.
            for &(vx, vy) in &[(21.0, 60.0), (139.0, 80.0), (256.0, 256.0), (476.0, 448.0)] {
                let (mx, my) = (c.x(vx), c.y(vy));
                let (rvx, rvy) = c.window_to_virtual(mx, my);
                assert!(
                    (rvx - vx).abs() < 1e-3 && (rvy - vy).abs() < 1e-3,
                    "{w}x{h}: round-trip ({vx},{vy}) -> ({rvx},{rvy})"
                );
            }
        }
    }

    #[test]
    fn gs_channel_conversion_matches_ps2_unity_0x80() {
        assert_eq!(gs_channel_to_u8(0x00), 0);
        assert_eq!(gs_channel_to_u8(0x1c), 56);
        assert_eq!(gs_channel_to_u8(0x20), 64);
        assert_eq!(gs_channel_to_u8(0x30), 96);
        assert_eq!(gs_channel_to_u8(0x40), 128);
        assert_eq!(gs_channel_to_u8(0x50), 159);
        assert_eq!(gs_channel_to_u8(0x60), 191);
        assert_eq!(gs_channel_to_u8(0x80), 255);
        assert_eq!(gs_channel_to_u8(0x90), 255);
    }
}
