//! Standalone 1:1 parity & retail-asset integration test suite for `SH2-417`:
//! - Mandarin AI (`en_arm.c` / `sh2pc 0x004ac760..0x004ad5bb`, `ru37`)
//! - All 5 multi-instance shared `.anm` cutscene offsets (`0x008bad38..0x008bb058`)
//! - Stage 44 `ev_prog[1]`, `ev_prog[2]` & `demo_no = 85` (`red_ceo.dds`, `ru25`)

use std::path::PathBuf;

use glam::Vec3;
use sh2_assets::formats::cld::parse_cld;
use sh2_assets::formats::demo::parse_demo_dds;
use sh2_assets::{compute_bind_locals, evaluate_pose, parse_anm, parse_mdl};
use sh2_core::ai::creatures::anim::{CreatureAnimationController, MandarinAnimClips};
use sh2_core::ai::creatures::mandarin::{
    ArmState, MandarinController, ARM_ATTACK_ID_LEFT_PC, ARM_ATTACK_ID_RIGHT_PC,
    ARM_PATH_RAY_Y_OFFSET_MM,
};
use sh2_core::ai::creatures::twin_pyramid_head::OniState;
use sh2_core::ai::sensory::{DifficultyLevel, PerceivableTarget};
use sh2_core::ai::{
    ActiveEnemy, AiSubsystem, EnemyActor, MANDARIN_COL_Y_BOTTOM_OFFSET_MM,
    MANDARIN_COL_Y_TOP_OFFSET_MM,
};
use sh2_core::campaign::cutscene_handoff::{
    apply_post_demo_stage_effects, apply_post_demo_stage_flags,
};
use sh2_core::campaign::io::CampaignEffects;
use sh2_core::campaign::ScriptedEnemyDespawn;
use sh2_core::collision::CollisionWorld;
use sh2_core::combat::CombatArena;
use sh2_core::cutscene::{find_drama_demo_by_id, find_drama_demo_by_no, DramaDemoPlayer};
use sh2_core::events::stage_programs::act2_hotel::{
    STG44_FLAG_TWIN_PH_DEFEATED, STG44_FLAG_TWIN_PH_SUICIDE_READY, STG44_ITEM_MARYS_LETTER,
    STG44_TWIN_PH_BOSS_SPAWNS, STG44_TWIN_PH_DEAD_SPAWNS, STG44_TWIN_PH_ID_LEFT,
    STG44_TWIN_PH_ID_RIGHT, STG44_TWIN_PH_KIND, STG44_TWIN_PH_POST_INTRO_JAMES_POSE,
};
use sh2_core::events::EventFlags;
use sh2_core::scenario::ScenarioKind;
use sh2_core::simulation::SimulationCore;

const DT_60HZ: f32 = 1.0 / 60.0;

fn retail_data_dir() -> Option<PathBuf> {
    let p = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../Silent-Hill-2-Restless-Dreams_Win_EN_Full-Rip/Silent Hill 2/data");
    p.is_dir().then_some(p)
}

#[test]
fn sh2_417_mandarin_near_other_sign_turn_attack_and_path_steering() {
    let mut arm = MandarinController::new(1, Vec3::ZERO, 0.0, DifficultyLevel::Normal);

    // `enARMCheckNearOther` (`SLUS 0x0023a570` / `sh2pc 0x004ac8f0`):
    // `rel = normalize_angle(self.yaw - dir)`, turning AWAY from sibling.
    assert_eq!(
        arm.check_near_other(Vec3::new(100.0, 0.0, 500.0)),
        Some(-1.0)
    );
    assert_eq!(
        arm.check_near_other(Vec3::new(-100.0, 0.0, 500.0)),
        Some(1.0)
    );
    assert_eq!(arm.check_near_other(Vec3::new(0.0, 0.0, -500.0)), None);
    assert_eq!(arm.check_near_other(Vec3::new(0.0, 0.0, 1100.0)), None);

    // Enter ArmState::Turn when sibling is on the right -> turns yaw negative (away from +X).
    let close = PerceivableTarget::new(Vec3::new(0.0, 0.0, 600.0), 0.0, true, false);
    arm.update(&close, true, Some(-1.0), DifficultyLevel::Normal, DT_60HZ);
    assert_eq!(arm.state, ArmState::Turn);
    assert_eq!(arm.sub_state, 0);

    // `sub_state == 0` clears `anim_finished`, calls `path.init(yaw)`, flips `active_hand`,
    // and checks `can_see_player == 2` -> `turn_attacking` (`ARM_ATTACK_ID_LEFT_PC` / `RIGHT_PC`).
    arm.anim_finished = true;
    arm.update(&close, true, None, DifficultyLevel::Normal, DT_60HZ);
    assert_eq!(arm.sub_state, 1);
    assert!(!arm.anim_finished);
    assert_eq!(arm.active_hand, Some(0));
    assert!(arm.turn_attacking);
    assert_eq!(arm.active_attack_id, Some(ARM_ATTACK_ID_LEFT_PC));
    assert!(arm.yaw < 0.0, "Turn must steer away from sibling (+X)");

    // Each `anim_finished` advances sub_state and flips hand until sub_state == 4 -> Wander.
    arm.anim_finished = true;
    arm.update(&close, true, None, DifficultyLevel::Normal, DT_60HZ);
    assert_eq!(arm.sub_state, 2);
    assert_eq!(arm.active_hand, Some(1));
    assert_eq!(arm.active_attack_id, Some(ARM_ATTACK_ID_RIGHT_PC));

    arm.anim_finished = true;
    arm.update(&close, true, None, DifficultyLevel::Normal, DT_60HZ);
    assert_eq!(arm.sub_state, 3);
    assert_eq!(arm.active_hand, Some(0));

    arm.anim_finished = true;
    arm.update(&close, true, None, DifficultyLevel::Normal, DT_60HZ);
    assert_eq!(arm.state, ArmState::Wander);
    assert_eq!(arm.sub_state, 0);
    assert!(!arm.turn_attacking);

    // Verify `sync_mandarin` restores non-zero root motion on BOTH left & right strikes.
    let mut anim = CreatureAnimationController::new_mandarin();
    let mut striker = MandarinController::new(2, Vec3::ZERO, 0.0, DifficultyLevel::Normal);
    striker.state = ArmState::Wander;
    striker.sub_state = 3;
    striker.active_hand = Some(0);
    striker.active_attack_id = Some(ARM_ATTACK_ID_LEFT_PC);
    anim.sync_mandarin(&striker);
    anim.update(sh2_core::animation::MODE4_POSE_BLEND_DURATION_SECS, 0.0);
    anim.update(DT_60HZ, 0.0);
    let left_rm = anim.root_motion_delta().length();
    assert!(
        left_rm > 15.0,
        "TENTACLE_STRIKE must apply non-zero root motion, got {left_rm}"
    );

    striker.active_hand = Some(1);
    striker.active_attack_id = Some(ARM_ATTACK_ID_RIGHT_PC);
    anim.sync_mandarin(&striker);
    anim.update(sh2_core::animation::MODE4_POSE_BLEND_DURATION_SECS, 0.0);
    anim.update(DT_60HZ, 0.0);
    let right_rm = anim.root_motion_delta().length();
    assert!(
        right_rm > 15.0,
        "TENTACLE_STRIKE_RIGHT must apply non-zero root motion, got {right_rm}"
    );

    // Verify `enCheckPath` wall steering in `Wander` probes at `pos.y + 50.0` (`0x00145350`).
    let wall = sh2_assets::formats::cld::WallSegment {
        start: [-2000.0, 500.0],
        end: [2000.0, 500.0],
        y_top: ARM_PATH_RAY_Y_OFFSET_MM - 500.0,
        y_bottom: ARM_PATH_RAY_Y_OFFSET_MM + 500.0,
        group: 1,
        material: 0,
    };
    let mut steer_arm = MandarinController::new(3, Vec3::ZERO, 0.0, DifficultyLevel::Normal);
    let far_behind_wall = PerceivableTarget::new(Vec3::new(0.0, 0.0, 2000.0), 0.0, true, false);
    for _ in 0..10 {
        steer_arm.update_with_wall_source(
            &far_behind_wall,
            true,
            None,
            sh2_core::ai::sensory::AiWallSource::Slice(std::slice::from_ref(&wall)),
            None,
            0.0,
            DifficultyLevel::Normal,
            DT_60HZ,
        );
    }
    assert!(
        steer_arm.path.target_angle.abs() > 0.01,
        "enSetPath must deflect Mandarin away from wall at ray_y=pos.y+50"
    );
}

#[test]
fn sh2_417_mandarin_separation_and_ru37_walls_only_clamp() {
    let Some(data) = retail_data_dir() else {
        return;
    };
    let cld = parse_cld(&std::fs::read(data.join("bg/ru/ru37.cld")).unwrap()).unwrap();
    let world = CollisionWorld::from_cld(&cld);

    // Confirm `enARMTrans` / `enARMGetHandPos` strike & crawl root-motion parity on retail `arm.mdl`/`arm.anm`.
    let arm_mdl = parse_mdl(&std::fs::read(data.join("chr/arm/arm.mdl")).unwrap()).unwrap();
    let arm_anm = parse_anm(
        &std::fs::read(data.join("chr/arm/arm.anm")).unwrap(),
        arm_mdl.bone_count,
        &arm_mdl.parents,
    )
    .unwrap();
    let arm_locals = compute_bind_locals(&arm_mdl.parents, &arm_mdl.initial_matrices);
    for (label, start, end, bone, expected) in [
        (
            "CRAWL",
            49,
            65,
            11,
            MandarinAnimClips::CRAWL_ROOT_MOTION_PER_FRAME,
        ),
        (
            "CRAWL_RIGHT",
            66,
            82,
            12,
            MandarinAnimClips::CRAWL_RIGHT_ROOT_MOTION_PER_FRAME,
        ),
        (
            "TENTACLE_STRIKE",
            83,
            99,
            11,
            MandarinAnimClips::CRAWL_ROOT_MOTION_PER_FRAME,
        ),
        (
            "TENTACLE_STRIKE_RIGHT",
            100,
            116,
            12,
            MandarinAnimClips::CRAWL_RIGHT_ROOT_MOTION_PER_FRAME,
        ),
    ] {
        let mut prev_z = None;
        let mut total_dz = 0.0_f32;
        for frame in &arm_anm.frames[start..=end] {
            let w = evaluate_pose(&arm_mdl.parents, &arm_locals, frame);
            let hz = w[bone][2][0] * 550.0 + w[bone][2][3];
            if let Some(pz) = prev_z {
                total_dz += pz - hz;
            }
            prev_z = Some(hz);
        }
        let measured = total_dz / ((end - start + 1) as f32);
        assert!(
            (measured - expected).abs() < 0.01,
            "{label}: measured {measured:.4} vs expected {expected:.4}"
        );
    }

    // Two Mandarins placed overlapping inside `ru37` grating shaft (`Z in [60450, 61150]`).
    let mut ai = AiSubsystem::default();
    ai.enemies.push(EnemyActor::new(ActiveEnemy::Mandarin(
        MandarinController::new(
            234,
            Vec3::new(-16_000.0, 0.0, 60_800.0),
            0.0,
            DifficultyLevel::Normal,
        ),
    )));
    ai.enemies.push(EnemyActor::new(ActiveEnemy::Mandarin(
        MandarinController::new(
            235,
            Vec3::new(-16_150.0, 0.0, 60_800.0),
            0.0,
            DifficultyLevel::Normal,
        ),
    )));
    assert!(ai.enemies[0].should_resolve_world_collision());
    assert!(!ai.enemies[0].should_snap_to_floor());
    assert_eq!(
        ai.enemies[0].world_collision_y_bottom_offset(),
        MANDARIN_COL_Y_BOTTOM_OFFSET_MM
    );
    assert_eq!(MANDARIN_COL_Y_TOP_OFFSET_MM, 500.0);

    let mut arena = CombatArena::new();
    arena.ai = ai;
    arena.player_position = Vec3::new(-16_050.0, 0.0, 60_800.0);
    let player_before = arena.player_position;
    arena.resolve_character_separations_with_collision(Some(&world));
    // James above the grate must NOT be pushed by under-grate Mandarins.
    assert_eq!(arena.player_position, player_before);

    let p0 = arena.ai.enemies[0].position();
    let p1 = arena.ai.enemies[1].position();
    let sep = Vec3::new(p1.x - p0.x, 0.0, p1.z - p0.z).length();
    assert!(
        sep >= 595.0,
        "Mandarin-to-Mandarin 600mm separation failed (got {sep:.2} mm, p0={p0:?}, p1={p1:?})"
    );
    assert!(
        (60_740.0..=60_860.0).contains(&p0.z) && (60_740.0..=60_860.0).contains(&p1.z),
        "Mandarins must stay clamped inside ru37 trench Z walls [60450, 61150] (p0={p0:?}, p1={p1:?})"
    );
}

#[test]
fn sh2_417_all_five_multi_instance_cutscene_anm_offsets_match_retail() {
    let Some(data) = retail_data_dir() else {
        return;
    };
    let cases = [
        (
            "red_taiketsu",
            "oni_2_pos",
            "chr/oni/oni.mdl",
            "demo/red_taiketsu/oni.anm",
            2441u16,
        ),
        (
            "red_ceo",
            "oni_2_pos",
            "chr/oni/oni.mdl",
            "demo/red_ceo/oni.anm",
            170u16,
        ),
        (
            "lau_damasu_2",
            "ike_2_pos",
            "chr/ike/ike.mdl",
            "demo/lau_damasu2/ike.anm",
            2207u16,
        ),
        (
            "hagureru",
            "i_mtablet_2_pos",
            "chr/item/i_mtablet.mdl",
            "demo/mar_hagureru/i_mtablet.anm",
            1423u16,
        ),
        (
            "sankaku1",
            "mkn_2_pos",
            "chr/mkn/mkn.mdl",
            "demo/sankaku1/mkn.anm",
            2576u16,
        ),
    ];
    for (demo_id, actor_name, mdl_rel, anm_rel, expected_off) in cases {
        let info = find_drama_demo_by_id(demo_id).expect("demo in catalog");
        let dds_rel = info.dds_path.strip_prefix("data/").unwrap_or(info.dds_path);
        let dds = parse_demo_dds(&std::fs::read(data.join(dds_rel)).unwrap()).unwrap();
        let player = DramaDemoPlayer::new(*info, dds, false);
        let actor = player
            .actors
            .iter()
            .find(|a| a.actor_name.eq_ignore_ascii_case(actor_name))
            .unwrap_or_else(|| panic!("{actor_name} missing in {demo_id}"));
        assert_eq!(
            actor.anm_frame_offset, expected_off,
            "{demo_id} {actor_name} offset mismatch"
        );
        let mdl_p = data.join(mdl_rel);
        let mdl = parse_mdl(&std::fs::read(mdl_p).unwrap()).unwrap();
        let anm = parse_anm(
            &std::fs::read(data.join(anm_rel)).unwrap(),
            mdl.bone_count,
            &mdl.parents,
        )
        .unwrap();
        assert_eq!(
            anm.frames.len(),
            usize::from(expected_off) * 2,
            "{demo_id} .anm frame count must equal 2 * offset"
        );
    }
}

#[test]
fn sh2_417_stage44_ev_prog_1_2_and_demo_85_pipeline() {
    // 1. `demo_no = 85` (`red_ceo.dds`) exists in catalog with exact retail metadata.
    let red_ceo = find_drama_demo_by_no(85).expect("demo 85 in ACT2B_DRAMA_DEMO_CATALOG");
    assert_eq!(red_ceo.id, "red_ceo");
    assert_eq!(red_ceo.dds_path, "data/demo/red_ceo/red_ceo.dds");
    assert_eq!(red_ceo.stage_map_path, "bg/ru/ru25.map");
    assert_eq!(
        red_ceo.mes_path,
        "data/etc/message/stage_hotel_1f_b_msg_e.mes"
    );
    assert_eq!(red_ceo.stream_no, 60113);

    // 2. Stage 44 `ev_prog[1]` (`0x00575e80`): requests `demo 84` with post-pose `0x008c8370`.
    let mut sim = SimulationCore::new(ScenarioKind::LetterFromSilentHeaven);
    sim.scenario.current_stage = 44;
    sim.scenario
        .inventory_mgr
        .give_raw(STG44_ITEM_MARYS_LETTER, 1);
    sim.scenario.prog_runner.start(44, 1, 0);
    let mut flags = EventFlags::default();
    let mut puzzle = sim.scenario.puzzle_state;
    let mut overlay = sim.scenario.cutaway_overlay.clone();
    sim.scenario.prog_runner.tick(
        0,
        0,
        DT_60HZ,
        &mut flags,
        &mut puzzle,
        &mut sim.scenario.inventory_mgr,
        &mut overlay,
        sim.scenario.riddle_difficulty,
    );
    assert_eq!(sim.scenario.prog_runner.take_requested_demo(), Some(84));
    assert_eq!(
        sim.scenario.prog_runner.take_requested_demo_post_pose(),
        Some(STG44_TWIN_PH_POST_INTRO_JAMES_POSE)
    );

    // 3. Post-demo 84: spawns Twin PH #15/#16 (`sub_type = 6`), removes Mary's Letter (`0x15`),
    //    and does NOT set `flag(483)` (raised by `enONICtrlSuicide` at `0x004bc737`).
    let mut effects = CampaignEffects::default();
    apply_post_demo_stage_flags(84, &mut sim.scenario.flags);
    apply_post_demo_stage_effects(84, &mut sim, &mut effects);
    assert!(!sim.scenario.flags.get(STG44_FLAG_TWIN_PH_SUICIDE_READY));
    assert!(!sim.scenario.inventory_mgr.has_item(STG44_ITEM_MARYS_LETTER));
    assert_eq!(
        effects.scripted_enemy_spawns.as_slice(),
        &STG44_TWIN_PH_BOSS_SPAWNS
    );

    let mut ai = AiSubsystem::default();
    for spawn in &effects.scripted_enemy_spawns {
        ai.apply_scripted_enemy_spawn(spawn);
    }
    assert_eq!(ai.enemies.len(), 2);
    assert_eq!(ai.enemies[0].id(), 0x0f);
    assert_eq!(ai.enemies[1].id(), 0x10);
    assert!(!ai.enemies[0].is_dead() && !ai.enemies[1].is_dead());

    // 4. Stage 44 `ev_prog[2]` (`0x00576030`): despawns #15/#16 & requests `demo 85`.
    sim.scenario
        .prog_runner
        .start(44, 2, STG44_FLAG_TWIN_PH_DEFEATED as u16);
    sim.scenario.prog_runner.tick(
        0,
        0,
        DT_60HZ,
        &mut flags,
        &mut puzzle,
        &mut sim.scenario.inventory_mgr,
        &mut overlay,
        sim.scenario.riddle_difficulty,
    );
    assert_eq!(sim.scenario.prog_runner.take_requested_demo(), Some(85));
    assert_eq!(
        sim.scenario.prog_runner.scripted_enemy_despawns(),
        &[
            ScriptedEnemyDespawn {
                kind: STG44_TWIN_PH_KIND,
                id: STG44_TWIN_PH_ID_LEFT,
            },
            ScriptedEnemyDespawn {
                kind: STG44_TWIN_PH_KIND,
                id: STG44_TWIN_PH_ID_RIGHT,
            },
        ]
    );
    for d in sim.scenario.prog_runner.scripted_enemy_despawns() {
        ai.apply_scripted_enemy_despawn(d);
    }
    assert!(ai.enemies.is_empty());

    // 5. Post-demo 85: sets `flag(484)` and spawns dead corpses #15/#16 (`sub_type = 13`).
    let mut effects2 = CampaignEffects::default();
    apply_post_demo_stage_flags(85, &mut sim.scenario.flags);
    apply_post_demo_stage_effects(85, &mut sim, &mut effects2);
    assert!(sim.scenario.flags.get(STG44_FLAG_TWIN_PH_DEFEATED));
    assert_eq!(
        effects2.scripted_enemy_spawns.as_slice(),
        &STG44_TWIN_PH_DEAD_SPAWNS
    );
    for spawn in &effects2.scripted_enemy_spawns {
        ai.apply_scripted_enemy_spawn(spawn);
    }
    assert_eq!(ai.enemies.len(), 2);
    for e in &ai.enemies {
        match &e.controller {
            ActiveEnemy::TwinPyramidHead(t) => assert_eq!(t.state, OniState::Dead),
            other => panic!("expected TwinPyramidHead corpse, got {other:?}"),
        }
    }
}
