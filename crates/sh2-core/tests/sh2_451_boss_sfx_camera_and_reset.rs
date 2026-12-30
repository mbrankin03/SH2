//! Integration tests for `SH2-451`:
//! 1. Pyramid Head (`0x208`) shot impact SFX `0x3eee` (`sh2pc.exe` `FUN_005435c0`) & `ActiveEnemy::health()`
//!    for both boss stairwell (`sub_type = 6`) and non-boss roaming (`HP = 1_000_000.0`).
//! 2. Soft `.cam` road handoff cycling (`V`/`R3`) over `ap88.cam[2]` & `ru73.cam[4..5]` vs hard locks
//!    (`ScriptCameraController`, `DramaDemo`, `ThroughDoorCam`), preserving `ap30.cam[4]` (`SH2-309`).

use glam::Vec3;
use sh2_assets::formats::cam::parse_cam;
use sh2_core::ai::creatures::pyramid_head::PyramidHeadController;
use sh2_core::ai::creatures::EnemySpecies;
use sh2_core::ai::sensory::DifficultyLevel;
use sh2_core::ai::{ActiveEnemy, EnemyActor};
use sh2_core::camera::CameraSnapshot;
use sh2_core::combat::attack_list::{
    get_attack_spec, resolve_enemy_hit_sfx, WeaponGrip, SE_EDDIE_MEAT_HIT,
};
use sh2_core::combat::CombatArena;
use sh2_core::combat::CombatInputSnapshot;
use sh2_core::cutscene::CutsceneCameraSnapshot;
use sh2_core::modern_camera::{ExternalCameraHandoff, GameplayCameraMode};
use sh2_core::scenario::ScenarioKind;
use sh2_core::SimulationCore;
use std::path::PathBuf;

fn retail_bg_path(rel: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../Silent-Hill-2-Restless-Dreams_Win_EN_Full-Rip/Silent Hill 2/data/bg")
        .join(rel)
}

#[test]
fn sh2_451_active_enemy_health_returns_live_ph_hp_not_hardcoded_100() {
    let mut boss_ph = PyramidHeadController::new_with_difficulty(
        8,
        Vec3::ZERO,
        0.0,
        DifficultyLevel::Normal,
        true,
    );
    let expected_max = boss_ph.stats.max_health;
    assert_eq!(expected_max, 4000.0);
    assert_eq!(ActiveEnemy::PyramidHead(boss_ph.clone()).health(), 4000.0);

    boss_ph.stats.health = 3125.0;
    assert_eq!(ActiveEnemy::PyramidHead(boss_ph.clone()).health(), 3125.0);

    boss_ph.battle_end_complete = true;
    assert_eq!(ActiveEnemy::PyramidHead(boss_ph).health(), 0.0);

    let roaming_ph = PyramidHeadController::new_with_difficulty(
        9,
        Vec3::ZERO,
        0.0,
        DifficultyLevel::Normal,
        false,
    );
    assert_eq!(ActiveEnemy::PyramidHead(roaming_ph).health(), 1_000_000.0);
}

#[test]
fn sh2_451_boss_and_non_boss_ph_emit_hit_impacts_and_0x3eee_sfx() {
    // Verify `sh2pc.exe` `FUN_005435c0` (`0x005435c0`, `sh2pc_00540000.c:2464-2488`) mapping.
    for gun in [
        WeaponGrip::Handgun,
        WeaponGrip::Shotgun,
        WeaponGrip::HuntingRifle,
    ] {
        assert_eq!(
            resolve_enemy_hit_sfx(EnemySpecies::PyramidHead, gun, false, false, 0),
            Some((0x3eee, 1.0))
        );
    }
    assert_eq!(
        resolve_enemy_hit_sfx(
            EnemySpecies::PyramidHead,
            WeaponGrip::SteelPipe,
            false,
            false,
            0
        ),
        Some((0x3eef, 1.0))
    );
    assert_eq!(
        resolve_enemy_hit_sfx(
            EnemySpecies::PyramidHead,
            WeaponGrip::WoodenPlank,
            false,
            false,
            0
        ),
        Some((0x3ef0, 1.0))
    );
    assert_ne!(0x3eee, SE_EDDIE_MEAT_HIT);

    // Run live `CombatArena` gunshot path for BOTH boss PH (`sub_type = 6`) and non-boss PH (`sub_type = 0`).
    for (sub_type, expect_hp_drop) in [(6i16, true), (0i16, false)] {
        let mut arena = CombatArena::new();
        arena.ai.clear_enemies();
        arena.player.weapon = WeaponGrip::Handgun;
        arena.player.loaded_rounds[0] = 10;
        arena.player_position = Vec3::new(0.0, 0.0, 0.0);
        arena.player_yaw = 0.0;
        arena.ai.spawn_enemy_with_variant(
            EnemySpecies::PyramidHead,
            8,
            Vec3::new(0.0, 0.0, 1500.0),
            std::f32::consts::PI,
            sh2_core::ai::EnemySpawnVariant {
                sub_type,
                ..Default::default()
            },
        );
        let hp_before = arena.ai.enemies[0].controller.health();
        let end_before = arena.ai.enemies[0].stats().endurance;

        // Ready and fire handgun through the real CombatArena tick loop (`Raise -> Ready -> Shot`).
        arena.player.equip_weapon(WeaponGrip::Handgun);
        let ready_input = CombatInputSnapshot {
            ready_held: true,
            ..Default::default()
        };
        for _ in 0..60 {
            arena.tick_with_collision_input(ready_input, None, 1.0 / 60.0);
            if arena.player.mode == sh2_core::combat::CombatMode::Ready {
                break;
            }
        }
        assert_eq!(
            arena.player.mode,
            sh2_core::combat::CombatMode::Ready,
            "Handgun must reach Ready mode before firing"
        );
        let mut saw_impact = false;
        for tick in 0..45 {
            let input = CombatInputSnapshot {
                ready_held: true,
                action_pressed: tick == 0,
                action_held: tick == 0,
                ..Default::default()
            };
            arena.tick_with_collision_input(input, None, 1.0 / 60.0);
            if !arena.pending_player_hit_impacts.is_empty() {
                let imp = arena.pending_player_hit_impacts[0];
                assert_eq!(imp.species, EnemySpecies::PyramidHead);
                assert_eq!(imp.weapon, WeaponGrip::Handgun);
                assert!(imp.is_firearm);
                assert_eq!(
                    resolve_enemy_hit_sfx(imp.species, imp.weapon, false, imp.enemy_was_dead, tick),
                    Some((0x3eee, 1.0))
                );
                saw_impact = true;
                arena.pending_player_hit_impacts.clear();
            }
        }
        assert!(
            saw_impact,
            "Handgun shot on PH (sub_type={sub_type}) must enqueue pending_player_hit_impacts"
        );
        let hp_after = arena.ai.enemies[0].controller.health();
        let end_after = arena.ai.enemies[0].stats().endurance;
        if expect_hp_drop {
            assert!(hp_after < hp_before, "boss PH HP must drop on gunshot");
        } else {
            assert_eq!(hp_after, 1_000_000.0, "roaming PH HP stays 1_000_000.0");
            assert!(
                end_after < end_before,
                "roaming PH endurance must drain on gunshot"
            );
        }
    }

    // Event-actor PH (`sub_type = 0x0c`, Stage 7 `ap50`) must NOT emit hit impact SFX.
    let mut ev_ph = EnemyActor::new(ActiveEnemy::PyramidHead(
        PyramidHeadController::new_with_subtype(1, Vec3::ZERO, 0.0, DifficultyLevel::Normal, 0x0c),
    ));
    let handgun = get_attack_spec(1).expect("handgun attack spec");
    ev_ph.receive_hit_with_overflow_and_rng(handgun, [0.0, 1.0], DifficultyLevel::Normal, 0.5);
    assert!(!ev_ph.take_pending_player_hit());
}

#[test]
fn sh2_451_boss_soft_cam_rails_allow_mode_cycling_while_hard_locks_block() {
    // 1. `ap88.cam[2]` (`Event` + `Chase`, `flags = 0x0206`) must not force-lock modern modes.
    let ap88_path = retail_bg_path("ap/ap88.cam");
    let ru73_path = retail_bg_path("ru/ru73.cam");
    if !ap88_path.exists() || !ru73_path.exists() {
        return;
    }
    let ap88_cam =
        parse_cam(&std::fs::read(&ap88_path).expect("read ap88.cam")).expect("parse ap88");
    let mut sim = SimulationCore::new(ScenarioKind::LetterFromSilentHeaven);
    sim.camera.set_cam_file(Some(ap88_cam));
    sim.camera.set_stage_glb_crd(9);
    sim.camera.active_room_id = Some("ap88".to_string());
    sim.scenario.current_stage = 12;
    sim.scenario.current_room = "ap88".to_string();
    let ap88_pos = Vec3::new(98_650.0, -1_705.0, -98_850.0);
    sim.snap_player_transform(ap88_pos, 2.6);
    sim.reset_cameras_to_player(ap88_pos, 2.6);
    sim.tick();
    assert_eq!(sim.camera.active_road_index, Some(2));
    assert!(
        sim.camera.active_event_road_handoff().is_none(),
        "ap88.cam[2] (Chase, non-VC_RD_LIM_UP_FAR_VIEW_F) must not engage soft lock"
    );
    sim.input.press_camera_mode_cycle();
    sim.tick();
    assert_eq!(
        sim.active_camera_mode(),
        GameplayCameraMode::OverTheShoulder
    );
    sim.input.press_camera_mode_cycle();
    sim.tick();
    assert_eq!(sim.active_camera_mode(), GameplayCameraMode::FirstPerson);

    // 2. `ru73.cam[4]` (`Event` + `FixAng`, soft road) yields to `V`/`R3` override and clears on exit;
    //    `ru73.cam[5]` (`Effect` + `Chase`, non-NO_CLIP) does not force-lock.
    let ru73_cam =
        parse_cam(&std::fs::read(&ru73_path).expect("read ru73.cam")).expect("parse ru73");
    let r4_center = ru73_cam.records[4].lim_sw.center();
    let r5_center = ru73_cam.records[5].lim_sw.center();
    let r0_pos = Vec3::new(62_496.0, -16_005.0, 58_516.0);
    let r4_pos = Vec3::new(r4_center[0], -16_005.0, r4_center[2]);
    let r5_pos = Vec3::new(r5_center[0], -16_005.0, r5_center[2]);
    let mut sim_r = SimulationCore::new(ScenarioKind::LetterFromSilentHeaven);
    sim_r.camera.set_cam_file(Some(ru73_cam));
    sim_r.camera.active_room_id = Some("ru73".to_string());
    sim_r.scenario.current_stage = 48;
    sim_r.scenario.current_room = "ru73".to_string();
    sim_r.snap_player_transform(r4_pos, 0.0);
    sim_r.reset_cameras_to_player(r4_pos, 0.0);
    sim_r.tick();
    assert_eq!(sim_r.camera.active_road_index, Some(4));
    assert!(matches!(
        sim_r.modern_camera.handoff,
        ExternalCameraHandoff::ScriptedEventLocked { .. }
    ));
    assert_eq!(sim_r.modern_camera.soft_event_road_index, Some(4));
    // Pressing `V`/`R3` overrides soft `.cam` road [4] and tracks override until leaving [4].
    sim_r.input.press_camera_mode_cycle();
    sim_r.tick();
    assert_eq!(
        sim_r.active_camera_mode(),
        GameplayCameraMode::OverTheShoulder
    );
    assert_eq!(sim_r.modern_camera.overridden_event_road_index, Some(4));
    assert!(matches!(
        sim_r.modern_camera.handoff,
        ExternalCameraHandoff::GameplayActive
    ));
    // Leaving road [4] onto normal road [0] clears the override cleanly.
    sim_r.snap_player_transform(r0_pos, 0.0);
    sim_r.tick();
    assert_eq!(sim_r.modern_camera.overridden_event_road_index, None);
    // Stepping into `ru73.cam[5]` (`Effect` + `Chase`, non-NO_CLIP) stays in OTS.
    sim_r.snap_player_transform(r5_pos, 0.0);
    sim_r.tick();
    assert_eq!(sim_r.camera.active_road_index, Some(5));
    assert_eq!(
        sim_r.active_camera_mode(),
        GameplayCameraMode::OverTheShoulder
    );
    assert!(sim_r.camera.active_event_road_handoff().is_none());

    // 3. Hard locks ALWAYS block `V`/`R3` cycling.
    let mut hard_sim = SimulationCore::new(ScenarioKind::LetterFromSilentHeaven);
    // 3a. `ScriptCameraController` hard lock (`soft_event_road_index == None`)
    hard_sim.sync_scripted_event_camera(Some((CameraSnapshot::default(), true)), false);
    assert_eq!(hard_sim.modern_camera.soft_event_road_index, None);
    hard_sim.input.press_camera_mode_cycle();
    hard_sim.tick();
    assert_eq!(
        hard_sim.active_camera_mode(),
        GameplayCameraMode::ClassicPs2Rail
    );

    // 3b. `.dds` cutscene lock
    hard_sim.modern_camera.handoff = ExternalCameraHandoff::CutsceneLocked {
        current: CutsceneCameraSnapshot {
            eye: Vec3::ZERO,
            interest: Vec3::Z,
            roll_radians: 0.0,
            plane: 448.0,
            fov_y_radians: std::f32::consts::FRAC_PI_4,
            is_hard_cut: true,
        },
    };
    assert_eq!(
        hard_sim.modern_camera.cycle_mode_r3(
            &CameraSnapshot::default(),
            hard_sim.scenario.character,
            Vec3::ZERO,
            0.0,
        ),
        GameplayCameraMode::ClassicPs2Rail
    );

    // 3c. `ThroughDoorCam` hard lock
    let mut door_sim = SimulationCore::new(ScenarioKind::LetterFromSilentHeaven);
    door_sim
        .camera
        .activate_through_door(Vec3::ZERO, 0.0, false);
    assert!(door_sim.camera.is_through_door_active());
    door_sim.input.press_camera_mode_cycle();
    let _ = door_sim.modern_camera.active_mode;
    door_sim.tick();
    assert_eq!(
        door_sim.active_camera_mode(),
        GameplayCameraMode::ClassicPs2Rail
    );
}

#[test]
fn sh2_491_r3_on_soft_event_road_entry_tick_overrides_immediately_without_locking() {
    let ru73_path = retail_bg_path("ru/ru73.cam");
    if !ru73_path.exists() {
        return;
    }

    let ru73_cam =
        parse_cam(&std::fs::read(&ru73_path).expect("read ru73.cam")).expect("parse ru73");
    let r4_center = ru73_cam.records[4].lim_sw.center();
    let r0_pos = Vec3::new(62_496.0, -16_005.0, 58_516.0);
    let r4_pos = Vec3::new(r4_center[0], -16_005.0, r4_center[2]);

    // Tick N: player is on normal road [0] in OverTheShoulder (not in soft event road [4]).
    let mut sim = SimulationCore::new(ScenarioKind::LetterFromSilentHeaven);
    sim.camera.set_cam_file(Some(ru73_cam));
    sim.camera.active_room_id = Some("ru73".to_string());
    sim.scenario.current_stage = 48;
    sim.scenario.current_room = "ru73".to_string();
    sim.snap_player_transform(r0_pos, 0.0);
    sim.reset_cameras_to_player(r0_pos, 0.0);
    sim.set_camera_mode(GameplayCameraMode::OverTheShoulder);
    sim.tick();
    assert_eq!(sim.camera.active_road_index, Some(0));
    assert_eq!(sim.modern_camera.soft_event_road_index, None);
    assert_eq!(sim.modern_camera.overridden_event_road_index, None);

    // Tick N+1: player enters soft event road [4] and presses `R3`/`V` on the exact same tick.
    sim.snap_player_transform(r4_pos, 0.0);
    sim.input.press_camera_mode_cycle();
    sim.tick();

    assert_eq!(sim.camera.active_road_index, Some(4));
    assert_eq!(sim.active_camera_mode(), GameplayCameraMode::FirstPerson);
    assert_eq!(sim.modern_camera.overridden_event_road_index, Some(4));
    assert!(matches!(
        sim.modern_camera.handoff,
        ExternalCameraHandoff::GameplayActive
    ));
}
