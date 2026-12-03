use super::*;
use std::f32::consts::PI;

#[test]
fn test_lying_figure_state_transitions() {
    let mut scu =
        LyingFigureController::new(1, Vec3::new(0.0, 0.0, 0.0), 0.0, DifficultyLevel::Normal);
    assert_eq!(scu.state, ScuState::Wander);

    // Player appears ahead in lit room (1500 units): `enSCUCtrlWander` (`0x00161300`)
    // transitions immediately to `Chase` on visual contact.
    let target = PerceivableTarget::new(Vec3::new(0.0, 0.0, 1500.0), PI, false, false);
    scu.update(&target, RoomLighting::Lit, DifficultyLevel::Normal, 0.1);
    assert_eq!(scu.state, ScuState::Chase);

    // Player behind within feel range (1000 mm < 2500 mm Normal feel range) triggers `Precaution`.
    let mut scu_alert =
        LyingFigureController::new(2, Vec3::new(0.0, 0.0, 0.0), 0.0, DifficultyLevel::Normal);
    let behind = PerceivableTarget::new(Vec3::new(0.0, 0.0, -1000.0), 0.0, false, false);
    scu_alert.update(&behind, RoomLighting::Lit, DifficultyLevel::Normal, 0.1);
    assert_eq!(scu_alert.state, ScuState::Precaution);

    // Damage knockdown test (`enReduceHP` 0x00142200: AP reduces both HP and Endurance;
    // `enSetHitBack` 0x00142630: SP drives hitback impulse `sp * 2.0`).
    scu.receive_hit(300.0, 40.0, 0.5); // AP=300 exceeds endurance (285) -> Down
    assert_eq!(scu.state, ScuState::Down);
    assert_eq!(scu.stats.health, 400.0);
    assert_eq!(scu.stats.endurance, 0.0);
    assert_eq!(scu.stats.hitback_speed, 80.0);
}

#[test]
fn test_lying_figure_wait_car_confuse_and_80_20_crawl_recovery() {
    let mut scu = LyingFigureController::new(2, Vec3::ZERO, 0.0, DifficultyLevel::Normal);
    scu.state = ScuState::WaitCar;
    let far = PerceivableTarget::new(Vec3::new(0.0, 0.0, 2500.0), 0.0, false, false);
    scu.update(&far, RoomLighting::Lit, DifficultyLevel::Normal, 1.0 / 60.0);
    assert_eq!(scu.state, ScuState::WaitCar);

    let near = PerceivableTarget::new(Vec3::new(0.0, 0.0, 1500.0), 0.0, false, false);
    scu.update(
        &near,
        RoomLighting::Lit,
        DifficultyLevel::Normal,
        1.0 / 60.0,
    );
    assert_eq!(scu.state, ScuState::Crawl);

    // 80/20 crawl recovery: roll 0.85 (>= 0.8) enters get-up (`sub_state = 2`, `no_damage = true`)
    // and transitions to `Precaution` once the get-up clip (`0x16`) completes (`enSCUCtrlDown` `0x00163010`).
    scu.state = ScuState::Down;
    scu.sub_state = 1;
    scu.stats.down_timer = 0.0;
    scu.recovery_roll = 0.85;
    scu.overhead_blocked = false;
    let far_behind = PerceivableTarget::new(Vec3::new(0.0, 0.0, -2500.0), 0.0, false, false);
    scu.update(
        &far_behind,
        RoomLighting::Lit,
        DifficultyLevel::Normal,
        1.0 / 60.0,
    );
    assert_eq!(scu.state, ScuState::Down);
    assert_eq!(scu.sub_state, 2);
    assert!(scu.stats.no_damage);
    for _ in 0..100 {
        scu.update(
            &far_behind,
            RoomLighting::Lit,
            DifficultyLevel::Normal,
            1.0 / 60.0,
        );
        if scu.state != ScuState::Down {
            break;
        }
    }
    assert_eq!(scu.state, ScuState::Precaution);
    assert!(!scu.stats.no_damage);

    // Confuse expires after 600 - 90*2 = 420 ticks -> Precaution (tested with unseen target
    // outside Lit sight range so Precaution does not immediately transition to Chase).
    let unseen = PerceivableTarget::new(Vec3::new(0.0, 0.0, -1000.0), 0.0, false, false);
    scu.state = ScuState::Confuse;
    scu.sub_state = 0;
    for _ in 0..421 {
        scu.update(
            &unseen,
            RoomLighting::Lit,
            DifficultyLevel::Normal,
            1.0 / 60.0,
        );
    }
    assert_eq!(scu.state, ScuState::Precaution);
}

#[test]
fn test_lying_figure_chase_wall_los_gates_attack_and_crawl_exits_close_range() {
    use sh2_assets::formats::cld::WallSegment;

    // 1. `.cld` wall between Lying Figure and James blocks `Chase -> Attack` even inside range.
    let mut scu = LyingFigureController::new(3, Vec3::ZERO, 0.0, DifficultyLevel::Normal);
    scu.state = ScuState::Chase;
    let wall = [WallSegment {
        start: [-1000.0, 500.0],
        end: [1000.0, 500.0],
        y_top: -2000.0,
        y_bottom: 200.0,
        group: 1,
        material: 0,
    }];
    let target = PerceivableTarget::new(Vec3::new(0.0, 0.0, 900.0), 0.0, true, false);
    scu.update_with_wall_source(
        &target,
        RoomLighting::Lit,
        DifficultyLevel::Normal,
        AiWallSource::Slice(&wall),
        None,
        None,
        0.0,
        1.0 / 60.0,
    );
    assert_ne!(
        scu.state,
        ScuState::Attack,
        "Lying Figure must not transition Chase -> Attack through a blocking wall"
    );

    // 2. `ScuState::Crawl` exits cleanly even when James stands within 300.0 mm (`enSCUCtrlCrawl` `0x00161c20`).
    let mut crawler = LyingFigureController::new(4, Vec3::ZERO, 0.0, DifficultyLevel::Normal);
    crawler.state = ScuState::Crawl;
    crawler.is_crawling = true;
    crawler.state_timer = 0.0;
    let close_target = PerceivableTarget::new(Vec3::new(0.0, 0.0, 150.0), 0.0, true, false);
    for _ in 0..200 {
        crawler.update(
            &close_target,
            RoomLighting::Lit,
            DifficultyLevel::Normal,
            1.0 / 60.0,
        );
        if crawler.state != ScuState::Crawl {
            break;
        }
    }
    assert_eq!(crawler.state, ScuState::Down);
    assert_eq!(crawler.sub_state, 2);
    assert!(!crawler.is_crawling);
    assert!(crawler.stats.no_damage);
}

#[test]
fn test_lying_figure_chase_requires_full_walk_cycle_before_backward_or_attack() {
    // `enSCUCtrlChase` (`SLUS_202.28` `0x00161190`, `en_scu.c:588, 595-597`):
    // Both `Chase -> Attack` and `Chase -> Backward` are gated on `*(char *)(work + 0xb) != 0`
    // (1 full 31-frame walk cycle = `31 / (30 * walk_scale)` seconds).
    let mut scu = LyingFigureController::new(5, Vec3::ZERO, 0.0, DifficultyLevel::Normal);
    scu.state = ScuState::Chase;
    scu.sub_state = 0;
    scu.state_timer = 0.0;

    // Player stands right inside Wooden Plank reach (`600 mm < 750 mm` Backward threshold),
    // with LOS occluded (`notice != InAttackRange`) so `enSCUCtrlChase` (`en_scu.c:595-597`)
    // takes the `else if` Backward branch once `walk_loop_completed` becomes true.
    let close_target = PerceivableTarget::new(Vec3::new(0.0, 0.0, 600.0), PI, false, false);
    let wall = [WallSegment {
        start: [-1000.0, 550.0],
        end: [1000.0, 550.0],
        y_top: -2000.0,
        y_bottom: 200.0,
        group: 1,
        material: 0,
    }];

    // First 0.5s (< ~1.033s full walk cycle on Normal at 100% HP): MUST stay in Chase
    // rather than snapping immediately into Backward or Attack on frame 0.
    for _ in 0..30 {
        scu.update_with_wall_source(
            &close_target,
            RoomLighting::Lit,
            DifficultyLevel::Normal,
            AiWallSource::Slice(&wall),
            None,
            None,
            0.0,
            1.0 / 60.0,
        );
        assert_eq!(
            scu.state,
            ScuState::Chase,
            "Lying Figure must complete 1 walk cycle before Backward/Attack"
        );
        assert!(!scu.walk_loop_completed);
    }

    // Advance past the 31-frame walk cycle (`~1.033s`): now `walk_loop_completed` flips true
    // and Lying Figure transitions to `Backward` (since `dist < 750.0` on Normal).
    for _ in 0..40 {
        scu.update_with_wall_source(
            &close_target,
            RoomLighting::Lit,
            DifficultyLevel::Normal,
            AiWallSource::Slice(&wall),
            None,
            None,
            0.0,
            1.0 / 60.0,
        );
        if scu.state != ScuState::Chase {
            break;
        }
    }
    assert!(scu.walk_loop_completed);
    assert_eq!(scu.state, ScuState::Backward);

    // Same gate for `Chase -> Attack` at spit range (`1350 mm` -> after 1 walk cycle ~415 mm
    // forward, `dist ~935 mm`, inside Normal `1200 mm` attack range and outside `750 mm` Backward).
    let mut spitter = LyingFigureController::new(6, Vec3::ZERO, 0.0, DifficultyLevel::Normal);
    spitter.state = ScuState::Chase;
    spitter.sub_state = 0;
    spitter.state_timer = 0.0;
    let spit_target = PerceivableTarget::new(Vec3::new(0.0, 0.0, 1350.0), PI, false, false);
    spitter.update(
        &spit_target,
        RoomLighting::Lit,
        DifficultyLevel::Normal,
        1.0 / 60.0,
    );
    assert_eq!(spitter.state, ScuState::Chase);
    assert!(!spitter.walk_loop_completed);

    for _ in 0..70 {
        spitter.update(
            &spit_target,
            RoomLighting::Lit,
            DifficultyLevel::Normal,
            1.0 / 60.0,
        );
        if spitter.state != ScuState::Chase {
            break;
        }
    }
    assert!(spitter.walk_loop_completed);
    assert_eq!(spitter.state, ScuState::Attack);
}

#[test]
fn test_sh2_227_cb05_event_subtype_0x11_walks_forward_into_fog() {
    // `SLUS_202.28` `enSCUInitData` `case 0x11` (`0x001603b0`, `en_scu.c:101, 160-163`) +
    // `enSCUCtrlEvent` (`0x00160980`): Stage 5 `cb05` blood-trail transient Lying Figure
    // keeps `EnSCUAnime[1]` (Walk) and shambling forward along `yaw = 0.0` (`+Z`) at `402.0 mm/s`.
    let spawn = Vec3::new(2125.0, 0.0, -32_300.0);
    let mut walker = LyingFigureController::new_for_stage_with_subtype(
        0,
        spawn,
        0.0,
        DifficultyLevel::Normal,
        StagePlace::Default,
        0x11,
    );
    assert!(walker.is_event_actor);
    assert!(walker.is_event_walk_actor);

    let target = PerceivableTarget::new(Vec3::new(3175.0, 0.0, -38_702.0), 0.0, false, false);
    for _ in 0..60 {
        walker.update(
            &target,
            RoomLighting::Lit,
            DifficultyLevel::Normal,
            1.0 / 60.0,
        );
    }
    assert!(
        (walker.position.z - (spawn.z + 402.0)).abs() < 1.0,
        "sub_type 0x11 must advance +402 mm along +Z in 1.0s, got {:?}",
        walker.position
    );
    assert_eq!(walker.state, ScuState::Wander);

    // `sub_type == 0x0f` (pre-battle tunnel pose `0x1f`) must stay stationary.
    let mut stationary = LyingFigureController::new_for_stage_with_subtype(
        1,
        spawn,
        0.0,
        DifficultyLevel::Normal,
        StagePlace::Default,
        0x0f,
    );
    assert!(stationary.is_event_actor);
    assert!(!stationary.is_event_walk_actor);
    for _ in 0..60 {
        stationary.update(
            &target,
            RoomLighting::Lit,
            DifficultyLevel::Normal,
            1.0 / 60.0,
        );
    }
    assert_eq!(stationary.position, spawn);
}

#[test]
fn test_sub_type_8_spawns_prone_wait_car_and_crawls_out_on_approach() {
    // Stage 5 cb18/sb18 van Lying Figure (`id 264`, `sub_type == 8`, `enSCUInitData` `0x001603b0:132-137`)
    let van_pos = Vec3::new(-32_000.0, 0.0, 33_500.0);
    let mut scu = LyingFigureController::new_for_stage_with_subtype(
        264,
        van_pos,
        std::f32::consts::PI,
        DifficultyLevel::Normal,
        StagePlace::Default,
        8,
    );
    assert_eq!(scu.state, ScuState::WaitCar);
    assert!(scu.overhead_blocked);
    assert!(scu.under_vehicle_collision_bit);
    assert_eq!(
        scu.anim.current_clip(),
        LyingFigureAnimClips::WRITHING,
        "WaitCar must play prone WRITHING clip (slot 0x18, enSCUCtrlWaitCar 0x00161b20:825), not STAND"
    );

    // Far player (2500 mm away >= 2000 mm trigger) -> stays WaitCar & stationary
    let far_target =
        PerceivableTarget::new(van_pos + Vec3::new(0.0, 0.0, -2500.0), 0.0, false, false);
    for _ in 0..30 {
        scu.update(
            &far_target,
            RoomLighting::Lit,
            DifficultyLevel::Normal,
            1.0 / 60.0,
        );
    }
    assert_eq!(scu.state, ScuState::WaitCar);
    assert_eq!(scu.position, van_pos);
    assert_eq!(scu.anim.current_clip(), LyingFigureAnimClips::WRITHING);

    // Player enters < 2000 mm -> transitions to Crawl (PRONE_CRAWL) and crawls toward player
    let near_target =
        PerceivableTarget::new(van_pos + Vec3::new(1500.0, 0.0, 0.0), 0.0, false, false);
    scu.update(
        &near_target,
        RoomLighting::Lit,
        DifficultyLevel::Normal,
        1.0 / 60.0,
    );
    assert_eq!(scu.state, ScuState::Crawl);
    assert!(scu.is_crawling);
    assert!(!scu.under_vehicle_collision_bit);
    assert_eq!(scu.anim.current_clip(), LyingFigureAnimClips::PRONE_CRAWL);

    // `sub_type == 7` spawns crawling (`enSCUInitData:126-131`)
    let crawler = LyingFigureController::new_for_stage_with_subtype(
        276,
        Vec3::ZERO,
        0.0,
        DifficultyLevel::Normal,
        StagePlace::Default,
        7,
    );
    assert_eq!(crawler.state, ScuState::Crawl);
    assert!(crawler.is_crawling);
    assert_eq!(
        crawler.anim.current_clip(),
        LyingFigureAnimClips::PRONE_CRAWL
    );
}
