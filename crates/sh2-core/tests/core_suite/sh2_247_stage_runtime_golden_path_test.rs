//! Golden-vector unit tests and retail-asset integration tests for `SH2-247`:
//! - Room 205 (`ap30`) `DrawEnvData` `+0x08` fake-spotlight toggle (`0x0059bae0`, `AP_DrawEnvData[3]`)
//! - `horror_triggers/apartments.rs` Room `0x17` flag bits `7, 8, 9` (`0x0059bb00`)
//! - Unified `MapPartVisibilityFilter` (`stageparts` + `act1` `door_overrides` + `horror_triggers`)
//! - `CollisionWallCommand` -> `CollisionWorld::dynamic_walls` / `dynamic_floors` (`clChangeActWall`)
//! - Live `StageModelManager` tick inside `CampaignOrchestrator`
//! - Headless [`GoldenPathRunner`] with real retail `.cld`/`.cam`/`.fcl`/`.mes` assets.

use sh2_assets::AssetPathResolver;
use sh2_core::campaign::{
    apply_collision_wall_commands, evaluate_room_fake_spot, CampaignOrchestrator,
    CampaignTickInput, GoldenPathAction, GoldenPathAssertion, GoldenPathRunner,
};
use sh2_core::collision::CollisionWorld;
use sh2_core::config::OutdoorStreamingMode;
use sh2_core::events::horror_triggers::{
    CollisionWallCommand, StageEventDispatcher, StageHookContext,
};
use sh2_core::events::stagemdl::{StageModelKind, FLAG_MARIA_RESTING_ROOM_S3};
use sh2_core::events::{EventFlags, Sh2Rng};
use sh2_core::scenario::ScenarioKind;
use sh2_core::simulation::SimulationCore;
use sh2_core::StageId;

#[test]
fn sh2_247_room205_fake_spot_toggles_with_flashlight_pickup() {
    // Before flashlight pickup (`!(0x01f7a7e0 & 0x40000)`): `AP_DrawEnvData[3]` BG spotlight active.
    let before = evaluate_room_fake_spot(7, "ap30", 0x17, false)
        .expect("Room 205 ap30 fake spotlight must be active before flashlight pickup");
    assert_eq!(before.position, [-20_000.0, -720.0, 20_000.0]);
    assert_eq!(before.color, [7.0, 7.0, 7.0]);
    assert!((before.cos_outer - 0.642).abs() < 1e-3);
    assert_eq!(before.near_dist, 1500.0);
    assert_eq!(before.far_dist, 5000.0);

    // After flashlight pickup (`item 18`): `FUN_0047c910` resets `DrawEnvData + 8 = 0xff`.
    let after = evaluate_room_fake_spot(7, "ap30", 0x17, true);
    assert!(
        after.is_none(),
        "Room 205 ap30 fake spotlight must extinguish after flashlight pickup"
    );

    // Permanent BG spotlights in `ru05` (`0xd0005`) and `ru09` (`0xd0009`) stay active even with flashlight.
    assert!(evaluate_room_fake_spot(44, "ru05", 5, true).is_some());
    assert!(evaluate_room_fake_spot(44, "ru09", 9, true).is_some());
}

#[test]
fn sh2_247_apart_e2f_room17_checks_flags_7_8_9_not_39_40_41() {
    let mut disp = StageEventDispatcher::new();
    let mut rng = Sh2Rng::new(12345);
    let ctx = StageHookContext {
        stage: StageId::ApartE2f,
        room_id: 0x17,
        dt: 1.0 / 60.0,
        player_pos: [-20_000.0, 0.0, 20_000.0],
        player_rot_y: 0.0,
        active_sounds: [0; 4],
    };

    // Stale flags 39/40/41 must NOT make model 0x20 visible (`0x0059bb00` reads word 0 bits 7..=9).
    let mut stale_flags = EventFlags::new();
    stale_flags.set(39, true);
    stale_flags.set(40, true);
    stale_flags.set(41, true);
    let out_stale = disp.on_all_time(&ctx, &mut stale_flags, &mut rng);
    assert_eq!(out_stale.model_states.len(), 1);
    assert_eq!(out_stale.model_states[0].model_id, 0x20);
    assert_eq!(out_stale.model_states[0].state, -1);

    // Each of flags 7, 8, 9 makes model 0x20 visible (`state == 0`).
    for flag in [7usize, 8, 9] {
        let mut flags = EventFlags::new();
        flags.set(flag, true);
        let out = disp.on_all_time(&ctx, &mut flags, &mut rng);
        assert_eq!(out.model_states[0].model_id, 0x20);
        assert_eq!(
            out.model_states[0].state, 0,
            "flag {flag} must show model 0x20"
        );
    }
}

#[test]
fn sh2_247_collision_wall_commands_populate_dynamic_walls_and_floors() {
    let mut world = CollisionWorld::new();
    apply_collision_wall_commands(
        &[
            CollisionWallCommand::ApartE2fAp42Wall {
                corpse_present: true,
            },
            CollisionWallCommand::ApartE2fAp42Floor {
                corpse_present: true,
            },
            CollisionWallCommand::ApartE2fAp52Wall {
                clock_pushed: false,
            },
        ],
        &mut world,
    );
    // 5 corpse walls + 4 clock walls = 9 dynamic walls; 1 tri + 2 quads (4 tris) = 5 dynamic floors.
    assert_eq!(world.dynamic_walls.len(), 9);
    assert_eq!(world.dynamic_floors.len(), 5);

    // Clock pushed shifts X range from [-58945..-58495] to [-59245..-58795] (`0x008e2098`).
    apply_collision_wall_commands(
        &[CollisionWallCommand::ApartE2fAp52Wall { clock_pushed: true }],
        &mut world,
    );
    assert_eq!(world.dynamic_walls.len(), 4);
    assert_eq!(world.dynamic_floors.len(), 0);
    assert!((world.dynamic_walls[0].segment.start[0] - (-59_245.0)).abs() < 1e-3);
}

#[test]
fn sh2_247_orchestrator_wires_stageparts_stagemdl_and_fakespot() {
    // Stage 20 (`Hospital3fF`) with flag 186 (`FLAG_MARIA_RESTING_ROOM_S3`): `StageModelManager`
    // must emit Maria Resting (`0x0106`) in `CampaignEffects::active_stage_models`.
    let mut sim = SimulationCore::new(ScenarioKind::LetterFromSilentHeaven);
    sim.scenario.flags.set(FLAG_MARIA_RESTING_ROOM_S3, true);
    let mut orch = CampaignOrchestrator::from_saved_stage(
        20,
        Some("hp61".into()),
        [99_000.0, 0.0, 58_000.0],
        0.0,
        OutdoorStreamingMode::ClassicPs2LoadBg2x2,
        false,
    );

    let tick = CampaignTickInput::default();
    let mut effects = Default::default();
    for _ in 0..10 {
        effects = orch.step(&mut sim, &tick, 1.0 / 60.0);
        if effects.load_room.is_some() {
            orch.notify_room_assets_loaded();
        }
    }
    assert!(
        effects
            .active_stage_models
            .iter()
            .any(|m| m.kind == StageModelKind::MariaRestingRoomS3 && m.visible),
        "StageModelManager must emit MariaRestingRoomS3 in live campaign tick"
    );
}

#[test]
fn sh2_247_golden_path_runner_room205_retail_fakespot_lifecycle() {
    let resolver = AssetPathResolver::resolve();
    if !resolver.data_dir.join("bg/ap/ap30.cld").exists() {
        eprintln!("[SH2-247] Skipping retail GoldenPathRunner test: ap30.cld not present");
        return;
    }

    // Start in Wood Side Room 205 (`ap30`) WITHOUT Flashlight (`item 18`).
    let mut runner = GoldenPathRunner::from_checkpoint(
        resolver,
        7,
        Some("ap30".into()),
        [-20_000.0, 0.0, 20_500.0],
        0.0,
        &[32, 33],
        &[(20, 1), (21, 1)],
    );

    runner.drive_connect(60).expect("drive connect to ap30");
    runner
        .run_script(&[
            GoldenPathAction::StepFrames { frames: 5 },
            GoldenPathAction::Assert(GoldenPathAssertion::AssertNoSoftlock),
            GoldenPathAction::Assert(GoldenPathAssertion::AssertIndoorFog {
                expected_dark: true,
            }),
            GoldenPathAction::Assert(GoldenPathAssertion::AssertItem {
                item_id: 18,
                expected: false,
            }),
            GoldenPathAction::Assert(GoldenPathAssertion::AssertRoomFakeSpot {
                expected_active: true,
            }),
        ])
        .expect("pre-pickup Room 205 assertions");

    // Acquire Flashlight (`item 18`) and verify the Room 205 fake spotlight extinguishes on next tick.
    runner.sim.scenario.inventory_mgr.restore_items(&[(18, 1)]);
    runner
        .run_script(&[
            GoldenPathAction::StepFrames { frames: 3 },
            GoldenPathAction::Assert(GoldenPathAssertion::AssertItem {
                item_id: 18,
                expected: true,
            }),
            GoldenPathAction::Assert(GoldenPathAssertion::AssertRoomFakeSpot {
                expected_active: false,
            }),
            GoldenPathAction::Assert(GoldenPathAssertion::AssertNoSoftlock),
        ])
        .expect("post-pickup Room 205 assertions");
}
