//! Retail `.mdl` + `.anm` integration tests for `SH2-343`:
//! verifies Category B foot-planted (`enSetTransWalk` `0x00146850` + `EnSkeletonData` `0x002a9b60`)
//! and hand-planted (`enARMTrans` `0x00144730` + `enARMGetHandPos` `0x0023aa10`) root-motion
//! constants directly against the retail PC animation assets, plus `boss_anim_sync` hit windows
//! for Pyramid Head Overhead Execution (`SH2_ATTACK_LIST[51]`) and Flesh Lips Kick (`[62]`).

use std::path::PathBuf;

use glam::Vec3;
use sh2_assets::{compute_bind_locals, evaluate_pose, parse_anm, parse_mdl};
use sh2_core::ai::creatures::anim::{
    AbstractDaddyAnimClips, CreatureAnimationController, LyingFigureAnimClips, MandarinAnimClips,
    MannequinAnimClips, NurseAnimClips, PyramidHeadAnimClips,
};
use sh2_core::ai::creatures::flesh_lips::{FleshLipsController, IkeState};
use sh2_core::ai::creatures::pyramid_head::{
    PyramidHeadController, RedState, RED_ATTACK_ID_CLEAVE_PC,
};
use sh2_core::ai::sensory::DifficultyLevel;

fn retail_chr_dir() -> Option<PathBuf> {
    let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let root = manifest.parent()?.parent()?;
    let candidate = root
        .join("Silent-Hill-2-Restless-Dreams_Win_EN_Full-Rip")
        .join("Silent Hill 2")
        .join("data")
        .join("chr");
    candidate.is_dir().then_some(candidate)
}

/// Simulates `enSetTransWalk` (`SLUS_202.28` `0x00146850`) + `enMoveExec` (`0x00143aa0`) over one
/// warmed-up cycle of `start..=end` and returns average forward displacement in PS2 world mm/frame.
fn measure_en_set_trans_walk(
    chr_dir: &std::path::Path,
    mdl_rel: &str,
    anm_rel: &str,
    start: usize,
    end: usize,
    bone0: usize,
    bone1: usize,
) -> f32 {
    let mdl_bytes = std::fs::read(chr_dir.join(mdl_rel)).expect("read retail .mdl");
    let anm_bytes = std::fs::read(chr_dir.join(anm_rel)).expect("read retail .anm");
    let mdl = parse_mdl(&mdl_bytes).expect("parse retail .mdl");
    let anm = parse_anm(&anm_bytes, mdl.bone_count, &mdl.parents).expect("parse retail .anm");
    let bind_locals = compute_bind_locals(&mdl.parents, &mdl.initial_matrices);
    let count = end - start + 1;

    let mut state_18: i32 = 0;
    let mut cur_z = 0.0_f32;
    let mut prev_z = 0.0_f32;
    let mut total_dz_cycle2 = 0.0_f32;

    for cycle in 0..2 {
        for offset in 0..count {
            let f = start + offset;
            let world = evaluate_pose(&mdl.parents, &bind_locals, &anm.frames[f]);
            let ys = [world[bone0][1][3], world[bone1][1][3]];
            let zs = [world[bone0][2][3], world[bone1][2][3]];

            let old_58 = cur_z;
            let old_60 = prev_z;

            let mut u: usize = if state_18 <= 0 {
                usize::from(ys[0] > ys[1])
            } else {
                (state_18 - 1) as usize
            };
            if ys[u] < ys[u ^ 1] {
                u ^= 1;
            }
            cur_z = zs[u];
            if state_18 != (u as i32 + 1) {
                state_18 = u as i32 + 1;
                prev_z = cur_z - (old_58 - old_60);
            }

            let dz = prev_z - cur_z;
            prev_z = cur_z;
            if cycle == 1 {
                total_dz_cycle2 += dz;
            }
        }
    }

    total_dz_cycle2 / (count as f32)
}

#[test]
fn test_sh2_343_retail_anm_foot_and_hand_planted_root_motion_parity() {
    let Some(chr_dir) = retail_chr_dir() else {
        return;
    };

    struct FootStrideCase {
        name: &'static str,
        mdl_rel: &'static str,
        anm_rel: &'static str,
        start: usize,
        end: usize,
        b0: usize,
        b1: usize,
        expected: f32,
    }

    let foot_cases = [
        FootStrideCase {
            name: "SCU Walk",
            mdl_rel: "scu/scu.mdl",
            anm_rel: "scu/scu.anm",
            start: 15,
            end: 45,
            b0: 20,
            b1: 21,
            expected: LyingFigureAnimClips::WALK_ROOT_MOTION_PER_FRAME,
        },
        FootStrideCase {
            name: "MKN Walk",
            mdl_rel: "mkn/mkn.mdl",
            anm_rel: "mkn/mkn.anm",
            start: 24,
            end: 54,
            b0: 15,
            b1: 16,
            expected: MannequinAnimClips::WALK_ROOT_MOTION_PER_FRAME,
        },
        FootStrideCase {
            name: "NSE Twitch Walk",
            mdl_rel: "nse/nse.mdl",
            anm_rel: "nse/nse.anm",
            start: 17,
            end: 50,
            b0: 12,
            b1: 13,
            expected: NurseAnimClips::WALK_ROOT_MOTION_PER_FRAME,
        },
        FootStrideCase {
            name: "RED Walk",
            mdl_rel: "red/red.mdl",
            anm_rel: "red/red.anm",
            start: 0,
            end: 29,
            b0: 12,
            b1: 13,
            expected: PyramidHeadAnimClips::WALK_ROOT_MOTION_PER_FRAME,
        },
        FootStrideCase {
            name: "PAP Walk",
            mdl_rel: "pap/pap.mdl",
            anm_rel: "pap/pap.anm",
            start: 22,
            end: 49,
            b0: 20,
            b1: 24,
            expected: AbstractDaddyAnimClips::WALK_ROOT_MOTION_PER_FRAME,
        },
    ];

    for c in &foot_cases {
        let measured =
            measure_en_set_trans_walk(&chr_dir, c.mdl_rel, c.anm_rel, c.start, c.end, c.b0, c.b1);
        assert!(
            (measured - c.expected).abs() < 0.01,
            "{}: measured enSetTransWalk={measured:.4} mm/f vs constant={:.4} mm/f",
            c.name,
            c.expected
        );
    }

    // Mandarin hand-planted crawl (`enARMTrans` `0x00144730` + `enARMGetHandPos` `0x0023aa10`,
    // bone `0xb` = 11 with local offset `(550.0, 0, 0)`, frames `49..=65`).
    let arm_mdl = parse_mdl(&std::fs::read(chr_dir.join("arm/arm.mdl")).expect("read arm.mdl"))
        .expect("parse arm.mdl");
    let arm_anm = parse_anm(
        &std::fs::read(chr_dir.join("arm/arm.anm")).expect("read arm.anm"),
        arm_mdl.bone_count,
        &arm_mdl.parents,
    )
    .expect("parse arm.anm");
    let arm_locals = compute_bind_locals(&arm_mdl.parents, &arm_mdl.initial_matrices);
    let mut prev_z = None;
    let mut total_dz = 0.0_f32;
    for frame in &arm_anm.frames[49..=65] {
        let w = evaluate_pose(&arm_mdl.parents, &arm_locals, frame);
        let hz = w[11][2][0] * 550.0 + w[11][2][3];
        if let Some(pz) = prev_z {
            total_dz += pz - hz;
        }
        prev_z = Some(hz);
    }
    let measured_arm = total_dz / 17.0;
    assert!(
        (measured_arm - MandarinAnimClips::CRAWL_ROOT_MOTION_PER_FRAME).abs() < 0.01,
        "ARM Crawl: measured={measured_arm:.4} mm/f vs constant={:.4} mm/f",
        MandarinAnimClips::CRAWL_ROOT_MOTION_PER_FRAME
    );
}

#[test]
fn test_sh2_343_boss_anim_sync_overhead_and_flesh_lips_kick_hit_windows() {
    // Pyramid Head Overhead Execution (`97..=216`, `SH2_ATTACK_LIST[51]` `67..=71` -> `164..=168`).
    let mut red = PyramidHeadController::new(1, Vec3::ZERO, 0.0);
    red.state = RedState::Attack;
    red.active_attack_id = Some(RED_ATTACK_ID_CLEAVE_PC);
    let mut red_anim = CreatureAnimationController::new_pyramid_head();
    red_anim.sync_pyramid_head_controller(&red);
    red_anim.update(
        sh2_core::animation::MODE4_POSE_BLEND_DURATION_SECS + 66.0 / 30.0,
        0.0,
    ); // frame 163 (1 frame before window)
    assert!(!red_anim.is_in_hit_window());
    red_anim.update(1.0 / 30.0, 0.0); // frame 164 (first active frame)
    assert!(red_anim.is_in_hit_window());
    red_anim.update(4.0 / 30.0, 0.0); // frame 168 (last active frame)
    assert!(red_anim.is_in_hit_window());
    red_anim.update(1.0 / 30.0, 0.0); // frame 169 (past window)
    assert!(!red_anim.is_in_hit_window());

    // Flesh Lips Kick Thrash (`466..=493`, `SH2_ATTACK_LIST[62]` `11..=14` -> `477..=480`, `IkeState::Attack2`).
    let mut ike = FleshLipsController::new(2, Vec3::ZERO, 0.0, DifficultyLevel::Normal);
    ike.state = IkeState::Attack2;
    let mut ike_anim = CreatureAnimationController::new_flesh_lips();
    ike_anim.sync_flesh_lips(&ike);
    ike_anim.update(
        sh2_core::animation::MODE4_POSE_BLEND_DURATION_SECS + 10.0 / 30.0,
        0.0,
    ); // frame 476 (1 frame before window)
    assert!(!ike_anim.is_in_hit_window());
    ike_anim.update(1.0 / 30.0, 0.0); // frame 477 (first active frame)
    assert!(ike_anim.is_in_hit_window());
    ike_anim.update(3.0 / 30.0, 0.0); // frame 480 (last active frame)
    assert!(ike_anim.is_in_hit_window());
    ike_anim.update(1.0 / 30.0, 0.0); // frame 481 (past window)
    assert!(!ike_anim.is_in_hit_window());
}
