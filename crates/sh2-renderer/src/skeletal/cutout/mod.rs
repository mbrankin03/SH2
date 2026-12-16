//! Alpha-test exemption table (`sh2pc.exe` `FUN_004ffde0` `0x004ffde0`) and `alpha == 0` border
//! RGB dilation / 4K cutout texture refinement (`SH2-37`, `SH2-306`, `SH2-348`).
//!
//! Opaque primitives (`is_transparent == false`) run with hardware `alpha > 0` alpha-test in
//! `fs_opaque` (`SLUS_202.28` `InitEnv1` `0x0012c6d0` -> `0x002a9780` `TEST_1 = 0x5000d`;
//! `sh2pc.exe` `FUN_004ffde0` `0x004ffde0` `D3DRS_ALPHATESTENABLE = 1, D3DCMP_GREATER, AREF = 0`),
//! except for the 4 retail `chara_id` models listed in [`is_alpha_test_disabled_chara`].
//! Low-LOD cutout hair cards (`lll_jms` `prim[23]`, `lll_mar`/`lxx_mar` `tid = 1246`, `b_clo`
//! clock hands) punch through natively in `Opaque` without heuristic UV-island promotion.

/// Returns `true` when retail `sh2pc.exe` explicitly disables `D3DRS_ALPHATESTENABLE`
/// (`SetRenderState(0x0f, 0)`) during opaque skeletal rendering for `chara_id`.
///
/// Verified 1:1 from `sh2pc.exe` `FUN_004ffde0` (`0x004ffde0`, `sh2pc_004f0000.c:11157-11160`),
/// invoked by opaque draw dispatcher `FUN_00501f40` (`0x00501f40`, `sh2pc_00500000.c:1499-1526`):
/// - `0x0403`: `data/chr/item/i_radio.mdl` (pocket radio; embedded DXT5 `tid = 1363` has ~68% `alpha == 0` over the solid radio body)
/// - `0x0426`: `data/chr/bg/b_do4.mdl` (hospital door)
/// - `0x0712`: `data/chr/item/x_ringcopper.mdl` (copper ring)
/// - `0x0722`: `data/chr/item/x_keygate.mdl` (Wood Side Apartment Gate Key; embedded DXT5 `tid = 1686` has ~82% `alpha == 0` over the solid key body)
///
/// These models set `SkeletalMaterialUniforms::_reserved[3] = 0.0` (bypassing `alpha > 0` discard
/// in `fs_opaque`) and bypass `alpha == 0` cutout border RGB dilation / 4K cutout refinement so
/// their solid RGB texels are never discarded or overwritten (`SH2-306`, `SH2-348`).
#[inline]
#[must_use]
pub const fn is_alpha_test_disabled_chara(chara_id: u32) -> bool {
    matches!(chara_id, 0x0403 | 0x0426 | 0x0712 | 0x0722)
}

/// Dilates RGB colors from non-zero-alpha (`A > 0`) pixels outward into adjacent fully transparent
/// (`A == 0`) pixels across `passes` 8-connected iterations while keeping `A == 0` unchanged.
///
/// Prevents hardware bilinear texture filtering (`wgpu::FilterMode::Linear`) from bleeding black
/// `(0, 0, 0, 0)` background texels into hair/eyelash fringes (e.g., `lll_mar` / `lxx_mar` `1246`,
/// `lll_jms` `1241`, `4K 1252.dds` Eddie hair, and `4K 1258.dds` Laura hair). Leaves all `A > 0`
/// texels (including specular gloss-mask textures) 100% bit-identical.
pub fn dilate_transparent_border_rgb(width: u32, height: u32, rgba: &mut [u8], passes: usize) {
    let w = width as usize;
    let h = height as usize;
    if w == 0 || h == 0 || passes == 0 || rgba.len() != w * h * 4 {
        return;
    }
    if !rgba.as_chunks::<4>().0.iter().any(|px| px[3] == 0) {
        return;
    }

    let mut visited_non_zero = vec![false; w * h];
    for (idx, px) in rgba.as_chunks::<4>().0.iter().enumerate() {
        visited_non_zero[idx] = px[3] > 0;
    }

    let mut updates: Vec<(usize, [u8; 3])> = Vec::new();
    const OFFSETS: [(isize, isize); 8] = [
        (-1, 0),
        (1, 0),
        (0, -1),
        (0, 1),
        (-1, -1),
        (1, -1),
        (-1, 1),
        (1, 1),
    ];

    for _ in 0..passes {
        updates.clear();
        for y in 0..h {
            let row_base = y * w;
            for x in 0..w {
                let idx = row_base + x;
                if visited_non_zero[idx] {
                    continue;
                }
                let mut sum_r = 0u32;
                let mut sum_g = 0u32;
                let mut sum_b = 0u32;
                let mut weight_sum = 0u32;

                for &(dx, dy) in &OFFSETS {
                    let nx = x as isize + dx;
                    let ny = y as isize + dy;
                    if nx < 0 || ny < 0 || nx >= w as isize || ny >= h as isize {
                        continue;
                    }
                    let n_idx = (ny as usize) * w + (nx as usize);
                    if visited_non_zero[n_idx] {
                        let base = n_idx * 4;
                        let w_alpha = (rgba[base + 3] as u32).max(1);
                        sum_r += (rgba[base] as u32) * w_alpha;
                        sum_g += (rgba[base + 1] as u32) * w_alpha;
                        sum_b += (rgba[base + 2] as u32) * w_alpha;
                        weight_sum += w_alpha;
                    }
                }

                let half = weight_sum / 2;
                if let (Some(r), Some(g), Some(b)) = (
                    (sum_r + half).checked_div(weight_sum),
                    (sum_g + half).checked_div(weight_sum),
                    (sum_b + half).checked_div(weight_sum),
                ) {
                    updates.push((idx, [r as u8, g as u8, b as u8]));
                }
            }
        }

        if updates.is_empty() {
            break;
        }
        for &(idx, rgb) in &updates {
            let base = idx * 4;
            rgba[base] = rgb[0];
            rgba[base + 1] = rgb[1];
            rgba[base + 2] = rgb[2];
            // Keep `rgba[base + 3] == 0` strictly unchanged; mark `visited_non_zero` so subsequent
            // dilation rings propagate the hair color another texel outward.
            visited_non_zero[idx] = true;
        }
    }
}

/// Maximum number of 8-connected border dilation passes returned by [`scaled_border_dilation_passes`].
///
/// Caps CPU startup cost for extreme custom 8K/16K texture packs while still covering up to 6 full
/// 4x4 BC3 blocks and 4 mipmap levels of gutter protection.
pub const MAX_BORDER_DILATION_PASSES: usize = 24;

/// Computes the UV-space-equivalent border dilation pass count for a texture of dimensions
/// `(dst_w, dst_h)` relative to its vanilla `(van_w, van_h)` base dimensions and `base_passes`.
///
/// Scales `base_passes` linearly by `ceil(max(dst_w / van_w, dst_h / van_h))` (e.g., `2` passes at
/// 1x vanilla -> `8` passes at 4x 4K) and clamps to [`MAX_BORDER_DILATION_PASSES`] so hardware
/// bilinear filtering, 4x4 BC3 compression blocks, and mip levels 1–2 never bleed dark
/// `(0, 0, 0, 0)` gutter texels into hair/fringe edges while keeping startup cost bounded for
/// extreme 8K/16K custom packs.
#[must_use]
pub fn scaled_border_dilation_passes(
    van_w: u32,
    van_h: u32,
    dst_w: u32,
    dst_h: u32,
    base_passes: usize,
) -> usize {
    if base_passes == 0 || van_w == 0 || van_h == 0 {
        return base_passes.min(MAX_BORDER_DILATION_PASSES);
    }
    let scale_x = dst_w.div_ceil(van_w).max(1) as usize;
    let scale_y = dst_h.div_ceil(van_h).max(1) as usize;
    base_passes
        .saturating_mul(scale_x.max(scale_y))
        .min(MAX_BORDER_DILATION_PASSES)
}

/// Transfers SH2:EE RGB color corrections (such as Maria's restored pink hair tips on `tid = 1246`
/// in `sh2e/chr/mar/lll_mar.mdl` and `sh2e/chr2/mar/lxx_mar.mdl`) onto a 4K AI Master override
/// texture while preserving 4K strand detail, reconstructs clean binary cutout alpha from the
/// vanilla silhouette to eliminate offline-upscaler / DXT5 stippled hair-tip shredding, clamps
/// stray upscaler alpha specks outside smooth-alpha silhouettes (e.g., `hhh_mar` `tid = 1247`),
/// and strips `(255, 255, 255, 0)` / `(0, 0, 0, 0)` gutter bleed along cutout borders.
///
/// Only invoked when the 4K Textures Options toggle is active; strict 1:1 Vanilla PS2 textures are
/// never modified by this function.
pub fn refine_4k_chr_texture_from_sources(
    van_w: u32,
    van_h: u32,
    van_raw_rgba: &[u8],
    sh2e_raw: Option<(u32, u32, &[u8])>,
    dst_w: u32,
    dst_h: u32,
    dst_4k_rgba: &mut [u8],
) {
    let vw = van_w as usize;
    let vh = van_h as usize;
    let dw = dst_w as usize;
    let dh = dst_h as usize;
    if vw == 0
        || vh == 0
        || dw == 0
        || dh == 0
        || van_raw_rgba.len() != vw * vh * 4
        || dst_4k_rgba.len() != dw * dh * 4
    {
        return;
    }

    let van_pixels = van_raw_rgba.as_chunks::<4>().0;
    let has_zero_alpha = van_pixels.iter().any(|px| px[3] == 0);
    let non_opaque_count = van_pixels.iter().filter(|px| px[3] < 255).count();
    let mid_alpha_count = van_pixels
        .iter()
        .filter(|px| px[3] > 0 && px[3] < 240)
        .count();
    // Evaluate intermediate alpha relative to non-opaque (`alpha < 255`) texels rather than total
    // image texels so a sheet with mostly opaque skin plus a small smooth-alpha eyelash island is
    // not misclassified as a strict binary `{0, 255}` cutout.
    let is_binary_cutout_source =
        has_zero_alpha && non_opaque_count > 0 && mid_alpha_count * 100 < non_opaque_count;

    let sh2e_edit = sh2e_raw.and_then(|(sw, sh, s_rgba)| {
        let sw_u = sw as usize;
        let sh_u = sh as usize;
        if sw_u == 0 || sh_u == 0 || s_rgba.len() != sw_u * sh_u * 4 {
            return None;
        }
        let differs_rgb = if sw == van_w && sh == van_h {
            van_pixels
                .iter()
                .zip(s_rgba.as_chunks::<4>().0.iter())
                .any(|(v, s)| v[0] != s[0] || v[1] != s[1] || v[2] != s[2])
        } else {
            // Compare SH2:EE RGB at each vanilla texel center when SH2:EE has different dimensions
            // (e.g., 2x HD SH2:EE character texture vs 1x vanilla `.mdl`).
            let sx_step = (sw_u as f32) / (vw as f32);
            let sy_step = (sh_u as f32) / (vh as f32);
            let mut found = false;
            'outer: for vy in 0..vh {
                let sy = (((vy as f32 + 0.5) * sy_step - 0.5)
                    .round()
                    .clamp(0.0, (sh_u - 1) as f32)) as usize;
                for vx in 0..vw {
                    let sx = (((vx as f32 + 0.5) * sx_step - 0.5)
                        .round()
                        .clamp(0.0, (sw_u - 1) as f32)) as usize;
                    let vi = (vy * vw + vx) * 4;
                    let si = (sy * sw_u + sx) * 4;
                    if van_raw_rgba[vi] != s_rgba[si]
                        || van_raw_rgba[vi + 1] != s_rgba[si + 1]
                        || van_raw_rgba[vi + 2] != s_rgba[si + 2]
                    {
                        found = true;
                        break 'outer;
                    }
                }
            }
            found
        };
        differs_rgb.then_some((sw, sh, s_rgba))
    });

    if !has_zero_alpha && sh2e_edit.is_none() {
        return;
    }

    let mut van_dil = van_raw_rgba.to_vec();
    if is_binary_cutout_source || sh2e_edit.is_some() {
        dilate_transparent_border_rgb(van_w, van_h, &mut van_dil, 6);
    }

    let sh2e_dil = sh2e_edit.map(|(sw, sh, s_rgba)| {
        let mut buf = s_rgba.to_vec();
        let sh2e_passes = scaled_border_dilation_passes(van_w, van_h, sw, sh, 6);
        dilate_transparent_border_rgb(sw, sh, &mut buf, sh2e_passes);
        (sw as usize, sh as usize, buf)
    });

    // Exact 8-bit UNORM midpoints:
    // - `BINARY_ALPHA_ISOCONTOUR = 127.5` (`255.0 * 0.5`): 0.5 level-set of the bilinearly
    //   reconstructed vanilla `{0, 255}` binary silhouette mask, producing smooth unbroken 4K hair
    //   strands that match vanilla's exact `{0, 255}` alpha distribution (passing `fs_opaque` /
    //   `TransparentSorted` `>= PS2_ALPHA_TEST_THRESHOLD` and Enhanced `>= 0.5` without DXT5 stipple shredding).
    // - `TRANSPARENT_OUTSIDE_EPS = 0.5` (`PS2_ALPHA_TEST_THRESHOLD * 255.0`): strictly `0` across
    //   all four surrounding vanilla texels (`SLUS_202.28` `TEST_1 = 0x5000d` `ATST=GREATER, AREF=0`).
    const BINARY_ALPHA_ISOCONTOUR: f32 = 127.5;
    const TRANSPARENT_OUTSIDE_EPS: f32 = 0.5;

    let scale_x = (vw as f32) / (dw as f32);
    let scale_y = (vh as f32) / (dh as f32);

    for y4 in 0..dh {
        let sy = ((y4 as f32 + 0.5) * scale_y - 0.5).clamp(0.0, (vh - 1) as f32);
        let y0 = sy.floor() as usize;
        let y1 = (y0 + 1).min(vh - 1);
        let fy = sy - (y0 as f32);

        let sh2e_y = sh2e_dil.as_ref().map(|(_, sh_u, _)| {
            let s_scale_y = (*sh_u as f32) / (dh as f32);
            let ssy = ((y4 as f32 + 0.5) * s_scale_y - 0.5).clamp(0.0, (*sh_u - 1) as f32);
            let sy0 = ssy.floor() as usize;
            let sy1 = (sy0 + 1).min(*sh_u - 1);
            (sy0, sy1, ssy - (sy0 as f32))
        });

        for x4 in 0..dw {
            let sx = ((x4 as f32 + 0.5) * scale_x - 0.5).clamp(0.0, (vw - 1) as f32);
            let x0 = sx.floor() as usize;
            let x1 = (x0 + 1).min(vw - 1);
            let fx = sx - (x0 as f32);

            let dst_base = (y4 * dw + x4) * 4;
            let mut rgb = [
                dst_4k_rgba[dst_base] as f32,
                dst_4k_rgba[dst_base + 1] as f32,
                dst_4k_rgba[dst_base + 2] as f32,
            ];

            let src_a = if has_zero_alpha {
                bilerp_alpha(van_raw_rgba, vw, x0, y0, x1, y1, fx, fy)
            } else {
                255.0
            };

            let van_rgb = if is_binary_cutout_source || sh2e_dil.is_some() {
                bilerp_rgb(&van_dil, vw, x0, y0, x1, y1, fx, fy)
            } else {
                rgb
            };

            if is_binary_cutout_source {
                // Reconstruct clean binary cutout alpha from the bilinearly upscaled vanilla mask,
                // eliminating offline-upscaler / DXT5 stippled dots and noisy `1..=254` halos.
                let clean_a = if src_a >= BINARY_ALPHA_ISOCONTOUR {
                    255u8
                } else {
                    0u8
                };
                dst_4k_rgba[dst_base + 3] = clean_a;

                if clean_a == 0 {
                    // Fill transparent gutter with clean dilated vanilla RGB (then SH2:EE tinted below)
                    // so bilinear filtering, 4x4 BC3 blocks, and mipmaps never bleed black `(0,0,0)`.
                    rgb = van_rgb;
                } else if src_a < 254.0 {
                    // Decontaminate offline-upscaler dark/white gutter bleed along cutout borders.
                    let w_clean = ((254.0 - src_a) * (1.0 / 50.0)).clamp(0.0, 1.0);
                    for c in 0..3 {
                        rgb[c] = rgb[c] * (1.0 - w_clean) + van_rgb[c] * w_clean;
                    }
                }
            } else if has_zero_alpha && src_a < TRANSPARENT_OUTSIDE_EPS {
                // Smooth-alpha cutout texture (e.g., `hhh_mar` `tid = 1247`): clamp hallucinated
                // 4K upscaler background specks outside the vanilla silhouette back to `alpha == 0`.
                dst_4k_rgba[dst_base + 3] = 0;
            }

            if let (Some((sw_u, _, ref s_dil)), Some((sy0, sy1, sfy))) = (&sh2e_dil, sh2e_y) {
                let s_scale_x = (*sw_u as f32) / (dw as f32);
                let ssx = ((x4 as f32 + 0.5) * s_scale_x - 0.5).clamp(0.0, (*sw_u - 1) as f32);
                let sx0 = ssx.floor() as usize;
                let sx1 = (sx0 + 1).min(*sw_u - 1);
                let sfx = ssx - (sx0 as f32);

                let sh2e_rgb = bilerp_rgb(s_dil, *sw_u, sx0, sy0, sx1, sy1, sfx, sfy);
                for c in 0..3 {
                    let ratio = (sh2e_rgb[c] + 12.0) / (van_rgb[c] + 12.0);
                    rgb[c] = (rgb[c] * ratio).clamp(0.0, 255.0);
                }
            }

            dst_4k_rgba[dst_base] = rgb[0].round().clamp(0.0, 255.0) as u8;
            dst_4k_rgba[dst_base + 1] = rgb[1].round().clamp(0.0, 255.0) as u8;
            dst_4k_rgba[dst_base + 2] = rgb[2].round().clamp(0.0, 255.0) as u8;
        }
    }
}

#[inline]
#[allow(clippy::too_many_arguments)]
fn bilerp_rgb(
    rgba: &[u8],
    width: usize,
    x0: usize,
    y0: usize,
    x1: usize,
    y1: usize,
    fx: f32,
    fy: f32,
) -> [f32; 3] {
    let i00 = (y0 * width + x0) * 4;
    let i10 = (y0 * width + x1) * 4;
    let i01 = (y1 * width + x0) * 4;
    let i11 = (y1 * width + x1) * 4;
    let w00 = (1.0 - fx) * (1.0 - fy);
    let w10 = fx * (1.0 - fy);
    let w01 = (1.0 - fx) * fy;
    let w11 = fx * fy;
    [
        rgba[i00] as f32 * w00
            + rgba[i10] as f32 * w10
            + rgba[i01] as f32 * w01
            + rgba[i11] as f32 * w11,
        rgba[i00 + 1] as f32 * w00
            + rgba[i10 + 1] as f32 * w10
            + rgba[i01 + 1] as f32 * w01
            + rgba[i11 + 1] as f32 * w11,
        rgba[i00 + 2] as f32 * w00
            + rgba[i10 + 2] as f32 * w10
            + rgba[i01 + 2] as f32 * w01
            + rgba[i11 + 2] as f32 * w11,
    ]
}

#[inline]
#[allow(clippy::too_many_arguments)]
fn bilerp_alpha(
    rgba: &[u8],
    width: usize,
    x0: usize,
    y0: usize,
    x1: usize,
    y1: usize,
    fx: f32,
    fy: f32,
) -> f32 {
    let a00 = rgba[(y0 * width + x0) * 4 + 3] as f32;
    let a10 = rgba[(y0 * width + x1) * 4 + 3] as f32;
    let a01 = rgba[(y1 * width + x0) * 4 + 3] as f32;
    let a11 = rgba[(y1 * width + x1) * 4 + 3] as f32;
    (a00 * (1.0 - fx) + a10 * fx) * (1.0 - fy) + (a01 * (1.0 - fx) + a11 * fx) * fy
}

#[cfg(test)]
mod tests;
