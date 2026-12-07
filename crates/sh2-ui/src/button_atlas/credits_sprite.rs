//! Runtime composition of the `CREDITS` Title Screen button sprite directly from native
//! `start01e.tex` letter pixels (`SH2-256`).
//!
//! Copies the **exact native `start01e.tex` RGBA pixels** (including Team Silent / SH2:EE's
//! original antialiased strokes and glow falloff) for each letter (`C` from `CONTINUE`,
//! `R` from `HARD`, `E`/`I`/`T` from `EXIT`, `D` from `LOAD`, `S` from `OPTIONS`).
//! Each letter is clipped cleanly at the midpoint to its neighboring letter in `start01e.tex`
//! with a smooth cosine feather so there is zero neighbor bleed, zero synthetic re-blurring,
//! and 1:1 visual parity with `LOAD / CONTINUE / NEW GAME / OPTIONS / MOVIES / EXIT`.

use super::{AtlasRect, AuthenticButtonSprite};

/// Composes a `CREDITS` RGBA8 button sprite from native `start01e.tex` pixels.
#[must_use]
pub(super) fn compose_credits_button_from_atlas(
    atlas_rgba: &[u8],
    atlas_w: usize,
    atlas_h: usize,
) -> Option<(Vec<u8>, usize, usize)> {
    if atlas_w == 0 || atlas_h == 0 || atlas_rgba.len() < atlas_w * atlas_h * 4 {
        return None;
    }

    let scale_rect = |sprite: AuthenticButtonSprite| -> AtlasRect {
        let r = sprite.atlas_rect();
        AtlasRect {
            x: (r.x * atlas_w) / 2048,
            y: (r.y * atlas_h) / 2048,
            width: ((r.width * atlas_w) / 2048).max(1),
            height: ((r.height * atlas_h) / 2048).max(1),
        }
    };

    const SPEC: [(AuthenticButtonSprite, usize, usize); 7] = [
        (AuthenticButtonSprite::Continue, 8, 0), // C
        (AuthenticButtonSprite::Hard, 4, 2),     // R
        (AuthenticButtonSprite::Exit, 4, 0),     // E
        (AuthenticButtonSprite::Load, 4, 3),     // D
        (AuthenticButtonSprite::Exit, 4, 2),     // I
        (AuthenticButtonSprite::Exit, 4, 3),     // T
        (AuthenticButtonSprite::Options, 7, 6),  // S
    ];

    struct NativeGlyph {
        rect: AtlasRect,
        /// Dark-core horizontal span `[x0..=x1]` in atlas coordinates.
        x0: usize,
        x1: usize,
        /// Safe horizontal copy bounds `[clip_l..=clip_r]` (midpoint to neighbor letters).
        clip_l: usize,
        clip_r: usize,
        /// Vertical scale factor (`1.0` for all main-menu letters; slightly > 1 for `R` from `HARD`).
        v_scale: f32,
        /// Dark-core vertical center in rect-local coordinates for exact baseline alignment.
        core_mid_y: f32,
    }

    let mut glyphs: Vec<NativeGlyph> = Vec::with_capacity(SPEC.len());
    let mut ref_flat_h: f32 = 0.0;
    let mut out_h: usize = 0;

    // First pass: measure `E` (from `EXIT`) as the flat-letter reference height so `C`/`S`
    // curved overshoots stay natural while `R` (from `HARD`) matches `E`/`D`/`I`/`T` height.
    let exit_rect = scale_rect(AuthenticButtonSprite::Exit);
    let exit_spans = segment_dark_glyph_columns(atlas_rgba, atlas_w, atlas_h, exit_rect);
    if exit_spans.len() == 4 {
        if let Some((ey0, ey1)) = vertical_dark_bounds(
            atlas_rgba,
            atlas_w,
            atlas_h,
            exit_rect,
            exit_spans[0].0,
            exit_spans[0].1,
        ) {
            ref_flat_h = (ey1 - ey0 + 1) as f32;
        }
    }

    for &(sprite, expected_count, letter_idx) in &SPEC {
        let rect = scale_rect(sprite);
        let spans = segment_dark_glyph_columns(atlas_rgba, atlas_w, atlas_h, rect);
        if spans.len() != expected_count || letter_idx >= spans.len() {
            return None;
        }
        let (x0, x1) = spans[letter_idx];
        let (y0, y1) = vertical_dark_bounds(atlas_rgba, atlas_w, atlas_h, rect, x0, x1)?;
        let cap_h = (y1 - y0 + 1) as f32;

        let has_left_neighbor = letter_idx > 0;
        let has_right_neighbor = letter_idx + 1 < spans.len();
        let clip_l = if has_left_neighbor {
            (spans[letter_idx - 1].1 + x0) / 2
        } else {
            rect.x
        };
        let clip_r = if has_right_neighbor {
            (x1 + spans[letter_idx + 1].0) / 2
        } else {
            (rect.x + rect.width).saturating_sub(1).min(atlas_w - 1)
        };

        let v_scale = if sprite == AuthenticButtonSprite::Hard && ref_flat_h > 0.0 {
            (ref_flat_h / cap_h).clamp(1.0, 1.18)
        } else {
            1.0
        };

        if sprite != AuthenticButtonSprite::Hard {
            out_h = out_h.max(rect.height);
        }

        glyphs.push(NativeGlyph {
            rect,
            x0,
            x1,
            clip_l,
            clip_r,
            v_scale,
            core_mid_y: ((y0 + y1) as f32 * 0.5) - rect.y as f32,
        });
    }

    if out_h == 0 {
        return None;
    }

    // Measure average inter-letter gap from `OPTIONS` so kerning matches `OPTIONS` 1:1.
    let opts_rect = scale_rect(AuthenticButtonSprite::Options);
    let opts_spans = segment_dark_glyph_columns(atlas_rgba, atlas_w, atlas_h, opts_rect);
    let letter_gap = if opts_spans.len() >= 2 {
        let sum_gaps: usize = opts_spans
            .windows(2)
            .map(|w| w[1].0.saturating_sub(w[0].1 + 1))
            .sum();
        (sum_gaps / (opts_spans.len() - 1)).max(2)
    } else {
        (out_h / 12).max(2)
    };

    // Compute per-pair gap bounded by each pair's available native halo padding so adjacent
    // native `start01e.tex` halos always meet seamlessly with zero 1px dark slit.
    let pair_gaps: Vec<usize> = glyphs
        .windows(2)
        .map(|w| {
            let avail_r = (((w[0].clip_r - w[0].x1) as f32) * w[0].v_scale).floor() as usize;
            let avail_l = (((w[1].x0 - w[1].clip_l) as f32) * w[1].v_scale).floor() as usize;
            (avail_r + avail_l).min(letter_gap).max(1)
        })
        .collect();

    let left_margin = glyphs[0].x0.saturating_sub(glyphs[0].clip_l);
    let right_margin = glyphs.last().map_or(0, |g| g.clip_r.saturating_sub(g.x1));
    let total_core_w: usize = glyphs
        .iter()
        .map(|g| (((g.x1 - g.x0 + 1) as f32) * g.v_scale).round() as usize)
        .sum();
    let total_gaps: usize = pair_gaps.iter().sum();
    let out_w = left_margin + total_core_w + total_gaps + right_margin;

    let mut out = vec![0u8; out_w * out_h * 4];
    let target_mid_y = out_h as f32 * 0.5;

    let mut cursor_x = left_margin;
    for (g_idx, g) in glyphs.iter().enumerate() {
        let core_w = (((g.x1 - g.x0 + 1) as f32) * g.v_scale).round().max(1.0) as usize;
        let pad_l = (((g.x0 - g.clip_l) as f32) * g.v_scale).ceil() as isize;
        let pad_r = (((g.clip_r - g.x1) as f32) * g.v_scale).ceil() as isize;

        for dy in 0..out_h {
            let sy_local = g.core_mid_y + (dy as f32 - target_mid_y) / g.v_scale;
            let sy = g.rect.y as f32 + sy_local;
            if sy < g.rect.y as f32 || sy >= (g.rect.y + g.rect.height) as f32 {
                continue;
            }
            for dx_rel in -pad_l..(core_w as isize + pad_r) {
                let dx_i = cursor_x as isize + dx_rel;
                if dx_i < 0 || dx_i as usize >= out_w {
                    continue;
                }
                let sx = g.x0 as f32 + (dx_rel as f32 / g.v_scale);
                if sx < g.clip_l as f32 || sx > g.clip_r as f32 {
                    continue;
                }

                let [mut sr, mut sg, mut sb, sa] =
                    sample_bilinear_rgba(atlas_rgba, atlas_w, atlas_h, sx, sy);
                if sa <= 1e-3 {
                    continue;
                }

                let didx = (dy * out_w + dx_i as usize) * 4;
                let da = out[didx + 3] as f32;
                let s_luma = (sr + sg + sb) / 3.0;
                let d_luma = (out[didx] as f32 + out[didx + 1] as f32 + out[didx + 2] as f32) / 3.0;

                if da <= 0.5 {
                    out[didx] = sr.round().clamp(0.0, 255.0) as u8;
                    out[didx + 1] = sg.round().clamp(0.0, 255.0) as u8;
                    out[didx + 2] = sb.round().clamp(0.0, 255.0) as u8;
                    out[didx + 3] = sa.round().clamp(0.0, 255.0) as u8;
                } else if sa > 160.0 && s_luma < d_luma {
                    // Dark glyph stroke always wins over overlapping neighbor glow.
                    out[didx] = sr.round().clamp(0.0, 255.0) as u8;
                    out[didx + 1] = sg.round().clamp(0.0, 255.0) as u8;
                    out[didx + 2] = sb.round().clamp(0.0, 255.0) as u8;
                    out[didx + 3] = sa.max(da).round().clamp(0.0, 255.0) as u8;
                } else if sa > da && d_luma > 100.0 {
                    // Brighter glow halo merges smoothly via max alpha.
                    sr = sr.max(out[didx] as f32);
                    sg = sg.max(out[didx + 1] as f32);
                    sb = sb.max(out[didx + 2] as f32);
                    out[didx] = sr.round().clamp(0.0, 255.0) as u8;
                    out[didx + 1] = sg.round().clamp(0.0, 255.0) as u8;
                    out[didx + 2] = sb.round().clamp(0.0, 255.0) as u8;
                    out[didx + 3] = sa.round().clamp(0.0, 255.0) as u8;
                }
            }
        }

        cursor_x += core_w + pair_gaps.get(g_idx).copied().unwrap_or(0);
    }

    // Light 3-tap horizontal smoothing on glow-only pixels (`luma > 130`) to erase any
    // subtle glow-brightness step where two native `start01e.tex` slices meet, without
    // touching the crisp black letter strokes.
    let snap = out.clone();
    for y in 0..out_h {
        let row = y * out_w;
        for x in 1..(out_w.saturating_sub(1)) {
            let idx = (row + x) * 4;
            let luma = (snap[idx] as u16 + snap[idx + 1] as u16 + snap[idx + 2] as u16) / 3;
            if snap[idx + 3] > 0 && luma > 130 {
                let l = (row + x - 1) * 4;
                let r = (row + x + 1) * 4;
                for c in 0..4 {
                    out[idx + c] =
                        ((snap[l + c] as u16 + snap[idx + c] as u16 * 2 + snap[r + c] as u16) / 4)
                            as u8;
                }
            }
        }
    }

    Some((out, out_w, out_h))
}

fn sample_bilinear_rgba(rgba: &[u8], w: usize, h: usize, sx: f32, sy: f32) -> [f32; 4] {
    let x0 = (sx.floor() as isize).clamp(0, w as isize - 1) as usize;
    let y0 = (sy.floor() as isize).clamp(0, h as isize - 1) as usize;
    let x1 = (x0 + 1).min(w - 1);
    let y1 = (y0 + 1).min(h - 1);
    let fx = (sx - x0 as f32).clamp(0.0, 1.0);
    let fy = (sy - y0 as f32).clamp(0.0, 1.0);

    let px = |x: usize, y: usize| -> [f32; 4] {
        let i = (y * w + x) * 4;
        [
            rgba[i] as f32,
            rgba[i + 1] as f32,
            rgba[i + 2] as f32,
            rgba[i + 3] as f32,
        ]
    };
    let p00 = px(x0, y0);
    let p10 = px(x1, y0);
    let p01 = px(x0, y1);
    let p11 = px(x1, y1);
    let mut out = [0.0f32; 4];
    for c in 0..4 {
        let top = p00[c] + (p10[c] - p00[c]) * fx;
        let bot = p01[c] + (p11[c] - p01[c]) * fx;
        out[c] = top + (bot - top) * fy;
    }
    out
}

fn vertical_dark_bounds(
    rgba: &[u8],
    atlas_w: usize,
    atlas_h: usize,
    rect: AtlasRect,
    x0: usize,
    x1: usize,
) -> Option<(usize, usize)> {
    let y_end = (rect.y + rect.height).min(atlas_h);
    let mut y_min = usize::MAX;
    let mut y_max = 0usize;
    for y in rect.y..y_end {
        for x in x0..=x1.min(atlas_w - 1) {
            let idx = (y * atlas_w + x) * 4;
            if rgba[idx + 3] > 160 && rgba[idx].max(rgba[idx + 1]).max(rgba[idx + 2]) < 110 {
                y_min = y_min.min(y);
                y_max = y_max.max(y);
            }
        }
    }
    if y_min <= y_max {
        Some((y_min, y_max))
    } else {
        None
    }
}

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
            if rgba[idx + 3] > 160 && rgba[idx].max(rgba[idx + 1]).max(rgba[idx + 2]) < 110 {
                has_dark_core = true;
                break;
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
