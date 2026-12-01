//! Integration & 1:1 parity tests for `SH2-212`:
//! - Non-standard camera modes (`OverTheShoulder` / `FirstPerson`) must unconditionally yield to
//!   all in-game scripted cutscenes (`vcSetEventCamParamRefView` `0x0019db10` / `0x0051d280` and
//!   `.dds` `DramaDemo` `0x004a2110`), preserve event trigger evaluation regardless of active
//!   camera mode, and cleanly restore the player's selected camera mode on cutscene exit.
//! - Stage 5 (`stg_town_east.c`) Town East `cb05` blood-trail / Lying Figure sighting cutscene
//!   (`ev_prog[3]` `sh2pc.exe` `0x0059d320`, `Event_List[2]` `flag 39`, `machi.dds` `demo_no = 42`)
//!   must trigger at `(3788.4, 0.0, -39740.4)` and play end-to-end 1:1 across Classic PS2 Rail,
//!   Over-the-Shoulder, and First-Person modes.

use glam::Vec3;
use sh2_assets::parse_demo_dds;
use sh2_core::ai::creatures::EnemySpecies;
use sh2_core::ai::{ActiveEnemy, AiSubsystem};
use sh2_core::campaign::{
    CampaignOrchestrator, CampaignPhase, CampaignTickInput, ScriptedEnemyDespawn,
    ScriptedEnemySpawn,
};
use sh2_core::config::OutdoorStreamingMode;
use sh2_core::cutscene::{find_drama_demo_by_id, find_drama_demo_by_no, DramaDemoPlayer};
use sh2_core::events::{
    STG5_BLOOD_TRAIL_CAM_EYE, STG5_BLOOD_TRAIL_CAM_WATCH, STG5_BLOOD_TRAIL_DEMO_NO,
    STG5_BLOOD_TRAIL_POST_PLAYER_POS, STG5_BLOOD_TRAIL_POST_PLAYER_YAW, STG5_BLOOD_TRAIL_SCU_ID,
    STG5_BLOOD_TRAIL_SCU_KIND, STG5_BLOOD_TRAIL_SCU_POS, STG5_BLOOD_TRAIL_SCU_SUBTYPE,
    STG5_BLOOD_TRAIL_SCU_YAW, STG5_BLOOD_TRAIL_START_PLAYER_POS, STG5_BLOOD_TRAIL_START_PLAYER_YAW,
    STG5_BLOOD_TRAIL_WALK_TARGET_POS, STG5_FIRST_SCU_ID, STG5_FIRST_SCU_KIND,
    STG5_FIRST_SCU_SPAWN_POS, STG5_FIRST_SCU_SPAWN_YAW, STG5_FIRST_SCU_SUBTYPE,
    STG5_FLAG_BLOOD_TRAIL_SEEN, STG5_MSG_BLOOD_MARKS, STG5_MSG_THAT_SHADOW,
};
use sh2_core::modern_camera::{
    ExternalCameraHandoff, GameplayCameraMode, PlayerMeshVisibility, FIRST_PERSON_NEAR_CLIP_UNITS,
    STANDARD_NEAR_CLIP_UNITS,
};
use sh2_core::scenario::ScenarioKind;
use sh2_core::simulation::SimulationCore;

const DT_60HZ: f32 = 1.0 / 60.0;

fn retail_root() -> String {
    format!(
        "{}/../../Silent-Hill-2-Restless-Dreams_Win_EN_Full-Rip/Silent Hill 2",
        env!("CARGO_MANIFEST_DIR")
    )
}

/// Initializes a Stage 5 (`stg_town_east.c`, `cb05`) campaign session at the exact Jira SH2-212
/// reproduction coordinates `(3788.4, 0.0, -39740.4)` with the requested gameplay camera mode.
fn setup_stage5_cb05_campaign(
    camera_mode: GameplayCameraMode,
) -> (CampaignOrchestrator, SimulationCore) {
    let mut sim = SimulationCore::new(ScenarioKind::LetterFromSilentHeaven);
    let spawn = [3788.4_f32, 0.0, -39_740.4];
    let mut orch = CampaignOrchestrator::from_saved_stage(
        5,
        Some("cb05".to_string()),
        spawn,
        -std::f32::consts::FRAC_PI_2,
        OutdoorStreamingMode::default(),
        false,
    );
    let inp = CampaignTickInput::default();
    for _ in 0..24 {
        let eff = orch.step(&mut sim, &inp, DT_60HZ);
        if eff.load_room.is_some() {
            orch.notify_room_assets_loaded();
        }
        if matches!(orch.phase, CampaignPhase::ActiveGameplay) {
            break;
        }
    }
    assert!(
        matches!(orch.phase, CampaignPhase::ActiveGameplay),
        "Stage 5 cb05 must reach ActiveGameplay"
    );
    sim.modern_camera.active_mode = camera_mode;
    sim.reset_cameras_to_player(Vec3::from_array(spawn), -std::f32::consts::FRAC_PI_2);
    (orch, sim)
}

#[test]
fn test_sh2_212_stage5_cb05_blood_trail_cutscene_plays_end_to_end_in_all_camera_modes() {
    let machi_info = find_drama_demo_by_no(STG5_BLOOD_TRAIL_DEMO_NO as u16)
        .expect("machi.dds (demo_no = 42) must be registered in DRAMA_DEMO_CATALOG");
    assert_eq!(machi_info.id, "machi");
    assert_eq!(machi_info.dds_path, "data/demo/machi/machi.dds");
    assert_eq!(find_drama_demo_by_id("machi").map(|d| d.demo_no), Some(42));

    let machi_dds_path = format!("{}/{}", retail_root(), machi_info.dds_path);
    let retail_dds = if std::path::Path::new(&machi_dds_path).exists() {
        Some(parse_demo_dds(&std::fs::read(&machi_dds_path).expect("read machi.dds")).expect("dds"))
    } else {
        None
    };

    for mode in [
        GameplayCameraMode::ClassicPs2Rail,
        GameplayCameraMode::OverTheShoulder,
        GameplayCameraMode::FirstPerson,
    ] {
        let (mut orch, mut sim) = setup_stage5_cb05_campaign(mode);
        assert_eq!(sim.active_camera_mode(), mode);
        assert!(!sim.scenario.flags.get(STG5_FLAG_BLOOD_TRAIL_SEEN));

        let inp = CampaignTickInput::default();

        // Tick 1: `Event_List[2]` (`flag 39`) triggers Stage 5 `ev_prog[3]` (`0x0059d320`).
        let _ = orch.step(&mut sim, &inp, DT_60HZ);
        assert!(
            sim.scenario.prog_runner.is_running(),
            "{mode:?}: Event_List[2] at (3788.4, 0, -39740.4) must trigger ev_prog[3]"
        );

        // Tick 2: Step `0x00 -> 0x1b` snaps James to `0x008e6b80`, locks scripted camera `0x0051d280`,
        // and begins `PlayerEventMove` to `0x008e6b90`.
        let _ = orch.step(&mut sim, &inp, DT_60HZ);
        assert!(orch.player_locked);
        assert!(orch.event_camera.script_camera.is_overriding());
        assert!(matches!(
            sim.modern_camera.handoff,
            ExternalCameraHandoff::ScriptedEventLocked { .. }
        ));
        assert_eq!(sim.player_mesh_visibility(), PlayerMeshVisibility::FullBody);
        assert!((sim.active_near_clip(1.0) - STANDARD_NEAR_CLIP_UNITS).abs() < 1e-4);

        let expected_eye = Vec3::from_array(STG5_BLOOD_TRAIL_CAM_EYE);
        let expected_watch = Vec3::from_array(STG5_BLOOD_TRAIL_CAM_WATCH);
        let cam_snap = sim.active_camera_snapshot(1.0);
        assert!(
            (cam_snap.eye - expected_eye).length() < 1.0,
            "{mode:?}: scripted camera eye must match 0x008e6b24 ({expected_eye:?}), got {:?}",
            cam_snap.eye
        );
        assert!(
            (cam_snap.target - expected_watch).length() < 1.0,
            "{mode:?}: scripted camera watch must match 0x008e6b34 ({expected_watch:?}), got {:?}",
            cam_snap.target
        );
        // James started near `0x008e6b80` and began walking toward `0x008e6b90`.
        assert!(
            (sim.scenario.player_position.x - STG5_BLOOD_TRAIL_START_PLAYER_POS[0]).abs() < 100.0,
            "{mode:?}: James must start at 0x008e6b80"
        );
        assert!(
            (sim.scenario.player_yaw - STG5_BLOOD_TRAIL_START_PLAYER_YAW).abs() < 0.25,
            "{mode:?}: James must face -PI/2 along the street"
        );

        // Advance through `PlayerEventMove` (`step 0x1b`) and `msg[28]` (*"Are these marks... blood?!"*,
        // `step 0x1e`, `2.3s`) until `machi.dds` (`demo_no = 42`) is launched.
        let mut saw_blood_msg = false;
        let mut launched_machi = false;
        for _ in 0..600 {
            let eff = orch.step(&mut sim, &inp, DT_60HZ);
            if eff.stage_message == Some(STG5_MSG_BLOOD_MARKS as u16) {
                saw_blood_msg = true;
                // Camera must still be locked to the scripted shot during `msg[28]`.
                assert!(
                    (sim.active_camera_eye(1.0) - expected_eye).length() < 1.0,
                    "{mode:?}: scripted camera must remain active during msg[28]"
                );
            }
            if let Some(demo) = eff.start_drama_demo {
                assert_eq!(demo.demo_no, STG5_BLOOD_TRAIL_DEMO_NO);
                assert_eq!(demo.demo_id, Some("machi"));
                // `sh2pc.exe` `0x0059d4ab..0x0059d4e3`: step `0x1e` spawns the transient Lying
                // Figure (`kind=0x200, id=0, pos=[2125.0, 0.0, -32300.0], yaw=0.0, sub_type=0x11`).
                assert_eq!(
                    eff.scripted_enemy_spawns,
                    vec![ScriptedEnemySpawn {
                        kind: STG5_BLOOD_TRAIL_SCU_KIND,
                        id: STG5_BLOOD_TRAIL_SCU_ID,
                        position_mm: STG5_BLOOD_TRAIL_SCU_POS,
                        yaw_rad: STG5_BLOOD_TRAIL_SCU_YAW,
                        sub_type: STG5_BLOOD_TRAIL_SCU_SUBTYPE,
                    }],
                    "{mode:?}: step 0x1e must emit transient Lying Figure spawn (0x0059d4e3)"
                );
                launched_machi = true;
                break;
            }
        }
        assert!(
            saw_blood_msg,
            "{mode:?}: must display msg[28] before machi.dds"
        );
        assert!(
            launched_machi,
            "{mode:?}: ev_prog[3] must launch machi.dds (demo_no = 42)"
        );
        assert!(
            (sim.scenario.player_position - Vec3::from_array(STG5_BLOOD_TRAIL_WALK_TARGET_POS))
                .length()
                < 50.0,
            "{mode:?}: James must arrive at PlayerEventMove target 0x008e6b90"
        );
        assert!(matches!(
            orch.phase,
            CampaignPhase::DramaDemo {
                demo_no: STG5_BLOOD_TRAIL_DEMO_NO,
                ..
            }
        ));

        // If retail `machi.dds` is on disk, verify `DramaDemoPlayer` overrides modern camera too.
        if let Some(ref dds) = retail_dds {
            let mut player = DramaDemoPlayer::new(*machi_info, dds.clone(), false);
            player.tick(DT_60HZ, false);
            sim.sync_cutscene_handoff(Some(&player));
            assert_eq!(sim.player_mesh_visibility(), PlayerMeshVisibility::FullBody);
            assert!(
                sim.modern_camera.handoff.locks_camera_controls(),
                "{mode:?}: machi.dds must lock modern camera controls"
            );
        }

        // Complete `machi.dds` -> Step `0x1f -> 0x20` (*"That shadow just now..."*, `msg[29]`, `2.0s`)
        // -> Step `0x0d` sets `flag(39)` and restores the user's selected camera mode!
        let done_demo_inp = CampaignTickInput {
            drama_demo_finished: true,
            ..Default::default()
        };
        let _ = orch.step(&mut sim, &done_demo_inp, DT_60HZ);
        assert!(matches!(orch.phase, CampaignPhase::ActiveGameplay));

        let mut saw_shadow_msg = false;
        let mut saw_scu_despawn = false;
        for _ in 0..200 {
            let eff = orch.step(&mut sim, &inp, DT_60HZ);
            if eff.stage_message == Some(STG5_MSG_THAT_SHADOW as u16) {
                saw_shadow_msg = true;
            }
            if eff.scripted_enemy_despawns.contains(&ScriptedEnemyDespawn {
                kind: STG5_BLOOD_TRAIL_SCU_KIND,
                id: STG5_BLOOD_TRAIL_SCU_ID,
            }) {
                saw_scu_despawn = true;
            }
            if sim.scenario.flags.get(STG5_FLAG_BLOOD_TRAIL_SEEN) {
                break;
            }
        }
        assert!(
            saw_shadow_msg,
            "{mode:?}: must display msg[29] ('That shadow just now...') after machi.dds"
        );
        assert!(
            saw_scu_despawn,
            "{mode:?}: step 0x0d must emit transient Lying Figure despawn FUN_0053a700(0, 0x200, 0)"
        );
        assert!(
            sim.scenario.flags.get(STG5_FLAG_BLOOD_TRAIL_SEEN),
            "{mode:?}: ev_prog[3] completion must set flag(39)"
        );
        assert!(!orch.player_locked);
        assert!(!orch.event_camera.script_camera.is_overriding());
        assert_eq!(
            sim.active_camera_mode(),
            mode,
            "User's selected camera mode ({mode:?}) must be cleanly restored after cutscene"
        );
        assert!(matches!(
            sim.modern_camera.handoff,
            ExternalCameraHandoff::GameplayActive
        ));
        assert!(
            (sim.scenario.player_position - Vec3::from_array(STG5_BLOOD_TRAIL_POST_PLAYER_POS))
                .length()
                < 1e-2
        );
        assert!((sim.scenario.player_yaw - STG5_BLOOD_TRAIL_POST_PLAYER_YAW).abs() < 1e-4);

        if mode == GameplayCameraMode::FirstPerson {
            assert_eq!(
                sim.player_mesh_visibility(),
                PlayerMeshVisibility::HideHeadOnly
            );
            assert!((sim.active_near_clip(1.0) - FIRST_PERSON_NEAR_CLIP_UNITS).abs() < 1e-4);
        }
    }
}

#[test]
fn test_sh2_212_skipping_machi_drama_demo_cleanly_finishes_ev_prog3_and_restores_fps() {
    let (mut orch, mut sim) = setup_stage5_cb05_campaign(GameplayCameraMode::FirstPerson);
    let inp = CampaignTickInput::default();

    // Advance until `machi.dds` DramaDemo begins.
    for _ in 0..600 {
        let _ = orch.step(&mut sim, &inp, DT_60HZ);
        if matches!(orch.phase, CampaignPhase::DramaDemo { .. }) {
            break;
        }
    }
    assert!(matches!(
        orch.phase,
        CampaignPhase::DramaDemo {
            demo_no: STG5_BLOOD_TRAIL_DEMO_NO,
            ..
        }
    ));

    // Skip `machi.dds` with Cancel (`sh2pc.exe` `0x0059d52b -> step 0x0d`).
    let skip_inp = CampaignTickInput {
        cancel_pressed: true,
        ..Default::default()
    };
    let eff = orch.step(&mut sim, &skip_inp, DT_60HZ);
    assert!(matches!(orch.phase, CampaignPhase::ActiveGameplay));
    assert!(eff.allow_gameplay_sim);
    assert_eq!(
        eff.scripted_enemy_despawns,
        vec![ScriptedEnemyDespawn {
            kind: STG5_BLOOD_TRAIL_SCU_KIND,
            id: STG5_BLOOD_TRAIL_SCU_ID,
        }],
        "Skipping machi.dds must execute step 0x0d despawn FUN_0053a700(0, 0x200, 0)"
    );
    assert!(!orch.player_locked);
    assert!(!sim.scenario.prog_runner.is_running());
    assert!(sim.scenario.flags.get(STG5_FLAG_BLOOD_TRAIL_SEEN));
    assert_eq!(sim.active_camera_mode(), GameplayCameraMode::FirstPerson);
    assert!(matches!(
        sim.modern_camera.handoff,
        ExternalCameraHandoff::GameplayActive
    ));
    assert!(
        (sim.scenario.player_position - Vec3::from_array(STG5_BLOOD_TRAIL_POST_PLAYER_POS))
            .length()
            < 1e-2
    );
}

#[test]
fn test_sh2_212_transient_lying_figure_spawn_and_despawn_in_ai_subsystem() {
    let mut ai = AiSubsystem::default();

    // Seed an unrelated Stage 5 Lying Figure (`id=4`, Vachss Rd tunnel) to verify despawn targets
    // only `(kind=0x200, id=0)` (`shCharacter_Manage_Delete(0, 0x200, 0)` `0x001c6610` / `0x0053a700`).
    ai.apply_scripted_enemy_spawn(&ScriptedEnemySpawn {
        kind: STG5_FIRST_SCU_KIND,
        id: STG5_FIRST_SCU_ID,
        position_mm: STG5_FIRST_SCU_SPAWN_POS,
        yaw_rad: STG5_FIRST_SCU_SPAWN_YAW,
        sub_type: STG5_FIRST_SCU_SUBTYPE,
    });

    // Spawn the transient `ev_prog[3]` step `0x1e` Lying Figure (`0x0059d4e3`).
    ai.apply_scripted_enemy_spawn(&ScriptedEnemySpawn {
        kind: STG5_BLOOD_TRAIL_SCU_KIND,
        id: STG5_BLOOD_TRAIL_SCU_ID,
        position_mm: STG5_BLOOD_TRAIL_SCU_POS,
        yaw_rad: STG5_BLOOD_TRAIL_SCU_YAW,
        sub_type: STG5_BLOOD_TRAIL_SCU_SUBTYPE,
    });
    assert_eq!(ai.enemies.len(), 2);

    let transient = ai
        .enemies
        .iter()
        .find(|e| e.species() == EnemySpecies::LyingFigure && e.id() == 0)
        .expect("transient Lying Figure (id=0) must be spawned");
    assert_eq!(transient.sub_type, STG5_BLOOD_TRAIL_SCU_SUBTYPE as u8);
    assert!(
        (transient.position() - Vec3::from_array(STG5_BLOOD_TRAIL_SCU_POS)).length() < 1e-3,
        "transient Lying Figure position must match 0x008e6bb0 [2125.0, 0.0, -32300.0]"
    );
    match &transient.controller {
        ActiveEnemy::LyingFigure(scu) => {
            assert!(
                scu.is_event_actor,
                "sub_type=0x11 must initialize as passive enSCUCtrlEvent actor (en_scu.c:160)"
            );
            assert!((scu.yaw - STG5_BLOOD_TRAIL_SCU_YAW).abs() < 1e-6);
        }
        other => panic!("expected LyingFigure controller, got {other:?}"),
    }

    // Despawn at step `0x0d` (`0x0059d69b`: `FUN_0053a700(0, 0x200, 0)`).
    ai.apply_scripted_enemy_despawn(&ScriptedEnemyDespawn {
        kind: STG5_BLOOD_TRAIL_SCU_KIND,
        id: STG5_BLOOD_TRAIL_SCU_ID,
    });
    assert_eq!(ai.enemies.len(), 1);
    assert_eq!(ai.enemies[0].id(), STG5_FIRST_SCU_ID as u32);
}
