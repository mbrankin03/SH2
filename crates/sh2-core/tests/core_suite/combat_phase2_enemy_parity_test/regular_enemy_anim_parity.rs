//! Regular Enemy Animation, Motion & Orientation 1:1 Parity Tests (`SH2-399`, `SH2-373`).

use std::f32::consts::{FRAC_PI_2, PI};

use sh2_core::ai::creatures::anim::{CreeperAnimClips, MandarinAnimClips};
use sh2_core::ai::creatures::creeper::{CreeperController, TyuState};
use sh2_core::ai::creatures::mandarin::ArmState;
use sh2_core::ai::creatures::reaction_tables::mkn_clip_for_slot;

use super::*;

#[test]
fn sh2_399_mandarin_crawl_unblocks_alternates_hands_scales_speed_and_wires_damage() {
    // 1. Verify 1:1 `EnARMAnime` (`SLUS 0x0034e9d0`) / `arm_anim` (`sh2pc 0x006b29e4`) clip metadata.
    const { assert!(!MandarinAnimClips::CRAWL.looping) };
    const { assert!(!MandarinAnimClips::CRAWL_RIGHT.looping) };
    assert_eq!(MandarinAnimClips::CRAWL.start_frame, 49);
    assert_eq!(MandarinAnimClips::CRAWL.end_frame, 65);
    assert_eq!(MandarinAnimClips::CRAWL_RIGHT.start_frame, 66);
    assert_eq!(MandarinAnimClips::CRAWL_RIGHT.end_frame, 82);
    assert_eq!(MandarinAnimClips::TENTACLE_STRIKE.start_frame, 83);
    assert_eq!(MandarinAnimClips::TENTACLE_STRIKE.end_frame, 99);
    assert_eq!(MandarinAnimClips::TENTACLE_STRIKE_RIGHT.start_frame, 100);
    assert_eq!(MandarinAnimClips::TENTACLE_STRIKE_RIGHT.end_frame, 116);
    assert!((MandarinAnimClips::HANG_IDLE.fps - 30.0).abs() < 1e-4);

    // 2. Live AiSubsystem pipeline: Mandarin finishes non-looping crawl steps and alternates hands.
    let mut ai = AiSubsystem::default();
    ai.difficulty = DifficultyLevel::Normal;
    ai.enemies.push(EnemyActor::new(ActiveEnemy::Mandarin(
        MandarinController::new(1, Vec3::new(0.0, 0.0, 0.0), 0.0, DifficultyLevel::Normal),
    )));
    let mut saw_left = false;
    let mut saw_right = false;
    for _ in 0..80 {
        ai.update(
            Vec3::new(0.0, 0.0, 3000.0),
            0.0,
            true,
            false,
            false,
            DT_60HZ,
        );
        let actor = &ai.enemies[0];
        assert!(
            !actor.is_attacking(),
            "Crawling Mandarin must not report phantom is_attacking()"
        );
        let clip = actor.anim().current_clip();
        if clip == MandarinAnimClips::CRAWL {
            saw_left = true;
        } else if clip == MandarinAnimClips::CRAWL_RIGHT {
            saw_right = true;
        }
    }
    assert!(
        saw_left && saw_right,
        "Mandarin must alternate CRAWL (49..=65) and CRAWL_RIGHT (66..=82) via is_clip_finished()"
    );

    // 3. Far-distance 4x speed scaling (`enARMGetMoveSpeed` `0x0023ab30`: dist > 5000 mm -> 4.0x):
    // Animation playback advances 4x faster instead of sliding root motion at 4x on 1x animation.
    let mut near_actor = EnemyActor::new(ActiveEnemy::Mandarin(MandarinController::new(
        2,
        Vec3::ZERO,
        0.0,
        DifficultyLevel::Normal,
    )));
    let mut far_actor = EnemyActor::new(ActiveEnemy::Mandarin(MandarinController::new(
        3,
        Vec3::ZERO,
        0.0,
        DifficultyLevel::Normal,
    )));
    let near_target = PerceivableTarget::new(Vec3::new(0.0, 0.0, 2000.0), 0.0, true, false);
    let far_target = PerceivableTarget::new(Vec3::new(0.0, 0.0, 7000.0), 0.0, true, false);
    // 12 ticks = 8-VBlank wall-clock Mode 4 hold + 4 post-blend ticks (4x ratio without wrap).
    for _ in 0..12 {
        if let ActiveEnemy::Mandarin(ref mut m) = near_actor.controller {
            m.update(&near_target, true, None, DifficultyLevel::Normal, DT_60HZ);
        }
        near_actor.tick_fallback_anim(DT_60HZ);
        near_actor.feed_boss_root_motion();

        if let ActiveEnemy::Mandarin(ref mut m) = far_actor.controller {
            m.update(&far_target, true, None, DifficultyLevel::Normal, DT_60HZ);
        }
        far_actor.tick_fallback_anim(DT_60HZ);
        far_actor.feed_boss_root_motion();
    }
    assert!(
        far_actor.anim().clip_time() > near_actor.anim().clip_time() * 3.0,
        "Far Mandarin (>5000mm) must advance animation ~4x faster (far={} vs near={})",
        far_actor.anim().clip_time(),
        near_actor.anim().clip_time()
    );

    // 4. Live damage wiring: EnemyActor::receive_hit routes through MandarinController::receive_hit
    // entering ArmState::Damage (sub_state == 1) before Dead after flinch completes (`enARMCtrlDamage`).
    let mut hit_actor = EnemyActor::new(ActiveEnemy::Mandarin(MandarinController::new(
        4,
        Vec3::ZERO,
        0.0,
        DifficultyLevel::Beginner, // 300 HP
    )));
    let shotgun = get_attack_spec(6).expect("shotgun spec"); // lethal on 300 HP if repeated
    hit_actor.receive_hit(shotgun, [0.0, 1.0]);
    hit_actor.receive_hit(shotgun, [0.0, 1.0]);
    if let ActiveEnemy::Mandarin(ref m) = hit_actor.controller {
        assert_eq!(
            m.state,
            ArmState::Damage,
            "Lethal hit must enter ArmState::Damage flinch before ArmState::Dead"
        );
        assert_eq!(m.sub_state, 1);
    }
    // Tick until flinch clip finishes -> transitions to ArmState::Dead.
    for _ in 0..60 {
        let clip_finished = hit_actor.anim().is_clip_finished();
        if let ActiveEnemy::Mandarin(ref mut m) = hit_actor.controller {
            m.anim_finished |= clip_finished;
            m.update(&near_target, true, None, DifficultyLevel::Beginner, DT_60HZ);
        }
        hit_actor.tick_fallback_anim(DT_60HZ);
    }
    assert!(hit_actor.is_dead());
    assert_eq!(
        hit_actor.anim().current_clip(),
        MandarinAnimClips::KNOCKDOWN
    );
}

#[test]
fn sh2_373_and_sh2_399_creeper_resumes_scuttle_after_damage_and_orients_on_wall_ceiling() {
    // 1. SH2-373: After taking non-lethal damage and recovering from Down, Creeper must resume
    // looping SCUTTLE (0..=7) instead of gliding on a frozen 0..=1 reaction clip.
    let mut actor = EnemyActor::new(ActiveEnemy::Creeper(
        CreeperController::new_with_difficulty(10, Vec3::ZERO, 0.0, DifficultyLevel::Normal),
    ));
    let handgun = get_attack_spec(1).expect("handgun spec");
    actor.receive_hit(handgun, [0.0, 1.0]);
    assert_eq!(
        match &actor.controller {
            ActiveEnemy::Creeper(c) => c.state,
            _ => unreachable!(),
        },
        TyuState::Down
    );

    let target = PerceivableTarget::new(Vec3::new(0.0, 0.0, 400.0), 0.0, false, false);
    // Recover from 30-tick stop timer + 8-VBlank wall-clock Mode 4 hold and cycle SCUTTLE.
    let mut frames_seen = Vec::new();
    for _ in 0..100 {
        if let ActiveEnemy::Creeper(ref mut c) = actor.controller {
            c.update(&target, DT_60HZ);
            if matches!(
                c.state,
                TyuState::Chase | TyuState::Escape | TyuState::Straight
            ) {
                frames_seen.push(c.anim.current_frame_index());
            }
        }
    }
    assert_eq!(actor.anim().current_clip(), CreeperAnimClips::SCUTTLE);
    let min_f = *frames_seen.iter().min().unwrap_or(&0);
    let max_f = *frames_seen.iter().max().unwrap_or(&0);
    assert!(
        max_f > min_f + 2,
        "Recovered Creeper must animate across SCUTTLE frames 0..=7, saw range {min_f}..={max_f}"
    );

    // 2. SH2-399: Creeper wall/ceiling/fall orientation matches `enTYUCheckNearWall` & `enTYUCtrlOnCeiling`.
    let mut wall_bug = EnemyActor::new(ActiveEnemy::Creeper(CreeperController::new_with_subtype(
        11,
        Vec3::ZERO,
        0.0,
        DifficultyLevel::Normal,
        1,
    )));
    assert_eq!(wall_bug.orientation_xz(), (FRAC_PI_2, 0.0));
    let ceil_bug = EnemyActor::new(ActiveEnemy::Creeper(CreeperController::new_with_subtype(
        12,
        Vec3::ZERO,
        0.0,
        DifficultyLevel::Normal,
        4,
    )));
    assert_eq!(ceil_bug.orientation_xz(), (0.0, PI));
    // Hit wall bug -> falling (`Down`, `sub_state < 0`) -> `(FRAC_PI_2, PI)`.
    wall_bug.receive_hit(handgun, [0.0, 1.0]);
    assert_eq!(wall_bug.orientation_xz(), (FRAC_PI_2, PI));
}

#[test]
fn sh2_399_regular_enemies_scale_locomotion_anim_speed_and_mannequin_fall_clips() {
    let ahead = PerceivableTarget::new(Vec3::new(0.0, 0.0, 5000.0), 0.0, false, false);

    // 1. Lying Figure walk anim speed scales with difficulty (`Hard` 1.2x > `Easy` 0.8x).
    let mut scu_easy = LyingFigureController::new(1, Vec3::ZERO, 0.0, DifficultyLevel::Easy);
    let mut scu_hard = LyingFigureController::new(2, Vec3::ZERO, 0.0, DifficultyLevel::Hard);
    scu_easy.state = ScuState::Wander;
    scu_hard.state = ScuState::Wander;
    for _ in 0..10 {
        scu_easy.update(&ahead, RoomLighting::Lit, DifficultyLevel::Easy, DT_60HZ);
        scu_hard.update(&ahead, RoomLighting::Lit, DifficultyLevel::Hard, DT_60HZ);
    }
    assert!(scu_hard.anim.clip_time() > scu_easy.anim.clip_time() * 1.4);

    // 2. Mannequin walk anim speed scales with difficulty (`Hard` 1.2x > `Easy` 0.8x).
    let mut mkn_easy = MannequinController::new(3, Vec3::ZERO, 0.0, DifficultyLevel::Easy);
    let mut mkn_hard = MannequinController::new(4, Vec3::ZERO, 0.0, DifficultyLevel::Hard);
    mkn_easy.state = MknState::Wander;
    mkn_hard.state = MknState::Wander;
    for _ in 0..10 {
        mkn_easy.update(&ahead, RoomLighting::Lit, DifficultyLevel::Easy, DT_60HZ);
        mkn_hard.update(&ahead, RoomLighting::Lit, DifficultyLevel::Hard, DT_60HZ);
    }
    assert!(mkn_hard.anim.clip_time() > mkn_easy.anim.clip_time() * 1.4);

    // 3. Nurse walk anim speed scales with `speed_mod` and difficulty.
    let mut nse_easy = NurseController::new(5, Vec3::ZERO, 0.0, DifficultyLevel::Easy);
    let mut nse_hard = NurseController::new(6, Vec3::ZERO, 0.0, DifficultyLevel::Hard);
    nse_easy.state = NseState::Wander;
    nse_hard.state = NseState::Wander;
    for _ in 0..10 {
        nse_easy.update(&ahead, RoomLighting::Lit, DifficultyLevel::Easy, DT_60HZ);
        nse_hard.update(&ahead, RoomLighting::Lit, DifficultyLevel::Hard, DT_60HZ);
    }
    assert!(nse_hard.anim.clip_time() > nse_easy.anim.clip_time() * 1.4);

    // 4. Mannequin Fall plays `slot 0x1c` (694..=708), `slot 0x1d` (709..=715), `slot 0x17` (471..=514).
    let mut faller = MannequinController::new(
        7,
        Vec3::new(0.0, -2000.0, 0.0),
        0.0,
        DifficultyLevel::Normal,
    );
    faller.state = MknState::Fall;
    let close = PerceivableTarget::new(Vec3::new(0.0, 0.0, 1500.0), 0.0, false, false);
    let mut saw_1c = false;
    let mut saw_1d = false;
    let mut saw_17 = false;
    for _ in 0..200 {
        faller.update(&close, RoomLighting::Lit, DifficultyLevel::Normal, DT_60HZ);
        let c = faller.anim.current_clip();
        if c == mkn_clip_for_slot(0x1c) {
            saw_1c = true;
        } else if c == mkn_clip_for_slot(0x1d) {
            saw_1d = true;
        } else if c == mkn_clip_for_slot(0x17) {
            saw_17 = true;
        }
    }
    assert!(
        saw_1c && saw_1d && saw_17,
        "MknState::Fall must play slots 0x1c (fall), 0x1d (land), and 0x17 (stand-up)"
    );
}
