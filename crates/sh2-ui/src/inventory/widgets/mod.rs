//! 1:1 PS2 `Item/otn_itemmain.c` Inventory Visual Primitives (`SLUS_202.28` & `sh2pc.exe`).
//!
//! Every coordinate, color, taper, and animation rate in this module is extracted directly from
//! `SLUS_202.28` `Item/otn_itemmain.c` (`docs/decomp/slus/Item/otn_itemmain.c`) and cross-checked
//! against retail PC `sh2pc.exe` (`docs/decomp/sh2pc/sh2pc_00460000.c` & `sh2pc_00470000.c`).
//!
//! # Coordinate System
//! PS2 `otn_itemmain.c` emits GS primitives in centered `512x448` coordinates (`x in -256..+256`,
//! `y in -224..+224`). Converting to top-left `512x448` logical pixels adds `(+256.0, +224.0)`.

use crate::font::TextRasterizer;
use crate::inventory::health_ecg::STATUS_SNAPSHOT_W_512;
use crate::layout::{UiAnchor, UiAspectLayoutMode, UiViewport};

/// Native PS2 2D UI framebuffer width (`SLUS_202.28` `font_print` `0x001d4c00` & `sh2pc.exe` `FUN_004707b0:525`).
pub const PS2_UI_WIDTH: f32 = 512.0;
/// Native PS2 2D UI active height (`SLUS_202.28` `font_print` `0x001d4c00`).
pub const PS2_UI_HEIGHT: f32 = 448.0;
/// Retail PC `sh2pc.exe` 4:3 UI vertical projection height (`FUN_004707b0:526`: `0.0020833334 = 1.0 / 480.0`,
/// `look_hp` `sh2pc_00460000.c:7525`: `0.5 - 0.36458334 = 65/480 = (49 + 16)/480`).
pub const PC_UI_HEIGHT: f32 = 480.0;
/// Top/bottom overscan margin `(480 - 448) / 2 = 16.0` px when mapping centered `512x448` coordinates
/// into retail PC `512x480` space.
pub const PC_UI_Y_OFFSET: f32 = 16.0;
/// Half of `PS2_UI_WIDTH` (`256.0`) for centered-to-top-left PS2 conversion.
pub const PS2_CENTER_X: f32 = 256.0;
/// Half of `PS2_UI_HEIGHT` (`224.0`) for centered-to-top-left PS2 conversion.
pub const PS2_CENTER_Y: f32 = 224.0;

/// Authentic PS2 `lookline` electric-blue RGB (`0x00f06030` at `SLUS_202.28` `0x001d6d2c`).
pub const SH2_BLUE_LINE_RGB: [u8; 3] = [48, 96, 240];

/// Base cyan-blue intensity `scolor` in `SLUS_202.28` (`0x003400d0` = `60` = `0x3c`),
/// used by `sprite` (`0x001d8890`).
pub const SPRITE_SCOLOR: i32 = 60;
/// Number of vertical glow layers in `sprite` (`0x001d8890`) and `look_command` (`0x001d8f50`).
pub const GLOW_BAR_LAYERS: usize = 6;
/// Column bar X origins in `512x448` space (`sprite` `0x001d8c80..0x001d8c84`: `-230 + 256 + col * 160`).
pub const SPRITE_BAR_X0: [f32; 3] = [26.0, 186.0, 346.0];
/// Column bar width in `512x448` space (`sprite` `0x001d8c84..0x001d8d58`: `-90 - (-230) = 140`).
pub const SPRITE_BAR_WIDTH: f32 = STATUS_SNAPSHOT_W_512;
/// Top row bar center Y in `512x448` space (`sprite` `0x001d8ce8..0x001d8cf4`: `224 - 189 = 35`).
pub const SPRITE_TOP_BAR_CY: f32 = 35.0;
/// Bottom row bar center Y in `512x448` space (`sprite` `0x001d8ce8..0x001d8cf4`: `224 + 189 = 413`).
pub const SPRITE_BOT_BAR_CY: f32 = 413.0;

/// Maximum fade intensity `_DAT_0116e3d8` for `look_command` (`itemmainmain` `0x001ce508`, `0x28 = 40`).
pub const LOOK_COMMAND_MAX_GLOW: f32 = 40.0;
/// Per-30Hz-frame fade step for `look_command` (`itemmainmain` `0x001ce4ec`, `±6`).
pub const LOOK_COMMAND_GLOW_STEP: f32 = 6.0;
/// Command highlight row vertical pitch in `512x448` space (`look_command` `0x001d91a0`, `26.0`).
pub const LOOK_COMMAND_ROW_PITCH: f32 = 26.0;
/// Command highlight left X in `512x448` space (`look_command` `0x001d9188`: `90.0 + 256.0 = 346.0`).
pub const LOOK_COMMAND_X0: f32 = 346.0;
/// Command highlight right X in `512x448` space (`look_command` `0x001d9254`: `230.0 + 256.0 = 486.0`).
pub const LOOK_COMMAND_X1: f32 = 486.0;

/// Maximum fade `_DAT_0116e618` for `item_allay` arrows (`itemmainmain` `0x001ce578`, `32.0`).
pub const ITEM_ALLAY_MAX_FADE: f32 = 32.0;
/// Per-30Hz-frame fade step for `item_allay` (`itemmainmain` `0x001ce558`, `±4.0`).
pub const ITEM_ALLAY_FADE_STEP: f32 = 4.0;
/// Brightness triangle-wave wrap threshold (`item_allay` `0x001d7648`, `0x15e = 350`).
pub const ITEM_ALLAY_PULSE_MAX: f32 = 350.0;
/// Brightness triangle-wave reset floor (`item_allay` `0x001d7658`, `0x32 = 50`).
pub const ITEM_ALLAY_PULSE_MIN: f32 = 50.0;
/// Brightness triangle-wave peak (`item_allay` `0x001d7668`, `199`).
pub const ITEM_ALLAY_PULSE_PEAK: f32 = 199.0;
/// Brightness triangle-wave advance rate (`item_allay` `0x001d7688`: `6.0 * 30.0 = 180.0 / s`).
pub const ITEM_ALLAY_PULSE_RATE: f32 = 180.0;
/// Outline RGB for `item_allay` chevrons (`item_allay` `0x001d7a98`, `0x808080`).
pub const ITEM_ALLAY_OUTLINE_RGB: [u8; 3] = [0x80, 0x80, 0x80];

/// `stock_line` (`0x001da170`) bar color `0xffa0a0a0` (`RGBA(160, 160, 160, 255)`).
pub const STOCK_LINE_RGBA: [u8; 4] = [0xa0, 0xa0, 0xa0, 0xff];
/// `stock_line` width parameter for 1-digit numbers (`font_print` `0x001d6754`, `0x1f = 31`).
pub const STOCK_LINE_WIDTH_1DIGIT: f32 = 31.0;
/// `stock_line` width parameter for 2-digit numbers (`font_print` `0x001d6784`, `0x2d = 45`).
pub const STOCK_LINE_WIDTH_2DIGIT: f32 = 45.0;
/// `stock_line` width parameter for 3-digit numbers (`font_print` `0x001d67a8`, `0x3b = 59`).
pub const STOCK_LINE_WIDTH_3DIGIT: f32 = 59.0;
/// `stock_line` width parameter for Flashlight/Radio `"ON"`/`"OFF"` badge (`font_print` `0x001d681c`, `0x32 = 50`).
pub const STOCK_LINE_WIDTH_ON_OFF: f32 = 50.0;

/// `look_combine` (`0x001da490`) slot fill RGB on PS2 (`0x103010` = `RGB(16, 48, 16)`).
/// Note: retail PC `sh2pc.exe` (`0x004700c0`) brightens this slightly to `0x204020` (`RGB(32, 64, 32)`).
pub const LOOK_COMBINE_FILL_RGB_PS2: [u8; 3] = [0x10, 0x30, 0x10];
/// `look_combine` (`0x001da490` / `sh2pc 0x004700c0`) slot border RGB (`0x408040` = `RGB(64, 128, 64)`).
pub const LOOK_COMBINE_BORDER_RGB: [u8; 3] = [0x40, 0x80, 0x40];
/// `look_combine` (`0x001da490`) icon scale (`0x3ecccccd = 0.4`).
pub const LOOK_COMBINE_ICON_SCALE: f32 = 0.4;
/// `look_combine` (`0x001da490`) fade rate (`4.0 / s`, `_DAT_0116e64c`).
pub const LOOK_COMBINE_FADE_RATE: f32 = 4.0;

/// `look_volume` (`0x001d9480`) total number of Radio volume bars (`0x10 = 16`, levels `0..=15`).
pub const RADIO_VOLUME_BARS: usize = 16;
/// `look_volume` (`0x001d9480`) active bar RGB (`0x2000b000` -> `RGB(0, 176, 0)`, PS2 `PRIM = 6`).
pub const RADIO_VOLUME_ACTIVE_RGB: [u8; 3] = [0x00, 0xb0, 0x00];
/// `look_volume` (`0x001d9480`) inactive bar RGB (`0x20003000` -> `RGB(0, 48, 0)`, PS2 `PRIM = 6`).
pub const RADIO_VOLUME_INACTIVE_RGB: [u8; 3] = [0x00, 0x30, 0x00];

/// Full-texture `512x448` PS2 UI coordinate transform backed by [`UiViewport`] (`SH2-512`).
///
/// In [`UiAspectLayoutMode::Authentic4x3Pillarbox`], all anchors collapse identically onto the
/// centered `4:3` core canvas (`anchor_dx == 0.0`), guaranteeing 1:1 bit-exact alignment with
/// `HealthEcgState::snapshot_viewport_rect`. In [`UiAspectLayoutMode::ResponsiveWidescreen`],
/// edge-anchored columns shift outward to `safe_x0` / `safe_x1` without stretching glyphs or
/// sprites.
#[derive(Clone, Copy)]
pub struct Ps2Canvas {
    pub tex_w: f32,
    pub tex_h: f32,
    pub sx: f32,
    pub sy: f32,
    pub layout: UiViewport,
}

impl Ps2Canvas {
    /// Builds a strict `4:3` pillarboxed [`Ps2Canvas`] for texture size `(w, h)`.
    pub fn from_viewport(w: usize, h: usize) -> Self {
        Self::from_viewport_with_mode(w, h, UiAspectLayoutMode::Authentic4x3Pillarbox)
    }

    /// Builds a [`Ps2Canvas`] honoring `mode` (`Authentic4x3Pillarbox` vs `ResponsiveWidescreen`).
    ///
    /// In [`UiAspectLayoutMode::Authentic4x3Pillarbox`], maps `512x480` directly across the full
    /// rasterizer texture (`core_x = 0, core_y = 0, core_w = w, core_h = h`) because `sh2-app`
    /// renders onto the dedicated 4:3 `inventory_rasterizer` and standalone tests pass arbitrary
    /// buffers such as `(512, 448)`. In [`UiAspectLayoutMode::ResponsiveWidescreen`], derives
    /// unstretched `4:3` scaling and widescreen safe anchors from [`UiViewport::ps2_512x480`].
    pub fn from_viewport_with_mode(w: usize, h: usize, mode: UiAspectLayoutMode) -> Self {
        let wf = w.max(1) as f32;
        let hf = h.max(1) as f32;
        let layout = if mode.is_responsive_widescreen() {
            UiViewport::ps2_512x480(wf, hf, mode)
        } else {
            UiViewport {
                viewport_w: wf,
                viewport_h: hf,
                mode,
                virt_w: PS2_UI_WIDTH,
                virt_h: PC_UI_HEIGHT,
                y_offset: PC_UI_Y_OFFSET,
                core_x: 0.0,
                core_y: 0.0,
                core_w: wf,
                core_h: hf,
                safe_x0: 0.0,
                safe_x1: wf,
                sx: wf / PS2_UI_WIDTH,
                sy: hf / PC_UI_HEIGHT,
            }
        };
        Self {
            tex_w: layout.core_w,
            tex_h: layout.core_h,
            sx: layout.sx,
            sy: layout.sy,
            layout,
        }
    }

    pub fn x(&self, px: f32) -> f32 {
        self.layout.x(px)
    }

    /// Maps a `512x448` X coordinate anchored to `anchor` (`Left` / `Center` / `Right`).
    pub fn anchor_x(&self, anchor: UiAnchor, px: f32) -> f32 {
        self.layout.anchor_x(anchor, px)
    }

    /// Maps a `512x448` X coordinate anchored to `anchor` to an integer pixel coordinate.
    pub fn anchor_xi(&self, anchor: UiAnchor, px: f32) -> usize {
        self.anchor_x(anchor, px).round().max(0.0) as usize
    }

    /// Maps a `512x448` top-left Y coordinate into retail PC `512x480` space (`(py + 16) * (h / 480)`),
    /// matching `sh2pc.exe` `FUN_004707b0:526` (`1/480 = 0.0020833334`) and `look_hp` (`65/480`).
    pub fn y(&self, py: f32) -> f32 {
        self.layout.y(py)
    }

    pub fn xi(&self, px: f32) -> usize {
        self.x(px).round().max(0.0) as usize
    }

    pub fn yi(&self, py: f32) -> usize {
        self.y(py).round().max(0.0) as usize
    }

    /// Converts a centered PS2 coordinate `(cx, cy)` (`-256..+256`, `-224..+224`) to texture pixels.
    pub fn centered(&self, cx: f32, cy: f32) -> (f32, f32) {
        (self.x(cx + PS2_CENTER_X), self.y(cy + PS2_CENTER_Y))
    }

    /// Converts a desired physical-square height (in texture pixels) and `aspect` (`w / h`) into
    /// unstretched pixel width matching the `4:3` core canvas aspect ratio.
    pub fn width_for_height(&self, height_px: f32, aspect: f32) -> f32 {
        (height_px / self.tex_h.max(1.0)) * (aspect * 0.75) * self.tex_w
    }
}

/// Exact 1:1 port of `SLUS_202.28` `move_near` (`0x001d34e0`, `Item/otn_itemmain.c`).
///
/// Advances `current` toward `target` using proportional easing `((target - current) / div)`
/// plus a constant minimum floor `speed`, scaled to 30 Hz PS2 ticks (`dt * 30.0`), and clamps
/// to `target` on overshoot.
pub fn move_near(div: f32, speed: f32, current: f32, target: f32, dt: f32) -> f32 {
    let ticks = dt * 30.0;
    if current < target {
        let next = current + ((target - current) / div) * ticks + speed * ticks;
        if next >= target {
            target
        } else {
            next
        }
    } else if current > target {
        let next = current - ((current - target) / div) * ticks - speed * ticks;
        if next <= target {
            target
        } else {
            next
        }
    } else {
        target
    }
}

/// Computes the `item_allay` (`0x001d7640`) brightness triangle-wave (`50..=199`) from `phase`.
pub fn item_allay_brightness(phase: f32) -> u8 {
    let v = if phase > ITEM_ALLAY_PULSE_PEAK {
        400.0 - phase
    } else {
        phase
    };
    v.round().clamp(0.0, 255.0) as u8
}

/// Helper to draw a line segment between two floating-point texture coordinates.
#[inline]
pub(super) fn draw_segment(
    rasterizer: &mut TextRasterizer,
    a: (f32, f32),
    b: (f32, f32),
    thickness: usize,
    color: [u8; 4],
) {
    rasterizer.draw_line(
        a.0.round() as i32,
        a.1.round() as i32,
        b.0.round() as i32,
        b.1.round() as i32,
        thickness,
        color,
    );
}

mod draw;
pub use draw::*;

#[cfg(test)]
mod tests;
