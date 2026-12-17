//! Layer 3 deterministic unit & retail-asset parity tests for `SH2-355`
//! (Room 307 closet cutscene `sankaku1` / `ap18`, Stage 9 `stg_apart_e3fe.c`).

use sh2_core::ai::creatures::mannequin::{MannequinController, MknState};
use sh2_core::ai::creatures::reaction_tables::mkn_clip_for_slot;
use sh2_core::ai::creatures::{EnemySpecies, StagePlace};
use sh2_core::ai::sensory::{DifficultyLevel, PerceivableTarget, RoomLighting};
use sh2_core::ai::spawn::{evaluate_enemy_entry_condition, EnemySpawnConditionContext};
use sh2_core::ai::AiSubsystem;
use sh2_core::campaign::cutscene_handoff::{
    apply_post_demo_stage_effects, apply_post_demo_stage_flags, DramaDemoTrigger,
    STG9_CLOSET_DEAD_MKN_1_POS_MM, STG9_CLOSET_DEAD_MKN_2_POS_MM, STG9_CLOSET_DEAD_MKN_YAW_RAD,
    STG9_FLAG_CLOSET_CUTSCENE_DONE,
};
use sh2_core::campaign::{CampaignEffects, CampaignOrchestrator, CampaignPhase, CampaignTickInput};
use sh2_core::config::OutdoorStreamingMode;
use sh2_core::cutscene::{
    compute_demo_handgun_muzzle_ray, demo_pyramid_head_has_great_knife, find_drama_demo_by_no,
    ClosetCutsceneFixState, ClosetGunshotTracker, CLOSET_BLURRED_BARS_FIXED_DESPAWN_FRAME,
    CLOSET_BLURRED_BARS_HIDE_CAM_X, CLOSET_HANDGUN_MUZZLE_LOCAL_ORIGIN,
    CLOSET_HANDGUN_MUZZLE_LOCAL_TIP, CLOSET_HANDGUN_SHOT_FRAMES, CS_APT_RPT_CLOSET_DEMO_NO,
};
use sh2_core::event_camera::PostSequenceRestorePolicy;
use sh2_core::events::stages_act1::decode_act1_enemy_spawn;
use sh2_core::events::stages_act1::tables_apart_e3f::ACT1_APART_E3FE_ENEMY_LIST;
use sh2_core::events::EventFlags;
use sh2_core::simulation::SimulationCore;
use sh2_core::ScenarioKind;

#[test]
fn sh2_355_sankaku1_catalog_stream_start_matches_sh2pc_0x008e0e84() {
    // `sh2pc.exe` `DramaDemoPlayInfo` @ `0x008e0e68`: `+0x18 = 0xead2 (60114)`,
    // `+0x1c = 0x41800000 (16.0f)`.
    let info = find_drama_demo_by_no(CS_APT_RPT_CLOSET_DEMO_NO)
        .expect("demo_no 14 (sankaku1) must exist in catalog");
    assert_eq!(info.id, "sankaku1");
    assert_eq!(info.stream_no, 60114);
    assert_eq!(info.stream_start, 16);
}

#[test]
fn sh2_355_pyramid_head_great_knife_hidden_only_for_unarmed_closet_cutscene() {
    // `sh2pc.exe` Stage 9 `0x0059909a` calls `FUN_0053d780(red_chara, 0)` -> unarmed.
    assert!(!demo_pyramid_head_has_great_knife(
        CS_APT_RPT_CLOSET_DEMO_NO
    ));
    // Stage 12 `0x00596200` calls `FUN_0053d780(red_chara, 1)` -> Great Knife equipped.
    assert!(demo_pyramid_head_has_great_knife(17));
    assert!(demo_pyramid_head_has_great_knife(80));
}

#[test]
fn sh2_355_wardrobe_b_doo_pos_remains_visible_past_frame_1695_and_at_bars_cam() {
    let at_1695 = ClosetCutsceneFixState::evaluate(
        CS_APT_RPT_CLOSET_DEMO_NO,
        CLOSET_BLURRED_BARS_FIXED_DESPAWN_FRAME,
        -20_500.0,
        16.0 / 9.0,
    );
    assert!(at_1695.blurred_bars_hidden);
    assert!(
        !at_1695.should_hide_actor("b_doo_pos"),
        "3D wardrobe b_doo_pos must remain visible past frame 1695"
    );

    let at_bars_cam = ClosetCutsceneFixState::evaluate(
        CS_APT_RPT_CLOSET_DEMO_NO,
        1_950.0,
        CLOSET_BLURRED_BARS_HIDE_CAM_X,
        16.0 / 9.0,
    );
    assert!(at_bars_cam.blurred_bars_hidden);
    // `sh2pc.exe` `0x0059990f..0x0059995f`: hides `id == 0` (`mkn_1_pos`) ONLY within
    // `(359.0, 1695.0)`, NEVER `id == 1` (`mkn_2_pos`), and NEVER `b_doo_pos`.
    let at_434 =
        ClosetCutsceneFixState::evaluate(CS_APT_RPT_CLOSET_DEMO_NO, 434.6, -20_500.0, 16.0 / 9.0);
    assert!(at_434.mannequin_despawned);
    assert!(at_434.should_hide_actor("mkn_1_pos"));
    assert!(
        !at_434.should_hide_actor("mkn_2_pos"),
        "sh2pc.exe 0x00599949 checks id == 0 (mkn_1_pos) ONLY; mkn_2_pos must stay visible"
    );
    assert!(
        !at_1695.mannequin_despawned,
        "sh2pc.exe 0x00599928 stops hiding mkn_1_pos at >= 1696.0 (SH2:EE 1695.0)"
    );
    assert!(!at_1695.should_hide_actor("mkn_1_pos"));
    assert!(!at_1695.should_hide_actor("mkn_2_pos"));

    let sankaku_path =
        "../../Silent-Hill-2-Restless-Dreams_Win_EN_Full-Rip/Silent Hill 2/data/demo/sankaku1/sankaku.dds";
    if std::path::Path::new(sankaku_path).exists() {
        let info = find_drama_demo_by_no(CS_APT_RPT_CLOSET_DEMO_NO).unwrap();
        let dds = sh2_assets::formats::demo::parse_demo_dds(&std::fs::read(sankaku_path).unwrap())
            .unwrap();
        let mut player = sh2_core::cutscene::DramaDemoPlayer::new(*info, dds, false);
        for &f in &[434.6f32, 600.0] {
            player.seek_to_frame(f, false);
            let mkn1 = player
                .actors
                .iter()
                .find(|a| a.actor_name == "mkn_1_pos")
                .expect("mkn_1_pos in sankaku.dds");
            let mkn2 = player
                .actors
                .iter()
                .find(|a| a.actor_name == "mkn_2_pos")
                .expect("mkn_2_pos in sankaku.dds");
            assert!(
                !mkn1.visible,
                "mkn_1_pos (id=0) hidden in (359, 1695) at frame {f}"
            );
            assert!(
                mkn2.visible,
                "mkn_2_pos (id=1) must remain visible while PH drags it at frame {f}"
            );
        }
    }
}

#[test]
fn sh2_355_closet_8_shot_table_and_muzzle_ray_match_sh2pc_0x008e0f60_and_0x00545bc0() {
    // Exact 8 float bit patterns from `sh2pc.exe` `0x008e0f60`.
    let expected_bits: [u32; 8] = [
        0x44f3_3ae1,
        0x44f4_bfae,
        0x44f6_1f0a,
        0x44f7_7e66,
        0x44f8_ec29,
        0x44fa_89ec,
        0x44fc_1852,
        0x44fd_74cd,
    ];
    for (i, &bits) in expected_bits.iter().enumerate() {
        assert_eq!(CLOSET_HANDGUN_SHOT_FRAMES[i].to_bits(), bits);
    }

    let mut tracker = ClosetGunshotTracker::default();
    // Outside `demo_no == 14`, never fires.
    assert_eq!(tracker.advance(1, 2000.0), 0);
    // Just at or below shot 0 (`1945.84`): strict `>` (`fcomp` + `test ah, 0x41`).
    assert_eq!(
        tracker.advance(CS_APT_RPT_CLOSET_DEMO_NO, CLOSET_HANDGUN_SHOT_FRAMES[0]),
        0
    );
    // Stepping just past each of the 8 thresholds fires exactly 1 shot per timestamp.
    for (i, &frame) in CLOSET_HANDGUN_SHOT_FRAMES.iter().enumerate() {
        assert_eq!(
            tracker.advance(CS_APT_RPT_CLOSET_DEMO_NO, frame + 0.05),
            1,
            "shot {i} at frame {frame} must fire exactly once"
        );
        assert_eq!(tracker.next_shot_idx, i + 1);
    }
    // After all 8 shots, no further shots fire.
    assert_eq!(tracker.advance(CS_APT_RPT_CLOSET_DEMO_NO, 2500.0), 0);

    // Verify `FUN_00545bc0` muzzle ray with identity transform:
    // origin = `(81, 77, 0)`, tip = `(81, 500, 0)` -> dir = `(0, +1, 0)`.
    let ident = [
        [1.0, 0.0, 0.0, 100.0],
        [0.0, 1.0, 0.0, -200.0],
        [0.0, 0.0, 1.0, 300.0],
        [0.0, 0.0, 0.0, 1.0],
    ];
    let (origin, dir) = compute_demo_handgun_muzzle_ray(&ident);
    assert!((origin.x - (100.0 + CLOSET_HANDGUN_MUZZLE_LOCAL_ORIGIN[0])).abs() < 1e-4);
    assert!((origin.y - (-200.0 + CLOSET_HANDGUN_MUZZLE_LOCAL_ORIGIN[1])).abs() < 1e-4);
    assert!((origin.z - 300.0).abs() < 1e-4);
    assert_eq!(CLOSET_HANDGUN_MUZZLE_LOCAL_TIP, [81.0, 500.0, 0.0]);
    assert!((dir - glam::Vec3::Y).length() < 1e-5);
}

#[test]
fn sh2_355_post_demo_14_sets_flag_91_and_spawns_two_dead_mannequins_in_ap18() {
    let mut flags = EventFlags::new();
    assert!(!flags.get(STG9_FLAG_CLOSET_CUTSCENE_DONE));

    // Before flag(91): `ACT1_APART_E3FE_ENEMY_LIST[6..=7]` (`condition == 0x0100`) are gated OFF.
    let mkn6_raw = decode_act1_enemy_spawn(&ACT1_APART_E3FE_ENEMY_LIST[6]);
    let mkn7_raw = decode_act1_enemy_spawn(&ACT1_APART_E3FE_ENEMY_LIST[7]);
    assert_eq!(
        (
            mkn6_raw.kind,
            mkn6_raw.id,
            mkn6_raw.status,
            mkn6_raw.condition
        ),
        (0x0201, 6, 13, 0x0100)
    );
    assert_eq!(
        (
            mkn7_raw.kind,
            mkn7_raw.id,
            mkn7_raw.status,
            mkn7_raw.condition
        ),
        (0x0201, 7, 14, 0x0100)
    );
    let ctx_before = EnemySpawnConditionContext::from_flags(
        sh2_core::ai::sensory::DifficultyLevel::Normal,
        &flags,
    );
    assert!(!evaluate_enemy_entry_condition(
        mkn6_raw.condition,
        &ctx_before
    ));
    assert!(!evaluate_enemy_entry_condition(
        mkn7_raw.condition,
        &ctx_before
    ));

    // Completing `demo_no == 14` sets `flag(91)` and emits the 2 scripted dead Mannequin spawns.
    apply_post_demo_stage_flags(u32::from(CS_APT_RPT_CLOSET_DEMO_NO), &mut flags);
    assert!(flags.get(STG9_FLAG_CLOSET_CUTSCENE_DONE));
    let ctx_after = EnemySpawnConditionContext::from_flags(
        sh2_core::ai::sensory::DifficultyLevel::Normal,
        &flags,
    );
    assert!(evaluate_enemy_entry_condition(
        mkn6_raw.condition,
        &ctx_after
    ));
    assert!(evaluate_enemy_entry_condition(
        mkn7_raw.condition,
        &ctx_after
    ));

    let mut sim = SimulationCore::new(ScenarioKind::LetterFromSilentHeaven);
    let mut effects = CampaignEffects::default();
    apply_post_demo_stage_effects(u32::from(CS_APT_RPT_CLOSET_DEMO_NO), &mut sim, &mut effects);
    assert_eq!(effects.scripted_enemy_spawns.len(), 2);
    assert_eq!(effects.scripted_enemy_spawns[0].id, 6);
    assert_eq!(effects.scripted_enemy_spawns[0].sub_type, 13);
    assert_eq!(
        effects.scripted_enemy_spawns[0].position_mm,
        STG9_CLOSET_DEAD_MKN_1_POS_MM
    );
    assert_eq!(
        effects.scripted_enemy_spawns[0].yaw_rad,
        STG9_CLOSET_DEAD_MKN_YAW_RAD
    );
    assert_eq!(effects.scripted_enemy_spawns[1].id, 7);
    assert_eq!(effects.scripted_enemy_spawns[1].sub_type, 14);
    assert_eq!(
        effects.scripted_enemy_spawns[1].position_mm,
        STG9_CLOSET_DEAD_MKN_2_POS_MM
    );

    // Applying the scripted spawns to `AiSubsystem` creates 2 dead (`MknState::Dying`, HP=0) Mannequins
    // with distinct `enMKNInitData` (`0x00153410`) corpse poses: `slot 0x1e` (`716..=717`) for
    // `status == 13` (`id == 6`) and `slot 0x1f` (`718..=719`) for `status == 14` (`id == 7`).
    let mut ai = AiSubsystem::default();
    for spawn in &effects.scripted_enemy_spawns {
        ai.apply_scripted_enemy_spawn(spawn);
    }
    assert_eq!(ai.enemies.len(), 2);
    let expected_slots = [(6_u32, 0x1e_u8, 716_u32, 717_u32), (7, 0x1f, 718, 719)];
    let target = PerceivableTarget::new(glam::Vec3::ZERO, 0.0, true, false);
    for (enemy, &(expected_id, slot, start_f, end_f)) in ai.enemies.iter_mut().zip(&expected_slots)
    {
        assert_eq!(enemy.id(), expected_id);
        assert_eq!(enemy.species(), EnemySpecies::Mannequin);
        assert!(enemy.is_dead(), "Room 307 mannequins must spawn dead");
        if let sh2_core::ai::ActiveEnemy::Mannequin(ref mut mkn) = enemy.controller {
            assert_eq!(mkn.state, MknState::Dying);
            assert_eq!(mkn.stats.health, 0.0);
            let expected_clip = mkn_clip_for_slot(slot);
            assert_eq!(expected_clip.start_frame, start_f);
            assert_eq!(expected_clip.end_frame, end_f);
            assert_eq!(mkn.anim.current_clip(), expected_clip);
            // Ticking the dead mannequin must preserve its distinct `0x1e`/`0x1f` corpse clip.
            mkn.update(
                &target,
                RoomLighting::NightIndoorLightOn,
                DifficultyLevel::Normal,
                1.0 / 60.0,
            );
            assert_eq!(mkn.anim.current_clip(), expected_clip);
        } else {
            panic!("expected Mannequin controller");
        }
    }
    // Sanity check: `status == 5` uses `slot 0x1a` (`aid 5134`, `371..=371`).
    let mkn_status5 = MannequinController::new_with_subtype(
        99,
        glam::Vec3::ZERO,
        0.0,
        DifficultyLevel::Normal,
        5,
        StagePlace::Stage9,
    );
    assert_eq!(mkn_status5.anim.current_clip(), mkn_clip_for_slot(0x1a));
}

#[test]
fn sh2_355_orchestrator_demo_14_complete_and_skip_set_flag_91_and_spawn_dead_mannequins() {
    for skip in [false, true] {
        let mut sim = SimulationCore::new(ScenarioKind::LetterFromSilentHeaven);
        sim.scenario.current_stage = 9;
        let mut orch = CampaignOrchestrator::from_saved_stage(
            9,
            None,
            [0.0; 3],
            0.0,
            OutdoorStreamingMode::default(),
            false,
        );
        let mut start_effects = CampaignEffects::default();
        orch.start_drama_demo(
            DramaDemoTrigger {
                demo_no: u32::from(CS_APT_RPT_CLOSET_DEMO_NO),
                demo_id: Some("sankaku1"),
                post_pos: None,
                post_yaw: None,
                restore_policy: PostSequenceRestorePolicy::ReevaluateAtPlayerPose,
            },
            &mut start_effects,
        );
        assert!(matches!(
            orch.phase,
            CampaignPhase::DramaDemo { demo_no: 14, .. }
        ));

        let effects = orch.step(
            &mut sim,
            &CampaignTickInput {
                cancel_pressed: skip,
                drama_demo_finished: !skip,
                ..Default::default()
            },
            1.0 / 60.0,
        );

        assert!(
            matches!(orch.phase, CampaignPhase::ActiveGameplay),
            "demo_no 14 (skip={skip}) must return to ActiveGameplay"
        );
        assert!(
            sim.scenario.flags.get(STG9_FLAG_CLOSET_CUTSCENE_DONE),
            "demo_no 14 (skip={skip}) must set flag(91)"
        );
        assert_eq!(
            effects.scripted_enemy_spawns.len(),
            2,
            "demo_no 14 (skip={skip}) must emit 2 dead Mannequin spawns"
        );
        assert_eq!(effects.scripted_enemy_spawns[0].id, 6);
        assert_eq!(effects.scripted_enemy_spawns[0].sub_type, 13);
        assert_eq!(effects.scripted_enemy_spawns[1].id, 7);
        assert_eq!(effects.scripted_enemy_spawns[1].sub_type, 14);
    }
}
