//! End-to-end 1:1 parity tests for `SH2-214`: Stage 5 (`stg_town_east.c`, `cb54`) Vachss Road
//! tunnel first-encounter sequence (`ev_prog[5..=7]`, Wooden Plank + Radio grant & auto-equip,
//! First Lying Figure spawn & defeat -> `flag(41)` -> `saisho_d` -> barrier clear -> `saisho`).
//!
//! Ground truth:
//! - `sh2pc.exe` `ev_prog[5]` (`0x0059d850`), `ev_prog[6]` (`0x0059da00`), `ev_prog[7]` (`0x0059db70`)
//! - `sh2pc.exe` `Event_List` (`0x008e3ee8`), `Enemy_List` (`0x008e6298`)
//! - `SLUS_202.28` `en_scu.c` (`enSCUInit` `0x001603b0`, `enSCUCtrlDamage` `0x00162bf0`)
//! - `SLUS_202.28` `Event/chara_admin.c` (`CharaAdminEnemyEntryCondition` `0x001cc8b0`)

use glam::Vec3;
use sh2_core::ai::creatures::EnemySpecies;
use sh2_core::ai::sensory::DifficultyLevel;
use sh2_core::ai::{ActiveEnemy, AiSubsystem};
use sh2_core::campaign::{CampaignOrchestrator, CampaignPhase, CampaignTickInput};
use sh2_core::combat::attack_list::{ATK_PLANK_LIGHT, ATK_STOMPS};
use sh2_core::combat::WeaponGrip;
use sh2_core::config::OutdoorStreamingMode;
use sh2_core::cutscene::find_drama_demo_by_no;
use sh2_core::events::{
    EventFlags, STG5_FIRST_BATTLE_AFTER_DEMO_NO, STG5_FIRST_BATTLE_AFTER_POST_PLAYER_POS,
    STG5_FIRST_BATTLE_DEMO_NO, STG5_FIRST_BATTLE_EXIT_DEMO_NO,
    STG5_FIRST_BATTLE_EXIT_POST_PLAYER_POS, STG5_FIRST_BATTLE_EXIT_POST_PLAYER_YAW,
    STG5_FIRST_BATTLE_POST_PLAYER_POS, STG5_FIRST_SCU_ID, STG5_FIRST_SCU_KIND,
    STG5_FIRST_SCU_SPAWN_POS, STG5_FIRST_SCU_SPAWN_YAW, STG5_FIRST_SCU_SUBTYPE,
    STG5_FLAG_FIRST_BATTLE_ACTIVE, STG5_FLAG_FIRST_BATTLE_AFTER_DONE,
    STG5_FLAG_FIRST_BATTLE_STARTED, STG5_FLAG_FIRST_SCU_DEFEATED, STG5_FLAG_TUNNEL_EXIT_DONE,
    STG5_ITEM_RADIO, STG5_ITEM_WOODEN_PLANK,
};
use sh2_core::scenario::ScenarioKind;
use sh2_core::simulation::SimulationCore;

/// Drives `CampaignOrchestrator` until it reaches `CampaignPhase::ActiveGameplay`, acknowledging
/// any `load_room` manifest.
fn boot_stage5_cb54() -> (
    SimulationCore,
    CampaignOrchestrator,
    sh2_core::campaign::RoomLoadManifest,
) {
    let mut sim = SimulationCore::new(ScenarioKind::LetterFromSilentHeaven);
    let mut orch = CampaignOrchestrator::from_saved_stage(
        5,
        Some("cb54".to_string()),
        [47_495.0, 0.0, 48_615.0],
        0.0,
        OutdoorStreamingMode::default(),
        false,
    );
    let mut loaded_manifest = None;
    for _ in 0..32 {
        let eff = orch.step(&mut sim, &CampaignTickInput::default(), 1.0 / 60.0);
        if let Some(m) = eff.load_room {
            loaded_manifest = Some(m);
            orch.notify_room_assets_loaded();
        }
        if matches!(orch.phase, CampaignPhase::ActiveGameplay) {
            break;
        }
    }
    assert!(
        matches!(orch.phase, CampaignPhase::ActiveGameplay),
        "expected ActiveGameplay after Stage 5 cb54 boot, got {:?}",
        orch.phase
    );
    (
        sim,
        orch,
        loaded_manifest.expect("Stage 5 RoomLoadManifest"),
    )
}

#[test]
fn sh2_214_drama_demo_catalog_maps_saisho_trilogy_1to1() {
    let d6 = find_drama_demo_by_no(STG5_FIRST_BATTLE_DEMO_NO as u16).expect("demo_no 6");
    assert_eq!(d6.dds_path, "data/demo/saisho/saisho_c.dds");
    assert_eq!(d6.stream_no, 60110);
    assert_eq!(d6.stream_start, 14);

    let d7 = find_drama_demo_by_no(STG5_FIRST_BATTLE_AFTER_DEMO_NO as u16).expect("demo_no 7");
    assert_eq!(d7.dds_path, "data/demo/saisho/saisho_d.dds");
    assert_eq!(d7.stream_no, 60111);
    assert_eq!(d7.msg_start, 8);
    assert_eq!(d7.subtitle_windows.len(), 2);

    let d8 = find_drama_demo_by_no(STG5_FIRST_BATTLE_EXIT_DEMO_NO as u16).expect("demo_no 8");
    assert_eq!(d8.dds_path, "data/demo/saisho/saisho.dds");
    assert_eq!(d8.stream_no, 60112);
    assert_eq!(d8.stream_start, 12);
    assert_eq!(d8.msg_start, 10);
    assert_eq!(d8.subtitle_windows.len(), 8);
}

#[test]
fn sh2_214_stage5_vachss_tunnel_full_encounter_and_barrier_clear() {
    let (mut sim, mut orch, manifest) = boot_stage5_cb54();
    let mut ai = AiSubsystem::default();
    ai.is_outdoor = manifest.is_outdoor;
    ai.spawn_from_manifest_with_flags(
        &manifest.enemy_spawns,
        DifficultyLevel::Normal,
        manifest.stage_id,
        &sim.scenario.flags,
    );

    // 1. Before `ev_prog[5]`: only the passive pre-cutscene Lying Figure (`id=4, sub_type=0x0f`)
    //    spawns; the 91 daytime/night street enemies are gated by `CharaAdminEnemyEntryCondition`.
    assert_eq!(
        ai.enemies.len(),
        1,
        "only the pre-cutscene tunnel Lying Figure should spawn before flag(43)"
    );
    assert_eq!(ai.enemies[0].id(), STG5_FIRST_SCU_ID as u32);
    assert_eq!(ai.enemies[0].sub_type, 0x0f);
    match &ai.enemies[0].controller {
        ActiveEnemy::LyingFigure(scu) => {
            assert!(scu.is_event_actor);
            assert!(!scu.is_first_tunnel_scu);
            assert!((scu.stats.health - 1.0).abs() < 1e-4);
        }
        other => panic!("expected LyingFigure, got {other:?}"),
    }

    // 2. Interact with the Vachss Rd tunnel entry shutter (`Event_List[21]`, `ev_pos 0x108`):
    //    position James 300 mm south of the shutter polyline facing `+Z` (`yaw = 0.0`), then press Action
    //    -> triggers `Event_List[21]` -> `ev_prog[5]` (`0x0059d850`) -> `DramaDemo` `demo_no = 6` (`saisho_c.dds`).
    let stg5 = sh2_core::events::act1_stage_descriptor(5).expect("Stage 5 descriptor");
    let entry_21 = stg5.event_list[21];
    let shape_21 = sh2_core::events::decode_ev_pos_shape(
        stg5.ev_pos,
        entry_21.ev_pos_offset() as usize,
        entry_21.shape_kind().expect("Event_List[21] shape_kind"),
    )
    .expect("Event_List[21] ev_pos 0x108 shape");
    let (shutter_in_x, shutter_in_z) = match shape_21 {
        sh2_core::events::EvPosShape::Polyline { vertices, len, .. } if len >= 2 => (
            0.5 * (vertices[0][0] + vertices[1][0]),
            0.5 * (vertices[0][1] + vertices[1][1]),
        ),
        other => panic!("unexpected shape for Event_List[21]: {other:?}"),
    };
    sim.snap_player_transform(Vec3::new(shutter_in_x, 0.0, shutter_in_z - 300.0), 0.0);
    let _ = orch.step(
        &mut sim,
        &CampaignTickInput {
            action_pressed: true,
            ..Default::default()
        },
        1.0 / 60.0,
    );
    // Second tick runs `StageProgramRunner` for `ev_prog[5]` and transitions to `DramaDemo { demo_no: 6 }`.
    let demo6_eff = orch.step(&mut sim, &CampaignTickInput::default(), 1.0 / 60.0);
    assert!(
        matches!(
            orch.phase,
            CampaignPhase::DramaDemo {
                demo_no: STG5_FIRST_BATTLE_DEMO_NO,
                ..
            }
        ),
        "expected DramaDemo 6 (saisho_c), got {:?}",
        orch.phase
    );
    assert_eq!(
        demo6_eff.start_drama_demo.as_ref().map(|d| d.demo_no),
        Some(STG5_FIRST_BATTLE_DEMO_NO)
    );

    // 3. Complete `demo_no = 6` (`saisho_c.dds`):
    //    - Wooden Plank (`0x0d`) and Pocket Radio (`0x13`) granted
    //    - Radio turned on, Wooden Plank auto-equipped
    //    - James warped to `STG5_FIRST_BATTLE_POST_PLAYER_POS`
    //    - `flag(40)` and `flag(518)` set
    //    - Hostile First Lying Figure (`id=4, sub_type=0x10`) emitted via `scripted_enemy_spawns`
    let post_demo6 = orch.step(
        &mut sim,
        &CampaignTickInput {
            drama_demo_finished: true,
            ..Default::default()
        },
        1.0 / 60.0,
    );
    assert!(matches!(orch.phase, CampaignPhase::ActiveGameplay));
    assert!(sim.scenario.inventory_mgr.has_item(STG5_ITEM_WOODEN_PLANK));
    assert!(sim.scenario.inventory_mgr.has_item(STG5_ITEM_RADIO));
    assert!(sim.scenario.radio_on);
    assert_eq!(post_demo6.equip_weapon, Some(WeaponGrip::WoodenPlank));
    assert!(sim.scenario.flags.get(STG5_FLAG_FIRST_BATTLE_STARTED));
    assert!(sim.scenario.flags.get(STG5_FLAG_FIRST_BATTLE_ACTIVE));
    assert!(
        (sim.scenario.player_position - Vec3::from_array(STG5_FIRST_BATTLE_POST_PLAYER_POS))
            .length()
            < 1.0
    );
    assert_eq!(post_demo6.scripted_enemy_spawns.len(), 1);
    let scu_spawn = post_demo6.scripted_enemy_spawns[0];
    assert_eq!(scu_spawn.kind, STG5_FIRST_SCU_KIND);
    assert_eq!(scu_spawn.id, STG5_FIRST_SCU_ID);
    assert_eq!(scu_spawn.sub_type, STG5_FIRST_SCU_SUBTYPE);
    assert_eq!(scu_spawn.position_mm, STG5_FIRST_SCU_SPAWN_POS);
    assert!((scu_spawn.yaw_rad - STG5_FIRST_SCU_SPAWN_YAW).abs() < 1e-6);

    ai.apply_scripted_enemy_spawn(&scu_spawn);
    assert_eq!(ai.enemies.len(), 1);
    assert_eq!(ai.enemies[0].species(), EnemySpecies::LyingFigure);
    assert_eq!(ai.enemies[0].sub_type, STG5_FIRST_SCU_SUBTYPE as u8);
    match &ai.enemies[0].controller {
        ActiveEnemy::LyingFigure(scu) => {
            assert!(!scu.is_event_actor);
            assert!(scu.is_first_tunnel_scu);
            // Normal difficulty SCU HP is 700.0 * 0.8 = 560.0 (`enSCUInit` case `0x10`).
            assert!((scu.stats.max_health - 560.0).abs() < 1e-2);
        }
        other => panic!("expected LyingFigure, got {other:?}"),
    }

    // 4. While the First Lying Figure is alive (`!flag(42)`), interacting with the exit shutter
    //    (`Event_List[24]`, `ev_pos 0xfc`, `LinePosX` at `z = 49000`) triggers message `6`
    //    ("It's dangerous to turn my back on this monster.").
    let entry_24 = stg5.event_list[24];
    let shape_24 = sh2_core::events::decode_ev_pos_shape(
        stg5.ev_pos,
        entry_24.ev_pos_offset() as usize,
        entry_24.shape_kind().expect("Event_List[24] shape_kind"),
    )
    .expect("Event_List[24] ev_pos 0xfc shape");
    let (shutter_out_x, shutter_out_z) = match shape_24 {
        sh2_core::events::EvPosShape::Polyline { vertices, len, .. } if len >= 2 => (
            0.5 * (vertices[0][0] + vertices[1][0]),
            0.5 * (vertices[0][1] + vertices[1][1]),
        ),
        other => panic!("unexpected shape for Event_List[24]: {other:?}"),
    };
    sim.snap_player_transform(
        Vec3::new(shutter_out_x, 0.0, shutter_out_z + 300.0),
        std::f32::consts::PI,
    );
    let barrier_eff = orch.step(
        &mut sim,
        &CampaignTickInput {
            action_pressed: true,
            ..Default::default()
        },
        1.0 / 60.0,
    );
    assert_eq!(
        barrier_eff.stage_message,
        Some(6),
        "tunnel exit must show message 6 while First Lying Figure is alive"
    );
    // Dismiss message 6.
    let _ = orch.step(
        &mut sim,
        &CampaignTickInput {
            message_dismissed: true,
            ..Default::default()
        },
        1.0 / 60.0,
    );

    // 5. Defeat the First Lying Figure with Wooden Plank attacks + finishing stomp ->
    //    `consume_boss_events()` -> `apply_boss_events()` sets `flag(41)` (`enSCUCtrlDamage` `0x00162bf0:1247`).
    for _ in 0..40 {
        if ai.enemies[0].is_dead() {
            break;
        }
        let atk = if ai.enemies[0].is_downed() {
            &ATK_STOMPS[0]
        } else {
            &ATK_PLANK_LIGHT
        };
        ai.apply_hit_to_enemy(0, atk, [0.0, 1.0]);
    }
    assert!(ai.enemies[0].is_dead(), "First Lying Figure must be dead");
    let boss_events = ai.consume_boss_events();
    assert!(boss_events.first_tunnel_scu_defeated);
    sim.scenario.apply_boss_events(&boss_events);
    assert!(sim.scenario.flags.get(STG5_FLAG_FIRST_SCU_DEFEATED));

    // 6. On the next gameplay tick, `Event_List[22]` (`Always`, `flag(41) && !flag(42)`)
    //    automatically fires `ev_prog[6]` (`0x0059da00`) -> `DramaDemo` `demo_no = 7` (`saisho_d.dds`).
    let _ = orch.step(&mut sim, &CampaignTickInput::default(), 1.0 / 60.0);
    let demo7_eff = orch.step(&mut sim, &CampaignTickInput::default(), 1.0 / 60.0);
    assert!(
        matches!(
            orch.phase,
            CampaignPhase::DramaDemo {
                demo_no: STG5_FIRST_BATTLE_AFTER_DEMO_NO,
                ..
            }
        ),
        "expected automatic DramaDemo 7 (saisho_d) after defeating first SCU, got {:?}",
        orch.phase
    );
    assert_eq!(
        demo7_eff.start_drama_demo.as_ref().map(|d| d.demo_no),
        Some(STG5_FIRST_BATTLE_AFTER_DEMO_NO)
    );

    // 7. Complete `demo_no = 7` -> sets `flag(42)`, clears `flag(518)`, warps James to post-battle pose.
    let _ = orch.step(
        &mut sim,
        &CampaignTickInput {
            drama_demo_finished: true,
            ..Default::default()
        },
        1.0 / 60.0,
    );
    assert!(matches!(orch.phase, CampaignPhase::ActiveGameplay));
    assert!(sim.scenario.flags.get(STG5_FLAG_FIRST_BATTLE_AFTER_DONE));
    assert!(!sim.scenario.flags.get(STG5_FLAG_FIRST_BATTLE_ACTIVE));
    assert!(
        (sim.scenario.player_position - Vec3::from_array(STG5_FIRST_BATTLE_AFTER_POST_PLAYER_POS))
            .length()
            < 1.0
    );

    // 8. Interact with the exit shutter (`ev_pos 0xfc`) now that `flag(42)` is set:
    //    barrier message 6 is GONE; instead `Event_List[18]` fires `ev_prog[7]` (`demo_no = 8` `saisho.dds`).
    sim.snap_player_transform(
        Vec3::new(shutter_out_x, 0.0, shutter_out_z + 300.0),
        std::f32::consts::PI,
    );
    let exit_step1 = orch.step(
        &mut sim,
        &CampaignTickInput {
            action_pressed: true,
            ..Default::default()
        },
        1.0 / 60.0,
    );
    assert_ne!(
        exit_step1.stage_message,
        Some(6),
        "barrier message 6 must NOT fire after flag(42) is set"
    );
    let _ = orch.step(&mut sim, &CampaignTickInput::default(), 1.0 / 60.0);
    assert!(
        matches!(
            orch.phase,
            CampaignPhase::DramaDemo {
                demo_no: STG5_FIRST_BATTLE_EXIT_DEMO_NO,
                ..
            }
        ),
        "expected DramaDemo 8 (saisho) on tunnel exit, got {:?}",
        orch.phase
    );

    // 9. Complete `demo_no = 8` -> sets `flag(43)` and warps James outside the tunnel.
    let _ = orch.step(
        &mut sim,
        &CampaignTickInput {
            drama_demo_finished: true,
            ..Default::default()
        },
        1.0 / 60.0,
    );
    assert!(matches!(orch.phase, CampaignPhase::ActiveGameplay));
    assert!(sim.scenario.flags.get(STG5_FLAG_TUNNEL_EXIT_DONE));
    assert!(
        (sim.scenario.player_position - Vec3::from_array(STG5_FIRST_BATTLE_EXIT_POST_PLAYER_POS))
            .length()
            < 1.0
    );
    assert!((sim.scenario.player_yaw - STG5_FIRST_BATTLE_EXIT_POST_PLAYER_YAW).abs() < 1e-4);

    // 10. Reloading Stage 5 after `flag(43)` spawns daytime Town East street enemies and does NOT
    //     respawn the defeated tunnel Lying Figure (`id = 4`).
    ai.spawn_from_manifest_with_flags(
        &manifest.enemy_spawns,
        DifficultyLevel::Normal,
        manifest.stage_id,
        &sim.scenario.flags,
    );
    assert!(
        !ai.enemies
            .iter()
            .any(|e| e.id() == STG5_FIRST_SCU_ID as u32),
        "defeated First Lying Figure must not respawn after flag(41)"
    );
    assert!(
        ai.enemies.len() > 20,
        "daytime Town East street enemies must spawn once flag(43) is set"
    );
}

#[test]
fn sh2_214_mid_fight_save_reload_spawns_hostile_first_scu() {
    let (_sim, _orch, manifest) = boot_stage5_cb54();
    let mut flags = EventFlags::new();
    flags.set(STG5_FLAG_FIRST_BATTLE_STARTED, true);

    let mut ai = AiSubsystem::default();
    ai.spawn_from_manifest_with_flags(
        &manifest.enemy_spawns,
        DifficultyLevel::Normal,
        manifest.stage_id,
        &flags,
    );
    assert_eq!(ai.enemies.len(), 1);
    assert_eq!(ai.enemies[0].id(), STG5_FIRST_SCU_ID as u32);
    assert_eq!(ai.enemies[0].sub_type, STG5_FIRST_SCU_SUBTYPE as u8);
    assert!((ai.enemies[0].position() - Vec3::from_array(STG5_FIRST_SCU_SPAWN_POS)).length() < 1.0);
}

#[test]
fn sh2_214_enemy_entry_condition_beginner_and_night_flag_619_parity() {
    let mut flags = EventFlags::new();

    // `sh2pc.exe` `FUN_0048f100:9399`: bit `0x1` excludes BOTH Beginner (`0`) and Easy (`1`),
    // while allowing Normal (`2`) and Hard (`3`).
    assert!(!AiSubsystem::enemy_entry_condition_met(
        0x0001,
        DifficultyLevel::Beginner,
        &flags
    ));
    assert!(!AiSubsystem::enemy_entry_condition_met(
        0x0001,
        DifficultyLevel::Easy,
        &flags
    ));
    assert!(AiSubsystem::enemy_entry_condition_met(
        0x0001,
        DifficultyLevel::Normal,
        &flags
    ));
    assert!(AiSubsystem::enemy_entry_condition_met(
        0x0001,
        DifficultyLevel::Hard,
        &flags
    ));

    // `sh2pc.exe` `FUN_0048f100:9558-9562`: `0x0380` requires `flag(251)` AND `!flag(619)`.
    assert!(!AiSubsystem::enemy_entry_condition_met(
        0x0380,
        DifficultyLevel::Normal,
        &flags
    ));
    flags.set(251, true);
    assert!(AiSubsystem::enemy_entry_condition_met(
        0x0380,
        DifficultyLevel::Normal,
        &flags
    ));
    flags.set(619, true);
    assert!(!AiSubsystem::enemy_entry_condition_met(
        0x0380,
        DifficultyLevel::Normal,
        &flags
    ));
}
