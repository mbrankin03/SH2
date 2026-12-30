//! Unit tests for Reverse-Z perspective projection depth precision (`SH2-234`).

use super::perspective_rh_reverse_z;

#[test]
fn reverse_z_projection_maps_near_to_one_far_to_zero_and_recovers_view_z() {
    let near = 8.0_f32;
    let far = 11_000.0_f32;
    let proj = perspective_rh_reverse_z(75.0_f32.to_radians(), 16.0 / 9.0, near, far);
    let inv_proj = proj.inverse();

    let clip_near = proj * glam::Vec4::new(0.0, 0.0, -near, 1.0);
    let ndc_near = clip_near.z / clip_near.w;
    assert!(
        (ndc_near - 1.0).abs() < 1e-6,
        "near plane must map to 1.0 in Reverse-Z, got {ndc_near}"
    );

    let clip_far = proj * glam::Vec4::new(0.0, 0.0, -far, 1.0);
    let ndc_far = clip_far.z / clip_far.w;
    assert!(
        ndc_far.abs() < 1e-6,
        "far plane must map to 0.0 in Reverse-Z, got {ndc_far}"
    );

    for &d in &[8.0_f32, 25.0, 500.0, 2_800.0, 5_500.0, 11_000.0] {
        let clip = proj * glam::Vec4::new(0.0, 0.0, -d, 1.0);
        let ndc_z = clip.z / clip.w;
        let rec_h = inv_proj * glam::Vec4::new(0.0, 0.0, ndc_z, 1.0);
        let rec_z = (rec_h.z / rec_h.w).abs();
        assert!(
            (rec_z - d).abs() < 0.05,
            "inv_proj must reconstruct view depth {d} mm from Reverse-Z ndc={ndc_z}, got {rec_z}"
        );
    }
}

#[test]
fn reverse_z_projection_preserves_high_ulp_density_at_ca25_distances() {
    let near = 8.0_f32;
    let far = 11_000.0_f32;
    let rev = perspective_rh_reverse_z(75.0_f32.to_radians(), 16.0 / 9.0, near, far);
    let std_z = glam::Mat4::perspective_rh(75.0_f32.to_radians(), 16.0 / 9.0, near, far);

    let project_ndc_z = |m: glam::Mat4, d: f32| -> f32 {
        let c = m * glam::Vec4::new(0.0, 0.0, -d, 1.0);
        c.z / c.w
    };

    for d in [2_800.0_f32, 5_500.0_f32] {
        let rz0 = project_ndc_z(rev, d);
        let rz1 = project_ndc_z(rev, d + 1.0);
        let rev_ulps_per_mm = (rz0.to_bits() as i64 - rz1.to_bits() as i64).abs();

        let sz0 = project_ndc_z(std_z, d);
        let sz1 = project_ndc_z(std_z, d + 1.0);
        let std_ulps_per_mm = (sz0.to_bits() as i64 - sz1.to_bits() as i64).abs();

        assert!(
            rev_ulps_per_mm > 4_000,
            "Reverse-Z at d={d} mm must have >4000 ULPs/mm, got {rev_ulps_per_mm} (vs std-Z {std_ulps_per_mm})"
        );
        assert!(
            rev_ulps_per_mm > std_ulps_per_mm * 200,
            "Reverse-Z must beat std-Z by >200x at d={d} mm (rev={rev_ulps_per_mm}, std={std_ulps_per_mm})"
        );
    }
}
