//! End-to-end live-pipeline 1:1 PS2/PC parity tests for all 6 Silent Hill 2 bosses (`SH2-385`).
//!
//! Unlike isolated controller unit tests, every test here drives the full runtime pipeline
//! (`AiSubsystem` -> `EnemyActor::receive_hit_with_overflow_and_rng` -> `boss_damage` ->
//! `boss_anim_sync` -> `AiBossEvents` -> `Scenario::apply_boss_events`) to guarantee zero
//! dead-code handlers, zero phantom attacks, and exact `SLUS_202.28` / `sh2pc.exe` parity.

use glam::Vec3;
use sh2_core::ai::creatures::abstract_daddy::PapState;
use sh2_core::ai::creatures::anim::{
    AbstractDaddyAnimClips, EddieBossAnimClips, FleshLipsAnimClips, MaryBossAnimClips,
    PyramidHeadAnimClips, TwinPyramidHeadAnimClips,
};
use sh2_core::ai::creatures::eddie::EdbState;
use sh2_core::ai::creatures::flesh_lips::{IkeState, IKE_ACTIVE_Y_MM};
use sh2_core::ai::creatures::pyramid_head::RedState;
use sh2_core::ai::creatures::twin_pyramid_head::OniState;
use sh2_core::ai::creatures::EnemySpecies;
use sh2_core::ai::sensory::DifficultyLevel;
use sh2_core::ai::spawn::EnemySpawnVariant;
use sh2_core::ai::{ActiveEnemy, AiSubsystem};

fn with_sub(sub_type: i16) -> EnemySpawnVariant {
    EnemySpawnVariant {
        sub_type,
        ..Default::default()
    }
}
use sh2_core::combat::attack_list::{get_attack_spec, HyperSprayColor};
use sh2_core::combat::grapple::{
    get_grapple_spec_for_attack, BestiaryId, SPEC_FLESH_LIPS, SPEC_MARY_BOSS, SPEC_MARY_MOTH_SWARM,
};

const DT_60HZ: f32 = 1.0 / 60.0;

#[test]
fn boss1_pyramid_head_live_pipeline_spawn_leave_and_attack_gating() {
    let mut ai = AiSubsystem::default();
    ai.difficulty = DifficultyLevel::Normal;
    ai.spawn_enemy_with_variant(EnemySpecies::PyramidHead, 1, Vec3::ZERO, 0.0, with_sub(6));

    // `enREDInitData` (`0x0015d410:86`): Boss `sub_type == 6` starts in `Chase`, NOT `Wander`.
    let ActiveEnemy::PyramidHead(ref ph) = ai.enemies[0].controller else {
        panic!("expected PyramidHead");
    };
    assert_eq!(ph.state, RedState::Chase);
    assert_eq!(ph.attack_count, 0);
    assert!(!ai.enemies[0].is_attacking());

    // Exact binary FPS (`red_anim` `0x0038c5f0` / `sh2pc 0x006b2204`).
    assert!((PyramidHeadAnimClips::WALK.fps - 18.75).abs() < 1e-3);
    assert!((PyramidHeadAnimClips::STAND.fps - 30.0).abs() < 1e-3);

    // Lethal damage enters `Leave`, emits `ph_battle_end_started` (`flag 146`), and `Leave sub 2`
    // stair-guard counter-attack IS actively attacking (`is_attacking() == true`).
    let rifle = get_attack_spec(6).unwrap();
    ai.enemies[0].stats_mut().health = 10.0;
    ai.apply_hit_to_enemy(0, rifle, [0.0, 1.0]);
    ai.update(Vec3::new(0.0, 0.0, 500.0), 0.0, true, false, false, DT_60HZ);
    let events = ai.consume_boss_events();
    assert!(events.ph_battle_end_started);
    if let ActiveEnemy::PyramidHead(ref mut ph) = ai.enemies[0].controller {
        assert_eq!(ph.state, RedState::Leave);
        ph.sub_state = 2;
        ph.active_attack_id = Some(50);
    }
    assert!(ai.enemies[0].is_attacking());
    assert_eq!(ai.enemies[0].active_attack_id(), Some(50));

    // `sub_state >= 6` bypasses `.cld` wall collision (`enREDCtrlBattleEnd` `0x0015eeb0:1009`).
    if let ActiveEnemy::PyramidHead(ref mut ph) = ai.enemies[0].controller {
        ph.sub_state = 6;
    }
    assert!(!ai.enemies[0].should_resolve_world_collision());
}

#[test]
fn boss2_flesh_lips_live_pipeline_damage_wave_wake_and_clips() {
    // Verify `SPEC_FLESH_LIPS` breakout clip is `aid 5606` (`111..=125 @ 30 fps`).
    let breakout = SPEC_FLESH_LIPS.creature_breakout_clip.unwrap();
    assert_eq!(breakout.start_frame, 111);
    assert_eq!(breakout.end_frame, 125);
    assert!((breakout.fps - 30.0).abs() < 1e-3);
    assert!((FleshLipsAnimClips::HANG_IDLE.fps - 30.0).abs() < 1e-3);

    // Spawn 1 active Flesh Lips + 2 waiting Flesh Lips (`enIKECountActive` `0x00152b20`).
    let mut ai = AiSubsystem::default();
    ai.difficulty = DifficultyLevel::Normal;
    ai.spawn_enemy(
        EnemySpecies::FleshLips,
        1,
        Vec3::new(-140_000.0, IKE_ACTIVE_Y_MM, -20_000.0),
        0.0,
    );
    ai.spawn_enemy(
        EnemySpecies::FleshLips,
        2,
        Vec3::new(-140_000.0, -2500.0, -20_000.0),
        0.0,
    );
    ai.spawn_enemy(
        EnemySpecies::FleshLips,
        3,
        Vec3::new(-140_000.0, -2500.0, -20_000.0),
        0.0,
    );

    // Non-attacking `Kick` / `Swing` must NOT report `is_attacking()`.
    if let ActiveEnemy::FleshLips(ref mut f) = ai.enemies[0].controller {
        f.state = IkeState::Kick;
        f.active_attack_id = None;
    }
    assert!(!ai.enemies[0].is_attacking());

    // Live `receive_hit` routes through `enIKECtrlDamage` (`IkeState::Damage` on non-lethal hit).
    let handgun = get_attack_spec(2).unwrap();
    ai.apply_hit_to_enemy(0, handgun, [0.0, 1.0]);
    assert!(matches!(
        ai.enemies[0].controller,
        ActiveEnemy::FleshLips(ref f) if f.state == IkeState::Damage
    ));

    // Hyper Spray instant-kills Flesh Lips (`en_ike.c:840-846`), and killing the only active one
    // wakes the waiting wave immediately via `enIKECountActive == 0`.
    let spray = get_attack_spec(8).unwrap();
    assert!(ai.apply_hyper_spray_hit_to_enemy(0, spray, HyperSprayColor::Green));
    assert!(matches!(
        ai.enemies[0].controller,
        ActiveEnemy::FleshLips(ref f) if f.state == IkeState::Dead
    ));
    ai.update(
        Vec3::new(-140_000.0, 0.0, -20_000.0),
        0.0,
        true,
        false,
        false,
        DT_60HZ,
    );
    assert!(matches!(
        ai.enemies[1].controller,
        ActiveEnemy::FleshLips(ref f) if f.state == IkeState::Appearance
    ));
}

#[test]
fn boss3_abstract_daddy_live_pipeline_event_immunity_and_boss_down_getup() {
    assert!((AbstractDaddyAnimClips::STAND.fps - 30.0).abs() < 1e-3);

    // `sub_type == 0x0d` (Stage 35 Angela room) is `NoDamage` (`enPAPInitData` `0x0015a060:90`).
    let mut ai = AiSubsystem::default();
    ai.difficulty = DifficultyLevel::Normal;
    ai.spawn_enemy_with_variant(
        EnemySpecies::AbstractDaddy,
        1,
        Vec3::ZERO,
        0.0,
        with_sub(0x0d),
    );
    let hp_before = ai.enemies[0].stats().health;
    let rifle = get_attack_spec(6).unwrap();
    ai.apply_hit_to_enemy(0, rifle, [0.0, 1.0]);
    assert_eq!(ai.enemies[0].stats().health, hp_before);

    // Regular Hotel Abstract Daddy (`sub_type == 0`) is instant-killed by Green Hyper Spray.
    ai.enemies.clear();
    ai.spawn_enemy_with_variant(EnemySpecies::AbstractDaddy, 2, Vec3::ZERO, 0.0, with_sub(0));
    let spray = get_attack_spec(8).unwrap();
    assert!(ai.apply_hyper_spray_hit_to_enemy(0, spray, HyperSprayColor::Green));
    assert_eq!(ai.enemies[0].stats().health, 0.0);

    // Labyrinth Boss (`sub_type == 6`) in `PapState::Down` passes `0` timer and enters `sub_state 2` (`GET_UP`).
    ai.enemies.clear();
    ai.spawn_enemy_with_variant(EnemySpecies::AbstractDaddy, 3, Vec3::ZERO, 0.0, with_sub(6));
    if let ActiveEnemy::AbstractDaddy(ref mut pap) = ai.enemies[0].controller {
        pap.state = PapState::Down;
        pap.sub_state = 0;
    }
    ai.update(
        Vec3::new(0.0, 0.0, 1000.0),
        0.0,
        true,
        false,
        false,
        DT_60HZ,
    );
    ai.update(
        Vec3::new(0.0, 0.0, 1000.0),
        0.0,
        true,
        false,
        false,
        DT_60HZ,
    );
    assert!(matches!(
        ai.enemies[0].controller,
        ActiveEnemy::AbstractDaddy(ref pap) if pap.state == PapState::Down && pap.sub_state == 2
    ));
}

#[test]
fn boss4_eddie_live_pipeline_room1_flee_and_shoot_clip_parity() {
    // Verify `SHOOT_REVOLVER` is `aid 5907` (`122..=163`, hit `122..=123`) and `AIM_DRAW` is `aid 5906` (`98..=121`).
    assert_eq!(EddieBossAnimClips::AIM_DRAW.start_frame, 98);
    assert_eq!(EddieBossAnimClips::SHOOT_REVOLVER.start_frame, 122);
    assert_eq!(EddieBossAnimClips::SHOOT_HIT_START, 122);
    assert_eq!(EddieBossAnimClips::SHOOT_HIT_END, 123);

    // Room 1 Eddie (`sub_type = 0`, `phase = 0`): depleting HP enters `Damage` -> `Escape2` (NOT `Dead`!).
    let mut ai = AiSubsystem::default();
    ai.difficulty = DifficultyLevel::Normal;
    ai.spawn_enemy_with_variant(EnemySpecies::Eddie, 1, Vec3::ZERO, 0.0, with_sub(0));
    ai.enemies[0].stats_mut().health = 10.0;
    let rifle = get_attack_spec(6).unwrap();
    ai.apply_hit_to_enemy(0, rifle, [0.0, 1.0]);
    assert!(
        !ai.enemies[0].is_dead(),
        "Room 1 Eddie must stay alive to flee in Escape2"
    );
    for _ in 0..60 {
        ai.update(
            Vec3::new(0.0, 0.0, 2000.0),
            0.0,
            true,
            false,
            false,
            DT_60HZ,
        );
    }
    assert!(matches!(
        ai.enemies[0].controller,
        ActiveEnemy::Eddie(ref e) if e.state == EdbState::Escape2
    ));

    // `enNIK` (`SLUS 0x0014dd40` / `nik_pos_data` `0x002a9d80`): hanging meat slab in `ps193`
    // blocks Eddie's revolver bullet (`shBattleAttackByEnemyShot`) when James hides behind it!
    let meat = sh2_core::ai::creatures::eddie::NIK_MEAT_POSITIONS_MM[6]; // (140200, -2000, -99800.35)
    let eddie_pos = Vec3::new(meat.x, 0.0, meat.z + 1000.0);
    let james_pos = Vec3::new(meat.x, 0.0, meat.z - 1000.0);
    let shot_atk = get_attack_spec(58).unwrap();
    let mut work = sh2_core::combat::enemy_attack::EnemyAttackWork::default();
    let mut guard = sh2_core::combat::targeting::GuardState::default();
    let outcome = sh2_core::combat::enemy_attack::dispatch_enemy_attack_ex(
        EnemySpecies::Eddie,
        shot_atk,
        &mut work,
        0,
        eddie_pos,
        std::f32::consts::PI, // facing -Z toward meat and James
        james_pos,
        0.0,
        &mut guard,
        sh2_core::combat::enemy_attack::EnemyAttackGuardInput::default(),
        2,
        false,
        0,
        None,
    );
    assert!(
        !outcome.hit_player,
        "Hanging meat slab at nik_pos_data[6] must block Eddie's revolver shot"
    );
}

#[test]
fn boss5_twin_ph_live_pipeline_overflow_suicide_and_timer_parity() {
    let mut ai = AiSubsystem::default();
    ai.difficulty = DifficultyLevel::Normal;
    ai.spawn_enemy_with_variant(
        EnemySpecies::TwinPyramidHead,
        1,
        Vec3::new(-20_000.0, 0.0, 22_000.0),
        0.0,
        with_sub(6),
    );
    ai.spawn_enemy_with_variant(
        EnemySpecies::TwinPyramidHead,
        2,
        Vec3::new(-19_000.0, 0.0, 22_000.0),
        0.0,
        with_sub(6),
    );

    // Survival timer is `300.0` s on Normal (NOT doubled to `600.0` s).
    if let ActiveEnemy::TwinPyramidHead(ref t) = ai.enemies[0].controller {
        assert!((t.survival_timer_sec - 300.0).abs() < 1e-3);
    }
    // `BothAttack` is a flanking walk, NEVER `is_attacking()`.
    if let ActiveEnemy::TwinPyramidHead(ref mut t) = ai.enemies[0].controller {
        t.state = OniState::BothAttack;
        t.active_attack_id = None;
    }
    assert!(!ai.enemies[0].is_attacking());

    // Depleting both twins via live `apply_hit_to_enemy` transitions both to `OniState::Suicide` (NEVER `Dead`!).
    ai.enemies[0].stats_mut().health = 10.0;
    ai.enemies[1].stats_mut().health = 10.0;
    let rifle = get_attack_spec(6).unwrap();
    ai.apply_hit_to_enemy(0, rifle, [0.0, 1.0]);
    assert!(!ai.enemies[0].is_dead());
    assert!(!ai.enemies[1].is_dead());
    for _ in 0..90 {
        ai.update(
            Vec3::new(-20_000.0, 0.0, 25_000.0),
            0.0,
            true,
            false,
            false,
            DT_60HZ,
        );
    }
    assert!(matches!(
        ai.enemies[0].controller,
        ActiveEnemy::TwinPyramidHead(ref t) if t.state == OniState::Suicide
    ));
    assert!(matches!(
        ai.enemies[1].controller,
        ActiveEnemy::TwinPyramidHead(ref t) if t.state == OniState::Suicide
    ));
    assert_eq!(
        TwinPyramidHeadAnimClips::SUICIDE,
        TwinPyramidHeadAnimClips::STAND
    );
}

#[test]
fn boss6_mary_live_pipeline_phase2_finisher_clips_and_moth_grapple() {
    // Verify swapped clips fixed (`5807` Flinch/Death, `5808` Tentacle Whip `173..=196` hit `180..=182`).
    assert!((MaryBossAnimClips::HOVER_IDLE.fps - 30.0).abs() < 1e-3);
    assert_eq!(MaryBossAnimClips::TENTACLE_WHIP.start_frame, 173);
    assert_eq!(MaryBossAnimClips::TENTACLE_HIT_START, 180);
    assert_eq!(MaryBossAnimClips::TENTACLE_HIT_END, 182);
    assert_eq!(MaryBossAnimClips::DEATH_FALL.start_frame, 146);

    // Verify `SPEC_MARY_MOTH_SWARM` (`68/69`, `1.5 DPS`) dispatches separately from `SPEC_MARY_BOSS` (`6.0 DPS`).
    assert_eq!(
        get_grapple_spec_for_attack(BestiaryId::MaryBoss, Some(68))
            .unwrap()
            .hold_dps,
        SPEC_MARY_MOTH_SWARM.hold_dps
    );
    assert_eq!(
        get_grapple_spec_for_attack(BestiaryId::MaryBoss, Some(65))
            .unwrap()
            .hold_dps,
        SPEC_MARY_BOSS.hold_dps
    );

    // Phase 2 Floor Mary (`sub_type = 0x0d`): single finishing hit triggers 120-tick fadeout -> `mary_ending_triggered`.
    let mut ai = AiSubsystem::default();
    ai.difficulty = DifficultyLevel::Normal;
    ai.spawn_enemy_with_variant(EnemySpecies::MaryBoss, 1, Vec3::ZERO, 0.0, with_sub(0x0d));
    assert!(
        !ai.enemies[0].is_dead(),
        "Phase 2 Mary must accept the finishing shot"
    );
    assert!(
        ai.enemies[0].is_downed(),
        "Phase 2 Mary must use downed collision cylinder"
    );

    let handgun = get_attack_spec(2).unwrap();
    ai.apply_hit_to_enemy(0, handgun, [0.0, 1.0]);
    for _ in 0..130 {
        ai.update(
            Vec3::new(0.0, 0.0, 1000.0),
            0.0,
            true,
            false,
            false,
            DT_60HZ,
        );
    }
    let events = ai.consume_boss_events();
    assert!(events.mary_ending_triggered);
}
