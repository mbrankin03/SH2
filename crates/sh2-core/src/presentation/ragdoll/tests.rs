use std::path::PathBuf;

use glam::Vec3;
use sh2_assets::formats::anm::{evaluate_pose_into, interpolate_frames_into, parse_anm};
use sh2_assets::formats::cld::FloorTriangle;
use sh2_assets::formats::map::parse_map;
use sh2_assets::formats::mdls::parse_mdl;

use super::*;
use crate::ai::creatures::EnemySpecies;
use crate::collision::CollisionWorld;
use crate::events::stageparts::MapPartVisibilityFilter;
use crate::presentation::StaticMapContactBvh;

fn retail_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../Silent-Hill-2-Restless-Dreams_Win_EN_Full-Rip/Silent Hill 2")
}

fn flat_floor_world(y: f32) -> CollisionWorld {
    let mut world = CollisionWorld::default();
    world.floors.push(FloorTriangle::new(
        [
            [-5000.0, y, -5000.0],
            [5000.0, y, -5000.0],
            [5000.0, y, 5000.0],
        ],
        0,
    ));
    world.floors.push(FloorTriangle::new(
        [
            [-5000.0, y, -5000.0],
            [5000.0, y, 5000.0],
            [-5000.0, y, 5000.0],
        ],
        0,
    ));
    world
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

fn identity_world() -> [[f32; 4]; 4] {
    [
        [1.0, 0.0, 0.0, 0.0],
        [0.0, 1.0, 0.0, 0.0],
        [0.0, 0.0, 1.0, 0.0],
        [0.0, 0.0, 0.0, 1.0],
    ]
}

#[test]
fn nogo_species_and_stomp_window_are_strictly_excluded() {
    for species in [
        EnemySpecies::Creeper,
        EnemySpecies::Mandarin,
        EnemySpecies::PyramidHead,
        EnemySpecies::TwinPyramidHead,
        EnemySpecies::AbstractDaddy,
        EnemySpecies::FleshLips,
        EnemySpecies::MaryBoss,
        EnemySpecies::Eddie,
        EnemySpecies::RoomInsect,
    ] {
        assert!(RagdollRigSpec::for_enemy_species(species).is_none());
        assert!(!is_ragdoll_eligible(true, species, true, false, true));
    }
    for species in [
        EnemySpecies::Nurse,
        EnemySpecies::LyingFigure,
        EnemySpecies::Mannequin,
    ] {
        assert!(RagdollRigSpec::for_enemy_species(species).is_some());
        assert!(!is_ragdoll_eligible(false, species, true, false, true));
        // Critical: writhing stomp window (`is_downed == true`) MUST NEVER trigger ragdoll.
        assert!(!is_ragdoll_eligible(true, species, false, true, true));
        assert!(!is_ragdoll_eligible(true, species, true, true, true));
        // Unfinished death fall clip MUST NOT trigger ragdoll yet.
        assert!(!is_ragdoll_eligible(true, species, true, false, false));
        assert!(is_ragdoll_eligible(true, species, true, false, true));
    }
}

#[test]
fn split_root_weld_holds_on_normal_and_swapped_retail_rigs() {
    let cases = [
        (
            "nse",
            EnemySpecies::Nurse,
            "data/chr/nse/nse.mdl",
            "data/chr/nse/nse.anm",
            418,
            false,
        ),
        (
            "xoo",
            EnemySpecies::Nurse,
            "data/chr/xoo/xoo.mdl",
            "data/chr/xoo/xoo.anm",
            418,
            false,
        ),
        (
            "scu",
            EnemySpecies::LyingFigure,
            "data/chr/scu/scu.mdl",
            "data/chr/scu/scu.anm",
            367,
            true,
        ),
        (
            "mkn",
            EnemySpecies::Mannequin,
            "data/chr/mkn/mkn.mdl",
            "data/chr/mkn/mkn.anm",
            371,
            true,
        ),
    ];

    let world = flat_floor_world(0.0);
    for (name, species, mdl_rel, anm_rel, dead_frame, expected_swapped) in cases {
        let Some((parents, base_pose)) = load_dead_pose(mdl_rel, anm_rel, dead_frame) else {
            return;
        };
        let rig = RagdollRigSpec::for_enemy_species(species).unwrap();
        assert_eq!(rig.roots_swapped, expected_swapped, "{name} root polarity");
        assert!(rig.fits_bone_count(parents.len()), "{name} bone count");
        for pspec in rig.particles {
            let b = usize::from(pspec.bone);
            if pspec.parent_particle != 255
                && !(usize::from(pspec.parent_particle)
                    == usize::from(rig.root_weld.lower_particle)
                    && b == usize::from(rig.upper_root_bone))
            {
                let expected_parent_bone = rig.particles[usize::from(pspec.parent_particle)].bone;
                assert_eq!(
                    parents[b], expected_parent_bone,
                    "{name}: bone b{b:02} parent mismatch vs retail .mdl"
                );
            }
        }

        let mut sys = RagdollSystem::new();
        let mut pose = base_pose.clone();
        // Drop corpse from y = -180 mm onto flat y = 0 floor over 120 ticks.
        let world_mat = [
            [1.0, 0.0, 0.0, 0.0],
            [0.0, 1.0, 0.0, -180.0],
            [0.0, 0.0, 1.0, 0.0],
            [0.0, 0.0, 0.0, 1.0],
        ];
        for _ in 0..120 {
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
                None,
                None,
                &parents,
                world_mat,
                Vec3::new(0.0, -180.0, 0.0),
                0.0,
                RAGDOLL_FIXED_DT_SECS,
                &mut pose,
            ));
        }
        let inst = sys.get(1).unwrap();
        assert!(
            inst.max_weld_error_mm < 1e-3,
            "{name} split-root weld drifted {} mm",
            inst.max_weld_error_mm
        );
        assert!(
            pose.iter().flatten().flatten().all(|v| v.is_finite()),
            "{name} produced non-finite matrix"
        );
        // Welded b00 and b01 world translations remain coincident in reconstructed pose.
        let b0 = Vec3::new(pose[0][0][3], pose[0][1][3], pose[0][2][3]);
        let b1 = Vec3::new(pose[1][0][3], pose[1][1][3], pose[1][2][3]);
        assert!(
            b0.distance(b1) < 1e-2,
            "{name} b00/b01 detached: {b0:?} vs {b1:?}"
        );
    }
}

#[test]
fn sleeps_after_settle_or_three_second_hard_cap_and_enforces_pool_caps() {
    let Some((parents, base_pose)) =
        load_dead_pose("data/chr/mkn/mkn.mdl", "data/chr/mkn/mkn.anm", 371)
    else {
        return;
    };
    let world = flat_floor_world(0.0);
    let mut sys = RagdollSystem::new();
    let mut pose = base_pose.clone();

    // 1. Hard 3.0 s sleep cap even in empty void (no floor).
    let void_world = CollisionWorld::default();
    for tick in 0..185 {
        pose.clone_from(&base_pose);
        sys.apply_if_eligible(
            true,
            false,
            false,
            99,
            EnemySpecies::Mannequin,
            true,
            false,
            true,
            &void_world,
            None,
            None,
            &parents,
            identity_world(),
            Vec3::ZERO,
            0.0,
            RAGDOLL_FIXED_DT_SECS,
            &mut pose,
        );
        if tick >= 180 {
            assert_eq!(sys.get(99).unwrap().state, RagdollState::Sleeping);
        }
    }
    let substeps_when_slept = sys.get(99).unwrap().substep_count;
    // Further ticks cost 0.00 ms (zero extra substeps).
    for _ in 0..30 {
        sys.apply_if_eligible(
            true,
            false,
            false,
            99,
            EnemySpecies::Mannequin,
            true,
            false,
            true,
            &void_world,
            None,
            None,
            &parents,
            identity_world(),
            Vec3::ZERO,
            0.0,
            RAGDOLL_FIXED_DT_SECS,
            &mut pose,
        );
    }
    assert_eq!(sys.get(99).unwrap().substep_count, substeps_when_slept);

    // 2. Settled-on-floor sleeps early via 15-tick (0.25 s) low-velocity window.
    sys.clear();
    for _ in 0..180 {
        pose.clone_from(&base_pose);
        sys.apply_if_eligible(
            true,
            false,
            false,
            100,
            EnemySpecies::Mannequin,
            true,
            false,
            true,
            &world,
            None,
            None,
            &parents,
            identity_world(),
            Vec3::ZERO,
            0.0,
            RAGDOLL_FIXED_DT_SECS,
            &mut pose,
        );
        if sys.get(100).unwrap().state == RagdollState::Sleeping {
            break;
        }
    }
    let inst = sys.get(100).unwrap();
    assert_eq!(inst.state, RagdollState::Sleeping);
    assert!(inst.elapsed_secs < RAGDOLL_HARD_SLEEP_SECS);
    assert!(inst.low_vel_ticks >= RAGDOLL_SLEEP_TICKS);

    // 3. Desktop 8-active pool cap force-sleeps oldest.
    sys.clear();
    for id in 0..10u32 {
        pose.clone_from(&base_pose);
        sys.apply_if_eligible(
            true,
            false,
            false,
            id,
            EnemySpecies::Mannequin,
            true,
            false,
            true,
            &world,
            None,
            None,
            &parents,
            identity_world(),
            Vec3::new(id as f32 * 500.0, -50.0, 0.0),
            0.0,
            RAGDOLL_FIXED_DT_SECS,
            &mut pose,
        );
    }
    assert_eq!(sys.active_count(), RAGDOLL_MAX_ACTIVE_DESKTOP);
    assert_eq!(sys.sleeping_count(), 2);
    assert_eq!(sys.get(0).unwrap().state, RagdollState::Sleeping);
    assert_eq!(sys.get(1).unwrap().state, RagdollState::Sleeping);
    assert_eq!(sys.get(9).unwrap().state, RagdollState::Active);

    // 4. Low-RAM 3-active pool cap.
    sys.clear();
    for id in 0..5u32 {
        pose.clone_from(&base_pose);
        sys.apply_if_eligible(
            true,
            true,
            false,
            id,
            EnemySpecies::Mannequin,
            true,
            false,
            true,
            &world,
            None,
            None,
            &parents,
            identity_world(),
            Vec3::new(id as f32 * 500.0, -50.0, 0.0),
            0.0,
            RAGDOLL_FIXED_DT_SECS,
            &mut pose,
        );
    }
    assert_eq!(sys.active_count(), RAGDOLL_MAX_ACTIVE_LOW_RAM);
    assert_eq!(sys.sleeping_count(), 2);
}

#[test]
fn bvh_visibility_filter_change_wakes_and_resettles_over_retail_map() {
    let map_path = retail_root().join("data/bg/ap/ap88.map");
    if !map_path.exists() {
        return;
    }
    let Some((parents, base_pose)) =
        load_dead_pose("data/chr/scu/scu.mdl", "data/chr/scu/scu.anm", 367)
    else {
        return;
    };
    let map = parse_map(&std::fs::read(map_path).unwrap(), "ap88.map").unwrap();
    let bvh = StaticMapContactBvh::from_map(&map);
    let world = CollisionWorld::default();
    let mut sys = RagdollSystem::new();
    let pos = Vec3::new(99_900.0, -1_420.0, -99_070.0);
    let world_mat = [
        [1.0, 0.0, 0.0, pos.x],
        [0.0, 1.0, 0.0, pos.y],
        [0.0, 0.0, 1.0, pos.z],
        [0.0, 0.0, 0.0, 1.0],
    ];
    let mut pose = base_pose.clone();
    for _ in 0..30 {
        pose.clone_from(&base_pose);
        sys.apply_if_eligible(
            true,
            false,
            false,
            7,
            EnemySpecies::LyingFigure,
            true,
            false,
            true,
            &world,
            Some(&bvh),
            None,
            &parents,
            world_mat,
            pos,
            0.0,
            RAGDOLL_FIXED_DT_SECS,
            &mut pose,
        );
    }
    let mut filter = MapPartVisibilityFilter::default();
    filter.set_room_mask(88, 0b0010);
    pose.clone_from(&base_pose);
    sys.apply_if_eligible(
        true,
        false,
        false,
        7,
        EnemySpecies::LyingFigure,
        true,
        false,
        true,
        &world,
        Some(&bvh),
        Some(&filter),
        &parents,
        world_mat,
        pos,
        0.0,
        RAGDOLL_FIXED_DT_SECS,
        &mut pose,
    );
    let inst = sys.get(7).unwrap();
    assert_eq!(inst.state, RagdollState::Active);
    assert_ne!(inst.filter_fingerprint, 0);
    assert!(inst.max_weld_error_mm < 1e-3);
}
