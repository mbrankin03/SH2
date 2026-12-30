use super::GeometryPipeline;

/// Pure CPU mirror of `apply_toksvig_specular_aa` in `pbr_world.wgsl` (`SH2-470`):
/// canonical unscaled Toksvig (2005) Blinn-Phong variance filter with `variance` clamped to
/// `[0.0, 1.0]`.
fn apply_toksvig_specular_aa_cpu(
    base_shininess: f32,
    norm_dx: [f32; 3],
    norm_dy: [f32; 3],
) -> (f32, f32) {
    let dot_sq = |v: [f32; 3]| v[0] * v[0] + v[1] * v[1] + v[2] * v[2];
    let variance = (0.5 * (dot_sq(norm_dx) + dot_sq(norm_dy))).clamp(0.0, 1.0);
    let aa_shininess = base_shininess / (1.0 + base_shininess * variance);
    let weight_scale = (aa_shininess + 2.0) / (base_shininess + 2.0);
    (aa_shininess, weight_scale)
}

#[test]
fn sh2_470_toksvig_specular_aa_boundary_values_and_wgsl_parity() {
    let wgsl = GeometryPipeline::WGSL_PBR_WORLD_FUNCTIONS;
    assert!(
        !wgsl.contains("PBR_SPEC_AA_STRENGTH"),
        "hand-tuned PBR_SPEC_AA_STRENGTH multiplier must be removed"
    );
    assert!(wgsl.contains("base_shininess / (1.0 + base_shininess * variance)"));
    assert!(wgsl.contains("(aa_shininess + 2.0) / (base_shininess + 2.0)"));

    let s = 50.0f32;
    // 1. Flat surface (`variance == 0.0`): exact identity.
    let (s0, w0) = apply_toksvig_specular_aa_cpu(s, [0.0; 3], [0.0; 3]);
    assert_eq!(s0, s);
    assert_eq!(w0, 1.0);

    // 2. Intermediate variance (`0.5 * (0.25 + 0.25) = 0.25`).
    let (s_mid, w_mid) = apply_toksvig_specular_aa_cpu(s, [0.5, 0.0, 0.0], [0.0, 0.5, 0.0]);
    let expected_s = 50.0 / (1.0 + 50.0 * 0.25);
    let expected_w = (expected_s + 2.0) / 52.0;
    assert!((s_mid - expected_s).abs() < 1e-5);
    assert!((w_mid - expected_w).abs() < 1e-5);

    // 3. Clamped variance (`> 1.0` -> clamped to `1.0`).
    let (s_hi, w_hi) = apply_toksvig_specular_aa_cpu(s, [2.0, 0.0, 0.0], [2.0, 0.0, 0.0]);
    let expected_s_hi = 50.0 / 51.0;
    let expected_w_hi = (expected_s_hi + 2.0) / 52.0;
    assert!((s_hi - expected_s_hi).abs() < 1e-5);
    assert!((w_hi - expected_w_hi).abs() < 1e-5);
}
