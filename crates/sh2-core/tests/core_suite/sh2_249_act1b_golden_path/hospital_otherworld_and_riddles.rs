//! Act 1B Part 2: Brookhaven Hospital Otherworld (`Stages 22..=27`), Night Town (`Stage 14`),
//! and `Stage 28` Historical Society handoff (`SH2-249`).

use sh2_assets::AssetPathResolver;
use sh2_core::ai::{ActiveEnemy, AiBossEvents, AiSubsystem};
use sh2_core::campaign::{GoldenPathAction, GoldenPathAssertion, GoldenPathRunner};
use sh2_core::config::RiddleDifficulty;
use sh2_core::cutaway::CutawayOverlayEngine;
use sh2_core::events::stage_programs::act1_bowling_hospital::{
    CHARA_KIND_FLESH_LIPS, CHARA_KIND_PYRAMID_HEAD_CHASE,
};
use sh2_core::events::stage_programs::{FLAG_ELEVATOR_DEST_1F, FLAG_ELEVATOR_DEST_3F};
use sh2_core::events::stages_act1::{
    ACT1_FLAG_ANGEL_COPPER_PLACED, ACT1_FLAG_ANGEL_LEAD_PLACED, ACT1_FLAG_BASEMENT_SHELF_MOVED,
    ACT1_FLAG_ELEVATOR_QUIZ_HEARD, ACT1_FLAG_MARIA_ACCOMPANYING, ACT1_FLAG_QUIZ_CHEST_SOLVED,
    ACT1_FLAG_REFRIGERATOR_OPENED, ACT1_FLAG_REFRIGERATOR_TRIED_SOLO, ACT1_ITEM_COPPER_RING,
    ACT1_ITEM_DRY_CELL_BATTERY, ACT1_ITEM_LEAD_RING, ACT1_ITEM_STOREROOM_KEY,
    ACT1_SE_ANGEL_DOOR_UNLOCK, ACT1_STREAM_TRICK_OR_TREAT_RADIO,
};
use sh2_core::events::{
    EventFlags, PuzzleState, StageProgramRunner, PROG_KEY_A, PROG_KEY_DOWN, PROG_KEY_RIGHT,
};
use sh2_core::inventory::InventoryManager;
use sh2_core::scenario::{ScenarioKind, ScenarioState};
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
        RiddleDifficulty::Normal,
        None,
        None,
        Some(elevator),
    )
}

#[test]
fn sh2_249_stage22_flesh_lips_spawn_and_boss_clear_to_otherworld() {
    let mut runner = StageProgramRunner::new();
    let mut scen = ScenarioState::new(ScenarioKind::LetterFromSilentHeaven);
    let mut puzzle = PuzzleState::new();
    let mut inv = InventoryManager::new();
    let mut overlay = CutawayOverlayEngine::new();
    let mut elev = None;
    let mut ai = AiSubsystem::default();

    // Stage 22 #1 (`demo 40`) -> #2 (`demo 41`, spawns 3 Flesh Lips `0x0203`, SE `0x2716`, `flag 521`).
    runner.start(22, 1, 208);
    assert!(!tick_prog(
        &mut runner,
        0,
        1.0 / 60.0,
        &mut scen.flags,
        &mut puzzle,
        &mut inv,
        &mut overlay,
        &mut elev,
    ));
    assert_eq!(runner.take_requested_demo(), Some(40));

    runner.start(22, 2, 209);
    assert!(!tick_prog(
        &mut runner,
        0,
        1.0 / 60.0,
        &mut scen.flags,
        &mut puzzle,
        &mut inv,
        &mut overlay,
        &mut elev,
    ));
    assert_eq!(runner.take_requested_demo(), Some(41));
    assert!(scen.flags.get(521));
    let spawns = runner.scripted_enemy_spawns();
    assert_eq!(spawns.len(), 3, "Stage 22 #2 must spawn 3 Flesh Lips");
    for s in spawns {
        assert_eq!(s.kind, CHARA_KIND_FLESH_LIPS);
        ai.apply_scripted_enemy_spawn(s);
    }
    assert_eq!(ai.enemies.len(), 3);

    // Flesh Lips battle cleared -> `ScenarioState::apply_boss_events` sets `flag(210)` (`0xd2`).
    scen.apply_boss_events(&AiBossEvents {
        flesh_lips_battle_cleared: true,
        ..AiBossEvents::default()
    });
    assert!(scen.flags.get(210));
    assert!(scen.boss_events.flesh_lips_battle_cleared);

    // Stage 22 #3 (`demo 42` with explicit `go_to_ura_a` ID, despawns 3 Flesh Lips, sets flags 213/215, clears 521) -> #4 (`demo 43`, sets `flag 214`).
    runner.start(22, 3, 211);
    assert!(!tick_prog(
        &mut runner,
        0,
        1.0 / 60.0,
        &mut scen.flags,
        &mut puzzle,
        &mut inv,
        &mut overlay,
        &mut elev,
    ));
    assert_eq!(runner.take_requested_demo(), Some(42));
    assert_eq!(runner.take_requested_demo_id(), Some("go_to_ura_a"));
    assert!(scen.flags.get(213));
    assert!(scen.flags.get(215));
    assert!(!scen.flags.get(521));
    let despawns = runner.scripted_enemy_despawns();
    assert_eq!(despawns.len(), 3, "Stage 22 #3 must despawn 3 Flesh Lips");
    for d in despawns {
        assert_eq!(d.kind, CHARA_KIND_FLESH_LIPS);
        ai.apply_scripted_enemy_despawn(d);
    }
    assert!(ai.enemies.is_empty());

    runner.start(22, 4, 212);
    assert!(!tick_prog(
        &mut runner,
        0,
        1.0 / 60.0,
        &mut scen.flags,
        &mut puzzle,
        &mut inv,
        &mut overlay,
        &mut elev,
    ));
    assert_eq!(runner.take_requested_demo(), Some(43));
    assert!(scen.flags.get(214));
}

#[test]
fn sh2_249_hospital_otherworld_stages_24_to_27_and_night_town_to_stage28() {
    let mut runner = StageProgramRunner::new();
    let mut flags = EventFlags::new();
    let mut puzzle = PuzzleState::new();
    let mut inv = InventoryManager::new();
    let mut overlay = CutawayOverlayEngine::new();
    let mut elev = None;
    let mut ai = AiSubsystem::default();

    // 1. Stage 24 #3 (Dry Cell Battery `55`) & #4 (Storeroom Key `38`, `EvSubItemGetAndAnim`).
    for (prog, item_id) in [
        (3, ACT1_ITEM_DRY_CELL_BATTERY),
        (4, ACT1_ITEM_STOREROOM_KEY),
    ] {
        runner.start(24, prog, 0);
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
                &mut elev,
            ) {
                break;
            }
        }
        assert!(inv.has_item(item_id));
    }

    // 2. Stage 24 #1 Refrigerator SOLO (`!flag 15`): too heavy -> `flag 1964`, NO Lead Ring.
    runner.start(24, 1, 0);
    let _ = tick_prog(
        &mut runner,
        0,
        1.0 / 60.0,
        &mut flags,
        &mut puzzle,
        &mut inv,
        &mut overlay,
        &mut elev,
    );
    let _ = tick_prog(
        &mut runner,
        PROG_KEY_A,
        1.0 / 60.0,
        &mut flags,
        &mut puzzle,
        &mut inv,
        &mut overlay,
        &mut elev,
    );
    assert_eq!(runner.active_message_id(), Some(2));
    assert!(flags.get(ACT1_FLAG_REFRIGERATOR_TRIED_SOLO));
    assert!(!inv.has_item(ACT1_ITEM_LEAD_RING));
    let _ = tick_prog(
        &mut runner,
        PROG_KEY_A,
        1.0 / 60.0,
        &mut flags,
        &mut puzzle,
        &mut inv,
        &mut overlay,
        &mut elev,
    );

    // 3. Stage 26 B1: Maria reunion (`#1`, `demo 45`), Shelf move (`#2`, `demo 44`, `flag 223`),
    // Copper Ring (`#3`, item `56`).
    runner.start(26, 1, 0);
    let _ = tick_prog(
        &mut runner,
        0,
        1.0 / 60.0,
        &mut flags,
        &mut puzzle,
        &mut inv,
        &mut overlay,
        &mut elev,
    );
    assert_eq!(runner.take_requested_demo(), Some(45));
    flags.set(ACT1_FLAG_MARIA_ACCOMPANYING, true);

    runner.start(26, 2, 0);
    let _ = tick_prog(
        &mut runner,
        0,
        1.0 / 60.0,
        &mut flags,
        &mut puzzle,
        &mut inv,
        &mut overlay,
        &mut elev,
    );
    assert!(flags.get(ACT1_FLAG_BASEMENT_SHELF_MOVED));
    assert_eq!(runner.take_requested_demo(), Some(44));

    runner.start(26, 3, 0);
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
            &mut elev,
        ) {
            break;
        }
    }
    assert!(inv.has_item(ACT1_ITEM_COPPER_RING));

    // 4. Stage 26 #5: Otherworld Elevator from B1 -> 3F triggers Trick-or-Treat Radio Quiz (`0xeacb`, `flag 232`)!
    runner.start(26, 5, 0);
    assert!(tick_prog(
        &mut runner,
        0,
        1.0 / 60.0,
        &mut flags,
        &mut puzzle,
        &mut inv,
        &mut overlay,
        &mut elev
    ));
    // Press confirm on default floor (3F = index 0) -> starts 3.0s motor hum.
    assert!(tick_prog(
        &mut runner,
        PROG_KEY_A,
        1.0 / 60.0,
        &mut flags,
        &mut puzzle,
        &mut inv,
        &mut overlay,
        &mut elev
    ));
    assert!(flags.get(FLAG_ELEVATOR_DEST_3F) || flags.get(FLAG_ELEVATOR_DEST_1F));
    // Step past 3.0s travel -> enters Trick-or-Treat Radio Quiz (emits `0xeacb`).
    assert!(tick_prog(
        &mut runner,
        0,
        3.1,
        &mut flags,
        &mut puzzle,
        &mut inv,
        &mut overlay,
        &mut elev
    ));
    assert!(runner
        .sound_effects()
        .contains(&ACT1_STREAM_TRICK_OR_TREAT_RADIO));
    // Advance into first subtitle window (tick 220 = 7.33s -> msg 32).
    assert!(tick_prog(
        &mut runner,
        0,
        7.5,
        &mut flags,
        &mut puzzle,
        &mut inv,
        &mut overlay,
        &mut elev
    ));
    assert_eq!(runner.active_message_id(), Some(32));
    // Skip quiz -> sets `flag 232` and finishes cleanly.
    assert!(!tick_prog(
        &mut runner,
        PROG_KEY_A,
        0.1,
        &mut flags,
        &mut puzzle,
        &mut inv,
        &mut overlay,
        &mut elev
    ));
    assert!(flags.get(ACT1_FLAG_ELEVATOR_QUIZ_HEARD));

    // 5. Stage 24 #1 Refrigerator WITH Maria (`flag 15`): grants Lead Ring `57`, sets `flag 219`, `demo 47`.
    runner.start(24, 1, 0);
    let _ = tick_prog(
        &mut runner,
        0,
        1.0 / 60.0,
        &mut flags,
        &mut puzzle,
        &mut inv,
        &mut overlay,
        &mut elev,
    );
    assert!(!tick_prog(
        &mut runner,
        PROG_KEY_A,
        1.0 / 60.0,
        &mut flags,
        &mut puzzle,
        &mut inv,
        &mut overlay,
        &mut elev
    ));
    assert!(inv.has_item(ACT1_ITEM_LEAD_RING));
    assert!(flags.get(ACT1_FLAG_REFRIGERATOR_OPENED));
    assert_eq!(runner.take_requested_demo(), Some(47));

    // 6. Stage 25 #1 Angel Door: MUST NOT set flags blindly without rings; consumes Copper + Lead -> SE `0x4a51`.
    let mut empty_inv = InventoryManager::new();
    runner.start(25, 1, 0);
    let _ = tick_prog(
        &mut runner,
        0,
        1.0 / 60.0,
        &mut flags,
        &mut puzzle,
        &mut empty_inv,
        &mut overlay,
        &mut elev,
    );
    assert!(!flags.get(ACT1_FLAG_ANGEL_COPPER_PLACED));
    assert!(!flags.get(ACT1_FLAG_ANGEL_LEAD_PLACED));

    runner.start(25, 1, 0);
    let _ = tick_prog(
        &mut runner,
        0,
        1.0 / 60.0,
        &mut flags,
        &mut puzzle,
        &mut inv,
        &mut overlay,
        &mut elev,
    );
    assert!(flags.get(ACT1_FLAG_ANGEL_COPPER_PLACED));
    assert!(flags.get(ACT1_FLAG_ANGEL_LEAD_PLACED));
    assert!(!inv.has_item(ACT1_ITEM_COPPER_RING));
    assert!(!inv.has_item(ACT1_ITEM_LEAD_RING));
    assert!(runner.sound_effects().contains(&ACT1_SE_ANGEL_DOOR_UNLOCK));

    // 7. Stage 25 #3 Quiz Chest `(3, 1, 3)` -> `flag 240`.
    runner.start(25, 3, 0);
    let _ = tick_prog(
        &mut runner,
        0,
        1.0 / 60.0,
        &mut flags,
        &mut puzzle,
        &mut inv,
        &mut overlay,
        &mut elev,
    );
    // Q1 = 3 (right, right, A), Q2 = 1 (down, right, A), Q3 = 3 (down, right, right, A).
    for key in [
        PROG_KEY_RIGHT,
        PROG_KEY_RIGHT,
        PROG_KEY_A,
        PROG_KEY_DOWN,
        PROG_KEY_RIGHT,
        PROG_KEY_A,
        PROG_KEY_DOWN,
        PROG_KEY_RIGHT,
        PROG_KEY_RIGHT,
        PROG_KEY_A,
    ] {
        let _ = tick_prog(
            &mut runner,
            key,
            1.0 / 60.0,
            &mut flags,
            &mut puzzle,
            &mut inv,
            &mut overlay,
            &mut elev,
        );
    }
    assert!(flags.get(ACT1_FLAG_QUIZ_CHEST_SOLVED));

    // 8. Stage 27 Basement Corridor PH Chase: `#1` spawns PH `0x0209`, `#2..=#5` update `sub_state` `0..=3`,
    // `#6` clears `flag 15`, sets `flag 522`, requests `demo 48`.
    runner.start(27, 1, 0);
    let _ = tick_prog(
        &mut runner,
        0,
        1.0 / 60.0,
        &mut flags,
        &mut puzzle,
        &mut inv,
        &mut overlay,
        &mut elev,
    );
    let ph_spawns = runner.scripted_enemy_spawns();
    assert_eq!(ph_spawns.len(), 1);
    assert_eq!(ph_spawns[0].kind, CHARA_KIND_PYRAMID_HEAD_CHASE);
    ai.apply_scripted_enemy_spawn(&ph_spawns[0]);

    for zone in 0..=3u8 {
        runner.start(27, 2 + zone, 0);
        let _ = tick_prog(
            &mut runner,
            0,
            1.0 / 60.0,
            &mut flags,
            &mut puzzle,
            &mut inv,
            &mut overlay,
            &mut elev,
        );
        let wake = runner
            .take_enemy_wake_kind()
            .expect("Stage 27 chase zone must emit wake");
        assert_eq!(wake, (4, zone));
        ai.apply_enemy_wake_kind(wake.0, wake.1);
        let sub_state = match &ai.enemies[0].controller {
            ActiveEnemy::PyramidHead(ph) => ph.sub_state,
            ActiveEnemy::TwinPyramidHead(oni) => oni.sub_state,
            other => panic!("Expected PyramidHead/TwinPyramidHead controller, got {other:?}"),
        };
        assert_eq!(sub_state, zone);
    }

    runner.start(27, 6, 0);
    let _ = tick_prog(
        &mut runner,
        0,
        1.0 / 60.0,
        &mut flags,
        &mut puzzle,
        &mut inv,
        &mut overlay,
        &mut elev,
    );
    assert!(!flags.get(ACT1_FLAG_MARIA_ACCOMPANYING));
    assert!(flags.get(522));
    assert_eq!(runner.take_requested_demo(), Some(48));

    // 9. Stage 23 #1 Exit to Night Town (`demo 50`) -> Stage 14 Night Town (`#15` dig `demo 52`,
    // `#17` Wrench `58` -> Old Bronze Key `40`, `#16` Old Bronze Key use) -> ready for Stage 28.
    runner.start(23, 1, 0);
    let _ = tick_prog(
        &mut runner,
        0,
        1.0 / 60.0,
        &mut flags,
        &mut puzzle,
        &mut inv,
        &mut overlay,
        &mut elev,
    );
    assert_eq!(runner.take_requested_demo(), Some(50));

    runner.start(14, 15, 0);
    let _ = tick_prog(
        &mut runner,
        0,
        1.0 / 60.0,
        &mut flags,
        &mut puzzle,
        &mut inv,
        &mut overlay,
        &mut elev,
    );
    assert!(!tick_prog(
        &mut runner,
        PROG_KEY_A,
        1.0 / 60.0,
        &mut flags,
        &mut puzzle,
        &mut inv,
        &mut overlay,
        &mut elev
    ));
    assert_eq!(runner.take_requested_demo(), Some(52));

    inv.item_get_now(58); // Wrench
    runner.start(14, 17, 0);
    assert!(tick_prog(
        &mut runner,
        0,
        1.0 / 60.0,
        &mut flags,
        &mut puzzle,
        &mut inv,
        &mut overlay,
        &mut elev
    ));
    assert!(!inv.has_item(58));
    assert!(tick_prog(
        &mut runner,
        PROG_KEY_A,
        1.0 / 60.0,
        &mut flags,
        &mut puzzle,
        &mut inv,
        &mut overlay,
        &mut elev
    ));
    assert!(inv.has_item(40)); // Old bronze key
    assert!(!tick_prog(
        &mut runner,
        PROG_KEY_A,
        1.0 / 60.0,
        &mut flags,
        &mut puzzle,
        &mut inv,
        &mut overlay,
        &mut elev
    ));

    // Retail-asset GoldenPathRunner check across Hospital 1F (`hp01`), Otherworld (`hp101`), & Stage 28 (`ps01`).
    let resolver = AssetPathResolver::resolve();
    if !resolver.data_dir.join("bg/hp/hp01.cld").exists() {
        return;
    }
    for (stage_id, room) in [(18, "hp01"), (22, "hp101"), (28, "ps01")] {
        let mut gp = GoldenPathRunner::from_checkpoint(
            resolver.clone(),
            stage_id,
            Some(room.into()),
            [0.0, 0.0, 0.0],
            0.0,
            &[],
            &[],
        );
        gp.drive_connect(60).expect("drive connect");
        gp.run_script(&[
            GoldenPathAction::StepFrames { frames: 5 },
            GoldenPathAction::Assert(GoldenPathAssertion::AssertNoSoftlock),
        ])
        .unwrap_or_else(|e| panic!("Stage {stage_id} ({room}) failed: {e:?}"));
    }
}
