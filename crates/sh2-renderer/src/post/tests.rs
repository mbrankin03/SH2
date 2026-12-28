use super::*;

#[test]
fn test_post_uniforms_layout_and_size() {
    assert_eq!(std::mem::size_of::<PostUniforms>(), 96);
    let default = PostUniforms::default();
    assert_eq!(default.frame_count, 0);
    assert_eq!(default.exposure, 1.0);
    assert_eq!(default.grain_intensity, 1.0);
    assert_eq!(default.dof_strength, 0.0);
    assert_eq!(default.motion_blur_strength, 0.0);
    assert_eq!(default.photo_params, [0.0, 0.0, 0.0, 0.0]);
    // ACES is OFF by default for strict 1:1 Vanilla PS2 parity
    assert_eq!(default.flags & POST_FLAG_ACES_TONEMAP, 0);
    assert_ne!(default.flags & POST_FLAG_PS2_LCG_NOISE, 0);
}

#[test]
fn test_post_uniforms_pod_roundtrip() {
    let uniforms = PostUniforms {
        time: 12.34,
        grain_intensity: 0.8,
        exposure: 1.25,
        frame_count: 742,
        dof_tap_offset_px: [1.5, -1.5],
        dof_strength: 0.85,
        motion_blur_strength: 0.45,
        flags: POST_FLAG_ACES_TONEMAP | POST_FLAG_PS2_LCG_NOISE,
        glow_threshold: 0.6,
        glow_strength: 0.35,
        glow_step_px: 2.0,
        fade_rgba: [1.0, 0.0, 0.0, 0.5],
        dof_focus_params: [450.0, 0.75, 0.0, 2.0],
        photo_params: [0.35, 0.0, 0.0, 0.0],
    };

    let bytes = bytemuck::bytes_of(&uniforms);
    let back: &PostUniforms = bytemuck::from_bytes(bytes);
    assert_eq!(&uniforms, back);

    assert_eq!(std::mem::size_of::<PostUniformsGpu>(), 512);
    let gpu = PostUniformsGpu::from_uniforms(&uniforms);
    assert_eq!(gpu.base, uniforms);
    let expected_near = compute_swap_soft_9pass_kernel_7x7(0.75);
    for (i, &w) in expected_near.iter().enumerate() {
        assert_eq!(gpu.dof_kernel_near[i / 4][i % 4], w);
    }
    // Center tap for `fix_alpha = 0.0` (far plane) is `1.0`, all others `0.0`.
    assert_eq!(gpu.dof_kernel_far[24 / 4][24 % 4], 1.0);
    assert_eq!(gpu.dof_kernel_far[0][0], 0.0);
}

#[test]
fn test_post_wgsl_has_no_uncited_filter_constants() {
    let src = PostProcessPipeline::WGSL_SHADER;
    assert!(src.contains("PS2_NOISE_VTX_MODULATE"));
    assert!(src.contains("PS2_NOISE_BLEND_WEIGHT"));
    assert!(src.contains("PS2_NOISE_TILES_Y"));
    assert!(src.contains("PS2_VIRTUAL_HEIGHT_PX"));
    assert!(src.contains("PS2_SWAP_SUBPIXEL_BIAS_PX"));
    assert!(src.contains("mix(ldr, cs_srgb, grain_weight)"));
    assert!(src.contains("srgb_to_linear_channel"));
    assert!(src.contains("linear_to_srgb_channel"));
    assert!(src.contains("base_cs_srgb * post.exposure"));
    assert!(!src.contains("POST_FLAG_FIRE_HEAT_HAZE"));
    assert!(!src.contains("0.05 * post.grain_intensity"));
    assert!(!src.contains("1.0 / 9.0"));
    assert!(!src.contains("* 0.30"));
    assert!(!src.contains("* 0.20"));
    assert!(!src.contains("0.015"));
    assert!(!src.contains("0.85"));
}

#[test]
fn ps2_noise_clut_into_matches_allocating_path_bit_for_bit() {
    let mut gen_ref = Ps2NoiseGenerator::new(0x1234_5678);
    let mut gen_fast = Ps2NoiseGenerator::new(0x1234_5678);
    let mut scratch = Box::new([0u8; PS2_NOISE_TEX_SIZE * PS2_NOISE_TEX_SIZE]);

    for _ in 0..3 {
        let expected = decode_ps2_noise_clut_128x128(&gen_ref.generate_128x128());
        gen_fast.generate_128x128_clut_into(&mut scratch);
        assert_eq!(gen_ref.seed, gen_fast.seed);
        assert_eq!(expected.as_slice(), scratch.as_slice());
    }
}

#[test]
fn sh2_431_linear_aces_preserves_blacks_and_prevents_midtone_fog_boost() {
    // True black & negative subtractive shadow values must never invert or lift (`SH2-268`).
    assert_eq!(evaluate_aces_tonemap_srgb([0.0, 0.0, 0.0]), [0.0, 0.0, 0.0]);
    assert_eq!(
        evaluate_aces_tonemap_srgb([-0.5, -0.1, -0.001]),
        [0.0, 0.0, 0.0]
    );

    // Day clear/fog `0x46` (70/255) and `cc75` clear/fog `0x7d` (125/255) must preserve exact
    // 1:1 PS2 display luminance without inflating (pre-`SH2-431` inflated 70->104, 125->156)
    // and without ACES toe darkening (`SH2-431` crushed 70->45.9, `SH2-435`).
    let day_fog = 70.0 / 255.0;
    let cc75_fog = 125.0 / 255.0;
    let out_day = evaluate_aces_tonemap_srgb([day_fog; 3])[0];
    let out_cc75 = evaluate_aces_tonemap_srgb([cc75_fog; 3])[0];
    assert!(
        (out_day - day_fog).abs() < 1e-5,
        "day fog 70/255 expected exact 1:1 70.0/255, got {:.3}/255",
        out_day * 255.0
    );
    assert!(
        (out_cc75 - cc75_fog).abs() < 1e-5,
        "cc75 fog 125/255 expected exact 1:1 125.0/255, got {:.3}/255",
        out_cc75 * 255.0
    );

    // Strictly monotonic across SDR + HDR highlight headroom.
    let samples = [
        0.0, 0.01, 0.05, 0.1, 0.18, 0.25, 0.38, 0.5, 0.75, 1.0, 1.5, 2.0, 4.0,
    ];
    let mut prev = -1.0_f32;
    for s in samples {
        let y = evaluate_aces_tonemap_srgb([s; 3])[0];
        assert!(
            y >= prev && y <= 1.0,
            "non-monotonic at s={s}: {y} < {prev}"
        );
        prev = y;
    }
    assert!(
        evaluate_aces_tonemap_srgb([2.0; 3])[0] > evaluate_aces_tonemap_srgb([1.0; 3])[0],
        "HDR headroom above 1.0 must smoothly roll off above SDR white"
    );
}

#[test]
fn sh2_435_shoulder_tonemap_preserves_shadows_midtones_and_rolls_off_hdr() {
    // Dark horror room shadows (`ps09`, `ps21`, `ru25`, `hp137`: 0.004..0.05) and daytime fog
    // midtones (`ob01`: 0.18, 0.38) are below `TONEMAP_SHOULDER_KNEE` (`0.76` linear = `~0.886`
    // sRGB) and must pass through 1:1 without any ACES toe crush.
    for s in [0.004_f32, 0.01, 0.05, 0.18, 0.38, 0.75, 0.85] {
        let out = evaluate_aces_tonemap_srgb([s; 3])[0];
        assert!(
            (out - s).abs() < 1e-5,
            "expected exact 1:1 pass-through at s={s}, got {out}"
        );
    }

    // Highlight shoulder golden vectors (C1 hyperbolic roll-off above `TONEMAP_SHOULDER_KNEE=0.76`):
    // - `1.0` SDR white -> linear `0.76 + 0.24 * (0.24 / 0.48) = 0.88` -> sRGB `~0.9453` (`241.05/255`)
    // - `2.0` HDR hotspot -> linear `~0.9784` -> sRGB `~0.9907` (`252.64/255`)
    // - `4.0` HDR muzzle flash -> linear `~0.9921` -> sRGB `~0.9965` (`254.11/255`)
    let y1 = evaluate_aces_tonemap_srgb([1.0; 3])[0];
    let y2 = evaluate_aces_tonemap_srgb([2.0; 3])[0];
    let y4 = evaluate_aces_tonemap_srgb([4.0; 3])[0];
    assert!(
        (y1 - 0.9453).abs() < 0.001,
        "s=1.0 expected ~0.9453, got {y1}"
    );
    assert!(
        (y2 - 0.9907).abs() < 0.001,
        "s=2.0 expected ~0.9907, got {y2}"
    );
    assert!(
        (y4 - 0.9965).abs() < 0.001,
        "s=4.0 expected ~0.9965, got {y4}"
    );
    assert!(y1 < y2 && y2 < y4 && y4 < 1.0);
}
