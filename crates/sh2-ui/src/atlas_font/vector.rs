//! Crisp infinite-resolution vector Palatino glyph rasterizer (`SH2-124`, `native-upgrade`).
//!
//! Pixel-overlap verification against retail `sh2e/font/font000.png` and embedded
//! `crates/sh2-ui/assets/font_normal.png` confirmed that Team Silent's Silent Hill 2 normal UI
//! typeface is **Palatino Regular** rendered with **120% vertical scaling** and **97% horizontal
//! scaling** (`0.97 / 1.20 = 0.8083` horizontal-to-vertical aspect ratio).
//!
//! Vector outlines from the embedded open-source Palatino twin (`URW P052-Roman.otf`, 108 KB)
//! are rasterized directly via `ab_glyph::PxScale { x, y }` into the same Q12 (`0..=4096`)
//! [`CachedGlyphMask`] format as [`super::AtlasFont`], preserving:
//! - 1:1 `RETAIL_FONT0_WIDTHS` advances (`sh2pc.exe @ 0x803920` / `SLUS_202.28 @ 0x002BAF48`),
//! - `Sh2TextColor` vertical two-tone gradients (`0x47eca0`),
//! - `(+1, +1)` virtual-pixel black drop shadows (`SLUS_202.28` `fontFlush` `0x001b7530` /
//!   `sh2pc.exe` `FUN_00482160`), and
//! - PS2 `512x448` horizontal pixel aspect (`x_scale`).

use super::cache::CachedGlyphMask;
use super::{CELL_H, FIRST_CHAR};
use ab_glyph::{Font, FontRef, PxScale, ScaleFont};
use std::sync::OnceLock;

/// Embedded URW `P052-Roman.otf` (open-source 1:1 Palatino Regular outline font, 108 KB).
const EMBEDDED_PALATINO_OTF: &[u8] = include_bytes!("../../assets/font_palatino.otf");

/// Silent Hill 2 Palatino vertical scale factor (`120%` vertical scaling).
pub(super) const PALATINO_VERTICAL_SCALE: f32 = 1.20;
/// Silent Hill 2 Palatino horizontal scale factor (`97%` horizontal scaling).
pub(super) const PALATINO_HORIZONTAL_SCALE: f32 = 0.97;
/// Effective horizontal-to-vertical aspect ratio (`97% / 120% = 0.8083333`).
pub(super) const PALATINO_ASPECT_RATIO: f32 = PALATINO_HORIZONTAL_SCALE / PALATINO_VERTICAL_SCALE;

/// Reference vertical calibration metrics extracted from the retail `font000.png` `'H'` glyph so
/// vector Palatino cap height and top alignment match the bitmap atlas 1:1 inside `CELL_H`.
#[derive(Debug, Clone, Copy)]
pub(super) struct AtlasVerticalMetrics {
    /// Fraction of `CELL_H` from the top of the cell to the top ink row of `'H'`.
    pub(super) cap_top_frac: f32,
    /// Fraction of `CELL_H` spanned by the vertical ink height of `'H'`.
    pub(super) cap_height_frac: f32,
}

impl Default for AtlasVerticalMetrics {
    fn default() -> Self {
        // Fallback ratios for a 44x64 cell if `'H'` is absent (13..49 px = 36 px cap height).
        Self {
            cap_top_frac: 13.0 / CELL_H as f32,
            cap_height_frac: 36.0 / CELL_H as f32,
        }
    }
}

fn palatino_font() -> Option<&'static FontRef<'static>> {
    static FONT: OnceLock<Option<FontRef<'static>>> = OnceLock::new();
    FONT.get_or_init(|| FontRef::try_from_slice(EMBEDDED_PALATINO_OTF).ok())
        .as_ref()
}

/// Computes the exact ratio `cap_height_px / em_scale_y` for `'H'` in the embedded Palatino font.
fn palatino_cap_height_ratio(font: &FontRef<'static>) -> f32 {
    static RATIO: OnceLock<f32> = OnceLock::new();
    *RATIO.get_or_init(|| {
        let probe_scale = PxScale::from(200.0);
        let glyph = font.glyph_id('H').with_scale(probe_scale);
        if let Some(outlined) = font.outline_glyph(glyph) {
            let b = outlined.px_bounds();
            let h = (b.max.y - b.min.y).max(1.0);
            h / 200.0
        } else {
            0.692
        }
    })
}

/// Maps a Silent Hill 2 message glyph index (`0..224`) to its Unicode character for vector lookup.
///
/// Indices `0..95` are standard ASCII (`0x20..=0x7E`); extended Latin-1 / Windows-1252 punctuation
/// and accented glyphs in `font000.png` return `None` when not directly mapped so the caller falls
/// back cleanly to the authentic bitmap atlas cell.
#[must_use]
pub(super) fn glyph_id_to_char(glyph_id: usize) -> Option<char> {
    let code = FIRST_CHAR + glyph_id as u32;
    if (0x20..=0x7E).contains(&code) {
        char::from_u32(code)
    } else {
        None
    }
}

/// Rasterizes a single Silent Hill 2 glyph (`glyph_id`) using embedded Palatino Regular at
/// `(px_height, x_scale)` with `120%` vertical / `97%` horizontal proportions into a Q12
/// (`0..=4096`) coverage mask aligned 1:1 with `font000.png`'s vertical cell metrics.
pub(super) fn rasterize_palatino_glyph_mask(
    glyph_id: usize,
    px_height: usize,
    x_scale: f32,
    metrics: AtlasVerticalMetrics,
) -> Option<CachedGlyphMask> {
    let ch = glyph_id_to_char(glyph_id)?;
    if ch == ' ' || px_height == 0 {
        return Some(CachedGlyphMask {
            width: 0,
            height: 0,
            coverage: Vec::new(),
        });
    }

    let font = palatino_font()?;
    let gid = font.glyph_id(ch);
    if gid.0 == 0 {
        return None;
    }

    let cap_h_px = (metrics.cap_height_frac * px_height as f32).max(2.0);
    let cap_top_px = metrics.cap_top_frac * px_height as f32;
    let cap_ratio = palatino_cap_height_ratio(font);
    let scale_y = (cap_h_px / cap_ratio).max(4.0);
    let scale_x = (scale_y * PALATINO_ASPECT_RATIO * x_scale.max(0.25)).max(2.0);
    let px_scale = PxScale {
        x: scale_x,
        y: scale_y,
    };

    // Align Palatino's baseline so `'H'` top sits at `cap_top_px` inside `[0, px_height)`.
    let scaled = font.as_scaled(px_scale);
    let h_top_from_baseline = font
        .outline_glyph(font.glyph_id('H').with_scale(px_scale))
        .map(|o| -o.px_bounds().min.y)
        .unwrap_or_else(|| scaled.ascent());
    let baseline_y = cap_top_px + h_top_from_baseline;

    let glyph = gid.with_scale_and_position(px_scale, ab_glyph::point(0.0, baseline_y));
    let outlined = font.outline_glyph(glyph)?;
    let bounds = outlined.px_bounds();

    let min_x = bounds.min.x.floor() as i32;
    let max_x = bounds.max.x.ceil() as i32;
    let min_y = bounds.min.y.floor() as i32;
    let w = (max_x - min_x).max(0) as usize;
    if w == 0 {
        return Some(CachedGlyphMask {
            width: 0,
            height: 0,
            coverage: Vec::new(),
        });
    }

    let mut coverage = vec![0u16; w * px_height];
    outlined.draw(|gx, gy, c| {
        let dst_x = gx as usize;
        let dst_y_i = min_y + gy as i32;
        if dst_x < w && dst_y_i >= 0 && (dst_y_i as usize) < px_height && c > 0.0 {
            let q12 = (c.clamp(0.0, 1.0) * 4096.0).round() as u16;
            if q12 > 0 {
                let idx = (dst_y_i as usize) * w + dst_x;
                coverage[idx] = coverage[idx].max(q12);
            }
        }
    });

    Some(CachedGlyphMask {
        width: w,
        height: px_height,
        coverage,
    })
}
