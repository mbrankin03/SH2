use super::*;

#[test]
fn hyper_spray_cone_taper_shake_recharge_and_color_stun() {
    // 1. 5-ray cone geometry (`shGetHumanAttackSprayPos` 0x00121630):
    //    - Ray 0: center (+Z)
    //    - Rays 1 & 3 (pitch ±0.41887903): unnormalized (0, ±sin(0.41887903), 1) -> angle = atan(sin(0.41887903))
    //    - Rays 2 & 4 (yaw ±0.41887903): exact 0.41887903 rad
    let rays = generate_hyper_spray_rays(Vec3::Z);
    assert!((rays[0] - Vec3::Z).length() < 1e-5);
    let expected_pitch_angle = HYPER_SPRAY_HALF_ANGLE_RAD.sin().atan();
    for &idx in &[1usize, 3] {
        let angle = rays[idx].dot(Vec3::Z).clamp(-1.0, 1.0).acos();
        assert!((angle - expected_pitch_angle).abs() < 1e-4);
    }
    for &idx in &[2usize, 4] {
        let angle = rays[idx].dot(Vec3::Z).clamp(-1.0, 1.0).acos();
        assert!((angle - HYPER_SPRAY_HALF_ANGLE_RAD).abs() < 1e-4);
    }

    // 2. Range taper below 10.0s (`shBattleAttackByHumanFog` 0x00121a40)
    assert_eq!(
        hyper_spray_effective_range(20.0, -125.0, 1000.0),
        (-125.0, 1000.0)
    );
    assert_eq!(
        hyper_spray_effective_range(10.0, -125.0, 1000.0),
        (-125.0, 1000.0)
    );
    assert_eq!(
        hyper_spray_effective_range(5.0, -125.0, 1000.0),
        (-62.5, 500.0)
    );
    assert_eq!(hyper_spray_effective_range(0.0, -125.0, 1000.0), (0.0, 0.0));

    // 3. Shake recharge (`upper_attack` 0x0021ef50): 200 -> 199 -> 19.9s at frame 7.0 (0x1fe)
    let mut ctrl = CombatController::new(false, false);
    ctrl.equip_weapon(WeaponGrip::HyperSpray);
    ctrl.mode = CombatMode::Ready;
    ctrl.hyper_spray_charge = 0.0;
    ctrl.handle_combat_inputs(true, true, true, false, 1.0 / 60.0);
    assert_eq!(ctrl.mode, CombatMode::Reload);
    assert_eq!(ctrl.reload_transfer_frame, 7.0);
    ctrl.anim_frame = 7.0;
    ctrl.handle_combat_inputs(true, false, false, false, 1.0 / 60.0);
    assert_eq!(ctrl.hyper_spray_shakes, 199);
    assert!((ctrl.hyper_spray_charge - 19.9).abs() < 1e-4);

    // 4. Color tiers (`GameSaveSprayPower` 0x00290c20)
    assert_eq!(HyperSprayColor::from_rank_score(0), HyperSprayColor::Purple);
    assert_eq!(HyperSprayColor::from_rank_score(6), HyperSprayColor::White);
    assert_eq!(
        HyperSprayColor::from_rank_score(80),
        HyperSprayColor::Yellow
    );
    assert_eq!(
        HyperSprayColor::from_rank_score(100),
        HyperSprayColor::Green
    );
    assert_eq!(HyperSprayColor::Green.particle_abgr(), 0xff40_ff40);

    // 5. Color stun & Green lethality in CombatArena
    let mut arena = CombatArena::new();
    arena.player.equip_weapon(WeaponGrip::HyperSpray);
    arena.player.mode = CombatMode::Ready;
    arena.player.hyper_spray_color = HyperSprayColor::White;
    // White spray does NOT affect bosses (Pyramid Head = ai.enemies[7])
    arena.ai.enemies[7].snap_pose(Vec3::new(0.0, 0.0, 600.0), 0.0);
    let ph_hp = arena.ai.enemies[7].stats().health;
    arena.tick(true, true, true, 1.0 / 60.0);
    assert_eq!(arena.player.pending_sfx, Some(SE_HYPER_SPRAY_SHOT));
    arena.player.anim_frame = 8.0;
    arena.tick(true, false, true, 1.0 / 60.0);
    assert_eq!(arena.ai.enemies[7].stats().health, ph_hp);

    // Green spray kills regular enemy (Lying Figure = ai.enemies[0]) immediately
    arena.ai.enemies[7].snap_pose(Vec3::new(0.0, 0.0, 5800.0), 0.0);
    arena.ai.enemies[0].snap_pose(Vec3::new(0.0, 0.0, 600.0), 0.0);
    arena.player.hyper_spray_color = HyperSprayColor::Green;
    arena.player.anim_frame = 9.0;
    arena.tick(true, false, true, 1.0 / 60.0);
    assert!(arena.ai.enemies[0].is_dead());
}

#[test]
fn swept_melee_blade_quad_and_3d_shotgun_cone_geometry() {
    // 1. Swept melee blade quad catches enemy swept across arc, rejects enemy beyond max_range
    let origin = Vec3::new(0.0, -1000.0, 200.0);
    let prev_tip = origin + Vec3::new(-300.0, 0.0, 200.0);
    let quad = SweptBladeQuad::new(origin, Vec3::Z, -150.0, 350.0, Some(prev_tip));

    let swept_enemy = CombatHitbox::new_standing(Vec3::new(-120.0, 0.0, 320.0), 100.0, 1700.0);
    assert!(swept_enemy.intersects_swept_quad(&quad));

    // Enemy at Z=1100 is well beyond Plank's 350mm reach (old static 1600mm segment would falsely hit!)
    let far_enemy = CombatHitbox::new_standing(Vec3::new(0.0, 0.0, 1100.0), 150.0, 1700.0);
    assert!(!far_enemy.intersects_swept_quad(&quad));

    // Degenerate first-frame quad (`prev_tip = None` -> `prev_tip == curr_tip`) must NOT falsely hit
    // collinear distant enemies ahead or behind the player!
    let first_frame_quad = SweptBladeQuad::new(origin, Vec3::Z, -150.0, 350.0, None);
    let collinear_far_ahead =
        CombatHitbox::new_standing(Vec3::new(0.0, 0.0, 5000.0), 150.0, 1700.0);
    let collinear_far_behind =
        CombatHitbox::new_standing(Vec3::new(0.0, 0.0, -5000.0), 150.0, 1700.0);
    let collinear_in_range = CombatHitbox::new_standing(Vec3::new(0.0, 0.0, 450.0), 150.0, 1700.0);
    assert!(!collinear_far_ahead.intersects_swept_quad(&first_frame_quad));
    assert!(!collinear_far_behind.intersects_swept_quad(&first_frame_quad));
    assert!(collinear_in_range.intersects_swept_quad(&first_frame_quad));

    // 2. Shotgun 10-pellet 3D cone (`shBattleAttackByHumanGunshotTypeB` 0x00120f30)
    let mut rng_a = CombatRng::new(0x1234_5678);
    let mut rng_b = CombatRng::new(0x1234_5678);
    let rays_a = generate_shotgun_cone_rays(Vec3::Z, &mut rng_a);
    let rays_b = generate_shotgun_cone_rays(Vec3::Z, &mut rng_b);
    assert_eq!(rays_a.len(), SHOTGUN_PELLET_COUNT);
    assert_eq!(rays_a, rays_b);

    let mut has_vertical_spread = false;
    for r in rays_a {
        assert!((r.length() - 1.0).abs() < 1e-5);
        let angle = r.dot(Vec3::Z).clamp(-1.0, 1.0).acos();
        assert!(
            angle <= SHOTGUN_CONE_HALF_ANGLE_RAD + 1e-4,
            "pellet angle {} exceeded 30 deg ({})",
            angle,
            SHOTGUN_CONE_HALF_ANGLE_RAD
        );
        if r.y.abs() > 0.01 {
            has_vertical_spread = true;
        }
    }
    assert!(
        has_vertical_spread,
        "shotgun cone must have 3D vertical spread"
    );
}

#[test]
fn guard_block_auto_aim_and_los_gated_stomp_parity() {
    // 1. Guard/Block (`PlayerChectGuardSuccess` 0x001101d0 / sh2pc 0x00534210)
    assert!(is_guardable_attack(42, 0)); // Acid spray: Beginner/Easy only
    assert!(is_guardable_attack(42, 1));
    assert!(!is_guardable_attack(42, 2)); // Not guardable on Normal/Hard
    assert!(is_guardable_attack(44, 3)); // Strike guardable on Hard
    assert!(!is_guardable_attack(51, 0)); // PH overhead chop not guardable

    // Normal difficulty requires rising edge trigger + hold, facing attacker (> PI/2)
    let mut gs = GuardState::default();
    assert!(!check_guard_success(
        &mut gs, true, 2, false, true, true, 44, 0.0, PI
    ));
    assert!(check_guard_success(
        &mut gs, true, 2, true, true, true, 44, 0.0, PI
    ));
    // Continues guarding while held
    assert!(check_guard_success(
        &mut gs, true, 2, false, true, true, 44, 0.0, PI
    ));
    // Fails if facing same direction as attacker (attacked from behind: delta = 0 <= PI/2)
    assert!(!check_guard_success(
        &mut gs, true, 2, false, true, true, 44, 0.0, 0.0
    ));
    // Boundary: exactly PI/2 fails (strictly > PI/2)
    assert!(!check_guard_success(
        &mut gs, true, 2, false, true, true, 44, 0.0, FRAC_PI_2
    ));
    // Clears latch when no enemy attack is active
    assert!(!check_guard_success(
        &mut gs, false, 2, false, true, true, 44, 0.0, PI
    ));
    assert!(!gs.guard_armed);

    // 2. Auto-Aim (`shBattleGetTargetEnemy` 0x00124390 & `shBattleChangeTargetEnemy` 0x001244d0)
    let candidates = [
        TargetCandidate {
            index: 0,
            position: Vec3::new(0.0, 0.0, 400.0),
            is_downed: true,
            is_dead: false,
        },
        TargetCandidate {
            index: 1,
            position: Vec3::new(300.0, 0.0, 1000.0),
            is_downed: false,
            is_dead: false,
        },
        TargetCandidate {
            index: 2,
            position: Vec3::new(-400.0, 0.0, 900.0),
            is_downed: false,
            is_dead: false,
        },
    ];
    // Prefers upright enemy (index 2, dist ~984) over closer downed enemy (index 0, dist 400)
    assert_eq!(
        select_auto_aim_target(Vec3::ZERO, &candidates, 5000.0, |_| true),
        Some(2)
    );
    // Falls back to downed enemy if upright enemies are occluded
    assert_eq!(
        select_auto_aim_target(Vec3::ZERO, &candidates, 5000.0, |p| p.z < 500.0),
        Some(0)
    );
    // Cycle right (+1) from index 2 selects index 1 (rel_yaw > 0)
    assert_eq!(
        cycle_auto_aim_target(Vec3::ZERO, 0.0, Some(2), 1, &candidates, 5000.0, |_| true),
        Some(1)
    );
    // Cycle left (-1) from index 1 selects index 2 (rel_yaw < 0)
    assert_eq!(
        cycle_auto_aim_target(Vec3::ZERO, 0.0, Some(1), -1, &candidates, 5000.0, |_| true),
        Some(2)
    );

    // 3. Auto-Aim yaw step (`PlayerCheckAimingToEnemy` 0x0021c7a0)
    let dt = 1.0 / 60.0;
    let new_yaw = aim_turn_toward_target(Vec3::ZERO, 0.0, Vec3::new(1000.0, 0.0, 0.0), dt);
    let expected_step = (FRAC_PI_2 / AUTO_AIM_ANGLE_DIVISOR) * dt * AUTO_AIM_TURN_SPEED;
    assert!((new_yaw - expected_step).abs() < 1e-5);

    // 4. LOS-gated Stomp (`shBattleGetNearDeadlyTargetEnemy` 0x00124800, 600.0 mm)
    let stomp_ok = [TargetCandidate {
        index: 0,
        position: Vec3::new(0.0, 0.0, STOMP_TARGET_MAX_DIST_MM),
        is_downed: true,
        is_dead: false,
    }];
    assert_eq!(
        find_near_deadly_target(Vec3::ZERO, &stomp_ok, |_| true),
        Some(0)
    );
    assert_eq!(
        find_near_deadly_target(Vec3::ZERO, &stomp_ok, |_| false),
        None
    );

    let stomp_too_far = [TargetCandidate {
        index: 0,
        position: Vec3::new(0.0, 0.0, STOMP_TARGET_MAX_DIST_MM + 1.0),
        is_downed: true,
        is_dead: false,
    }];
    assert_eq!(
        find_near_deadly_target(Vec3::ZERO, &stomp_too_far, |_| true),
        None
    );
}

#[test]
fn grapple_retail_ids_6dps_no_creeper_and_zero_passive_decay() {
    // Retail PC +6 strike/hug IDs (`sh2pc.exe` 0x00629000 / 0x005340b0)
    assert_eq!(
        (
            SPEC_PYRAMID_HEAD.strike_id,
            SPEC_PYRAMID_HEAD.hug_id,
            SPEC_PYRAMID_HEAD.hold_dps
        ),
        (53, 54, 6.0)
    );
    assert_eq!(
        (
            SPEC_FLESH_LIPS.strike_id,
            SPEC_FLESH_LIPS.hug_id,
            SPEC_FLESH_LIPS.hold_dps
        ),
        (60, 61, 6.0)
    );
    assert_eq!(
        (
            SPEC_ABSTRACT_DADDY.strike_id,
            SPEC_ABSTRACT_DADDY.hug_id,
            SPEC_ABSTRACT_DADDY.hold_dps
        ),
        (63, 64, 6.0)
    );
    assert_eq!(
        (
            SPEC_MARY_BOSS.strike_id,
            SPEC_MARY_BOSS.hug_id,
            SPEC_MARY_BOSS.hold_dps
        ),
        (65, 66, 6.0)
    );
    assert_eq!(
        (
            SPEC_MARY_MOTH_SWARM.strike_id,
            SPEC_MARY_MOTH_SWARM.hug_id,
            SPEC_MARY_MOTH_SWARM.hold_dps
        ),
        (68, 69, 1.5)
    );

    // Retail PC Beginner row matches Easy (`0x005340b0`)
    assert_eq!(PS2_HURIHODOKI_TIMER[0], [0.35, 0.40, 0.50, 0.65, 0.50]);

    // Fabricated Creeper grapple removed
    assert!(get_grapple_spec(BestiaryId::Creeper).is_none());

    // Zero passive decay in GrappleSession::update over 2 full seconds with no button inputs
    let mut arena = CombatArena::new();
    let pap_idx = 6;
    // Place Abstract Daddy facing James (`yaw = PI`) so authentic `shBattleAttackByEnemyStrike`
    // (`0x00122550`) connects on tick 2 (tick 1 seeds `prev_weapon_tip`).
    arena.ai.enemies[pap_idx].snap_pose(Vec3::new(0.0, 0.0, 350.0), std::f32::consts::PI);
    arena.ai.enemies[pap_idx].set_attacking(true);
    arena.tick(false, false, false, 1.0 / 60.0);
    arena.tick(false, false, false, 1.0 / 60.0);
    assert_eq!(arena.player.mode, CombatMode::Held);
    let initial_gauge = arena.grapple_session.as_ref().unwrap().struggle_gauge;

    // Advance past `GrapplePhase::Latching` (`james_grab_clip`: 15 frames @ 22.5 fps) into `Holding`.
    for _ in 0..60 {
        if arena.grapple_session.as_ref().map(|s| s.phase)
            == Some(sh2_core::combat::grapple::GrapplePhase::Holding)
        {
            break;
        }
        arena.tick(false, false, false, 1.0 / 60.0);
    }
    assert_eq!(
        arena.grapple_session.as_ref().unwrap().phase,
        sh2_core::combat::grapple::GrapplePhase::Holding
    );
    let initial_hp = arena.player.health;

    // Advance 60 ticks (1.0 second) in `Holding` with zero struggle input
    for _ in 0..60 {
        arena.tick(false, false, false, 1.0 / 60.0);
    }
    assert_eq!(arena.player.mode, CombatMode::Held);
    assert_eq!(
        arena.grapple_session.as_ref().unwrap().struggle_gauge,
        initial_gauge
    );
    // 6.0 DPS hold damage applied over 1.0 second
    assert!((initial_hp - arena.player.health - 6.0).abs() < 0.2);
}
