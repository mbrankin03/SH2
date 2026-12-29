use super::*;

#[test]
fn golden_all_species_and_boss_active_attack_ids() {
    // 1. Lying Figure (`SCU`, `en_scu.c:1161` proto `0x24` -> retail `42`)
    let mut scu = EnemyActor::new(ActiveEnemy::LyingFigure(LyingFigureController::new(
        1,
        Vec3::ZERO,
        0.0,
        DifficultyLevel::Normal,
    )));
    scu.set_attacking(true);
    assert_eq!(scu.active_attack_id(), Some(42));

    // 2. Mannequin (`MKN`, `en_mkn.c:325,328` proto `0x26`/`0x27` -> retail `44`/`45`)
    let mut mkn = EnemyActor::new(ActiveEnemy::Mannequin(MannequinController::new(
        2,
        Vec3::ZERO,
        0.0,
        DifficultyLevel::Normal,
    )));
    mkn.set_attacking(true);
    assert_eq!(mkn.active_attack_id(), Some(44));
    if let ActiveEnemy::Mannequin(ref mut e) = mkn.controller {
        e.is_kick_next = true;
    }
    assert_eq!(mkn.active_attack_id(), Some(45));

    // 3. Nurse (`NSE`, `en_nse.c:471-488` proto `0x28..=0x2b` -> retail `46..=49`)
    let mut nse = EnemyActor::new(ActiveEnemy::Nurse(NurseController::new_for_stage(
        3,
        Vec3::ZERO,
        0.0,
        DifficultyLevel::Normal,
        false,
        StagePlace::Default,
    )));
    nse.set_attacking(true);
    assert_eq!(nse.active_attack_id(), Some(46));
    if let ActiveEnemy::Nurse(ref mut e) = nse.controller {
        e.is_lunge_attack = true;
    }
    assert_eq!(nse.active_attack_id(), Some(47));

    let mut dark_nse = EnemyActor::new(ActiveEnemy::Nurse(NurseController::new_for_stage(
        4,
        Vec3::ZERO,
        0.0,
        DifficultyLevel::Normal,
        true,
        StagePlace::Default,
    )));
    dark_nse.set_attacking(true);
    assert_eq!(dark_nse.active_attack_id(), Some(48));
    if let ActiveEnemy::Nurse(ref mut e) = dark_nse.controller {
        e.is_lunge_attack = true;
    }
    assert_eq!(dark_nse.active_attack_id(), Some(49));

    // 4. Creeper (`TYU`, `en_tyu.c:740` proto `0x33` -> retail `57`)
    let mut tyu = EnemyActor::new(ActiveEnemy::Creeper(CreeperController::new(
        5,
        Vec3::ZERO,
        0.0,
    )));
    tyu.set_attacking(true);
    assert_eq!(tyu.active_attack_id(), Some(57));

    // 5. Pyramid Head (`RED`, `en_red.c` retail `50`/`51`/`53`/`54`)
    let mut red = EnemyActor::new(ActiveEnemy::PyramidHead(PyramidHeadController::new(
        6,
        Vec3::ZERO,
        0.0,
    )));
    for &(state, id) in &[
        (RedState::Attack, RED_ATTACK_ID_SWING_PC),
        (RedState::Attack, RED_ATTACK_ID_CLEAVE_PC),
        (RedState::Grab, RED_ATTACK_ID_SEIZE_PC),
        (RedState::Grab, RED_ATTACK_ID_CHOKE_PC),
    ] {
        if let ActiveEnemy::PyramidHead(ref mut e) = red.controller {
            e.state = state;
            e.active_attack_id = Some(id);
        }
        assert_eq!(red.active_attack_id(), Some(u32::from(id)));
    }

    // 6. Twin Pyramid Head (`ONI`, `en_oni.c` retail `55`/`56`)
    let mut oni = EnemyActor::new(ActiveEnemy::TwinPyramidHead(
        TwinPyramidHeadController::new(7, Vec3::ZERO, 0.0, 0, DifficultyLevel::Normal),
    ));
    for &(state, id) in &[
        (OniState::Attack, ONI_ATTACK_ID_SPEAR_THRUST_PC),
        (OniState::Attack3, ONI_ATTACK_ID_SPEAR_SPIN_PC),
    ] {
        if let ActiveEnemy::TwinPyramidHead(ref mut e) = oni.controller {
            e.state = state;
            e.active_attack_id = Some(id);
        }
        assert_eq!(oni.active_attack_id(), Some(u32::from(id)));
    }

    // 7. Eddie (`EDB`, `en_edb.c` retail `58`/`59`)
    let mut edb = EnemyActor::new(ActiveEnemy::Eddie(EddieController::new(
        8,
        Vec3::ZERO,
        0.0,
        false,
        DifficultyLevel::Normal,
    )));
    for &(state, id) in &[
        (EdbState::Shoot, EDB_ATTACK_ID_SHOOT_PC),
        (EdbState::Punch, EDB_ATTACK_ID_PUNCH_PC),
    ] {
        if let ActiveEnemy::Eddie(ref mut e) = edb.controller {
            e.state = state;
            e.active_attack_id = Some(id);
        }
        assert_eq!(edb.active_attack_id(), Some(u32::from(id)));
    }

    // 8. Flesh Lips (`IKE`, `en_ike.c` retail `60`/`61`/`62`)
    let mut ike = EnemyActor::new(ActiveEnemy::FleshLips(FleshLipsController::new(
        9,
        Vec3::ZERO,
        0.0,
        DifficultyLevel::Normal,
    )));
    for &id in &[
        IKE_ATTACK_ID_GRAB_PC,
        IKE_ATTACK_ID_HUG_PC,
        IKE_ATTACK_ID_LUNGE_PC,
    ] {
        if let ActiveEnemy::FleshLips(ref mut e) = ike.controller {
            e.state = IkeState::Attack;
            e.active_attack_id = Some(id);
        }
        assert_eq!(ike.active_attack_id(), Some(u32::from(id)));
    }

    // 9. Abstract Daddy (`PAP`, `en_pap.c` retail `63`/`64`)
    let mut pap = EnemyActor::new(ActiveEnemy::AbstractDaddy(AbstractDaddyController::new(
        10,
        Vec3::ZERO,
        0.0,
        false,
        DifficultyLevel::Normal,
    )));
    for &id in &[PAP_ATTACK_ID_GRAB_PC, PAP_ATTACK_ID_HUG_PC] {
        if let ActiveEnemy::AbstractDaddy(ref mut e) = pap.controller {
            e.state = PapState::Attack;
            e.active_attack_id = Some(id);
        }
        assert_eq!(pap.active_attack_id(), Some(u32::from(id)));
    }

    // 10. Mary Boss (`BOS`, `en_bos.c` retail `65..=69`)
    let mut bos = EnemyActor::new(ActiveEnemy::MaryBoss(MaryBossController::new(
        11,
        Vec3::ZERO,
        0.0,
        false,
        DifficultyLevel::Normal,
    )));
    for &id in &[
        BOS_ATTACK_ID_STRANGLE_GRAB_PC,
        BOS_ATTACK_ID_STRANGLE_HUG_PC,
        BOS_ATTACK_ID_TENTACLE_PC,
        BOS_ATTACK_ID_MOTH_GRAB_PC,
        BOS_ATTACK_ID_MOTH_HUG_PC,
    ] {
        if let ActiveEnemy::MaryBoss(ref mut e) = bos.controller {
            e.state = BosState::Attack;
            e.active_attack_id = Some(id);
        }
        assert_eq!(bos.active_attack_id(), Some(u32::from(id)));
    }

    // 11. Mandarin (`ARM`, `en_arm.c` retail `70`/`71`)
    let mut arm = EnemyActor::new(ActiveEnemy::Mandarin(MandarinController::new(
        12,
        Vec3::ZERO,
        0.0,
        DifficultyLevel::Normal,
    )));
    for &(hand, id) in &[(0u8, ARM_ATTACK_ID_LEFT_PC), (1u8, ARM_ATTACK_ID_RIGHT_PC)] {
        if let ActiveEnemy::Mandarin(ref mut e) = arm.controller {
            e.active_hand = Some(hand);
            e.active_attack_id = Some(id);
        }
        assert_eq!(arm.active_attack_id(), Some(u32::from(id)));
    }

    // 12. RoomInsect (`en_insect.c`): never calls `enAttackCheck` -> `None` and `is_attacking() == false`.
    let mut ins = EnemyActor::new(ActiveEnemy::RoomInsect(RoomInsectController::new(
        13,
        Vec3::ZERO,
        0.0,
        true,
    )));
    if let ActiveEnemy::RoomInsect(ref mut e) = ins.controller {
        e.state = InsectState::Attack;
    }
    assert_eq!(ins.active_attack_id(), None);
    assert!(!ins.is_attacking());

    // Grapple override: `is_grappling_player` keeps `is_attacking() == true` even with no attack ID.
    ins.is_grappling_player = true;
    assert!(ins.is_attacking());
}

#[test]
fn golden_guard_ten_percent_chip_damage_and_input_rules() {
    // Mannequin arm swing (`44`, AP = 18.0, guardable on all difficulties).
    let mkn_atk = get_attack_spec(44).expect("MKN attack 44");
    let enemy_pos = Vec3::ZERO;
    let player_pos = Vec3::new(0.0, 0.0, 350.0);

    // 1. Normal difficulty (`2`): held WITHOUT rising-edge trigger fails to guard -> full 18.0 AP.
    let mut guard = GuardState::default();
    let mut work = EnemyAttackWork::default();
    // Seed prev_weapon_tip on frame before active window
    let _ = dispatch_enemy_attack_ex(
        EnemySpecies::Mannequin,
        mkn_atk,
        &mut work,
        mkn_atk.first_hit_frame - 1,
        enemy_pos,
        0.0,
        player_pos,
        std::f32::consts::PI,
        &mut guard,
        EnemyAttackGuardInput {
            guard_triggered: false,
            guard_held: true,
            player_can_guard: true,
        },
        2,
        false,
        0,
        None,
    );
    let unguarded = dispatch_enemy_attack_ex(
        EnemySpecies::Mannequin,
        mkn_atk,
        &mut work,
        mkn_atk.first_hit_frame,
        enemy_pos,
        0.0,
        player_pos,
        std::f32::consts::PI,
        &mut guard,
        EnemyAttackGuardInput {
            guard_triggered: false,
            guard_held: true,
            player_can_guard: true,
        },
        2,
        false,
        0,
        None,
    );
    assert!(unguarded.hit_player);
    assert!(!unguarded.guarded);
    assert!((unguarded.damage_ap - 18.0).abs() < 1e-4);

    // 2. Normal difficulty (`2`): rising-edge trigger + held + eligible -> 10% chip damage (`1.8` AP).
    work.init();
    let _ = dispatch_enemy_attack_ex(
        EnemySpecies::Mannequin,
        mkn_atk,
        &mut work,
        mkn_atk.first_hit_frame - 1,
        enemy_pos,
        0.0,
        player_pos,
        std::f32::consts::PI,
        &mut guard,
        EnemyAttackGuardInput {
            guard_triggered: true,
            guard_held: true,
            player_can_guard: true,
        },
        2,
        false,
        0,
        None,
    );
    let guarded = dispatch_enemy_attack_ex(
        EnemySpecies::Mannequin,
        mkn_atk,
        &mut work,
        mkn_atk.first_hit_frame,
        enemy_pos,
        0.0,
        player_pos,
        std::f32::consts::PI,
        &mut guard,
        EnemyAttackGuardInput {
            guard_triggered: true,
            guard_held: true,
            player_can_guard: true,
        },
        2,
        false,
        0,
        None,
    );
    assert!(guarded.hit_player);
    assert!(guarded.guarded);
    assert!((guarded.damage_ap - mkn_atk.ap * GUARD_CHIP_DAMAGE_SCALE).abs() < 1e-4);

    // 3. Ineligible player mode (`player_can_guard = false`): fails to guard -> full 18.0 AP.
    work.init();
    let _ = dispatch_enemy_attack_ex(
        EnemySpecies::Mannequin,
        mkn_atk,
        &mut work,
        mkn_atk.first_hit_frame - 1,
        enemy_pos,
        0.0,
        player_pos,
        std::f32::consts::PI,
        &mut guard,
        EnemyAttackGuardInput {
            guard_triggered: true,
            guard_held: true,
            player_can_guard: false,
        },
        2,
        false,
        0,
        None,
    );
    let blocked_by_state = dispatch_enemy_attack_ex(
        EnemySpecies::Mannequin,
        mkn_atk,
        &mut work,
        mkn_atk.first_hit_frame,
        enemy_pos,
        0.0,
        player_pos,
        std::f32::consts::PI,
        &mut guard,
        EnemyAttackGuardInput {
            guard_triggered: true,
            guard_held: true,
            player_can_guard: false,
        },
        2,
        false,
        0,
        None,
    );
    assert!(blocked_by_state.hit_player);
    assert!(!blocked_by_state.guarded);
    assert!((blocked_by_state.damage_ap - 18.0).abs() < 1e-4);

    // 4. Easy difficulty (`1`): SCU acid fog (`42`, AP = 7.0) is guardable by holding -> 0.7 AP chip.
    let fog_atk = get_attack_spec(42).expect("SCU fog 42");
    let mut fog_work = EnemyAttackWork::default();
    let mut easy_guard = GuardState::default();
    let easy_out = dispatch_enemy_attack_ex(
        EnemySpecies::LyingFigure,
        fog_atk,
        &mut fog_work,
        fog_atk.last_hit_frame,
        enemy_pos,
        0.0,
        Vec3::new(0.0, 0.0, 500.0),
        std::f32::consts::PI,
        &mut easy_guard,
        EnemyAttackGuardInput {
            guard_triggered: false,
            guard_held: true,
            player_can_guard: true,
        },
        1,
        false,
        0,
        None,
    );
    assert!(easy_out.hit_player);
    assert!(easy_out.guarded);
    assert!((easy_out.damage_ap - 0.7).abs() < 1e-4);

    // 5. End-to-end `CombatArena` applies 10% chip damage without putting James into `CombatMode::Hurt`.
    let mut arena = CombatArena::new();
    arena.ai.clear_enemies();
    arena.ai.difficulty = DifficultyLevel::Easy;
    arena
        .ai
        .spawn_enemy(EnemySpecies::LyingFigure, 1, Vec3::ZERO, 0.0);
    arena.ai.enemies[0].set_attacking(true);
    arena.player_position = Vec3::new(0.0, 0.0, 500.0);
    arena.player_yaw = std::f32::consts::PI;
    let hp_before = arena.player.health;
    // Tick through the Lying Figure's acid spray animation into active frames 9..=22 (0.3s..0.73s).
    for _ in 0..40 {
        arena.tick_with_collision_input(
            CombatInputSnapshot {
                guard_pressed: false,
                guard_held: true,
                ..Default::default()
            },
            None,
            1.0 / 60.0,
        );
    }
    assert!(
        (arena.player.health - (hp_before - 0.7)).abs() < 1e-3,
        "expected 10% guard chip damage (0.7), hp went from {hp_before} to {}",
        arena.player.health
    );
    assert_ne!(arena.player.mode, CombatMode::Hurt);
}
