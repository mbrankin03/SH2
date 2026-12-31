use std::path::PathBuf;

use glam::{Quat, Vec3};
use sh2_assets::formats::anm::{
    compute_bind_locals, evaluate_pose_into, interpolate_frames_into, parse_anm, AnimationFrame,
};
use sh2_assets::formats::cld::{parse_cld, FloorTriangle};
use sh2_assets::formats::map::{parse_map, BatchGroup, MapBatch, MapFile, MapMaterial};
use sh2_assets::formats::mdls::parse_mdl;

use super::*;
use crate::ai::creatures::EnemySpecies;
use crate::collision::CollisionWorld;
use crate::events::stageparts::MapPartVisibilityFilter;
use crate::presentation::StaticMapContactBvh;

fn identity_pose(n: usize) -> Vec<[[f32; 4]; 4]> {
    vec![
        [
            [1.0, 0.0, 0.0, 0.0],
            [0.0, 1.0, 0.0, 0.0],
            [0.0, 0.0, 1.0, 0.0],
            [0.0, 0.0, 0.0, 1.0],
        ];
        n
    ]
}

fn retail_data_dir() -> Option<PathBuf> {
    let p = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../Silent-Hill-2-Restless-Dreams_Win_EN_Full-Rip/Silent Hill 2/data");
    p.exists().then_some(p)
}

fn load_retail_dead_pose(
    data: &std::path::Path,
    mdl_rel: &str,
    anm_rel: &str,
    frame_idx: usize,
) -> (Vec<u8>, Vec<[[f32; 4]; 4]>) {
    let model =
        parse_mdl(&std::fs::read(data.join(mdl_rel)).expect("read mdl")).expect("parse mdl");
    let anm = parse_anm(
        &std::fs::read(data.join(anm_rel)).expect("read anm"),
        model.parents.len(),
        &model.parents,
    )
    .expect("parse anm");
    let bind = compute_bind_locals(&model.parents, &model.initial_matrices);
    let mut fscratch = AnimationFrame {
        bones: vec![None; model.parents.len()],
    };
    let mut pose = Vec::new();
    interpolate_frames_into(
        &anm.frames[frame_idx],
        &anm.frames[frame_idx],
        0.0,
        &mut fscratch,
    );
    evaluate_pose_into(&model.parents, &bind, &fscratch, &mut pose);
    (model.parents, pose)
}

fn sloped_world(slope_dy_per_mm: f32) -> CollisionWorld {
    let mut world = CollisionWorld::new();
    let e = 2000.0;
    // Slope along Z (`+Y` down): y = z * slope_dy_per_mm.
    world.floors.push(FloorTriangle::new(
        [
            [-e, -e * slope_dy_per_mm, -e],
            [e, -e * slope_dy_per_mm, -e],
            [e, e * slope_dy_per_mm, e],
        ],
        0,
    ));
    world.floors.push(FloorTriangle::new(
        [
            [-e, -e * slope_dy_per_mm, -e],
            [e, e * slope_dy_per_mm, e],
            [-e, e * slope_dy_per_mm, e],
        ],
        0,
    ));
    world
}

#[test]
fn stomp_window_and_excluded_species_never_engage() {
    let mut cache = CorpseSettleCache::new();
    let world = sloped_world(0.25);
    let base = identity_pose(30);

    // Downed-but-alive (`is_downed == true && is_dead == false`) stomp window MUST never engage.
    let mut pose = base.clone();
    assert!(!cache.apply_if_eligible(
        true,
        1,
        EnemySpecies::Nurse,
        false,
        true,
        true,
        &world,
        None,
        None,
        Vec3::ZERO,
        0.0,
        1.0 / 60.0,
        &mut pose,
    ));
    assert_eq!(pose, base);
    assert!(cache.is_empty());

    // Even if both flags were somehow true, `!is_downed` still blocks settling.
    assert!(!is_corpse_settle_eligible(
        true,
        EnemySpecies::Nurse,
        true,
        true,
        true
    ));
    // Unfinished non-static death fall clip must wait.
    assert!(!is_corpse_settle_eligible(
        true,
        EnemySpecies::LyingFigure,
        true,
        false,
        false
    ));
    // Hard-off when disabled (`Ps2Authentic` / `Sh2ee`).
    assert!(!is_corpse_settle_eligible(
        false,
        EnemySpecies::Mannequin,
        true,
        false,
        true
    ));
    // Excluded NO-GO species.
    for sp in [
        EnemySpecies::PyramidHead,
        EnemySpecies::TwinPyramidHead,
        EnemySpecies::AbstractDaddy,
        EnemySpecies::FleshLips,
        EnemySpecies::Mandarin,
        EnemySpecies::Eddie,
        EnemySpecies::MaryBoss,
        EnemySpecies::Creeper,
    ] {
        assert!(!is_corpse_settle_eligible(true, sp, true, false, true));
    }
}

#[test]
fn steady_state_cache_issues_zero_extra_probes_and_invalidates_on_filter_change() {
    let mut map = MapFile {
        name: "hp37.map".to_string(),
        ..MapFile::default()
    };
    map.materials.push(MapMaterial {
        mode: 0,
        texture_id: 0,
        color: 0xffff_ffff,
        overlay: 0,
        specularity: 0.0,
    });
    // Variant floor at y = -80 (`geo_id = 0x0201` -> room 39 bit 0).
    map.batches.push(MapBatch {
        group: BatchGroup::Opaque,
        material_index: 0,
        geo_id: 0x0201,
        bounds_min: [-1000.0, -80.0, -1000.0],
        bounds_max: [1000.0, -80.0, 1000.0],
        positions: vec![
            [-1000.0, -80.0, -1000.0],
            [1000.0, -80.0, -1000.0],
            [1000.0, -80.0, 1000.0],
            [-1000.0, -80.0, 1000.0],
        ],
        uvs: vec![[0.0, 0.0]; 4],
        colors: vec![[255; 4]; 4],
        normals: vec![[0.0, -1.0, 0.0]; 4],
        indices: vec![0, 1, 2, 0, 2, 3],
    });
    let bvh = StaticMapContactBvh::from_map(&map);
    let world = sloped_world(0.0);
    let mut pose = identity_pose(30);
    // Spread nurse anchors across XZ.
    pose[14][0][3] = -90.0;
    pose[14][2][3] = 260.0;
    pose[12][0][3] = -95.0;
    pose[12][2][3] = -420.0;
    pose[13][0][3] = 100.0;
    pose[13][2][3] = -450.0;
    let base_pose = pose.clone();

    let mut hide = MapPartVisibilityFilter::new();
    hide.set_room_mask(39, 0);
    let mut show = MapPartVisibilityFilter::new();
    show.set_room_mask(39, 1);

    let mut cache = CorpseSettleCache::new();
    for _ in 0..40 {
        pose.clone_from(&base_pose);
        assert!(cache.apply_if_eligible(
            true,
            7,
            EnemySpecies::Nurse,
            true,
            false,
            true,
            &world,
            Some(&bvh),
            Some(&show),
            Vec3::ZERO,
            0.0,
            1.0 / 60.0,
            &mut pose,
        ));
    }
    let entry = cache.get(7).expect("cached corpse entry");
    assert!(entry.settled, "corpse should converge within 40 ticks");
    assert_eq!(
        entry.probe_count, 3,
        "steady-state must issue zero re-probes"
    );
    assert!((entry.delta_y_mm - (-80.0)).abs() < 1e-2);

    // Toggling `stageparts` visibility invalidates the cached transform and re-probes once.
    pose.clone_from(&base_pose);
    cache.apply_if_eligible(
        true,
        7,
        EnemySpecies::Nurse,
        true,
        false,
        true,
        &world,
        Some(&bvh),
        Some(&hide),
        Vec3::ZERO,
        0.0,
        1.0 / 60.0,
        &mut pose,
    );
    let updated = cache.get(7).expect("updated corpse entry");
    assert_eq!(updated.probe_count, 6);
    assert!(!updated.settled);
    assert!(updated.target_delta_y_mm.abs() < 1e-2);
}

#[test]
fn tilt_angle_clamps_to_thirty_degrees_on_steep_slope() {
    // 45 deg slope (`tan(45°) = 1.0`, fits cleanly inside `±750 mm` vertical probe span).
    let steep = sloped_world(45.0_f32.to_radians().tan());
    let mut pose = identity_pose(30);
    pose[14][0][3] = -90.0;
    pose[14][2][3] = 260.0;
    pose[12][0][3] = -95.0;
    pose[12][2][3] = -420.0;
    pose[13][0][3] = 100.0;
    pose[13][2][3] = -450.0;
    let base_pose = pose.clone();

    let mut cache = CorpseSettleCache::new();
    for _ in 0..60 {
        pose.clone_from(&base_pose);
        cache.apply_if_eligible(
            true,
            9,
            EnemySpecies::Nurse,
            true,
            false,
            true,
            &steep,
            None,
            None,
            Vec3::ZERO,
            0.0,
            1.0 / 60.0,
            &mut pose,
        );
    }
    let entry = cache.get(9).expect("steep entry");
    let ang = Quat::IDENTITY.angle_between(entry.tilt_quat);
    assert!(
        ang <= MAX_CORPSE_TILT_RAD + 1e-4,
        "tilt {ang} rad exceeded 30 deg clamp"
    );
    assert!(
        (ang - MAX_CORPSE_TILT_RAD).abs() < 1e-2,
        "steep slope should saturate at 30 deg clamp, got {ang} rad"
    );
}

#[test]
fn retail_dead_poses_conform_to_ap88_and_ap10_stairs() {
    let Some(data) = retail_data_dir() else {
        return;
    };
    let ap88_map = parse_map(
        &std::fs::read(data.join("bg/ap/ap88.map")).expect("read ap88.map"),
        "ap88.map",
    )
    .expect("parse ap88.map");
    let ap88_cld = parse_cld(&std::fs::read(data.join("bg/ap/ap88.cld")).expect("read ap88.cld"))
        .expect("parse ap88.cld");
    let ap88_world = CollisionWorld::from_cld(&ap88_cld);
    let ap88_bvh = StaticMapContactBvh::from_map(&ap88_map);

    let ap10_map = parse_map(
        &std::fs::read(data.join("bg/ap/ap10.map")).expect("read ap10.map"),
        "ap10.map",
    )
    .expect("parse ap10.map");
    let ap10_cld = parse_cld(&std::fs::read(data.join("bg/ap/ap10.cld")).expect("read ap10.cld"))
        .expect("parse ap10.cld");
    let ap10_world = CollisionWorld::from_cld(&ap10_cld);
    let ap10_bvh = StaticMapContactBvh::from_map(&ap10_map);

    let cases = [
        (
            EnemySpecies::LyingFigure,
            "chr/scu/scu.mdl",
            "chr/scu/scu.anm",
            367usize,
            &ap88_world,
            &ap88_bvh,
            Vec3::new(99_900.0, -1_360.0, -99_070.0),
            std::f32::consts::FRAC_PI_2,
            Vec3::new(0.489_55, -0.871_97, 0.0).normalize(),
        ),
        (
            EnemySpecies::Mannequin,
            "chr/mkn/mkn.mdl",
            "chr/mkn/mkn.anm",
            371usize,
            &ap10_world,
            &ap10_bvh,
            Vec3::new(-59_715.0, -2_640.0, -20_160.0),
            0.0,
            Vec3::new(0.0, -0.894_43, 0.447_21).normalize(),
        ),
        (
            EnemySpecies::Nurse,
            "chr/nse/nse.mdl",
            "chr/nse/nse.anm",
            418usize,
            &ap88_world,
            &ap88_bvh,
            Vec3::new(99_900.0, -1_360.0, -99_070.0),
            std::f32::consts::FRAC_PI_2,
            Vec3::new(0.489_55, -0.871_97, 0.0).normalize(),
        ),
        (
            EnemySpecies::Nurse,
            "chr/xoo/xoo.mdl",
            "chr/xoo/xoo.anm",
            418usize,
            &ap88_world,
            &ap88_bvh,
            Vec3::new(99_900.0, -1_360.0, -99_070.0),
            std::f32::consts::FRAC_PI_2,
            Vec3::new(0.489_55, -0.871_97, 0.0).normalize(),
        ),
    ];

    for (idx, (species, mdl, anm, frame, world, bvh, stair_pos, yaw, expected_up)) in
        cases.into_iter().enumerate()
    {
        let (parents, base_pose) = load_retail_dead_pose(&data, mdl, anm, frame);
        let anchor = CorpseAnchorSpec::for_enemy_species(species).expect("anchor");
        assert!(anchor.fits_bone_count(parents.len()));

        let mut cache = CorpseSettleCache::new();
        let mut pose = base_pose.clone();
        for _ in 0..45 {
            pose.clone_from(&base_pose);
            cache.apply_if_eligible(
                true,
                idx as u32,
                species,
                true,
                false,
                true,
                world,
                Some(bvh),
                None,
                stair_pos,
                yaw,
                1.0 / 60.0,
                &mut pose,
            );
        }
        let e = cache.get(idx as u32).expect("settled retail corpse");
        assert!(e.settled);
        assert_eq!(e.probe_count, 3);
        let tilt_deg = Quat::IDENTITY.angle_between(e.tilt_quat).to_degrees();
        assert!(
            tilt_deg > 5.0 && tilt_deg <= 30.01,
            "{mdl} corpse expected 5..=30 deg tilt, got {tilt_deg:.2} deg"
        );
        assert!(
            e.delta_y_mm.abs() <= MAX_CORPSE_HEIGHT_DELTA_MM,
            "{mdl} delta_y out of bounds: {}",
            e.delta_y_mm
        );
        // Verify settled normal direction aligns with the staircase slope in world space.
        let model_n = e.tilt_quat * Vec3::NEG_Y;
        let (sy, cy) = yaw.sin_cos();
        let world_n = Vec3::new(
            model_n.x * cy + model_n.z * sy,
            model_n.y,
            -model_n.x * sy + model_n.z * cy,
        )
        .normalize();
        assert!(
            world_n.dot(expected_up) > 0.90,
            "{mdl} world_n={world_n:?} failed to align with expected stair up {expected_up:?}"
        );
    }
}

#[test]
fn oblique_yaw_rotates_corpse_normal_accurately_and_reprobes_on_y_shift() {
    let world = sloped_world(20.0_f32.to_radians().tan());
    let mut pose = identity_pose(30);
    pose[14][0][3] = -90.0;
    pose[14][2][3] = 260.0;
    pose[12][0][3] = -95.0;
    pose[12][2][3] = -420.0;
    pose[13][0][3] = 100.0;
    pose[13][2][3] = -450.0;
    let base_pose = pose.clone();
    let yaw = 0.7_f32;
    let (sy, cy) = yaw.sin_cos();
    let expected_up = Vec3::new(0.0, -1.0, 20.0_f32.to_radians().tan()).normalize();

    let mut cache = CorpseSettleCache::new();
    for _ in 0..45 {
        pose.clone_from(&base_pose);
        cache.apply_if_eligible(
            true,
            11,
            EnemySpecies::Nurse,
            true,
            false,
            true,
            &world,
            None,
            None,
            Vec3::ZERO,
            yaw,
            1.0 / 60.0,
            &mut pose,
        );
    }
    let e = cache.get(11).expect("oblique yaw entry");
    assert!(e.settled);
    let model_n = e.tilt_quat * Vec3::NEG_Y;
    let world_n = Vec3::new(
        model_n.x * cy + model_n.z * sy,
        model_n.y,
        -model_n.x * sy + model_n.z * cy,
    )
    .normalize();
    assert!(
        world_n.dot(expected_up) > 0.995,
        "oblique yaw normal mismatch: got {world_n:?}, expected {expected_up:?}"
    );

    // Shifting `actor_pos.y` triggers a clean re-probe.
    pose.clone_from(&base_pose);
    cache.apply_if_eligible(
        true,
        11,
        EnemySpecies::Nurse,
        true,
        false,
        true,
        &world,
        None,
        None,
        Vec3::new(0.0, 50.0, 0.0),
        yaw,
        1.0 / 60.0,
        &mut pose,
    );
    assert_eq!(cache.get(11).expect("reprobed").probe_count, 6);
}
