//! Deterministic golden-vector verification tests for `SH2-281` (Audit v3 D3):
//! - Enemy-to-Maria `Strike` / `Hug` hit persistence (`MariaCheckDamage` `0x002270d0`)
//! - Creeper `on_damage_applied()` FSM parity (`enTYUCtrlDown` `0x00166330`)
//! - Hyper Spray live difficulty & `atk.id` (`8`/`9`) propagation (`enCheckSpray` `0x001425a0`)
//! - `select_enemy_dispatcher` `kind == 3` exact IDs (`shBattleExecAttackQueue` `0x00123760`)
//! - `GrappleSpec.grab_range` parity with retail `sh2_attack_list` (`sh2pc.exe` `0x00629000`)
//! - `shGetEnemyAttackStartPos` (`0x00122150` + all 11 `shGetEnemy*AttackPos` bone helpers)
//! - `PLAYER_POST_HURT_INVULN_SECS` (`2.0s`, `m3_play_2d.c:1649` / `shBattleNoDamageHumanJames`)

use glam::{Mat4, Vec3};
use sh2_core::ai::creatures::creeper::{
    CreeperController, TyuState, TYU_DEATH_TIMER_TICKS, TYU_DOWN_TIME_TICKS,
};
use sh2_core::ai::creatures::mannequin::{MannequinController, MknState};
use sh2_core::ai::creatures::mary::MaryBossController;
use sh2_core::ai::creatures::nurse::{NseState, NurseController};
use sh2_core::ai::creatures::pyramid_head::{PyramidHeadController, RedState};
use sh2_core::ai::creatures::EnemySpecies;
use sh2_core::ai::maria::MariaMainState;
use sh2_core::ai::sensory::{DifficultyLevel, PerceivableTarget};
use sh2_core::ai::{ActiveEnemy, EnemyActor};
use sh2_core::combat::attack_list::{
    get_attack_spec, HyperSprayColor, ATK_HANDGUN_STANDING, ATK_HYPER_SPRAY_1, ATK_HYPER_SPRAY_2,
    ATK_PLANK_HEAVY, ATK_STOMPS,
};
use sh2_core::combat::controller::PLAYER_POST_HURT_INVULN_SECS;
use sh2_core::combat::enemy_attack::{
    dispatch_enemy_attack_ex, select_enemy_dispatcher, EnemyAttackDispatcher,
    EnemyAttackGuardInput, EnemyAttackWork,
};
use sh2_core::combat::enemy_attack_origin::{
    compute_enemy_attack_start_pos, compute_scu_fog_ray_origin, enemy_attack_bone_spec,
    BOS_MOTH_SWARM_Y_OFFSET_MM, SCU_FOG_ORIGIN_Y_OFFSET_MM, SCU_FOG_SPREAD_RAD,
};
use sh2_core::combat::grapple::{
    SPEC_ABSTRACT_DADDY, SPEC_FLESH_LIPS, SPEC_MARY_BOSS, SPEC_MARY_MOTH_SWARM, SPEC_PYRAMID_HEAD,
};
use sh2_core::combat::{CombatArena, CombatMode, GuardState};

#[test]
fn maria_receives_swept_strike_and_hug_hits_across_consecutive_ticks() {
    // 1. Mannequin Strike (`44`, kind == 2) against companion Maria across consecutive ticks.
    let mut arena = CombatArena::new();
    arena.ai.enemies.clear();
    let mut mkn = MannequinController::new(1, Vec3::ZERO, 0.0, DifficultyLevel::Normal);
    mkn.state = MknState::Attack;
    mkn.sub_state = 1;
    mkn.is_kick_next = false;
    mkn.anim.sync_mannequin(MknState::Attack, false);
    mkn.anim.update(
        sh2_core::animation::MODE4_POSE_BLEND_DURATION_SECS + 18.0 / 30.0,
        0.0,
    );
    let actor = EnemyActor::new(ActiveEnemy::Mannequin(mkn));
    arena.ai.enemies.push(actor);

    // Put James safely far away and Maria right in front of the Mannequin's swept Strike.
    arena.player_position = Vec3::new(0.0, 0.0, -5000.0);
    arena.ai.maria.is_present = true;
    arena.ai.maria.health = 100.0;
    arena.ai.maria.max_health = 100.0;
    arena.ai.maria.invuln_timer = 0.0;
    arena.ai.maria.position = Vec3::new(0.0, 0.0, 300.0);
    arena.ai.maria.yaw = std::f32::consts::PI;

    let initial_hp = arena.ai.maria.health;
    // Tick across the swept window so `maria_attack_work.prev_weapon_tip` seeds then intersects.
    for _ in 0..10 {
        arena.ai.enemies[0].set_position(Vec3::ZERO);
        arena.ai.enemies[0].set_yaw(0.0);
        if let ActiveEnemy::Mannequin(ref mut e) = arena.ai.enemies[0].controller {
            e.state = MknState::Attack;
            e.sub_state = 1;
        }
        arena.tick(false, false, false, 1.0 / 60.0);
    }
    assert!(
        arena.ai.maria.health < initial_hp,
        "Maria must receive Mannequin swept Strike hit across consecutive ticks (hp={}, init={})",
        arena.ai.maria.health,
        initial_hp
    );
    assert!(
        arena.ai.enemies[0].maria_attack_work.hit_already,
        "maria_attack_work.hit_already must be set independently of James"
    );
    assert!(
        !arena.ai.enemies[0].attack_work.hit_already,
        "James was out of range so enemy.attack_work.hit_already must remain false"
    );

    // 2. Pyramid Head Hug (`54`, kind == 6, `RedState::Grab` `sub_state == 3`) against Maria.
    arena.ai.enemies.clear();
    let mut ph = PyramidHeadController::new(2, Vec3::ZERO, 0.0);
    ph.state = RedState::Grab;
    ph.sub_state = 3;
    ph.is_hugging_player = true;
    ph.active_attack_id = Some(54);
    let mut ph_actor = EnemyActor::new(ActiveEnemy::PyramidHead(ph));
    ph_actor.is_grappling_player = true;
    arena.ai.enemies.push(ph_actor);
    arena.ai.maria.health = 100.0;
    arena.ai.maria.main_state = MariaMainState::Stand;
    arena.ai.maria.invuln_timer = 0.0;
    // PH `enSetSize` radius = 150mm, `54` max_range = 250mm -> swept quad spans z = [150, 400].
    arena.ai.maria.position = Vec3::new(0.0, 0.0, 275.0);

    for _ in 0..4 {
        arena.ai.enemies[0].set_position(Vec3::ZERO);
        arena.ai.enemies[0].set_yaw(0.0);
        arena.ai.enemies[0].is_grappling_player = true;
        arena.ai.maria.position = Vec3::new(0.0, 0.0, 275.0);
        if let ActiveEnemy::PyramidHead(ref mut e) = arena.ai.enemies[0].controller {
            e.state = RedState::Grab;
            e.sub_state = 3;
            e.is_hugging_player = true;
            e.active_attack_id = Some(54);
        }
        arena.tick(false, false, false, 1.0 / 60.0);
    }
    assert!(
        arena.ai.maria.health < 100.0,
        "Maria must receive Pyramid Head swept Hug hit across consecutive ticks (hp={})",
        arena.ai.maria.health
    );

    // 3. `on_attack_swing_start` resets both `attack_work` and `maria_attack_work`.
    arena.ai.enemies[0].on_attack_swing_start();
    assert!(arena.ai.enemies[0]
        .maria_attack_work
        .prev_weapon_tip
        .is_none());
    assert!(!arena.ai.enemies[0].maria_attack_work.hit_already);
}

#[test]
fn creeper_damage_fsm_via_enemy_actor_preserves_wall_fall_knockdown_and_death_countdown() {
    // 1. Non-lethal knockdown (`endurance <= 0`) uses `TYU_DOWN_TIME_TICKS` (400 ticks on Normal)
    //    and does NOT double-subtract HP.
    let mut actor = EnemyActor::new(ActiveEnemy::Creeper(
        CreeperController::new_with_difficulty(1, Vec3::ZERO, 0.0, DifficultyLevel::Normal),
    ));
    // Creeper starts with 400 HP, 150 endurance. Plank heavy (`14`, AP=140) -> HP=260, end=10.
    // Reset `multi_hit_count` to simulate next non-consecutive frame, then Handgun (`1`, AP=120) ->
    // HP=140, end=0 -> Down with `TYU_DOWN_TIME_TICKS[2]=400`.
    actor.receive_hit_with_overflow_and_rng(
        &ATK_PLANK_HEAVY,
        [0.0, 1.0],
        DifficultyLevel::Normal,
        0.5,
    );
    assert_eq!(
        actor.stats().health,
        260.0,
        "HP must not be double-subtracted"
    );
    actor.stats_mut().multi_hit_count = 0;
    actor.receive_hit_with_overflow_and_rng(
        &ATK_HANDGUN_STANDING,
        [0.0, 1.0],
        DifficultyLevel::Normal,
        0.5,
    );
    assert_eq!(actor.stats().health, 260.0 - ATK_HANDGUN_STANDING.ap);
    assert_eq!(actor.stats().endurance, 0.0);
    match &actor.controller {
        ActiveEnemy::Creeper(c) => {
            assert_eq!(c.state, TyuState::Down);
            assert_eq!(c.sub_state, 1);
            assert_eq!(
                c.timer_ticks,
                TYU_DOWN_TIME_TICKS[DifficultyLevel::Normal.as_index()] as f32
            );
        }
        _ => panic!("expected Creeper"),
    }

    // 2. Non-instant lethal hit enters `Down` (`sub_state = 2`, `300`-tick death countdown).
    let mut lethal_actor = EnemyActor::new(ActiveEnemy::Creeper(
        CreeperController::new_with_difficulty(2, Vec3::ZERO, 0.0, DifficultyLevel::Normal),
    ));
    lethal_actor.stats_mut().health = 50.0;
    lethal_actor.receive_hit_with_overflow_and_rng(
        &ATK_HANDGUN_STANDING,
        [0.0, 1.0],
        DifficultyLevel::Normal,
        0.5,
    );
    match &lethal_actor.controller {
        ActiveEnemy::Creeper(c) => {
            assert_eq!(c.state, TyuState::Down);
            assert_eq!(c.sub_state, 2);
            assert_eq!(c.timer_ticks, TYU_DEATH_TIMER_TICKS as f32);
        }
        _ => panic!("expected Creeper"),
    }

    // 3. Stomp finish (`36` in `31..=40`) on downed Creeper triggers immediate `TyuState::Dead`.
    lethal_actor.receive_hit_with_overflow_and_rng(
        &ATK_STOMPS[0],
        [0.0, 1.0],
        DifficultyLevel::Normal,
        0.5,
    );
    assert!(lethal_actor.is_dead());

    // 4. Lethal hit while `OnWall` enters `Down` (`sub_state = -1`) and falls at 1500 mm/s -> `sub_state = 2`.
    let mut wall_actor = EnemyActor::new(ActiveEnemy::Creeper(
        CreeperController::new_with_difficulty(
            3,
            Vec3::new(0.0, -450.0, 0.0),
            0.0,
            DifficultyLevel::Normal,
        ),
    ));
    if let ActiveEnemy::Creeper(ref mut c) = wall_actor.controller {
        c.state = TyuState::OnWall;
        c.stats.health = 50.0;
    }
    wall_actor.receive_hit_with_overflow_and_rng(
        &ATK_HANDGUN_STANDING,
        [0.0, 1.0],
        DifficultyLevel::Normal,
        0.5,
    );
    match &mut wall_actor.controller {
        ActiveEnemy::Creeper(c) => {
            assert_eq!(c.state, TyuState::Down);
            assert_eq!(c.sub_state, -1);
            let floor = PerceivableTarget::new(Vec3::ZERO, 0.0, false, false);
            for _ in 0..20 {
                c.update(&floor, 1.0 / 60.0);
            }
            assert_eq!(c.position.y, 0.0);
            assert_eq!(c.sub_state, 2);
        }
        _ => panic!("expected Creeper"),
    }
}

#[test]
fn hyper_spray_propagates_live_difficulty_and_attack_id() {
    // 1. Live difficulty scaling: a species without a `Confuse` state (e.g. MaryBoss) knocked down
    //    by Purple Hyper Spray uses live `difficulty` rather than hardcoded `DifficultyLevel::Normal`.
    let mut mary_easy = EnemyActor::new(ActiveEnemy::MaryBoss(MaryBossController::new(
        1,
        Vec3::ZERO,
        0.0,
        false,
        DifficultyLevel::Easy,
    )));
    mary_easy.stats_mut().endurance = 1.0;
    assert!(mary_easy.receive_hyper_spray_hit(
        &ATK_HYPER_SPRAY_2,
        HyperSprayColor::Purple,
        DifficultyLevel::Easy,
    ));
    assert_eq!(mary_easy.stats().last_damage_attack_id, 9);

    // 2. Nurse with `ATK_HYPER_SPRAY_1` (`8`) vs `ATK_HYPER_SPRAY_2` (`9`): `last_damage_attack_id`
    //    records exact `8` / `9` (not hardcoded `1`).
    let mut nse = EnemyActor::new(ActiveEnemy::Nurse(NurseController::new(
        2,
        Vec3::ZERO,
        0.0,
        DifficultyLevel::Hard,
    )));
    assert!(nse.receive_hyper_spray_hit(
        &ATK_HYPER_SPRAY_2,
        HyperSprayColor::White,
        DifficultyLevel::Hard,
    ));
    assert_eq!(nse.stats().last_damage_attack_id, 9);
    assert!(matches!(
        nse.controller,
        ActiveEnemy::Nurse(ref e) if e.state == NseState::Confuse
    ));

    // 3. Creeper hit by White Hyper Spray (`enTYUCtrlDown` `0x00166330:858-862`): HP zeroed ->
    //    enters `Down` (`sub_state = 2`, `300`-tick death countdown) with `last_damage_attack_id == 8`.
    let mut tyu = EnemyActor::new(ActiveEnemy::Creeper(
        CreeperController::new_with_difficulty(3, Vec3::ZERO, 0.0, DifficultyLevel::Hard),
    ));
    assert!(tyu.receive_hyper_spray_hit(
        &ATK_HYPER_SPRAY_1,
        HyperSprayColor::White,
        DifficultyLevel::Hard,
    ));
    assert_eq!(tyu.stats().health, 0.0);
    assert_eq!(tyu.stats().last_damage_attack_id, 8);
    assert!(matches!(
        tyu.controller,
        ActiveEnemy::Creeper(ref c) if c.state == TyuState::Down && c.sub_state == 2
    ));
}

#[test]
fn select_enemy_dispatcher_kind_3_and_grapple_ranges_match_retail_tables() {
    // 1. `shBattleExecAttackQueue` (`0x00123760` lines 1791–1801) with retail +6 shift:
    assert_eq!(
        select_enemy_dispatcher(get_attack_spec(47).unwrap()),
        Some(EnemyAttackDispatcher::Strike)
    );
    assert_eq!(
        select_enemy_dispatcher(get_attack_spec(49).unwrap()),
        Some(EnemyAttackDispatcher::Strike)
    );
    assert_eq!(
        select_enemy_dispatcher(get_attack_spec(55).unwrap()),
        Some(EnemyAttackDispatcher::Strike)
    );
    assert_eq!(
        select_enemy_dispatcher(get_attack_spec(57).unwrap()),
        Some(EnemyAttackDispatcher::Shot)
    );
    assert_eq!(
        select_enemy_dispatcher(get_attack_spec(58).unwrap()),
        Some(EnemyAttackDispatcher::Shot)
    );
    assert_eq!(
        select_enemy_dispatcher(get_attack_spec(70).unwrap()),
        Some(EnemyAttackDispatcher::Needle)
    );
    assert_eq!(
        select_enemy_dispatcher(get_attack_spec(71).unwrap()),
        Some(EnemyAttackDispatcher::Needle)
    );
    // Retail ID 43 has `kind == 3` in `sh2_attack_list` but is NOT handled by `shBattleExecAttackQueue`!
    assert_eq!(select_enemy_dispatcher(get_attack_spec(43).unwrap()), None);

    // 2. `GrappleSpec.grab_range` matches retail `sh2_attack_list[hug_id].max_range` (`0x00629000`).
    for spec in [
        &SPEC_PYRAMID_HEAD,
        &SPEC_FLESH_LIPS,
        &SPEC_ABSTRACT_DADDY,
        &SPEC_MARY_BOSS,
        &SPEC_MARY_MOTH_SWARM,
    ] {
        let hug_atk = get_attack_spec(spec.hug_id as usize).expect("hug attack exists");
        assert_eq!(
            spec.grab_range, hug_atk.max_range,
            "GrappleSpec hug_id={} grab_range must equal sh2_attack_list.max_range",
            spec.hug_id
        );
    }
}

#[test]
fn enemy_attack_start_pos_matches_slus_bone_specs_and_drives_dispatch() {
    // Verify exact `SLUS_202.28` bone indices & local offsets across all bone-driven species:
    assert_eq!(
        enemy_attack_bone_spec(EnemySpecies::Mannequin, 45, 0)
            .unwrap()
            .bone_index,
        5
    );
    assert_eq!(
        enemy_attack_bone_spec(EnemySpecies::Mannequin, 44, 0)
            .unwrap()
            .bone_index,
        7
    );
    assert_eq!(
        enemy_attack_bone_spec(EnemySpecies::Creeper, 57, 0)
            .unwrap()
            .bone_index,
        0
    );
    assert_eq!(
        enemy_attack_bone_spec(EnemySpecies::FleshLips, 60, 0)
            .unwrap()
            .bone_index,
        5
    );
    assert_eq!(
        enemy_attack_bone_spec(EnemySpecies::AbstractDaddy, 63, 0)
            .unwrap()
            .local_tip,
        Vec3::new(293.0, 226.0, 0.0)
    );
    assert_eq!(
        enemy_attack_bone_spec(EnemySpecies::AbstractDaddy, 64, 0)
            .unwrap()
            .local_tip,
        Vec3::new(-293.0, 226.0, 0.0)
    );
    assert_eq!(
        enemy_attack_bone_spec(EnemySpecies::Eddie, 59, 0)
            .unwrap()
            .bone_index,
        0x1b
    );
    let edb_gun = enemy_attack_bone_spec(EnemySpecies::Eddie, 58, 0).unwrap();
    assert_eq!(edb_gun.bone_index, 0x1f);
    assert_eq!(edb_gun.local_origin, Vec3::new(208.0, -26.0, -68.0));
    assert_eq!(edb_gun.local_tip, Vec3::new(511.0, -64.0, -88.0));
    assert_eq!(
        enemy_attack_bone_spec(EnemySpecies::MaryBoss, 65, 0)
            .unwrap()
            .bone_index,
        0x2c
    );
    assert!(enemy_attack_bone_spec(EnemySpecies::MaryBoss, 68, 0).is_none());
    assert_eq!(
        enemy_attack_bone_spec(EnemySpecies::Nurse, 46, 0)
            .unwrap()
            .bone_index,
        0x18
    );
    assert_eq!(
        enemy_attack_bone_spec(EnemySpecies::PyramidHead, 50, 0)
            .unwrap()
            .bone_index,
        0x24
    );
    assert_eq!(
        enemy_attack_bone_spec(EnemySpecies::PyramidHead, 53, 0)
            .unwrap()
            .bone_index,
        0x19
    );
    assert_eq!(
        enemy_attack_bone_spec(EnemySpecies::TwinPyramidHead, 55, 0)
            .unwrap()
            .bone_index,
        0x24
    );
    assert_eq!(
        enemy_attack_bone_spec(EnemySpecies::Mandarin, 70, 0)
            .unwrap()
            .bone_index,
        0x0d
    );
    assert_eq!(
        enemy_attack_bone_spec(EnemySpecies::Mandarin, 71, 1)
            .unwrap()
            .bone_index,
        0x0e
    );

    // Lying Figure (`shGetEnemySCUAttackPos` `0x0011fbb0`): origin at y - 650, ray 0 points +Z.
    let scu_ray0 = compute_scu_fog_ray_origin(Vec3::new(100.0, 0.0, 200.0), 0.0, 0).unwrap();
    assert_eq!(
        scu_ray0.origin,
        Vec3::new(100.0, SCU_FOG_ORIGIN_Y_OFFSET_MM, 200.0)
    );
    assert!((scu_ray0.dir - Vec3::Z).length() < 1e-5);
    let scu_ray2 = compute_scu_fog_ray_origin(Vec3::ZERO, 0.0, 2).unwrap();
    assert!(
        (scu_ray2.dir.x
            - (SCU_FOG_SPREAD_RAD.sin() * 900.0
                / (SCU_FOG_SPREAD_RAD
                    .sin()
                    .hypot(SCU_FOG_SPREAD_RAD.cos() * 1000.0 / 900.0)
                    * 900.0)))
            .abs()
            < 1e-4
    );

    // Mary Boss moth swarm (`shGetEnemyBOSAttackPos` `0x00220df0`): overhead at player.y - 1000 pointing +Y.
    let player_pos = Vec3::new(500.0, 0.0, 700.0);
    let moth = compute_enemy_attack_start_pos(
        EnemySpecies::MaryBoss,
        68,
        0,
        Vec3::ZERO,
        0.0,
        player_pos,
        |_| None,
    )
    .unwrap();
    assert_eq!(
        moth.origin,
        Vec3::new(500.0, BOS_MOTH_SWARM_Y_OFFSET_MM, 700.0)
    );
    assert_eq!(moth.dir, Vec3::Y);

    // Bone-driven `dispatch_enemy_attack_ex`: Eddie revolver bone 31 aimed along +X hits James at +X.
    let mut bones = vec![Mat4::IDENTITY; 32];
    bones[0x1f] = Mat4::from_translation(Vec3::new(0.0, -1000.0, 0.0));
    let edb_shot = get_attack_spec(58).unwrap();
    let mut work = EnemyAttackWork::default();
    let mut guard = GuardState::default();
    let out = dispatch_enemy_attack_ex(
        EnemySpecies::Eddie,
        edb_shot,
        &mut work,
        edb_shot.first_hit_frame,
        Vec3::ZERO,
        0.0, // yaw=0 would face +Z, but bone 31 aims roughly +X!
        Vec3::new(1000.0, 0.0, -100.0),
        0.0,
        &mut guard,
        EnemyAttackGuardInput::default(),
        2,
        false,
        0,
        Some(&bones),
    );
    assert!(
        out.hit_player,
        "Bone-driven Eddie revolver ray from bone 31 must hit target along bone +X axis"
    );

    // Post-hurt invulnerability (`m3_play_2d.c:1649` / `shBattleNoDamageHumanJames` `0x00124d10`):
    let mut arena = CombatArena::new();
    arena.player.apply_damage(10.0, false);
    assert_eq!(arena.player.mode, CombatMode::Hurt);
    assert_eq!(
        arena.player.invulnerability_timer,
        PLAYER_POST_HURT_INVULN_SECS
    );
}
