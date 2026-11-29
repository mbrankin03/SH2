//! Euler, quaternion, Catmull-Rom / SQUAD interpolation, and 4x4 matrix math for `.anm` bones.

/// Evaluates a 3x3 rotation matrix from ZYX Euler angles $(R_x, R_y, R_z)$ in radians:
/// $R = R_z \cdot R_y \cdot R_x$.
pub fn euler_to_matrix(angles: [f32; 3]) -> [[f32; 3]; 3] {
    let [rx, ry, rz] = angles;
    let (cx, sx) = (rx.cos(), rx.sin());
    let (cy, sy) = (ry.cos(), ry.sin());
    let (cz, sz) = (rz.cos(), rz.sin());

    [
        [cz * cy, cz * sy * sx - sz * cx, cz * sy * cx + sz * sx],
        [sz * cy, sz * sy * sx + cz * cx, sz * sy * cx - cz * sx],
        [-sy, cy * sx, cy * cx],
    ]
}

/// Converts ZYX Euler angles $(R_x, R_y, R_z)$ in radians ($R = R_z \cdot R_y \cdot R_x$)
/// into a unit quaternion $[x, y, z, w]$.
#[inline]
pub fn euler_to_quat(angles: [f32; 3]) -> [f32; 4] {
    let [rx, ry, rz] = angles;
    let (sx, cx) = (0.5 * rx).sin_cos();
    let (sy, cy) = (0.5 * ry).sin_cos();
    let (sz, cz) = (0.5 * rz).sin_cos();

    quat_normalize([
        sx * cy * cz - cx * sy * sz,
        cx * sy * cz + sx * cy * sz,
        cx * cy * sz - sx * sy * cz,
        cx * cy * cz + sx * sy * sz,
    ])
}

/// Evaluates a $3 \times 3$ rotation matrix from a unit quaternion $[x, y, z, w]$.
#[inline]
pub fn quat_to_matrix(q: [f32; 4]) -> [[f32; 3]; 3] {
    let [x, y, z, w] = quat_normalize(q);
    let xx = x * x;
    let yy = y * y;
    let zz = z * z;
    let xy = x * y;
    let xz = x * z;
    let yz = y * z;
    let wx = w * x;
    let wy = w * y;
    let wz = w * z;

    [
        [1.0 - 2.0 * (yy + zz), 2.0 * (xy - wz), 2.0 * (xz + wy)],
        [2.0 * (xy + wz), 1.0 - 2.0 * (xx + zz), 2.0 * (yz - wx)],
        [2.0 * (xz - wy), 2.0 * (yz + wx), 1.0 - 2.0 * (xx + yy)],
    ]
}

/// Extracts ZYX Euler angles $(R_x, R_y, R_z)$ in radians from a unit quaternion $[x, y, z, w]$.
#[inline]
pub fn quat_to_euler(q: [f32; 4]) -> [f32; 3] {
    let m = quat_to_matrix(q);
    let sin_y = (-m[2][0]).clamp(-1.0, 1.0);
    if sin_y.abs() < 0.999_999 {
        let ry = sin_y.asin();
        let rx = m[2][1].atan2(m[2][2]);
        let rz = m[1][0].atan2(m[0][0]);
        [rx, ry, rz]
    } else {
        let ry = std::f32::consts::FRAC_PI_2.copysign(sin_y);
        let rx = (-m[1][2]).atan2(m[1][1]);
        [rx, ry, 0.0]
    }
}

/// Normalizes a quaternion $[x, y, z, w]$ to unit length.
#[inline]
pub fn quat_normalize(q: [f32; 4]) -> [f32; 4] {
    let len_sq = q[0] * q[0] + q[1] * q[1] + q[2] * q[2] + q[3] * q[3];
    if len_sq > 1e-12 {
        let inv = 1.0 / len_sq.sqrt();
        [q[0] * inv, q[1] * inv, q[2] * inv, q[3] * inv]
    } else {
        [0.0, 0.0, 0.0, 1.0]
    }
}

/// Hamilton product $a \otimes b$ for quaternions $[x, y, z, w]$.
#[inline]
pub fn quat_mul(a: [f32; 4], b: [f32; 4]) -> [f32; 4] {
    [
        a[3] * b[0] + a[0] * b[3] + a[1] * b[2] - a[2] * b[1],
        a[3] * b[1] - a[0] * b[2] + a[1] * b[3] + a[2] * b[0],
        a[3] * b[2] + a[0] * b[1] - a[1] * b[0] + a[2] * b[3],
        a[3] * b[3] - a[0] * b[0] - a[1] * b[1] - a[2] * b[2],
    ]
}

/// Conjugate (inverse for unit quaternions) $[-x, -y, -z, w]$.
#[inline]
pub fn quat_conjugate(q: [f32; 4]) -> [f32; 4] {
    [-q[0], -q[1], -q[2], q[3]]
}

/// Ensures `target` lies on the same $S^3$ hemisphere as `reference` ($\text{dot} \ge 0$).
#[inline]
pub fn quat_align_hemisphere(reference: [f32; 4], target: [f32; 4]) -> [f32; 4] {
    let dot = reference[0] * target[0]
        + reference[1] * target[1]
        + reference[2] * target[2]
        + reference[3] * target[3];
    if dot < 0.0 {
        [-target[0], -target[1], -target[2], -target[3]]
    } else {
        target
    }
}

/// Spherical Linear Interpolation (Slerp) along the shortest geodesic arc on $SO(3)$.
#[inline]
pub fn quat_slerp(qa: [f32; 4], qb: [f32; 4], alpha: f32) -> [f32; 4] {
    let t = alpha.clamp(0.0, 1.0);
    let qb = quat_align_hemisphere(qa, qb);
    let dot = (qa[0] * qb[0] + qa[1] * qb[1] + qa[2] * qb[2] + qa[3] * qb[3]).clamp(-1.0, 1.0);

    if dot > 0.9995 {
        let inv_t = 1.0 - t;
        return quat_normalize([
            qa[0] * inv_t + qb[0] * t,
            qa[1] * inv_t + qb[1] * t,
            qa[2] * inv_t + qb[2] * t,
            qa[3] * inv_t + qb[3] * t,
        ]);
    }

    let theta_0 = dot.acos();
    let theta = theta_0 * t;
    let sin_theta = theta.sin();
    let sin_theta_0 = theta_0.sin();

    let s0 = theta.cos() - dot * sin_theta / sin_theta_0;
    let s1 = sin_theta / sin_theta_0;

    quat_normalize([
        qa[0] * s0 + qb[0] * s1,
        qa[1] * s0 + qb[1] * s1,
        qa[2] * s0 + qb[2] * s1,
        qa[3] * s0 + qb[3] * s1,
    ])
}

#[inline]
fn quat_ln(q: [f32; 4]) -> [f32; 3] {
    let v_len = (q[0] * q[0] + q[1] * q[1] + q[2] * q[2]).sqrt();
    let w = q[3].clamp(-1.0, 1.0);
    if v_len > 1e-6 {
        let scale = v_len.atan2(w) / v_len;
        [q[0] * scale, q[1] * scale, q[2] * scale]
    } else {
        [q[0], q[1], q[2]]
    }
}

#[inline]
fn quat_exp(v: [f32; 3]) -> [f32; 4] {
    let theta = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    if theta > 1e-6 {
        let scale = theta.sin() / theta;
        [v[0] * scale, v[1] * scale, v[2] * scale, theta.cos()]
    } else {
        quat_normalize([v[0], v[1], v[2], 1.0])
    }
}

#[inline]
fn quat_squad_tangent(q_prev: [f32; 4], q_curr: [f32; 4], q_next: [f32; 4]) -> [f32; 4] {
    let q_prev = quat_align_hemisphere(q_curr, q_prev);
    let q_next = quat_align_hemisphere(q_curr, q_next);
    let inv_curr = quat_conjugate(q_curr);
    let log_prev = quat_ln(quat_mul(inv_curr, q_prev));
    let log_next = quat_ln(quat_mul(inv_curr, q_next));
    let avg = [
        -0.25 * (log_prev[0] + log_next[0]),
        -0.25 * (log_prev[1] + log_next[1]),
        -0.25 * (log_prev[2] + log_next[2]),
    ];
    quat_normalize(quat_mul(q_curr, quat_exp(avg)))
}

/// Spherical Cubic Hermite / Squad quaternion interpolation across 4 consecutive keyframes
/// $(q_0, q_1, q_2, q_3)$ for parameter $\alpha \in [0, 1]$ between $q_1$ and $q_2$.
#[inline]
pub fn quat_hermite_slerp(
    q0: [f32; 4],
    q1: [f32; 4],
    q2: [f32; 4],
    q3: [f32; 4],
    alpha: f32,
) -> [f32; 4] {
    let t = alpha.clamp(0.0, 1.0);
    let q1 = quat_normalize(q1);
    let q2 = quat_align_hemisphere(q1, quat_normalize(q2));
    let q0 = quat_align_hemisphere(q1, quat_normalize(q0));
    let q3 = quat_align_hemisphere(q2, quat_normalize(q3));

    let s1 = quat_squad_tangent(q0, q1, q2);
    let s2 = quat_squad_tangent(q1, q2, q3);

    let slerp_q = quat_slerp(q1, q2, t);
    let slerp_s = quat_slerp(s1, s2, t);
    quat_slerp(slerp_q, slerp_s, 2.0 * t * (1.0 - t))
}

/// Cubic Catmull-Rom / Hermite spline interpolation for 3D bone translations.
#[inline]
pub fn vec3_hermite_catmull_rom(
    p0: [f32; 3],
    p1: [f32; 3],
    p2: [f32; 3],
    p3: [f32; 3],
    alpha: f32,
) -> [f32; 3] {
    let t = alpha.clamp(0.0, 1.0);
    let t2 = t * t;
    let t3 = t2 * t;
    let mut out = [0.0; 3];
    for k in 0..3 {
        let m1 = 0.5 * (p2[k] - p0[k]);
        let m2 = 0.5 * (p3[k] - p1[k]);
        out[k] = (2.0 * t3 - 3.0 * t2 + 1.0) * p1[k]
            + (t3 - 2.0 * t2 + t) * m1
            + (-2.0 * t3 + 3.0 * t2) * p2[k]
            + (t3 - t2) * m2;
    }
    out
}

/// Row-major 4x4 matrix multiplication: $C = A \cdot B$.
#[inline]
pub fn mat4_mul(a: [[f32; 4]; 4], b: [[f32; 4]; 4]) -> [[f32; 4]; 4] {
    let mut out = [[0.0; 4]; 4];
    for r in 0..4 {
        for c in 0..4 {
            out[r][c] =
                a[r][0] * b[0][c] + a[r][1] * b[1][c] + a[r][2] * b[2][c] + a[r][3] * b[3][c];
        }
    }
    out
}

/// Inverts a standard affine $4 \times 4$ transformation matrix (row-major).
#[inline]
pub fn mat4_inverse(m: [[f32; 4]; 4]) -> [[f32; 4]; 4] {
    // Treat upper 3x3 as rotation/scale and translation column
    let a00 = m[0][0];
    let a01 = m[0][1];
    let a02 = m[0][2];
    let a10 = m[1][0];
    let a11 = m[1][1];
    let a12 = m[1][2];
    let a20 = m[2][0];
    let a21 = m[2][1];
    let a22 = m[2][2];

    let det3 = a00 * (a11 * a22 - a12 * a21) - a01 * (a10 * a22 - a12 * a20)
        + a02 * (a10 * a21 - a11 * a20);

    if det3.abs() < 1e-8 {
        // Fallback to identity if degenerate
        return [
            [1.0, 0.0, 0.0, 0.0],
            [0.0, 1.0, 0.0, 0.0],
            [0.0, 0.0, 1.0, 0.0],
            [0.0, 0.0, 0.0, 1.0],
        ];
    }

    let inv_det = 1.0 / det3;
    let r00 = (a11 * a22 - a12 * a21) * inv_det;
    let r01 = (a02 * a21 - a01 * a22) * inv_det;
    let r02 = (a01 * a12 - a02 * a11) * inv_det;

    let r10 = (a12 * a20 - a10 * a22) * inv_det;
    let r11 = (a00 * a22 - a02 * a20) * inv_det;
    let r12 = (a02 * a10 - a00 * a12) * inv_det;

    let r20 = (a10 * a21 - a11 * a20) * inv_det;
    let r21 = (a01 * a20 - a00 * a21) * inv_det;
    let r22 = (a00 * a11 - a01 * a10) * inv_det;

    let tx = m[0][3];
    let ty = m[1][3];
    let tz = m[2][3];

    let itx = -(r00 * tx + r01 * ty + r02 * tz);
    let ity = -(r10 * tx + r11 * ty + r12 * tz);
    let itz = -(r20 * tx + r21 * ty + r22 * tz);

    [
        [r00, r01, r02, itx],
        [r10, r11, r12, ity],
        [r20, r21, r22, itz],
        [0.0, 0.0, 0.0, 1.0],
    ]
}
