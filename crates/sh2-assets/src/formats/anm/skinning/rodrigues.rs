//! Exact 1:1 PS2/PC Rodrigues axis-angle sub-frame rotation and Case 6 `next_translation`
//! interpolation matching `SLUS_202.28` `shExec` (`0x001002c0`), `shCharacterAnimeReconstruct`
//! (`0x00100b10`, `Chacter/anime.c:503-526`), and `sh2pc.exe` `FUN_0054fdc0` (`0x0054fdc0`).

use super::super::math::{euler_to_matrix, quat_to_euler};
use super::super::{AnimationTrackType, BoneTransform};
use super::slerp_euler_zyx;

/// Computes the $3 \times 3$ row-major Rodrigues rotation matrix $R(\hat{u}, \theta)$ for axis
/// `axis` and angle `angle_rad` (radians).
///
/// Exact 1:1 parity with `SLUS_202.28` `shCharacterAnimeReconstruct` (`0x00100b10`,
/// `Chacter/anime.c:507-518`, transposed from PS2 VU0 column-major `fStack_50..fStack_28`
/// to `sh2-assets` row-major convention):
/// - $R_{00} = c + (1 - c) u_x^2$, $R_{01} = (1 - c) u_x u_y - u_z s$, $R_{02} = (1 - c) u_x u_z + u_y s$
/// - $R_{10} = (1 - c) u_x u_y + u_z s$, $R_{11} = c + (1 - c) u_y^2$, $R_{12} = (1 - c) u_y u_z - u_x s$
/// - $R_{20} = (1 - c) u_x u_z - u_y s$, $R_{21} = (1 - c) u_y u_z + u_x s$, $R_{22} = c + (1 - c) u_z^2$
///
/// Returns the $3 \times 3$ identity matrix if `axis` is degenerate (length $\le 10^{-6}$).
#[inline]
#[must_use]
pub fn rodrigues_matrix(axis: [f32; 3], angle_rad: f32) -> [[f32; 3]; 3] {
    let len_sq = axis[0] * axis[0] + axis[1] * axis[1] + axis[2] * axis[2];
    if len_sq <= 1e-12 || angle_rad.abs() <= 1e-7 {
        return [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
    }
    let inv_len = 1.0 / len_sq.sqrt();
    let ux = axis[0] * inv_len;
    let uy = axis[1] * inv_len;
    let uz = axis[2] * inv_len;

    let (s, c) = angle_rad.sin_cos();
    let omc = 1.0 - c;

    let ux2 = ux * ux;
    let uy2 = uy * uy;
    let uz2 = uz * uz;
    let uxy = ux * uy;
    let uyz = uy * uz;
    let uzx = uz * ux;

    [
        [c + omc * ux2, omc * uxy - uz * s, omc * uzx + uy * s],
        [omc * uxy + uz * s, c + omc * uy2, omc * uyz - ux * s],
        [omc * uzx - uy * s, omc * uyz + ux * s, c + omc * uz2],
    ]
}

/// Multiplies two $3 \times 3$ row-major matrices $C = A \cdot B$.
#[inline]
fn mat3_mul(a: [[f32; 3]; 3], b: [[f32; 3]; 3]) -> [[f32; 3]; 3] {
    let mut out = [[0.0; 3]; 3];
    for r in 0..3 {
        for c in 0..3 {
            out[r][c] = a[r][0] * b[0][c] + a[r][1] * b[1][c] + a[r][2] * b[2][c];
        }
    }
    out
}

/// Extracts ZYX Euler angles $(R_x, R_y, R_z)$ in radians from a row-major $3 \times 3$ rotation matrix.
#[inline]
pub(super) fn matrix3_to_euler_zyx(m: [[f32; 3]; 3]) -> [f32; 3] {
    let sin_y = (-m[2][0]).clamp(-1.0, 1.0);
    if sin_y.abs() < 0.999_999 {
        let ry = sin_y.asin();
        let rx = m[2][1].atan2(m[2][2]);
        let rz = m[1][0].atan2(m[0][0]);
        [rx, ry, rz]
    } else {
        // Convert through unit quaternion fallback only if needed; standard gimbal formula matches `quat_to_euler`.
        let ry = std::f32::consts::FRAC_PI_2.copysign(sin_y);
        let rx = (-m[1][2]).atan2(m[1][1]);
        let _ = quat_to_euler;
        [rx, ry, 0.0]
    }
}

/// Applies the `.anm` track types `3..=6` Rodrigues `axis_angle_delta = [ax, ay, az, angle_rad]`
/// to `base_euler` at sub-frame fraction `alpha` $\in [0.0, 1.0]$.
///
/// Matches `SLUS_202.28` `shExec` (`0x001002c0`, `Chacter/anime.c:372-393`) +
/// `shCharacterAnimeReconstruct` (`0x00100b10`, `Chacter/anime.c:505-519`):
/// $R_{\text{out}} = R_{\text{base}} \cdot R_{\text{Rodrigues}}(\hat{u}, \theta \cdot \alpha)$.
#[inline]
#[must_use]
pub fn apply_axis_angle_delta(base_euler: [f32; 3], axis_angle: [f32; 4], alpha: f32) -> [f32; 3] {
    let t = alpha.clamp(0.0, 1.0);
    let angle = axis_angle[3] * t;
    let axis = [axis_angle[0], axis_angle[1], axis_angle[2]];
    let len_sq = axis[0] * axis[0] + axis[1] * axis[1] + axis[2] * axis[2];
    if len_sq <= 1e-12 || angle.abs() <= 1e-7 {
        return base_euler;
    }
    let r_base = euler_to_matrix(base_euler);
    let r_delta = rodrigues_matrix(axis, angle);
    matrix3_to_euler_zyx(mat3_mul(r_base, r_delta))
}

/// Returns `true` when `delta` carries a non-degenerate Rodrigues axis-angle rotation.
#[inline]
pub(super) fn has_valid_axis_angle_delta(delta: Option<[f32; 4]>) -> Option<[f32; 4]> {
    let d = delta?;
    let len_sq = d[0] * d[0] + d[1] * d[1] + d[2] * d[2];
    if len_sq > 1e-12 && d[3].abs() > 1e-7 {
        Some(d)
    } else {
        None
    }
}

/// Interpolates bone rotation between `a` and `b` at sub-frame `alpha`, honoring `.anm` Case `3..=6`
/// Rodrigues `axis_angle_delta` (`shExec` `0x001002c0` / `shCharacterAnimeReconstruct` `0x00100b10`)
/// when present, and falling back to shortest-arc quaternion Slerp (`slerp_euler_zyx`).
#[inline]
pub(super) fn interpolate_bone_rotation(
    a: &BoneTransform,
    b: &BoneTransform,
    alpha: f32,
) -> Option<[f32; 3]> {
    if let (Some(ra), Some(delta)) = (a.rotation, has_valid_axis_angle_delta(a.axis_angle_delta)) {
        return Some(apply_axis_angle_delta(ra, delta, alpha));
    }
    match (a.rotation, b.rotation) {
        (Some(ra), Some(rb)) => Some(slerp_euler_zyx(ra, rb, alpha)),
        (Some(ra), None) => Some(ra),
        (None, Some(rb)) => Some(rb),
        (None, None) => None,
    }
}

/// Interpolates bone translation between `a` and `b` at sub-frame `alpha`, honoring `.anm` Case 6
/// (`DualTranslationAndRotation`) `next_translation` (`shExec` `0x001002c0:305-345`,
/// `sh2pc.exe` `FUN_0054fdc0:8607-8653`, `shCharacterAnimeReconstruct` `0x00100b10:520-526`).
#[inline]
pub(super) fn interpolate_bone_translation(
    a: &BoneTransform,
    b: &BoneTransform,
    alpha: f32,
) -> Option<[f32; 3]> {
    let inv_alpha = 1.0 - alpha;
    // Case 6 (`DualTranslationAndRotation`) stores an explicit sub-frame target translation
    // in `param_2[0x28..0x2a]` (`next_translation`) distinct from the next frame block.
    if a.track_type == AnimationTrackType::DualTranslationAndRotation {
        if let (Some(ta), Some(tn)) = (a.translation, a.next_translation) {
            return Some([
                ta[0] * inv_alpha + tn[0] * alpha,
                ta[1] * inv_alpha + tn[1] * alpha,
                ta[2] * inv_alpha + tn[2] * alpha,
            ]);
        }
    }
    match (a.translation, b.translation) {
        (Some(ta), Some(tb)) => Some([
            ta[0] * inv_alpha + tb[0] * alpha,
            ta[1] * inv_alpha + tb[1] * alpha,
            ta[2] * inv_alpha + tb[2] * alpha,
        ]),
        (Some(ta), None) => {
            if let Some(tn) = a.next_translation {
                Some([
                    ta[0] * inv_alpha + tn[0] * alpha,
                    ta[1] * inv_alpha + tn[1] * alpha,
                    ta[2] * inv_alpha + tn[2] * alpha,
                ])
            } else {
                Some(ta)
            }
        }
        (None, Some(tb)) => Some(tb),
        (None, None) => None,
    }
}
