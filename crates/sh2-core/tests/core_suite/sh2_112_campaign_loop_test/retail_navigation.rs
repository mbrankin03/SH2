use super::*;

#[test]
fn walking_into_restroom_exit_trigger_transitions_to_observation_deck() {
    let mut sim = SimulationCore::new(ScenarioKind::LetterFromSilentHeaven);
    let mut orch = CampaignOrchestrator::from_saved_stage(
        2,
        Some("er01".to_string()),
        [-19_606.6, 0.0, 20_429.55],
        -std::f32::consts::FRAC_PI_2,
        OutdoorStreamingMode::ClassicPs2LoadBg2x2,
        false,
    );
    sim.scenario.flags.set(0x0020, true);
    let _ = drive_connect_to_completion(&mut orch, &mut sim, 0.1);
    assert_eq!(orch.phase, CampaignPhase::ActiveGameplay);

    // Walk James through the open restroom exit archway (`ev[1]` rectangle: x=[-20000,-19500], z=[21000,21500]).
    sim.snap_player_transform(glam::Vec3::new(-19_750.0, 0.0, 21_100.0), 0.0);
    let _ = orch.step(&mut sim, &CampaignTickInput::default(), 1.0 / 60.0);
    assert!(
        matches!(
            orch.phase,
            CampaignPhase::DoorTransition { command, .. } if command.dest_stage == 3
        ),
        "Walking into retail ev[1] exit rect must trigger DoorTransition to Stage 3 (ob01), got {:?}",
        orch.phase
    );

    let (_, saw_load_room, loaded_stage) = drive_connect_to_completion(&mut orch, &mut sim, 0.1);
    assert!(saw_load_room);
    assert_eq!(loaded_stage, Some(3));
    assert_eq!(sim.scenario.current_room, "ob01");
    // Case 2 (`SLUS_202.28` `0x001a983c`, `sh2pc.exe` `0x0048b888`):
    // `x = x0 - p0/2 = 21100 - 250 = 20850`, `z = z0 - 250 = -4300 - 250 = -4550`.
    assert!((sim.scenario.player_position.x - 20_850.0).abs() < 1.0);
    assert!((sim.scenario.player_position.z - (-4_550.0)).abs() < 1.0);
}

#[test]
fn retail_er01_cld_allows_james_to_walk_through_restroom_exit_corridor() {
    let resolver = sh2_assets::AssetPathResolver::resolve();
    let Some(cld_path) = resolver.resolve_file("bg/er/er01.cld") else {
        return; // Skip gracefully in CI without retail assets
    };
    let bytes = std::fs::read(&cld_path).expect("read er01.cld");
    let cld = sh2_assets::formats::cld::parse_cld(&bytes).expect("parse er01.cld");
    let world = sh2_core::collision::CollisionWorld::from_cld(&cld);
    let cfg = sh2_core::collision::CollisionConfig::default();
    assert_eq!(cfg.radius, 175.0);
    assert_eq!(cfg.height, 800.0);

    // Walk in 30 mm increments along the L-shaped exit corridor:
    // 1. North from (-19025, 20600) -> (-19025, 21250) through 450 mm entrance (X=-19250..-18800)
    let mut pos = glam::Vec3::new(-19_025.0, 0.0, 20_600.0);
    for _ in 0..30 {
        pos = world.resolve_character_movement(pos, pos + glam::Vec3::new(0.0, 0.0, 30.0), &cfg);
    }
    assert!(
        pos.z >= 21_200.0,
        "James must pass through er01.cld 450mm entrance (stuck at {:?})",
        pos
    );

    // 2. West from (-19025, 21250) -> (-19650, 21250) through 400 mm exit hallway (Z=21050..21450)
    for _ in 0..30 {
        pos = world.resolve_character_movement(pos, pos + glam::Vec3::new(-30.0, 0.0, 0.0), &cfg);
    }
    assert!(
        pos.x <= -19_550.0 && pos.z >= 21_000.0 && pos.z <= 21_500.0,
        "James must reach ev[1] exit trigger rect [-20000..-19500, 21000..21500] (stuck at {:?})",
        pos
    );
}

#[test]
fn all_58_retail_stages_resolve_valid_manifests() {
    assert_eq!(room_area_dir("ma01"), "bg2/ma");
    assert_eq!(room_area_dir("er01"), "bg/er");
    for stage_id in 1..=58 {
        let m = resolve_stage_manifest(stage_id, None, false, true);
        assert_eq!(m.stage_id, stage_id);
        assert!(m.map_rel_path.ends_with(".map"));
        assert!(m.cld_rel_path.ends_with(".cld"));
        assert!(m.cam_rel_path.ends_with(".cam"));
    }
}

#[test]
fn observation_deck_steps_resolve_forest_ca04_outdoor_tile() {
    // Retail `ACT1_OBSERVATION_EVENT_LIST[10]` destination (`ev_pos @ 0x7a`) spawns James in
    // Stage 4 (`ca`, Forest Trail) at `(25184.4, -99054.2)` -> `BlockNumber` 20,000 mm grid
    // `(1, -5)` -> `ca04.map` (`CA_OUTDOOR_BLOCKS` `SLUS_202.28` `0x002b9df0`).
    let dest = [25_184.4, 0.0, -99_054.2];
    let room = sh2_core::campaign::resolve_outdoor_room_id(4, dest);
    assert_eq!(room.as_deref(), Some("ca04"));

    // Drive full `request_transition(3 -> 4)` through `connectMain` and verify `ca04` is loaded
    // directly with zero intermediate `ca11` fallback load.
    let mut sim = SimulationCore::new(ScenarioKind::LetterFromSilentHeaven);
    let mut orch = CampaignOrchestrator::from_saved_stage(
        3,
        Some("ob01".to_string()),
        [2_247.8, 0.0, -54.2],
        0.0,
        OutdoorStreamingMode::ClassicPs2LoadBg2x2,
        false,
    );
    let _ = drive_connect_to_completion(&mut orch, &mut sim, 1.0 / 60.0);
    let cmd = StageTransitionCommand {
        dest_stage: 4,
        dest_pos: dest,
        dest_rot_y: 0.0,
        stage_change_mode: 0,
        observation_mode: false,
        is_connected_stage: true,
    };
    orch.request_transition(3, cmd, None);
    let (_, saw_load_room, loaded_stage) =
        drive_connect_to_completion(&mut orch, &mut sim, 1.0 / 60.0);
    assert!(saw_load_room);
    assert_eq!(loaded_stage, Some(4));
    assert_eq!(sim.scenario.current_room, "ca04");
}

#[test]
fn observation_forest_event_result_move_position_matches_ps2_1to1() {
    use sh2_core::campaign::retail_events::decode_retail_move_destination;
    use sh2_core::events::stages_act1::{act1_stage_descriptor, Act1StageId};
    use std::f32::consts::{FRAC_PI_2, PI};

    let obs = act1_stage_descriptor(Act1StageId::Observation as u8).unwrap();
    let forest = act1_stage_descriptor(Act1StageId::Forest as u8).unwrap();

    // 1. Observation Deck -> Forest (`ACT1_OBSERVATION_EVENT_LIST[10]`, `ev_pos @ 0x7a`,
    //    `dest_shape = 3`, `SLUS_202.28` `0x001a9890`, `sh2pc.exe` `0x0048b8bb`):
    //    `x = x0 + 250 = 25434.43`, `y = -13616.0`, `z = z0 - p0/2 = -99554.23` (dead-center on
    //    `ca04.cld` stairs `floor[0]` `Z = -99988..-99018`), `rot_y = +PI/2`.
    let obs_to_forest = obs.event_list[10];
    let (pos, yaw) = decode_retail_move_destination(
        obs.ev_pos,
        obs_to_forest.dest_ev_pos_offset(),
        obs_to_forest.dest_shape_kind().unwrap(),
    )
    .unwrap();
    assert!((pos[0] - 25_434.43).abs() < 0.1, "x={}", pos[0]);
    assert!((pos[1] - (-13_616.0)).abs() < 0.1, "y={}", pos[1]);
    assert!((pos[2] - (-99_554.23)).abs() < 0.1, "z={}", pos[2]);
    assert!((yaw - FRAC_PI_2).abs() < 1e-4, "yaw={yaw}");

    // 2. Observation Deck -> Restroom (`ACT1_OBSERVATION_EVENT_LIST[9]`, `ev_pos @ 0x60`,
    //    `dest_shape = 3`): `(-19250.0, 0.0, 21250.0)`, `rot_y = +PI/2`.
    let obs_to_restroom = obs.event_list[9];
    let (pos, yaw) = decode_retail_move_destination(
        obs.ev_pos,
        obs_to_restroom.dest_ev_pos_offset(),
        obs_to_restroom.dest_shape_kind().unwrap(),
    )
    .unwrap();
    assert!((pos[0] - (-19_250.0)).abs() < 0.1, "x={}", pos[0]);
    assert!((pos[1] - 0.0).abs() < 0.1, "y={}", pos[1]);
    assert!((pos[2] - 21_250.0).abs() < 0.1, "z={}", pos[2]);
    assert!((yaw - FRAC_PI_2).abs() < 1e-4, "yaw={yaw}");

    // 3. Forest -> Observation Deck (`ACT1_FOREST_EVENT_LIST[0]`, `ev_pos @ 0x0e`,
    //    `dest_shape = 2`, `SLUS_202.28` `0x001a983c`, `sh2pc.exe` `0x0048b888`):
    //    `x = x0 - p0/2 = 2741.18`, `y = 690.0`, `z = z0 - 250 = -304.25`, `rot_y = PI`.
    let forest_to_obs = forest.event_list[0];
    let (pos, yaw) = decode_retail_move_destination(
        forest.ev_pos,
        forest_to_obs.dest_ev_pos_offset(),
        forest_to_obs.dest_shape_kind().unwrap(),
    )
    .unwrap();
    assert!((pos[0] - 2_741.18).abs() < 0.1, "x={}", pos[0]);
    assert!((pos[1] - 690.0).abs() < 0.1, "y={}", pos[1]);
    assert!((pos[2] - (-304.25)).abs() < 0.1, "z={}", pos[2]);
    assert!((yaw.abs() - PI).abs() < 1e-4, "yaw={yaw}");
}

#[test]
fn retail_er01_cam_rail_is_not_clamped_onto_player_in_doorway_alcove() {
    let resolver = sh2_assets::AssetPathResolver::resolve();
    let Some(cld_path) = resolver.resolve_file("bg/er/er01.cld") else {
        return; // Skip gracefully in CI without retail assets
    };
    let cld = sh2_assets::formats::cld::parse_cld(&std::fs::read(&cld_path).unwrap()).unwrap();

    let mut sim = SimulationCore::new(ScenarioKind::LetterFromSilentHeaven);
    sim.collision = sh2_core::collision::CollisionWorld::from_cld(&cld);
    let loaded_cam = sim.transition_stage_with_camera(
        2,
        "stg_toilet",
        Some("er01"),
        glam::Vec3::new(-19_390.2, 0.0, 21_250.0),
        -1.39,
        true,
    );
    assert!(loaded_cam, "er01.cam must load from retail assets");

    sim.tick();
    let eye = sim.camera.curr_snapshot.eye;
    // `SLUS_202.28` `vcMoveAndSetCamera` (`0x0019df50`) makes zero `clCheckHitEyes` calls:
    // `er01.cam` Record #1's authored `lim_rd` (`X=[-19700..-19591]`, `Z=[18618..18735]`, `Y=-213`)
    // must NOT be yanked onto James's doorway position `(-19390.2, 0.0, 21250.0)`.
    assert!(
        (-19_705.0..=-19_585.0).contains(&eye.x) && (18_610.0..=18_740.0).contains(&eye.z),
        "er01.cam Record #1 eye must stay inside authored lim_rd rail, got {eye:?}"
    );
    assert!((eye.y - (-213.0)).abs() < 1.0, "eye.y={}", eye.y);
}
