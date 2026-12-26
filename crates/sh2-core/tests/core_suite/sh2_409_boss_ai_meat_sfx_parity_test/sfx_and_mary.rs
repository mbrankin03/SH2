//! SH2-409 parity tests: Twin PH `ru25` / global enemy-on-James strike SFX & 100 ms queue
//! (`PlayerCheckSoundUpper` `0x00284fd0`, `shBattleSetSoundDamage` `0x001207c0`, `enSoundSetQueue`
//! `0x00146d30`) plus Mary Boss `ru73` `Generate` steering, `ru73.cld` wall containment, and moth
//! swarm `-16800.0 mm` chest-level altitude (`en_bos.c`, `en_insect.c`).

use glam::Vec3;
use sh2_assets::formats::cld::parse_cld;
use sh2_assets::AssetPathResolver;
use sh2_core::ai::creatures::insects::{
    InsectState, RoomInsectController, INSECT_APPROACH_TIMEOUT_TICKS_PC,
    INSECT_ROOFTOP_ATTACK_TARGET_Y_MM,
};
use sh2_core::ai::creatures::mary::{BosState, BOS_HOVER_CENTER_Y_MM};
use sh2_core::ai::creatures::EnemySpecies;
use sh2_core::ai::sensory::{DifficultyLevel, PerceivableTarget};
use sh2_core::ai::{ActiveEnemy, AiSubsystem};
use sh2_core::collision::CollisionWorld;
use sh2_core::combat::attack_list::{
    resolve_enemy_hit_sfx, resolve_player_damage_impact_sfx, EnemyHitSoundQueue, WeaponGrip,
    ENEMY_HIT_SOUND_QUEUE_CAPACITY, FIREARM_HIT_SFX_DELAY_SECS, SE_GUARD_RECOIL_IMPACT,
    SE_GUARD_RECOIL_VOCAL,
};
use sh2_core::combat::{CombatController, CombatMode};

const DT_60HZ: f32 = 1.0 / 60.0;

#[test]
fn sh2_409_twin_ph_and_global_enemy_hit_sfx_and_100ms_delayed_queue() {
    // 1. Hurt vocal grunt modulo strictly 3 (`0x2b0c..=0x2b0e` = `11020..=11022`, NEVER 11023).
    for seed in 0..30u32 {
        let mut ctrl = CombatController::new(false, false);
        ctrl.apply_damage_with_attack_id(5.0, false, Some(56), seed);
        let vocal = ctrl.pending_sfx.expect("hurt vocal SFX");
        assert!(
            (11020..=11022).contains(&vocal),
            "Hurt grunt must be 11020..=11022 (got {vocal} for seed {seed})"
        );
        assert_eq!(ctrl.pending_impact_sfx, Some(0x3efb));
    }

    // 2. Global enemy-on-James strike impact SEs (`PlayerCheckSoundUpper` `0x00284fd0` / `0x0054a1d0`).
    for id in [44u32, 45, 46, 47, 48, 49, 67] {
        assert_eq!(resolve_player_damage_impact_sfx(id, false, 0), Some(0x2b3d));
    }
    assert_eq!(resolve_player_damage_impact_sfx(50, false, 0), Some(0x3ef9));
    assert_eq!(resolve_player_damage_impact_sfx(56, false, 0), Some(0x3efb));
    assert!(matches!(
        resolve_player_damage_impact_sfx(60, false, 0),
        Some(0x484a | 0x484b)
    ));
    assert!(matches!(
        resolve_player_damage_impact_sfx(60, false, 1),
        Some(0x484a | 0x484b)
    ));
    assert!(matches!(
        resolve_player_damage_impact_sfx(65, false, 0),
        Some(0x49a8 | 0x49a9)
    ));
    assert_eq!(resolve_player_damage_impact_sfx(51, true, 0), Some(0x3ef8));
    assert_eq!(resolve_player_damage_impact_sfx(55, true, 0), Some(0x3efa));

    let mut guard_ctrl = CombatController::new(false, false);
    guard_ctrl.apply_guard_chip_damage(5.0);
    assert_eq!(guard_ctrl.pending_sfx, Some(SE_GUARD_RECOIL_VOCAL));
    assert_eq!(guard_ctrl.pending_impact_sfx, Some(SE_GUARD_RECOIL_IMPACT));

    let mut ik_ctrl = CombatController::new(false, false);
    ik_ctrl.apply_instant_kill();
    assert_eq!(ik_ctrl.mode, CombatMode::Dying);
    assert_eq!(ik_ctrl.pending_sfx, Some(11024));
    assert_eq!(ik_ctrl.pending_impact_sfx, Some(0x3ef8));

    // 3. PH / Twin PH firearm hits (`Handgun | Shotgun | HuntingRifle`) -> `0x3eee` @ `1.0`.
    for species in [EnemySpecies::PyramidHead, EnemySpecies::TwinPyramidHead] {
        for weapon in [
            WeaponGrip::Handgun,
            WeaponGrip::Shotgun,
            WeaponGrip::HuntingRifle,
        ] {
            assert_eq!(
                resolve_enemy_hit_sfx(species, weapon, false, false, 7),
                Some((0x3eee, 1.0))
            );
        }
    }

    // 4. `EnemyHitSoundQueue` (`enSoundSetQueue` `0x00146d30`): 8-slot cap & `0.1 s` delay.
    let mut queue = EnemyHitSoundQueue::new();
    for i in 0..ENEMY_HIT_SOUND_QUEUE_CAPACITY {
        assert!(queue.push(0x3eee + i as u32, 1.0, FIREARM_HIT_SFX_DELAY_SECS));
    }
    assert!(!queue.push(0x3eee, 1.0, FIREARM_HIT_SFX_DELAY_SECS));
    assert_eq!(queue.len(), 8);

    let mut ready = Vec::new();
    for _ in 0..5 {
        queue.tick_drain(DT_60HZ, &mut ready);
        assert!(ready.is_empty());
    }
    // 2 more ticks @ 60 Hz (`7/60 = 0.1167 s > 0.1 s`, avoiding IEEE-754 `0.1 - 6*(1/60) = 3.7e-9`).
    queue.tick_drain(DT_60HZ, &mut ready);
    queue.tick_drain(DT_60HZ, &mut ready);
    assert_eq!(ready.len(), 8);
    assert!(queue.is_empty());
}

#[test]
fn sh2_409_mary_generate_steering_ru73_wall_containment_and_moth_altitude() {
    // 1. Live `AiSubsystem`: Mary in `Generate` steers toward James and exits when moths escape.
    let mut ai = AiSubsystem::default();
    ai.difficulty = DifficultyLevel::Normal;
    let player_pos = Vec3::new(60_000.0, -16_005.0, 58_000.0);
    ai.spawn_enemy(
        EnemySpecies::MaryBoss,
        1,
        Vec3::new(60_000.0, BOS_HOVER_CENTER_Y_MM, 62_000.0),
        std::f32::consts::PI,
    );
    assert!(ai.enemies[0].should_resolve_world_collision());
    assert!(!ai.enemies[0].should_snap_to_floor());
    assert!((ai.enemies[0].world_collision_y_bottom_offset() - 400.0).abs() < 1e-4);

    let mut saw_generate = false;
    for _ in 0..180 {
        ai.update(player_pos, 0.0, true, false, false, DT_60HZ);
        if let ActiveEnemy::MaryBoss(ref m) = ai.enemies[0].controller {
            if m.state == BosState::Generate {
                saw_generate = true;
            }
            let dist_xz = (m.position.x - player_pos.x).hypot(m.position.z - player_pos.z);
            assert!(
                dist_xz < 5500.0,
                "Mary in Generate must steer toward James (dist_xz={dist_xz})"
            );
        }
    }
    assert!(saw_generate);
    assert!(ai
        .enemies
        .iter()
        .any(|e| matches!(e.controller, ActiveEnemy::RoomInsect(_))));

    for e in &mut ai.enemies {
        if let ActiveEnemy::RoomInsect(ref mut ins) = e.controller {
            if matches!(ins.state, InsectState::Approach | InsectState::Attack) {
                ins.state = InsectState::Escape;
                ins.sub_state = 0;
            }
        }
    }
    if let ActiveEnemy::MaryBoss(ref mut m) = ai.enemies[0].controller {
        m.state = BosState::Generate;
        m.sub_state = 1;
    }
    ai.update(player_pos, 0.0, true, false, false, DT_60HZ);
    let ActiveEnemy::MaryBoss(ref m) = ai.enemies[0].controller else {
        panic!("expected MaryBoss");
    };
    assert_eq!(m.state, BosState::Distance);

    // 2. Retail `ru73.cld` wall containment WITHOUT floor snapping (`enFlyingFunc` `0x00144a60`).
    let resolver = AssetPathResolver::resolve();
    let cld_path = resolver.data_dir.join("bg/ru/ru73.cld");
    if cld_path.exists() {
        let cld = parse_cld(&std::fs::read(&cld_path).unwrap()).expect("parse ru73.cld");
        let world = CollisionWorld::from_cld(&cld);

        let mut wall_ai = AiSubsystem::default();
        wall_ai.difficulty = DifficultyLevel::Hard;
        wall_ai.spawn_enemy(
            EnemySpecies::MaryBoss,
            10,
            Vec3::new(62_900.0, BOS_HOVER_CENTER_Y_MM, 60_000.0),
            std::f32::consts::FRAC_PI_2,
        );
        if let ActiveEnemy::MaryBoss(ref mut m) = wall_ai.enemies[0].controller {
            m.move_angle = std::f32::consts::FRAC_PI_2;
            m.cur_horiz_speed = 1500.0;
        }
        let target_east = Vec3::new(66_000.0, -16_005.0, 60_000.0);
        for _ in 0..90 {
            wall_ai.update_filtered_with_collision(
                target_east,
                0.0,
                true,
                false,
                false,
                None,
                Some(&world),
                DT_60HZ,
            );
        }
        let pos = wall_ai.enemies[0].position();
        assert!(pos.x <= 63_260.0 && pos.x >= 56_740.0, "got x={}", pos.x);
        assert!(pos.y < -16_900.0, "must stay aloft, got y={}", pos.y);
    }

    // 3. Moth swarm targets `-16800.0 mm` across `Approach`, `Attack`, and `Chase`,
    //    and escapes on retail PC `Approach` timeout when dodged.
    let floor_james =
        PerceivableTarget::new(Vec3::new(60_000.0, -16_005.0, 60_000.0), 0.0, true, false);
    for (state, leader) in [
        (InsectState::Approach, None),
        (InsectState::Attack, None),
        (
            InsectState::Chase,
            Some((
                InsectState::Attack,
                Vec3::new(60_000.0, -16_800.0, 60_000.0),
            )),
        ),
    ] {
        let mut moth = RoomInsectController::new(
            99,
            Vec3::new(60_000.0, -16_800.0, 60_600.0),
            std::f32::consts::PI,
            state == InsectState::Approach,
        );
        moth.state = state;
        moth.sub_state = 1;
        for _ in 0..120 {
            moth.update_with_difficulty_and_collision(
                &floor_james,
                leader,
                false,
                DifficultyLevel::Normal,
                None,
                DT_60HZ,
            );
        }
        assert!(
            (moth.position.y - INSECT_ROOFTOP_ATTACK_TARGET_Y_MM).abs() < 350.0,
            "{state:?} y={}",
            moth.position.y
        );
    }

    let mut leader = RoomInsectController::new(
        100,
        Vec3::new(60_000.0, -16_800.0, 65_000.0),
        std::f32::consts::PI,
        true,
    );
    let ticks = INSECT_APPROACH_TIMEOUT_TICKS_PC[DifficultyLevel::Normal.as_index()] as usize + 5;
    for _ in 0..ticks {
        let dodged_james = PerceivableTarget::new(
            Vec3::new(leader.position.x + 4000.0, -16_005.0, leader.position.z),
            0.0,
            true,
            false,
        );
        leader.update_with_difficulty_and_collision(
            &dodged_james,
            None,
            false,
            DifficultyLevel::Normal,
            None,
            DT_60HZ,
        );
    }
    assert_eq!(leader.state, InsectState::Escape);
}
