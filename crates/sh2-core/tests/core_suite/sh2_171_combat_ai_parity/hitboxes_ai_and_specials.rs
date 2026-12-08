use super::*;

#[test]
fn golden_downed_hitbox_single_1_5x_radius_and_200mm_height() {
    let mut scu = EnemyActor::new(ActiveEnemy::LyingFigure(LyingFigureController::new(
        1,
        Vec3::new(100.0, 0.0, 200.0),
        0.0,
        DifficultyLevel::Normal,
    )));
    scu.force_downed(8.0);
    let hb = scu.hitbox();
    assert!(hb.is_downed);
    // `enSetNewSize` (250.0) * `EnBattleCollisionRate` (0.8) * downed (1.5) = 300.0 (NOT 450.0!).
    assert!(
        (hb.radius - 300.0).abs() < 1e-3,
        "downed SCU radius must be 300.0 mm, got {}",
        hb.radius
    );
    // Exact `enSetNewSize` downed height = 200.0 mm (`top_y = -200.0`, NOT `-60.0`!).
    assert!(
        (hb.top_y - (-200.0)).abs() < 1e-3,
        "downed SCU top_y must be -200.0 mm, got {}",
        hb.top_y
    );

    let mut nse = EnemyActor::new(ActiveEnemy::Nurse(NurseController::new(
        2,
        Vec3::ZERO,
        0.0,
        DifficultyLevel::Normal,
    )));
    nse.force_downed(8.0);
    let nse_hb = nse.hitbox();
    // 200.0 * 0.8 * 1.5 = 240.0 mm, height 200.0 mm.
    assert!((nse_hb.radius - 240.0).abs() < 1e-3);
    assert!((nse_hb.top_y - (-200.0)).abs() < 1e-3);
}

#[test]
fn golden_ai_cld_los_pathfinding_forbidden_areas_and_tribe_bus() {
    // 1. `.cld` wall blocks `LyingFigure` visual detection through `AiSubsystem`.
    let mut world = CollisionWorld::new();
    world.walls.push(WallSegment {
        start: [-2000.0, 1000.0],
        end: [2000.0, 1000.0],
        y_top: -2500.0,
        y_bottom: 500.0,
        group: 1,
        material: 0,
    });

    let mut ai = AiSubsystem::default();
    ai.lighting = RoomLighting::Lit;
    ai.spawn_enemy(EnemySpecies::LyingFigure, 1, Vec3::ZERO, 0.0);
    // Player 2000mm ahead, behind wall at Z=1000 (outside 1000mm Normal feel range)
    ai.update_filtered_with_collision(
        Vec3::new(0.0, 0.0, 2000.0),
        std::f32::consts::PI,
        false,
        false,
        false,
        None,
        Some(&world),
        1.0 / 60.0,
    );
    if let ActiveEnemy::LyingFigure(ref scu) = ai.enemies[0].controller {
        assert_eq!(
            scu.state,
            ScuState::Wander,
            "SCU must remain in Wander when .cld wall occludes LOS"
        );
    } else {
        panic!("expected LyingFigure");
    }

    // 2. `EnemyPathState::set_path` steers around `.cld` wall when chasing.
    if let ActiveEnemy::LyingFigure(ref mut scu) = ai.enemies[0].controller {
        scu.state = ScuState::Chase;
    }
    ai.update_filtered_with_collision(
        Vec3::new(0.0, 0.0, 2000.0),
        std::f32::consts::PI,
        false,
        false,
        false,
        None,
        Some(&world),
        1.0 / 60.0,
    );
    if let ActiveEnemy::LyingFigure(ref scu) = ai.enemies[0].controller {
        assert_ne!(
            scu.path_state.state,
            PathSteerState::Clear,
            "enSetPath must engage obstacle avoidance against .cld wall"
        );
    }

    // 3. `RoomForbiddenAreas` sets `player_in_forbidden` flag when player stands inside room `0x07` rect.
    ai.set_room_forbidden_areas(1, 0x07, true);
    ai.update_filtered_with_collision(
        Vec3::new(83_000.0, 0.0, -70_000.0),
        0.0,
        false,
        false,
        false,
        None,
        None,
        1.0 / 60.0,
    );
    assert!(ai.forbidden_areas.flags.player_in_forbidden);

    // 4. `tribe_bus`: SCU entering Chase broadcasts 4000mm/120t alert (`tribe_id = 1`) that wakes
    //    a second occluded SCU into Precaution.
    let mut tribe_ai = AiSubsystem::default();
    tribe_ai.lighting = RoomLighting::Lit;
    // SCU #1 sees player unobstructed; SCU #2 is 2500mm away behind a wall.
    tribe_ai.spawn_enemy(EnemySpecies::LyingFigure, 1, Vec3::ZERO, 0.0);
    tribe_ai.spawn_enemy(
        EnemySpecies::LyingFigure,
        2,
        Vec3::new(0.0, 0.0, -2500.0),
        std::f32::consts::PI,
    );
    if let ActiveEnemy::LyingFigure(ref mut scu1) = tribe_ai.enemies[0].controller {
        scu1.state = ScuState::Precaution;
        scu1.state_timer = 1.6; // ready to transition into Chase on next tick
    }
    tribe_ai.update_filtered_with_collision(
        Vec3::new(0.0, 0.0, 1800.0),
        std::f32::consts::PI,
        false,
        false,
        false,
        None,
        None,
        1.0 / 60.0,
    );
    assert_eq!(
        tribe_ai.tribe_bus.active_count(),
        1,
        "SCU entering Chase must post tribe alert"
    );
    // Next tick: SCU #2 receives tribe alert and wakes from Wander -> Precaution
    tribe_ai.update_filtered_with_collision(
        Vec3::new(0.0, 0.0, 1800.0),
        std::f32::consts::PI,
        false,
        false,
        false,
        None,
        None,
        1.0 / 60.0,
    );
    if let ActiveEnemy::LyingFigure(ref scu2) = tribe_ai.enemies[1].controller {
        assert_eq!(scu2.state, ScuState::Precaution);
    }
}

#[test]
fn golden_hyper_spray_confuse_transitions() {
    // Regular enemies: White spray -> `Confuse`; Green spray -> instant kill.
    let mut scu = EnemyActor::new(ActiveEnemy::LyingFigure(LyingFigureController::new(
        1,
        Vec3::ZERO,
        0.0,
        DifficultyLevel::Normal,
    )));
    assert!(scu.receive_hyper_spray_hit(
        &ATK_HYPER_SPRAY_1,
        HyperSprayColor::White,
        DifficultyLevel::Normal,
    ));
    assert!(matches!(
        scu.controller,
        ActiveEnemy::LyingFigure(ref e) if e.state == ScuState::Confuse && e.sub_state == 0
    ));

    let mut mkn = EnemyActor::new(ActiveEnemy::Mannequin(MannequinController::new(
        2,
        Vec3::ZERO,
        0.0,
        DifficultyLevel::Normal,
    )));
    assert!(mkn.receive_hyper_spray_hit(
        &ATK_HYPER_SPRAY_1,
        HyperSprayColor::Yellow,
        DifficultyLevel::Normal,
    ));
    assert!(matches!(
        mkn.controller,
        ActiveEnemy::Mannequin(ref e) if e.state == MknState::Confuse && e.sub_state == 0
    ));

    let mut nse = EnemyActor::new(ActiveEnemy::Nurse(NurseController::new(
        3,
        Vec3::ZERO,
        0.0,
        DifficultyLevel::Normal,
    )));
    assert!(nse.receive_hyper_spray_hit(
        &ATK_HYPER_SPRAY_1,
        HyperSprayColor::White,
        DifficultyLevel::Normal,
    ));
    assert!(matches!(
        nse.controller,
        ActiveEnemy::Nurse(ref e) if e.state == NseState::Confuse && e.sub_state == 0
    ));

    let mut pap = EnemyActor::new(ActiveEnemy::AbstractDaddy(AbstractDaddyController::new(
        4,
        Vec3::ZERO,
        0.0,
        false,
        DifficultyLevel::Normal,
    )));
    assert!(pap.receive_hyper_spray_hit(
        &ATK_HYPER_SPRAY_1,
        HyperSprayColor::White,
        DifficultyLevel::Normal,
    ));
    assert!(matches!(
        pap.controller,
        ActiveEnemy::AbstractDaddy(ref e) if e.state == PapState::Confuse && e.sub_state == 0
    ));

    // Bosses (PH & Twin PH): White spray rejected; Green spray -> `Confuse`.
    let mut red = EnemyActor::new(ActiveEnemy::PyramidHead(PyramidHeadController::new(
        5,
        Vec3::ZERO,
        0.0,
    )));
    assert!(!red.receive_hyper_spray_hit(
        &ATK_HYPER_SPRAY_1,
        HyperSprayColor::White,
        DifficultyLevel::Normal,
    ));
    assert!(red.receive_hyper_spray_hit(
        &ATK_HYPER_SPRAY_1,
        HyperSprayColor::Green,
        DifficultyLevel::Normal,
    ));
    assert!(matches!(
        red.controller,
        ActiveEnemy::PyramidHead(ref e) if e.state == RedState::Confuse && e.sub_state == 0
    ));

    let mut oni = EnemyActor::new(ActiveEnemy::TwinPyramidHead(
        TwinPyramidHeadController::new(6, Vec3::ZERO, 0.0, 0, DifficultyLevel::Normal),
    ));
    assert!(oni.receive_hyper_spray_hit(
        &ATK_HYPER_SPRAY_1,
        HyperSprayColor::Purple,
        DifficultyLevel::Normal,
    ));
    assert!(matches!(
        oni.controller,
        ActiveEnemy::TwinPyramidHead(ref e) if e.state == OniState::Confuse && e.sub_state == 0
    ));

    // Green spray is still lethal to regular enemies.
    let mut scu_green = EnemyActor::new(ActiveEnemy::LyingFigure(LyingFigureController::new(
        7,
        Vec3::ZERO,
        0.0,
        DifficultyLevel::Normal,
    )));
    assert!(scu_green.receive_hyper_spray_hit(
        &ATK_HYPER_SPRAY_1,
        HyperSprayColor::Green,
        DifficultyLevel::Normal,
    ));
    assert!(scu_green.is_dead());
}

#[test]
fn golden_ph_cleave_instant_kill_friendly_fire_and_needle_sfx() {
    // 1. PH overhead chop (`51` retail / `0x2d` proto) -> `instant_kill = true` (`hp = -1.0`).
    let cleave = get_attack_spec(PH_OVERHEAD_CHOP_ATTACK_ID as usize).expect("PH cleave 51");
    let mut work = EnemyAttackWork::default();
    let mut guard = GuardState::default();
    let out = dispatch_enemy_attack_ex(
        EnemySpecies::PyramidHead,
        cleave,
        &mut work,
        cleave.first_hit_frame,
        Vec3::ZERO,
        0.0,
        Vec3::new(0.0, 0.0, 400.0),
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
    assert!(out.hit_player);
    assert!(!out.guarded);
    assert!(out.instant_kill);

    let mut arena = CombatArena::new();
    arena.player.health = 200.0; // Easy HP pool
    arena.player.apply_instant_kill();
    assert_eq!(arena.player.health, -1.0);
    assert_eq!(arena.player.mode, CombatMode::Dying);

    // 2. Friendly-fire immunities (`enCheckDamage` `0x001423a0` / `sh2pc 0x004a92ee`):
    //    SCU vs `42` (acid fog) and Creeper vs `57` (bite) return `None`.
    let mut stats = CreatureStats::new(500.0, 200.0, 0.0);
    assert_eq!(
        stats.check_damage(EnemySpecies::LyingFigure, 42, 7.0, false, None),
        None
    );
    assert_eq!(
        stats.check_damage(EnemySpecies::Creeper, 57, 5.0, false, None),
        None
    );
    // Cross-species is NOT immune.
    assert_eq!(
        stats.check_damage(EnemySpecies::Mannequin, 42, 7.0, false, None),
        Some(7.0)
    );

    // 3. Mandarin Needle SFX randomization (`shBattleAttackByEnemyNeedle` `0x00122d10`):
    //    `(rng_bits >> 10 & 1) + 0x2fdc` -> `0x2fdc` or `0x2fdd`.
    let needle = get_attack_spec(70).expect("ARM needle 70");
    let mut w0 = EnemyAttackWork::default();
    let out0 = dispatch_enemy_attack_ex(
        EnemySpecies::Mandarin,
        needle,
        &mut w0,
        needle.first_hit_frame,
        Vec3::ZERO,
        0.0,
        Vec3::new(0.0, 0.0, 300.0),
        std::f32::consts::PI,
        &mut guard,
        EnemyAttackGuardInput::default(),
        2,
        false,
        0,
        None,
    );
    assert_eq!(out0.sfx_id, Some(0x2fdc));

    let mut w1 = EnemyAttackWork::default();
    let out1 = dispatch_enemy_attack_ex(
        EnemySpecies::Mandarin,
        needle,
        &mut w1,
        needle.first_hit_frame,
        Vec3::ZERO,
        0.0,
        Vec3::new(0.0, 0.0, 300.0),
        std::f32::consts::PI,
        &mut guard,
        EnemyAttackGuardInput::default(),
        2,
        false,
        1 << 10,
        None,
    );
    assert_eq!(out1.sfx_id, Some(0x2fdd));
}
