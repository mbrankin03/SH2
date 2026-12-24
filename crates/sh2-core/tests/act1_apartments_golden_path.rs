//! Act 1A Wood Side & Blue Creek Apartments (`Stages 6..=13`) end-to-end golden-path & parity tests (`SH2-248`).
//!
//! Verifies 1:1 parity against `sh2pc.exe` (`0x00595800..0x0059d050`) & `SLUS_202.28`:
//! 1. All 11 apartment `.dds` cutscenes (`demo_no 9..=19`) exist in `DRAMA_DEMO_CATALOG` & on disk.
//! 2. All 54 apartment `ev_prog` specs (`Stages 6..=13`) exist and bespoke Stage 7/9/10/11/12/13
//!    handlers execute with exact retail flags, items, demos, enemy spawns/wakes, and difficulty branches.
//! 3. Lifecycle & horror trigger fixes (`horror_triggers/apartments.rs` flags `25/26`,
//!    `lifecycle.rs` `ApartOut` model `0x2e` state `2`).
//! 4. Headless `GoldenPathRunner` walks `cb46` -> Wood Side -> Blue Creek -> Stage 14 (Town West)
//!    across all 4 `RiddleDifficulty` modes (`Easy`, `Normal`, `Hard`, `Extra`) with zero softlocks.

use sh2_assets::AssetPathResolver;
use sh2_core::ai::creatures::mannequin::{MannequinController, MknState};
use sh2_core::ai::creatures::StagePlace;
use sh2_core::ai::sensory::DifficultyLevel;
use sh2_core::ai::spawn::{evaluate_enemy_entry_condition, EnemySpawnConditionContext};
use sh2_core::ai::{ActiveEnemy, AiSubsystem, EnemyActor};
use sh2_core::campaign::golden_path::GoldenPathRunner;
use sh2_core::campaign::CampaignTickInput;
use sh2_core::config::RiddleDifficulty;
use sh2_core::cutscene::find_drama_demo_by_no;
use sh2_core::events::horror_triggers::{
    SpatialSoundCommand, StageEventDispatcher, StageHookContext, SE_APART_STAIR_WATER_DRAIN,
};
use sh2_core::events::stage_programs::find_static_prog_spec;
use sh2_core::events::stages_act1::{
    act1_eval_alltime_and_room, act1_read_safe_dial_pos, Act1StageId, Act1VanillaFixesConfig,
    ACT1_FLAG_BUTTERFLY_HOLE_TAKEN, ACT1_FLAG_CANNED_JUICE_DROPPED, ACT1_FLAG_COIN_DESK_SOLVED,
    ACT1_FLAG_OLD_MAN_COIN_SUB, ACT1_FLAG_OLD_MAN_COIN_TAKEN, ACT1_FLAG_SAFE_UNLOCKED,
    ACT1_FLAG_WALLET_PULLED_FROM_TOILET, ACT1_ITEM_CANNED_JUICE, ACT1_ITEM_CLOCK_KEY,
    ACT1_ITEM_COIN_OLD_MAN, ACT1_ITEM_COIN_PRISONER, ACT1_ITEM_COIN_SNAKE, ACT1_ITEM_COURTYARD_KEY,
    ACT1_ITEM_FIRE_ESCAPE_KEY, ACT1_ITEM_LYNE_HOUSE_KEY,
};
use sh2_core::events::{
    EventFlags, PuzzleState, StageId, StageProgramRunner, PROG_KEY_A, PROG_KEY_DOWN, PROG_KEY_LEFT,
    PROG_KEY_RIGHT, PZ_CLOCK, PZ_SAFE_CODE, PZ_SAFE_PROG,
};
use sh2_core::input::GamepadInputState;
use sh2_core::inventory::InventoryManager;
use sh2_core::world::{FLAG_APART_CLOCK_PUSHED, FLAG_APART_CLOCK_SOLVED};
use sh2_core::{CutawayOverlayEngine, Sh2Rng};

struct ProgHarness {
    prog: StageProgramRunner,
    flags: EventFlags,
    puzzle: PuzzleState,
    inv: InventoryManager,
    overlay: CutawayOverlayEngine,
    riddle: RiddleDifficulty,
}

impl ProgHarness {
    fn new(riddle: RiddleDifficulty) -> Self {
        let mut puzzle = PuzzleState::default();
        puzzle.raw_mut()[PZ_SAFE_CODE..PZ_SAFE_CODE + 4].copy_from_slice(&[3, 14, 7, 18]);
        puzzle.raw_mut()[PZ_SAFE_PROG..PZ_SAFE_PROG + 4].fill(0xff);
        Self {
            prog: StageProgramRunner::default(),
            flags: EventFlags::default(),
            puzzle,
            inv: InventoryManager::default(),
            overlay: CutawayOverlayEngine::default(),
            riddle,
        }
    }

    fn run(&mut self, stage: u8, prog_no: u8, inputs: &[u32]) {
        self.prog.start(stage, prog_no, 0);
        for step in 0..300 {
            let down = inputs.get(step).copied().unwrap_or(PROG_KEY_A);
            let still_running = self.prog.tick(
                down,
                0,
                1.0 / 60.0,
                &mut self.flags,
                &mut self.puzzle,
                &mut self.inv,
                &mut self.overlay,
                self.riddle,
            );
            if !still_running {
                return;
            }
        }
        panic!("ev_prog ({stage}, {prog_no}) did not finish within 300 ticks");
    }
}

#[test]
fn all_11_apartment_demos_exist_in_catalog_and_on_disk() {
    let resolver = AssetPathResolver::resolve();
    let expected: &[(u16, &str)] = &[
        (9, "kagikeri"),
        (10, "kao"),
        (11, "ana"),
        (12, "tokei"),
        (13, "gero_edi"),
        (14, "sankaku1"),
        (15, "dust"),
        (16, "tobira_a"),
        (17, "kitanai"),
        (18, "knife_agl"),
        (19, "ap_boss"),
    ];
    let has_retail_data = resolver.game_root.join("data").exists();
    for &(demo_no, expected_id) in expected {
        let info = find_drama_demo_by_no(demo_no)
            .unwrap_or_else(|| panic!("demo_no {demo_no} ({expected_id}) missing from catalog"));
        assert_eq!(info.id, expected_id);
        if has_retail_data {
            let rel = info.dds_path.strip_prefix("data/").unwrap_or(info.dds_path);
            assert!(
                resolver.resolve_file(rel).is_some(),
                "retail .dds asset missing on disk for demo_no {demo_no}: {}",
                info.dds_path
            );
        }
    }
}

#[test]
fn all_54_apartment_ev_prog_specs_exist_with_valid_vas() {
    let counts: &[(u8, u8)] = &[
        (6, 3),
        (7, 20),
        (8, 2),
        (9, 3),
        (10, 7),
        (11, 7),
        (12, 7),
        (13, 5),
    ];
    let mut total = 0usize;
    for &(stage, count) in counts {
        for prog_no in 1..=count {
            let spec = find_static_prog_spec(stage, prog_no)
                .unwrap_or_else(|| panic!("missing StaticProgSpec for Stage {stage} #{prog_no}"));
            assert!((0x0059_5800..=0x0059_d050).contains(&spec.va));
            total += 1;
        }
    }
    assert_eq!(total, 54);
}

#[test]
fn horror_triggers_and_lifecycle_apartment_bugs_are_fixed() {
    // 1. `horror_triggers/apartments.rs`: map models `0x19` (ap22) & `0x6e` (Blue Creek) use flags `25` & `26`.
    let mut dispatcher = StageEventDispatcher::default();
    let mut flags = EventFlags::default();
    let mut rng = Sh2Rng::new(1);

    let ctx_ap22 = StageHookContext {
        stage: StageId::ApartStair,
        room_id: 0x10,
        dt: 1.0 / 60.0,
        player_pos: [0.0; 3],
        player_rot_y: 0.0,
        active_sounds: [0; 4],
    };
    let out = dispatcher.on_all_time(&ctx_ap22, &mut flags, &mut rng);
    assert!(out
        .model_states
        .iter()
        .any(|m| m.model_id == 0x19 && m.state == 0));

    flags.set(25, true);
    let out = dispatcher.on_all_time(&ctx_ap22, &mut flags, &mut rng);
    assert!(out
        .model_states
        .iter()
        .any(|m| m.model_id == 0x19 && m.state == -1));

    let ctx_bc = StageHookContext {
        room_id: 0x20,
        ..ctx_ap22
    };
    flags.set(26, true);
    let out = dispatcher.on_all_time(&ctx_bc, &mut flags, &mut rng);
    assert!(out
        .model_states
        .iter()
        .any(|m| m.model_id == 0x6e && m.state == -1));

    // 2. `lifecycle.rs` (`ApartOut`): trash chute `0x2e` is state `2` when `flag(95)` is set (no clobber by `1`).
    let mut flags_out = EventFlags::default();
    let puzzle = PuzzleState::default();
    let fixes = Act1VanillaFixesConfig::default();
    let snap_before = act1_eval_alltime_and_room(
        Act1StageId::ApartOut,
        0x05,
        [0.0; 3],
        0,
        false,
        false,
        fixes,
        &mut flags_out,
        &puzzle,
    );
    assert_eq!(snap_before.door_overrides, vec![(0x2e, 1)]);

    flags_out.set(ACT1_FLAG_CANNED_JUICE_DROPPED, true);
    let snap_after = act1_eval_alltime_and_room(
        Act1StageId::ApartOut,
        0x05,
        [0.0; 3],
        0,
        false,
        false,
        fixes,
        &mut flags_out,
        &puzzle,
    );
    assert_eq!(snap_after.door_overrides, vec![(0x2e, 2)]);
}

#[test]
fn act1_apartments_golden_path_all_four_riddle_difficulties() {
    let resolver = AssetPathResolver::resolve();

    for riddle in [
        RiddleDifficulty::Easy,
        RiddleDifficulty::Normal,
        RiddleDifficulty::Hard,
        RiddleDifficulty::Extra,
    ] {
        // 1. Boot Stage 13 (`cb46` Wood Side Courtyard) via `GoldenPathRunner`.
        let mut gp = GoldenPathRunner::from_checkpoint(
            resolver.clone(),
            13,
            Some("cb46".to_string()),
            [0.0, 0.0, 0.0],
            0.0,
            &[],
            &[],
        );
        gp.sim.scenario.riddle_difficulty = riddle;
        gp.drive_connect(60)
            .expect("Stage 13 cb46 must connect without softlock");
        gp.step_one(&CampaignTickInput::default(), &GamepadInputState::default());

        let mut h = ProgHarness::new(riddle);

        // 2. Stage 12 (`ap22` Wood Side 1F Lobby): Apartment Map (`#2`) & Canned Juice (`#4`).
        h.run(12, 2, &[PROG_KEY_A, PROG_KEY_A]);
        h.flags.set(25, true);
        h.run(12, 4, &[PROG_KEY_A, PROG_KEY_A]);
        assert!(h.inv.has_item(ACT1_ITEM_CANNED_JUICE));

        // 3. Stage 7 Room 205 (`ap30`): Flashlight (`#14`) wakes dormant Mannequin (`sub_type 9`) + Rm 202 Key (`#15`).
        let mut ai = AiSubsystem::default();
        let mkn = MannequinController::new_with_subtype(
            1,
            glam::Vec3::new(-58_000.0, 0.0, 19_000.0),
            0.0,
            DifficultyLevel::Normal,
            9,
            StagePlace::Default,
        );
        assert_eq!(mkn.state, MknState::Event);
        ai.enemies
            .push(EnemyActor::new(ActiveEnemy::Mannequin(mkn)));

        h.run(7, 14, &[PROG_KEY_A, PROG_KEY_A]);
        assert!(h.inv.has_item(18), "Flashlight (item 18) must be granted");
        assert_eq!(h.prog.take_enable_flashlight(), Some(true));
        assert_eq!(h.prog.take_enemy_wake_kind(), Some((2, 1)));
        ai.apply_enemy_wake_kind(2, 1);
        match &ai.enemies[0].controller {
            ActiveEnemy::Mannequin(m) => {
                // `enMKNCtrlMannequin2` (`0x00153e40`, `en_mkn.c:434-450`): `FUN_004a8be0(2, 1)`
                // sets `event_triggered` so the mannequin plays stand-up clip `0x17` (`471..=514`)
                // in `MknState::Event` (`sub_state = 2`) before transitioning to `Precaution`.
                assert_eq!(m.state, MknState::Event);
                assert!(m.event_triggered);
            }
            _ => panic!("expected Mannequin"),
        }
        h.run(7, 15, &[PROG_KEY_A, PROG_KEY_A]);
        assert!(h.inv.has_item(27));
        h.run(7, 19, &[PROG_KEY_A, PROG_KEY_A]);

        // 4. Stage 7 Room 202 Butterfly Hole (`#8`, `demo 11` `ana`, grants Clock Key `28`).
        h.run(7, 8, &[0, PROG_KEY_A, PROG_KEY_A]);
        assert!(h.flags.get(ACT1_FLAG_BUTTERFLY_HOLE_TAKEN));
        assert!(h.inv.has_item(ACT1_ITEM_CLOCK_KEY));
        assert_eq!(h.prog.take_requested_demo(), Some(11));

        // 5. Stage 7 `#4` is a no-op stub; Room 208 Clock is `#3` (inspect), `#5` (key+hands), `#6` (push).
        h.run(7, 4, &[]);
        h.run(7, 3, &[0, PROG_KEY_A]);
        h.puzzle.write_u16(PZ_CLOCK, 0x8980);
        h.run(7, 5, &[0, PROG_KEY_A]);
        assert!(h.flags.get(FLAG_APART_CLOCK_SOLVED));
        assert_eq!(h.prog.take_requested_demo(), Some(12));
        h.run(7, 6, &[]);
        assert!(h.flags.get(FLAG_APART_CLOCK_PUSHED));

        // 6. Stage 7 2F Trash Chute (`#10` inspect, `#11` Canned Juice drop -> `demo 15`, `#12` -> `demo 10`).
        h.run(7, 10, &[0, PROG_KEY_A, PROG_KEY_A]);
        h.run(7, 11, &[]);
        assert!(h.flags.get(ACT1_FLAG_CANNED_JUICE_DROPPED));
        assert_eq!(h.prog.take_requested_demo(), Some(15));
        h.run(7, 12, &[]);
        assert_eq!(h.prog.take_requested_demo(), Some(10));

        // 7. Stage 8 Laura kicks key (`flag 67`) + Room 301 Handgun (`S08 #2`) -> sets `flag 68` (`ap50` PH `0x0180`).
        h.flags.set(67, true);
        h.run(8, 2, &[PROG_KEY_A, PROG_KEY_A]);
        assert!(h.inv.has_item(4), "Handgun (item 4) must be granted");
        assert!(h.flags.get(68), "S08 #2 with flag(67) must set flag(68)");
        let mut enemy_ctx =
            EnemySpawnConditionContext::from_flags(DifficultyLevel::Normal, &h.flags);
        enemy_ctx.has_flashlight = true;
        assert!(evaluate_enemy_entry_condition(0x0180, &enemy_ctx));

        // 8. Stage 9 Courtyard Key (`#2`) & Fire-Escape Key (`#3`, `flag(1656)` on Easy only).
        h.run(9, 2, &[PROG_KEY_A, PROG_KEY_A]);
        assert!(h.inv.has_item(ACT1_ITEM_COURTYARD_KEY));
        h.run(9, 3, &[0, PROG_KEY_A]);
        assert!(h.inv.has_item(ACT1_ITEM_FIRE_ESCAPE_KEY));
        assert_eq!(h.flags.get(1656), riddle == RiddleDifficulty::Easy);

        // 9. Stage 13 Courtyard: Snake Coin (`#1`), Old Man Coin (`#2`), Fire-Escape jump (`#4` -> `demo 16`).
        h.run(13, 1, &[PROG_KEY_A, PROG_KEY_A]);
        assert!(h.inv.has_item(ACT1_ITEM_COIN_SNAKE));
        h.run(13, 2, &[0, PROG_KEY_A]);
        assert!(h.inv.has_item(ACT1_ITEM_COIN_OLD_MAN));
        assert!(h.flags.get(ACT1_FLAG_OLD_MAN_COIN_TAKEN));
        assert!(h.flags.get(ACT1_FLAG_OLD_MAN_COIN_SUB));
        h.run(13, 4, &[0, PROG_KEY_A]);
        assert_eq!(h.prog.take_requested_demo(), Some(16));

        // 10. Stage 10 Blue Creek 1F: Prisoner Coin (`#4`) + Room 105 3-Coin Desk (`#2`) across all 4 difficulties.
        h.run(10, 4, &[PROG_KEY_A, PROG_KEY_A]);
        assert!(h.inv.has_item(ACT1_ITEM_COIN_PRISONER));
        let (slot_old_man, slot_snake, slot_prisoner): (usize, usize, usize) = match riddle {
            RiddleDifficulty::Easy => (0, 2, 4),
            RiddleDifficulty::Normal => (1, 4, 2),
            RiddleDifficulty::Hard => (1, 3, 4),
            RiddleDifficulty::Extra => (0, 2, 3),
        };
        let mut coin_inputs = vec![0];
        coin_inputs.extend(std::iter::repeat_n(PROG_KEY_RIGHT, slot_snake));
        coin_inputs.push(PROG_KEY_A);
        coin_inputs.push(PROG_KEY_DOWN);
        coin_inputs.extend(std::iter::repeat_n(
            PROG_KEY_RIGHT,
            (slot_old_man + 5 - slot_snake) % 5,
        ));
        coin_inputs.push(PROG_KEY_A);
        coin_inputs.push(PROG_KEY_DOWN);
        coin_inputs.extend(std::iter::repeat_n(
            PROG_KEY_RIGHT,
            (slot_prisoner + 5 - slot_old_man) % 5,
        ));
        coin_inputs.push(PROG_KEY_A);
        h.run(10, 2, &coin_inputs);
        assert!(h.flags.get(ACT1_FLAG_COIN_DESK_SOLVED));
        h.run(10, 6, &[PROG_KEY_A, PROG_KEY_A]);
        assert!(h.inv.has_item(ACT1_ITEM_LYNE_HOUSE_KEY));

        // 11. Stage 11 Blue Creek 2F: Room 203 Toilet Wallet (`#5` -> `demo 17`) & Safe Dial (`#7` `0x00597930`).
        h.run(11, 5, &[0, PROG_KEY_A, PROG_KEY_A]);
        assert!(h.flags.get(ACT1_FLAG_WALLET_PULLED_FROM_TOILET));
        assert_eq!(h.prog.take_requested_demo(), Some(17));
        let code = [
            h.puzzle.raw()[PZ_SAFE_CODE],
            h.puzzle.raw()[PZ_SAFE_CODE + 1],
            h.puzzle.raw()[PZ_SAFE_CODE + 2],
            h.puzzle.raw()[PZ_SAFE_CODE + 3],
        ];
        // Build exact dial rotation input sequence for `(11, 7)` (`tick_safe_dial`):
        // Right -> code[0], Right -> code[1], Left -> code[2], Right -> code[3], then Confirm (A).
        let mut safe_inputs = vec![0]; // step 0 -> 1
        let mut cur = act1_read_safe_dial_pos(&h.flags);
        for (idx, is_right) in [true, true, false, true].into_iter().enumerate() {
            let target = code[idx];
            let steps = if is_right {
                (cur + 20 - target) % 20
            } else {
                (target + 20 - cur) % 20
            };
            let steps = if steps == 0 { 20 } else { steps };
            let key = if is_right {
                PROG_KEY_RIGHT
            } else {
                PROG_KEY_LEFT
            };
            safe_inputs.extend(std::iter::repeat_n(key, usize::from(steps)));
            cur = target;
        }
        safe_inputs.push(PROG_KEY_A);
        h.run(11, 7, &safe_inputs);
        assert!(h.flags.get(ACT1_FLAG_SAFE_UNLOCKED));

        // 12. Stage 12 Blue Creek Stairwell PH Boss (`#5` -> `demo 19` + spawns, `#7` retreat -> `flags 147, 148`).
        h.run(12, 5, &[]);
        assert_eq!(h.prog.take_requested_demo(), Some(19));
        let spawns = h.prog.scripted_enemy_spawns();
        assert_eq!(spawns.len(), 2);
        assert_eq!((spawns[0].kind, spawns[0].sub_type), (0x0208, 6));
        assert_eq!((spawns[1].kind, spawns[1].sub_type), (0x0200, 13));

        h.run(12, 7, &[]);
        assert!(
            h.flags.get(147) && !h.flags.get(148),
            "S12 #7 sets flag(147) to start HH_Class_Water_30 drain; flag(148) rises when drained"
        );
        assert!(
            !h.flags.get(149),
            "flag(149) is set by Room 0x21 all-time hook, not S12 #7"
        );
        assert_eq!(h.prog.scripted_enemy_despawns().len(), 1);
        // Simulate `HH_Class_Water_30` draining `1700.0` mm at `150.0` mm/s -> raises `flag(148)`.
        let mut drain = sh2_core::effects::StairwellWaterDrainState::default();
        let (_, finished_mid) = drain.step(5.0, h.flags.get(147), h.flags.get(148));
        assert!(!finished_mid);
        let (y_end, finished_end) = drain.step(7.0, h.flags.get(147), h.flags.get(148));
        assert!(finished_end);
        assert_eq!(y_end, sh2_core::effects::WATER_30_DRAIN_MAX_OFFSET_MM);
        h.flags.set(148, true);
        // Verify Room 0x21 all-time hook (`0x005964d7..0x005964f4`) raises `flag(149)` and
        // emits `SeStop(0x2716)` (not `Call2D`) once `flag(148)` is set.
        let mut disp = StageEventDispatcher::default();
        let mut rng = Sh2Rng::new(1);
        let ctx_stair = StageHookContext {
            stage: StageId::ApartStair,
            room_id: 0x21,
            dt: 1.0 / 60.0,
            player_pos: [0.0; 3],
            player_rot_y: 0.0,
            active_sounds: [0; 4],
        };
        let stair_out = disp.on_all_time(&ctx_stair, &mut h.flags, &mut rng);
        assert!(h.flags.get(149));
        assert!(
            stair_out.sounds.contains(&SpatialSoundCommand::Stop {
                se_id: SE_APART_STAIR_WATER_DRAIN,
            }),
            "Room 0x21 must emit SpatialSoundCommand::Stop(0x2716) per sh2pc.exe 0x005964f4, got {:?}",
            stair_out.sounds
        );

        // 13. Verify Act 1A `woodside-1f` savepack checkpoint (`ap22`, Stage 12) + transition to Stage 14 (Town West).
        let mut gp_ws1f = GoldenPathRunner::from_checkpoint(
            resolver.clone(),
            12,
            Some("ap22".to_string()),
            [-100_000.0, 0.0, -59_000.0],
            0.0,
            &[],
            &[],
        );
        gp_ws1f
            .drive_connect(60)
            .expect("Act 1A woodside-1f savepack checkpoint (ap22) must connect cleanly");
        assert_eq!(gp_ws1f.sim.scenario.current_stage, 12);

        let mut gp_west = GoldenPathRunner::from_checkpoint(
            resolver.clone(),
            14,
            None,
            [0.0, 0.0, 0.0],
            0.0,
            &[25, 26, 68, 95, 96, 142, 147, 148, 149],
            &[(4, 1), (18, 1)],
        );
        gp_west
            .drive_connect(60)
            .expect("Stage 14 Town West must connect cleanly after Blue Creek Stairwell");
        assert_eq!(gp_west.sim.scenario.current_stage, 14);
    }
}
