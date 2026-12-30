//! Species SFX tests (Part 2): Pyramid Head (+ wall clang `0x3eeb`), Twin PH, Flesh Lips,
//! Eddie, Mary Boss (including live `AiSubsystem` single-emission check), and Room Insects.

use glam::Vec3;

use super::set_actor_clip_frame;
use crate::ai::active_enemy::ActiveEnemy;
use crate::ai::creatures::anim::{
    EddieBossAnimClips, FleshLipsAnimClips, PyramidHeadAnimClips, TwinPyramidHeadAnimClips,
};
use crate::ai::creatures::eddie::{EdbState, EddieController};
use crate::ai::creatures::flesh_lips::{FleshLipsController, IkeState};
use crate::ai::creatures::insects::{InsectState, RoomInsectController};
use crate::ai::creatures::mary::MaryBossController;
use crate::ai::creatures::pyramid_head::{PyramidHeadController, RedState};
use crate::ai::creatures::twin_pyramid_head::{OniState, TwinPyramidHeadController};
use crate::ai::enemy_actor::EnemyActor;
use crate::ai::sensory::DifficultyLevel;
use crate::ai::sfx::ambient::*;
use crate::ai::sfx::footsteps::*;
use crate::ai::sfx::{step_enemy_sfx, EnemySfxKind};
use crate::ai::AiSubsystem;
use crate::collision::{CollisionWorld, DynamicWall};
use crate::combat::{CombatArena, CombatInputSnapshot};

#[test]
fn species_pyramid_head_twin_ph_flesh_lips_eddie_sfx() {
    let mut rng = 0x55aa_1357u32;
    let player = Vec3::ZERO;
    let mut out = Vec::new();
    let dt = 1.0 / 60.0;

    // 7. Pyramid Head: far walk (> 5000 mm) emits even-offset 3D step (`0x3ee4|0x3ee6|0x3ee8`).
    let mut red = EnemyActor::new(ActiveEnemy::PyramidHead(PyramidHeadController::new(
        7,
        Vec3::new(6000.0, 0.0, 0.0),
        0.0,
    )));
    set_actor_clip_frame(&mut red, PyramidHeadAnimClips::WALK, 1);
    step_enemy_sfx(
        &mut red, 7, player, false, false, None, &mut rng, dt, &mut out,
    );
    set_actor_clip_frame(&mut red, PyramidHeadAnimClips::WALK, 2);
    step_enemy_sfx(
        &mut red, 7, player, false, false, None, &mut rng, dt, &mut out,
    );
    assert!(out
        .iter()
        .any(|e| { matches!(e.se_id, 0x3ee4 | 0x3ee6 | 0x3ee8) && e.is_3d && e.volume == 1.0 }));
    out.clear();

    // 8. Twin PH: dry 2D walk (`!0x1000`) uses retail PC `0.8`, spear spin frames 5 & 20 -> `0x3eed`.
    let mut oni = EnemyActor::new(ActiveEnemy::TwinPyramidHead(
        TwinPyramidHeadController::new(
            8,
            Vec3::new(1000.0, 0.0, 0.0),
            0.0,
            0,
            DifficultyLevel::Normal,
        ),
    ));
    oni.is_3d_sound_priority = false;
    set_actor_clip_frame(&mut oni, TwinPyramidHeadAnimClips::WALK, 21);
    step_enemy_sfx(
        &mut oni, 40, player, false, false, None, &mut rng, dt, &mut out,
    );
    set_actor_clip_frame(&mut oni, TwinPyramidHeadAnimClips::WALK, 22);
    step_enemy_sfx(
        &mut oni, 40, player, false, false, None, &mut rng, dt, &mut out,
    );
    assert!(out
        .iter()
        .any(|e| e.se_id == SE_ONI_STEP && !e.is_3d && e.volume == 0.8));
    out.clear();

    if let ActiveEnemy::TwinPyramidHead(c) = &mut oni.controller {
        c.state = OniState::Attack;
    }
    set_actor_clip_frame(&mut oni, TwinPyramidHeadAnimClips::SPIN_LOOP, 4);
    step_enemy_sfx(
        &mut oni, 40, player, false, false, None, &mut rng, dt, &mut out,
    );
    set_actor_clip_frame(&mut oni, TwinPyramidHeadAnimClips::SPIN_LOOP, 5);
    step_enemy_sfx(
        &mut oni, 40, player, false, false, None, &mut rng, dt, &mut out,
    );
    assert!(out
        .iter()
        .any(|e| e.se_id == SE_ONI_SPEAR_SPIN && !e.is_3d && e.volume == 1.0));
    out.clear();
    set_actor_clip_frame(&mut oni, TwinPyramidHeadAnimClips::SPIN_LOOP, 19);
    step_enemy_sfx(
        &mut oni, 40, player, false, false, None, &mut rng, dt, &mut out,
    );
    set_actor_clip_frame(&mut oni, TwinPyramidHeadAnimClips::SPIN_LOOP, 20);
    step_enemy_sfx(
        &mut oni, 40, player, false, false, None, &mut rng, dt, &mut out,
    );
    assert!(out
        .iter()
        .any(|e| e.se_id == SE_ONI_SPEAR_SPIN && !e.is_3d && e.volume == 1.0));
    out.clear();

    // 9. Flesh Lips: swing voice on Swing entry, choke while grappling, and signs timer.
    let mut ike = EnemyActor::new(ActiveEnemy::FleshLips(FleshLipsController::new(
        9,
        Vec3::ZERO,
        0.0,
        DifficultyLevel::Normal,
    )));
    if let ActiveEnemy::FleshLips(c) = &mut ike.controller {
        c.state = IkeState::Swing;
    }
    ike.is_grappling_player = true;
    set_actor_clip_frame(&mut ike, FleshLipsAnimClips::GRAB_DESCEND, 0);
    step_enemy_sfx(
        &mut ike, 18, player, false, false, None, &mut rng, dt, &mut out,
    );
    assert!(out
        .iter()
        .any(|e| (SE_IKE_SWING_BASE..=SE_IKE_SWING_BASE + 3).contains(&e.se_id)));
    assert!(out
        .iter()
        .any(|e| (SE_IKE_CHOKE_BASE..=SE_IKE_CHOKE_BASE + 1).contains(&e.se_id)));
    assert!(out
        .iter()
        .any(|e| (SE_IKE_SIGNS_BASE..=SE_IKE_SIGNS_BASE + 5).contains(&e.se_id)));
    out.clear();

    // 10. Eddie: walk step frame 7, reload `0.5` frame 21, death Stop x4 + Call(0x471f).
    let mut edb = EnemyActor::new(ActiveEnemy::Eddie(EddieController::new(
        10,
        Vec3::ZERO,
        0.0,
        false,
        DifficultyLevel::Normal,
    )));
    set_actor_clip_frame(&mut edb, EddieBossAnimClips::WALK, 6);
    step_enemy_sfx(
        &mut edb, 27, player, false, false, None, &mut rng, dt, &mut out,
    );
    set_actor_clip_frame(&mut edb, EddieBossAnimClips::WALK, 7);
    step_enemy_sfx(
        &mut edb, 27, player, false, false, None, &mut rng, dt, &mut out,
    );
    assert!(out.iter().any(|e| e.se_id == SE_EDB_STEP));
    out.clear();

    set_actor_clip_frame(&mut edb, EddieBossAnimClips::RELOAD_TURN, 20);
    step_enemy_sfx(
        &mut edb, 27, player, false, false, None, &mut rng, dt, &mut out,
    );
    set_actor_clip_frame(&mut edb, EddieBossAnimClips::RELOAD_TURN, 21);
    step_enemy_sfx(
        &mut edb, 27, player, false, false, None, &mut rng, dt, &mut out,
    );
    assert!(out
        .iter()
        .any(|e| e.se_id == SE_EDB_RELOAD && !e.is_3d && e.volume == 0.5));
    out.clear();

    if let ActiveEnemy::Eddie(c) = &mut edb.controller {
        c.state = EdbState::Dead;
        c.stats.health = 0.0;
    }
    step_enemy_sfx(
        &mut edb, 27, player, false, false, None, &mut rng, dt, &mut out,
    );
    for stop_id in SE_EDB_DEATH_STOP_IDS {
        assert!(out
            .iter()
            .any(|e| e.kind == EnemySfxKind::Stop && e.se_id == stop_id));
    }
    assert!(out
        .iter()
        .any(|e| e.kind == EnemySfxKind::Call && e.se_id == SE_EDB_DEATH));
}

#[test]
fn pyramid_head_great_knife_wall_clang_emits_0x3eeb_once() {
    let mut arena = CombatArena::new();
    arena.ai.enemies.clear();
    arena.player_position = Vec3::new(0.0, 0.0, 4000.0);
    let mut red = PyramidHeadController::new(11, Vec3::ZERO, 0.0);
    red.state = RedState::Attack;
    red.active_attack_id = Some(50);
    let mut actor = EnemyActor::new(ActiveEnemy::PyramidHead(red));
    let clip = PyramidHeadAnimClips::KNIFE_SWING;
    actor.anim_mut().restart_transition_to(
        crate::ai::creatures::anim::CreatureAnimStateKind::AttackPrimary,
        clip,
        0.0,
        Some((
            PyramidHeadAnimClips::ATTACK_HIT_START,
            PyramidHeadAnimClips::ATTACK_HIT_END,
        )),
        None,
    );
    let blend_dur = actor.anim().transition_duration();
    actor.anim_mut().update(blend_dur, 0.0);
    actor.anim_mut().update((22.0 + 0.1) / clip.fps, 0.0);
    arena.ai.enemies.push(actor);

    let mut world = CollisionWorld::default();
    world.dynamic_walls.push(DynamicWall::new(
        -1000.0, 400.0, 1000.0, 400.0, -2000.0, 200.0, 1,
    ));

    arena.tick_with_collision_input(CombatInputSnapshot::default(), Some(&world), 0.0);
    let clang_count_1 = arena
        .pending_enemy_sfx
        .iter()
        .filter(|e| e.kind == EnemySfxKind::Call && e.se_id == SE_RED_KNIFE_CLANG)
        .count();
    assert_eq!(clang_count_1, 1);

    arena.pending_enemy_sfx.clear();
    arena.tick_with_collision_input(CombatInputSnapshot::default(), Some(&world), 0.0);
    let clang_count_2 = arena
        .pending_enemy_sfx
        .iter()
        .filter(|e| e.kind == EnemySfxKind::Call && e.se_id == SE_RED_KNIFE_CLANG)
        .count();
    assert_eq!(clang_count_2, 0);
}

#[test]
fn mary_boss_and_room_insects_sfx_and_live_single_emission() {
    let mut rng = 0x2468_ace0u32;
    let player = Vec3::ZERO;
    let mut out = Vec::new();
    let dt = 1.0 / 60.0;

    // 11. Mary Phase 1: 60-tick `0x49ae..=0x49b1` @ `0.4`, only `0x49ae` is 3D.
    let mut mary_p1 = EnemyActor::new(ActiveEnemy::MaryBoss(MaryBossController::new(
        12,
        Vec3::new(0.0, 0.0, 1000.0),
        0.0,
        false,
        DifficultyLevel::Normal,
    )));
    for _ in 0..16 {
        mary_p1.sound.signs_timer_ticks = 0.0;
        out.clear();
        step_enemy_sfx(
            &mut mary_p1,
            41,
            player,
            false,
            false,
            None,
            &mut rng,
            dt,
            &mut out,
        );
        assert_eq!(out.len(), 1);
        let ev = out[0];
        assert!((SE_BOS_SIGNS_BASE..=SE_BOS_SIGNS_BASE + 3).contains(&ev.se_id));
        assert_eq!(ev.volume, 0.4);
        assert_eq!(ev.is_3d, ev.se_id == SE_BOS_SIGNS_BASE);
    }

    // Mary Phase 2: `0x4277` @ `0.9` 2D.
    let mut mary_p2 = EnemyActor::new(ActiveEnemy::MaryBoss(MaryBossController::new(
        13,
        Vec3::new(0.0, 0.0, 1000.0),
        0.0,
        true,
        DifficultyLevel::Normal,
    )));
    out.clear();
    step_enemy_sfx(
        &mut mary_p2,
        41,
        player,
        false,
        false,
        None,
        &mut rng,
        dt,
        &mut out,
    );
    assert_eq!(out.len(), 1);
    assert_eq!(out[0].se_id, SE_BOS_PHASE2);
    assert_eq!(out[0].volume, 0.9);
    assert!(!out[0].is_3d);

    // Live `AiSubsystem::update` check: zero duplicate Mary SFX timers/emissions.
    for is_p2 in [false, true] {
        let mut ai = AiSubsystem {
            stage_id: 41,
            ..AiSubsystem::default()
        };
        ai.enemies.push(EnemyActor::new(ActiveEnemy::MaryBoss(
            MaryBossController::new(
                14,
                Vec3::new(0.0, 0.0, 1500.0),
                0.0,
                is_p2,
                DifficultyLevel::Normal,
            ),
        )));
        ai.update(player, 0.0, true, false, false, dt);
        let count = ai
            .pending_sfx_events
            .iter()
            .filter(|e| {
                if is_p2 {
                    e.se_id == SE_BOS_PHASE2
                } else {
                    (SE_BOS_SIGNS_BASE..=SE_BOS_SIGNS_BASE + 3).contains(&e.se_id)
                }
            })
            .count();
        assert_eq!(
            count, 1,
            "expected single Mary SFX emission (phase2={is_p2})"
        );
    }

    // 12. Room Insects: Approach Call(1.0, 3D) -> Attack PosChange(1.0) -> despawn_all Stop.
    let mut ins = EnemyActor::new(ActiveEnemy::RoomInsect(RoomInsectController::new(
        15,
        Vec3::new(200.0, 0.0, 0.0),
        0.0,
        true,
    )));
    if let ActiveEnemy::RoomInsect(c) = &mut ins.controller {
        c.state = InsectState::Approach;
    }
    out.clear();
    step_enemy_sfx(
        &mut ins, 41, player, false, true, None, &mut rng, dt, &mut out,
    );
    assert_eq!(out.len(), 1);
    assert_eq!(out[0].kind, EnemySfxKind::Call);
    assert_eq!(out[0].se_id, SE_INSECT_BUZZ);
    assert_eq!(out[0].volume, 1.0);
    assert!(out[0].is_3d);

    if let ActiveEnemy::RoomInsect(c) = &mut ins.controller {
        c.state = InsectState::Attack;
    }
    out.clear();
    step_enemy_sfx(
        &mut ins, 41, player, false, true, None, &mut rng, dt, &mut out,
    );
    assert_eq!(out.len(), 1);
    assert_eq!(out[0].kind, EnemySfxKind::PosChange);
    assert_eq!(out[0].se_id, SE_INSECT_BUZZ);
    assert_eq!(out[0].volume, 1.0);

    // Live `AiSubsystem::update` despawn_all emits Stop(0x49b2) exactly once even when loop was active.
    let mut ai = AiSubsystem::default();
    let mut ins_live = RoomInsectController::new(16, Vec3::new(200.0, 0.0, 0.0), 0.0, true);
    ins_live.state = InsectState::Attack;
    ins_live.despawn_all = true;
    let mut ins_actor = EnemyActor::new(ActiveEnemy::RoomInsect(ins_live));
    ins_actor.sound.ins_loop_active = true;
    ai.enemies.push(ins_actor);
    ai.update(player, 0.0, true, false, false, dt);
    let stop_count = ai
        .pending_sfx_events
        .iter()
        .filter(|e| e.kind == EnemySfxKind::Stop && e.se_id == SE_INSECT_BUZZ)
        .count();
    assert_eq!(
        stop_count, 1,
        "despawn_all must emit Stop(0x49b2) exactly once"
    );
}

#[test]
fn pyramid_head_stairwell_step_checks_is_boss_encounter_and_pos_z() {
    let mut rng = 0x1357_2468u32;
    let player = Vec3::ZERO;
    let mut out = Vec::new();
    let dt = 1.0 / 60.0;

    // 1. Boss encounter (`work+5 == 2`) with `pos.z > -1600.0` emits `0x3e94` and skips water.
    let mut red_hit = PyramidHeadController::new(20, Vec3::new(0.0, 0.0, -1500.0), 0.0);
    red_hit.is_boss_encounter = true;
    let mut actor_hit = EnemyActor::new(ActiveEnemy::PyramidHead(red_hit));
    set_actor_clip_frame(&mut actor_hit, PyramidHeadAnimClips::WALK, 1);
    step_enemy_sfx(
        &mut actor_hit,
        185,
        player,
        false,
        false,
        None,
        &mut rng,
        dt,
        &mut out,
    );
    set_actor_clip_frame(&mut actor_hit, PyramidHeadAnimClips::WALK, 2);
    step_enemy_sfx(
        &mut actor_hit,
        185,
        player,
        false,
        false,
        None,
        &mut rng,
        dt,
        &mut out,
    );
    assert!(out.iter().any(|e| e.se_id == SE_RED_STAIRWELL_STEP));
    assert!(!out
        .iter()
        .any(|e| e.se_id == crate::ai::sfx::SE_ENEMY_WATER_STEP));
    out.clear();

    // 2. Boss encounter with `pos.z <= -1600.0` must NOT emit `0x3e94`.
    let mut red_far_z = PyramidHeadController::new(21, Vec3::new(0.0, 0.0, -1700.0), 0.0);
    red_far_z.is_boss_encounter = true;
    let mut actor_far_z = EnemyActor::new(ActiveEnemy::PyramidHead(red_far_z));
    set_actor_clip_frame(&mut actor_far_z, PyramidHeadAnimClips::WALK, 1);
    step_enemy_sfx(
        &mut actor_far_z,
        185,
        player,
        false,
        false,
        None,
        &mut rng,
        dt,
        &mut out,
    );
    set_actor_clip_frame(&mut actor_far_z, PyramidHeadAnimClips::WALK, 2);
    step_enemy_sfx(
        &mut actor_far_z,
        185,
        player,
        false,
        false,
        None,
        &mut rng,
        dt,
        &mut out,
    );
    assert!(!out.iter().any(|e| e.se_id == SE_RED_STAIRWELL_STEP));
    out.clear();

    // 3. Non-boss PH with `sub_state == 2` and `pos.z > -1600.0` must NOT emit `0x3e94`.
    let mut red_non_boss = PyramidHeadController::new(22, Vec3::new(0.0, 0.0, 0.0), 0.0);
    red_non_boss.is_boss_encounter = false;
    red_non_boss.sub_state = 2;
    let mut actor_non_boss = EnemyActor::new(ActiveEnemy::PyramidHead(red_non_boss));
    set_actor_clip_frame(&mut actor_non_boss, PyramidHeadAnimClips::WALK, 1);
    step_enemy_sfx(
        &mut actor_non_boss,
        185,
        player,
        false,
        false,
        None,
        &mut rng,
        dt,
        &mut out,
    );
    set_actor_clip_frame(&mut actor_non_boss, PyramidHeadAnimClips::WALK, 2);
    step_enemy_sfx(
        &mut actor_non_boss,
        185,
        player,
        false,
        false,
        None,
        &mut rng,
        dt,
        &mut out,
    );
    assert!(!out.iter().any(|e| e.se_id == SE_RED_STAIRWELL_STEP));
}
