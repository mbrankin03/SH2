//! Act 2A boss lifecycle (`Abstract Daddy` & `Eddie`), headless `GoldenPathRunner` walk
//! (`Stages 28 -> 39`), `savepack` validation, and `ACT2A_DRAMA_DEMO_CATALOG` retail `.dds`
//! verification (`SH2-250`).

use std::path::Path;

use sh2_assets::formats::demo::parse_demo_dds;
use sh2_assets::formats::mes::parse_mes;
use sh2_core::ai::AiBossEvents;
use sh2_core::campaign::save::{CampaignSaveSnapshot, SAVE_FORMAT_VERSION};
use sh2_core::campaign::{
    CampaignBoatPhase, CampaignBoatTracker, GoldenPathAction, GoldenPathAssertion, GoldenPathRunner,
};
use sh2_core::config::{ActionDifficulty, RiddleDifficulty};
use sh2_core::cutscene::{find_drama_demo_by_id, find_drama_demo_by_no, ACT2A_DRAMA_DEMO_CATALOG};
use sh2_core::events::stage_programs::act2_labyrinth_lake::{
    eddie_lake::{EDDIE_R1_SPAWN_POS_MM, EDDIE_R2_SPAWN_POS_MM},
    labyrinth::ABSTRACT_DADDY_SPAWN_POS_MM,
};
use sh2_core::events::{ClearData, PuzzleState};
use sh2_core::inventory::InventoryManager;
use sh2_core::scenario::ScenarioKind;
use sh2_core::simulation::SimulationCore;

use super::{retail_resolver, run_prog_to_completion, RETAIL_ROOT};

#[test]
fn sh2_250_abstract_daddy_and_eddie_boss_spawns_and_flag_wiring() {
    let mut sim = SimulationCore::new(ScenarioKind::LetterFromSilentHeaven);
    let mut puzzle = PuzzleState::default();
    let mut inv = InventoryManager::new();

    // Stage 35 `#3`: Abstract Daddy intro (`demo 67`) spawns `0x204` (`sub_type 0x0d`)
    let (mut r35_3, _) = run_prog_to_completion(
        35,
        3,
        Some(333),
        &[0],
        &mut sim.scenario.flags,
        &mut puzzle,
        &mut inv,
        RiddleDifficulty::Normal,
    );
    assert_eq!(r35_3.take_requested_demo(), Some(67));
    assert_eq!(r35_3.scripted_enemy_spawns().len(), 1);
    assert_eq!(r35_3.scripted_enemy_spawns()[0].kind, 0x0204);
    assert_eq!(r35_3.scripted_enemy_spawns()[0].id, 0x0d);
    assert_eq!(r35_3.scripted_enemy_spawns()[0].sub_type, 6);
    assert_eq!(
        r35_3.scripted_enemy_spawns()[0].position_mm,
        ABSTRACT_DADDY_SPAWN_POS_MM
    );

    // Boss defeat sets `flag 334` (`enPAPCtrlDown` `0x0015baf0:1156`)
    sim.scenario.apply_boss_events(&AiBossEvents {
        abstract_daddy_defeated: true,
        ..AiBossEvents::default()
    });
    assert!(sim.scenario.flags.get(334));

    // Stage 35 `#4`: Abstract Daddy outro (`demo 68`) despawns `0x204`
    let (mut r35_4, _) = run_prog_to_completion(
        35,
        4,
        Some(335),
        &[0],
        &mut sim.scenario.flags,
        &mut puzzle,
        &mut inv,
        RiddleDifficulty::Normal,
    );
    assert_eq!(r35_4.take_requested_demo(), Some(68));
    assert_eq!(r35_4.scripted_enemy_despawns().len(), 1);
    assert_eq!(r35_4.scripted_enemy_despawns()[0].kind, 0x0204);

    // Stage 37 `#1..#4`: Eddie 2-room boss spawns, despawns & flags `373`, `374`, `626`
    let (mut r37_1, _) = run_prog_to_completion(
        37,
        1,
        Some(375),
        &[0],
        &mut sim.scenario.flags,
        &mut puzzle,
        &mut inv,
        RiddleDifficulty::Normal,
    );
    assert_eq!(r37_1.take_requested_demo(), Some(72));
    assert_eq!(r37_1.scripted_enemy_spawns()[0].kind, 0x0205);
    assert_eq!(
        r37_1.scripted_enemy_spawns()[0].position_mm,
        EDDIE_R1_SPAWN_POS_MM
    );

    sim.scenario.apply_boss_events(&AiBossEvents {
        eddie_room1_escaped: true,
        ..AiBossEvents::default()
    });
    assert!(sim.scenario.flags.get(373));

    let (mut r37_2, _) = run_prog_to_completion(
        37,
        2,
        Some(376),
        &[0],
        &mut sim.scenario.flags,
        &mut puzzle,
        &mut inv,
        RiddleDifficulty::Normal,
    );
    assert_eq!(r37_2.take_requested_demo(), Some(73));
    assert_eq!(r37_2.scripted_enemy_despawns()[0].kind, 0x0205);

    let (mut r37_3, _) = run_prog_to_completion(
        37,
        3,
        Some(377),
        &[0],
        &mut sim.scenario.flags,
        &mut puzzle,
        &mut inv,
        RiddleDifficulty::Normal,
    );
    assert_eq!(r37_3.take_requested_demo(), Some(74));
    assert_eq!(
        r37_3.scripted_enemy_spawns()[0].position_mm,
        EDDIE_R2_SPAWN_POS_MM
    );

    sim.scenario.apply_boss_events(&AiBossEvents {
        eddie_room2_dead: true,
        ..AiBossEvents::default()
    });
    assert!(sim.scenario.flags.get(374));

    let (mut r37_4, _) = run_prog_to_completion(
        37,
        4,
        Some(378),
        &[0],
        &mut sim.scenario.flags,
        &mut puzzle,
        &mut inv,
        RiddleDifficulty::Normal,
    );
    assert_eq!(r37_4.take_requested_demo(), Some(75));
    assert_eq!(r37_4.scripted_enemy_despawns()[0].kind, 0x0205);
    assert!(
        sim.scenario.flags.get(626),
        "Stage 37 prog[4] (`0x0057f200`) must set flag 626"
    );
}

#[test]
fn sh2_250_act2a_headless_golden_path_stage28_to_stage39_and_savepacks() {
    let Some(resolver) = retail_resolver() else {
        return;
    };

    let checkpoints: &[(u16, &str, [f32; 3])] = &[
        (28, "ps01", [-20_000.0, 0.0, 20_000.0]),
        (29, "ps13", [-20_000.0, 0.0, 20_000.0]),
        (30, "ps55", [0.0, 0.0, 0.0]),
        (31, "ps21", [-100_000.0, 0.0, 89_000.0]),
        (32, "ps29", [0.0, 0.0, 0.0]),
        (33, "ps47", [-20_000.0, 0.0, -50_000.0]),
        (34, "ps66", [0.0, 0.0, 0.0]),
        (35, "ps97", [20_071.975, 0.0, 59_529.0]),
        (36, "ps105", [60_000.0, 0.0, -60_000.0]),
        (37, "ps189", [100_032.55, 0.0, -101_094.85]),
        (38, "cd01", [-5_768.15, 0.0, -99_725.3]),
        (39, "rr01", [-9_560.6, 0.0, -18_665.95]),
    ];

    for &(stage_id, room_code, pos_mm) in checkpoints {
        let mut runner = GoldenPathRunner::from_checkpoint(
            resolver.clone(),
            stage_id,
            Some(room_code.to_string()),
            pos_mm,
            0.0,
            &[251, 168],
            &[(18, 1), (1, 1)],
        );
        let report = runner
            .run_script(&[
                GoldenPathAction::WaitForStage {
                    stage_id,
                    max_frames: 120,
                },
                GoldenPathAction::StepFrames { frames: 15 },
                GoldenPathAction::Assert(GoldenPathAssertion::AssertNoSoftlock),
            ])
            .unwrap_or_else(|e| panic!("Stage {stage_id} ({room_code}) golden path failed: {e}"));
        assert_eq!(report.final_stage_id, stage_id);

        if stage_id == 38 {
            assert_eq!(
                CampaignBoatTracker::evaluate_phase(38, &runner.sim.scenario.flags),
                CampaignBoatPhase::ParkedAtPier
            );
            runner.sim.scenario.flags.set(654, true);
            assert!(CampaignBoatTracker::is_rowing_active(
                38,
                &runner.sim.scenario.flags
            ));
        }

        let snap = CampaignSaveSnapshot {
            scenario: ScenarioKind::LetterFromSilentHeaven,
            stage_id,
            room_id: room_code.to_string(),
            player_position: pos_mm,
            player_yaw: 0.0,
            action_difficulty: ActionDifficulty::Normal,
            riddle_difficulty: RiddleDifficulty::Normal,
            play_time_secs: 3600.0,
            save_count: 5,
            save_version: SAVE_FORMAT_VERSION,
            save_point_name_id: stage_id,
            secondary_timer_secs: 0.0,
            player_hp: 100.0,
            player_max_hp: 100.0,
            clear_data: ClearData::default(),
            previous_total_rank: 0,
            spray_pow: 0,
            event_flags_words: Vec::new(),
            inventory_items: vec![(18, 1), (1, 1)],
            thumbnail_rgba: None,
            ending_tracker: sh2_core::endings::EndingPointTracker::default(),
            jms_damage_total: 0.0,
            mar_damage_by_enemy: 0.0,
            mar_damage_by_jms: 0.0,
        };
        snap.validate()
            .expect("Act 2A savepack must pass CheckSaveData");
        let bin = snap.to_binary_bytes().expect("savepack binary encode");
        let decoded =
            CampaignSaveSnapshot::from_binary_bytes(&bin).expect("savepack binary decode");
        assert_eq!(decoded.stage_id, stage_id);
        assert_eq!(decoded.room_id, room_code);
    }
}

#[test]
fn sh2_250_all_act2a_drama_demo_catalog_assets_exist_and_parse() {
    if !Path::new(&format!("{RETAIL_ROOT}/data/demo/boat1/boat1.dds")).exists() {
        return;
    }
    assert_eq!(ACT2A_DRAMA_DEMO_CATALOG.len(), 24);
    for entry in ACT2A_DRAMA_DEMO_CATALOG {
        assert_eq!(
            find_drama_demo_by_id(entry.id).map(|d| d.id),
            Some(entry.id),
            "find_drama_demo_by_id({}) must resolve {}",
            entry.id,
            entry.id
        );
        let expected_by_no = match entry.id {
            "edi_korosu_c" | "edi_korosu_e" => "edi_korosu",
            other => other,
        };
        assert_eq!(
            find_drama_demo_by_no(entry.demo_no).map(|d| d.id),
            Some(expected_by_no),
            "find_drama_demo_by_no({}) must resolve {}",
            entry.demo_no,
            expected_by_no
        );
        let dds_bytes = std::fs::read(format!("{RETAIL_ROOT}/{}", entry.dds_path))
            .unwrap_or_else(|e| panic!("Missing {}: {e}", entry.dds_path));
        let dds = parse_demo_dds(&dds_bytes)
            .unwrap_or_else(|e| panic!("Failed to parse {}: {e}", entry.dds_path));
        assert!(dds.header.total_frames > 0, "{} has 0 frames", entry.id);

        let mes_bytes = std::fs::read(format!("{RETAIL_ROOT}/{}", entry.mes_path))
            .unwrap_or_else(|e| panic!("Missing {}: {e}", entry.mes_path));
        let mes = parse_mes(&mes_bytes)
            .unwrap_or_else(|e| panic!("Failed to parse {}: {e}", entry.mes_path));
        assert!(!mes.messages.is_empty(), "{} has empty .mes", entry.id);

        assert!(
            Path::new(&format!("{RETAIL_ROOT}/data/{}", entry.stage_map_path)).exists(),
            "Missing {} for {}",
            entry.stage_map_path,
            entry.id
        );
    }
}
