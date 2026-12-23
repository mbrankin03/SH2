//! Regression tests for `SH2-371`: Room 307 (`ap18`, Stage 9 `stg_apart_e3fe.c`) scripted camera
//! (`APART_E3FE_ROOM13_CAMERA`) surviving across `connectRoomInit` (`0x0020be10` -> `vcInitCamera`
//! `0x0019dd90`) into the 3F East hallway (`ap104`) and softlocking the camera 145 m away in void.
//!
//! Also verifies post-`sankaku1` closet walk-out clearance against retail `ap18.cld` for both
//! Vanilla (`[-21300, 0, -100950]`) and SH2:EE `ChangeClosetSpawn` (`[-21300, 0, -101525]`) spawns.

use std::path::PathBuf;

use glam::Vec3;
use sh2_assets::cld::parse_cld;
use sh2_core::campaign::{
    CampaignEffects, CampaignOrchestrator, CampaignPhase, CampaignTickInput, ConnectStep,
    RoomLoadTarget,
};
use sh2_core::collision::{CollisionConfig, CollisionWorld};
use sh2_core::config::{ActionDifficulty, OutdoorStreamingMode, RiddleDifficulty};
use sh2_core::cutscene::resolve_closet_post_cutscene_spawn;
use sh2_core::events::horror_triggers::{
    StageEventDispatcher, StageHookContext, APART_E3FE_ROOM13_CAMERA,
};
use sh2_core::events::stages_act1::act1_stage_descriptor;
use sh2_core::events::triggers::{decode_ev_pos_shape, EvPosShape};
use sh2_core::events::{CameraOverrideCommand, EventFlags, StageId};
use sh2_core::modern_camera::GameplayCameraMode;
use sh2_core::scenario::ScenarioKind;
use sh2_core::simulation::SimulationCore;

fn retail_game_root() -> Option<PathBuf> {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../Silent-Hill-2-Restless-Dreams_Win_EN_Full-Rip/Silent Hill 2");
    root.exists().then_some(root)
}

fn drive_loading_to_gameplay(orch: &mut CampaignOrchestrator, sim: &mut SimulationCore) {
    let mut effects = CampaignEffects::default();
    let input = CampaignTickInput::default();
    for _ in 0..240 {
        if matches!(
            orch.phase,
            CampaignPhase::RoomLoading { .. } | CampaignPhase::DoorTransition { .. }
        ) {
            orch.notify_room_assets_loaded();
        }
        orch.step_into(sim, &input, 1.0 / 60.0, &mut effects);
        if orch.phase == CampaignPhase::ActiveGameplay {
            return;
        }
    }
    panic!(
        "orchestrator did not reach ActiveGameplay; phase={:?}",
        orch.phase
    );
}

#[test]
fn sh2_371_apart_e3fe_dispatcher_clears_room13_cam_on_room_init_and_room_change() {
    let mut disp = StageEventDispatcher::new();
    let mut flags = EventFlags::new();
    let mut rng = sh2_core::events::Sh2Rng::new(1);
    flags.set(91, true); // post-sankaku1

    // Enter Room 0x13 (`ap18`) near the Room 307 exit door (`X < -21600, Z < -101150`).
    let ctx_room13 = StageHookContext {
        stage: StageId::ApartE3fe,
        room_id: 0x13,
        player_pos: [-22_414.0, 0.0, -101_492.0],
        player_rot_y: 0.0,
        dt: 1.0 / 60.0,
        active_sounds: [0; 4],
    };
    let out = disp.on_all_time(&ctx_room13, &mut flags, &mut rng);
    assert!(disp.apart_e3fe_cam_active);
    assert!(matches!(
        out.camera_override,
        Some(CameraOverrideCommand::Lock(_))
    ));

    // `on_room_init` for Stage 9 (`ap104` = room 0x1f) clears `apart_e3fe_cam_active`.
    disp.on_room_init(StageId::ApartE3fe, 0x1f, &mut flags, &mut rng);
    assert!(!disp.apart_e3fe_cam_active);

    // Defense-in-depth: even without `on_room_init`, ticking in room `0x1f` emits `Release`.
    let _ = disp.on_all_time(&ctx_room13, &mut flags, &mut rng);
    assert!(disp.apart_e3fe_cam_active);
    let ctx_room1f = StageHookContext {
        room_id: 0x1f,
        player_pos: [60_815.0, 0.0, 19_752.0],
        ..ctx_room13
    };
    let out_1f = disp.on_all_time(&ctx_room1f, &mut flags, &mut rng);
    assert!(!disp.apart_e3fe_cam_active);
    assert!(matches!(
        out_1f.camera_override,
        Some(CameraOverrideCommand::Release)
    ));
}

#[test]
fn sh2_371_exiting_room307_resets_script_camera_in_ap104_classic_and_ots() {
    if retail_game_root().is_none() {
        return;
    }

    for camera_mode in [
        GameplayCameraMode::ClassicPs2Rail,
        GameplayCameraMode::OverTheShoulder,
    ] {
        let mut sim = SimulationCore::new(ScenarioKind::LetterFromSilentHeaven);
        sim.set_camera_mode(camera_mode);
        let mut orch = CampaignOrchestrator::new_game(
            ScenarioKind::LetterFromSilentHeaven,
            ActionDifficulty::Normal,
            RiddleDifficulty::Normal,
            OutdoorStreamingMode::default(),
            false,
        );

        // Decode the exact Room 307 exit door trigger (`Stage 9 event_list[2]`, `ev_pos[0x0c]`):
        let stage9 = act1_stage_descriptor(9).expect("Stage 9 descriptor");
        let door_entry = stage9.event_list[2];
        let door_shape = decode_ev_pos_shape(
            stage9.ev_pos,
            door_entry.ev_pos_offset(),
            door_entry.shape_kind().expect("valid door shape"),
        )
        .expect("decode Room 307 exit door shape");
        let (door_x, door_z, door_yaw) = match door_shape {
            EvPosShape::Polyline { vertices, len, .. } if len >= 2 => {
                let p0 = vertices[0];
                let p1 = vertices[1];
                let mx = 0.5 * (p0[0] + p1[0]);
                let mz = 0.5 * (p0[1] + p1[1]);
                // Stand 200 mm inside Room 307 (`+X` side of the `-X` exit door) facing `-X`.
                (mx + 200.0, mz, -std::f32::consts::FRAC_PI_2)
            }
            other => panic!("expected Polyline shape for Room 307 exit door, got {other:?}"),
        };

        // Load Stage 9 Room 307 (`ap18`) after `sankaku1` (`flag 91 = true`, `flag 89 = false`)
        // right in front of the Room 307 exit door facing its required heading (`door_yaw`).
        sim.scenario.flags.set(91, true);
        orch.phase = CampaignPhase::RoomLoading {
            target: RoomLoadTarget {
                stage_id: 9,
                room_override: Some("ap18".to_string()),
                spawn_pos: [door_x, 0.0, door_z],
                spawn_yaw: door_yaw,
                is_connected_stage: false,
                show_loading_screen: false,
            },
            connect_step: ConnectStep::StageOverlay,
            assets_ready: true,
        };
        drive_loading_to_gameplay(&mut orch, &mut sim);
        assert_eq!(sim.scenario.current_room, "ap18");

        // Let the room-entry fade-in finish so `EventMainStandard` accepts door interaction.
        let mut effects = CampaignEffects::default();
        let input = CampaignTickInput::default();
        for _ in 0..90 {
            orch.step_into(&mut sim, &input, 1.0 / 60.0, &mut effects);
        }
        assert!(
            orch.event_camera.script_camera.is_overriding(),
            "APART_E3FE_ROOM13_CAMERA must engage near Room 307 exit door"
        );
        let locked_eye = sim.camera.curr_snapshot.eye;
        let expected_eye = Vec3::new(
            APART_E3FE_ROOM13_CAMERA.cam_pos[0],
            APART_E3FE_ROOM13_CAMERA.cam_pos[1],
            APART_E3FE_ROOM13_CAMERA.cam_pos[2],
        );
        assert!(
            (locked_eye - expected_eye).length() < 1.0,
            "expected Room 307 scripted camera eye {expected_eye:?}, got {locked_eye:?}"
        );

        // Press Action on the Room 307 exit door (`ev_pos[0x0c]` -> `ev_pos[0x00]` in `ap104`)
        // and advance `EventExecMove` through its door-open beat into `DoorTransition`.
        let action_input = CampaignTickInput {
            action_pressed: true,
            ..CampaignTickInput::default()
        };
        orch.step_into(&mut sim, &action_input, 1.0 / 60.0, &mut effects);
        for _ in 0..30 {
            if matches!(orch.phase, CampaignPhase::DoorTransition { .. }) {
                break;
            }
            orch.step_into(&mut sim, &input, 1.0 / 60.0, &mut effects);
        }
        assert!(
            matches!(orch.phase, CampaignPhase::DoorTransition { .. }),
            "pressing Action at Room 307 exit door must start DoorTransition; phase={:?}",
            orch.phase
        );

        // Complete the door transition into `ap104`.
        drive_loading_to_gameplay(&mut orch, &mut sim);
        assert_eq!(sim.scenario.current_room, "ap104");
        assert!(
            !orch.event_camera.script_camera.is_overriding(),
            "connectRoomInit (`vcInitCamera` 0x0019dd90) must clear script_camera override"
        );
        assert!(
            !orch.horror_triggers.apart_e3fe_cam_active,
            "on_room_init must clear apart_e3fe_cam_active on ap104 entry"
        );

        // Tick several frames in `ap104` and confirm camera stays inside `ap104` (NOT -21966, -101420).
        for _ in 0..10 {
            orch.step_into(&mut sim, &input, 1.0 / 60.0, &mut effects);
            sim.tick();
        }
        let eye_after = sim.camera.curr_snapshot.eye;
        assert!(
            eye_after.x > 40_000.0 && eye_after.z > 0.0,
            "ap104 PS2 camera eye must be in ap104 (X>40000, Z>0), not stuck in ap18 void: {eye_after:?}"
        );
        let active_eye = sim.active_camera_snapshot(1.0).eye;
        assert!(
            active_eye.x > 40_000.0 && active_eye.z > 0.0,
            "ap104 active camera ({camera_mode:?}) eye must be in ap104, got {active_eye:?}"
        );
    }
}

#[test]
fn sh2_371_retail_ap18_cld_closet_walk_out_clearance() {
    let Some(game_root) = retail_game_root() else {
        return;
    };
    let cld_path = game_root.join("data/bg/ap/ap18.cld");
    let bytes = std::fs::read(&cld_path).expect("read retail ap18.cld");
    let cld = parse_cld(&bytes).expect("parse retail ap18.cld");
    let world = CollisionWorld::from_cld(&cld);
    let config = CollisionConfig::default();

    // Test both Vanilla (`[-21300, 0, -100950]`) and SH2:EE (`[-21300, 0, -101525]`) spawns.
    for (label, enable_sh2ee) in [("vanilla", false), ("sh2ee", true)] {
        let (spawn, _yaw) = resolve_closet_post_cutscene_spawn(enable_sh2ee);
        let mut pos = Vec3::from_array(spawn);
        // Simulate walking +Z (out of the closet into Room 307) at ~1500 mm/s for 90 ticks (1.5s).
        for _ in 0..90 {
            let desired = pos + Vec3::new(0.0, 0.0, 25.0);
            pos = world.resolve_character_movement(pos, desired, &config);
        }
        assert!(
            pos.z > -100_500.0,
            "{label} post-sankaku1 spawn {spawn:?} failed to walk out of ap18.cld closet: stuck at {pos:?}"
        );
    }
}
