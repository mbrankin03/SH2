use super::*;

#[test]
fn brightness_lut_matches_slus_001757b0() {
    let expected = [0x4b, 0x5a, 0x6e, 0x80, 0x8c, 0x9b, 0xb4, 0xdc];
    for (lvl, &byte) in expected.iter().enumerate() {
        assert_eq!(ps2_brightness_byte(lvl as u8), byte);
    }
    // Out of range defaults to 0x80 (1.0)
    assert_eq!(ps2_brightness_byte(8), 0x80);
    assert_eq!(ps2_brightness_byte(255), 0x80);
    assert!((ps2_brightness_scale(3) - 1.0).abs() < 1e-6);
    assert!((ps2_brightness_scale(0) - 75.0 / 128.0).abs() < 1e-6);
    assert!((ps2_brightness_scale(7) - 220.0 / 128.0).abs() < 1e-6);
}

#[test]
fn lcg_noise_128x128_matches_slus_00177c50() {
    let mut gen = Ps2NoiseGenerator::new(0);
    let buf = gen.generate_128x128();
    assert_eq!(buf.len(), 128 * 128);
    // Verify exact first 4 LCG steps written into word 0xfff (last 4 bytes of buffer):
    let u1 = 0u32.wrapping_mul(0x19660d).wrapping_add(0x3c6ef35f);
    let u2 = u1.wrapping_mul(0x19660d).wrapping_add(0x3c6ef35f);
    let u3 = u2.wrapping_mul(0x19660d).wrapping_add(0x3c6ef35f);
    let u4 = u3.wrapping_mul(0x19660d).wrapping_add(0x3c6ef35f);
    let expected_word = ((u1 >> 24) << 24) | ((u2 >> 24) << 16) | ((u3 >> 24) << 8) | (u4 >> 24);
    let last_word = u32::from_le_bytes(buf[buf.len() - 4..].try_into().unwrap());
    assert_eq!(last_word, expected_word);

    // Verify 4x4 tiling repeats across quadrants of a 512x512 screen
    let q0 = sample_ps2_noise_tiled_4x4(&buf, 17, 23, 512, 512);
    let q1 = sample_ps2_noise_tiled_4x4(&buf, 17 + 128, 23, 512, 512);
    let q2 = sample_ps2_noise_tiled_4x4(&buf, 17, 23 + 128, 512, 512);
    assert_eq!(q0, q1);
    assert_eq!(q0, q2);

    // Verify PSMT4 CLUT decode (`noise_clut` 0x002ab5c0) produces only 0x00 or 0x18 texels
    let clut_decoded = decode_ps2_noise_clut_128x128(&buf);
    assert_eq!(clut_decoded.len(), 128 * 128);
    assert!(clut_decoded.iter().all(|&v| v == 0x00 || v == 0x18));
    assert_eq!(PS2_NOISE_VERTEX_RGB, 0xe6);
    assert_eq!(PS2_NOISE_BLEND_FIX, 0x60);
}

#[test]
fn swap_soft_and_glow_soft_offsets_and_gs_regs() {
    // Odd 3x3 with step_param = 2 -> step = 8: [-12, -4, +4]
    assert_eq!(compute_swap_tap_offsets_12_4(3, 2), vec![-12, -4, 4]);
    // Even 2x2 with step_param = 2 -> step = 8, half_step = 4: [-16, 0]
    assert_eq!(compute_swap_tap_offsets_12_4(2, 2), vec![-16, 0]);

    let soft = SwapSoftParams {
        grid_n: 3,
        step_param: 2,
        blend_alpha: 0x40,
        aref: 0x20,
        test_mode: SwapSoftTestMode::Near,
    };
    assert_eq!(soft.gs_alpha_1(), 0x0000_0040_0000_0064);
    assert_eq!(soft.gs_test_1(), 0x0003_820d);

    let glow = SwapGlowSoftParams {
        grid_n: 3,
        blend_alpha: 0x30,
        aref: 0x60,
        step_param: 2,
    };
    assert_eq!(glow.gs_alpha_1(), 0x0000_0030_0000_0068);
    assert_eq!(glow.gs_test_1(), 0x0003_860b);
}

#[test]
fn swap_soft_9pass_kernel_7x7_matches_slus_001785e0_golden_vectors() {
    // 1. Identity when `fix_alpha == 0.0`
    let id = compute_swap_soft_9pass_kernel_7x7(0.0);
    assert_eq!(id[24], 1.0);
    assert!(id.iter().enumerate().all(|(i, &w)| i == 24 || w == 0.0));

    // 2. Exact energy conservation (`sum == 1.0`) across all PS2 FIX alpha weights
    for fix_byte in [0u8, 1, 16, 32, 48, 64, 96, 128] {
        let k = compute_swap_soft_9pass_kernel_7x7((fix_byte as f32) / 128.0);
        let sum: f32 = k.iter().sum();
        assert!(
            (sum - 1.0).abs() < 1e-5,
            "9-pass Swap_Soft must conserve energy for fix_byte={fix_byte} (sum={sum})"
        );
        assert!(k.iter().all(|&w| w >= 0.0));
    }

    // 3. `first_toilet` Frame 1 far plane (`fix_alpha = 48/128 = 0.375`):
    //    9 ping-pong passes spread 83.4% of energy outside center across 33 non-zero taps.
    let k48 = compute_swap_soft_9pass_kernel_7x7(48.0 / 128.0);
    assert!((k48[24] - 0.1663).abs() < 1e-3, "center={}", k48[24]);
    let nz48 = k48.iter().filter(|&&w| w > 1e-4).count();
    assert_eq!(nz48, 33);

    // 4. `first_toilet` Frame 615 near plane (`fix_alpha = 96/128 = 0.750`):
    //    9 ping-pong passes spread 87.2% of energy outside center across 33 non-zero taps.
    let k96 = compute_swap_soft_9pass_kernel_7x7(96.0 / 128.0);
    assert!((k96[24] - 0.1284).abs() < 1e-3, "center={}", k96[24]);
    let nz96 = k96.iter().filter(|&&w| w > 1e-4).count();
    assert_eq!(nz96, 33);

    // 5. Verify exact 2D convolution sign (`coord - delta`) against direct 9-pass ping-pong
    //    execution of `sh2gfw_Swap_Soft` (`0x001785e0`) on an asymmetric 13×13 test signal.
    const W: usize = 13;
    const H: usize = 13;
    let mut signal = [0.0f32; W * H];
    // Asymmetric ramp + off-center impulse so 180° PSF rotation produces a distinct result.
    signal[5 * W + 6] = 1.0;
    signal[6 * W + 8] = 0.6;
    signal[8 * W + 5] = 0.3;

    let alpha = 96.0 / 128.0;
    let mut buf_a = signal;
    let mut buf_b = signal;
    let mut write_to_b = true;
    for iy in -1i32..=1 {
        for ix in -1i32..=1 {
            let mut next = [0.0f32; W * H];
            let (src, dst) = if write_to_b {
                (&buf_a, &buf_b)
            } else {
                (&buf_b, &buf_a)
            };
            for y in 0..H as i32 {
                for x in 0..W as i32 {
                    let sy = y - iy;
                    let sx = x - ix;
                    let s = if (0..H as i32).contains(&sy) && (0..W as i32).contains(&sx) {
                        src[(sy as usize) * W + (sx as usize)]
                    } else {
                        0.0
                    };
                    let idx = (y as usize) * W + (x as usize);
                    next[idx] = (1.0 - alpha) * dst[idx] + alpha * s;
                }
            }
            if write_to_b {
                buf_b = next;
            } else {
                buf_a = next;
            }
            write_to_b = !write_to_b;
        }
    }
    let direct_center = buf_b[6 * W + 6];

    let mut conv_minus = 0.0f32;
    let mut corr_plus = 0.0f32;
    for dy in -3i32..=3 {
        for dx in -3i32..=3 {
            let w = k96[((dy + 3) * 7 + (dx + 3)) as usize];
            conv_minus += w * signal[((6 - dy) as usize) * W + ((6 - dx) as usize)];
            corr_plus += w * signal[((6 + dy) as usize) * W + ((6 + dx) as usize)];
        }
    }
    assert!(
        (conv_minus - direct_center).abs() < 1e-5,
        "Convolution (coord - delta) must match direct 9-pass ping-pong (conv={conv_minus}, direct={direct_center})"
    );
    assert!(
        (corr_plus - direct_center).abs() > 1e-3,
        "Cross-correlation (coord + delta) must differ on asymmetric signal (corr={corr_plus}, direct={direct_center})"
    );
}

#[test]
fn filter_retain_pause_freeze_and_fades() {
    let mut retain = FilterRetainState {
        active_cmd: 6,
        saved_cmd: 0,
        retain_frame: 0,
    };
    retain.set_pause_retain();
    assert!(retain.is_frozen());
    assert_eq!(retain.saved_cmd, 6);
    // Frame 0 uses brightness LUT (level 5 -> 0x9b), frame 1 uses neutral 0x80
    assert_eq!(retain.step_retain_tint(5), [0x9b, 0x9b, 0x9b]);
    assert_eq!(retain.step_retain_tint(5), [0x80, 0x80, 0x80]);
    retain.reset_pause_retain();
    assert!(!retain.is_frozen());
    assert_eq!(retain.active_cmd, 6);

    // Black fade out & red fade in golden vectors
    assert_eq!(Ps2FadeKind::FadeOutBlack.evaluate_alpha_u8(0, 30), 0);
    assert_eq!(Ps2FadeKind::FadeOutBlack.evaluate_alpha_u8(15, 30), 64);
    assert_eq!(Ps2FadeKind::FadeOutBlack.evaluate_alpha_u8(30, 30), 128);
    assert_eq!(Ps2FadeKind::FadeInRed.evaluate_alpha_u8(0, 30), 128);
    assert_eq!(Ps2FadeKind::FadeInRed.evaluate_alpha_u8(30, 30), 0);
    assert_eq!(Ps2FadeKind::FadeInRed.color_rgb(), [1.0, 0.0, 0.0]);
    assert_eq!(Ps2FadeKind::FadeOutWhite.color_rgb(), [1.0, 1.0, 1.0]);
}

#[test]
fn filter_blur_framerate_independent_half_life() {
    // PS2 30 Hz (`enSetBlur` `0x00146c30` -> `0x60 = 96 / 128.0 = 0.75`).
    let a30 = ps2_filter_blur_alpha_for_dt(PS2_FILTER_BLUR_EN_ALPHA_U8, 1.0 / 30.0);
    assert!((a30 - 0.75).abs() < 1e-6);

    // At 60 Hz, two frames must decay identically to one 30 Hz PS2 frame.
    let a60 = ps2_filter_blur_alpha_for_dt(PS2_FILTER_BLUR_EN_ALPHA_U8, 1.0 / 60.0);
    assert!((a60 * a60 - 0.75).abs() < 1e-5);

    // At 120 Hz, four frames must decay identically to one 30 Hz PS2 frame.
    let a120 = ps2_filter_blur_alpha_for_dt(PS2_FILTER_BLUR_EN_ALPHA_U8, 1.0 / 120.0);
    assert!((a120.powi(4) - 0.75).abs() < 1e-5);

    assert_eq!(ps2_filter_blur_alpha_for_dt(0, 1.0 / 30.0), 0.0);
    assert_eq!(ps2_filter_blur_alpha_for_dt(128, 1.0 / 30.0), 1.0);
}
