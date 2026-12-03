use super::*;

#[test]
fn fill_rect_opaque_and_translucent_match_blend_pixel_exactly() {
    type FillCase = ([u8; 4], (usize, usize, usize, usize), [u8; 4]);
    let cases: &[FillCase] = &[
        // Full-width opaque fill over colored background
        ([10, 20, 30, 180], (0, 0, 32, 24), [0, 0, 0, 255]),
        // Partial opaque fill
        ([40, 80, 120, 255], (5, 3, 17, 11), [210, 140, 60, 255]),
        // Translucent fill over transparent background
        ([0, 0, 0, 0], (2, 4, 20, 15), [100, 180, 240, 96]),
        // Translucent fill over existing semi-transparent pixels
        ([50, 90, 130, 140], (4, 2, 18, 16), [220, 60, 40, 110]),
        // Zero-alpha no-op
        ([12, 34, 56, 200], (0, 0, 32, 24), [255, 255, 255, 0]),
    ];

    for &(bg, (x0, y0, w, h), fg) in cases {
        let mut fast = TextRasterizer::new(32, 24);
        let mut ref_r = TextRasterizer::new(32, 24);
        for y in 0..24 {
            for x in 0..32 {
                fast.blend_pixel(x, y, bg);
                ref_r.blend_pixel(x, y, bg);
            }
        }

        fast.fill_rect(x0, y0, w, h, fg);
        let x1 = (x0 + w).min(ref_r.width);
        let y1 = (y0 + h).min(ref_r.height);
        for y in y0..y1 {
            for x in x0..x1 {
                ref_r.blend_pixel(x, y, fg);
            }
        }
        assert_eq!(fast.pixels, ref_r.pixels);
    }
}

#[test]
fn blit_rgba_subrect_scaled_matches_blit_overlay_triangles() {
    let (sw, sh) = (16usize, 16usize);
    let mut src = vec![0u8; sw * sh * 4];
    for y in 0..sh {
        for x in 0..sw {
            let o = (y * sw + x) * 4;
            src[o] = (x * 16) as u8;
            src[o + 1] = (y * 16) as u8;
            src[o + 2] = ((x + y) * 8) as u8;
            src[o + 3] = if (x + y) % 3 == 0 {
                255
            } else if (x + y) % 3 == 1 {
                160
            } else {
                0
            };
        }
    }

    for &alpha_mul in &[1.0f32, 0.65f32] {
        let mut fast = TextRasterizer::new(64, 48);
        let mut ref_r = TextRasterizer::new(64, 48);
        fast.fill_rect(0, 0, 64, 48, [24, 28, 32, 255]);
        ref_r.fill_rect(0, 0, 64, 48, [24, 28, 32, 255]);

        let (x0, y0, x1, y1) = (8.0f32, 6.0f32, 52.0f32, 42.0f32);
        let (u0, v0, u1, v1) = (0.125f32, 0.25f32, 0.875f32, 0.9375f32);
        fast.blit_rgba_subrect_scaled((x0, y0, x1, y1), (u0, v0, u1, v1), &src, sw, sh, alpha_mul);

        // Exact per-pixel axis-aligned reference (single blend per pixel, no triangle diagonal double-blend)
        let a_scale = alpha_mul.clamp(0.0, 1.0);
        for y in 0..48usize {
            let py = y as f32 + 0.5;
            if py < y0 || py > y1 {
                continue;
            }
            let v = (v0 + ((py - y0) / (y1 - y0)) * (v1 - v0)).clamp(0.0, 1.0);
            let sy = ((v * sh as f32).floor() as usize).min(sh - 1);
            for x in 0..64usize {
                let px = x as f32 + 0.5;
                if px < x0 || px > x1 {
                    continue;
                }
                let u = (u0 + ((px - x0) / (x1 - x0)) * (u1 - u0)).clamp(0.0, 1.0);
                let sx = ((u * sw as f32).floor() as usize).min(sw - 1);
                let s_ofs = (sy * sw + sx) * 4;
                let sa = (src[s_ofs + 3] as f32 * a_scale).round() as u8;
                if sa > 0 {
                    ref_r.blend_pixel(x, y, [src[s_ofs], src[s_ofs + 1], src[s_ofs + 2], sa]);
                }
            }
        }

        assert_eq!(
            fast.pixels, ref_r.pixels,
            "blit_rgba_subrect_scaled differed from reference at alpha_mul={alpha_mul}"
        );
    }

    // Also verify exact match against `blit_overlay_triangles` for fully opaque textures
    let mut opaque_src = src.clone();
    for px in opaque_src.as_chunks_mut::<4>().0 {
        px[3] = 255;
    }
    let mut fast_op = TextRasterizer::new(64, 48);
    let mut tri_op = TextRasterizer::new(64, 48);
    let (x0, y0, x1, y1) = (8.0f32, 6.0f32, 52.0f32, 42.0f32);
    let (u0, v0, u1, v1) = (0.125f32, 0.25f32, 0.875f32, 0.9375f32);
    fast_op.blit_rgba_subrect_scaled((x0, y0, x1, y1), (u0, v0, u1, v1), &opaque_src, sw, sh, 1.0);
    let tris = [
        (x0, y0, u0, v0),
        (x1, y0, u1, v0),
        (x1, y1, u1, v1),
        (x0, y0, u0, v0),
        (x1, y1, u1, v1),
        (x0, y1, u0, v1),
    ];
    tri_op.blit_overlay_triangles(&tris, &opaque_src, sw, sh, 1.0);
    assert_eq!(fast_op.pixels, tri_op.pixels);
}
