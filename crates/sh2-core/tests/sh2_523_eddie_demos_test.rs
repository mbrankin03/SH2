//! Retail-asset & deterministic parity tests for Stage 37 Eddie Meat Locker DramaDemos
//! (`#73 killer_edi_2`, `#74 killer_edi_3`, `#75 killer_edi_4`, `SH2-523`).
//!
//! Verifies 1:1 `sh2pc.exe` cross-directory `.anm`/`.cls` resolution (`ModelLoadInfo`
//! `0x008cd120`, `0x008cd328`, `0x008cd364`, `0x008cd460`) and exact per-actor frame offsets
//! (`FUN_0053bbd0`, `FUN_0053c360`, `FUN_00540970`, `FUN_00541310`).

use std::path::PathBuf;

use sh2_assets::formats::anm::parse_anm;
use sh2_assets::formats::cls::parse_cls;
use sh2_assets::formats::demo::parse_demo_dds;
use sh2_assets::formats::mdls::parse_mdl;
use sh2_core::cutscene::{
    derive_demo_actor_anm_and_cls_paths, find_drama_demo_by_id, DramaDemoPlayer,
};

fn retail_data_root() -> Option<PathBuf> {
    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let workspace_root = manifest_dir.parent()?.parent()?;
    let candidates = [
        workspace_root
            .join("Silent-Hill-2-Restless-Dreams_Win_EN_Full-Rip")
            .join("Silent Hill 2"),
        PathBuf::from(
            "/home/matthewb/Documents/SH2-Port/Silent-Hill-2-Restless-Dreams_Win_EN_Full-Rip/Silent Hill 2",
        ),
    ];
    candidates
        .into_iter()
        .find(|p| p.join("data/demo/killer_edi/killer_edi_2.dds").exists())
}

#[test]
fn sh2_523_cross_directory_anm_cls_routing_matches_sh2pc_file_defs() {
    // `#73 killer_edi_2`: `lll_edi_pos` -> `data/demo/killer_edi_d/lll_edi.anm` (`File_Def 0x007db9b4`).
    assert_eq!(
        derive_demo_actor_anm_and_cls_paths("data/demo/killer_edi/killer_edi_2.dds", "lll_edi_pos"),
        ("data/demo/killer_edi_d/lll_edi.anm".to_string(), None),
    );
    assert_eq!(
        derive_demo_actor_anm_and_cls_paths("data/demo/killer_edi/killer_edi_2.dds", "b_d06_pos"),
        ("data/demo/killer_edi/b_d06.anm".to_string(), None),
    );

    // `#75 killer_edi_4`: `hhh_jms_pos` -> `data/demo/killer_edi_i/hhh_jms.{anm,cls}`
    // (`File_Def 0x007d55e4`/`0x007d55f4`); `hhh_edi_pos` stays in `killer_edi_e`
    // (`ModelLoadInfo 0x008cd328`/`0x008cd460`, `File_Def 0x007b96b4`/`0x007b96c4`).
    assert_eq!(
        derive_demo_actor_anm_and_cls_paths(
            "data/demo/killer_edi_e/killer_edi_4.dds",
            "hhh_jms_pos"
        ),
        (
            "data/demo/killer_edi_i/hhh_jms.anm".to_string(),
            Some("data/demo/killer_edi_i/hhh_jms.cls".to_string()),
        ),
    );
    assert_eq!(
        derive_demo_actor_anm_and_cls_paths(
            "data/demo/killer_edi_e/killer_edi_4.dds",
            "hhh_edi_pos"
        ),
        (
            "data/demo/killer_edi_e/hhh_edi.anm".to_string(),
            Some("data/demo/killer_edi_e/hhh_edi.cls".to_string()),
        ),
    );
}

#[test]
fn sh2_523_retail_eddie_demos_73_74_75_resolve_and_stay_in_bounds() {
    let Some(root) = retail_data_root() else {
        eprintln!("Skipping SH2-523 retail-asset test: retail data not found");
        return;
    };

    struct ExpectedActor {
        name: &'static str,
        anm_path: &'static str,
        cls_path: Option<&'static str>,
        anm_offset: u16,
        cls_offset: u16,
        expected_anm_total: usize,
        expected_cls_total: Option<usize>,
    }

    let cases: &[(&str, u16, u32, &[ExpectedActor])] = &[
        (
            "killer_edi_2",
            73,
            76,
            &[
                ExpectedActor {
                    name: "b_d06_pos",
                    anm_path: "data/demo/killer_edi/b_d06.anm",
                    cls_path: None,
                    anm_offset: 2872,
                    cls_offset: 2872,
                    expected_anm_total: 2948,
                    expected_cls_total: None,
                },
                ExpectedActor {
                    name: "lll_edi_pos",
                    anm_path: "data/demo/killer_edi_d/lll_edi.anm",
                    cls_path: None,
                    anm_offset: 437,
                    cls_offset: 0,
                    expected_anm_total: 513,
                    expected_cls_total: None,
                },
            ],
        ),
        (
            "killer_edi_3",
            74,
            2570,
            &[
                ExpectedActor {
                    name: "b_d10_pos",
                    anm_path: "data/demo/killer_edi_e/b_d10.anm",
                    cls_path: None,
                    anm_offset: 0,
                    cls_offset: 0,
                    expected_anm_total: 4052,
                    expected_cls_total: None,
                },
                ExpectedActor {
                    name: "hhh_edi_pos",
                    anm_path: "data/demo/killer_edi_e/hhh_edi.anm",
                    cls_path: Some("data/demo/killer_edi_e/hhh_edi.cls"),
                    anm_offset: 2,
                    cls_offset: 0,
                    expected_anm_total: 4054,
                    expected_cls_total: Some(4052),
                },
                ExpectedActor {
                    name: "hhl_jms_pos",
                    anm_path: "data/demo/killer_edi_e/hhl_jms.anm",
                    cls_path: Some("data/demo/killer_edi_e/hhl_jms.cls"),
                    anm_offset: 0,
                    cls_offset: 0,
                    expected_anm_total: 2570,
                    expected_cls_total: Some(2570),
                },
                ExpectedActor {
                    name: "i_colt_pos",
                    anm_path: "data/demo/killer_edi_e/i_colt.anm",
                    cls_path: None,
                    anm_offset: 2,
                    cls_offset: 0,
                    expected_anm_total: 4054,
                    expected_cls_total: None,
                },
            ],
        ),
        (
            "killer_edi_4",
            75,
            1482,
            &[
                ExpectedActor {
                    name: "b_d10_pos",
                    anm_path: "data/demo/killer_edi_e/b_d10.anm",
                    cls_path: None,
                    anm_offset: 2570,
                    cls_offset: 2570,
                    expected_anm_total: 4052,
                    expected_cls_total: None,
                },
                ExpectedActor {
                    name: "hhh_edi_pos",
                    anm_path: "data/demo/killer_edi_e/hhh_edi.anm",
                    cls_path: Some("data/demo/killer_edi_e/hhh_edi.cls"),
                    anm_offset: 2572,
                    cls_offset: 2570,
                    expected_anm_total: 4054,
                    expected_cls_total: Some(4052),
                },
                ExpectedActor {
                    name: "hhh_jms_pos",
                    anm_path: "data/demo/killer_edi_i/hhh_jms.anm",
                    cls_path: Some("data/demo/killer_edi_i/hhh_jms.cls"),
                    anm_offset: 0,
                    cls_offset: 0,
                    expected_anm_total: 1482,
                    expected_cls_total: Some(1482),
                },
                ExpectedActor {
                    name: "i_colt_pos",
                    anm_path: "data/demo/killer_edi_e/i_colt.anm",
                    cls_path: None,
                    anm_offset: 2572,
                    cls_offset: 2570,
                    expected_anm_total: 4054,
                    expected_cls_total: None,
                },
            ],
        ),
    ];

    for &(demo_id, demo_no, expected_frames, expected_actors) in cases {
        let info = find_drama_demo_by_id(demo_id)
            .unwrap_or_else(|| panic!("missing catalog entry for {demo_id}"));
        assert_eq!(info.demo_no, demo_no);
        assert_eq!(
            info.anm_frame_offset, 0,
            "{demo_id} must keep uniform anm_frame_offset = 0"
        );

        let dds_bytes = std::fs::read(root.join(info.dds_path))
            .unwrap_or_else(|e| panic!("failed to read {}: {e}", info.dds_path));
        let script = parse_demo_dds(&dds_bytes)
            .unwrap_or_else(|e| panic!("failed to parse {}: {e}", info.dds_path));
        assert_eq!(script.header.total_frames, expected_frames);

        let player = DramaDemoPlayer::new(*info, script, false);
        assert_eq!(player.actors.len(), expected_actors.len());

        for exp in expected_actors {
            let actor = player
                .actors
                .iter()
                .find(|a| a.actor_name.eq_ignore_ascii_case(exp.name))
                .unwrap_or_else(|| panic!("{demo_id}: missing actor {}", exp.name));

            assert_eq!(actor.anm_path, exp.anm_path, "{demo_id}/{}", exp.name);
            assert_eq!(
                actor.cls_path.as_deref(),
                exp.cls_path,
                "{demo_id}/{}",
                exp.name
            );
            assert_eq!(
                actor.anm_frame_offset, exp.anm_offset,
                "{demo_id}/{} anm_frame_offset",
                exp.name
            );
            assert_eq!(
                actor.cls_frame_offset, exp.cls_offset,
                "{demo_id}/{} cls_frame_offset",
                exp.name
            );

            let mdl_path = actor
                .anim_info
                .unwrap_or_else(|| panic!("{demo_id}/{}: missing anim_info", exp.name))
                .mdl_path;
            let mdl_bytes = std::fs::read(root.join(mdl_path))
                .unwrap_or_else(|e| panic!("failed to read {mdl_path}: {e}"));
            let mdl =
                parse_mdl(&mdl_bytes).unwrap_or_else(|e| panic!("failed to parse {mdl_path}: {e}"));

            let anm_bytes = std::fs::read(root.join(&actor.anm_path))
                .unwrap_or_else(|e| panic!("failed to read {}: {e}", actor.anm_path));
            let anm = parse_anm(&anm_bytes, mdl.bone_count, &mdl.parents)
                .unwrap_or_else(|e| panic!("failed to parse {}: {e}", actor.anm_path));
            assert_eq!(
                anm.frames.len(),
                exp.expected_anm_total,
                "{demo_id}/{} .anm frame count",
                exp.name
            );

            let last_anm_frame = actor.global_anm_frame((expected_frames - 1) as f32);
            assert!(
                last_anm_frame < anm.frames.len() as f32,
                "{demo_id}/{} last_anm_frame={last_anm_frame} >= anm.len()={}",
                exp.name,
                anm.frames.len()
            );

            if let (Some(cls_rel), Some(exp_cls_total)) =
                (actor.cls_path.as_deref(), exp.expected_cls_total)
            {
                let cls_bytes = std::fs::read(root.join(cls_rel))
                    .unwrap_or_else(|e| panic!("failed to read {cls_rel}: {e}"));
                let cls = parse_cls(&cls_bytes)
                    .unwrap_or_else(|e| panic!("failed to parse {cls_rel}: {e}"));
                let cls_total: usize = cls.blocks.iter().map(|b| b.n_frames as usize).sum();
                assert_eq!(
                    cls_total, exp_cls_total,
                    "{demo_id}/{} .cls total frames",
                    exp.name
                );
                let last_cls_frame = actor.global_cls_frame((expected_frames - 1) as f32);
                assert!(
                    last_cls_frame < cls_total as f32,
                    "{demo_id}/{} last_cls_frame={last_cls_frame} >= cls_total={cls_total}",
                    exp.name
                );
            }
        }
    }
}
