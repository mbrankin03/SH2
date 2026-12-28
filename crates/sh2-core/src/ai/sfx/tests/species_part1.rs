//! Species SFX tests (Part 1): Mannequin, Creeper, Lying Figure, Nurse, Abstract Daddy, Mandarin.

use glam::Vec3;

use super::set_actor_clip_frame;
use crate::ai::active_enemy::ActiveEnemy;
use crate::ai::creatures::abstract_daddy::AbstractDaddyController;
use crate::ai::creatures::anim::{
    AbstractDaddyAnimClips, LyingFigureAnimClips, MandarinAnimClips, MannequinAnimClips,
    NurseAnimClips,
};
use crate::ai::creatures::creeper::CreeperController;
use crate::ai::creatures::lying_figure::{LyingFigureController, ScuState};
use crate::ai::creatures::mandarin::{ArmState, MandarinController};
use crate::ai::creatures::mannequin::{MannequinController, MknState};
use crate::ai::creatures::nurse::{NseState, NurseController};
use crate::ai::enemy_actor::EnemyActor;
use crate::ai::sensory::DifficultyLevel;
use crate::ai::sfx::ambient::*;
use crate::ai::sfx::footsteps::*;
use crate::ai::sfx::step_enemy_sfx;

#[test]
fn species_mannequin_creeper_scu_nse_pap_arm_sfx() {
    let mut rng = 0x1234_5678u32;
    let player = Vec3::ZERO;
    let mut out = Vec::new();
    let dt = 1.0 / 60.0;

    // 1. Mannequin: walk frame 2 (3D) & fall land stage 3.
    let mut mkn = EnemyActor::new(ActiveEnemy::Mannequin(MannequinController::new(
        1,
        Vec3::new(500.0, 0.0, 0.0),
        0.0,
        DifficultyLevel::Normal,
    )));
    mkn.is_3d_sound_priority = true;
    set_actor_clip_frame(&mut mkn, MannequinAnimClips::WALK, 1);
    step_enemy_sfx(
        &mut mkn, 7, player, false, false, None, &mut rng, dt, &mut out,
    );
    set_actor_clip_frame(&mut mkn, MannequinAnimClips::WALK, 2);
    step_enemy_sfx(
        &mut mkn, 7, player, false, false, None, &mut rng, dt, &mut out,
    );
    assert!(out
        .iter()
        .any(|e| e.se_id == SE_MKN_STEP && e.is_3d && e.volume == 1.0));
    out.clear();
    if let ActiveEnemy::Mannequin(c) = &mut mkn.controller {
        c.state = MknState::Fall;
        c.sub_state = 1;
    }
    step_enemy_sfx(
        &mut mkn, 3, player, false, false, None, &mut rng, dt, &mut out,
    );
    if let ActiveEnemy::Mannequin(c) = &mut mkn.controller {
        c.sub_state = 2;
    }
    step_enemy_sfx(
        &mut mkn, 3, player, false, false, None, &mut rng, dt, &mut out,
    );
    assert!(out
        .iter()
        .any(|e| e.se_id == SE_MKN_FALL_LAND_STAGE3 && e.is_3d));
    out.clear();

    // 2. Creeper: retail PC 0.1 2D + 0.2 3D (`0x2fa8..=0x2fa9` for 0x1000) and mute gate.
    let mut tyu = EnemyActor::new(ActiveEnemy::Creeper(CreeperController::new(
        2,
        Vec3::new(300.0, 0.0, 0.0),
        0.0,
    )));
    tyu.is_3d_sound_priority = true;
    step_enemy_sfx(
        &mut tyu, 10, player, false, false, None, &mut rng, dt, &mut out,
    );
    assert!(out
        .iter()
        .any(|e| (0x2fa8..=0x2fa9).contains(&e.se_id) && !e.is_3d && e.volume == 0.1));
    assert!(out
        .iter()
        .any(|e| (0x2fa8..=0x2fa9).contains(&e.se_id) && e.is_3d && e.volume == 0.2));
    out.clear();
    tyu.is_3d_sound_priority = false;
    tyu.sound.signs_timer_ticks = 0.0;
    step_enemy_sfx(
        &mut tyu, 10, player, true, false, None, &mut rng, dt, &mut out,
    );
    assert!(
        out.is_empty(),
        "DAT_01f7cdec & 2 must mute non-0x1000 Creeper scuttle"
    );

    // 3. Lying Figure: walk frame 2 + crawl.
    let mut scu = EnemyActor::new(ActiveEnemy::LyingFigure(LyingFigureController::new(
        3,
        Vec3::ZERO,
        0.0,
        DifficultyLevel::Normal,
    )));
    set_actor_clip_frame(&mut scu, LyingFigureAnimClips::WALK, 1);
    step_enemy_sfx(
        &mut scu, 7, player, false, false, None, &mut rng, dt, &mut out,
    );
    set_actor_clip_frame(&mut scu, LyingFigureAnimClips::WALK, 2);
    step_enemy_sfx(
        &mut scu, 7, player, false, false, None, &mut rng, dt, &mut out,
    );
    assert!(out.iter().any(|e| e.se_id == SE_SCU_STEP));
    out.clear();
    if let ActiveEnemy::LyingFigure(c) = &mut scu.controller {
        c.state = ScuState::Crawl;
    }
    step_enemy_sfx(
        &mut scu, 7, player, false, false, None, &mut rng, dt, &mut out,
    );
    assert!(out
        .iter()
        .any(|e| (SE_SCU_CRAWL_BASE..=SE_SCU_CRAWL_BASE + 5).contains(&e.se_id)));
    out.clear();

    // 4. Nurse: walk frame 1 + signs + attack voice.
    let mut nse = EnemyActor::new(ActiveEnemy::Nurse(NurseController::new(
        4,
        Vec3::ZERO,
        0.0,
        DifficultyLevel::Normal,
    )));
    if let ActiveEnemy::Nurse(c) = &mut nse.controller {
        c.state = NseState::Attack;
    }
    set_actor_clip_frame(&mut nse, NurseAnimClips::TWITCH_WALK, 0);
    step_enemy_sfx(
        &mut nse, 18, player, false, false, None, &mut rng, dt, &mut out,
    );
    assert!(out
        .iter()
        .any(|e| (SE_NSE_ATTACK_VOICE_BASE..=SE_NSE_ATTACK_VOICE_BASE + 5).contains(&e.se_id)));
    assert!(out.iter().any(
        |e| (SE_NSE_SIGNS_BASE..=SE_NSE_SIGNS_BASE + 3).contains(&e.se_id) && e.volume == 0.6
    ));
    set_actor_clip_frame(&mut nse, NurseAnimClips::TWITCH_WALK, 1);
    step_enemy_sfx(
        &mut nse, 18, player, false, false, None, &mut rng, dt, &mut out,
    );
    assert!(out.iter().any(|e| e.se_id == SE_NSE_STEP));
    out.clear();

    // 5. Abstract Daddy: walk frame 2 + signs.
    let mut pap = EnemyActor::new(ActiveEnemy::AbstractDaddy(AbstractDaddyController::new(
        5,
        Vec3::ZERO,
        0.0,
        false,
        DifficultyLevel::Normal,
    )));
    set_actor_clip_frame(&mut pap, AbstractDaddyAnimClips::WALK, 1);
    step_enemy_sfx(
        &mut pap, 35, player, false, false, None, &mut rng, dt, &mut out,
    );
    assert!(out.iter().any(
        |e| (SE_PAP_SIGNS_BASE..=SE_PAP_SIGNS_BASE + 7).contains(&e.se_id) && e.volume == 0.4
    ));
    set_actor_clip_frame(&mut pap, AbstractDaddyAnimClips::WALK, 2);
    step_enemy_sfx(
        &mut pap, 35, player, false, false, None, &mut rng, dt, &mut out,
    );
    assert!(out.iter().any(|e| e.se_id == SE_PAP_STEP));
    out.clear();

    // 6. Mandarin: hand step end (`0x2fdb` solid @ 0.8) + signs.
    let mut arm = EnemyActor::new(ActiveEnemy::Mandarin(MandarinController::new(
        6,
        Vec3::ZERO,
        0.0,
        DifficultyLevel::Normal,
    )));
    if let ActiveEnemy::Mandarin(c) = &mut arm.controller {
        c.state = ArmState::Wander;
    }
    set_actor_clip_frame(&mut arm, MandarinAnimClips::CRAWL, 0);
    step_enemy_sfx(
        &mut arm, 35, player, false, false, None, &mut rng, dt, &mut out,
    );
    assert!(out
        .iter()
        .any(|e| (SE_ARM_SIGNS_BASE..=SE_ARM_SIGNS_BASE + 3).contains(&e.se_id)));
    arm.anim_mut().update(1.0, 0.0);
    step_enemy_sfx(
        &mut arm, 35, player, false, false, None, &mut rng, dt, &mut out,
    );
    assert!(out
        .iter()
        .any(|e| e.se_id == SE_ARM_STEP_SOLID && e.volume == 0.8));
}
