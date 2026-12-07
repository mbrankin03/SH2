//! Runtime composition of the `CREDITS` Title Screen button sprite (`SH2-256`).
//!
//! Combines the best of both worlds:
//! 1. Extracts each letter's **exact 1:1 native `start01e.tex` black letterform** (`C` from
//!    `CONTINUE`, `R` from `HARD` scaled to `E`'s flat cap-height, `E`/`I`/`T` from `EXIT`,
//!    `D` from `LOAD`, `S` from `OPTIONS`) at native scale and baseline alignment (zero
//!    overshoot distortion, zero halo slicing).
//! 2. Generates **one unified, seamless separable Gaussian outer glow** across the entire
//!    `CREDITS` mask calibrated to match `OPTIONS` (`p90 ~ 122`, `p98 ~ 142`) with zero
//!    vertical slice seams or cutoffs.

use super::{AtlasRect, AuthenticButtonSprite};

/// Composes a seamless, 1:1-proportioned `CREDITS` RGBA8 button sprite from `start01e.tex`.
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
        x0: usize,
        x1: usize,
        v_scale: f32,
        core_mid_y: f32,
    }

    let exit_rect = scale_rect(AuthenticButtonSprite::Exit);
    let exit_spans = segment_dark_glyph_columns(atlas_rgba, atlas_w, atlas_h, exit_rect);
    let ref_flat_h = if exit_spans.len() == 4 {
        vertical_dark_bounds(
            atlas_rgba,
            atlas_w,
            atlas_h,
            exit_rect,
            exit_spans[0].0,
            exit_spans[0].1,
        )
        .map_or(0.0, |(ey0, ey1)| (ey1 - ey0 + 1) as f32)
    } else {
        0.0
    };

    let mut glyphs: Vec<NativeGlyph> = Vec::with_capacity(SPEC.len());
    let mut out_h: usize = 0;

    for &(sprite, expected_count, letter_idx) in &SPEC {
        let rect = scale_rect(sprite);
        let spans = segment_dark_glyph_columns(atlas_rgba, atlas_w, atlas_h, rect);
        if spans.len() != expected_count || letter_idx >= spans.len() {
            return None;
        }
        let (x0, x1) = spans[letter_idx];
        let (y0, y1) = vertical_dark_bounds(atlas_rgba, atlas_w, atlas_h, rect, x0, x1)?;
        let cap_h = (y1 - y0 + 1) as f32;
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
            v_scale,
            core_mid_y: ((y0 + y1) as f32 * 0.5) - rect.y as f32,
        });
    }

    if out_h == 0 {
        return None;
    }

    // Measure native inter-letter gap from `OPTIONS` so kerning matches `OPTIONS` 1:1.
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

    let pad = (out_h / 4).max(8);
    let total_core_w: usize = glyphs
        .iter()
        .map(|g| (((g.x1 - g.x0 + 1) as f32) * g.v_scale).round() as usize)
        .sum();
    let out_w = pad * 2 + total_core_w + letter_gap * (glyphs.len().saturating_sub(1));

    // 1. Place each letter's smooth native black stroke mask + native 3D bevel RGB at 1:1 scale.
    let mut core_mask = vec![0.0_f32; out_w * out_h];
    let mut core_rgb = vec![[0.0_f32; 3]; out_w * out_h];
    let target_mid_y = out_h as f32 * 0.5;
    let mut cursor_x = pad;

    for g in &glyphs {
        let core_w = (((g.x1 - g.x0 + 1) as f32) * g.v_scale).round().max(1.0) as usize;
        let x_min = (g.x0 as isize).saturating_sub(1).max(0) as f32;
        let x_max = ((g.x1 + 1).min(atlas_w - 1)) as f32;

        for dy in 0..out_h {
            let sy_local = g.core_mid_y + (dy as f32 - target_mid_y) / g.v_scale;
            let sy = g.rect.y as f32 + sy_local;
            if sy < g.rect.y as f32 || sy >= (g.rect.y + g.rect.height) as f32 {
                continue;
            }
            for dx_rel in -1isize..=(core_w as isize) {
                let dx_i = cursor_x as isize + dx_rel;
                if dx_i < 0 || dx_i as usize >= out_w {
                    continue;
                }
                let sx = (g.x0 as f32 + (dx_rel as f32 / g.v_scale)).clamp(x_min, x_max);
                let (stroke, rgb) =
                    sample_smooth_dark_stroke_and_rgb(atlas_rgba, atlas_w, atlas_h, sx, sy);
                let idx = dy * out_w + dx_i as usize;
                if stroke > core_mask[idx] {
                    core_mask[idx] = stroke;
                    core_rgb[idx] = rgb;
                }
            }
        }
        cursor_x += core_w + letter_gap;
    }

    // 2. Unified seamless outer glow + directional outwards bezel matching `EXIT` in
    //    `start01e.tex` (`x=283, y=1685, w=226, h=97`):
    //    - Top-left outer rim peaks at alpha 255 (`dist = 1..6 px` at 2048 atlas scale)
    //      with a slight left-biased outer glow (`dx = -1.8 px`, `r_spread = 4.5 px`,
    //      `sigma = 5.8 px`).
    //    - Bottom-right outer rim dips to alpha ~145 right outside the black stroke
    //      (`dist = 1..4 px`) before rising to the outer glow crest (~165) at `dist = 5..6 px`
    //      and fading symmetrically beyond `dist >= 8 px`.
    let scale = out_h as f32 / 97.0;
    let dist = euclidean_distance_field(&core_mask, out_w, out_h);
    let dist_smooth = separable_gaussian_blur(&dist, out_w, out_h, (1.4 * scale).max(0.8));

    let r_spread = 4.5 * scale;
    let mut dilated = vec![0.0_f32; out_w * out_h];
    for i in 0..(out_w * out_h) {
        dilated[i] = (1.0 - (dist[i] - r_spread).max(0.0)).clamp(0.0, 1.0);
    }
    let glow_d = separable_gaussian_blur(&dilated, out_w, out_h, (5.8 * scale).max(1.4));

    // Light direction from top-left (`145 deg`, measured from `EXIT` in `start01e.tex`).
    let lx = -0.819_152_06_f32;
    let ly = -0.573_576_45_f32;
    let shift_x = 1.8 * scale;
    let shift_y = 0.5 * scale;
    let r_hi = 10.5 * scale;
    let r_lo = 6.2 * scale;

    let mut out = vec![0u8; out_w * out_h * 4];
    for y in 0..out_h {
        let ym1 = y.saturating_sub(1);
        let yp1 = (y + 1).min(out_h - 1);
        for x in 0..out_w {
            let i = y * out_w + x;
            let c = core_mask[i].clamp(0.0, 1.0);

            // Outward unit normal from smoothed distance field.
            let xm1 = x.saturating_sub(1);
            let xp1 = (x + 1).min(out_w - 1);
            let gx = (dist_smooth[y * out_w + xp1] - dist_smooth[y * out_w + xm1]) * 0.5;
            let gy = (dist_smooth[yp1 * out_w + x] - dist_smooth[ym1 * out_w + x]) * 0.5;
            let mag = (gx * gx + gy * gy).sqrt();
            let (onx, ony) = if mag > 1e-4 {
                (gx / mag, gy / mag)
            } else {
                (0.0, 0.0)
            };
            let ndotl = onx * lx + ony * ly;

            // Sample slightly shifted outer glow to match `EXIT`'s left-heavy top-left rim.
            let g_base = sample_bilinear_f32(
                &glow_d,
                out_w,
                out_h,
                x as f32 + shift_x,
                y as f32 + shift_y,
            );
            let d = dist[i];
            let t_hi = (1.0 - d / r_hi).clamp(0.0, 1.0);
            let env_hi = t_hi * t_hi * (3.0 - 2.0 * t_hi);
            let t_lo = (1.0 - d / r_lo).clamp(0.0, 1.0);
            let env_lo = t_lo * t_lo * (3.0 - 2.0 * t_lo);

            let g = (g_base * 1.24 + env_hi * ndotl.max(0.0) * 0.38
                - env_lo * (-ndotl).max(0.0) * 0.48)
                .clamp(0.0, 1.0);

            let out_a = c + g * (1.0 - c);
            if out_a <= 1e-4 {
                continue;
            }
            let idx = i * 4;
            for ch in 0..3 {
                let premul = core_rgb[i][ch] * c + 255.0 * g * (1.0 - c);
                out[idx + ch] = (premul / out_a).clamp(0.0, 255.0).round() as u8;
            }
            out[idx + 3] = (out_a * 255.0).clamp(0.0, 255.0).round() as u8;
        }
    }

    Some((out, out_w, out_h))
}

/// Exact O(W*H) 2D Euclidean distance transform (Felzenszwalb & Huttenlocher) from `mask >= 0.5`.
fn euclidean_distance_field(mask: &[f32], w: usize, h: usize) -> Vec<f32> {
    const INF: f32 = 1e12;
    let mut f = vec![INF; w * h];
    for (dst, &m) in f.iter_mut().zip(mask.iter()) {
        if m >= 0.5 {
            *dst = 0.0;
        }
    }

    let max_dim = w.max(h);
    let mut v = vec![0usize; max_dim];
    let mut z = vec![0.0_f32; max_dim + 1];
    let mut line_in = vec![0.0_f32; max_dim];
    let mut line_out = vec![0.0_f32; max_dim];

    // 1D pass along rows (X).
    for y in 0..h {
        let row = y * w;
        line_in[..w].copy_from_slice(&f[row..row + w]);
        edt_1d(&line_in[..w], &mut line_out[..w], &mut v, &mut z);
        f[row..row + w].copy_from_slice(&line_out[..w]);
    }

    // 1D pass along columns (Y).
    for x in 0..w {
        for y in 0..h {
            line_in[y] = f[y * w + x];
        }
        edt_1d(&line_in[..h], &mut line_out[..h], &mut v, &mut z);
        for y in 0..h {
            f[y * w + x] = line_out[y].sqrt();
        }
    }

    f
}

fn edt_1d(f: &[f32], d: &mut [f32], v: &mut [usize], z: &mut [f32]) {
    let n = f.len();
    if n == 0 {
        return;
    }
    let mut k = 0usize;
    v[0] = 0;
    z[0] = f32::NEG_INFINITY;
    z[1] = f32::INFINITY;
    for q in 1..n {
        let fq = f[q];
        loop {
            let vk = v[k];
            let s = ((fq + (q * q) as f32) - (f[vk] + (vk * vk) as f32))
                / (2.0 * (q as f32 - vk as f32));
            if s <= z[k] {
                if k == 0 {
                    v[0] = q;
                    z[1] = f32::INFINITY;
                    break;
                }
                k -= 1;
            } else {
                k += 1;
                v[k] = q;
                z[k] = s;
                z[k + 1] = f32::INFINITY;
                break;
            }
        }
    }
    let mut k = 0usize;
    for (q, dst) in d.iter_mut().enumerate().take(n) {
        while z[k + 1] < q as f32 {
            k += 1;
        }
        let dq = q as f32 - v[k] as f32;
        *dst = dq * dq + f[v[k]];
    }
}

fn sample_bilinear_f32(buf: &[f32], w: usize, h: usize, sx: f32, sy: f32) -> f32 {
    let x0 = (sx.floor() as isize).clamp(0, w as isize - 1) as usize;
    let y0 = (sy.floor() as isize).clamp(0, h as isize - 1) as usize;
    let x1 = (x0 + 1).min(w - 1);
    let y1 = (y0 + 1).min(h - 1);
    let fx = (sx - x0 as f32).clamp(0.0, 1.0);
    let fy = (sy - y0 as f32).clamp(0.0, 1.0);
    let top = buf[y0 * w + x0] + (buf[y0 * w + x1] - buf[y0 * w + x0]) * fx;
    let bot = buf[y1 * w + x0] + (buf[y1 * w + x1] - buf[y1 * w + x0]) * fx;
    top + (bot - top) * fy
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

fn sample_smooth_dark_stroke_and_rgb(
    rgba: &[u8],
    w: usize,
    h: usize,
    sx: f32,
    sy: f32,
) -> (f32, [f32; 3]) {
    let x0 = (sx.floor() as isize).clamp(0, w as isize - 1) as usize;
    let y0 = (sy.floor() as isize).clamp(0, h as isize - 1) as usize;
    let x1 = (x0 + 1).min(w - 1);
    let y1 = (y0 + 1).min(h - 1);
    let fx = (sx - x0 as f32).clamp(0.0, 1.0);
    let fy = (sy - y0 as f32).clamp(0.0, 1.0);

    let px_sample = |x: usize, y: usize| -> (f32, [f32; 3]) {
        let idx = (y * w + x) * 4;
        let r = rgba[idx] as f32;
        let g = rgba[idx + 1] as f32;
        let b = rgba[idx + 2] as f32;
        let a = rgba[idx + 3] as f32 / 255.0;
        let luma = (r + g + b) / 3.0;
        let t = ((185.0 - luma) / (185.0 - 95.0)).clamp(0.0, 1.0);
        let smooth = t * t * (3.0 - 2.0 * t);
        (a * smooth, [r, g, b])
    };

    let (s00, c00) = px_sample(x0, y0);
    let (s10, c10) = px_sample(x1, y0);
    let (s01, c01) = px_sample(x0, y1);
    let (s11, c11) = px_sample(x1, y1);
    let top_s = s00 + (s10 - s00) * fx;
    let bot_s = s01 + (s11 - s01) * fx;
    let stroke = top_s + (bot_s - top_s) * fy;

    let mut rgb = [0.0f32; 3];
    for ch in 0..3 {
        let top_c = c00[ch] + (c10[ch] - c00[ch]) * fx;
        let bot_c = c01[ch] + (c11[ch] - c01[ch]) * fx;
        rgb[ch] = top_c + (bot_c - top_c) * fy;
    }
    (stroke, rgb)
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
