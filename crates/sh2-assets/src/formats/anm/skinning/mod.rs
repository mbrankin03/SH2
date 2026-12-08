//! Forward kinematics pose evaluation, matrix skinning, and frame interpolation/blending.

mod rodrigues;
#[cfg(test)]
mod tests;

pub use rodrigues::{apply_axis_angle_delta, rodrigues_matrix};

use super::math::{
    euler_to_matrix, euler_to_quat, mat4_inverse, mat4_mul, quat_hermite_slerp, quat_slerp,
    quat_to_euler, vec3_hermite_catmull_rom,
};
use super::{AnimationFrame, AnimationTrackType, BoneTransform};
use rodrigues::{
    has_valid_axis_angle_delta, interpolate_bone_rotation, interpolate_bone_translation,
};

/// Computes local parent-relative 4x4 bind transform matrices for all bones from initial bind matrices.
///
/// If bone `i` is a root bone (`parents[i] == 255`), `local[i] = initial[i]`.
/// Otherwise, `local[i] = initial[parents[i]]^{-1} * initial[i]`.
pub fn compute_bind_locals(parents: &[u8], initial: &[[[f32; 4]; 4]]) -> Vec<[[f32; 4]; 4]> {
    let n = parents.len().min(initial.len());
    let mut locals = Vec::with_capacity(n);

    for i in 0..n {
        let p = parents[i];
        if p == 255 || (p as usize) >= initial.len() {
            locals.push(initial[i]);
        } else {
            let inv_p = mat4_inverse(initial[p as usize]);
            locals.push(mat4_mul(inv_p, initial[i]));
        }
    }
    locals
}

/// Evaluates world/model-space transform matrices for each bone in a given animation frame.
///
/// Unspecified bone channels retain their local bind pose transform.
pub fn evaluate_pose(
    parents: &[u8],
    bind_locals: &[[[f32; 4]; 4]],
    frame: &AnimationFrame,
) -> Vec<[[f32; 4]; 4]> {
    let n = parents.len().min(bind_locals.len());
    let mut world = Vec::with_capacity(n);
    evaluate_pose_into(parents, bind_locals, frame, &mut world);
    world
}

/// Zero-allocation pose evaluation directly into an existing scratch vector.
pub fn evaluate_pose_into(
    parents: &[u8],
    bind_locals: &[[[f32; 4]; 4]],
    frame: &AnimationFrame,
    out_world: &mut Vec<[[f32; 4]; 4]>,
) {
    let n = parents.len().min(bind_locals.len());
    out_world.clear();
    if out_world.capacity() < n {
        out_world.reserve(n);
    }

    for i in 0..n {
        let mut loc = bind_locals[i];
        if let Some(Some(ref bone)) = frame.bones.get(i) {
            if let Some(rot) = bone.rotation {
                let rot_m = euler_to_matrix(rot);
                #[allow(clippy::needless_range_loop)]
                for r in 0..3 {
                    for c in 0..3 {
                        loc[r][c] = rot_m[r][c];
                    }
                }
            }
            if let Some(trans) = bone.translation {
                loc[0][3] = trans[0];
                loc[1][3] = trans[1];
                loc[2][3] = trans[2];
            }
        }

        let p = parents[i];
        if p == 255 || (p as usize) >= n {
            out_world.push(loc);
        } else {
            let parent_m = out_world[p as usize];
            out_world.push(mat4_mul(parent_m, loc));
        }
    }
}

/// Zero-allocation split-body pose evaluation matching `SLUS_202.28`
/// `shCharacterPlayingExecAnimeOne` (`0x0011e290`, `Chacter/m3_sc.c:926-935`) and
/// `shCharacterAnimeReconstruct` (`0x00100b10`, `Chacter/anime.c:543-552`).
pub fn evaluate_split_body_pose_into<F>(
    parents: &[u8],
    bind_locals: &[[[f32; 4]; 4]],
    lower_frame: &AnimationFrame,
    upper_frame: &AnimationFrame,
    is_lower_bone: F,
    out_world: &mut Vec<[[f32; 4]; 4]>,
) where
    F: Fn(usize) -> bool,
{
    let n = parents.len().min(bind_locals.len());
    out_world.clear();
    if out_world.capacity() < n {
        out_world.reserve(n);
    }

    let dual_pelvis_root = n > 1 && parents[0] == 255 && parents[1] == 255;
    let lower_pelvis_trans = if dual_pelvis_root {
        lower_frame
            .bones
            .get(1)
            .and_then(|b| b.as_ref())
            .and_then(|b| b.translation)
            .unwrap_or([
                bind_locals[1][0][3],
                bind_locals[1][1][3],
                bind_locals[1][2][3],
            ])
    } else {
        [0.0; 3]
    };

    for i in 0..n {
        let mut loc = bind_locals[i];
        let src_frame = if is_lower_bone(i) {
            lower_frame
        } else {
            upper_frame
        };
        if let Some(Some(ref bone)) = src_frame.bones.get(i) {
            if let Some(rot) = bone.rotation {
                let rot_m = euler_to_matrix(rot);
                #[allow(clippy::needless_range_loop)]
                for r in 0..3 {
                    for c in 0..3 {
                        loc[r][c] = rot_m[r][c];
                    }
                }
            }
            if let Some(trans) = bone.translation {
                loc[0][3] = trans[0];
                loc[1][3] = trans[1];
                loc[2][3] = trans[2];
            }
        }
        if i == 0 && dual_pelvis_root && !is_lower_bone(0) {
            loc[0][3] = lower_pelvis_trans[0];
            loc[1][3] = lower_pelvis_trans[1];
            loc[2][3] = lower_pelvis_trans[2];
        }

        let p = parents[i];
        if p == 255 || (p as usize) >= n {
            out_world.push(loc);
        } else {
            let parent_m = out_world[p as usize];
            out_world.push(mat4_mul(parent_m, loc));
        }
    }
}

/// Evaluates world/model-space transform matrices for a split-body pose combining lower-body
/// locomotion and upper-body combat frames (`SLUS_202.28` `0x0011e290` / `0x00100b10`).
pub fn evaluate_split_body_pose<F>(
    parents: &[u8],
    bind_locals: &[[[f32; 4]; 4]],
    lower_frame: &AnimationFrame,
    upper_frame: &AnimationFrame,
    is_lower_bone: F,
) -> Vec<[[f32; 4]; 4]>
where
    F: Fn(usize) -> bool,
{
    let n = parents.len().min(bind_locals.len());
    let mut world = Vec::with_capacity(n);
    evaluate_split_body_pose_into(
        parents,
        bind_locals,
        lower_frame,
        upper_frame,
        is_lower_bone,
        &mut world,
    );
    world
}

/// Computes final skinning matrices ($M_{skin} = M_{world} \cdot M_{initial}^{-1}$) for each bone.
pub fn compute_skin_matrices(
    world_matrices: &[[[f32; 4]; 4]],
    initial_matrices: &[[[f32; 4]; 4]],
) -> Vec<[[f32; 4]; 4]> {
    let n = world_matrices.len().min(initial_matrices.len());
    let mut skin = Vec::with_capacity(n);
    for i in 0..n {
        let inv_init = mat4_inverse(initial_matrices[i]);
        skin.push(mat4_mul(world_matrices[i], inv_init));
    }
    skin
}

/// Zero-allocation in-place computation of skinning matrices using pre-inverted bind pose matrices.
pub fn compute_skin_matrices_with_inv_into(
    world_matrices: &[[[f32; 4]; 4]],
    inv_initial_matrices: &[[[f32; 4]; 4]],
    out_skin: &mut Vec<[[f32; 4]; 4]>,
) {
    let n = world_matrices.len().min(inv_initial_matrices.len());
    out_skin.clear();
    if out_skin.capacity() < n {
        out_skin.reserve(n);
    }
    for i in 0..n {
        out_skin.push(mat4_mul(world_matrices[i], inv_initial_matrices[i]));
    }
}

/// Computes final skinning matrices using pre-inverted bind pose matrices.
pub fn compute_skin_matrices_with_inv(
    world_matrices: &[[[f32; 4]; 4]],
    inv_initial_matrices: &[[[f32; 4]; 4]],
) -> Vec<[[f32; 4]; 4]> {
    let n = world_matrices.len().min(inv_initial_matrices.len());
    let mut skin = Vec::with_capacity(n);
    for i in 0..n {
        skin.push(mat4_mul(world_matrices[i], inv_initial_matrices[i]));
    }
    skin
}

/// Interpolates two ZYX Euler rotation triplets $(R_x, R_y, R_z)$ along the shortest
/// $SO(3)$ geodesic arc using unit quaternion Spherical Linear Interpolation (Slerp).
#[inline]
pub fn slerp_euler_zyx(ra: [f32; 3], rb: [f32; 3], alpha: f32) -> [f32; 3] {
    if alpha <= 0.0 {
        return ra;
    }
    if alpha >= 1.0 {
        return rb;
    }
    let qa = euler_to_quat(ra);
    let qb = euler_to_quat(rb);
    quat_to_euler(quat_slerp(qa, qb, alpha))
}

/// Interpolates four consecutive ZYX Euler rotation triplets $(r_0, r_1, r_2, r_3)$
/// using $C^1$ Spherical Cubic Hermite / Squad quaternion interpolation for $\alpha \in [0, 1]$
/// between $r_1$ and $r_2$.
#[inline]
pub fn hermite_slerp_euler_zyx(
    r0: [f32; 3],
    r1: [f32; 3],
    r2: [f32; 3],
    r3: [f32; 3],
    alpha: f32,
) -> [f32; 3] {
    if alpha <= 0.0 {
        return r1;
    }
    if alpha >= 1.0 {
        return r2;
    }
    let q0 = euler_to_quat(r0);
    let q1 = euler_to_quat(r1);
    let q2 = euler_to_quat(r2);
    let q3 = euler_to_quat(r3);
    quat_to_euler(quat_hermite_slerp(q0, q1, q2, q3, alpha))
}

/// Zero-allocation variant of [`interpolate_frames`] writing into a pre-allocated [`AnimationFrame`] buffer.
///
/// Honors `.anm` track types `3..=6` Rodrigues `axis_angle_delta` and Case 6 `next_translation`
/// (`SLUS_202.28` `shExec` `0x001002c0` / `shCharacterAnimeReconstruct` `0x00100b10` / `sh2pc.exe`
/// `FUN_0054fdc0` `0x0054fdc0`), and uses unit quaternion Slerp (`slerp_euler_zyx`) for standard
/// track types `1..=2` across 120–240 Hz+ sub-frame steps.
pub fn interpolate_frames_into(
    frame_a: &AnimationFrame,
    frame_b: &AnimationFrame,
    alpha: f32,
    out: &mut AnimationFrame,
) {
    let bone_count = frame_a.bones.len().max(frame_b.bones.len());
    out.bones.clear();
    if out.bones.capacity() < bone_count {
        out.bones.reserve(bone_count - out.bones.capacity());
    }

    let alpha = alpha.clamp(0.0, 1.0);

    for i in 0..bone_count {
        let b_a = frame_a.bones.get(i).and_then(|x| x.as_ref());
        let b_b = frame_b.bones.get(i).and_then(|x| x.as_ref());

        match (b_a, b_b) {
            (Some(a), Some(b)) => {
                let rot = interpolate_bone_rotation(a, b, alpha);
                let trans = interpolate_bone_translation(a, b, alpha);
                out.bones.push(Some(BoneTransform {
                    rotation: rot,
                    translation: trans,
                    next_translation: a.next_translation,
                    axis_angle_delta: a.axis_angle_delta,
                    nibble_flag: a.nibble_flag,
                    track_type: a.track_type,
                }));
            }
            (Some(a), None) => {
                let rot = match (a.rotation, has_valid_axis_angle_delta(a.axis_angle_delta)) {
                    (Some(ra), Some(delta)) => Some(apply_axis_angle_delta(ra, delta, alpha)),
                    (r, _) => r,
                };
                let inv_alpha = 1.0 - alpha;
                let trans = match (a.translation, a.next_translation) {
                    (Some(ta), Some(tn)) => Some([
                        ta[0] * inv_alpha + tn[0] * alpha,
                        ta[1] * inv_alpha + tn[1] * alpha,
                        ta[2] * inv_alpha + tn[2] * alpha,
                    ]),
                    (t, _) => t,
                };
                out.bones.push(Some(BoneTransform {
                    rotation: rot,
                    translation: trans,
                    next_translation: a.next_translation,
                    axis_angle_delta: a.axis_angle_delta,
                    nibble_flag: a.nibble_flag,
                    track_type: a.track_type,
                }));
            }
            (None, Some(b)) => out.bones.push(Some(b.clone())),
            (None, None) => out.bones.push(None),
        }
    }
}

/// Zero-allocation 4-keyframe $C^1$ Spherical Cubic Hermite / Squad bone interpolation
/// between `frame_1` and `frame_2` using neighboring tangent frames `frame_0` and `frame_3`.
///
/// When `frame_1` carries an explicit `.anm` Case `3..=6` Rodrigues `axis_angle_delta` or
/// Case 6 `DualTranslationAndRotation` `next_translation`, applies the exact PS2/PC sub-frame
/// transform (`shCharacterAnimeReconstruct` `0x00100b10`) while preserving Squad/Catmull-Rom
/// interpolation for standard Case `1..=2` keyframes at 120–240 Hz+.
pub fn interpolate_frames_hermite_into(
    frame_0: &AnimationFrame,
    frame_1: &AnimationFrame,
    frame_2: &AnimationFrame,
    frame_3: &AnimationFrame,
    alpha: f32,
    out: &mut AnimationFrame,
) {
    let bone_count = frame_1.bones.len().max(frame_2.bones.len());
    out.bones.clear();
    if out.bones.capacity() < bone_count {
        out.bones.reserve(bone_count - out.bones.capacity());
    }

    let alpha = alpha.clamp(0.0, 1.0);
    let inv_alpha = 1.0 - alpha;

    for i in 0..bone_count {
        let b0 = frame_0.bones.get(i).and_then(|x| x.as_ref());
        let b1 = frame_1.bones.get(i).and_then(|x| x.as_ref());
        let b2 = frame_2.bones.get(i).and_then(|x| x.as_ref());
        let b3 = frame_3.bones.get(i).and_then(|x| x.as_ref());

        match (b1, b2) {
            (Some(a), Some(b)) => {
                let rot = if let (Some(r1), Some(delta)) =
                    (a.rotation, has_valid_axis_angle_delta(a.axis_angle_delta))
                {
                    Some(apply_axis_angle_delta(r1, delta, alpha))
                } else {
                    match (a.rotation, b.rotation) {
                        (Some(r1), Some(r2)) => {
                            let r0 = b0.and_then(|x| x.rotation).unwrap_or(r1);
                            let r3 = b3.and_then(|x| x.rotation).unwrap_or(r2);
                            Some(hermite_slerp_euler_zyx(r0, r1, r2, r3, alpha))
                        }
                        (Some(r1), None) => Some(r1),
                        (None, Some(r2)) => Some(r2),
                        (None, None) => None,
                    }
                };
                let trans =
                    if let (AnimationTrackType::DualTranslationAndRotation, Some(ta), Some(tn)) =
                        (a.track_type, a.translation, a.next_translation)
                    {
                        Some([
                            ta[0] * inv_alpha + tn[0] * alpha,
                            ta[1] * inv_alpha + tn[1] * alpha,
                            ta[2] * inv_alpha + tn[2] * alpha,
                        ])
                    } else {
                        match (a.translation, b.translation) {
                            (Some(t1), Some(t2)) => {
                                let t0 = b0.and_then(|x| x.translation).unwrap_or(t1);
                                let t3 = b3.and_then(|x| x.translation).unwrap_or(t2);
                                Some(vec3_hermite_catmull_rom(t0, t1, t2, t3, alpha))
                            }
                            (Some(t1), None) => Some(t1),
                            (None, Some(t2)) => Some(t2),
                            (None, None) => None,
                        }
                    };
                out.bones.push(Some(BoneTransform {
                    rotation: rot,
                    translation: trans,
                    next_translation: a.next_translation,
                    axis_angle_delta: a.axis_angle_delta,
                    nibble_flag: a.nibble_flag,
                    track_type: a.track_type,
                }));
            }
            (Some(a), None) => out.bones.push(Some(a.clone())),
            (None, Some(b)) => out.bones.push(Some(b.clone())),
            (None, None) => out.bones.push(None),
        }
    }
}

/// Evaluates 4-keyframe $C^1$ Spherical Cubic Hermite / Squad interpolation between `frame_1` and `frame_2`.
pub fn interpolate_frames_hermite(
    frame_0: &AnimationFrame,
    frame_1: &AnimationFrame,
    frame_2: &AnimationFrame,
    frame_3: &AnimationFrame,
    alpha: f32,
) -> AnimationFrame {
    let bone_count = frame_1.bones.len().max(frame_2.bones.len());
    let mut out = AnimationFrame {
        bones: Vec::with_capacity(bone_count),
    };
    interpolate_frames_hermite_into(frame_0, frame_1, frame_2, frame_3, alpha, &mut out);
    out
}

/// Blends `prev_frame` (weight `1.0 - alpha`) into `target` (weight `alpha`) in-place
/// with zero heap allocations using unit quaternion Slerp for rotations.
pub fn blend_frame_in_place(prev_frame: &AnimationFrame, alpha: f32, target: &mut AnimationFrame) {
    let alpha = alpha.clamp(0.0, 1.0);
    let inv_alpha = 1.0 - alpha;
    for (i, target_bone) in target.bones.iter_mut().enumerate() {
        let b_a = prev_frame.bones.get(i).and_then(|x| x.as_ref());
        let b_b = target_bone.take();
        *target_bone = match (b_a, b_b) {
            (Some(a), Some(b)) => {
                let rot = match (a.rotation, b.rotation) {
                    (Some(ra), Some(rb)) => Some(slerp_euler_zyx(ra, rb, alpha)),
                    (Some(ra), None) => Some(ra),
                    (None, Some(rb)) => Some(rb),
                    (None, None) => None,
                };
                let trans = match (a.translation, b.translation) {
                    (Some(ta), Some(tb)) => Some([
                        ta[0] * inv_alpha + tb[0] * alpha,
                        ta[1] * inv_alpha + tb[1] * alpha,
                        ta[2] * inv_alpha + tb[2] * alpha,
                    ]),
                    (Some(ta), None) => Some(ta),
                    (None, Some(tb)) => Some(tb),
                    (None, None) => None,
                };
                Some(BoneTransform {
                    rotation: rot,
                    translation: trans,
                    next_translation: b.next_translation,
                    axis_angle_delta: b.axis_angle_delta,
                    nibble_flag: b.nibble_flag,
                    track_type: b.track_type,
                })
            }
            (Some(a), None) => Some(a.clone()),
            (None, Some(b)) => Some(b),
            (None, None) => None,
        };
    }
}

/// Interpolates between two animation frames using Rodrigues `axis_angle_delta` / Case 6
/// `next_translation` when present, or unit quaternion Slerp and linear translation lerp.
pub fn interpolate_frames(
    frame_a: &AnimationFrame,
    frame_b: &AnimationFrame,
    alpha: f32,
) -> AnimationFrame {
    let bone_count = frame_a.bones.len().max(frame_b.bones.len());
    let mut out = AnimationFrame {
        bones: Vec::with_capacity(bone_count),
    };
    interpolate_frames_into(frame_a, frame_b, alpha, &mut out);
    out
}
