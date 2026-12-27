use std::f32::consts::{FRAC_PI_2, PI};

use super::compose_stage_model_bone_override;
use sh2_core::campaign::build_prop_world_matrix;
use sh2_core::events::stagemdl::{StageModelManager, ABSTRACT_DADDY_PISTON_DIRS};

fn resolve_item_mdl(filename: &str) -> Option<std::path::PathBuf> {
    let resolver_path = sh2_assets::AssetPathResolver::resolve()
        .game_root
        .join("data/chr/item")
        .join(filename);
    if resolver_path.exists() {
        return Some(resolver_path);
    }
    let fallback = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../Silent-Hill-2-Restless-Dreams_Win_EN_Full-Rip/Silent Hill 2/data/chr/item")
        .join(filename);
    fallback.exists().then_some(fallback)
}

fn transform_pt(m: [[f32; 4]; 4], p: [f32; 3]) -> [f32; 3] {
    [
        m[0][0] * p[0] + m[0][1] * p[1] + m[0][2] * p[2] + m[0][3],
        m[1][0] * p[0] + m[1][1] * p[1] + m[1][2] * p[2] + m[1][3],
        m[2][0] * p[0] + m[2][1] * p[1] + m[2][2] * p[2] + m[2][3],
    ]
}

#[test]
fn test_sh2_413_b_ell_evj_evk_cda_world_space_skinning_with_ry_pi() {
    // Retail `sh2pc.exe` `FUN_00554ac0 + FUN_00538fe0`: `Ry(PI)` is baked into initial bone
    // matrices BEFORE model-space translation overrides are added (`T(trans) * Ry(PI) * init * R * inv`).
    // Verify in FULL WORLD SPACE (with `world_mat` at each prop's actual position, zero rot) that:
    // - `b_ell.mdl` (`0x0530`): bone 0 opens `-450 -> -900` Z, bone 1 opens `+450 -> +900` Z (never smashed to 0!).
    // - `evj.mdl` (`0x0556`): bone 0 opens `+250 -> +550` Z, bone 1 opens `-250 -> -550` Z.
    // - `evk.mdl` (`0x0519`): bone 0 shifts by `-250` Z, bone 1 shifts by `+250` Z in world space.
    // - `cda.mdl` (`0x051f`): all 24 pistons move along exact world `+expected` (`+X/-X/+Z/-Z`).
    type LeafSlideCase = (&'static str, u16, [f32; 3], [(usize, [f32; 3]); 2]);
    let cases: [LeafSlideCase; 3] = [
        (
            "b_ell.mdl",
            0x0530,
            [-19_062.5, 0.0, -100_000.0],
            [(0, [0.0, 0.0, -450.0]), (1, [0.0, 0.0, 450.0])],
        ),
        (
            "evj.mdl",
            0x0556,
            [60_450.0, 0.0, -60_000.0],
            [(0, [0.0, 0.0, 300.0]), (1, [0.0, 0.0, -300.0])],
        ),
        (
            "evk.mdl",
            0x0519,
            [-15_512.5, 0.0, -56_600.0],
            [(0, [0.0, 0.0, -250.0]), (1, [0.0, 0.0, 250.0])],
        ),
    ];
    for (filename, kind, pos, overrides) in cases {
        let Some(mdl_path) = resolve_item_mdl(filename) else {
            eprintln!("Skipping retail {filename} check (retail assets not present)");
            return;
        };
        let bytes = std::fs::read(&mdl_path).expect("read retail item mdl");
        let model = sh2_assets::formats::mdls::parse_mdl(&bytes).expect("parse retail item mdl");
        let world_no_ry = build_prop_world_matrix(0x0421, pos, [0.0, 0.0, 0.0]);
        for (idx, trans) in overrides {
            let init = model.initial_matrices[idx];
            let inv = model.inv_initial_matrices[idx];
            let p_bind = [init[0][3], init[1][3], init[2][3]];
            let base_local = compose_stage_model_bone_override(
                Some(init),
                Some(inv),
                [0.0, 0.0, 0.0],
                [0.0, 0.0, 0.0],
                true,
            );
            let moved_local = compose_stage_model_bone_override(
                Some(init),
                Some(inv),
                [0.0, 0.0, 0.0],
                trans,
                true,
            );
            let p0 = transform_pt(
                sh2_assets::formats::anm::mat4_mul(world_no_ry, base_local),
                p_bind,
            );
            let p1 = transform_pt(
                sh2_assets::formats::anm::mat4_mul(world_no_ry, moved_local),
                p_bind,
            );
            let delta = [p1[0] - p0[0], p1[1] - p0[1], p1[2] - p0[2]];
            for axis in 0..3 {
                assert!(
                    (delta[axis] - trans[axis]).abs() < 1e-2,
                    "{filename} ({kind:#06x}) bone {idx} axis {axis}: got world delta {delta:?}, expected {trans:?}"
                );
            }
        }
        // Specific `b_ell.mdl` sanity: opening separates the two gate leaves (`|z0 - z1| == 1800 mm`).
        if filename == "b_ell.mdl" {
            let p0_open = transform_pt(
                sh2_assets::formats::anm::mat4_mul(
                    world_no_ry,
                    compose_stage_model_bone_override(
                        Some(model.initial_matrices[0]),
                        Some(model.inv_initial_matrices[0]),
                        [0.0; 3],
                        [0.0, 0.0, -450.0],
                        true,
                    ),
                ),
                [
                    model.initial_matrices[0][0][3],
                    model.initial_matrices[0][1][3],
                    model.initial_matrices[0][2][3],
                ],
            );
            let p1_open = transform_pt(
                sh2_assets::formats::anm::mat4_mul(
                    world_no_ry,
                    compose_stage_model_bone_override(
                        Some(model.initial_matrices[1]),
                        Some(model.inv_initial_matrices[1]),
                        [0.0; 3],
                        [0.0, 0.0, 450.0],
                        true,
                    ),
                ),
                [
                    model.initial_matrices[1][0][3],
                    model.initial_matrices[1][1][3],
                    model.initial_matrices[1][2][3],
                ],
            );
            assert!(
                (p1_open[2] - p0_open[2]).abs() > 1_799.0,
                "b_ell.mdl open leaves must separate to 1800 mm apart (got {} vs {})",
                p0_open[2],
                p1_open[2]
            );
        }
    }
}

#[test]
fn test_sh2_408_cda_mdl_all_24_pistons_translate_in_model_space() {
    let Some(mdl_path) = resolve_item_mdl("cda.mdl") else {
        eprintln!("Skipping retail cda.mdl piston check (retail assets not present)");
        return;
    };
    let bytes = std::fs::read(&mdl_path)
        .unwrap_or_else(|e| panic!("failed to read retail cda.mdl at {:?}: {e}", mdl_path));
    let model =
        sh2_assets::formats::mdls::parse_mdl(&bytes).expect("parse retail cda.mdl (0x051f)");
    assert_eq!(model.initial_matrices.len(), 24);
    assert_eq!(model.inv_initial_matrices.len(), 24);

    let world_no_ry =
        build_prop_world_matrix(0x0421, [20_000.0, -1_000.0, 60_000.0], [0.0, 0.0, 0.0]);
    let mut dir_counts = [0usize; 4];
    for (idx, &dir) in ABSTRACT_DADDY_PISTON_DIRS.iter().enumerate() {
        dir_counts[dir as usize] += 1;
        let disp = 212.5_f32;
        let expected = match dir {
            0 => [disp, 0.0, 0.0],
            1 => [-disp, 0.0, 0.0],
            2 => [0.0, 0.0, disp],
            _ => [0.0, 0.0, -disp],
        };
        let init = model.initial_matrices[idx];
        let inv = model.inv_initial_matrices[idx];
        let p_bind = [init[0][3], init[1][3], init[2][3]];
        let skin_base = compose_stage_model_bone_override(
            Some(init),
            Some(inv),
            [0.0, 0.0, 0.0],
            [0.0, 0.0, 0.0],
            true,
        );
        let skin = compose_stage_model_bone_override(
            Some(init),
            Some(inv),
            [0.0, 0.0, 0.0],
            expected,
            true,
        );
        let p0 = transform_pt(
            sh2_assets::formats::anm::mat4_mul(world_no_ry, skin_base),
            p_bind,
        );
        let p1 = transform_pt(
            sh2_assets::formats::anm::mat4_mul(world_no_ry, skin),
            p_bind,
        );
        let delta = [p1[0] - p0[0], p1[1] - p0[1], p1[2] - p0[2]];
        for axis in 0..3 {
            assert!(
                (delta[axis] - expected[axis]).abs() < 1e-2,
                "cda.mdl bone {idx} (dir={dir}) axis {axis}: got delta={delta:?}, expected={expected:?}"
            );
        }
    }
    assert_eq!(dir_counts, [6, 8, 5, 5]);
}

#[test]
fn test_sh2_408_rotated_bind_bones_translate_in_model_space_without_retail_assets() {
    let cases: [(f32, [f32; 3], [f32; 3]); 4] = [
        (0.0, [-1200.0, -500.0, 0.0], [212.5, 0.0, 0.0]),
        (PI, [1200.0, -500.0, 0.0], [-212.5, 0.0, 0.0]),
        (FRAC_PI_2, [0.0, -500.0, -1200.0], [0.0, 0.0, 212.5]),
        (-FRAC_PI_2, [0.0, -500.0, 1200.0], [0.0, 0.0, -212.5]),
    ];
    for (yaw, p0, expected) in cases {
        let (s, c) = yaw.sin_cos();
        let init = [
            [c, 0.0, s, p0[0]],
            [0.0, 1.0, 0.0, p0[1]],
            [-s, 0.0, c, p0[2]],
            [0.0, 0.0, 0.0, 1.0],
        ];
        let inv_tx = -(c * p0[0] - s * p0[2]);
        let inv_tz = -(s * p0[0] + c * p0[2]);
        let inv = [
            [c, 0.0, -s, inv_tx],
            [0.0, 1.0, 0.0, -p0[1]],
            [s, 0.0, c, inv_tz],
            [0.0, 0.0, 0.0, 1.0],
        ];
        let base = compose_stage_model_bone_override(
            Some(init),
            Some(inv),
            [0.0, 0.0, 0.0],
            [0.0, 0.0, 0.0],
            true,
        );
        let moved = compose_stage_model_bone_override(
            Some(init),
            Some(inv),
            [0.0, 0.0, 0.0],
            expected,
            true,
        );
        let q0 = transform_pt(base, p0);
        let q1 = transform_pt(moved, p0);
        let delta = [q1[0] - q0[0], q1[1] - q0[1], q1[2] - q0[2]];
        for axis in 0..3 {
            assert!(
                (delta[axis] - expected[axis]).abs() < 1e-3,
                "yaw={yaw} axis {axis}: got delta={delta:?}, expected={expected:?}"
            );
        }
    }
}

#[test]
fn test_sh2_408_stage_model_rotation_still_pivots_around_bind_joint() {
    let init = [
        [1.0, 0.0, 0.0, 100.0],
        [0.0, 1.0, 0.0, -50.0],
        [0.0, 0.0, 1.0, 200.0],
        [0.0, 0.0, 0.0, 1.0],
    ];
    let inv = [
        [1.0, 0.0, 0.0, -100.0],
        [0.0, 1.0, 0.0, 50.0],
        [0.0, 0.0, 1.0, -200.0],
        [0.0, 0.0, 0.0, 1.0],
    ];
    let skin = compose_stage_model_bone_override(
        Some(init),
        Some(inv),
        [0.0, FRAC_PI_2, 0.0],
        [0.0, 0.0, 0.0],
        false,
    );
    let pivot = [100.0, -50.0, 200.0];
    let out = transform_pt(skin, pivot);
    for i in 0..3 {
        assert!((out[i] - pivot[i]).abs() < 1e-3);
    }
    let _ = StageModelManager::default();
}
