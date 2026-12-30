use super::*;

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
    // Completes by 1.47s (8-VBlank Mode 4 hold + 24/18s = 88 ticks) and returns to Chase.
    for _ in 0..45 {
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

    // Mannequin Easy hesitation lasts `enMKNSetMoveCount` (`0x001575c0`) + `enSetAnimeCount`
    // (`0x00146b40`) = `5 * 0.5 * 0.80s = 2.00s` (120 ticks @ 60 Hz).
    mkn.state = MknState::Attack;
    mkn.sub_state = 2;
    mkn.state_timer = 0.0;
    for _ in 0..115 {
        // 1.92s < 2.00s
        mkn.update(
            &mkn_target,
            RoomLighting::Lit,
            DifficultyLevel::Easy,
            DT_60HZ,
        );
    }
    assert_eq!(
        mkn.sub_state, 2,
        "Mannequin must still be hesitating at 1.92s (< 2.00s)"
    );
    for _ in 0..10 {
        // reaches 2.08s > 2.00s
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
    // Allow 2400 ticks (40s) to match Mannequin below: each Lying Figure Normal acid-spray +
    // 31-frame walk-loop cycle takes ~140 ticks, so 600 ticks only draws ~4 rolls (0.7^4 = 24%).
    for _ in 0..2400 {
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
    // With the authentic 31-frame `EnMKNAnime[1]` walk-loop gate in `Chase` and `0.80s`
    // `EnMKNAnime[2]` clip gate in `Precaution` (`SH2-241`), each attack-roll cycle takes
    // ~2.2s, so allow 2400 ticks (40s) for a 20% Normal hesitation roll to trigger.
    for _ in 0..2400 {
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
