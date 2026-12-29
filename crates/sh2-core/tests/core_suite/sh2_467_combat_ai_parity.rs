//! Deterministic golden-vector tests for **SH2-467**:
//! - `GrappleSession` breakout flinch timers and player release clip timings derived from
//!   `creature_breakout_clip` and `active_player_clip()` (no hardcoded `0.5` / `18.0`).
//! - `EnemyActor::receive_hit` (`enemy_actor/damage.rs`, `boss_damage.rs`) and creature
//!   controller `receive_hit` (`lying_figure`, `mannequin`, `nurse`) derive `flinch_timer` from
//!   the resolved `enGetDamageMotion` / `FLINCH` clip duration (`en*CtrlDamage`
//!   `*(int *)(work + 0x14) == -1 && hitback_speed == 0.0`).
//! - `CombatController::process_struggle_inputs` clears `anim_ended` and applies exact
//!   `resolve_combat_clip_timing` values via `apply_clip_timing()` (`JamesBasicClips::HURT`).

use glam::Vec3;
use sh2_core::ai::creatures::abstract_daddy::AbstractDaddyController;
use sh2_core::ai::creatures::anim::{LyingFigureAnimClips, MannequinAnimClips, NurseAnimClips};
use sh2_core::ai::creatures::flesh_lips::FleshLipsController;
use sh2_core::ai::creatures::lying_figure::LyingFigureController;
use sh2_core::ai::creatures::mannequin::MannequinController;
use sh2_core::ai::creatures::mary::MaryBossController;
use sh2_core::ai::creatures::nurse::NurseController;
use sh2_core::ai::creatures::pyramid_head::PyramidHeadController;
use sh2_core::ai::creatures::{
    relative_hit_angle_rad, resolve_enemy_reaction_clip, CreatureStats, EnemyReactionKind,
};
use sh2_core::ai::sensory::DifficultyLevel;
use sh2_core::ai::{ActiveEnemy, EnemyActor};
use sh2_core::animation::{JamesBasicClips, JamesStageClips};
use sh2_core::combat::attack_list::ATK_HANDGUN;
use sh2_core::combat::grapple::{
    GrapplePhase, GrappleSession, SPEC_ABSTRACT_DADDY, SPEC_FLESH_LIPS, SPEC_MARY_BOSS,
    SPEC_MARY_MOTH_SWARM, SPEC_PYRAMID_HEAD,
};
use sh2_core::combat::{CombatController, CombatMode};

fn make_grapple_enemy(kind: &str) -> EnemyActor {
    let pos = Vec3::new(0.0, 0.0, 200.0);
    let yaw = std::f32::consts::PI;
    match kind {
        "ike" => EnemyActor::new(ActiveEnemy::FleshLips(FleshLipsController::new(
            1,
            pos,
            yaw,
            DifficultyLevel::Normal,
        ))),
        "pap" => EnemyActor::new(ActiveEnemy::AbstractDaddy(AbstractDaddyController::new(
            2,
            pos,
            yaw,
            true,
            DifficultyLevel::Normal,
        ))),
        "bos" | "bos_moth" => EnemyActor::new(ActiveEnemy::MaryBoss(MaryBossController::new(
            3,
            pos,
            yaw,
            false,
            DifficultyLevel::Normal,
        ))),
        "red" => EnemyActor::new(ActiveEnemy::PyramidHead(PyramidHeadController::new(
            4, pos, yaw,
        ))),
        _ => unreachable!(),
    }
}

fn set_enemy_active_attack(enemy: &mut EnemyActor, attack_id: u16) {
    match &mut enemy.controller {
        ActiveEnemy::FleshLips(e) => e.active_attack_id = Some(attack_id),
        ActiveEnemy::AbstractDaddy(e) => e.active_attack_id = Some(attack_id),
        ActiveEnemy::MaryBoss(e) => e.active_attack_id = Some(attack_id),
        ActiveEnemy::PyramidHead(e) => e.active_attack_id = Some(attack_id),
        _ => unreachable!(),
    }
}

#[test]
fn golden_sh2_467_grapple_breakout_uses_clip_durations_and_frame_counts() {
    let cases = [
        ("ike", SPEC_FLESH_LIPS, 30.0_f32),
        ("pap", SPEC_ABSTRACT_DADDY, 15.0_f32),
        ("bos", SPEC_MARY_BOSS, 15.0_f32),
        ("bos_moth", SPEC_MARY_MOTH_SWARM, 23.0_f32),
        ("red", SPEC_PYRAMID_HEAD, 30.0_f32),
    ];

    for (kind, spec, expected_player_frames) in cases {
        let expected_enemy_flinch = spec
            .creature_breakout_clip
            .expect("breakout clip present")
            .duration_seconds();

        // 1. Holding -> BreakingOut path (`GrappleSession::update`).
        let mut enemy = make_grapple_enemy(kind);
        set_enemy_active_attack(&mut enemy, spec.strike_id as u16);
        let mut player = CombatController::new(false, false);
        let mut player_yaw = 0.0;
        let mut session = GrappleSession::initiate_from_hit(
            0,
            &mut enemy,
            &mut player,
            Vec3::ZERO,
            &mut player_yaw,
            2,
        )
        .expect("initiate grapple");
        session.phase = GrapplePhase::Holding;
        session.struggle_gauge = 0.0;
        player.struggle_meter = 0.0;
        let mut enemies = [enemy];
        session.update(
            1.0 / 30.0,
            &mut player,
            &mut enemies,
            Vec3::ZERO,
            player_yaw,
        );
        assert_eq!(session.phase, GrapplePhase::BreakingOut, "{kind}");
        assert!(
            (enemies[0].stats().flinch_timer - expected_enemy_flinch).abs() < 1e-6,
            "{kind}: got {}, expected {expected_enemy_flinch}",
            enemies[0].stats().flinch_timer
        );

        // 2. Direct `trigger_breakout_recoil` path while `player.mode == CombatMode::Held`.
        let mut enemy2 = make_grapple_enemy(kind);
        set_enemy_active_attack(&mut enemy2, spec.strike_id as u16);
        let mut player2 = CombatController::new(false, false);
        player2.anim_ended = true;
        player2.anim_speed = 4096.0;
        player2.clip_length = 99.0;
        let mut player_yaw2 = 0.0;
        let mut session2 = GrappleSession::initiate_from_hit(
            0,
            &mut enemy2,
            &mut player2,
            Vec3::ZERO,
            &mut player_yaw2,
            2,
        )
        .expect("initiate grapple recoil");
        session2.trigger_breakout_recoil(&mut player2, &mut enemy2, player_yaw2);
        assert!(
            (enemy2.stats().flinch_timer - expected_enemy_flinch).abs() < 1e-6,
            "{kind} recoil: got {}, expected {expected_enemy_flinch}",
            enemy2.stats().flinch_timer
        );
        assert_eq!(player2.mode, CombatMode::Hurt, "{kind}");
        assert!(!player2.anim_ended, "{kind}");
        assert_eq!(player2.clip_length, expected_player_frames, "{kind}");
        assert_eq!(player2.anim_speed, 1024.0, "{kind}");
    }

    // Abstract Daddy rear grab uses `ABSTRACT_DADDY_BACK_RELEASE` (15 frames @ 15 fps).
    let mut pap = make_grapple_enemy("pap");
    set_enemy_active_attack(&mut pap, SPEC_ABSTRACT_DADDY.strike_id as u16);
    let mut player = CombatController::new(false, false);
    let mut player_yaw = std::f32::consts::PI; // facing same direction -> rear grab
    let mut session =
        GrappleSession::initiate_from_hit(0, &mut pap, &mut player, Vec3::ZERO, &mut player_yaw, 2)
            .expect("initiate rear pap grapple");
    assert!(session.is_rear);
    session.trigger_breakout_recoil(&mut player, &mut pap, player_yaw);
    assert_eq!(
        player.clip_length,
        JamesStageClips::ABSTRACT_DADDY_BACK_RELEASE.frame_count() as f32
    );
    assert_eq!(player.anim_speed, 1024.0);
}

#[test]
fn golden_sh2_467_enemy_receive_hit_sets_resolved_flinch_clip_duration() {
    let dir_xz = [0.0_f32, 1.0_f32];
    let actors = [
        (
            "scu",
            EnemyActor::new(ActiveEnemy::LyingFigure(LyingFigureController::new(
                1,
                Vec3::ZERO,
                0.0,
                DifficultyLevel::Normal,
            ))),
        ),
        (
            "mkn",
            EnemyActor::new(ActiveEnemy::Mannequin(MannequinController::new(
                2,
                Vec3::ZERO,
                0.0,
                DifficultyLevel::Normal,
            ))),
        ),
        (
            "nse",
            EnemyActor::new(ActiveEnemy::Nurse(NurseController::new(
                3,
                Vec3::ZERO,
                0.0,
                DifficultyLevel::Normal,
            ))),
        ),
        (
            "pap_boss",
            EnemyActor::new(ActiveEnemy::AbstractDaddy(AbstractDaddyController::new(
                4,
                Vec3::ZERO,
                0.0,
                true,
                DifficultyLevel::Normal,
            ))),
        ),
    ];

    for (label, mut actor) in actors {
        let species = actor.species();
        let rel_angle = relative_hit_angle_rad(dir_xz, actor.yaw());
        let (expected_clip, _) = resolve_enemy_reaction_clip(
            species,
            EnemyReactionKind::Flinch,
            ATK_HANDGUN.id,
            rel_angle,
            actor.lie_dir,
        );
        let expected_secs = expected_clip.duration_seconds();
        assert!(
            (expected_secs - 0.5).abs() > 1e-3,
            "{label}: expected clip duration should differ from legacy hardcoded 0.5s"
        );
        actor.receive_hit_with_overflow_and_rng(&ATK_HANDGUN, dir_xz, DifficultyLevel::Normal, 0.0);
        assert!(
            (actor.stats().flinch_timer - expected_secs).abs() < 1e-6,
            "{label}: got {}, expected {expected_secs}",
            actor.stats().flinch_timer
        );
    }

    // Direct controller `receive_hit` uses each species' FLINCH clip (not 0.5 or 0.0).
    let mut scu = LyingFigureController::new(10, Vec3::ZERO, 0.0, DifficultyLevel::Normal);
    scu.receive_hit(50.0, 10.0, 0.0);
    assert!(
        (scu.stats.flinch_timer - LyingFigureAnimClips::FLINCH.duration_seconds()).abs() < 1e-6
    );

    let mut mkn = MannequinController::new(11, Vec3::ZERO, 0.0, DifficultyLevel::Normal);
    mkn.receive_hit(50.0, 10.0, 0.0);
    assert!((mkn.stats.flinch_timer - MannequinAnimClips::FLINCH.duration_seconds()).abs() < 1e-6);

    let mut nse = NurseController::new(12, Vec3::ZERO, 0.0, DifficultyLevel::Normal);
    nse.receive_hit(50.0, 10.0, 0.0);
    assert!((nse.stats.flinch_timer - NurseAnimClips::FLINCH.duration_seconds()).abs() < 1e-6);

    // `CreatureStats::take_damage_directed` itself no longer injects hardcoded `0.5`.
    let mut raw = CreatureStats::new(700.0, 285.0, 0.0);
    assert!(!raw.take_damage_directed(50.0, 10.0, [0.0, 1.0], 0.0));
    assert_eq!(raw.flinch_timer, 0.0);
}

#[test]
fn golden_sh2_467_process_struggle_inputs_uses_apply_clip_timing() {
    let mut player = CombatController::new(false, false);
    player.mode = CombatMode::Held;
    player.struggle_meter = 1.0 / 30.0;
    player.anim_ended = true;
    player.clip_length = 999.0;
    player.anim_speed = 4096.0;

    player.process_struggle_inputs(1, 1.0 / 30.0, false);

    assert_eq!(player.mode, CombatMode::Hurt);
    assert!(!player.anim_ended);
    assert_eq!(
        player.clip_length,
        JamesBasicClips::HURT.frame_count() as f32
    );
    assert_eq!(player.anim_speed, 1024.0);
}
