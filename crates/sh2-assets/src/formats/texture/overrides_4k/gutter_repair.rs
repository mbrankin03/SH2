//! Packed `.map` atlas 4K black-gutter seam repair (`SH2-377`).
//!
//! Retail packed `.map` atlases (such as `ap50.map` `tid=2121`, `512x512`) frequently store
//! split sub-tiles (e.g. apartment door number plates `"20"` + `"07"`, `"08"`, ...) directly
//! adjacent to unused pure-white `(255, 255, 255)` atlas gutters, with vertex UVs placed at the
//! exact retail texel center (`0.63183594 * 512 = 323.5`) so native 512x512 bilinear sampling
//! reads 0% of the gutter (`x = 322`).
//!
//! When a 4x AI-upscaled 4K override (`2048x2048`) converts those unused white gutters to black
//! `(0, 0, 0)`, its convolutional kernel bleeds a dark bevel halo inward across the first
//! `sx` (`4`) upscaled texels of every adjacent sub-tile edge, turning the exact UV seam into
//! a crisp dark vertical/horizontal line (and further darkening `2048 -> 1024 -> 512` mipmaps).
//!
//! [`repair_4k_black_gutter_bleed`] detects retail white-gutter texels that became black in the
//! 4K override, clamps the clean interior color (just past the `sx`/`sy` halo) across the
//! darkened edge strip, and pads the adjacent black gutter block with that edge color so both
//! level-0 bilinear sampling and `2048 -> 1024 -> 512` mipmaps are 100% seam-free.

/// Minimum RGB channel value (`250`) identifying an unused pure-white empty gutter texel in a
/// retail `.map` packed atlas (such as `ap50.map` `tid=2121` column `x=322`).
const WHITE_GUTTER_MIN_RGB: u8 = 250;

/// Maximum RGB channel value (`12`) identifying a black-filled gutter texel in a 4K AI override
/// (such as `mods/sh2_4k_textures/map/2121.dds` columns `x=1288..1291`).
const BLACK_GUTTER_MAX_RGB: u8 = 12;

#[inline]
fn is_white_gutter(px: &[u8]) -> bool {
    px[0] >= WHITE_GUTTER_MIN_RGB && px[1] >= WHITE_GUTTER_MIN_RGB && px[2] >= WHITE_GUTTER_MIN_RGB
}

#[inline]
fn is_black_gutter(px: &[u8]) -> bool {
    px[0] <= BLACK_GUTTER_MAX_RGB && px[1] <= BLACK_GUTTER_MAX_RGB && px[2] <= BLACK_GUTTER_MAX_RGB
}

/// Fast pre-check returning `true` when `van_rgba` contains at least one pure-white empty-gutter
/// texel adjacent to a non-gutter texel (so textures without white gutters skip decoding 4K DXT).
#[must_use]
pub(in crate::formats::texture) fn vanilla_has_white_gutter_edge(
    van_rgba: &[u8],
    van_w: usize,
    van_h: usize,
) -> bool {
    let expected = van_w.saturating_mul(van_h).saturating_mul(4);
    if van_w < 2 || van_h < 2 || van_rgba.len() < expected {
        return false;
    }
    let at = |x: usize, y: usize| -> &[u8] {
        let off = (y * van_w + x) * 4;
        &van_rgba[off..off + 4]
    };
    for y in 0..van_h {
        for x in 0..van_w {
            if !is_white_gutter(at(x, y)) {
                continue;
            }
            if (x > 0 && !is_white_gutter(at(x - 1, y)))
                || (x + 1 < van_w && !is_white_gutter(at(x + 1, y)))
                || (y > 0 && !is_white_gutter(at(x, y - 1)))
                || (y + 1 < van_h && !is_white_gutter(at(x, y + 1)))
            {
                return true;
            }
        }
    }
    false
}

/// Repairs black-gutter bleed along sub-tile edges of a packed `.map` atlas override (`SH2-377`).
///
/// Works for both `1x` SH2:EE overrides (e.g. `sh2e/bg/ap/ap50.map` `tid=2121` `512x512` `DXT4`,
/// where SH2:EE zeroed the retail white gutter `x=320..322` to `(0,0,0)` and 4x4 DXT compression
/// crushed the adjacent door number-plate seam column `x=323` by 35–50%) and `Nx` 4K AI Master
/// overrides (`2048x2048`). Preserves the override's alpha channel untouched (keeping SH2:EE
/// `DXT4` `FlashlightReflection` grime masks intact). Returns `true` if any white->black gutter
/// boundary was detected and repaired.
pub fn repair_4k_black_gutter_bleed(
    up_rgba: &mut [u8],
    up_w: usize,
    up_h: usize,
    van_rgba: &[u8],
    van_w: usize,
    van_h: usize,
) -> bool {
    if van_w < 2
        || van_h < 2
        || up_w < van_w
        || up_h < van_h
        || !up_w.is_multiple_of(van_w)
        || !up_h.is_multiple_of(van_h)
    {
        return false;
    }
    let sx = up_w / van_w;
    let sy = up_h / van_h;
    let Some(up_len) = up_w.checked_mul(up_h).and_then(|n| n.checked_mul(4)) else {
        return false;
    };
    let Some(van_len) = van_w.checked_mul(van_h).and_then(|n| n.checked_mul(4)) else {
        return false;
    };
    if up_rgba.len() < up_len || van_rgba.len() < van_len {
        return false;
    }

    // Build per-vanilla-texel mask of white-in-vanilla -> black-in-4k empty gutters.
    let mut turned_black = vec![false; van_w * van_h];
    let mut any_turned_black = false;
    for vy in 0..van_h {
        for vx in 0..van_w {
            let v_off = (vy * van_w + vx) * 4;
            if !is_white_gutter(&van_rgba[v_off..v_off + 4]) {
                continue;
            }
            // Sample the center texel of the corresponding 4K block.
            let ux = vx * sx + sx / 2;
            let uy = vy * sy + sy / 2;
            let u_off = (uy * up_w + ux) * 4;
            if is_black_gutter(&up_rgba[u_off..u_off + 4]) {
                turned_black[vy * van_w + vx] = true;
                any_turned_black = true;
            }
        }
    }
    if !any_turned_black {
        return false;
    }

    let is_gutter = |vx: usize, vy: usize| -> bool { turned_black[vy * van_w + vx] };
    let mut repaired = false;

    // 1. Horizontal pass: repair left/right sub-tile edges adjacent to white->black gutters.
    for vy in 0..van_h {
        for vx in 0..van_w {
            if is_gutter(vx, vy) {
                continue;
            }
            let left_gutter = vx > 0 && is_gutter(vx - 1, vy);
            let right_gutter = vx + 1 < van_w && is_gutter(vx + 1, vy);
            if !left_gutter && !right_gutter {
                continue;
            }
            let y0 = vy * sy;
            let y1 = y0 + sy;
            if left_gutter && !right_gutter {
                let src_x = ((vx + 1) * sx).min(up_w - 1);
                // Pad the entire 4x4 DXT block (`vx - 1` back to block start) so BC3 re-encode
                // never spans `(0,0,0)` against the repaired seam edge (`SH2-377`).
                let pad_start = if sx == 1 { (vx / 4) * 4 } else { (vx - 1) * sx };
                let pad_end = (vx + 1) * sx;
                for uy in y0..y1 {
                    let sample = if sx == 1 {
                        // At 1x (`sh2e` 512x512), restore the exact uncrushed retail RGB at `(vx, vy)`.
                        let v_off = (vy * van_w + vx) * 4;
                        [van_rgba[v_off], van_rgba[v_off + 1], van_rgba[v_off + 2]]
                    } else {
                        let s_off = (uy * up_w + src_x) * 4;
                        [up_rgba[s_off], up_rgba[s_off + 1], up_rgba[s_off + 2]]
                    };
                    for ux in pad_start..pad_end {
                        if sx == 1 && ux != vx && !is_gutter(ux, vy) {
                            continue;
                        }
                        let d_off = (uy * up_w + ux) * 4;
                        up_rgba[d_off..d_off + 3].copy_from_slice(&sample);
                    }
                }
                repaired = true;
            } else if right_gutter && !left_gutter {
                let src_x = (vx * sx).saturating_sub(1);
                let pad_start = vx * sx;
                let pad_end = if sx == 1 {
                    (((vx / 4) + 1) * 4).min(up_w)
                } else {
                    ((vx + 2) * sx).min(up_w)
                };
                for uy in y0..y1 {
                    let sample = if sx == 1 {
                        let v_off = (vy * van_w + vx) * 4;
                        [van_rgba[v_off], van_rgba[v_off + 1], van_rgba[v_off + 2]]
                    } else {
                        let s_off = (uy * up_w + src_x) * 4;
                        [up_rgba[s_off], up_rgba[s_off + 1], up_rgba[s_off + 2]]
                    };
                    for ux in pad_start..pad_end {
                        if sx == 1 && ux != vx && !is_gutter(ux, vy) {
                            continue;
                        }
                        let d_off = (uy * up_w + ux) * 4;
                        up_rgba[d_off..d_off + 3].copy_from_slice(&sample);
                    }
                }
                repaired = true;
            }
        }
    }

    // 2. Vertical pass: repair top/bottom sub-tile edges adjacent to white->black gutters.
    for vy in 0..van_h {
        for vx in 0..van_w {
            if is_gutter(vx, vy) {
                continue;
            }
            let top_gutter = vy > 0 && is_gutter(vx, vy - 1);
            let bot_gutter = vy + 1 < van_h && is_gutter(vx, vy + 1);
            if !top_gutter && !bot_gutter {
                continue;
            }
            let x0 = vx * sx;
            let x1 = x0 + sx;
            if top_gutter && !bot_gutter {
                let src_y = ((vy + 1) * sy).min(up_h - 1);
                let pad_start = if sy == 1 { (vy / 4) * 4 } else { (vy - 1) * sy };
                let pad_end = (vy + 1) * sy;
                for ux in x0..x1 {
                    let sample = if sy == 1 {
                        let v_off = (vy * van_w + vx) * 4;
                        [van_rgba[v_off], van_rgba[v_off + 1], van_rgba[v_off + 2]]
                    } else {
                        let s_off = (src_y * up_w + ux) * 4;
                        [up_rgba[s_off], up_rgba[s_off + 1], up_rgba[s_off + 2]]
                    };
                    for uy in pad_start..pad_end {
                        if sy == 1 && uy != vy && !is_gutter(vx, uy) {
                            continue;
                        }
                        let d_off = (uy * up_w + ux) * 4;
                        up_rgba[d_off..d_off + 3].copy_from_slice(&sample);
                    }
                }
                repaired = true;
            } else if bot_gutter && !top_gutter {
                let src_y = (vy * sy).saturating_sub(1);
                let pad_start = vy * sy;
                let pad_end = if sy == 1 {
                    (((vy / 4) + 1) * 4).min(up_h)
                } else {
                    ((vy + 2) * sy).min(up_h)
                };
                for ux in x0..x1 {
                    let sample = if sy == 1 {
                        let v_off = (vy * van_w + vx) * 4;
                        [van_rgba[v_off], van_rgba[v_off + 1], van_rgba[v_off + 2]]
                    } else {
                        let s_off = (src_y * up_w + ux) * 4;
                        [up_rgba[s_off], up_rgba[s_off + 1], up_rgba[s_off + 2]]
                    };
                    for uy in pad_start..pad_end {
                        if sy == 1 && uy != vy && !is_gutter(vx, uy) {
                            continue;
                        }
                        let d_off = (uy * up_w + ux) * 4;
                        up_rgba[d_off..d_off + 3].copy_from_slice(&sample);
                    }
                }
                repaired = true;
            }
        }
    }

    repaired
}

/// Patches only the modified 4×4 BC3 blocks in-place inside `bc3_data` (`16` bytes/block) by
/// comparing `orig_rgba` against `repaired_rgba`, eliminating second-generation BC3 quantization
/// on untouched blocks (`SH2-377`).
pub(in crate::formats::texture) fn patch_dirty_bc3_blocks_in_place(
    bc3_data: &mut [u8],
    orig_rgba: &[u8],
    repaired_rgba: &[u8],
    width: usize,
    height: usize,
) {
    if width < 4 || height < 4 || !width.is_multiple_of(4) || !height.is_multiple_of(4) {
        return;
    }
    let blocks_x = width / 4;
    let blocks_y = height / 4;
    let Some(expected_bc3) = blocks_x
        .checked_mul(blocks_y)
        .and_then(|n| n.checked_mul(16))
    else {
        return;
    };
    let Some(expected_rgba) = width.checked_mul(height).and_then(|n| n.checked_mul(4)) else {
        return;
    };
    if bc3_data.len() < expected_bc3
        || orig_rgba.len() < expected_rgba
        || repaired_rgba.len() < expected_rgba
    {
        return;
    }

    let mut block_rgba = [0u8; 4 * 4 * 4];
    for by in 0..blocks_y {
        for bx in 0..blocks_x {
            let mut dirty = false;
            for py in 0..4 {
                let row_off = ((by * 4 + py) * width + bx * 4) * 4;
                if orig_rgba[row_off..row_off + 16] != repaired_rgba[row_off..row_off + 16] {
                    dirty = true;
                    break;
                }
            }
            if !dirty {
                continue;
            }
            for py in 0..4 {
                let src_off = ((by * 4 + py) * width + bx * 4) * 4;
                let dst_off = py * 16;
                block_rgba[dst_off..dst_off + 16]
                    .copy_from_slice(&repaired_rgba[src_off..src_off + 16]);
            }
            let encoded = crate::formats::dxt::encode_dxt_rgba(&block_rgba, 4, 4, 5);
            let blk_off = (by * blocks_x + bx) * 16;
            bc3_data[blk_off..blk_off + 16].copy_from_slice(&encoded[..16]);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn repairs_1x_sh2e_black_gutter_dxt_crush_and_preserves_alpha() {
        // 8x4 retail texture: cols 0..=2 are pure-white gutter, col 3 is brass rim (90,85,85).
        let (w, h) = (8, 4);
        let mut van = vec![0u8; w * h * 4];
        let mut sh2e = vec![0u8; w * h * 4];
        for y in 0..h {
            for x in 0..w {
                let o = (y * w + x) * 4;
                if x < 3 {
                    van[o..o + 4].copy_from_slice(&[255, 255, 255, 255]);
                    sh2e[o..o + 4].copy_from_slice(&[0, 0, 0, 128]);
                } else if x == 3 {
                    van[o..o + 4].copy_from_slice(&[90, 85, 85, 255]);
                    sh2e[o..o + 4].copy_from_slice(&[49, 49, 49, 180]);
                } else {
                    van[o..o + 4].copy_from_slice(&[66, 57, 49, 255]);
                    sh2e[o..o + 4].copy_from_slice(&[66, 57, 49, 200]);
                }
            }
        }
        assert!(vanilla_has_white_gutter_edge(&van, w, h));
        assert!(repair_4k_black_gutter_bleed(&mut sh2e, w, h, &van, w, h));
        // Col 3 restored to retail (90, 85, 85), cols 0..3 padded with (90, 85, 85), alpha untouched.
        for x in 0..=3 {
            let o = x * 4;
            assert_eq!(&sh2e[o..o + 3], &[90, 85, 85]);
        }
        assert_eq!(sh2e[3], 128);
        assert_eq!(sh2e[3 * 4 + 3], 180);
    }

    #[test]
    fn repairs_4x_ai_black_gutter_halo_without_touching_clean_white_gutter() {
        let (vw, vh) = (4, 2);
        let (uw, uh) = (16, 8);
        let mut van = vec![0u8; vw * vh * 4];
        for y in 0..vh {
            for x in 0..vw {
                let o = (y * vw + x) * 4;
                if x == 0 {
                    van[o..o + 4].copy_from_slice(&[255, 255, 255, 255]);
                } else {
                    van[o..o + 4].copy_from_slice(&[80, 60, 40, 255]);
                }
            }
        }
        // Clean white gutter in 4K -> returns false, no modification.
        let mut clean_4k = vec![0u8; uw * uh * 4];
        for y in 0..uh {
            for x in 0..uw {
                let o = (y * uw + x) * 4;
                if x < 4 {
                    clean_4k[o..o + 4].copy_from_slice(&[255, 255, 255, 255]);
                } else {
                    clean_4k[o..o + 4].copy_from_slice(&[80, 60, 40, 255]);
                }
            }
        }
        assert!(!repair_4k_black_gutter_bleed(
            &mut clean_4k,
            uw,
            uh,
            &van,
            vw,
            vh
        ));

        // Black gutter + darkened edge halo at x=4..7 -> repaired from clean interior x=8.
        let mut dark_4k = clean_4k;
        for y in 0..uh {
            for x in 0..4 {
                let o = (y * uw + x) * 4;
                dark_4k[o..o + 4].copy_from_slice(&[0, 0, 0, 255]);
            }
            for x in 4..8 {
                let o = (y * uw + x) * 4;
                dark_4k[o..o + 4].copy_from_slice(&[20, 15, 10, 255]);
            }
        }
        assert!(repair_4k_black_gutter_bleed(
            &mut dark_4k,
            uw,
            uh,
            &van,
            vw,
            vh
        ));
        for x in 0..8 {
            assert_eq!(&dark_4k[x * 4..x * 4 + 3], &[80, 60, 40]);
        }
    }

    #[test]
    fn shared_4x4_block_never_clobbers_neighbor_non_gutter_subtile() {
        // Two live sub-tiles sharing one 4x4 block separated by a 2-texel white->black gutter:
        // x=0 sub-tile A (120, 40, 20), x=1..=2 gutter (255->0), x=3 sub-tile B (30, 140, 200).
        let (w, h) = (4, 4);
        let mut van = vec![0u8; w * h * 4];
        let mut sh2e = vec![0u8; w * h * 4];
        for y in 0..h {
            for x in 0..w {
                let o = (y * w + x) * 4;
                match x {
                    0 => {
                        van[o..o + 4].copy_from_slice(&[120, 40, 20, 255]);
                        sh2e[o..o + 4].copy_from_slice(&[60, 20, 10, 255]);
                    }
                    1 | 2 => {
                        van[o..o + 4].copy_from_slice(&[255, 255, 255, 255]);
                        sh2e[o..o + 4].copy_from_slice(&[0, 0, 0, 255]);
                    }
                    _ => {
                        van[o..o + 4].copy_from_slice(&[30, 140, 200, 255]);
                        sh2e[o..o + 4].copy_from_slice(&[15, 70, 100, 255]);
                    }
                }
            }
        }
        assert!(repair_4k_black_gutter_bleed(&mut sh2e, w, h, &van, w, h));
        for y in 0..h {
            let a_off = (y * w) * 4;
            let b_off = (y * w + 3) * 4;
            assert_eq!(
                &sh2e[a_off..a_off + 3],
                &[120, 40, 20],
                "sub-tile A at x=0 must not be clobbered by sub-tile B"
            );
            assert_eq!(
                &sh2e[b_off..b_off + 3],
                &[30, 140, 200],
                "sub-tile B at x=3 must not be clobbered by sub-tile A"
            );
        }
    }

    #[test]
    fn patch_dirty_bc3_blocks_leaves_untouched_blocks_bit_identical() {
        let (w, h) = (8, 4);
        let mut orig = vec![0u8; w * h * 4];
        for y in 0..h {
            for x in 0..w {
                let o = (y * w + x) * 4;
                orig[o..o + 4].copy_from_slice(if x < 4 {
                    &[40, 30, 20, 255]
                } else {
                    &[180, 120, 60, 200]
                });
            }
        }
        let orig_bc3 = crate::formats::dxt::encode_dxt_rgba(&orig, w, h, 5);
        let mut patched_bc3 = orig_bc3.clone();
        // Mutate only block 0 (x=0..4); block 1 (x=4..8) stays untouched.
        let mut repaired = orig.clone();
        repaired[0..3].copy_from_slice(&[90, 85, 85]);
        patch_dirty_bc3_blocks_in_place(&mut patched_bc3, &orig, &repaired, w, h);
        assert_ne!(
            &patched_bc3[0..16],
            &orig_bc3[0..16],
            "dirty block 0 must be re-encoded"
        );
        assert_eq!(
            &patched_bc3[16..32],
            &orig_bc3[16..32],
            "untouched block 1 must remain bit-identical"
        );
    }
}
