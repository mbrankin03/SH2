//! Shared anchor-aware 2D UI aspect-ratio layout projection (`native-upgrade`, `SH2-512`).
//!
//! Unifies `4:3` pillarboxed PS2/PC UI math and opt-in responsive widescreen anchoring across all
//! `sh2-ui` screens and mouse hit-testing paths so rendering and input never drift at `4:3`,
//! `16:10`, `16:9`, `21:9`, or `32:9`.
//!
//! - **`UiAspectLayoutMode::Authentic4x3Pillarbox`**: exact identity mapping onto the centered
//!   `4:3` canvas (`core_x..core_x + core_w`, `core_y..core_y + core_h`). All [`UiAnchor`] values
//!   collapse identically onto `core_x + vx * sx` (zero pixel diff in `Ps2Authentic` / `Sh2ee`).
//! - **`UiAspectLayoutMode::ResponsiveWidescreen`**: preserves the exact unstretched `4:3`
//!   glyph/sprite aspect ratio (`sx = core_w / virt_w`, `sy = core_h / virt_h`) while expanding
//!   [`UiViewport::safe_x0`]..[`UiViewport::safe_x1`] up to `21:9` (`ASPECT_21X9_ULTRAWIDE`) so
//!   edge-anchored columns/icons spread cleanly across `16:9` and `21:9` and stay ergonomically
//!   framed on `32:9` super-ultrawide. `IsScaled == false` cutaway stills always stay uncropped
//!   inside [`UiViewport::rect`].

pub use sh2_core::config::UiAspectLayoutMode;
use sh2_core::widescreen_rail::ASPECT_21X9_ULTRAWIDE;

/// Authentic `4:3` CRT reference aspect ratio (`4.0 / 3.0`, math-derived dimensionless ratio
/// matching PS2 NTSC display aspect in `SLUS_202.28` `shGs_InitDefaultRegsEnv` `0x001909e0`).
pub const UI_ASPECT_4X3: f32 = 4.0 / 3.0;

/// Horizontal/vertical anchor zone inside a [`UiViewport`] (`SH2-512`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum UiAnchor {
    TopLeft,
    TopCenter,
    TopRight,
    Left,
    #[default]
    Center,
    Right,
    BottomLeft,
    BottomCenter,
    BottomRight,
}

impl UiAnchor {
    /// Returns the anchor for column `col` (`0 = Left`, `1 = Center`, `2 = Right`) in a 3-column
    /// PS2 screen layout such as Status / Equipment / Command (`Item/otn_itemmain.c`).
    #[must_use]
    pub const fn for_3col(col: usize) -> Self {
        match col {
            0 => Self::Left,
            2 => Self::Right,
            _ => Self::Center,
        }
    }

    /// Continuous horizontal anchor factor (`-1.0` = `Left`, `0.0` = `Center`, `+1.0` = `Right`),
    /// allowing focus reticles and trails to interpolate smoothly across anchor zones (`SH2-512`).
    #[must_use]
    pub const fn horiz_factor(self) -> f32 {
        match self {
            Self::Left | Self::TopLeft | Self::BottomLeft => -1.0,
            Self::Right | Self::TopRight | Self::BottomRight => 1.0,
            Self::Center | Self::TopCenter | Self::BottomCenter => 0.0,
        }
    }
}

/// Pure, unstretched viewport projection mapping virtual PS2/PC UI coordinates into physical
/// rasterizer or window pixels while honoring [`UiAspectLayoutMode`] (`SH2-512`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct UiViewport {
    /// Full destination surface/rasterizer width in pixels.
    pub viewport_w: f32,
    /// Full destination surface/rasterizer height in pixels.
    pub viewport_h: f32,
    /// Active layout policy (`Authentic4x3Pillarbox` vs `ResponsiveWidescreen`).
    pub mode: UiAspectLayoutMode,
    /// Virtual horizontal span (`512.0` for PS2/PC menus, `640.0` for VGA `look_board`).
    pub virt_w: f32,
    /// Virtual vertical span (`480.0` for PC projection, `448.0` for PS2 NTSC).
    pub virt_h: f32,
    /// Vertical virtual origin shift added before multiplying by `sy`
    /// (`+16.0` for `512x448 -> 512x480`, `-16.0` for `512x512 -> 512x480`, `0.0` otherwise).
    pub y_offset: f32,
    /// Centered `4:3` core canvas left X in pixels.
    pub core_x: f32,
    /// Centered `4:3` core canvas top Y in pixels.
    pub core_y: f32,
    /// Centered `4:3` core canvas width in pixels.
    pub core_w: f32,
    /// Centered `4:3` core canvas height in pixels.
    pub core_h: f32,
    /// Safe widescreen frame left X in pixels (equals `core_x` in `Authentic4x3Pillarbox`).
    pub safe_x0: f32,
    /// Safe widescreen frame right X in pixels (equals `core_x + core_w` in `Authentic4x3Pillarbox`).
    pub safe_x1: f32,
    /// Unstretched horizontal scale `core_w / virt_w`.
    pub sx: f32,
    /// Unstretched vertical scale `core_h / virt_h`.
    pub sy: f32,
}

impl UiViewport {
    /// Constructs a [`UiViewport`] for arbitrary `(viewport_w, viewport_h)`, virtual coordinate
    /// space `(virt_w, virt_h)`, vertical projection shift `y_offset`, and layout `mode`.
    #[must_use]
    pub fn new(
        viewport_w: f32,
        viewport_h: f32,
        virt_w: f32,
        virt_h: f32,
        y_offset: f32,
        mode: UiAspectLayoutMode,
    ) -> Self {
        let vw = viewport_w.max(0.0);
        let vh = viewport_h.max(0.0);
        let (core_x, core_y, core_w, core_h) = if vw <= 0.0 || vh <= 0.0 {
            (0.0, 0.0, vw, vh)
        } else if vw / vh > UI_ASPECT_4X3 {
            let cw = vh * UI_ASPECT_4X3;
            ((vw - cw) * 0.5, 0.0, cw, vh)
        } else {
            let ch = vw / UI_ASPECT_4X3;
            (0.0, (vh - ch) * 0.5, vw, ch)
        };
        let (safe_x0, safe_x1) = if mode.is_responsive_widescreen() && vw > core_w && vh > 0.0 {
            // `native-upgrade` ergonomic cap (no PS2 binary counterpart): limit edge-anchored HUD
            // spread to `ASPECT_21X9_ULTRAWIDE` so `32:9` (and slightly-wider `3440x1440` `43:18`,
            // clamped to `safe_x0 = 40.0..3400.0`) stays within comfortable peripheral vision.
            let max_safe_w = (vh * ASPECT_21X9_ULTRAWIDE).min(vw);
            let x0 = (vw - max_safe_w) * 0.5;
            (x0, x0 + max_safe_w)
        } else {
            (core_x, core_x + core_w)
        };
        let sx = core_w / virt_w.max(1.0);
        let sy = core_h / virt_h.max(1.0);
        Self {
            viewport_w: vw,
            viewport_h: vh,
            mode,
            virt_w: virt_w.max(1.0),
            virt_h: virt_h.max(1.0),
            y_offset,
            core_x,
            core_y,
            core_w,
            core_h,
            safe_x0,
            safe_x1,
            sx,
            sy,
        }
    }

    /// Standard `512x480` PC projection mapping `512x448` top-left Y coordinates (`y_offset = +16.0`),
    /// matching `sh2pc.exe` `FUN_004707b0:525-526` and `look_hp` (`65/480`).
    #[must_use]
    pub fn ps2_512x480(vw: f32, vh: f32, mode: UiAspectLayoutMode) -> Self {
        Self::new(vw, vh, 512.0, 480.0, 16.0, mode)
    }

    /// Direct `512x448` PS2 NTSC projection (`y_offset = 0.0`, used by Title, Options, Credits).
    #[must_use]
    pub fn ps2_512x448(vw: f32, vh: f32, mode: UiAspectLayoutMode) -> Self {
        Self::new(vw, vh, 512.0, 448.0, 0.0, mode)
    }

    /// Retail PC `MC/mc_menu.c` `512x512 -> 512x480` projection (`y_offset = -16.0`,
    /// `sh2pc.exe` `FUN_0044de20` / `FUN_00450770`).
    #[must_use]
    pub fn mc_512x480(vw: f32, vh: f32, mode: UiAspectLayoutMode) -> Self {
        Self::new(vw, vh, 512.0, 480.0, -16.0, mode)
    }

    /// Square-pixel `640x480` VGA `4:3` projection (`y_offset = 0.0`, used by Test Rooms & cutaways).
    #[must_use]
    pub fn vga_640x480(vw: f32, vh: f32, mode: UiAspectLayoutMode) -> Self {
        Self::new(vw, vh, 640.0, 480.0, 0.0, mode)
    }

    /// Centered `4:3` core rectangle `(x, y, w, h)` — exact identity with `ps2_ui_canvas_rect`
    /// and the mandatory uncropped frame for `IsScaled == false` cutaway stills.
    #[inline]
    #[must_use]
    pub const fn rect(&self) -> (f32, f32, f32, f32) {
        (self.core_x, self.core_y, self.core_w, self.core_h)
    }

    /// Safe widescreen rectangle `(x, y, w, h)` (equals [`Self::rect`] in `Authentic4x3Pillarbox`).
    #[inline]
    #[must_use]
    pub fn safe_rect(&self) -> (f32, f32, f32, f32) {
        (
            self.safe_x0,
            self.core_y,
            self.safe_x1 - self.safe_x0,
            self.core_h,
        )
    }

    /// Returns `true` when `ResponsiveWidescreen` has expanded horizontal space beyond `4:3`.
    #[inline]
    #[must_use]
    pub fn is_responsive_wide(&self) -> bool {
        self.mode.is_responsive_widescreen() && (self.safe_x1 - self.safe_x0) > self.core_w + 0.5
    }

    /// Horizontal pixel offset delta applied to an element in `anchor` relative to the centered
    /// `4:3` core (`0.0` for `Center` or whenever `Authentic4x3Pillarbox` is active).
    #[inline]
    #[must_use]
    pub fn anchor_dx(&self, anchor: UiAnchor) -> f32 {
        match anchor {
            UiAnchor::Left | UiAnchor::TopLeft | UiAnchor::BottomLeft => self.safe_x0 - self.core_x,
            UiAnchor::Right | UiAnchor::TopRight | UiAnchor::BottomRight => {
                self.safe_x1 - (self.core_x + self.core_w)
            }
            UiAnchor::Center | UiAnchor::TopCenter | UiAnchor::BottomCenter => 0.0,
        }
    }

    /// Horizontal pixel offset delta for a continuous anchor factor `t in [-1.0, 1.0]`
    /// (`-1.0` = `Left`, `0.0` = `Center`, `+1.0` = `Right`; always `0.0` in
    /// `Authentic4x3Pillarbox`).
    #[inline]
    #[must_use]
    pub fn anchor_dx_factor(&self, t: f32) -> f32 {
        let clamped = t.clamp(-1.0, 1.0);
        if clamped < 0.0 {
            (-clamped) * self.anchor_dx(UiAnchor::Left)
        } else {
            clamped * self.anchor_dx(UiAnchor::Right)
        }
    }

    /// Maps virtual X into viewport pixels inside the centered `4:3` core.
    #[inline]
    #[must_use]
    pub fn x(&self, vx: f32) -> f32 {
        self.core_x + vx * self.sx
    }

    /// Maps virtual X into viewport pixels anchored to `anchor` (`Left`/`Center`/`Right`).
    ///
    /// In `Authentic4x3Pillarbox`, all anchors collapse identically to `self.x(vx)`.
    #[inline]
    #[must_use]
    pub fn anchor_x(&self, anchor: UiAnchor, vx: f32) -> f32 {
        self.x(vx) + self.anchor_dx(anchor)
    }

    /// Maps virtual X into viewport pixels shifted by continuous anchor factor `t in [-1.0, 1.0]`.
    #[inline]
    #[must_use]
    pub fn anchor_x_factor(&self, t: f32, vx: f32) -> f32 {
        self.x(vx) + self.anchor_dx_factor(t)
    }

    /// Maps virtual Y into viewport pixels (applying `y_offset`).
    #[inline]
    #[must_use]
    pub fn y(&self, vy: f32) -> f32 {
        self.core_y + (vy + self.y_offset) * self.sy
    }

    /// Scales a virtual horizontal width/delta with zero offset.
    #[inline]
    #[must_use]
    pub fn w(&self, dx: f32) -> f32 {
        dx * self.sx
    }

    /// Scales a virtual vertical height/delta with zero offset.
    #[inline]
    #[must_use]
    pub fn h(&self, dy: f32) -> f32 {
        dy * self.sy
    }

    /// Unstretched horizontal font pixel aspect ratio `sx / sy` (`1.25` for `512x480`,
    /// `7/6` for `512x448`, `1.0` for `640x480`).
    #[inline]
    #[must_use]
    pub fn font_x_scale(&self) -> f32 {
        if self.sy <= 0.0 {
            1.0
        } else {
            self.sx / self.sy
        }
    }

    /// Exact inverse of `(self.x(vx), self.y(vy))` for mouse hit-testing.
    #[inline]
    #[must_use]
    pub fn window_to_virtual(&self, px: f32, py: f32) -> Option<(f32, f32)> {
        self.window_to_virtual_anchored(UiAnchor::Center, px, py)
    }

    /// Exact inverse of `(self.anchor_x(anchor, vx), self.y(vy))` for anchored hit-testing.
    #[inline]
    #[must_use]
    pub fn window_to_virtual_anchored(
        &self,
        anchor: UiAnchor,
        px: f32,
        py: f32,
    ) -> Option<(f32, f32)> {
        if self.sx <= 0.0 || self.sy <= 0.0 {
            return None;
        }
        let vx = (px - self.core_x - self.anchor_dx(anchor)) / self.sx;
        let vy = (py - self.core_y) / self.sy - self.y_offset;
        Some((vx, vy))
    }

    /// Maps a virtual `(vx, vy)` coordinate in `anchor` to integer pixel coordinates.
    #[inline]
    #[must_use]
    pub fn point_px(&self, anchor: UiAnchor, vx: f32, vy: f32) -> (usize, usize) {
        (
            self.anchor_x(anchor, vx).round().max(0.0) as usize,
            self.y(vy).round().max(0.0) as usize,
        )
    }
}

#[cfg(test)]
mod tests;
