//! Player world/mirror skinning matrix assembly and combat bone/weapon socket extraction
//! (`shUpdateWeaponMatrixAfterAnime` `0x00120120`, `shGetJamesWeaponPos` `0x00120220`,
//! `shGetJamesFootPos` `0x00110b60`).

use crate::state::AppState;

use super::{reflect_skin_matrix_across_x, ER01_MIRROR_WALL_X};

/// Builds world-space skinning matrices (plus optional `er01` planar mirror reflections)
/// from `world_mat` and model-space `skin_scratch` into the destination scratch buffers.
pub(super) fn push_world_and_mirror_skin_matrices(
    world_mat: [[f32; 4]; 4],
    skin_scratch: &[[[f32; 4]; 4]],
    build_mirror: bool,
    skin_out: &mut Vec<[[f32; 4]; 4]>,
    mirror_out: &mut Vec<[[f32; 4]; 4]>,
) {
    skin_out.reserve(skin_scratch.len());
    mirror_out.clear();
    if build_mirror {
        mirror_out.reserve(skin_scratch.len());
    }
    for m_skin in skin_scratch {
        let combined = mul4(world_mat, *m_skin);
        skin_out.push(combined);
        if build_mirror {
            mirror_out.push(reflect_skin_matrix_across_x(combined, ER01_MIRROR_WALL_X));
        }
    }
}

/// Populates James's Kick (`0x1e` = 30), Tramp/Stomp (`0x1a` = 26), and Chest world bone poses
/// for `shGetJamesFootPos` (`SLUS_202.28` `0x00110b60`) and flashlight anchoring.
pub(super) fn update_james_combat_bone_poses(
    world_mat: [[f32; 4]; 4],
    pose_scratch: &[[[f32; 4]; 4]],
    dst: &mut sh2_core::combat::PlayerCombatBonePose,
) {
    if let Some((pos, rot)) = extract_world_bone_pose(
        world_mat,
        pose_scratch,
        sh2_core::combat::JAMES_KICK_BONE_INDEX,
    ) {
        dst.kick_bone_pos = Some(pos);
        dst.kick_bone_rot = Some(rot);
    }
    if let Some((pos, rot)) = extract_world_bone_pose(
        world_mat,
        pose_scratch,
        sh2_core::combat::JAMES_TRAMP_BONE_INDEX,
    ) {
        dst.tramp_bone_pos = Some(pos);
        dst.tramp_bone_rot = Some(rot);
    }
    if let Some((pos, rot)) = extract_world_bone_pose(
        world_mat,
        pose_scratch,
        sh2_core::timing::FlashlightSweepState::JAMES_CHEST_BONE_INDEX,
    ) {
        dst.chest_bone_pos = Some(pos);
        dst.chest_bone_rot = Some(rot);
    }
}

/// Multiplies two 4x4 row-major matrices.
#[inline]
fn mul4(a: [[f32; 4]; 4], b: [[f32; 4]; 4]) -> [[f32; 4]; 4] {
    let mut out = [[0.0f32; 4]; 4];
    for r in 0..4 {
        for col in 0..4 {
            out[r][col] = a[r][0] * b[0][col]
                + a[r][1] * b[1][col]
                + a[r][2] * b[2][col]
                + a[r][3] * b[3][col];
        }
    }
    out
}

/// Extracts world-space `(position, rotation_3x3)` for a single evaluated bone index.
#[inline]
pub(super) fn extract_world_bone_pose(
    world_mat: [[f32; 4]; 4],
    pose_scratch: &[[[f32; 4]; 4]],
    bone_idx: usize,
) -> Option<(glam::Vec3, [[f32; 3]; 3])> {
    let local = pose_scratch.get(bone_idx)?;
    let m = mul4(world_mat, *local);
    let pos = glam::Vec3::new(m[0][3], m[1][3], m[2][3]);
    let rot = [
        [m[0][0], m[0][1], m[0][2]],
        [m[1][0], m[1][1], m[1][2]],
        [m[2][0], m[2][1], m[2][2]],
    ];
    Some((pos, rot))
}

/// Attaches the active player's equipped external weapon `.mdl` (`wp_*.mdl` for James or
/// `data/chr2/wp/{wp_colt,wp_chinanife}.mdl` for Maria) to right-hand bone `0x23` (`35`)
/// matching `SLUS_202.28` `Chacter/m3_wep.c` `shUpdateWeaponMatrixAfterAnime` (`0x00120120`),
/// and publishes evaluated weapon bone 0 & bone 1 world transforms for `shGetJamesWeaponPos` (`0x00120220`).
pub(super) fn attach_equipped_weapon_socket(
    state: &mut AppState,
    equipped_weapon: sh2_core::combat::WeaponGrip,
    world_mat: [[f32; 4]; 4],
    hand_pose: [[f32; 4]; 4],
) {
    if let Some(wp) = state.ensure_james_weapon_asset_mut(equipped_weapon) {
        let socket = sh2_renderer::skeletal::SkeletalSocketKind::JamesRightHand.spec();
        sh2_renderer::skeletal::compute_weapon_skin_matrices_from_hand_pose_into(
            world_mat,
            &hand_pose,
            &wp.model.parents,
            &wp.bind_locals,
            &wp.model.inv_initial_matrices,
            &socket,
            &mut wp.skin_scratch,
        );

        let bone0_world = mul4(world_mat, hand_pose);
        let bone1_world = if wp.bind_locals.len() >= 2 {
            mul4(bone0_world, wp.bind_locals[1])
        } else {
            bone0_world
        };
        state.combat_arena.player_bone_pose.weapon_bone0_pos = Some(glam::Vec3::new(
            bone0_world[0][3],
            bone0_world[1][3],
            bone0_world[2][3],
        ));
        state.combat_arena.player_bone_pose.weapon_bone1_pos = Some(glam::Vec3::new(
            bone1_world[0][3],
            bone1_world[1][3],
            bone1_world[2][3],
        ));
        state.combat_arena.player_bone_pose.weapon_bone1_rot = Some([
            [bone1_world[0][0], bone1_world[0][1], bone1_world[0][2]],
            [bone1_world[1][0], bone1_world[1][1], bone1_world[1][2]],
            [bone1_world[2][0], bone1_world[2][1], bone1_world[2][2]],
        ]);
    }
}
