//! Row-major skeletal bone rotation helpers for procedural neck/head look-at
//! (`SLUS_202.28` `shCharacterAnimePartsControl` `0x00100a40`, `Chacter/anime.c:415-429`).

use glam::Quat;
use sh2_assets::formats::anm::{mat4_inverse, mat4_mul, quat_to_matrix};

/// Pre-multiplies a row-major 3x3 rotation `rot_3x3` into the upper-left 3x3 block of `mat`
/// (`M_new[0..3][0..3] = rot_3x3 * M[0..3][0..3]`), preserving translation `M[0..3][3]` verbatim
/// (`SLUS_202.28` `shCharacterAnimePartsControl` `0x00100a40`, `Chacter/anime.c:415-429`:
/// `sceVu0MulMatrix(param_2 + 0x10, auStack_90, param_2 + 0x10)`).
///
/// Pre-multiplication applies the rotation in model space rather than bone-local space (in retail
/// `lll_jms.mdl` / `hhh_jms.mdl` bones 8 & 15 and `lll_mar.mdl` bones 6 & 9, bone-local axes are
/// rotated 90 degrees around Z relative to model space).
#[inline]
pub(crate) fn compose_row_major_rot3(mat: &mut [[f32; 4]; 4], rot_3x3: [[f32; 3]; 3]) {
    let orig = *mat;
    for r in 0..3 {
        for c in 0..3 {
            mat[r][c] = rot_3x3[r][0] * orig[0][c]
                + rot_3x3[r][1] * orig[1][c]
                + rot_3x3[r][2] * orig[2][c];
        }
    }
}

/// Returns `true` if `idx` has `ancestor` anywhere in its `parents` chain (`255` = root).
#[inline]
pub(crate) fn is_descendant_of(mut idx: usize, ancestor: usize, parents: &[u8]) -> bool {
    let mut depth = 0usize;
    while idx < parents.len() && depth < parents.len() {
        let p = parents[idx];
        if p == 255 {
            return false;
        }
        let p_usize = p as usize;
        if p_usize == ancestor {
            return true;
        }
        idx = p_usize;
        depth += 1;
    }
    false
}

/// Applies a model-space yaw/pitch rotation directly to a local bone matrix slot in `locals`.
pub(crate) fn apply_bone_yaw_pitch(
    locals: &mut [[[f32; 4]; 4]],
    bone: usize,
    yaw: f32,
    pitch: f32,
) {
    let Some(slot) = locals.get_mut(bone) else {
        return;
    };
    let rot_delta = Quat::from_euler(glam::EulerRot::YXZ, yaw, pitch, 0.0);
    let rot_3x3 = quat_to_matrix(rot_delta.to_array());
    compose_row_major_rot3(slot, rot_3x3);
}

/// Applies a model-space yaw/pitch rotation around `bone`'s pivot in evaluated `pose_world`
/// matrices and propagates the pivot transform to all descendant bones in `parents`.
pub(crate) fn apply_pose_bone_yaw_pitch(
    pose_world: &mut [[[f32; 4]; 4]],
    parents: &[u8],
    bone: usize,
    yaw: f32,
    pitch: f32,
) {
    if bone >= pose_world.len() {
        return;
    }
    let w_old = pose_world[bone];
    let mut w_new = w_old;
    let rot_delta = Quat::from_euler(glam::EulerRot::YXZ, yaw, pitch, 0.0);
    let rot_3x3 = quat_to_matrix(rot_delta.to_array());
    compose_row_major_rot3(&mut w_new, rot_3x3);

    let pivot_xform = mat4_mul(w_new, mat4_inverse(w_old));
    pose_world[bone] = w_new;

    for (idx, slot) in pose_world.iter_mut().enumerate() {
        if idx != bone && is_descendant_of(idx, bone, parents) {
            *slot = mat4_mul(pivot_xform, *slot);
        }
    }
}
