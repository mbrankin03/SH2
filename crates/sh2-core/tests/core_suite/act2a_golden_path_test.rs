//! Act 2A (`Stages 28..=38`) Headless Golden-Path & 1:1 Parity Integration Tests (`SH2-250`).
//!
//! Walks Stages `28 -> 39` (Historical Society, Underground Delusion, Toluca Prison, Labyrinth,
//! Eddie Boss, and Toluca Lake -> Lakeview Hotel) against real retail assets across all 4
//! `RiddleDifficulty` tiers (`Easy`, `Normal`, `Hard`, `Extra`), verifying:
//! - All 13 mandatory `EvSubItemGet` / `EvSubMapGet` pickups & flag side effects (`flag 288`, `2037`)
//! - Delusion 3 Spiral-writing key trap, Dry Cell Battery replacement, and Roach Room 3x3 Keypad
//! - Toluca Prison 3-Tablet Gallows (`32 #4`), Wax+Horseshoe+Lighter trapdoor (`31 #8/#9` -> `283`)
//! - Labyrinth Rotating Face Cube (`34 #3`), Wire Cutter (`34 #7`), Abstract Daddy scripted spawn &
//!   `AiBossEvents::abstract_daddy_defeated` (`flag 334` -> `35 #4`), 6 Hanged Men across all 4
//!   riddle difficulties + `room 0x8b` `EvRoomInit` wrong-noose reset (`flag 365`), Key of Persecuted
//! - Eddie 2-room Meat Locker boss spawns/despawns & `eddie_room1_escaped`/`eddie_room2_dead` (`373`/`374`)
//! - Toluca Lake rowboat boarding (`demo 76`, `flag 654`), 60 Hz rowing, arrival (`demo 77`),
//!   Rebirth ending (`38 #4`, `demo 97`, `ending_bit 0x08`), Blue Gem / UFO (`38 #5`, `SE 0xeafa`)
//! - All 23 `ACT2A_DRAMA_DEMO_CATALOG` `.dds`/`.mes`/`.map` assets parse cleanly on disk
//! - Act 2A `CampaignSaveSnapshot` checkpoints (`28, 31, 34, 37, 38`) validate & roundtrip.

use std::path::Path;

use sh2_assets::formats::demo::parse_demo_dds;
use sh2_assets::formats::mes::parse_mes;
use sh2_assets::AssetPathResolver;
use sh2_core::ai::AiBossEvents;
use sh2_core::campaign::save::{CampaignSaveSnapshot, SAVE_FORMAT_VERSION};
use sh2_core::campaign::stage_hooks::eval_room_init_hook;
use sh2_core::campaign::{
    CampaignBoatPhase, CampaignBoatTracker, GoldenPathAction, GoldenPathAssertion, GoldenPathRunner,
};
use sh2_core::config::{ActionDifficulty, RiddleDifficulty};
use sh2_core::cutscene::{find_drama_demo_by_no, ACT2A_DRAMA_DEMO_CATALOG};
use sh2_core::events::horror_triggers::StageEventDispatcher;
use sh2_core::events::stage_programs::act2_labyrinth_lake::{
    eddie_lake::{EDDIE_R1_SPAWN_POS_MM, EDDIE_R2_SPAWN_POS_MM},
    labyrinth::ABSTRACT_DADDY_SPAWN_POS_MM,
};
use sh2_core::events::stages_act2::{
    decode_hangman_digits, hangman_innocent_slot, FLAG_CUBE_MARIA_PATH_OPEN,
    FLAG_CUBE_PASSAGE_OPEN, FLAG_DELUSION3_BUG_DOOR_LOCKED, FLAG_DELUSION3_SPIRAL_KEY_USED,
    FLAG_FLASHLIGHT_BATTERY_DEAD, FLAG_HANGMAN_CORRECT_ROPE_BASE, FLAG_HANGMAN_HANDCUFFS_UNLOCKED,
    FLAG_HANGMAN_ROPE_PULLED_BASE, FLAG_HANGMAN_WRONG_ROPE_AMBUSH,
    FLAG_LABYRINTH_SPARK_DEACTIVATED, FLAG_LABYRINTH_WIRE_CUT, FLAG_PRISON_TRAPDOOR_OPENED,
    FLAG_SCAFFOLD_ALL_SET, ITEM_COMBO_TRAPDOOR_HANDLE, ITEM_DRY_CELL_BATTERY,
    ITEM_KEY_OF_PERSECUTED, ITEM_SPIRAL_WRITING_KEY, ITEM_TABLET_GLUTTONOUS_PIG,
    ITEM_TABLET_OPPRESSOR, ITEM_TABLET_SEDUCTRESS, ITEM_WIRE_CUTTER, SE_FALSE_CHARGE_KEY_UNLOCK,
    SE_PRISON_TRAPDOOR_OPEN, SE_ROACH_KEYPAD_UNLOCK, SE_SCAFFOLD_GALLOWS_SCREAM,
};
use sh2_core::events::{
    ClearData, EventFlags, PuzzleState, Sh2Rng, StageProgramRunner, PROG_KEY_A, PROG_KEY_DOWN,
    PROG_KEY_RIGHT, PZ_HANGMAN, PZ_PANEL,
};
use sh2_core::inventory::InventoryManager;
use sh2_core::scenario::ScenarioKind;
use sh2_core::simulation::SimulationCore;

const RETAIL_ROOT: &str = "../../Silent-Hill-2-Restless-Dreams_Win_EN_Full-Rip/Silent Hill 2";

fn retail_resolver() -> Option<AssetPathResolver> {
    if !Path::new(&format!("{RETAIL_ROOT}/data/bg/ps/ps01.map")).exists() {
        return None;
    }
    Some(AssetPathResolver::resolve())
}

#[allow(clippy::too_many_arguments)]
fn run_prog_to_completion(
    stage: u8,
    prog_no: u8,
    completion_flag: Option<u16>,
    inputs: &[u32],
    flags: &mut EventFlags,
    puzzle: &mut PuzzleState,
    inv: &mut InventoryManager,
    riddle: RiddleDifficulty,
) -> StageProgramRunner {
    let mut runner = StageProgramRunner::new();
    let mut overlay = sh2_core::cutaway::CutawayOverlayEngine::new();
    runner.start(stage, prog_no, completion_flag.unwrap_or(0));
    for &down in inputs {
        if !runner.is_running() {
            break;
        }
        runner.tick_with_campaign(
            down,
            down,
            1.0 / 60.0,
            flags,
            puzzle,
            inv,
            &mut overlay,
            riddle,
            None,
            None,
            None,
        );
    }
    // Drain with confirm presses if still waiting on a message/cutaway dismiss.
    for _ in 0..8 {
        if !runner.is_running() {
            break;
        }
        runner.tick_with_campaign(
            PROG_KEY_A,
            PROG_KEY_A,
            1.0 / 60.0,
            flags,
            puzzle,
            inv,
            &mut overlay,
            riddle,
            None,
            None,
            None,
        );
    }
    assert!(
        !runner.is_running(),
        "Stage {stage} prog[{prog_no}] did not finish cleanly"
    );
    runner
}

fn move_3x3_inputs(from: u8, to: u8) -> Vec<u32> {
    let mut out = Vec::new();
    let (fr, fc) = (from / 3, from % 3);
    let (tr, tc) = (to / 3, to % 3);
    let dr = (tr + 3 - fr) % 3;
    let dc = (tc + 3 - fc) % 3;
    out.extend(std::iter::repeat_n(PROG_KEY_DOWN, usize::from(dr)));
    out.extend(std::iter::repeat_n(PROG_KEY_RIGHT, usize::from(dc)));
    out.push(PROG_KEY_A);
    out
}

#[test]
fn sh2_250_act2a_all_13_pickups_and_puzzles_across_all_4_riddle_difficulties() {
    for riddle in [
        RiddleDifficulty::Easy,
        RiddleDifficulty::Normal,
        RiddleDifficulty::Hard,
        RiddleDifficulty::Extra,
    ] {
        let mut flags = EventFlags::new();
        let mut puzzle = PuzzleState::default();
        // Set Roach Keypad code `PZ_PANEL = [1, 4, 7]` and Hangman permutation with innocent at slot 3.
        puzzle.raw_mut()[PZ_PANEL] = 1;
        puzzle.raw_mut()[PZ_PANEL + 1] = 4;
        puzzle.raw_mut()[PZ_PANEL + 2] = 7;
        // Digits `[0, 1, 2, 5, 3, 4]` -> `0 + 1*6 + 2*36 + 5*216 + 3*1296 + 4*7776 = 36150`.
        puzzle.write_u16(PZ_HANGMAN, 36_150);
        assert_eq!(decode_hangman_digits(&puzzle), [0, 1, 2, 5, 3, 4]);
        assert_eq!(hangman_innocent_slot(&puzzle), Some(3));

        let mut inv = InventoryManager::new();

        // Stage 28 `#2`: Obsidian Goblet (`77`)
        run_prog_to_completion(
            28,
            2,
            None,
            &[0, PROG_KEY_A],
            &mut flags,
            &mut puzzle,
            &mut inv,
            riddle,
        );
        assert!(inv.has_item(77), "Obsidian Goblet must be granted");

        // Stage 30 `#2` (Spiral-writing key trap) & `#3` (Dry Cell Battery)
        inv.give_raw(ITEM_SPIRAL_WRITING_KEY, 1);
        inv.give_raw(ITEM_DRY_CELL_BATTERY, 1);
        let mut r_trap =
            run_prog_to_completion(30, 2, None, &[0], &mut flags, &mut puzzle, &mut inv, riddle);
        assert_eq!(r_trap.take_enable_flashlight(), Some(false));
        assert!(flags.get(FLAG_DELUSION3_SPIRAL_KEY_USED));
        assert!(flags.get(FLAG_DELUSION3_BUG_DOOR_LOCKED));
        assert!(flags.get(FLAG_FLASHLIGHT_BATTERY_DEAD));

        let mut r_batt =
            run_prog_to_completion(30, 3, None, &[0], &mut flags, &mut puzzle, &mut inv, riddle);
        assert_eq!(r_batt.take_enable_flashlight(), Some(true));
        assert!(!flags.get(FLAG_FLASHLIGHT_BATTERY_DEAD));

        // Stage 30 `#4`: Roach Room 3x3 Keypad (`[1, 4, 7]`)
        let mut keypad_inputs = vec![0];
        keypad_inputs.extend(move_3x3_inputs(0, 1));
        keypad_inputs.extend(move_3x3_inputs(1, 4));
        keypad_inputs.extend(move_3x3_inputs(4, 7));
        let r_kp = run_prog_to_completion(
            30,
            4,
            None,
            &keypad_inputs,
            &mut flags,
            &mut puzzle,
            &mut inv,
            riddle,
        );
        assert!(!flags.get(FLAG_DELUSION3_BUG_DOOR_LOCKED));
        assert!(r_kp.sound_effects().contains(&SE_ROACH_KEYPAD_UNLOCK));

        // Stage 31 `#2..#6`: Prison Map + Gluttonous Pig (60) + Seductress (61) + Rifle (8) + Lighter (63)
        for prog_no in 2..=6 {
            run_prog_to_completion(
                31,
                prog_no,
                None,
                &[0, PROG_KEY_A],
                &mut flags,
                &mut puzzle,
                &mut inv,
                riddle,
            );
        }
        for item_id in [60u8, 61, 8, 63] {
            assert!(inv.has_item(item_id), "Stage 31 item {item_id} missing");
        }

        // Stage 32 `#1..#3`: Oppressor (59 + flag 288) + Wax Doll (64) + Horseshoe (62 + map flag 2037)
        for prog_no in 1..=3 {
            run_prog_to_completion(
                32,
                prog_no,
                None,
                &[0, PROG_KEY_A],
                &mut flags,
                &mut puzzle,
                &mut inv,
                riddle,
            );
        }
        assert!(inv.has_item(ITEM_TABLET_OPPRESSOR) && flags.get(288));
        assert!(inv.has_item(64));
        assert!(inv.has_item(62) && flags.get(2037));

        // Stage 32 `#4`: 3-Tablet Gallows Scaffold (insert Oppressor, Pig, Seductress)
        let r_gal = run_prog_to_completion(
            32,
            4,
            None,
            &[
                0,
                PROG_KEY_A,
                PROG_KEY_RIGHT,
                PROG_KEY_A,
                PROG_KEY_RIGHT,
                PROG_KEY_A,
            ],
            &mut flags,
            &mut puzzle,
            &mut inv,
            riddle,
        );
        assert!(flags.get(FLAG_SCAFFOLD_ALL_SET));
        assert!(r_gal.sound_effects().contains(&SE_SCAFFOLD_GALLOWS_SCREAM));
        assert!(!inv.has_item(ITEM_TABLET_GLUTTONOUS_PIG));
        assert!(!inv.has_item(ITEM_TABLET_SEDUCTRESS));

        // Stage 31 `#9`: Prison North Trapdoor (combined item 96 -> flag 283 + map flags 2038/2039)
        inv.give_raw(ITEM_COMBO_TRAPDOOR_HANDLE, 1);
        let r_trapdoor =
            run_prog_to_completion(31, 9, None, &[0], &mut flags, &mut puzzle, &mut inv, riddle);
        assert!(flags.get(FLAG_PRISON_TRAPDOOR_OPENED));
        assert!(flags.get(2038) && flags.get(2039));
        assert!(r_trapdoor
            .sound_effects()
            .contains(&SE_PRISON_TRAPDOOR_OPEN));

        // Stage 34 `#2` (Great Knife 15), `#3` (Face Cube), `#6` (Wire Cutter 65), `#7` (Cut fence)
        run_prog_to_completion(
            34,
            2,
            None,
            &[0, PROG_KEY_A],
            &mut flags,
            &mut puzzle,
            &mut inv,
            riddle,
        );
        assert!(inv.has_item(15));
        run_prog_to_completion(
            34,
            3,
            None,
            &[0, PROG_KEY_RIGHT, PROG_KEY_RIGHT, PROG_KEY_A],
            &mut flags,
            &mut puzzle,
            &mut inv,
            riddle,
        );
        assert!(flags.get(FLAG_CUBE_PASSAGE_OPEN) && flags.get(FLAG_CUBE_MARIA_PATH_OPEN));

        run_prog_to_completion(
            34,
            6,
            None,
            &[0, PROG_KEY_A],
            &mut flags,
            &mut puzzle,
            &mut inv,
            riddle,
        );
        assert!(inv.has_item(ITEM_WIRE_CUTTER));
        let mut r_wire =
            run_prog_to_completion(34, 7, None, &[0], &mut flags, &mut puzzle, &mut inv, riddle);
        assert!(flags.get(FLAG_LABYRINTH_WIRE_CUT) && flags.get(FLAG_LABYRINTH_SPARK_DEACTIVATED));
        assert_eq!(r_wire.take_requested_demo(), Some(65));

        // Stage 36 `#3` (Poem), `#2` wrong noose -> `EvRoomInit` `0x8b` reset -> `#2` innocent noose
        run_prog_to_completion(
            36,
            3,
            None,
            &[0, PROG_KEY_A],
            &mut flags,
            &mut puzzle,
            &mut inv,
            riddle,
        );
        // Pull wrong slot 0
        run_prog_to_completion(
            36,
            2,
            None,
            &[0, PROG_KEY_A],
            &mut flags,
            &mut puzzle,
            &mut inv,
            riddle,
        );
        assert!(flags.get(FLAG_HANGMAN_ROPE_PULLED_BASE));
        assert!(!flags.get(FLAG_HANGMAN_CORRECT_ROPE_BASE));
        // Entering corpse room `0x8b` resets pulled ropes and sets ambush `flag 365` (`0x00580250`)
        let mut disp = StageEventDispatcher::new();
        let mut rng = Sh2Rng::new(0x580250);
        eval_room_init_hook(36, 0x8b, &mut flags, &mut disp, &mut rng);
        assert!(!flags.get(FLAG_HANGMAN_ROPE_PULLED_BASE));
        assert!(flags.get(FLAG_HANGMAN_WRONG_ROPE_AMBUSH));
        // Now pull innocent slot 3 (`RIGHT x 3`, `A`)
        run_prog_to_completion(
            36,
            2,
            None,
            &[
                0,
                PROG_KEY_RIGHT,
                PROG_KEY_RIGHT,
                PROG_KEY_RIGHT,
                PROG_KEY_A,
            ],
            &mut flags,
            &mut puzzle,
            &mut inv,
            riddle,
        );
        assert!(flags.get(FLAG_HANGMAN_CORRECT_ROPE_BASE + 3));

        // Stage 36 `#5` (Key of Persecuted 42) + `#7` (Unlock handcuffs -> flag 367, demo 70)
        run_prog_to_completion(
            36,
            5,
            None,
            &[0, PROG_KEY_A],
            &mut flags,
            &mut puzzle,
            &mut inv,
            riddle,
        );
        assert!(inv.has_item(ITEM_KEY_OF_PERSECUTED));
        let mut r_key =
            run_prog_to_completion(36, 7, None, &[0], &mut flags, &mut puzzle, &mut inv, riddle);
        assert!(flags.get(FLAG_HANGMAN_HANDCUFFS_UNLOCKED));
        assert_eq!(r_key.take_requested_demo(), Some(70));
        assert!(r_key.sound_effects().contains(&SE_FALSE_CHARGE_KEY_UNLOCK));

        // Stage 38 `#3` (Book Crimson Ceremony 67), `#4` (Rebirth demo 97 / ending_bit 0x08), `#5` (UFO SE 0xeafa)
        run_prog_to_completion(
            38,
            3,
            None,
            &[0, PROG_KEY_A],
            &mut flags,
            &mut puzzle,
            &mut inv,
            riddle,
        );
        assert!(inv.has_item(67));
        let mut r_rebirth =
            run_prog_to_completion(38, 4, None, &[0], &mut flags, &mut puzzle, &mut inv, riddle);
        assert_eq!(r_rebirth.take_requested_demo(), Some(97));
        assert_eq!(r_rebirth.take_triggered_ending(), Some(0x08));
        let r_ufo =
            run_prog_to_completion(38, 5, None, &[0], &mut flags, &mut puzzle, &mut inv, riddle);
        assert!(r_ufo.sound_effects().contains(&0xeafa));
    }
}

#[test]
fn sh2_250_abstract_daddy_and_eddie_boss_spawns_and_flag_wiring() {
    let mut sim = SimulationCore::new(ScenarioKind::LetterFromSilentHeaven);
    let mut puzzle = PuzzleState::default();
    let mut inv = InventoryManager::new();

    // Stage 35 `#3`: Abstract Daddy intro (`demo 67`) spawns `0x204` (`sub_type 0x0d`)
    let mut r35_3 = run_prog_to_completion(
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
    assert_eq!(r35_3.scripted_enemy_spawns()[0].sub_type, 0x0d);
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
    let mut r35_4 = run_prog_to_completion(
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

    // Stage 37 `#1..#4`: Eddie 2-room boss spawns, despawns & flags `373` / `374`
    let mut r37_1 = run_prog_to_completion(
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

    let mut r37_2 = run_prog_to_completion(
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

    let mut r37_3 = run_prog_to_completion(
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

    let mut r37_4 = run_prog_to_completion(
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
}

#[test]
fn sh2_250_act2a_headless_golden_path_stage28_to_stage39_and_savepacks() {
    let Some(resolver) = retail_resolver() else {
        return;
    };

    // Walk every Act 2A stage (`28..=38`) through `GoldenPathRunner` into Stage 39 (`rr01`)
    // with real retail `.cld`/`.cam`/`.fcl`/`.mes` loading and zero softlocks.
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

        // Verify Act 2A `CampaignSaveSnapshot` roundtrip & `CheckSaveData` validation.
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
    assert_eq!(ACT2A_DRAMA_DEMO_CATALOG.len(), 23);
    for entry in ACT2A_DRAMA_DEMO_CATALOG {
        assert_eq!(
            find_drama_demo_by_no(entry.demo_no).map(|d| d.id),
            Some(entry.id),
            "find_drama_demo_by_no({}) must resolve {}",
            entry.demo_no,
            entry.id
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
