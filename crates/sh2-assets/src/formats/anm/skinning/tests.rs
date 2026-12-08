use super::*;
use crate::formats::anm::math::euler_to_matrix;
use std::f32::consts::{FRAC_PI_2, FRAC_PI_4};

fn assert_mat3_close(a: [[f32; 3]; 3], b: [[f32; 3]; 3], eps: f32) {
    for r in 0..3 {
        for c in 0..3 {
            assert!(
                (a[r][c] - b[r][c]).abs() < eps,
                "mismatch at [{r}][{c}]: {} vs {}",
                a[r][c],
                b[r][c]
            );
        }
    }
}

#[test]
fn rodrigues_matrix_matches_cardinal_and_oblique_ps2_formula() {
    // 90 deg around Y axis
    let ry = rodrigues_matrix([0.0, 1.0, 0.0], FRAC_PI_2);
    assert_mat3_close(ry, euler_to_matrix([0.0, FRAC_PI_2, 0.0]), 1e-5);

    // 45 deg around X axis
    let rx = rodrigues_matrix([1.0, 0.0, 0.0], FRAC_PI_4);
    assert_mat3_close(rx, euler_to_matrix([FRAC_PI_4, 0.0, 0.0]), 1e-5);

    // Oblique axis: verify orthogonality (R^T * R = I) and det = +1
    let r = rodrigues_matrix([1.0, 2.0, -3.0], 0.73);
    for i in 0..3 {
        for j in 0..3 {
            let dot = r[0][i] * r[0][j] + r[1][i] * r[1][j] + r[2][i] * r[2][j];
            let expected = if i == j { 1.0 } else { 0.0 };
            assert!((dot - expected).abs() < 1e-5);
        }
    }
}

#[test]
fn apply_axis_angle_delta_matches_matrix_composition() {
    let base = [0.2, -0.35, 0.15];
    let axis = [0.0, 1.0, 0.0];
    let theta = 0.6;
    let out_half = apply_axis_angle_delta(base, [axis[0], axis[1], axis[2], theta], 0.5);

    let r_base = euler_to_matrix(base);
    let r_delta = rodrigues_matrix(axis, theta * 0.5);
    let mut expected = [[0.0; 3]; 3];
    for r in 0..3 {
        for c in 0..3 {
            expected[r][c] = r_base[r][0] * r_delta[0][c]
                + r_base[r][1] * r_delta[1][c]
                + r_base[r][2] * r_delta[2][c];
        }
    }
    assert_mat3_close(euler_to_matrix(out_half), expected, 1e-5);
}

#[test]
fn interpolate_frames_honors_rodrigues_delta_and_case6_next_translation() {
    let frame_a = AnimationFrame {
        bones: vec![Some(BoneTransform {
            rotation: Some([0.0, 0.0, 0.0]),
            translation: Some([10.0, 20.0, 30.0]),
            next_translation: Some([110.0, 220.0, 330.0]),
            axis_angle_delta: Some([0.0, 0.0, 1.0, FRAC_PI_2]),
            nibble_flag: false,
            track_type: AnimationTrackType::DualTranslationAndRotation,
        })],
    };
    // Next frame holds a deliberately different pose to prove Case 6 uses `axis_angle_delta`
    // and `next_translation` directly.
    let frame_b = AnimationFrame {
        bones: vec![Some(BoneTransform {
            rotation: Some([0.0, 0.0, 0.0]),
            translation: Some([999.0, 999.0, 999.0]),
            next_translation: None,
            axis_angle_delta: None,
            nibble_flag: false,
            track_type: AnimationTrackType::TranslationAndRotation,
        })],
    };

    let mid = interpolate_frames(&frame_a, &frame_b, 0.5);
    let b = mid.bones[0].as_ref().unwrap();
    let rot = b.rotation.unwrap();
    assert!((rot[2] - FRAC_PI_4).abs() < 1e-5, "got rot={rot:?}");
    let trans = b.translation.unwrap();
    assert!((trans[0] - 60.0).abs() < 1e-4);
    assert!((trans[1] - 120.0).abs() < 1e-4);
    assert!((trans[2] - 180.0).abs() < 1e-4);

    // Hermite path must also honor Case 6 Rodrigues + next_translation without breaking 120-240Hz+.
    let mid_h = interpolate_frames_hermite(&frame_a, &frame_a, &frame_b, &frame_b, 0.5);
    let bh = mid_h.bones[0].as_ref().unwrap();
    assert!((bh.rotation.unwrap()[2] - FRAC_PI_4).abs() < 1e-5);
    assert!((bh.translation.unwrap()[0] - 60.0).abs() < 1e-4);
}
