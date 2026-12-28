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
