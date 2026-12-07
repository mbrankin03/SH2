//! Runtime composition of the `CREDITS` Title Screen button sprite directly from the user's
//! own `start01e.tex` button glyphs (`SH2-256`).
//!
//! Extracts the individual letter slices (`C` from `CONTINUE`, `R` from `HARD`, `E`/`I`/`T`
//! from `EXIT`, `D` from `LOAD`, `S` from `OPTIONS`) by scanning dark glyph cores inside the
//! loaded `start01e.tex` RGBA8 buffer and composites them with seamless outer-glow merging.
//! This guarantees 1:1 visual parity with `LOAD / CONTINUE / NEW GAME / OPTIONS / MOVIES / EXIT`
//! at both 2048×2048 (SH2:EE) and 512×512 (Vanilla) atlas resolutions with zero bundled assets.

use super::{AtlasRect, AuthenticButtonSprite};

/// Composes a `CREDITS` RGBA8 button sprite from the loaded `start01e.tex` atlas buffer.
///
/// Returns `(rgba, width, height)` in the atlas's native pixel scale, or `None` if the atlas
/// does not contain the expected button rects.
#[must_use]
pub(super) fn compose_credits_button_from_atlas(
    atlas_rgba: &[u8],
    atlas_w: usize,
    atlas_h: usize,
) -> Option<(Vec<u8>, usize, usize)> {
    if atlas_w == 0 || atlas_h == 0 || atlas_rgba.len() < atlas_w * atlas_h * 4 {
        return None;
    }

    // Scale 2048-space `AtlasRect`s down proportionally when a 512×512 vanilla atlas is loaded.
    let scale_rect = |sprite: AuthenticButtonSprite| -> AtlasRect {
        let r = sprite.atlas_rect();
        AtlasRect {
            x: (r.x * atlas_w) / 2048,
            y: (r.y * atlas_h) / 2048,
            width: ((r.width * atlas_w) / 2048).max(1),
            height: ((r.height * atlas_h) / 2048).max(1),
        }
    };

    // `(source_button, expected_letter_count, letter_index)` spelling `C R E D I T S`.
    const SPEC: [(AuthenticButtonSprite, usize, usize); 7] = [
        (AuthenticButtonSprite::Continue, 8, 0), // C
        (AuthenticButtonSprite::Hard, 4, 2),     // R
        (AuthenticButtonSprite::Exit, 4, 0),     // E
        (AuthenticButtonSprite::Load, 4, 3),     // D
        (AuthenticButtonSprite::Exit, 4, 2),     // I
        (AuthenticButtonSprite::Exit, 4, 3),     // T
        (AuthenticButtonSprite::Options, 7, 6),  // S
    ];

    let mut glyphs: Vec<(AtlasRect, usize, usize)> = Vec::with_capacity(SPEC.len());
    let mut out_h: usize = 0;

    for &(sprite, expected_count, letter_idx) in &SPEC {
        let rect = scale_rect(sprite);
        let spans = segment_dark_glyph_columns(atlas_rgba, atlas_w, atlas_h, rect);
        if spans.len() != expected_count || letter_idx >= spans.len() {
            return None;
        }
        let (x0, x1) = spans[letter_idx];
        out_h = out_h.max(rect.height);
        glyphs.push((rect, x0, x1));
    }

    if out_h == 0 {
        return None;
    }

    let halo_pad = (out_h / 6).max(4);
    let letter_gap = (out_h / 11).max(2);
    let total_core_w: usize = glyphs.iter().map(|(_, x0, x1)| x1 - x0 + 1).sum();
    let out_w = total_core_w + letter_gap * (glyphs.len().saturating_sub(1)) + halo_pad * 2;
    let mut out = vec![0u8; out_w * out_h * 4];

    let mut cursor_x = halo_pad;
    for (rect, x0, x1) in glyphs {
        let core_w = x1 - x0 + 1;
        let src_x_start = x0.saturating_sub(halo_pad).max(rect.x);
        let src_x_end = (x1 + halo_pad)
            .min(rect.x + rect.width - 1)
            .min(atlas_w - 1);
        let y_off = out_h.saturating_sub(rect.height) / 2;

        for sy in 0..rect.height {
            let ay = rect.y + sy;
            if ay >= atlas_h {
                continue;
            }
            let dy = y_off + sy;
            for ax in src_x_start..=src_x_end {
                let rel_x = ax as isize - x0 as isize;
                let dx_i = cursor_x as isize + rel_x;
                if dx_i < 0 || dx_i as usize >= out_w {
                    continue;
                }
                let dx = dx_i as usize;
                let sidx = (ay * atlas_w + ax) * 4;
                let didx = (dy * out_w + dx) * 4;

                let sr = atlas_rgba[sidx];
                let sg = atlas_rgba[sidx + 1];
                let sb = atlas_rgba[sidx + 2];
                let sa = atlas_rgba[sidx + 3];
                if sa == 0 {
                    continue;
                }

                let dr = out[didx];
                let dg = out[didx + 1];
                let db = out[didx + 2];
                let da = out[didx + 3];

                // Seamless outer-glow merge: only copy dark glyph strokes inside the letter's
                // own `[x0..=x1]` core so adjacent letters' strokes in `start01e.tex` never bleed in.
                let s_luma = (sr as u16 + sg as u16 + sb as u16) / 3;
                let in_core = ax >= x0 && ax <= x1;
                if !in_core && s_luma < 150 {
                    continue;
                }
                let d_luma = (dr as u16 + dg as u16 + db as u16) / 3;
                if da == 0 || (in_core && sa >= 140 && s_luma < d_luma) {
                    out[didx] = sr;
                    out[didx + 1] = sg;
                    out[didx + 2] = sb;
                    out[didx + 3] = sa.max(da);
                } else if sa > da {
                    out[didx] =
                        ((sr as u16 * sa as u16 + dr as u16 * (255 - sa as u16)) / 255) as u8;
                    out[didx + 1] =
                        ((sg as u16 * sa as u16 + dg as u16 * (255 - sa as u16)) / 255) as u8;
                    out[didx + 2] =
                        ((sb as u16 * sa as u16 + db as u16 * (255 - sa as u16)) / 255) as u8;
                    out[didx + 3] = sa;
                }
            }
        }
        cursor_x += core_w + letter_gap;
    }

    Some((out, out_w, out_h))
}

/// Scans horizontal columns inside `rect` for dark glyph strokes (`alpha > 160 && max_rgb < 110`)
/// and returns contiguous `[x_start, x_end]` spans in atlas coordinates.
fn segment_dark_glyph_columns(
    rgba: &[u8],
    atlas_w: usize,
    atlas_h: usize,
    rect: AtlasRect,
) -> Vec<(usize, usize)> {
    let x_end = (rect.x + rect.width).min(atlas_w);
    let y_end = (rect.y + rect.height).min(atlas_h);
    let mut spans = Vec::new();
    let mut in_span: Option<usize> = None;

    for x in rect.x..x_end {
        let mut has_dark_core = false;
        for y in rect.y..y_end {
            let idx = (y * atlas_w + x) * 4;
            let a = rgba[idx + 3];
            if a > 160 {
                let max_rgb = rgba[idx].max(rgba[idx + 1]).max(rgba[idx + 2]);
                if max_rgb < 110 {
                    has_dark_core = true;
                    break;
                }
            }
        }
        match (in_span, has_dark_core) {
            (None, true) => in_span = Some(x),
            (Some(start), false) => {
                spans.push((start, x - 1));
                in_span = None;
            }
            _ => {}
        }
    }
    if let Some(start) = in_span {
        spans.push((start, x_end.saturating_sub(1)));
    }
    spans
}
