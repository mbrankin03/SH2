use super::*;

#[test]
fn main_scenario_prologue_loads_stage2_triggers_first_toilet_and_hands_off_without_smear() {
    let mut sim = SimulationCore::new(ScenarioKind::LetterFromSilentHeaven);
    let mut orch = CampaignOrchestrator::new_game(
        ScenarioKind::LetterFromSilentHeaven,
        ActionDifficulty::Normal,
        RiddleDifficulty::Normal,
        OutdoorStreamingMode::ClassicPs2LoadBg2x2,
        true,
    );

    assert!(matches!(orch.phase, CampaignPhase::Prologue { .. }));
    let (saw_loading, saw_load_room, loaded_stage) =
        drive_connect_to_completion(&mut orch, &mut sim, 1.0 / 60.0);

    assert!(
        !saw_loading,
        "New Game must go straight from black screen to toilet.bik without NowLoading (SH2-150)"
    );
    assert!(saw_load_room, "connectMain must emit RoomLoadManifest");
    assert_eq!(loaded_stage, Some(MAIN_SCENARIO_START_STAGE));
    assert_eq!(sim.scenario.current_stage, MAIN_SCENARIO_START_STAGE);
    assert_eq!(sim.scenario.current_room, "er01");

    // Stage 2 (`stg_toilet.c` / `sh2pc.exe` `0x005a14a0`) automatically triggers `toilet.bik`
    // FMV first, followed by `first_toilet` (`demo_no == 1`).
    assert!(
        matches!(
            orch.phase,
            CampaignPhase::FmvPlayback {
                movie_id: "toilet",
                ..
            }
        ),
        "Expected automatic toilet.bik FmvPlayback, got {:?}",
        orch.phase
    );

    // Natural FMV EOF transitions into `first_toilet` (`demo_no == 1`).
    let _ = orch.step(
        &mut sim,
        &CampaignTickInput {
            fmv_finished: true,
            prefer_sh2ee: true,
            ..CampaignTickInput::default()
        },
        1.0 / 60.0,
    );
    assert!(
        matches!(
            orch.phase,
            CampaignPhase::DramaDemo { demo_no, .. } if demo_no == u32::from(CS_INTRO_BATHROOM_DEMO_NO)
        ),
        "Expected automatic first_toilet DramaDemo after toilet.bik, got {:?}",
        orch.phase
    );

    // Finish the cutscene and verify zero-smear post-cutscene `CharaSetPos` + camera snap.
    let finish_input = CampaignTickInput {
        drama_demo_finished: true,
        prefer_sh2ee: true,
        ..CampaignTickInput::default()
    };
    let eff = orch.step(&mut sim, &finish_input, 1.0 / 60.0);
    assert_eq!(orch.phase, CampaignPhase::ActiveGameplay);
    assert!(eff.allow_gameplay_sim);
    assert!(sim.scenario.flags.get(0x0020));
    assert_eq!(sim.prev_player_position, sim.scenario.player_position);
    assert_eq!(sim.camera.prev_snapshot, sim.camera.curr_snapshot);
}

#[test]
fn born_from_a_wish_starts_in_heavens_night_as_maria() {
    let mut sim = SimulationCore::new(ScenarioKind::LetterFromSilentHeaven);
    let mut orch = CampaignOrchestrator::new_game(
        ScenarioKind::BornFromAWish,
        ActionDifficulty::Hard,
        RiddleDifficulty::Extra,
        OutdoorStreamingMode::NativeWholeTown,
        false,
    );

    let (_, saw_load_room, loaded_stage) =
        drive_connect_to_completion(&mut orch, &mut sim, 1.0 / 60.0);
    assert!(saw_load_room);
    assert_eq!(loaded_stage, Some(WISH_SCENARIO_START_STAGE));
    assert_eq!(sim.scenario.character, PlayableCharacter::Maria);
    assert_eq!(sim.scenario.current_room, "th01");
    assert_eq!(orch.phase, CampaignPhase::ActiveGameplay);
}

#[test]
fn skipping_toilet_fmv_skips_first_toilet_demo_and_sets_flag_0x20() {
    let mut sim = SimulationCore::new(ScenarioKind::LetterFromSilentHeaven);
    let mut orch = CampaignOrchestrator::new_game(
        ScenarioKind::LetterFromSilentHeaven,
        ActionDifficulty::Normal,
        RiddleDifficulty::Normal,
        OutdoorStreamingMode::ClassicPs2LoadBg2x2,
        true,
    );

    let _ = drive_connect_to_completion(&mut orch, &mut sim, 1.0 / 60.0);
    assert!(matches!(
        orch.phase,
        CampaignPhase::FmvPlayback {
            movie_id: "toilet",
            ..
        }
    ));

    // Skipping `toilet.bik` (`sh2pc.exe` `0x005a1584` -> `0x005a161f`) skips `first_toilet.dds`,
    // sets flag `0x0020`, and places James in gameplay at the post-mirror pose.
    let eff = orch.step(
        &mut sim,
        &CampaignTickInput {
            cancel_pressed: true,
            prefer_sh2ee: true,
            ..CampaignTickInput::default()
        },
        1.0 / 60.0,
    );
    assert_eq!(orch.phase, CampaignPhase::ActiveGameplay);
    assert!(eff.allow_gameplay_sim);
    assert!(sim.scenario.flags.get(0x0020));
    assert!((sim.scenario.player_position.x - (-19_606.6)).abs() < 1e-3);
}

#[test]
fn hybrid_drama_demo_sequence_chain_advances_through_fmv_and_part_b() {
    let mut sim = SimulationCore::new(ScenarioKind::LetterFromSilentHeaven);
    let mut orch = CampaignOrchestrator::from_saved_stage(
        10,
        Some("wp01".to_string()),
        [0.0, 0.0, 0.0],
        0.0,
        OutdoorStreamingMode::ClassicPs2LoadBg2x2,
        true,
    );
    let _ = drive_connect_to_completion(&mut orch, &mut sim, 1.0 / 60.0);

    // Start `SEQ_DEAI` (`stg_town_west.c` `0x00592710`):
    // `deai.bik` (`0x005927a7`) -> demo 21 (`mar_deai_c`) -> `flash.bik` (`0x00592867`) ->
    // demo 22 (`mar_deai`) -> ActiveGameplay.
    let mut eff = Default::default();
    orch.start_drama_demo(
        sh2_core::campaign::DramaDemoTrigger {
            demo_no: 21,
            demo_id: Some("deai_c"),
            post_pos: None,
            post_yaw: None,
            restore_policy:
                sh2_core::event_camera::PostSequenceRestorePolicy::ReevaluateAtPlayerPose,
        },
        &mut eff,
    );
    assert!(matches!(
        orch.phase,
        CampaignPhase::FmvPlayback {
            movie_id: "deai",
            ..
        }
    ));
    assert_eq!(eff.start_fmv.as_ref().map(|f| f.movie_id), Some("deai"));

    let eff = orch.step(
        &mut sim,
        &CampaignTickInput {
            fmv_finished: true,
            ..Default::default()
        },
        1.0 / 60.0,
    );
    assert!(matches!(
        orch.phase,
        CampaignPhase::DramaDemo { demo_no: 21, .. }
    ));
    assert_eq!(eff.start_drama_demo.as_ref().map(|d| d.demo_no), Some(21));

    let eff = orch.step(
        &mut sim,
        &CampaignTickInput {
            drama_demo_finished: true,
            ..Default::default()
        },
        1.0 / 60.0,
    );
    assert!(matches!(
        orch.phase,
        CampaignPhase::FmvPlayback {
            movie_id: "flash",
            ..
        }
    ));
    assert_eq!(eff.start_fmv.as_ref().map(|f| f.movie_id), Some("flash"));

    let eff = orch.step(
        &mut sim,
        &CampaignTickInput {
            fmv_finished: true,
            ..Default::default()
        },
        1.0 / 60.0,
    );
    assert!(matches!(
        orch.phase,
        CampaignPhase::DramaDemo { demo_no: 22, .. }
    ));
    assert_eq!(eff.start_drama_demo.as_ref().map(|d| d.demo_no), Some(22));

    let _ = orch.step(
        &mut sim,
        &CampaignTickInput {
            drama_demo_finished: true,
            ..Default::default()
        },
        1.0 / 60.0,
    );
    assert_eq!(orch.phase, CampaignPhase::ActiveGameplay);
}

#[test]
fn mid_chain_drama_demo_does_not_replay_part2_twice() {
    let mut sim = SimulationCore::new(ScenarioKind::LetterFromSilentHeaven);
    let mut orch = CampaignOrchestrator::from_saved_stage(
        14,
        Some("cc07".to_string()),
        [4_580.87, 3_000.0, 103_940.0],
        -std::f32::consts::FRAC_PI_2,
        OutdoorStreamingMode::ClassicPs2LoadBg2x2,
        true,
    );
    let _ = drive_connect_to_completion(&mut orch, &mut sim, 1.0 / 60.0);

    // 1. Starting `deai` (`demo_no = 22`, index 2 of `SEQ_DEAI`) directly must initialize
    //    `chain_cursor = 2` and return directly to `ActiveGameplay` on EOF (no `flash.bik` +
    //    `demo 22` replay loop).
    let mut eff = Default::default();
    orch.start_drama_demo(
        sh2_core::campaign::DramaDemoTrigger {
            demo_no: 22,
            demo_id: Some("deai"),
            post_pos: None,
            post_yaw: None,
            restore_policy:
                sh2_core::event_camera::PostSequenceRestorePolicy::ReevaluateAtPlayerPose,
        },
        &mut eff,
    );
    assert!(matches!(
        orch.phase,
        CampaignPhase::DramaDemo {
            demo_no: 22,
            chain_cursor: 2,
            ..
        }
    ));
    let eff = orch.step(
        &mut sim,
        &CampaignTickInput {
            drama_demo_finished: true,
            ..Default::default()
        },
        1.0 / 60.0,
    );
    assert_eq!(orch.phase, CampaignPhase::ActiveGameplay);
    assert!(eff.start_fmv.is_none());
    assert!(eff.start_drama_demo.is_none());

    // 2. Starting `papa_agl` (`demo_no = 68`, index 1 of `SEQ_PAPA_AGL`) directly must initialize
    //    `chain_cursor = 1` and exit cleanly on EOF without replaying `demo 68`.
    sim.scenario.current_stage = 35;
    let mut eff = Default::default();
    orch.start_drama_demo(
        sh2_core::campaign::DramaDemoTrigger {
            demo_no: 68,
            demo_id: Some("papa_agl"),
            post_pos: None,
            post_yaw: None,
            restore_policy:
                sh2_core::event_camera::PostSequenceRestorePolicy::ReevaluateAtPlayerPose,
        },
        &mut eff,
    );
    assert!(matches!(
        orch.phase,
        CampaignPhase::DramaDemo {
            demo_no: 68,
            chain_cursor: 1,
            ..
        }
    ));
    let eff = orch.step(
        &mut sim,
        &CampaignTickInput {
            drama_demo_finished: true,
            ..Default::default()
        },
        1.0 / 60.0,
    );
    assert_eq!(orch.phase, CampaignPhase::ActiveGameplay);
    assert!(eff.start_drama_demo.is_none());

    // 3. Even if a stale `chain_cursor: 0` phase is encountered for `demo_no = 68`, `step_drama_demo`
    //    resolves the effective cursor to `1` and does not replay `demo 68`.
    orch.phase = CampaignPhase::DramaDemo {
        demo_no: 68,
        post_pos: None,
        post_yaw: None,
        restore_policy: sh2_core::event_camera::PostSequenceRestorePolicy::ReevaluateAtPlayerPose,
        chain_cursor: 0,
    };
    let eff = orch.step(
        &mut sim,
        &CampaignTickInput {
            drama_demo_finished: true,
            ..Default::default()
        },
        1.0 / 60.0,
    );
    assert_eq!(orch.phase, CampaignPhase::ActiveGameplay);
    assert!(eff.start_drama_demo.is_none());
}

#[test]
fn seq_leave_ending_demo_and_fmv_transition_to_ending_credits() {
    let mut sim = SimulationCore::new(ScenarioKind::LetterFromSilentHeaven);
    let mut orch = CampaignOrchestrator::from_saved_stage(
        48,
        Some("ru73".to_string()),
        [0.0, 0.0, 0.0],
        0.0,
        OutdoorStreamingMode::ClassicPs2LoadBg2x2,
        true,
    );
    let _ = drive_connect_to_completion(&mut orch, &mut sim, 1.0 / 60.0);

    // 1. Natural `SEQ_LEAVE_EPILOGUE` flow: demo 90 -> FmvMovie("end", track 3) -> FmvMovie("credits") -> EndingCredits(48).
    let mut eff = Default::default();
    orch.start_drama_demo(
        sh2_core::campaign::DramaDemoTrigger {
            demo_no: 90,
            demo_id: Some("mry_yarinaoshi_i"),
            post_pos: None,
            post_yaw: None,
            restore_policy:
                sh2_core::event_camera::PostSequenceRestorePolicy::ReevaluateAtPlayerPose,
        },
        &mut eff,
    );
    let eff = orch.step(
        &mut sim,
        &CampaignTickInput {
            drama_demo_finished: true,
            ..Default::default()
        },
        1.0 / 60.0,
    );
    assert!(matches!(
        orch.phase,
        CampaignPhase::FmvPlayback {
            movie_id: "end",
            ..
        }
    ));
    assert_eq!(eff.start_fmv.as_ref().and_then(|f| f.audio_track), Some(3));
    let mut eff = orch.step(
        &mut sim,
        &CampaignTickInput {
            fmv_finished: true,
            ..Default::default()
        },
        1.0 / 60.0,
    );
    assert!(matches!(
        orch.phase,
        CampaignPhase::FmvPlayback {
            movie_id: "credits",
            ..
        }
    ));
    assert_eq!(eff.start_fmv.as_ref().map(|f| f.movie_id), Some("credits"));
    let _ = orch.step(
        &mut sim,
        &CampaignTickInput {
            fmv_finished: true,
            ..Default::default()
        },
        1.0 / 60.0,
    );
    assert_eq!(
        orch.phase,
        CampaignPhase::EndingCredits {
            ending_stage: 48,
            showing_results: false
        }
    );

    // 2. Skipping demo 90 directly also enters EndingCredits(48).
    orch.start_drama_demo(
        sh2_core::campaign::DramaDemoTrigger {
            demo_no: 90,
            demo_id: Some("mry_yarinaoshi_i"),
            post_pos: None,
            post_yaw: None,
            restore_policy:
                sh2_core::event_camera::PostSequenceRestorePolicy::ReevaluateAtPlayerPose,
        },
        &mut eff,
    );
    let _ = orch.step(
        &mut sim,
        &CampaignTickInput {
            cancel_pressed: true,
            ..Default::default()
        },
        1.0 / 60.0,
    );
    assert_eq!(
        orch.phase,
        CampaignPhase::EndingCredits {
            ending_stage: 48,
            showing_results: false
        }
    );
}

#[test]
fn door_transition_resolves_connected_stage_pair_and_triggers_outdoor_observation_demo() {
    let mut sim = SimulationCore::new(ScenarioKind::LetterFromSilentHeaven);
    let mut orch = CampaignOrchestrator::from_saved_stage(
        2,
        Some("er01".to_string()),
        [-19_606.6, 0.0, 20_429.55],
        -std::f32::consts::FRAC_PI_2,
        OutdoorStreamingMode::ClassicPs2LoadBg2x2,
        true,
    );
    // Mark opening restroom demo already seen so we land directly in ActiveGameplay.
    sim.scenario.flags.set(0x0020, true);
    let _ = drive_connect_to_completion(&mut orch, &mut sim, 1.0 / 60.0);
    assert_eq!(orch.phase, CampaignPhase::ActiveGameplay);

    // Transition Stage 2 (Restroom) -> Stage 3 (Observation Deck) via EventExecMove command.
    let cmd = StageTransitionCommand {
        dest_stage: 3,
        stage_change_mode: 3,
        is_connected_stage: false,
        observation_mode: false,
        dest_pos: [1500.0, 0.0, -2500.0],
        dest_rot_y: 0.0,
    };
    orch.request_transition(2, cmd, None);
    assert!(matches!(orch.phase, CampaignPhase::DoorTransition { .. }));

    // Step through fade-out (~1s) + connectMain.
    let (saw_loading, saw_load_room, loaded_stage) =
        drive_connect_to_completion(&mut orch, &mut sim, 0.1);
    assert!(saw_loading);
    assert!(saw_load_room);
    assert_eq!(loaded_stage, Some(3));
    assert_eq!(sim.scenario.current_room, "ob01");
    assert!(matches!(
        orch.phase,
        CampaignPhase::DramaDemo { demo_no, .. } if demo_no == u32::from(CS_OB_VIEW_NEIGHBORHOOD_DEMO_NO)
    ));

    // Connected sub-stage pair check: Wood Side Apartments 1F (6) -> 2F (7).
    let apt_cmd = StageTransitionCommand {
        dest_stage: 7,
        stage_change_mode: 7,
        is_connected_stage: false,
        observation_mode: false,
        dest_pos: [0.0, 0.0, 0.0],
        dest_rot_y: 0.0,
    };
    orch.request_transition(6, apt_cmd, None);
    let _ = drive_connect_to_completion(&mut orch, &mut sim, 0.1);
    let manifest = orch.active_manifest.as_ref().expect("manifest populated");
    assert_eq!(manifest.stage_id, 7);
    assert!(
        manifest.is_connected_stage,
        "(6, 7) must be detected as a CONNECT_STAGE_PAIRS pair"
    );
    assert!(
        !manifest.enemy_spawns.is_empty() || !manifest.room_pickups.is_empty(),
        "Wood Side Apartments 2F manifest must populate retail entities"
    );
}
