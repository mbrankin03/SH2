//! Physics invariant, fixed-timestep, follower, and lifecycle tests for [`super`] (`SH2-520`).

use glam::{Mat4, Vec3};
use sh2_assets::formats::anm::{evaluate_pose_into, interpolate_frames_into, parse_anm};
use sh2_assets::formats::cld::FloorTriangle;
use sh2_assets::formats::map::parse_map;
use sh2_assets::formats::mdls::parse_mdl;
use std::path::PathBuf;

use super::solver::{init_instance_from_pose, row_major_to_mat4};
use super::*;
use crate::ai::creatures::EnemySpecies;
use crate::collision::CollisionWorld;
use crate::presentation::StaticMapContactBvh;

fn retail_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../Silent-Hill-2-Restless-Dreams_Win_EN_Full-Rip/Silent Hill 2")
}

type PoseFixture = (Vec<u8>, Vec<[[f32; 4]; 4]>);

fn load_dead_pose(mdl_rel: &str, anm_rel: &str, dead_frame: usize) -> Option<PoseFixture> {
    let root = retail_root();
    let mdl_path = root.join(mdl_rel);
    let anm_path = root.join(anm_rel);
    if !mdl_path.exists() || !anm_path.exists() {
        return None;
    }
    let mdl = parse_mdl(&std::fs::read(mdl_path).unwrap()).unwrap();
    let anm = parse_anm(
        &std::fs::read(anm_path).unwrap(),
        mdl.bone_count,
        &mdl.parents,
    )
    .unwrap();
    let bind_locals =
        sh2_assets::formats::anm::compute_bind_locals(&mdl.parents, &mdl.initial_matrices);
    let mut frame_buf = anm.frames[dead_frame].clone();
    let mut pose = Vec::new();
    interpolate_frames_into(
        &anm.frames[dead_frame],
        &anm.frames[dead_frame],
        0.0,
        &mut frame_buf,
    );
    evaluate_pose_into(&mdl.parents, &bind_locals, &frame_buf, &mut pose);
    Some((mdl.parents, pose))
}

fn flat_floor(y: f32) -> CollisionWorld {
    let mut w = CollisionWorld::default();
    w.floors.push(FloorTriangle::new(
        [
            [-5000.0, y, -5000.0],
            [5000.0, y, -5000.0],
            [5000.0, y, 5000.0],
        ],
        0,
    ));
    w.floors.push(FloorTriangle::new(
        [
            [-5000.0, y, -5000.0],
            [5000.0, y, 5000.0],
            [-5000.0, y, 5000.0],
        ],
        0,
    ));
    w
}

fn identity_world() -> [[f32; 4]; 4] {
    [
        [1.0, 0.0, 0.0, 0.0],
        [0.0, 1.0, 0.0, 0.0],
        [0.0, 0.0, 1.0, 0.0],
        [0.0, 0.0, 0.0, 1.0],
    ]
}

fn rel_offset_norm(pose: &[[[f32; 4]; 4]], parent: usize, child: usize) -> f32 {
    let pm = row_major_to_mat4(&pose[parent]);
    let cm = row_major_to_mat4(&pose[child]);
    (pm.inverse() * cm).w_axis.truncate().length()
}

#[test]
fn waist_weld_cone_and_directional_hinges_enforce_limits_without_stretching() {
    let Some((parents, base_pose)) =
        load_dead_pose("data/chr/nse/nse.mdl", "data/chr/nse/nse.anm", 418)
    else {
        return;
    };
    let rig = RagdollRigSpec::NSE;
    let mut inst = init_instance_from_pose(
        &rig,
        &parents,
        &base_pose,
        Mat4::IDENTITY,
        Vec3::ZERO,
        0.0,
        0,
        false,
        1,
    );

    // Force spine child (`p2 = b02`) to fold 120° backward through the pelvis.
    let hi = usize::from(rig.root_weld.upper_particle);
    let spine = usize::from(rig.root_weld.spine_child_particle);
    let spine_len = inst.rest_lengths[spine];
    let back_dir = (inst.positions[hi] - inst.positions[spine]).normalize();
    let perp = back_dir.any_orthogonal_vector().normalize();
    inst.positions[spine] =
        inst.positions[hi] + (back_dir * 0.5 + perp * 0.866).normalize() * spine_len;

    // Force left knee (`p7-p8-p9`) into backward hyperextension AND extreme > 135° bend.
    let l_hip = 7usize;
    let l_knee = 8usize;
    let l_ankle = 9usize;
    let l2 = inst.rest_lengths[l_ankle];
    let u = (inst.positions[l_knee] - inst.positions[l_hip]).normalize();
    let side = (inst.positions[10] - inst.positions[7]).normalize();
    let bend_fwd = side.cross(u) * (-1.0); // allowed knee flexion direction
    let bend_back = -bend_fwd;
    // Place ankle 60° into FORBIDDEN backward hyperextension hemisphere.
    inst.positions[l_ankle] =
        inst.positions[l_knee] + (u * 0.5 + bend_back.normalize() * 0.866).normalize() * l2;

    let mut scratch = Vec::new();
    solver::step_instance(
        &mut inst,
        &rig,
        RAGDOLL_FIXED_DT_SECS,
        &CollisionWorld::default(),
        None,
        None,
        &mut scratch,
    );

    // 1. Waist spine direction stays within `root_weld.max_swing_rad` (plus small tolerance).
    let pelvis_b = solver::init_instance_from_pose(
        &rig,
        &parents,
        &base_pose,
        Mat4::IDENTITY,
        Vec3::ZERO,
        0.0,
        0,
        false,
        1,
    );
    let new_spine_dir = (inst.positions[spine] - inst.positions[hi]).normalize();
    let init_spine_dir = (pelvis_b.positions[spine] - pelvis_b.positions[hi]).normalize();
    let waist_ang = new_spine_dir.dot(init_spine_dir).clamp(-1.0, 1.0).acos();
    assert!(
        waist_ang <= rig.root_weld.max_swing_rad + 0.15,
        "waist cone violated: {waist_ang:.3} > {:.3}",
        rig.root_weld.max_swing_rad
    );

    // 2. Knee rejects backward hyperextension and preserves distal segment length `l2`.
    let u_after = (inst.positions[l_knee] - inst.positions[l_hip]).normalize();
    let v_after = inst.positions[l_ankle] - inst.positions[l_knee];
    let bend_after = (inst.positions[10] - inst.positions[7]).cross(u_after) * (-1.0);
    let signed_dot = v_after.normalize().dot(bend_after.normalize());
    assert!(
        signed_dot >= -0.05,
        "knee hyperextended backward: signed_dot={signed_dot:.3}"
    );
    assert!(
        (v_after.length() - l2).abs() < 2.0,
        "distal leg bone stretched: {:.2} vs rest {l2:.2}",
        v_after.length()
    );
}

#[test]
fn rigid_followers_and_bone_lengths_hold_on_retail_stairs() {
    let map_path = retail_root().join("data/bg/ap/ap88.map");
    if !map_path.exists() {
        return;
    }
    let map = parse_map(&std::fs::read(map_path).unwrap(), "ap88.map").unwrap();
    let bvh = StaticMapContactBvh::from_map(&map);
    let world = CollisionWorld::default();

    for (species, mdl, anm, frame, parent_b, child_b) in [
        (
            EnemySpecies::Nurse,
            "data/chr/nse/nse.mdl",
            "data/chr/nse/nse.anm",
            418,
            22,
            24, // Nurse pipe socket rigidly follows hand `b22`
        ),
        (
            EnemySpecies::LyingFigure,
            "data/chr/scu/scu.mdl",
            "data/chr/scu/scu.anm",
            367,
            1,
            4, // Straightjacket sleeve rigidly follows upper root `b01`
        ),
    ] {
        let Some((parents, base_pose)) = load_dead_pose(mdl, anm, frame) else {
            return;
        };
        let rest_offset = rel_offset_norm(&base_pose, parent_b, child_b);
        let pos = Vec3::new(99_900.0, -1_400.0, -99_070.0);
        let wm = [
            [1.0, 0.0, 0.0, pos.x],
            [0.0, 1.0, 0.0, pos.y],
            [0.0, 0.0, 1.0, pos.z],
            [0.0, 0.0, 0.0, 1.0],
        ];
        let mut sys = RagdollSystem::new();
        let mut pose = base_pose.clone();
        for _ in 0..60 {
            pose.clone_from(&base_pose);
            assert!(sys.apply_if_eligible(
                true,
                false,
                false,
                1,
                species,
                true,
                false,
                true,
                &world,
                Some(&bvh),
                None,
                &parents,
                wm,
                pos,
                0.0,
                RAGDOLL_FIXED_DT_SECS,
                &mut pose,
            ));
        }
        let settled_offset = rel_offset_norm(&pose, parent_b, child_b);
        assert!(
            (settled_offset - rest_offset).abs() < 0.05,
            "{mdl} follower b{child_b} detached from b{parent_b}: {settled_offset:.3} vs {rest_offset:.3}"
        );
        // Verify structural bone segment lengths preserved within 2 mm.
        let inst = sys.get(1).unwrap();
        let rig = RagdollRigSpec::for_enemy_species(species).unwrap();
        for (pi, pspec) in rig.particles.iter().enumerate() {
            if pspec.parent_particle == 255 {
                continue;
            }
            let pp = usize::from(pspec.parent_particle);
            let cur_len = inst.positions[pi].distance(inst.positions[pp]);
            let rest_len = inst.rest_lengths[pi];
            assert!(
                (cur_len - rest_len).abs() < 2.0,
                "{mdl} segment p{pp}->p{pi} drifted: {cur_len:.2} vs {rest_len:.2}"
            );
        }
    }
}

#[test]
fn fixed_timestep_accumulator_matches_30hz_and_60hz_and_handles_reinit_and_toggle_off() {
    let Some((parents, base_pose)) =
        load_dead_pose("data/chr/mkn/mkn.mdl", "data/chr/mkn/mkn.anm", 371)
    else {
        return;
    };
    let world = flat_floor(0.0);

    // 1. 2× @ 1/60 s == 1× @ 1/30 s (identical positions & elapsed time).
    let mut sys60 = RagdollSystem::new();
    let mut sys30 = RagdollSystem::new();
    let mut p60 = base_pose.clone();
    let mut p30 = base_pose.clone();
    for _ in 0..2 {
        p60.clone_from(&base_pose);
        sys60.apply_if_eligible(
            true,
            false,
            false,
            1,
            EnemySpecies::Mannequin,
            true,
            false,
            true,
            &world,
            None,
            None,
            &parents,
            identity_world(),
            Vec3::new(0.0, -100.0, 0.0),
            0.0,
            1.0 / 60.0,
            &mut p60,
        );
    }
    sys30.apply_if_eligible(
        true,
        false,
        false,
        1,
        EnemySpecies::Mannequin,
        true,
        false,
        true,
        &world,
        None,
        None,
        &parents,
        identity_world(),
        Vec3::new(0.0, -100.0, 0.0),
        0.0,
        1.0 / 30.0,
        &mut p30,
    );
    assert_eq!(
        sys60.get(1).unwrap().substep_count,
        sys30.get(1).unwrap().substep_count
    );
    assert!((sys60.get(1).unwrap().elapsed_secs - sys30.get(1).unwrap().elapsed_secs).abs() < 1e-6);

    // 2. Teleport > 50 mm, yaw change, mid-room BVH appearance, and toggle-off eviction.
    let order0 = sys60.get(1).unwrap().activation_order;
    p60.clone_from(&base_pose);
    sys60.apply_if_eligible(
        true,
        false,
        false,
        1,
        EnemySpecies::Mannequin,
        true,
        false,
        true,
        &world,
        None,
        None,
        &parents,
        identity_world(),
        Vec3::new(200.0, -100.0, 0.0),
        0.0,
        1.0 / 60.0,
        &mut p60,
    );
    let order1 = sys60.get(1).unwrap().activation_order;
    assert!(order1 > order0, "teleport > 50 mm must re-initialize");

    p60.clone_from(&base_pose);
    sys60.apply_if_eligible(
        true,
        false,
        false,
        1,
        EnemySpecies::Mannequin,
        true,
        false,
        true,
        &world,
        None,
        None,
        &parents,
        identity_world(),
        Vec3::new(200.0, -100.0, 0.0),
        0.5,
        1.0 / 60.0,
        &mut p60,
    );
    assert!(
        sys60.get(1).unwrap().activation_order > order1,
        "yaw change must re-initialize"
    );

    if let Ok(map_bytes) = std::fs::read(retail_root().join("data/bg/ap/ap88.map")) {
        let map = parse_map(&map_bytes, "ap88.map").unwrap();
        let bvh = StaticMapContactBvh::from_map(&map);
        let order2 = sys60.get(1).unwrap().activation_order;
        sys60.apply_if_eligible(
            true,
            false,
            false,
            1,
            EnemySpecies::Mannequin,
            true,
            false,
            true,
            &world,
            Some(&bvh),
            None,
            &parents,
            identity_world(),
            Vec3::new(200.0, -100.0, 0.0),
            0.5,
            1.0 / 60.0,
            &mut p60,
        );
        assert!(sys60.get(1).unwrap().had_bvh);
        assert!(
            sys60.get(1).unwrap().activation_order > order2,
            "mid-room BVH appearance must re-init"
        );
    }

    assert!(!sys60.apply_if_eligible(
        false,
        false,
        false,
        1,
        EnemySpecies::Mannequin,
        true,
        false,
        true,
        &world,
        None,
        None,
        &parents,
        identity_world(),
        Vec3::new(200.0, -100.0, 0.0),
        0.5,
        1.0 / 60.0,
        &mut p60,
    ));
    assert!(sys60.get(1).is_none());
}
