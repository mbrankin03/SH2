//! Runtime composition of the `CREDITS` Title Screen button sprite directly from the user's
//! own `start01e.tex` button glyphs (`SH2-256`).
//!
//! Extracts each letter (`C` from `CONTINUE`, `R` from `HARD`, `E`/`I`/`T` from `EXIT`,
//! `D` from `LOAD`, `S` from `OPTIONS`) as a smooth antialiased opacity mask, bilinearly
//! normalizes every letter (including `R` from `HARD`) to the exact same cap-height and
//! baseline, composites the smooth black letterforms, and applies a unified separable
//! Gaussian white outer glow matching `LOAD / CONTINUE / NEW GAME / OPTIONS / MOVIES / EXIT`.

use super::{AtlasRect, AuthenticButtonSprite};

/// Composes a smooth, uniform-height `CREDITS` RGBA8 button sprite from `start01e.tex`.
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

    struct GlyphSlice {
        x0: usize,
        x1: usize,
        y0: usize,
        y1: usize,
    }

    let mut slices: Vec<GlyphSlice> = Vec::with_capacity(SPEC.len());
    let mut ref_cap_h: usize = 0;
    let mut out_h: usize = 0;

    for &(sprite, expected_count, letter_idx) in &SPEC {
        let rect = scale_rect(sprite);
        let spans = segment_dark_glyph_columns(atlas_rgba, atlas_w, atlas_h, rect);
        if spans.len() != expected_count || letter_idx >= spans.len() {
            return None;
        }
        let (x0, x1) = spans[letter_idx];
        let (y0, y1) = vertical_dark_bounds(atlas_rgba, atlas_w, atlas_h, rect, x0, x1)?;
        let cap_h = y1 - y0 + 1;
        // Measure reference cap-height from main-menu buttons (`CONTINUE`, `EXIT`, `LOAD`, `OPTIONS`).
        if sprite != AuthenticButtonSprite::Hard {
            ref_cap_h = ref_cap_h.max(cap_h);
            out_h = out_h.max(rect.height);
        }
        slices.push(GlyphSlice { x0, x1, y0, y1 });
    }

    if ref_cap_h == 0 || out_h == 0 {
        return None;
    }

    // Pad horizontally and vertically for the wide `start01e.tex` white outer glow.
    let pad = (out_h / 4).max(8);
    let letter_gap = ((ref_cap_h as f32) * 0.09).round().max(2.0) as usize;
    let scaled_widths: Vec<usize> = slices
        .iter()
        .map(|g| {
            let src_w = (g.x1 - g.x0 + 1) as f32;
            let src_h = (g.y1 - g.y0 + 1) as f32;
            let scale = ref_cap_h as f32 / src_h;
            (src_w * scale).round().max(1.0) as usize
        })
        .collect();

    let total_w: usize = scaled_widths.iter().sum();
    let out_w = total_w + letter_gap * (slices.len().saturating_sub(1)) + pad * 2;
    let y_base = out_h.saturating_sub(ref_cap_h) / 2;

    // 1. Bilinearly extract smooth antialiased dark-stroke opacity mask into `core_mask`.
    let mut core_mask = vec![0.0_f32; out_w * out_h];
    let mut cursor_x = pad;

    for (g, &dst_w) in slices.iter().zip(scaled_widths.iter()) {
        let src_w = (g.x1 - g.x0 + 1) as f32;
        let src_h = (g.y1 - g.y0 + 1) as f32;
        // Include 1px anti-aliased edge fringe around each glyph without crossing into neighbors.
        let margin = 1isize;
        let x_min = (g.x0 as isize).saturating_sub(1).max(0) as f32;
        let x_max = ((g.x1 + 1).min(atlas_w - 1)) as f32;
        let y_min = (g.y0 as isize).saturating_sub(1).max(0) as f32;
        let y_max = ((g.y1 + 1).min(atlas_h - 1)) as f32;

        for dy_i in -margin..(ref_cap_h as isize + margin) {
            let py = y_base as isize + dy_i;
            if py < 0 || py as usize >= out_h {
                continue;
            }
            let sy = (g.y0 as f32 + ((dy_i as f32 + 0.5) / ref_cap_h as f32) * src_h - 0.5)
                .clamp(y_min, y_max);
            for dx_i in -margin..(dst_w as isize + margin) {
                let px = cursor_x as isize + dx_i;
                if px < 0 || px as usize >= out_w {
                    continue;
                }
                let sx = (g.x0 as f32 + ((dx_i as f32 + 0.5) / dst_w as f32) * src_w - 0.5)
                    .clamp(x_min, x_max);
                let stroke = sample_smooth_dark_stroke(atlas_rgba, atlas_w, atlas_h, sx, sy);
                let idx = (py as usize) * out_w + (px as usize);
                if stroke > core_mask[idx] {
                    core_mask[idx] = stroke;
                }
            }
        }
        cursor_x += dst_w + letter_gap;
    }

    // 2. Two-stage separable Gaussian glow calibrated to match `OPTIONS`/`MOVIES`/`EXIT`
    //    in `start01e.tex` (`p90 ~ 120`, `p98 ~ 142`, wide bright white outer halo).
    let inner_glow =
        separable_gaussian_blur(&core_mask, out_w, out_h, (out_h as f32 * 0.062).max(1.8));
    let outer_glow =
        separable_gaussian_blur(&core_mask, out_w, out_h, (out_h as f32 * 0.145).max(3.5));

    // 3. Composite solid black letterforms (`RGB = 0`) over the two-stage white glow (`RGB = 255`).
    let mut out = vec![0u8; out_w * out_h * 4];
    for i in 0..(out_w * out_h) {
        let c = core_mask[i].clamp(0.0, 1.0);
        let g = (inner_glow[i] * 3.4)
            .max(outer_glow[i] * 2.55)
            .clamp(0.0, 1.0);
        // Standard Porter-Duff `c over g`:
        let out_a = c + g * (1.0 - c);
        if out_a <= 1e-4 {
            continue;
        }
        let premul_rgb = 255.0 * g * (1.0 - c);
        let rgb = (premul_rgb / out_a).clamp(0.0, 255.0).round() as u8;
        let a = (out_a * 255.0).clamp(0.0, 255.0).round() as u8;
        let idx = i * 4;
        out[idx] = rgb;
        out[idx + 1] = rgb;
        out[idx + 2] = rgb;
        out[idx + 3] = a;
    }

    Some((out, out_w, out_h))
}

fn separable_gaussian_blur(src: &[f32], w: usize, h: usize, sigma: f32) -> Vec<f32> {
    let radius = (sigma * 2.8).ceil() as usize;
    let kernel = gaussian_kernel_1d(sigma, radius);

    let mut tmp = vec![0.0_f32; w * h];
    for y in 0..h {
        let row = y * w;
        for x in 0..w {
            let mut acc = 0.0_f32;
            for (k_idx, &kw) in kernel.iter().enumerate() {
                let ox = k_idx as isize - radius as isize;
                let sx = (x as isize + ox).clamp(0, w as isize - 1) as usize;
                acc += src[row + sx] * kw;
            }
            tmp[row + x] = acc;
        }
    }

    let mut dst = vec![0.0_f32; w * h];
    for y in 0..h {
        for x in 0..w {
            let mut acc = 0.0_f32;
            for (k_idx, &kw) in kernel.iter().enumerate() {
                let oy = k_idx as isize - radius as isize;
                let sy = (y as isize + oy).clamp(0, h as isize - 1) as usize;
                acc += tmp[sy * w + x] * kw;
            }
            dst[y * w + x] = acc;
        }
    }
    dst
}

fn gaussian_kernel_1d(sigma: f32, radius: usize) -> Vec<f32> {
    let mut k = Vec::with_capacity(radius * 2 + 1);
    let mut sum = 0.0_f32;
    let denom = 2.0 * sigma * sigma;
    for i in -(radius as isize)..=(radius as isize) {
        let v = (-(i * i) as f32 / denom).exp();
        k.push(v);
        sum += v;
    }
    for v in &mut k {
        *v /= sum;
    }
    k
}

/// Bilinearly samples a smooth `[0.0, 1.0]` dark-letter-stroke opacity from `start01e.tex`.
fn sample_smooth_dark_stroke(rgba: &[u8], w: usize, h: usize, sx: f32, sy: f32) -> f32 {
    let x0 = (sx.floor() as isize).clamp(0, w as isize - 1) as usize;
    let y0 = (sy.floor() as isize).clamp(0, h as isize - 1) as usize;
    let x1 = (x0 + 1).min(w - 1);
    let y1 = (y0 + 1).min(h - 1);
    let fx = (sx - x0 as f32).clamp(0.0, 1.0);
    let fy = (sy - y0 as f32).clamp(0.0, 1.0);

    let px_stroke = |x: usize, y: usize| -> f32 {
        let idx = (y * w + x) * 4;
        let a = rgba[idx + 3] as f32 / 255.0;
        let luma = (rgba[idx] as f32 + rgba[idx + 1] as f32 + rgba[idx + 2] as f32) / 3.0;
        // Smooth transition from white outer glow (`luma >= 185`) to bold black letter core (`luma <= 95`).
        let t = ((185.0 - luma) / (185.0 - 95.0)).clamp(0.0, 1.0);
        let smooth = t * t * (3.0 - 2.0 * t);
        a * smooth
    };

    let s00 = px_stroke(x0, y0);
    let s10 = px_stroke(x1, y0);
    let s01 = px_stroke(x0, y1);
    let s11 = px_stroke(x1, y1);
    let top = s00 + (s10 - s00) * fx;
    let bot = s01 + (s11 - s01) * fx;
    top + (bot - top) * fy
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
