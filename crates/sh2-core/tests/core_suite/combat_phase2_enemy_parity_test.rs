//! Phase 2 Enemy AI, Attacks, Hitbox Y-Extents, Boss Motion & Reactions 1:1 Parity Tests.
//!
//! Covers findings E-C1, E-C2, E-C3, E-H1, E-H2, E-H3, E-H4, E-M1, E-M2, E-M3, E-L1, E-L2
//! verified against `SLUS_202.28` (`docs/decomp/slus/Enemy/`) and `sh2pc.exe`.

use glam::Vec3;
use sh2_core::ai::creatures::abstract_daddy::{AbstractDaddyController, PapState};
use sh2_core::ai::creatures::anim::{CreatureAnimStateKind, NurseAnimClips};
use sh2_core::ai::creatures::flesh_lips::FleshLipsController;
use sh2_core::ai::creatures::lying_figure::{
    LyingFigureController, ScuState, SCU_ATTACK_SPEED_SCALE, SCU_CRAWL_SPEED_SCALE,
    SCU_DOWN_TIME_TICKS, SCU_HESITATION_DURATION_SECS,
};
use sh2_core::ai::creatures::mandarin::MandarinController;
use sh2_core::ai::creatures::mannequin::{
    MannequinController, MknState, MKN_ATTACK_SPEED_SCALE, MKN_DOWN_TIME_TICKS,
    MKN_HESITATION_DURATION_SECS,
};
use sh2_core::ai::creatures::mary::MaryBossController;
use sh2_core::ai::creatures::nurse::{
    NseState, NurseController, NSE_ATTACK_SPEED_SCALE, NSE_DOWN_TIME_TICKS,
    NSE_HESITATION_DURATION_SECS,
};
use sh2_core::ai::creatures::pyramid_head::{
    PyramidHeadController, RedState, RED_ATTACK_ID_CLEAVE_PC,
};
use sh2_core::ai::creatures::twin_pyramid_head::TwinPyramidHeadController;
use sh2_core::ai::creatures::{CreatureStats, EnemySpecies};
use sh2_core::ai::sensory::{DifficultyLevel, PerceivableTarget, RoomLighting};
use sh2_core::ai::{ActiveEnemy, AiSubsystem, EnemyActor};
use sh2_core::combat::attack_list::get_attack_spec;
use sh2_core::combat::{CombatArena, CombatInputSnapshot};

const DT_60HZ: f32 = 1.0 / 60.0;

/// **E-C2**: Flinch, Knockdown, Floor-Writhe & Death animations advance past frame 0 on SCU, MKN,
/// and NSE, and `KnockdownFall -> FloorWrithe` promotion executes in `EnemyActor::tick_fallback_anim`.
#[test]
fn test_e_c2_scu_mkn_nse_reaction_anims_advance_and_promote_to_writhe() {
    let mut ai = AiSubsystem::default();
    ai.spawn_enemy(
        EnemySpecies::LyingFigure,
        1,
        Vec3::new(0.0, 0.0, 1500.0),
        0.0,
    );
    ai.spawn_enemy(
        EnemySpecies::Mannequin,
        2,
        Vec3::new(2000.0, 0.0, 1500.0),
        0.0,
    );
    ai.spawn_enemy(EnemySpecies::Nurse, 3, Vec3::new(-2000.0, 0.0, 1500.0), 0.0);

    // 1. Flinch advances and exits to Precaution once clip finishes & hitback settles.
    let handgun = get_attack_spec(2).unwrap();
    for enemy in ai.enemies.iter_mut().take(3) {
        enemy.receive_hit_with_overflow_and_rng(
            handgun,
            [0.0, 1.0],
            DifficultyLevel::Normal,
            0.0, // no probabilistic knockdown
        );
        assert_eq!(enemy.anim().state(), CreatureAnimStateKind::Flinch);
    }
    for _ in 0..5 {
        ai.update(
            Vec3::new(0.0, 0.0, -5000.0),
            0.0,
            false,
            false,
            false,
            DT_60HZ,
        );
    }
    for (idx, enemy) in ai.enemies.iter().enumerate().take(3) {
        assert!(
            enemy.anim().clip_time() > 0.05,
            "enemy {idx} flinch animation must advance past frame 0"
        );
    }

    // 2. Knockdown fall advances and promotes to looping FloorWrithe (`en*CtrlDown` `0x18+lie_dir`).
    let heavy_plank = get_attack_spec(14).unwrap();
    for enemy in ai.enemies.iter_mut().take(3) {
        enemy.stats_mut().endurance = 1.0;
        enemy.stats_mut().health = 500.0;
        enemy.receive_hit_with_overflow_and_rng(
            heavy_plank,
            [0.0, 1.0],
            DifficultyLevel::Normal,
            0.5,
        );
        assert!(enemy.is_downed());
        assert!(!enemy.anim().current_clip().looping);
    }
    // Step 1.5 seconds (90 ticks) so knockdown fall clips finish and promote to looping FloorWrithe.
    for _ in 0..90 {
        ai.update(
            Vec3::new(0.0, 0.0, -5000.0),
            0.0,
            false,
            false,
            false,
            DT_60HZ,
        );
    }
    for (idx, enemy) in ai.enemies.iter().enumerate().take(3) {
        assert!(
            enemy.anim().current_clip().looping,
            "enemy {idx} must promote from KnockdownFall to looping FloorWrithe"
        );
        assert_eq!(enemy.anim().state(), CreatureAnimStateKind::Knockdown);
    }
}

/// **E-C1**: `EnemyAttackWork::init()` resets on every enemy attack swing start so enemies can hit
/// James repeatedly across consecutive swings and Nurse multi-hit combos.
#[test]
fn test_e_c1_enemy_attack_work_resets_across_consecutive_swings() {
    let mut arena = CombatArena::new();
    arena.ai.enemies.clear();
    arena.ai.difficulty = DifficultyLevel::Hard;
    arena.player_position = Vec3::ZERO;
    arena.player_yaw = 0.0;

    let mut nurse = NurseController::new(
        1,
        Vec3::new(0.0, 0.0, 500.0),
        std::f32::consts::PI,
        DifficultyLevel::Hard,
    );
    nurse.state = NseState::Attack;
    nurse.sub_state = 0;
    nurse.attack_roll = 0.0; // Always commit to swing
    arena
        .ai
        .enemies
        .push(EnemyActor::new(ActiveEnemy::Nurse(nurse)));

    let start_hp = arena.player.health;
    let mut hits_observed = 0usize;
    let mut last_hp = start_hp;

    // Run 3.5 seconds (210 ticks) so the Nurse executes at least 2 consecutive pipe swings.
    for _ in 0..210 {
        // Keep James healthy & clear invulnerability between swings so we test enemy hit reset.
        if arena.player.health < last_hp {
            hits_observed += 1;
            last_hp = arena.player.health;
            arena.player.invulnerability_timer = 0.0;
        }
        arena.tick(false, false, false, DT_60HZ);
    }

    assert!(
        hits_observed >= 2,
        "Nurse should hit James multiple times across consecutive swings (got {hits_observed} hits)"
    );
}

/// **E-C3**: Boss `fallback_anim` sync & `root_motion_mm` moves `AbstractDaddy`, `Mandarin`, and
/// `TwinPyramidHead`, and Pyramid Head's Overhead Cleave (`SH2_ATTACK_LIST[51]`) reaches frames
/// `67..=71`.
#[test]
fn test_e_c3_boss_root_motion_and_pyramid_head_cleave_hit_window() {
    let mut ai = AiSubsystem::default();
    ai.difficulty = DifficultyLevel::Normal;

    // 1. AbstractDaddy, Mandarin, TwinPyramidHead move via root_motion_mm when chasing/wandering.
    let pap = AbstractDaddyController::new(
        1,
        Vec3::new(0.0, 0.0, 3000.0),
        std::f32::consts::PI,
        true,
        DifficultyLevel::Normal,
    );
    let arm = MandarinController::new(
        2,
        Vec3::new(3000.0, 0.0, 3000.0),
        std::f32::consts::PI,
        DifficultyLevel::Normal,
    );
    let oni = TwinPyramidHeadController::new(
        3,
        Vec3::new(-3000.0, 0.0, 3000.0),
        std::f32::consts::PI,
        0,
        DifficultyLevel::Normal,
    );
    let pap_start = pap.position;
    let arm_start = arm.position;
    let oni_start = oni.position;

    ai.enemies
        .push(EnemyActor::new(ActiveEnemy::AbstractDaddy(pap)));
    ai.enemies.push(EnemyActor::new(ActiveEnemy::Mandarin(arm)));
    ai.enemies
        .push(EnemyActor::new(ActiveEnemy::TwinPyramidHead(oni)));

    for _ in 0..30 {
        ai.update(Vec3::ZERO, 0.0, true, false, false, DT_60HZ);
    }

    assert!(
        (ai.enemies[0].position() - pap_start).length() > 50.0,
        "AbstractDaddy must advance via fallback_anim root_motion_mm"
    );
    assert!(
        (ai.enemies[1].position() - arm_start).length() > 50.0,
        "Mandarin must advance via fallback_anim root_motion_mm"
    );
    assert!(
        (ai.enemies[2].position() - oni_start).length() > 50.0,
        "TwinPyramidHead must advance via fallback_anim root_motion_mm"
    );

    // 2. Pyramid Head Overhead Cleave (`SH2_ATTACK_LIST[51]`, hit frames 67..=71) advances through
    // its clip (`OVERHEAD_EXECUTION` 97..=216) so `(clip_time * 30.0)` reaches 67..=71.
    let mut red = PyramidHeadController::new(4, Vec3::new(0.0, 0.0, 800.0), std::f32::consts::PI);
    red.state = RedState::Attack;
    red.active_attack_id = Some(RED_ATTACK_ID_CLEAVE_PC);
    let mut red_actor = EnemyActor::new(ActiveEnemy::PyramidHead(red));

    let mut reached_cleave_window = false;
    for _ in 0..160 {
        red_actor.tick_fallback_anim(DT_60HZ);
        let rel_frame = (red_actor.anim().clip_time() * 30.0) as u32;
        if (67..=71).contains(&rel_frame) {
            reached_cleave_window = true;
            break;
        }
    }
    assert!(
        reached_cleave_window,
        "Pyramid Head Overhead Cleave must advance to frames 67..=71"
    );
}

/// **E-H1**: `AbstractDaddy` Rush applies `0.4×` armor on light hits without interrupting Rush,
/// and Labyrinth boss `health <= 0` enters `LastMove` and fires `boss_defeated_event`.
#[test]
fn test_e_h1_abstract_daddy_rush_armor_and_boss_last_move_event() {
    let mut pap = AbstractDaddyController::new(
        1,
        Vec3::new(0.0, 0.0, 2000.0),
        0.0,
        true,
        DifficultyLevel::Normal,
    );
    pap.state = PapState::Rush;
    let initial_hp = pap.stats.health;
    let mut actor = EnemyActor::new(ActiveEnemy::AbstractDaddy(pap));

    // Light Handgun hit (ID 2) during Rush deals 0.4× AP and does NOT interrupt Rush.
    let handgun = get_attack_spec(2).unwrap();
    actor.receive_hit_with_overflow_and_rng(handgun, [0.0, 1.0], DifficultyLevel::Normal, 0.5);
    let expected_hp = initial_hp - handgun.ap * 0.4;
    assert!(
        (actor.stats().health - expected_hp).abs() < 1e-3,
        "Rush light-hit armor must scale AP by 0.4x"
    );
    assert!(matches!(
        actor.controller,
        ActiveEnemy::AbstractDaddy(ref e) if e.state == PapState::Rush
    ));

    // Lethal blow on Labyrinth Boss enters `PapState::LastMove` and fires `boss_defeated_event`
    // once the death clip finishes (`enPAPCtrlDown` `0x0015baf0`).
    let mut ai = AiSubsystem::default();
    actor.stats_mut().health = 10.0;
    ai.enemies.push(actor);
    let rifle = get_attack_spec(6).unwrap();
    ai.apply_hit_to_enemy(0, rifle, [0.0, 1.0]);
    assert!(matches!(
        ai.enemies[0].controller,
        ActiveEnemy::AbstractDaddy(ref e) if e.state == PapState::LastMove
    ));

    for _ in 0..90 {
        ai.update(Vec3::ZERO, 0.0, true, false, false, DT_60HZ);
    }
    let events = ai.consume_boss_events();
    assert!(
        events.abstract_daddy_defeated,
        "Labyrinth Abstract Daddy boss must emit abstract_daddy_defeated after LastMove"
    );
}

/// **E-H2 + E-L2**: Exact `SetDownTime` per difficulty, `< 100` endurance probabilistic knockdown,
/// `sub_state = 2` get-up with `add_hp(50.0)` + `no_damage`, and Beginner expiry death.
#[test]
fn test_e_h2_down_timers_probabilistic_knockdown_getup_and_beginner_death() {
    // 1. Exact SLUS_202.28 SetDownTime tables.
    assert_eq!(SCU_DOWN_TIME_TICKS, [900, 400, 300, 240, 180]);
    assert_eq!(MKN_DOWN_TIME_TICKS, [900, 500, 400, 300, 240]);
    assert_eq!(NSE_DOWN_TIME_TICKS, [600, 480, 360, 300, 240]);

    // 2. E-L2: endurance >= 100.0 NEVER probabilistically knocks down even with roll = 0.999.
    let mut stats = CreatureStats::new(500.0, 150.0, 0.0);
    assert!(!stats.should_knockdown(0.999));
    // endurance = 50.0 (< 100.0): threshold = 50 * 0.002 + 0.8 = 0.9.
    stats.endurance = 50.0;
    assert!(!stats.should_knockdown(0.89));
    assert!(stats.should_knockdown(0.91));

    // 3. Probabilistic knockdown sets exact `SetDownTime` for Normal SCU (300 ticks = 5.0s).
    let mut scu_actor = EnemyActor::new(ActiveEnemy::LyingFigure(LyingFigureController::new(
        1,
        Vec3::ZERO,
        0.0,
        DifficultyLevel::Normal,
    )));
    scu_actor.stats_mut().endurance = 60.0;
    let handgun = get_attack_spec(2).unwrap();
    scu_actor.receive_hit_with_overflow_and_rng(
        handgun,
        [0.0, 1.0],
        DifficultyLevel::Normal,
        0.99, // > threshold -> probabilistic knockdown!
    );
    assert!(scu_actor.is_downed());
    assert!((scu_actor.stats().down_timer - 300.0 / 60.0).abs() < 1e-4);

    // 4. Non-Beginner MKN & NSE expiry -> `add_hp(50.0)` + `no_damage = true` + `sub_state = 2` get-up.
    let far = PerceivableTarget::new(Vec3::new(0.0, 0.0, -5000.0), 0.0, false, false);
    let mut mkn = MannequinController::new(2, Vec3::ZERO, 0.0, DifficultyLevel::Normal);
    mkn.state = MknState::Down;
    mkn.sub_state = 1;
    mkn.stats.health = 200.0;
    mkn.stats.endurance = 0.0;
    mkn.stats.down_timer = 0.0;
    mkn.update(&far, RoomLighting::Lit, DifficultyLevel::Normal, DT_60HZ);
    assert_eq!(mkn.state, MknState::Down);
    assert_eq!(mkn.sub_state, 2);
    assert!(mkn.stats.no_damage);
    assert!((mkn.stats.health - 250.0).abs() < 1e-3);
    assert!(
        mkn.stats.endurance > 0.0,
        "add_hp(50.0) must restore endurance"
    );
    for _ in 0..120 {
        mkn.update(&far, RoomLighting::Lit, DifficultyLevel::Normal, DT_60HZ);
        if mkn.state != MknState::Down {
            break;
        }
    }
    assert_eq!(mkn.state, MknState::Precaution);
    assert!(!mkn.stats.no_damage);

    // 5. Beginner expiry kills SCU, MKN, and NSE immediately.
    let mut nse_beg = NurseController::new(3, Vec3::ZERO, 0.0, DifficultyLevel::Beginner);
    nse_beg.state = NseState::Down;
    nse_beg.sub_state = 1;
    nse_beg.stats.down_timer = 0.0;
    nse_beg.update(&far, RoomLighting::Lit, DifficultyLevel::Beginner, DT_60HZ);
    assert_eq!(nse_beg.state, NseState::Dying);
    assert_eq!(nse_beg.stats.health, 0.0);

    let mut mkn_beg = MannequinController::new(4, Vec3::ZERO, 0.0, DifficultyLevel::Beginner);
    mkn_beg.state = MknState::Down;
    mkn_beg.sub_state = 1;
    mkn_beg.stats.down_timer = 0.0;
    mkn_beg.update(&far, RoomLighting::Lit, DifficultyLevel::Beginner, DT_60HZ);
    assert_eq!(mkn_beg.state, MknState::Dying);
    assert_eq!(mkn_beg.stats.health, 0.0);
}

/// **E-H3**: Nurse hesitation (`sub_state == 2`) must NOT dispatch attacks and must play `STAND`.
#[test]
fn test_e_h3_nurse_hesitation_does_not_attack() {
    let mut nurse = NurseController::new(1, Vec3::ZERO, 0.0, DifficultyLevel::Normal);
    nurse.state = NseState::Attack;
    nurse.sub_state = 0;
    nurse.attack_roll = 0.95; // >= 0.7 Normal probability -> hesitation (`sub_state = 2`)
    let target = PerceivableTarget::new(Vec3::new(0.0, 0.0, 700.0), 0.0, false, false);
    nurse.update(&target, RoomLighting::Lit, DifficultyLevel::Normal, DT_60HZ);

    assert_eq!(nurse.state, NseState::Attack);
    assert_eq!(nurse.sub_state, 2);
    assert_eq!(nurse.anim.current_clip(), NurseAnimClips::STAND);

    let actor = EnemyActor::new(ActiveEnemy::Nurse(nurse));
    assert!(
        !actor.is_attacking(),
        "Nurse hesitation must not be attacking"
    );
    assert_eq!(actor.active_attack_id(), None);
}

/// **E-H4**: `CombatArena` forwards `flashlight_on` and `input.is_running` into `AiSubsystem`.
#[test]
fn test_e_h4_combat_arena_forwards_flashlight_and_running() {
    let mut arena = CombatArena::new();
    arena.ai.enemies.clear();
    arena.ai.lighting = RoomLighting::NightLightOff;
    arena.player_position = Vec3::ZERO;
    arena.player_yaw = 0.0;

    // Place a dormant Mannequin 1500 mm ahead (outside 900 mm proximity wake, inside 2250 mm flashlight wake).
    let mkn = MannequinController::new(
        1,
        Vec3::new(0.0, 0.0, 1500.0),
        std::f32::consts::PI,
        DifficultyLevel::Normal,
    );
    arena
        .ai
        .enemies
        .push(EnemyActor::new(ActiveEnemy::Mannequin(mkn)));

    // With flashlight OFF and not running, Mannequin stays dormant (`MknState::Stay`).
    arena.flashlight_on = false;
    arena.tick_with_collision_input(CombatInputSnapshot::default(), None, DT_60HZ);
    assert!(matches!(
        arena.ai.enemies[0].controller,
        ActiveEnemy::Mannequin(ref e) if e.state == MknState::Stay
    ));

    // Turn flashlight ON -> Mannequin wakes!
    arena.flashlight_on = true;
    arena.tick_with_collision_input(CombatInputSnapshot::default(), None, DT_60HZ);
    assert!(matches!(
        arena.ai.enemies[0].controller,
        ActiveEnemy::Mannequin(ref e) if e.state != MknState::Stay
    ));
}

/// **E-M1**: Hanging & hovering hitbox Y-extents in `enSetHitColumn` (`0x001440c0` L2253–2293).
#[test]
fn test_e_m1_hanging_and_hovering_hitbox_y_extents() {
    let fl_pos = Vec3::new(0.0, -1640.0, 0.0);
    let fl_actor = EnemyActor::new(ActiveEnemy::FleshLips(FleshLipsController::new(
        1,
        fl_pos,
        0.0,
        DifficultyLevel::Normal,
    )));
    let fl_hb = fl_actor.hitbox();
    let fl_h = fl_actor.size().height;
    assert_eq!(fl_hb.top_y, fl_pos.y);
    assert_eq!(fl_hb.bottom_y, fl_pos.y + fl_h);

    let arm_pos = Vec3::new(0.0, 0.0, 0.0);
    let arm_actor = EnemyActor::new(ActiveEnemy::Mandarin(MandarinController::new(
        2,
        arm_pos,
        0.0,
        DifficultyLevel::Normal,
    )));
    let arm_hb = arm_actor.hitbox();
    let arm_h = arm_actor.size().height;
    assert_eq!(arm_hb.top_y, arm_pos.y + 500.0);
    assert_eq!(arm_hb.bottom_y, arm_pos.y + arm_h + 500.0);

    let mary_pos = Vec3::new(0.0, -17_500.0, 0.0);
    let mary_actor = EnemyActor::new(ActiveEnemy::MaryBoss(MaryBossController::new(
        3,
        mary_pos,
        0.0,
        false,
        DifficultyLevel::Normal,
    )));
    let mary_hb = mary_actor.hitbox();
    let mary_h = mary_actor.size().height;
    assert_eq!(mary_hb.top_y, mary_pos.y - mary_h + 400.0);
    assert_eq!(mary_hb.bottom_y, mary_pos.y + 400.0);
}

/// **E-M2 + E-L1**: SCU 3-substate Attack loop (`dist < 750` -> `Backward` retreat) & Crawl speed
/// table (`0x002ab130`).
#[test]
fn test_e_m2_and_e_l1_scu_attack_retreat_and_crawl_speed_table() {
    assert_eq!(SCU_CRAWL_SPEED_SCALE, [1.0, 1.5, 2.0, 2.0, 2.0]);

    // 1. SCU Attack completes and retreats `Backward` when `dist < 750.0` (Normal).
    let mut scu = LyingFigureController::new(1, Vec3::ZERO, 0.0, DifficultyLevel::Normal);
    scu.state = ScuState::Attack;
    scu.sub_state = 0;
    scu.attack_roll = 0.0; // commit
    scu.repeat_attack_roll = 0.99; // don't repeat
    let close_target = PerceivableTarget::new(Vec3::new(0.0, 0.0, 600.0), 0.0, false, false);
    // Authentic `enSCUGetAttackSpeed` (`0x00164a60`) scales Normal full-HP `ACID_SPRAY` to 0.6×
    // (18.0 fps -> 24 / 18 = 1.333s = 80 ticks + 1 exit tick).
    for _ in 0..90 {
        scu.update(
            &close_target,
            RoomLighting::Lit,
            DifficultyLevel::Normal,
            DT_60HZ,
        );
        if scu.state != ScuState::Attack {
            break;
        }
    }
    assert_eq!(
        scu.state,
        ScuState::Backward,
        "SCU must retreat Backward after attack when dist < 750 mm on Normal+"
    );

    // 2. Crawl speed scales with `SCU_CRAWL_SPEED_SCALE[Normal] = 2.0` (`1500 * 2.0 * (100/400 + 0.75) = 3000 mm/s`).
    let mut crawler = LyingFigureController::new(2, Vec3::ZERO, 0.0, DifficultyLevel::Normal);
    crawler.state = ScuState::Crawl;
    let ahead = PerceivableTarget::new(Vec3::new(0.0, 0.0, 5000.0), 0.0, false, false);
    crawler.update(&ahead, RoomLighting::Lit, DifficultyLevel::Normal, 0.1);
    assert!(
        (crawler.position.z - 300.0).abs() < 1.0,
        "Normal full-HP crawl speed should be 3000 mm/s (300 mm in 0.1s), got {}",
        crawler.position.z
    );
}

/// **E-M3**: Pipe Stab (`18`) and Chainsaw (`23, 24`) zero enemy `hitback_speed` per
/// `enGetDamageMotion` (`0x00145c40` L3183–3224) & `enGetDownMotion` (`0x00145f00` L3250–3254).
#[test]
fn test_e_m3_pipe_stab_and_chainsaw_zero_enemy_hitback() {
    for &atk_id in &[18usize, 23, 24] {
        let atk = get_attack_spec(atk_id).unwrap();
        let mut actor = EnemyActor::new(ActiveEnemy::LyingFigure(LyingFigureController::new(
            1,
            Vec3::ZERO,
            0.0,
            DifficultyLevel::Hard,
        )));
        actor.receive_hit_with_overflow_and_rng(atk, [0.0, 1.0], DifficultyLevel::Hard, 0.0);
        assert_eq!(
            actor.stats().hitback_speed,
            0.0,
            "Attack ID {atk_id} must zero enemy hitback_speed"
        );
    }

    // Contrast: Wooden Plank light (`12`) preserves non-zero hitback.
    let plank = get_attack_spec(12).unwrap();
    let mut actor = EnemyActor::new(ActiveEnemy::LyingFigure(LyingFigureController::new(
        2,
        Vec3::ZERO,
        0.0,
        DifficultyLevel::Hard,
    )));
    actor.receive_hit_with_overflow_and_rng(plank, [0.0, 1.0], DifficultyLevel::Hard, 0.0);
    assert!(actor.stats().hitback_speed > 0.0);
}

/// Attack speed scaling (`enSCUGetAttackSpeed` `0x00164a60`, `enMKNGetAttackSpeed` `0x00157460`,
/// `enNSEGetAttackSpeed` `0x00159c70`), Nurse `LUNGE_SWING` (`83..=116`) + `is_clip_finished()`,
/// and authentic `slot 2` hesitation durations (`15/30`, `24/30`, `17/30`).
#[test]
fn test_attack_speed_scaling_scu_mkn_nse_and_nurse_lunge_clip() {
    // 1. Exact `SLUS_202.28` attack speed tables & hesitation durations.
    assert_eq!(SCU_ATTACK_SPEED_SCALE, [0.5, 0.5, 0.6, 0.8]);
    assert_eq!(MKN_ATTACK_SPEED_SCALE, [0.5, 0.8, 1.0, 1.2]);
    assert_eq!(NSE_ATTACK_SPEED_SCALE, [0.5, 0.8, 1.0, 1.1]);
    assert!((SCU_HESITATION_DURATION_SECS - 0.50).abs() < 1e-6);
    assert!((MKN_HESITATION_DURATION_SECS - 0.80).abs() < 1e-6);
    assert!((NSE_HESITATION_DURATION_SECS - 17.0 / 30.0).abs() < 1e-6);

    // 2. Lying Figure Normal full HP: scale = 0.6 * (100/400 + 0.75) = 0.6 -> 18.0 fps -> 1.333s.
    let mut scu = LyingFigureController::new(1, Vec3::ZERO, 0.0, DifficultyLevel::Normal);
    assert!((scu.attack_speed_scale(DifficultyLevel::Normal) - 0.6).abs() < 1e-6);
    scu.state = ScuState::Attack;
    scu.sub_state = 0;
    scu.attack_roll = 0.0;
    scu.repeat_attack_roll = 0.99;
    let scu_target = PerceivableTarget::new(Vec3::new(0.0, 0.0, 900.0), 0.0, false, false);
    scu.update(
        &scu_target,
        RoomLighting::Lit,
        DifficultyLevel::Normal,
        DT_60HZ,
    );
    assert_eq!(scu.sub_state, 1);
    assert!((scu.anim.current_clip().fps - 18.0).abs() < 1e-4);
    assert!((scu.anim.current_clip().duration_seconds() - (24.0 / 18.0)).abs() < 1e-4);
    // Still mid-spray at 0.85s (51 ticks) — would have finished at 0.80s without speed scaling!
    for _ in 0..50 {
        scu.update(
            &scu_target,
            RoomLighting::Lit,
            DifficultyLevel::Normal,
            DT_60HZ,
        );
    }
    assert_eq!(scu.state, ScuState::Attack);
    assert_eq!(scu.sub_state, 1);
    // Completes by 1.40s (another 35 ticks) and returns to Chase.
    for _ in 0..35 {
        scu.update(
            &scu_target,
            RoomLighting::Lit,
            DifficultyLevel::Normal,
            DT_60HZ,
        );
        if scu.state != ScuState::Attack {
            break;
        }
    }
    assert_eq!(scu.state, ScuState::Chase);

    // 3. Mannequin Easy full HP: scale = 0.8 * 1.0 = 0.8 -> 24.0 fps; Hard full HP: 1.2 -> 36.0 fps.
    let mut mkn = MannequinController::new(2, Vec3::ZERO, 0.0, DifficultyLevel::Easy);
    assert!((mkn.attack_speed_scale(DifficultyLevel::Easy) - 0.8).abs() < 1e-6);
    assert!((mkn.attack_speed_scale(DifficultyLevel::Hard) - 1.2).abs() < 1e-6);
    mkn.state = MknState::Attack;
    mkn.sub_state = 0;
    mkn.attack_roll = 0.0;
    let mkn_target = PerceivableTarget::new(Vec3::new(0.0, 0.0, 500.0), 0.0, false, false);
    mkn.update(
        &mkn_target,
        RoomLighting::Lit,
        DifficultyLevel::Easy,
        DT_60HZ,
    );
    assert_eq!(mkn.sub_state, 1);
    assert!((mkn.anim.current_clip().fps - 24.0).abs() < 1e-4);

    // Mannequin hesitation lasts 0.80s (24/30s), not 0.50s.
    mkn.state = MknState::Attack;
    mkn.sub_state = 2;
    mkn.state_timer = 0.0;
    for _ in 0..36 {
        // 0.60s < 0.80s
        mkn.update(
            &mkn_target,
            RoomLighting::Lit,
            DifficultyLevel::Easy,
            DT_60HZ,
        );
    }
    assert_eq!(
        mkn.sub_state, 2,
        "Mannequin must still be hesitating at 0.60s (< 0.80s)"
    );
    for _ in 0..15 {
        // reaches 0.85s > 0.80s
        mkn.update(
            &mkn_target,
            RoomLighting::Lit,
            DifficultyLevel::Easy,
            DT_60HZ,
        );
        if mkn.sub_state != 2 {
            break;
        }
    }
    assert_ne!(mkn.sub_state, 2);

    // 4. Nurse `LUNGE_SWING` (83..=116, `AttackSecondary`) scaled by `enNSEGetAttackSpeed` and
    //    advancing on authentic `is_clip_finished()`.
    let mut nurse = NurseController::new(3, Vec3::ZERO, 0.0, DifficultyLevel::Easy);
    assert!((nurse.attack_speed_scale(DifficultyLevel::Easy) - 0.8).abs() < 1e-6);
    nurse.state = NseState::Attack;
    nurse.sub_state = 0;
    nurse.attack_roll = 0.0;
    // 1200 mm straight ahead is within Nurse's `InLungeRange` (> 900 mm, <= 1500 mm, angle <= 5°).
    let lunge_target = PerceivableTarget::new(Vec3::new(0.0, 0.0, 1200.0), 0.0, false, false);
    nurse.update(
        &lunge_target,
        RoomLighting::Lit,
        DifficultyLevel::Easy,
        DT_60HZ,
    );
    assert!(nurse.is_lunge_attack);
    assert_eq!(nurse.sub_state, 1);
    assert_eq!(nurse.anim.state(), CreatureAnimStateKind::AttackSecondary);
    assert_eq!(
        nurse.anim.current_clip().start_frame,
        NurseAnimClips::LUNGE_SWING.start_frame
    );
    assert_eq!(
        nurse.anim.current_clip().end_frame,
        NurseAnimClips::LUNGE_SWING.end_frame
    );
    assert!((nurse.anim.current_clip().fps - 24.0).abs() < 1e-4);
    // Duration = 34 / 24 = 1.4167s (85 ticks). Must still be swinging at 1.0s (60 ticks),
    // and finish cleanly by 1.50s (90 ticks).
    for _ in 0..59 {
        nurse.update(
            &lunge_target,
            RoomLighting::Lit,
            DifficultyLevel::Easy,
            DT_60HZ,
        );
    }
    assert_eq!(nurse.sub_state, 1);
    for _ in 0..35 {
        nurse.update(
            &lunge_target,
            RoomLighting::Lit,
            DifficultyLevel::Easy,
            DT_60HZ,
        );
        if nurse.sub_state != 1 {
            break;
        }
    }
    assert_eq!(
        nurse.sub_state, 0,
        "Nurse lunge must finish on clip end and loop to sub_state 0 while target is in range"
    );
}

/// `AiSubsystem::update_filtered_with_collision` rolls fresh `shRandF()` samples into `attack_roll`
/// and `repeat_attack_roll` so `LyingFigure`, `Mannequin`, and `Nurse` actually hesitate (`sub_state == 2`)
/// on Normal difficulty instead of attacking nonstop with frozen `attack_roll = 0.0`.
#[test]
fn test_ai_subsystem_rolls_attack_and_repeat_rolls_for_hesitation() {
    // Lying Figure on Normal (70% attack, 30% hesitate)
    let mut scu_ai = AiSubsystem::default();
    scu_ai.difficulty = DifficultyLevel::Normal;
    let mut scu = LyingFigureController::new(
        1,
        Vec3::new(0.0, 0.0, 900.0),
        std::f32::consts::PI,
        DifficultyLevel::Normal,
    );
    scu.state = ScuState::Attack;
    scu_ai
        .enemies
        .push(EnemyActor::new(ActiveEnemy::LyingFigure(scu)));

    let mut scu_hesitated = false;
    for _ in 0..600 {
        scu_ai.update(Vec3::ZERO, 0.0, true, false, false, DT_60HZ);
        if let ActiveEnemy::LyingFigure(ref e) = scu_ai.enemies[0].controller {
            if e.state == ScuState::Attack && e.sub_state == 2 {
                scu_hesitated = true;
                break;
            }
        }
    }
    assert!(
        scu_hesitated,
        "LyingFigure must enter sub_state == 2 hesitation under AiSubsystem RNG rolls"
    );

    // Mannequin on Normal (80% attack, 20% hesitate)
    let mut mkn_ai = AiSubsystem::default();
    mkn_ai.difficulty = DifficultyLevel::Normal;
    let mut mkn = MannequinController::new(
        2,
        Vec3::new(0.0, 0.0, 600.0),
        std::f32::consts::PI,
        DifficultyLevel::Normal,
    );
    mkn.state = MknState::Attack;
    mkn_ai
        .enemies
        .push(EnemyActor::new(ActiveEnemy::Mannequin(mkn)));

    let mut mkn_hesitated = false;
    for _ in 0..900 {
        mkn_ai.update(Vec3::ZERO, 0.0, true, false, false, DT_60HZ);
        if let ActiveEnemy::Mannequin(ref e) = mkn_ai.enemies[0].controller {
            if e.state == MknState::Attack && e.sub_state == 2 {
                mkn_hesitated = true;
                break;
            }
        }
    }
    assert!(
        mkn_hesitated,
        "Mannequin must enter sub_state == 2 hesitation under AiSubsystem RNG rolls"
    );

    // Nurse on Normal (70% attack, 30% hesitate)
    let mut nse_ai = AiSubsystem::default();
    nse_ai.difficulty = DifficultyLevel::Normal;
    let mut nse = NurseController::new(
        3,
        Vec3::new(0.0, 0.0, 500.0),
        std::f32::consts::PI,
        DifficultyLevel::Normal,
    );
    nse.state = NseState::Attack;
    nse_ai
        .enemies
        .push(EnemyActor::new(ActiveEnemy::Nurse(nse)));

    let mut nse_hesitated = false;
    for _ in 0..600 {
        nse_ai.update(Vec3::ZERO, 0.0, true, false, false, DT_60HZ);
        if let ActiveEnemy::Nurse(ref e) = nse_ai.enemies[0].controller {
            if e.state == NseState::Attack && e.sub_state == 2 {
                nse_hesitated = true;
                break;
            }
        }
    }
    assert!(
        nse_hesitated,
        "Nurse must enter sub_state == 2 hesitation under AiSubsystem RNG rolls"
    );
}
