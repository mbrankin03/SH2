use super::*;

/// Uncached reference distance-field + Bayer 8x8 dither glow cursor.
#[allow(clippy::too_many_arguments)]
fn draw_analytic_glow_cursor_uncached_ref(
    dst: &mut [u8],
    dst_width: usize,
    dst_height: usize,
    center_x: i32,
    center_y: i32,
    glow_width: i32,
    glow_height: i32,
    tint: [f32; 4],
) {
    let half_w = glow_width as f32 * 0.5;
    let half_h = glow_height as f32 * 0.5;
    let rx = half_w * 0.965;
    let ry = half_h * 0.965;
    let min_x = (center_x - (glow_width / 2)).max(0);
    let max_x = (center_x + (glow_width / 2)).min(dst_width as i32 - 1);
    let min_y = (center_y - (glow_height / 2)).max(0);
    let max_y = (center_y + (glow_height / 2)).min(dst_height as i32 - 1);
    const BAYER_8X8: [[f32; 8]; 8] = [
        [
            0.0 / 64.0,
            32.0 / 64.0,
            8.0 / 64.0,
            40.0 / 64.0,
            2.0 / 64.0,
            34.0 / 64.0,
            10.0 / 64.0,
            42.0 / 64.0,
        ],
        [
            48.0 / 64.0,
            16.0 / 64.0,
            56.0 / 64.0,
            24.0 / 64.0,
            50.0 / 64.0,
            18.0 / 64.0,
            58.0 / 64.0,
            26.0 / 64.0,
        ],
        [
            12.0 / 64.0,
            44.0 / 64.0,
            4.0 / 64.0,
            36.0 / 64.0,
            14.0 / 64.0,
            46.0 / 64.0,
            6.0 / 64.0,
            38.0 / 64.0,
        ],
        [
            60.0 / 64.0,
            28.0 / 64.0,
            52.0 / 64.0,
            20.0 / 64.0,
            62.0 / 64.0,
            30.0 / 64.0,
            54.0 / 64.0,
            22.0 / 64.0,
        ],
        [
            3.0 / 64.0,
            35.0 / 64.0,
            11.0 / 64.0,
            43.0 / 64.0,
            1.0 / 64.0,
            33.0 / 64.0,
            9.0 / 64.0,
            41.0 / 64.0,
        ],
        [
            51.0 / 64.0,
            19.0 / 64.0,
            59.0 / 64.0,
            27.0 / 64.0,
            49.0 / 64.0,
            17.0 / 64.0,
            57.0 / 64.0,
            25.0 / 64.0,
        ],
        [
            15.0 / 64.0,
            47.0 / 64.0,
            7.0 / 64.0,
            39.0 / 64.0,
            13.0 / 64.0,
            45.0 / 64.0,
            5.0 / 64.0,
            37.0 / 64.0,
        ],
        [
            63.0 / 64.0,
            31.0 / 64.0,
            55.0 / 64.0,
            23.0 / 64.0,
            61.0 / 64.0,
            29.0 / 64.0,
            53.0 / 64.0,
            21.0 / 64.0,
        ],
    ];
    let s_r = 255.0 * tint[0];
    let s_g = 255.0 * tint[1];
    let s_b = 255.0 * tint[2];
    let base_alpha = tint[3];

    for out_y in min_y..=max_y {
        let dy = out_y as f32 - center_y as f32;
        let ny = dy / ry;
        let ny_sq = ny * ny;
        if ny_sq >= 1.15 {
            continue;
        }
        let bayer_row = &BAYER_8X8[(out_y as usize) & 7];
        let row_offset = out_y as usize * dst_width;
        for out_x in min_x..=max_x {
            let dx = out_x as f32 - center_x as f32;
            let nx = dx / rx;
            let r_sq = nx * nx + ny_sq;
            if r_sq >= 1.15 {
                continue;
            }
            let r = r_sq.sqrt();
            if r >= 1.0 {
                continue;
            }
            let analytic_alpha = if r <= 0.25 {
                1.0f32
            } else {
                let t = (r - 0.25) / 0.75;
                (-3.5 * t.powf(1.5)).exp() * (1.0 - t * t)
            };
            if analytic_alpha <= 0.001 {
                continue;
            }
            let dither = (bayer_row[(out_x as usize) & 7] - 0.5) / 255.0;
            let s_a = ((analytic_alpha * base_alpha) + dither).clamp(0.0, 1.0);
            if s_a <= 0.004 {
                continue;
            }
            let dst_idx = (row_offset + out_x as usize) * 4;
            let d_r = dst[dst_idx] as f32;
            let d_g = dst[dst_idx + 1] as f32;
            let d_b = dst[dst_idx + 2] as f32;
            let d_a = dst[dst_idx + 3] as f32 / 255.0;
            let out_a = s_a + d_a * (1.0 - s_a);
            if out_a > 0.0 {
                dst[dst_idx] =
                    ((s_r * s_a + d_r * d_a * (1.0 - s_a)) / out_a).clamp(0.0, 255.0) as u8;
                dst[dst_idx + 1] =
                    ((s_g * s_a + d_g * d_a * (1.0 - s_a)) / out_a).clamp(0.0, 255.0) as u8;
                dst[dst_idx + 2] =
                    ((s_b * s_a + d_b * d_a * (1.0 - s_a)) / out_a).clamp(0.0, 255.0) as u8;
                dst[dst_idx + 3] = (out_a * 255.0).clamp(0.0, 255.0) as u8;
            }
        }
    }
}

#[test]
fn cached_analytic_glow_cursor_is_bit_identical_to_uncached() {
    let (w, h) = (180usize, 80usize);
    for &(cx, cy, gw, gh, tint) in &[
        (90, 40, 120, 44, [1.0, 0.95, 0.85, 0.72]),
        (95, 42, 120, 44, [0.9, 1.0, 0.95, 0.45]), // cache hit with different center & tint
        (10, 10, 81, 33, [1.0, 1.0, 1.0, 0.9]),    // clipped & odd dimensions
    ] {
        let mut cached = vec![0u8; w * h * 4];
        let mut uncached = vec![0u8; w * h * 4];
        for px in cached.as_chunks_mut::<4>().0 {
            *px = [18, 24, 30, 200];
        }
        uncached.copy_from_slice(&cached);

        ButtonSpriteSheet::draw_analytic_glow_cursor(&mut cached, w, h, cx, cy, gw, gh, tint);
        draw_analytic_glow_cursor_uncached_ref(&mut uncached, w, h, cx, cy, gw, gh, tint);
        assert_eq!(cached, uncached);
    }
}
