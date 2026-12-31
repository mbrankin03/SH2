use std::path::PathBuf;

use sh2_assets::formats::mdls::parse_mdl;

use super::*;
use crate::ai::creatures::lying_figure::LyingFigureController;
use crate::ai::creatures::nurse::NurseController;
use crate::ai::creatures::EnemySpecies;
use crate::ai::{ActiveEnemy, EnemyActor};
use crate::combat::attack_list::{
    ATK_GREAT_KNIFE_SWING_1, ATK_HANDGUN, ATK_HYPER_SPRAY_1, ATK_HYPER_SPRAY_2, ATK_KICKS,
    ATK_PIPE_SWING, ATK_SHOTGUN,
};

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

fn simple_nurse_parents() -> Vec<u8> {
    let mut p = vec![255u8; 30];
    p[2] = 0;
    p[3] = 2;
    p[7] = 3;
    p[10] = 3;
    p[11] = 3;
    p
}

#[test]
fn weapon_scaling_derives_from_canonical_attack_list() {
    let hg = weapon_impulse_scale(ATK_HANDGUN.id);
    let sg = weapon_impulse_scale(ATK_SHOTGUN.id);
    let pipe = weapon_impulse_scale(ATK_PIPE_SWING.id);
    let rifle = weapon_impulse_scale(6);
    let spray = weapon_impulse_scale(ATK_HYPER_SPRAY_1.id);
    let spray2 = weapon_impulse_scale(ATK_HYPER_SPRAY_2.id);
    let kick = weapon_impulse_scale(ATK_KICKS[0].id);
    let great_knife = weapon_impulse_scale(ATK_GREAT_KNIFE_SWING_1.id);

    assert!((hg - 1.0).abs() < 1e-5);
    assert!((sg - 2.0).abs() < 1e-5);
    assert!((pipe - (100.0 / 60.0)).abs() < 1e-5);
    assert!((rifle - 2.5).abs() < 1e-5);
    assert_eq!(spray, 0.0);
    assert_eq!(spray2, 0.0);
    assert!((kick - HIT_REACT_FINISH_SCALE).abs() < 1e-5);
    assert!((MIN_HIT_REACT_WEAPON_SCALE..=MAX_HIT_REACT_WEAPON_SCALE).contains(&great_knife));
    assert!(sg > pipe && pipe > hg);
}

#[test]
fn exponential_decay_angle_clamp_and_zero_actor_mutation() {
    let parents = simple_nurse_parents();
    let base_pose = identity_pose(30);

    // Real `EnemyActor` receives a Shotgun hit; `pending_player_hit_applied` must stay intact!
    let mut actor = EnemyActor::new(ActiveEnemy::Nurse(NurseController::new(
        1,
        glam::Vec3::ZERO,
        0.0,
        crate::ai::sensory::DifficultyLevel::Normal,
    )));
    actor.receive_hit(&ATK_SHOTGUN, [0.0, 1.0]);
    let snap = actor.last_hit_snapshot.expect("hit snapshot recorded");
    assert_eq!(snap.seq, 1);
    assert_eq!(snap.attack_id, ATK_SHOTGUN.id);
    assert!(actor.pending_player_hit_applied);

    let mut sys = HitReactSystem::new();
    let mut peak_pitch = 0.0f32;
    let mut pose = base_pose.clone();

    for tick in 0..90 {
        pose.clone_from(&base_pose);
        let _ = sys.apply_if_eligible(
            true,
            actor.id(),
            EnemySpecies::Nurse,
            false,
            false,
            actor.last_hit_snapshot,
            0.0,
            1.0 / 60.0,
            &parents,
            &mut pose,
        );
        let pitch = sys.get(actor.id()).expect("state").joints[1].deflection.x;
        peak_pitch = peak_pitch.max(pitch.abs());
        assert!(
            pitch.abs() <= MAX_HIT_REACT_PITCH_RAD + 1e-5,
            "tick {tick}: pitch {pitch} exceeded clamp"
        );
    }
    assert!(peak_pitch > 0.05, "expected visible deflection peak");
    let final_state = sys.get(actor.id()).expect("state");
    assert!(
        final_state.is_at_rest(HitReactRigSpec::NSE.count),
        "spring must decay cleanly back to rest within 1.5 s"
    );

    // Read-only guarantee: `pending_player_hit_applied` and `last_hit_snapshot` were NOT cleared.
    assert!(actor.pending_player_hit_applied);
    assert_eq!(actor.last_hit_snapshot, Some(snap));
    assert_eq!(final_state.last_seen_seq, 1);

    // Re-running with the same `seq` must NOT re-trigger another impulse.
    pose.clone_from(&base_pose);
    assert!(!sys.apply_if_eligible(
        true,
        actor.id(),
        EnemySpecies::Nurse,
        false,
        false,
        actor.last_hit_snapshot,
        0.0,
        1.0 / 60.0,
        &parents,
        &mut pose,
    ));

    // A second hit with Handgun yields a smaller peak than Shotgun.
    let mut hg_sys = HitReactSystem::new();
    let hg_snap = EnemyHitSnapshot {
        seq: 1,
        attack_id: ATK_HANDGUN.id,
        dir_xz: [0.0, 1.0],
    };
    let mut sg_sys = HitReactSystem::new();
    let sg_snap = EnemyHitSnapshot {
        seq: 1,
        attack_id: ATK_SHOTGUN.id,
        dir_xz: [0.0, 1.0],
    };
    let mut hg_peak = 0.0f32;
    let mut sg_peak = 0.0f32;
    for _ in 0..20 {
        pose.clone_from(&base_pose);
        hg_sys.apply_if_eligible(
            true,
            1,
            EnemySpecies::Nurse,
            false,
            false,
            Some(hg_snap),
            0.0,
            1.0 / 60.0,
            &parents,
            &mut pose,
        );
        pose.clone_from(&base_pose);
        sg_sys.apply_if_eligible(
            true,
            1,
            EnemySpecies::Nurse,
            false,
            false,
            Some(sg_snap),
            0.0,
            1.0 / 60.0,
            &parents,
            &mut pose,
        );
        hg_peak = hg_peak.max(hg_sys.get(1).unwrap().joints[1].deflection.x.abs());
        sg_peak = sg_peak.max(sg_sys.get(1).unwrap().joints[1].deflection.x.abs());
    }
    assert!(
        sg_peak > hg_peak,
        "shotgun peak {sg_peak} must exceed handgun peak {hg_peak}"
    );
}

#[test]
fn gating_excludes_dead_cutscenes_disabled_and_nogo_species() {
    let parents = simple_nurse_parents();
    let mut pose = identity_pose(30);
    let mut sys = HitReactSystem::new();
    let snap = Some(EnemyHitSnapshot {
        seq: 1,
        attack_id: ATK_HANDGUN.id,
        dir_xz: [0.0, 1.0],
    });

    assert!(!sys.apply_if_eligible(
        false,
        1,
        EnemySpecies::Nurse,
        false,
        false,
        snap,
        0.0,
        1.0 / 60.0,
        &parents,
        &mut pose
    ));
    assert!(!sys.apply_if_eligible(
        true,
        1,
        EnemySpecies::Nurse,
        true,
        false,
        snap,
        0.0,
        1.0 / 60.0,
        &parents,
        &mut pose
    ));
    assert!(!sys.apply_if_eligible(
        true,
        1,
        EnemySpecies::Nurse,
        false,
        true,
        snap,
        0.0,
        1.0 / 60.0,
        &parents,
        &mut pose
    ));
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
        assert!(!is_hit_react_eligible(true, sp, false, false));
    }

    // Verify `LyingFigure` receives hit snapshots cleanly too.
    let mut scu = EnemyActor::new(ActiveEnemy::LyingFigure(LyingFigureController::new(
        2,
        glam::Vec3::ZERO,
        0.0,
        crate::ai::sensory::DifficultyLevel::Normal,
    )));
    scu.receive_hit(&ATK_PIPE_SWING, [1.0, 0.0]);
    assert_eq!(scu.last_hit_snapshot.expect("scu snap").seq, 1);

    // Active spring: `cutscene_active` zeroes deflection while preserving `last_seen_seq`,
    // `acknowledge_if_unseen` suppresses stale pre-toggle hits, `is_dead` evicts, `clear()` empties.
    let mut active_sys = HitReactSystem::new();
    let mut p = identity_pose(30);
    assert!(active_sys.apply_if_eligible(
        true,
        7,
        EnemySpecies::Nurse,
        false,
        false,
        snap,
        0.0,
        1.0 / 60.0,
        &parents,
        &mut p
    ));
    assert!(!active_sys
        .get(7)
        .unwrap()
        .is_at_rest(HitReactRigSpec::NSE.count));
    assert!(!active_sys.apply_if_eligible(
        true,
        7,
        EnemySpecies::Nurse,
        false,
        true,
        snap,
        0.0,
        1.0 / 60.0,
        &parents,
        &mut p
    ));
    assert!(active_sys
        .get(7)
        .unwrap()
        .is_at_rest(HitReactRigSpec::NSE.count));
    assert_eq!(active_sys.get(7).unwrap().last_seen_seq, 1);
    assert!(!active_sys.apply_if_eligible(
        true,
        7,
        EnemySpecies::Nurse,
        true,
        false,
        snap,
        0.0,
        1.0 / 60.0,
        &parents,
        &mut p
    ));
    assert!(active_sys.get(7).is_none());

    active_sys.acknowledge_if_unseen(9, snap);
    assert!(!active_sys.apply_if_eligible(
        true,
        9,
        EnemySpecies::Nurse,
        false,
        false,
        snap,
        0.0,
        1.0 / 60.0,
        &parents,
        &mut p
    ));
    // `dt == 0.0` on a brand-new hit imparts velocity without spurious `true` pose upload.
    assert!(!active_sys.apply_if_eligible(
        true,
        10,
        EnemySpecies::Nurse,
        false,
        false,
        snap,
        0.0,
        0.0,
        &parents,
        &mut p
    ));
    active_sys.clear();
    assert!(active_sys.get(9).is_none() && active_sys.get(10).is_none());
}

#[test]
fn retail_mdl_hierarchies_fit_all_hit_react_rigs_and_recoil_matches_shot_direction() {
    let data = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../Silent-Hill-2-Restless-Dreams_Win_EN_Full-Rip/Silent Hill 2/data");
    if !data.exists() {
        return;
    }
    let mut nse_parents = Vec::new();
    let mut xoo_parents = Vec::new();
    for (rel, rig) in [
        ("chr/nse/nse.mdl", HitReactRigSpec::NSE),
        ("chr/xoo/xoo.mdl", HitReactRigSpec::XOO),
        ("chr/scu/scu.mdl", HitReactRigSpec::SCU),
        ("chr/mkn/mkn.mdl", HitReactRigSpec::MKN),
    ] {
        let mdl = parse_mdl(&std::fs::read(data.join(rel)).expect("read mdl")).expect("parse mdl");
        assert!(
            rig.fits_bone_count(mdl.parents.len()),
            "{rel} bone mismatch"
        );
        if rel.contains("nse") {
            nse_parents = mdl.parents.clone();
        } else if rel.contains("xoo") {
            xoo_parents = mdl.parents.clone();
        }
    }
    assert_eq!(nse_parents, xoo_parents);
    // Verify exact Nurse parent edges (`b00->b02->b03->b07`, `b03->b10`, `b03->b11`).
    assert_eq!(nse_parents[2], 0);
    assert_eq!(nse_parents[3], 2);
    assert_eq!(nse_parents[7], 3);
    assert_eq!(nse_parents[10], 3);
    assert_eq!(nse_parents[11], 3);

    // Model-space torque verification on real retail `nse.mdl` (`+Y` down, `up = -Y`):
    // - Frontal shot traveling along `-Z` (`dir_xz = [0, -1]`) pitches head `b14` backward
    //   (`Δz < -10 mm`) with strictly planar `|Δx| < 1e-2 mm` and symmetric shoulder `Δz` signs!
    // - Lateral shot traveling along `+X` (`dir_xz = [1, 0]`) pushes head `b14` toward `+X`
    //   (`Δx > +10 mm`).
    let nse = parse_mdl(&std::fs::read(data.join("chr/nse/nse.mdl")).unwrap()).unwrap();
    let base = nse.initial_matrices.clone();
    let mut front_pose = base.clone();
    let mut front_sys = HitReactSystem::new();
    let front_snap = Some(EnemyHitSnapshot {
        seq: 1,
        attack_id: ATK_SHOTGUN.id,
        dir_xz: [0.0, -1.0],
    });
    for _ in 0..5 {
        front_pose.clone_from(&base);
        front_sys.apply_if_eligible(
            true,
            1,
            EnemySpecies::Nurse,
            false,
            false,
            front_snap,
            0.0,
            1.0 / 60.0,
            &nse.parents,
            &mut front_pose,
        );
    }
    let dx_front = front_pose[14][0][3] - base[14][0][3];
    let dz_front = front_pose[14][2][3] - base[14][2][3];
    assert!(
        dz_front < -10.0,
        "frontal shot must pitch head back (-Z), got {dz_front}"
    );
    assert!(
        dx_front.abs() < 1e-2,
        "frontal shot must stay planar (|Δx| < 0.01), got {dx_front}"
    );
    let dz_l_arm = front_pose[15][2][3] - base[15][2][3];
    let dz_r_arm = front_pose[16][2][3] - base[16][2][3];
    assert!(
        dz_l_arm < 0.0 && dz_r_arm < 0.0,
        "frontal shot must pitch shoulders symmetrically back (-Z): L={dz_l_arm}, R={dz_r_arm}"
    );

    let mut side_pose = base.clone();
    let mut side_sys = HitReactSystem::new();
    let side_snap = Some(EnemyHitSnapshot {
        seq: 1,
        attack_id: ATK_SHOTGUN.id,
        dir_xz: [1.0, 0.0],
    });
    for _ in 0..5 {
        side_pose.clone_from(&base);
        side_sys.apply_if_eligible(
            true,
            1,
            EnemySpecies::Nurse,
            false,
            false,
            side_snap,
            0.0,
            1.0 / 60.0,
            &nse.parents,
            &mut side_pose,
        );
    }
    let dx_side = side_pose[14][0][3] - base[14][0][3];
    assert!(
        dx_side > 10.0,
        "lateral +X shot must sway head toward +X, got {dx_side}"
    );
}
