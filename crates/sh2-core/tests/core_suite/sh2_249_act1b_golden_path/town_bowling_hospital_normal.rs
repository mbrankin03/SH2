//! Act 1B Part 1: Cutscene catalog, Town West / Bowling / Heaven's Night (`Stages 14..=17`),
//! and Brookhaven Hospital Normal (`Stages 18..=21`) across all 4 riddle difficulties (`SH2-249`).

use sh2_assets::AssetPathResolver;
use sh2_core::campaign::stage_hooks::eval_stage_init_hook;
use sh2_core::campaign::{
    CampaignOrchestrator, CampaignTickInput, GoldenPathAction, GoldenPathAssertion,
    GoldenPathRunner,
};
use sh2_core::config::{OutdoorStreamingMode, RiddleDifficulty};
use sh2_core::cutaway::CutawayOverlayEngine;
use sh2_core::cutscene::{
    drama_demo_catalog_get, drama_demo_catalog_position_for_stage, find_drama_demo_by_no,
    find_drama_demo_for_stage, sequence_chain_for_stage_demo, SEQ_GO_TO_URA,
};
use sh2_core::events::horror_triggers::StageEventDispatcher;
use sh2_core::events::stages_act1::{
    act1_hospital_wing_keypad_goal, ACT1_COMBO_HAIR_AND_NEEDLE, ACT1_FLAG_CARBON_PAPER_HARD_READ,
    ACT1_FLAG_CARBON_PAPER_MEMO_EASY, ACT1_FLAG_LOUISE_HAIR_TAKEN, ACT1_FLAG_MARIA_ACCOMPANYING,
    ACT1_FLAG_ROOF_DOOR_LOCKED_BEHIND, ACT1_FLAG_ROOF_PYRAMID_HEAD_PUSHED,
    ACT1_FLAG_SHOWER_DRAIN_KEY_TAKEN, ACT1_FLAG_TEDDY_BEAR_NEEDLE_TAKEN,
    ACT1_FLAG_WALL_BLOOD_CODE_READ, ACT1_FLAG_WING_KEYPAD_UNLOCKED, ACT1_ITEM_BENT_NEEDLE,
    ACT1_ITEM_ELEVATOR_KEY, ACT1_ITEM_LAPIS_EYE_KEY, ACT1_ITEM_PIECE_OF_HAIR,
    ACT1_ITEM_PURPLE_BULL_KEY,
};
use sh2_core::events::{
    EventFlags, PuzzleState, StageProgramRunner, PROG_KEY_A, PROG_KEY_B, PROG_KEY_DOWN,
    PROG_KEY_RIGHT, PZ_BOX_CODE, PZ_WHEEL, PZ_WHEEL_GOAL,
};
use sh2_core::inventory::InventoryManager;
use sh2_core::scenario::ScenarioKind;
use sh2_core::simulation::SimulationCore;
use sh2_core::world::MultiFloorElevatorPanel;

#[allow(clippy::too_many_arguments)]
fn tick_prog(
    runner: &mut StageProgramRunner,
    down: u32,
    dt: f32,
    flags: &mut EventFlags,
    puzzle: &mut PuzzleState,
    inv: &mut InventoryManager,
    overlay: &mut CutawayOverlayEngine,
    riddle: RiddleDifficulty,
    elevator: &mut Option<MultiFloorElevatorPanel>,
) -> bool {
    runner.tick_with_campaign(
        down,
        0,
        dt,
        flags,
        puzzle,
        inv,
        overlay,
        riddle,
        None,
        None,
        Some(elevator),
    )
}

#[test]
fn sh2_249_all_29_act1b_cutscenes_registered_and_stage22_demo42_disambiguated() {
    let act1b_demos: &[u16] = &[
        20, 21, 22, 23, 24, 25, 26, 27, 28, 29, 30, 31, 32, 34, 35, 36, 37, 38, 39, 40, 41, 42, 43,
        44, 45, 46, 47, 48, 49, 50, 51, 52, 92,
    ];
    let resolver = AssetPathResolver::resolve();
    let has_retail = resolver
        .data_dir
        .join("demo/mar_deai/mar_deai_c.dds")
        .exists();

    for &demo_no in act1b_demos {
        let info = find_drama_demo_by_no(demo_no)
            .unwrap_or_else(|| panic!("Act 1B demo_no {demo_no} must be registered"));
        assert_eq!(info.demo_no, demo_no);
        if has_retail {
            let rel = info.dds_path.strip_prefix("data/").unwrap_or(info.dds_path);
            assert!(
                resolver.data_dir.join(rel).exists(),
                "Retail .dds missing for demo_no {demo_no}: {}",
                info.dds_path
            );
        }
    }

    // Disambiguation of demo_no 42: Stage 5 -> `machi.dds` (&[]), Stage 22 -> `go_to_ura_a.dds` (SEQ_GO_TO_URA).
    assert_eq!(
        find_drama_demo_for_stage(5, 42).map(|d| d.id),
        Some("machi")
    );
    let ura = find_drama_demo_for_stage(22, 42).expect("Stage 22 demo 42 must resolve");
    assert_eq!(ura.id, "go_to_ura_a");
    assert_eq!(ura.dds_path, "data/demo/go_to_ura/go_to_ura_a.dds");

    let s5_idx = drama_demo_catalog_position_for_stage(5, 42).expect("Stage 5 demo 42 index");
    let s22_idx = drama_demo_catalog_position_for_stage(22, 42).expect("Stage 22 demo 42 index");
    assert_ne!(s5_idx, s22_idx);
    assert_eq!(drama_demo_catalog_get(s5_idx).map(|d| d.id), Some("machi"));
    assert_eq!(
        drama_demo_catalog_get(s22_idx).map(|d| d.id),
        Some("go_to_ura_a")
    );
    assert!(sequence_chain_for_stage_demo(5, 42).is_empty());
    assert_eq!(sequence_chain_for_stage_demo(22, 42), SEQ_GO_TO_URA);
}

#[test]
fn sh2_249_stage14_to_17_town_west_bowling_and_heavens_night_flow() {
    let mut runner = StageProgramRunner::new();
    let mut flags = EventFlags::new();
    let mut puzzle = PuzzleState::new();
    let mut inv = InventoryManager::new();
    let mut overlay = CutawayOverlayEngine::new();
    let mut elev = None;
    let mut horror = StageEventDispatcher::new();

    // Stage 14 #5: Laura on the wall (`demo_no = 20`, `flag 659`).
    runner.start(14, 5, 151);
    assert!(!tick_prog(
        &mut runner,
        0,
        1.0 / 60.0,
        &mut flags,
        &mut puzzle,
        &mut inv,
        &mut overlay,
        RiddleDifficulty::Normal,
        &mut elev,
    ));
    assert_eq!(runner.take_requested_demo(), Some(20));
    assert!(flags.get(659));

    // Stage 14 #7: Rosewater Park Maria meet (`demo_no = 21` + sets `flag 15` Maria accompanying).
    runner.start(14, 7, 152);
    assert!(!tick_prog(
        &mut runner,
        0,
        1.0 / 60.0,
        &mut flags,
        &mut puzzle,
        &mut inv,
        &mut overlay,
        RiddleDifficulty::Normal,
        &mut elev,
    ));
    assert_eq!(runner.take_requested_demo(), Some(21));
    assert!(flags.get(ACT1_FLAG_MARIA_ACCOMPANYING));
    assert!(flags.get(152));

    // Stage 14 #20: Steel Pipe (`item 14`, `EvSubItemGetAndAnim`).
    runner.start(14, 20, 0);
    for step in 0..8 {
        let key = if step == 0 { 0 } else { PROG_KEY_A };
        if !tick_prog(
            &mut runner,
            key,
            1.0 / 60.0,
            &mut flags,
            &mut puzzle,
            &mut inv,
            &mut overlay,
            RiddleDifficulty::Normal,
            &mut elev,
        ) {
            break;
        }
    }
    assert!(inv.has_item(14));

    // Entering Stage 15 (Bowling): `eval_stage_init_hook` clears `flag 15` (Maria waits outside).
    eval_stage_init_hook(15, &mut flags, &mut horror);
    assert!(!flags.get(ACT1_FLAG_MARIA_ACCOMPANYING));

    // Stage 15 #1 & #2 (`demos 25, 26`) + Stage 16 #1..=#3 (`demos 29, 30, 31`).
    for (stage, prog, expected_demo) in [
        (15, 1, 25),
        (15, 2, 26),
        (16, 1, 29),
        (16, 2, 30),
        (16, 3, 31),
    ] {
        runner.start(stage, prog, 0);
        assert!(!tick_prog(
            &mut runner,
            0,
            1.0 / 60.0,
            &mut flags,
            &mut puzzle,
            &mut inv,
            &mut overlay,
            RiddleDifficulty::Normal,
            &mut elev,
        ));
        assert_eq!(runner.take_requested_demo(), Some(expected_demo));
    }

    // Returning to Stage 14 after Bowling: Maria re-joins (`flag 15 = true`).
    eval_stage_init_hook(14, &mut flags, &mut horror);
    assert!(flags.get(ACT1_FLAG_MARIA_ACCOMPANYING));
}

#[test]
fn sh2_249_hospital_normal_stages_18_to_21_all_4_riddle_difficulties() {
    for riddle in [
        RiddleDifficulty::Easy,
        RiddleDifficulty::Normal,
        RiddleDifficulty::Hard,
        RiddleDifficulty::Extra,
    ] {
        let mut runner = StageProgramRunner::new();
        let mut flags = EventFlags::new();
        let mut puzzle = PuzzleState::new();
        puzzle.write_u16(PZ_BOX_CODE, 0x2468);
        puzzle.raw_mut()[PZ_WHEEL_GOAL..PZ_WHEEL_GOAL + 4].copy_from_slice(&[1, 2, 3, 4]);
        let mut inv = InventoryManager::new();
        let mut overlay = CutawayOverlayEngine::new();
        let mut elev = None;

        // 1. Stage 19 #2 (`EvProgCarbonPaper`): step 0 opens `hsp_p_carbon` unobstructed,
        //    step 1 Confirm shows memo & sets `flag 613` (Easy/Normal) or `flag 183` (Hard/Extra),
        //    step 2 Confirm dismisses & closes.
        runner.start(19, 2, 0);
        for (idx, keys) in [0u32, PROG_KEY_A, PROG_KEY_A].into_iter().enumerate() {
            let running = tick_prog(
                &mut runner,
                keys,
                1.0 / 60.0,
                &mut flags,
                &mut puzzle,
                &mut inv,
                &mut overlay,
                riddle,
                &mut elev,
            );
            assert_eq!(running, idx < 2);
            if idx == 0 {
                assert_eq!(overlay.active_picture(), Some("hsp_p_carbon"));
                assert_eq!(runner.active_message_id(), None);
            } else if idx == 1 {
                assert!(runner.active_message_id().is_some());
            }
        }
        match riddle {
            RiddleDifficulty::Easy | RiddleDifficulty::Normal => {
                assert!(flags.get(ACT1_FLAG_CARBON_PAPER_MEMO_EASY));
            }
            RiddleDifficulty::Hard | RiddleDifficulty::Extra => {
                assert!(flags.get(ACT1_FLAG_CARBON_PAPER_HARD_READ));
            }
        }

        // 2. Stage 19 #4 (`EvProgNeedleInAnimal`): grants Bent Needle `54` & `flag 170` (NOT carbon paper!).
        runner.start(19, 4, 0);
        assert!(!tick_prog(
            &mut runner,
            0,
            1.0 / 60.0,
            &mut flags,
            &mut puzzle,
            &mut inv,
            &mut overlay,
            riddle,
            &mut elev,
        ));
        assert!(inv.has_item(ACT1_ITEM_BENT_NEEDLE));
        assert!(flags.get(ACT1_FLAG_TEDDY_BEAR_NEEDLE_TAKEN));

        // 3. Stage 20 #11 (`EvProgSetPassNumberT`): 3F Wing Keypad (`7335` Easy/Normal, `1328` Hard/Extra).
        runner.start(20, 11, 0);
        assert!(tick_prog(
            &mut runner,
            0,
            1.0 / 60.0,
            &mut flags,
            &mut puzzle,
            &mut inv,
            &mut overlay,
            riddle,
            &mut elev,
        ));
        let mut cursor = 0i32;
        for &digit in &act1_hospital_wing_keypad_goal(riddle) {
            let target = (digit - 1) as i32;
            while cursor / 3 != target / 3 {
                let _ = tick_prog(
                    &mut runner,
                    PROG_KEY_DOWN,
                    1.0 / 60.0,
                    &mut flags,
                    &mut puzzle,
                    &mut inv,
                    &mut overlay,
                    riddle,
                    &mut elev,
                );
                cursor = ((cursor / 3 + 1) % 3) * 3 + (cursor % 3);
            }
            while cursor % 3 != target % 3 {
                let _ = tick_prog(
                    &mut runner,
                    PROG_KEY_RIGHT,
                    1.0 / 60.0,
                    &mut flags,
                    &mut puzzle,
                    &mut inv,
                    &mut overlay,
                    riddle,
                    &mut elev,
                );
                cursor = (cursor / 3) * 3 + ((cursor % 3 + 1) % 3);
            }
            let _ = tick_prog(
                &mut runner,
                PROG_KEY_A,
                1.0 / 60.0,
                &mut flags,
                &mut puzzle,
                &mut inv,
                &mut overlay,
                riddle,
                &mut elev,
            );
        }
        assert!(flags.get(ACT1_FLAG_WING_KEYPAD_UNLOCKED));

        // 4. Stage 20 #4 (`EvProgGuruguruNumber`): wall blood code sets `flag 192` (NOT `flag 203`!).
        runner.start(20, 4, 0);
        assert!(tick_prog(
            &mut runner,
            0,
            1.0 / 60.0,
            &mut flags,
            &mut puzzle,
            &mut inv,
            &mut overlay,
            riddle,
            &mut elev,
        ));
        assert_eq!(overlay.active_picture(), Some("hsp_p_boxnumber"));
        assert!(flags.get(ACT1_FLAG_WALL_BLOOD_CODE_READ));
        assert!(!flags.get(ACT1_FLAG_ROOF_PYRAMID_HEAD_PUSHED));
        let _ = tick_prog(
            &mut runner,
            PROG_KEY_B,
            1.0 / 60.0,
            &mut flags,
            &mut puzzle,
            &mut inv,
            &mut overlay,
            riddle,
            &mut elev,
        );

        // 5. Stage 20 #5 (`EvProgOnlyHair`): shows msg 11, does NOT set `flag 203`.
        runner.start(20, 5, 0);
        assert!(tick_prog(
            &mut runner,
            0,
            1.0 / 60.0,
            &mut flags,
            &mut puzzle,
            &mut inv,
            &mut overlay,
            riddle,
            &mut elev,
        ));
        assert_eq!(runner.active_message_id(), Some(11));
        assert!(!flags.get(ACT1_FLAG_ROOF_PYRAMID_HEAD_PUSHED));
        let _ = tick_prog(
            &mut runner,
            PROG_KEY_A,
            1.0 / 60.0,
            &mut flags,
            &mut puzzle,
            &mut inv,
            &mut overlay,
            riddle,
            &mut elev,
        );

        // 6. Stage 21 #3 (`EvProgTriheadOnRoof`): clears `flag 200`, sets `flag 203`, requests `demo 35`.
        flags.set(ACT1_FLAG_ROOF_DOOR_LOCKED_BEHIND, true);
        runner.start(21, 3, 0);
        assert!(!tick_prog(
            &mut runner,
            0,
            1.0 / 60.0,
            &mut flags,
            &mut puzzle,
            &mut inv,
            &mut overlay,
            riddle,
            &mut elev,
        ));
        assert!(!flags.get(ACT1_FLAG_ROOF_DOOR_LOCKED_BEHIND));
        assert!(flags.get(ACT1_FLAG_ROOF_PYRAMID_HEAD_PUSHED));
        assert_eq!(runner.take_requested_demo(), Some(35));
        assert!(runner.take_apply_roof_ph_push());

        // 7. Stage 20 #9 (`EvProgBoxWithKey`): Louise Box unlocks all 4 locks -> Piece of Hair `53`.
        inv.item_get_now(ACT1_ITEM_PURPLE_BULL_KEY);
        inv.item_get_now(ACT1_ITEM_LAPIS_EYE_KEY);
        puzzle.raw_mut()[PZ_WHEEL..PZ_WHEEL + 4].copy_from_slice(&[0, 1, 2, 3]);
        runner.start(20, 9, 0);
        assert!(tick_prog(
            &mut runner,
            0,
            1.0 / 60.0,
            &mut flags,
            &mut puzzle,
            &mut inv,
            &mut overlay,
            riddle,
            &mut elev,
        ));
        // Enter keypad digits `2, 4, 6, 8` (mode 0, cursor starts at 0 = digit 1).
        let mut kp_cur = 0i32;
        for target_digit in [2i32, 4, 6, 8] {
            while kp_cur != target_digit - 1 {
                let _ = tick_prog(
                    &mut runner,
                    PROG_KEY_RIGHT,
                    1.0 / 60.0,
                    &mut flags,
                    &mut puzzle,
                    &mut inv,
                    &mut overlay,
                    riddle,
                    &mut elev,
                );
                kp_cur = (kp_cur + 1) % 9;
            }
            let _ = tick_prog(
                &mut runner,
                PROG_KEY_A,
                1.0 / 60.0,
                &mut flags,
                &mut puzzle,
                &mut inv,
                &mut overlay,
                riddle,
                &mut elev,
            );
        }
        // Switch to wheel mode and increment each wheel once (`[0,1,2,3] -> [1,2,3,4]`).
        let _ = tick_prog(
            &mut runner,
            PROG_KEY_DOWN,
            1.0 / 60.0,
            &mut flags,
            &mut puzzle,
            &mut inv,
            &mut overlay,
            riddle,
            &mut elev,
        );
        for w in 0..4 {
            let _ = tick_prog(
                &mut runner,
                PROG_KEY_A,
                1.0 / 60.0,
                &mut flags,
                &mut puzzle,
                &mut inv,
                &mut overlay,
                riddle,
                &mut elev,
            );
            if w < 3 {
                let _ = tick_prog(
                    &mut runner,
                    PROG_KEY_RIGHT,
                    1.0 / 60.0,
                    &mut flags,
                    &mut puzzle,
                    &mut inv,
                    &mut overlay,
                    riddle,
                    &mut elev,
                );
            }
        }
        assert!(inv.has_item(ACT1_ITEM_PIECE_OF_HAIR));
        assert!(flags.get(ACT1_FLAG_LOUISE_HAIR_TAKEN));

        // 8. Stage 20 #8 (`EvProgFishKey`): Shower Drain consumes combo `87`, grants Elevator Key `37`,
        // sets `flag 172` (NOT `flag 210`!), requests `demo 37`.
        inv.item_get_now(ACT1_COMBO_HAIR_AND_NEEDLE);
        runner.start(20, 8, 0);
        assert!(!tick_prog(
            &mut runner,
            0,
            1.0 / 60.0,
            &mut flags,
            &mut puzzle,
            &mut inv,
            &mut overlay,
            riddle,
            &mut elev,
        ));
        assert!(inv.has_item(ACT1_ITEM_ELEVATOR_KEY));
        assert!(flags.get(ACT1_FLAG_SHOWER_DRAIN_KEY_TAKEN));
        assert!(
            !flags.get(210),
            "Shower drain must never set Flesh Lips flag 210"
        );
        assert_eq!(runner.take_requested_demo(), Some(37));

        // 9. Stage 20 #10 (`0x0058ea00`): `hsp_p_hair` cutaway, NOT Shower Drain!
        runner.start(20, 10, 0);
        assert!(tick_prog(
            &mut runner,
            0,
            1.0 / 60.0,
            &mut flags,
            &mut puzzle,
            &mut inv,
            &mut overlay,
            riddle,
            &mut elev,
        ));
        assert_eq!(overlay.active_picture(), Some("hsp_p_hair"));
        let _ = tick_prog(
            &mut runner,
            PROG_KEY_A,
            1.0 / 60.0,
            &mut flags,
            &mut puzzle,
            &mut inv,
            &mut overlay,
            riddle,
            &mut elev,
        );
    }
}

#[test]
fn sh2_249_live_orchestrator_roof_push_reduces_james_hp_and_golden_path_town_west() {
    // Verify live CampaignOrchestrator applies Stage 21 #3 roof push HP drop (100 -> 30).
    let mut sim = SimulationCore::new(ScenarioKind::LetterFromSilentHeaven);
    let mut orch = CampaignOrchestrator::from_saved_stage(
        21,
        Some("hp82".into()),
        [0.0, 0.0, 0.0],
        0.0,
        OutdoorStreamingMode::ClassicPs2LoadBg2x2,
        false,
    );
    let tick = CampaignTickInput::default();
    for _ in 0..10 {
        let fx = orch.step(&mut sim, &tick, 1.0 / 60.0);
        if fx.load_room.is_some() {
            orch.notify_room_assets_loaded();
        }
    }
    sim.scenario.prog_runner.start(21, 3, 0);
    let _ = orch.step(&mut sim, &tick, 1.0 / 60.0);
    assert!(
        (sim.scenario.health - 30.0).abs() < 1e-3,
        "Roof PH push must drop 100 HP to 30 HP (got {})",
        sim.scenario.health
    );

    // Retail-asset GoldenPathRunner check for Town West (`cc07`) if assets are present.
    let resolver = AssetPathResolver::resolve();
    if !resolver.data_dir.join("bg/cc/cc07.cld").exists() {
        return;
    }
    let mut runner = GoldenPathRunner::from_checkpoint(
        resolver,
        14,
        Some("cc07".into()),
        [0.0, 0.0, 0.0],
        0.0,
        &[152],
        &[(14, 1)],
    );
    runner.drive_connect(60).expect("drive connect to cc07");
    runner
        .run_script(&[
            GoldenPathAction::StepFrames { frames: 5 },
            GoldenPathAction::Assert(GoldenPathAssertion::AssertNoSoftlock),
        ])
        .expect("Town West cc07 golden path check");
}
