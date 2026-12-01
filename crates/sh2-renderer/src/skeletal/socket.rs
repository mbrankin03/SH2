//! Skeletal weapon socket attachment and enemy weapon visibility helpers (`SH2-35`).
//!
//! Ground-truth references:
//! - `SLUS_202.28` `Chacter/m3_red.c` `shCharacterSetWeaponRED` (`0x0011caf0`):
//!   toggles `pose_index = 3` (Great Knife) vs `0` on `red.mdl` (`0x208`).
//! - `SLUS_202.28` `Chacter/m3_wep.c` `shUpdateWeaponMatrixAfterAnime` (`0x00120120`):
//!   binds external weapon `.mdl` root transform to character bone `0x23` (`35`).

use sh2_assets::formats::anm::mat4_mul;
pub use sh2_assets::formats::enemy_rig::{
    enemy_sockets_for, evaluate_socket_world, EnemyModelKey, EnemyModelSpec, EvaluatedSocket,
    SkeletalSocketKind, WeaponSocketSpec, ENEMY_MODEL_SPECS,
};

use super::mesh::GpuSkeletalMesh;

/// Toggles visibility of an enemy's equipped weapon sub-mesh (`pose_index`) on `mesh`.
///
/// For Pyramid Head (`EnemyModelKey::Red`), toggles `pose_index = 3` (Great Knife) matching
/// `SLUS_202.28` `shCharacterSetWeaponRED` (`0x0011caf0`). For species whose weapon is baked into
/// `pose_index = 0` (`nse`, `xoo`, `oni`, `edi`), this is a no-op.
pub fn set_enemy_weapon_visible(mesh: &mut GpuSkeletalMesh, key: EnemyModelKey, equipped: bool) {
    if let Some(pose_idx) = key.spec().weapon_pose_index {
        mesh.set_pose_visible(pose_idx, equipped);
    }
}

/// Computes the world-space skinning matrix for an external `.mdl` prop/weapon attached to
/// `socket.bone_index` (e.g., James's `wp_*.mdl` on bone `0x23` (`35`) in
/// `shUpdateWeaponMatrixAfterAnime` `0x00120120`).
#[must_use]
pub fn compute_attachment_skin_matrix(
    entity_world: [[f32; 4]; 4],
    bone_poses: &[[[f32; 4]; 4]],
    socket: &WeaponSocketSpec,
) -> Option<[[f32; 4]; 4]> {
    let bone_pose = *bone_poses.get(socket.bone_index)?;
    let mut world = mat4_mul(entity_world, bone_pose);
    if socket.local_origin != [0.0, 0.0, 0.0] {
        let [ox, oy, oz] = socket.local_origin;
        world[0][3] += world[0][0] * ox + world[0][1] * oy + world[0][2] * oz;
        world[1][3] += world[1][0] * ox + world[1][1] * oy + world[1][2] * oz;
        world[2][3] += world[2][0] * ox + world[2][1] * oy + world[2][2] * oz;
    }
    Some(world)
}

/// Computes world-space skinning matrices for a multi-bone external weapon `.mdl` (`wp_*.mdl`,
/// 2 bones: bone `0` = James right-hand bind socket, bone `1` = weapon tip/grip offset) directly
/// from a pre-extracted character right-hand bone pose `hand_bone_pose`.
///
/// Mirrors `SLUS_202.28` `Chacter/m3_wep.c` `shUpdateWeaponMatrixAfterAnime` (`0x00120120`):
/// uses `hand_bone_pose` (`GetPlayerPartsLocalMatrix(0x23)`) plus `socket.local_origin` as the
/// weapon's root bone `0`, propagates child bones via `weapon_bind_locals`, applies
/// `weapon_inv_initial`, and left-multiplies by `entity_world`.
///
/// Returns `true` if `out_skin` was populated, or `false` if the weapon bone slices are empty.
pub fn compute_weapon_skin_matrices_from_hand_pose_into(
    entity_world: [[f32; 4]; 4],
    hand_bone_pose: &[[f32; 4]; 4],
    weapon_parents: &[u8],
    weapon_bind_locals: &[[[f32; 4]; 4]],
    weapon_inv_initial: &[[[f32; 4]; 4]],
    socket: &WeaponSocketSpec,
    out_skin: &mut Vec<[[f32; 4]; 4]>,
) -> bool {
    let n = weapon_parents
        .len()
        .min(weapon_bind_locals.len())
        .min(weapon_inv_initial.len());
    out_skin.clear();
    if n == 0 {
        return false;
    }
    if out_skin.capacity() < n {
        out_skin.reserve(n);
    }

    // Evaluate weapon bone pose hierarchy in character model space (typically 2 bones).
    // Reuse `out_skin` temporarily to store weapon model-space poses before converting in-place.
    let mut root_pose = *hand_bone_pose;
    if socket.local_origin != [0.0, 0.0, 0.0] {
        let [ox, oy, oz] = socket.local_origin;
        root_pose[0][3] += root_pose[0][0] * ox + root_pose[0][1] * oy + root_pose[0][2] * oz;
        root_pose[1][3] += root_pose[1][0] * ox + root_pose[1][1] * oy + root_pose[1][2] * oz;
        root_pose[2][3] += root_pose[2][0] * ox + root_pose[2][1] * oy + root_pose[2][2] * oz;
    }

    for i in 0..n {
        let p = weapon_parents[i];
        let pose = if i == 0 || p == 255 || (p as usize) >= i {
            root_pose
        } else {
            mat4_mul(out_skin[p as usize], weapon_bind_locals[i])
        };
        out_skin.push(pose);
    }

    for (pose, inv_init) in out_skin.iter_mut().zip(weapon_inv_initial.iter()) {
        let model_skin = mat4_mul(*pose, *inv_init);
        *pose = mat4_mul(entity_world, model_skin);
    }
    true
}

/// Computes world-space skinning matrices for a multi-bone external weapon `.mdl` (`wp_*.mdl`,
/// 2 bones: bone `0` = James right-hand bind socket, bone `1` = weapon tip/grip offset) attached
/// to `socket.bone_index` (`0x23` = `35`).
///
/// Mirrors `SLUS_202.28` `Chacter/m3_wep.c` `shUpdateWeaponMatrixAfterAnime` (`0x00120120`):
/// extracts `character_pose_matrices[socket.bone_index]` (`GetPlayerPartsLocalMatrix(0x23)`) and
/// delegates to [`compute_weapon_skin_matrices_from_hand_pose_into`].
///
/// Returns `true` if `out_skin` was populated, or `false` if `socket.bone_index` is out of bounds.
pub fn compute_weapon_skin_matrices_into(
    entity_world: [[f32; 4]; 4],
    character_pose_matrices: &[[[f32; 4]; 4]],
    weapon_parents: &[u8],
    weapon_bind_locals: &[[[f32; 4]; 4]],
    weapon_inv_initial: &[[[f32; 4]; 4]],
    socket: &WeaponSocketSpec,
    out_skin: &mut Vec<[[f32; 4]; 4]>,
) -> bool {
    let Some(hand_pose) = character_pose_matrices.get(socket.bone_index) else {
        out_skin.clear();
        return false;
    };
    compute_weapon_skin_matrices_from_hand_pose_into(
        entity_world,
        hand_pose,
        weapon_parents,
        weapon_bind_locals,
        weapon_inv_initial,
        socket,
        out_skin,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    const IDENTITY: [[f32; 4]; 4] = [
        [1.0, 0.0, 0.0, 0.0],
        [0.0, 1.0, 0.0, 0.0],
        [0.0, 0.0, 1.0, 0.0],
        [0.0, 0.0, 0.0, 1.0],
    ];

    #[test]
    fn attachment_skin_matrix_applies_bone_and_entity_translation() {
        let mut bone_poses = vec![IDENTITY; 36];
        bone_poses[35][1][3] = -900.0;
        let mut entity_world = IDENTITY;
        entity_world[0][3] = 250.0;
        entity_world[2][3] = -400.0;

        let mat = compute_attachment_skin_matrix(
            entity_world,
            &bone_poses,
            &SkeletalSocketKind::JamesRightHand.spec(),
        )
        .expect("bone 35 in bounds");

        assert!((mat[0][3] - 250.0).abs() < 1e-5);
        assert!((mat[1][3] - (-900.0)).abs() < 1e-5);
        assert!((mat[2][3] - (-400.0)).abs() < 1e-5);
    }

    #[test]
    fn weapon_skin_matrices_bind_pose_identity_and_hand_propagation() {
        // At bind pose (`character_pose[35] == weapon_init[0]`), both weapon bones must produce
        // pure `entity_world` skinning matrices (zero offset drift in James's palm).
        let mut init0 = IDENTITY;
        init0[0][3] = 200.82;
        init0[1][3] = -455.96;
        init0[2][3] = -27.77;
        let mut init1 = IDENTITY;
        init1[0][3] = 325.99;
        init1[1][3] = -435.65;
        init1[2][3] = 286.92;
        let parents = [255u8, 0u8];
        let bind_locals = sh2_assets::formats::anm::compute_bind_locals(&parents, &[init0, init1]);
        let inv_inits = [
            sh2_assets::formats::anm::mat4_inverse(init0),
            sh2_assets::formats::anm::mat4_inverse(init1),
        ];

        let mut char_poses = vec![IDENTITY; 36];
        char_poses[35] = init0;
        let mut entity_world = IDENTITY;
        entity_world[0][3] = 100.0;
        entity_world[2][3] = 500.0;

        let mut out = Vec::new();
        assert!(compute_weapon_skin_matrices_into(
            entity_world,
            &char_poses,
            &parents,
            &bind_locals,
            &inv_inits,
            &SkeletalSocketKind::JamesRightHand.spec(),
            &mut out,
        ));
        assert_eq!(out.len(), 2);
        for skin in &out {
            assert!((skin[0][3] - 100.0).abs() < 1e-3);
            assert!((skin[1][3] - 0.0).abs() < 1e-3);
            assert!((skin[2][3] - 500.0).abs() < 1e-3);
        }
    }

    #[test]
    fn weapon_skin_matrices_from_hand_pose_matches_slice_helper_bit_for_bit() {
        let mut init0 = IDENTITY;
        init0[0][3] = 200.82;
        init0[1][3] = -455.96;
        init0[2][3] = -27.77;
        let mut init1 = IDENTITY;
        init1[0][3] = 325.99;
        init1[1][3] = -435.65;
        init1[2][3] = 286.92;
        let parents = [255u8, 0u8];
        let bind_locals = sh2_assets::formats::anm::compute_bind_locals(&parents, &[init0, init1]);
        let inv_inits = [
            sh2_assets::formats::anm::mat4_inverse(init0),
            sh2_assets::formats::anm::mat4_inverse(init1),
        ];

        // Non-trivial animated hand pose (30-degree yaw + translation) and non-zero local_origin.
        let (s, c) = std::f32::consts::FRAC_PI_6.sin_cos();
        let hand_pose = [
            [c, 0.0, s, 184.25],
            [0.0, 1.0, 0.0, -512.75],
            [-s, 0.0, c, 91.5],
            [0.0, 0.0, 0.0, 1.0],
        ];
        let mut char_poses = vec![IDENTITY; 36];
        char_poses[35] = hand_pose;

        let (ws, wc) = (-std::f32::consts::FRAC_PI_4).sin_cos();
        let entity_world = [
            [wc, 0.0, ws, -1250.0],
            [0.0, 1.0, 0.0, 45.0],
            [-ws, 0.0, wc, 3420.0],
            [0.0, 0.0, 0.0, 1.0],
        ];
        let mut socket = SkeletalSocketKind::JamesRightHand.spec();
        socket.local_origin = [12.5, -4.25, 7.75];

        let mut from_slice = Vec::new();
        let mut from_direct = Vec::new();
        assert!(compute_weapon_skin_matrices_into(
            entity_world,
            &char_poses,
            &parents,
            &bind_locals,
            &inv_inits,
            &socket,
            &mut from_slice,
        ));
        assert!(compute_weapon_skin_matrices_from_hand_pose_into(
            entity_world,
            &hand_pose,
            &parents,
            &bind_locals,
            &inv_inits,
            &socket,
            &mut from_direct,
        ));

        assert_eq!(from_direct.len(), from_slice.len());
        for (a, b) in from_direct.iter().zip(from_slice.iter()) {
            for r in 0..4 {
                for col in 0..4 {
                    assert_eq!(a[r][col].to_bits(), b[r][col].to_bits());
                }
            }
        }
    }
}
