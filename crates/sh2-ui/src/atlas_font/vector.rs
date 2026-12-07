//! Crisp infinite-resolution vector Palatino glyph rasterizer (`SH2-124`, `native-upgrade`).
//!
//! Pixel-overlap verification against retail `sh2e/font/font000.png` and embedded
//! `crates/sh2-ui/assets/font_normal.png` confirmed that Team Silent's Silent Hill 2 normal UI
//! typeface is **Palatino Regular** rendered with **120% vertical scaling** and **97% horizontal
//! scaling** (`0.97 / 1.20 = 0.8083` horizontal-to-vertical aspect ratio).
//!
//! Vector outlines from the embedded **TeX Gyre Pagella Regular** font (`font_palatino.otf`,
//! 213 KB, licensed under the permissive GUST Font License 1.0 / LPPL 1.3c — see
//! `crates/sh2-ui/assets/GUST-FONT-LICENSE.txt`) are rasterized directly via
//! `ab_glyph::PxScale { x, y }` into the same Q12 (`0..=4096`) [`CachedGlyphMask`] format as
//! [`super::AtlasFont`], preserving:
//! - 1:1 `RETAIL_FONT0_WIDTHS` advances (`sh2pc.exe @ 0x803920` / `SLUS_202.28 @ 0x002BAF48`),
//! - `Sh2TextColor` vertical two-tone gradients (`0x47eca0`),
//! - `(+1, +1)` virtual-pixel black drop shadows (`SLUS_202.28` `fontFlush` `0x001b7530` /
//!   `sh2pc.exe` `FUN_00482160`), and
//! - PS2 `512x448` horizontal pixel aspect (`x_scale`).

use super::cache::CachedGlyphMask;
use super::{CELL_H, FIRST_CHAR};
use ab_glyph::{Font, FontRef, PxScale};
use std::sync::OnceLock;

/// Embedded TeX Gyre Pagella Regular (GUST Font License 1.0 / LPPL 1.3c, 1:1 Palatino outline twin).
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

/// Cached unitless `'H'` geometry ratios for the embedded Palatino font so per-glyph cache misses
/// never re-outline `'H'`.
#[derive(Debug, Clone, Copy)]
struct PalatinoUnitMetrics {
    /// `cap_height_px / em_scale_y` for `'H'`.
    cap_height_ratio: f32,
    /// `(-bounds.min.y) / em_scale_y` for `'H'` (distance from baseline to top of `'H'`).
    cap_top_from_baseline_ratio: f32,
}

fn palatino_font() -> Option<&'static FontRef<'static>> {
    static FONT: OnceLock<Option<FontRef<'static>>> = OnceLock::new();
    FONT.get_or_init(|| FontRef::try_from_slice(EMBEDDED_PALATINO_OTF).ok())
        .as_ref()
}

/// Computes and caches unitless `'H'` cap-height and baseline-to-cap-top ratios once per process.
fn palatino_unit_metrics(font: &FontRef<'static>) -> PalatinoUnitMetrics {
    static METRICS: OnceLock<PalatinoUnitMetrics> = OnceLock::new();
    *METRICS.get_or_init(|| {
        const PROBE_EM: f32 = 200.0;
        let glyph = font.glyph_id('H').with_scale(PxScale::from(PROBE_EM));
        if let Some(outlined) = font.outline_glyph(glyph) {
            let b = outlined.px_bounds();
            let h = (b.max.y - b.min.y).max(1.0);
            PalatinoUnitMetrics {
                cap_height_ratio: h / PROBE_EM,
                cap_top_from_baseline_ratio: (-b.min.y) / PROBE_EM,
            }
        } else {
            PalatinoUnitMetrics {
                cap_height_ratio: 0.692,
                cap_top_from_baseline_ratio: 0.692,
            }
        }
    })
}

/// Windows-1252 (`0x80..=0x9F`) mapping table for Silent Hill 2's extended punctuation/European
/// glyphs in `font000.png` (matching standard Windows-1252 / Latin-1 layout).
const CP1252_EXTENDED: [Option<char>; 32] = [
    Some('\u{20AC}'), // 0x80 €
    None,             // 0x81
    Some('\u{201A}'), // 0x82 ‚
    Some('\u{0192}'), // 0x83 ƒ
    Some('\u{201E}'), // 0x84 „
    Some('\u{2026}'), // 0x85 …
    Some('\u{2020}'), // 0x86 †
    Some('\u{2021}'), // 0x87 ‡
    Some('\u{02C6}'), // 0x88 ˆ
    Some('\u{2030}'), // 0x89 ‰
    Some('\u{0160}'), // 0x8A Š
    Some('\u{2039}'), // 0x8B ‹
    Some('\u{0152}'), // 0x8C Œ
    None,             // 0x8D
    Some('\u{017D}'), // 0x8E Ž
    None,             // 0x8F
    None,             // 0x90
    Some('\u{2018}'), // 0x91 ‘
    Some('\u{2019}'), // 0x92 ’
    Some('\u{201C}'), // 0x93 “
    Some('\u{201D}'), // 0x94 ”
    Some('\u{2022}'), // 0x95 •
    Some('\u{2013}'), // 0x96 –
    Some('\u{2014}'), // 0x97 —
    Some('\u{02DC}'), // 0x98 ˜
    Some('\u{2122}'), // 0x99 ™
    Some('\u{0161}'), // 0x9A š
    Some('\u{203A}'), // 0x9B ›
    Some('\u{0153}'), // 0x9C œ
    None,             // 0x9D
    Some('\u{017E}'), // 0x9E ž
    Some('\u{0178}'), // 0x9F Ÿ
];

/// Maps a Silent Hill 2 message glyph index (`0..224`) to its Unicode character for vector lookup.
///
/// Covers ASCII (`0x20..=0x7E`), Windows-1252 extended punctuation/ligatures (`0x80..=0x9F`), and
/// Latin-1 Supplement European characters (`0xA1..=0xFF`). Unmapped control slots return `None`
/// so the caller falls back cleanly to the authentic bitmap atlas cell.
#[must_use]
pub(super) fn glyph_id_to_char(glyph_id: usize) -> Option<char> {
    let code = FIRST_CHAR + glyph_id as u32;
    match code {
        0x20..=0x7E | 0xA1..=0xFF => char::from_u32(code),
        0x80..=0x9F => CP1252_EXTENDED[(code - 0x80) as usize],
        _ => None,
    }
}

/// Rasterizes a single Silent Hill 2 glyph (`glyph_id`) using embedded TeX Gyre Pagella Regular
/// at `(px_height, x_scale)` with `120%` vertical / `97%` horizontal proportions into a Q12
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
    let unit = palatino_unit_metrics(font);
    let scale_y = (cap_h_px / unit.cap_height_ratio).max(4.0);
    let scale_x = (scale_y * PALATINO_ASPECT_RATIO * x_scale.max(0.25)).max(2.0);
    let px_scale = PxScale {
        x: scale_x,
        y: scale_y,
    };

    // Align Palatino's baseline so `'H'` top sits at `cap_top_px` inside `[0, px_height)`.
    let baseline_y = cap_top_px + unit.cap_top_from_baseline_ratio * scale_y;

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
