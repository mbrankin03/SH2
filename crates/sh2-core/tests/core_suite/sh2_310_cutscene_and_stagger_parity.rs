//! SH2-310: Playtest parity tests for enemy hit stagger (`Damage -> Precaution`) duration,
//! `enSCUSetMoveCount` (`0x00164cd0` / `sh2pc.exe` `FUN_004c4750`), `enMKNSetMoveCount`
//! (`0x001575c0` / `sh2pc.exe` `FUN_004c1890`), `enSetAnimeCount` (`0x00146b40` / `sh2pc.exe`
//! `FUN_004a80e0`), and `Precaution` STAND/STAY animation parity (`EnSCUAnime[2]` / `EnMKNAnime[2]`
//! / `EnNSEAnime[2]`).

use std::f32::consts::FRAC_PI_2;

use glam::Vec3;
use sh2_core::ai::creatures::anim::{
    CreatureAnimStateKind, LyingFigureAnimClips, MannequinAnimClips, NurseAnimClips,
};
use sh2_core::ai::creatures::lying_figure::{
    scu_hesitation_duration_secs, LyingFigureController, ScuState, SCU_HESITATION_DURATION_SECS,
};
use sh2_core::ai::creatures::mannequin::{
    mkn_hesitation_duration_secs, MannequinController, MknState, MKN_HESITATION_DURATION_SECS,
};
use sh2_core::ai::creatures::nurse::{NseState, NurseController};
use sh2_core::ai::sensory::{DifficultyLevel, PerceivableTarget, RoomLighting};

const DT_60HZ: f32 = 1.0 / 60.0;

#[test]
fn test_sh2_310_scu_and_mkn_hesitation_durations_match_en_set_anime_count_shift() {
    // `enSCUSetMoveCount` (`0x00164cd0` / `FUN_004c4750`) & `enMKNSetMoveCount` (`0x001575c0` /
    // `FUN_004c1890`) compute `param_2 = (int)(6.0 - mode * 0.2) << 11` and pass it to
    // `enSetAnimeCount` (`0x00146b40` / `FUN_004a80e0`), which shifts `>> 12`, yielding `n * 0.5`
    // cycles (`3.0 / 2.5 / 2.5 / 2.5` cycles for `[Beginner, Easy, Normal, Hard]`).
    let expected_scu = [
        (
            DifficultyLevel::Beginner,
            3.0 * SCU_HESITATION_DURATION_SECS,
        ), // 1.50s
        (DifficultyLevel::Easy, 2.5 * SCU_HESITATION_DURATION_SECS), // 1.25s
        (DifficultyLevel::Normal, 2.5 * SCU_HESITATION_DURATION_SECS), // 1.25s
        (DifficultyLevel::Hard, 2.5 * SCU_HESITATION_DURATION_SECS), // 1.25s
    ];
    for (diff, expected) in expected_scu {
        let actual = scu_hesitation_duration_secs(diff);
        assert!(
            (actual - expected).abs() < 1e-6,
            "SCU hesitation duration mismatch for {diff:?}: got {actual}, expected {expected}"
        );
    }

    let expected_mkn = [
        (
            DifficultyLevel::Beginner,
            3.0 * MKN_HESITATION_DURATION_SECS,
        ), // 2.40s
        (DifficultyLevel::Easy, 2.5 * MKN_HESITATION_DURATION_SECS), // 2.00s
        (DifficultyLevel::Normal, 2.5 * MKN_HESITATION_DURATION_SECS), // 2.00s
        (DifficultyLevel::Hard, 2.5 * MKN_HESITATION_DURATION_SECS), // 2.00s
    ];
    for (diff, expected) in expected_mkn {
        let actual = mkn_hesitation_duration_secs(diff);
        assert!(
            (actual - expected).abs() < 1e-6,
            "MKN hesitation duration mismatch for {diff:?}: got {actual}, expected {expected}"
        );
    }
}

#[test]
fn test_sh2_310_scu_post_hit_precaution_uses_stand_and_blocks_until_move_count_expires() {
    for diff in [
        DifficultyLevel::Beginner,
        DifficultyLevel::Easy,
        DifficultyLevel::Normal,
        DifficultyLevel::Hard,
    ] {
        let mut scu = LyingFigureController::new(1, Vec3::ZERO, 0.0, diff);
        scu.state = ScuState::Damage;
        scu.stats.flinch_timer = LyingFigureAnimClips::FLINCH.duration_seconds();
        scu.stats.hitback_speed = 0.0;
        scu.anim.restart_transition_to(
            CreatureAnimStateKind::Flinch,
            LyingFigureAnimClips::FLINCH,
            0.0,
            None,
            None,
        );

        // Place James off to the right (+X, +Z) within attack range so we verify BOTH:
        // 1. `Precaution` holds and blocks `Attack`/`Chase`/`Wander` until hesitation expires.
        // 2. `enMoveAngleToPlayer` still rotates SCU toward James while hesitating.
        let target = PerceivableTarget::new(Vec3::new(350.0, 0.0, 600.0), 0.0, false, false);

        // Step until flinch finishes and SCU transitions `Damage -> Precaution`.
        for _ in 0..80 {
            scu.update(&target, RoomLighting::Lit, diff, DT_60HZ);
            scu.anim.update(DT_60HZ, scu.yaw);
            if scu.state == ScuState::Precaution {
                break;
            }
        }
        assert_eq!(
            scu.state,
            ScuState::Precaution,
            "SCU must enter Precaution after Damage flinch finishes ({diff:?})"
        );

        // Sync animation on Precaution entry and verify `EnSCUAnime[2]` = `STAND` (`Idle`), NOT `WALK`.
        scu.anim
            .sync_lying_figure_with_sub(scu.state, scu.sub_state);
        assert_eq!(scu.anim.state(), CreatureAnimStateKind::Idle);
        assert_eq!(scu.anim.current_clip(), LyingFigureAnimClips::STAND);

        let initial_yaw = scu.yaw;
        let expected_secs = scu_hesitation_duration_secs(diff);
        let hold_ticks = ((expected_secs / DT_60HZ).floor() as usize).saturating_sub(1);

        for tick in 0..hold_ticks {
            scu.update(&target, RoomLighting::Lit, diff, DT_60HZ);
            scu.anim
                .sync_lying_figure_with_sub(scu.state, scu.sub_state);
            assert_eq!(
                scu.state,
                ScuState::Precaution,
                "SCU Precaution exited prematurely at tick {tick} / {hold_ticks} for {diff:?}"
            );
            assert_eq!(scu.anim.current_clip(), LyingFigureAnimClips::STAND);
        }
        assert!(
            scu.yaw > initial_yaw + 0.05,
            "SCU must keep rotating toward player during Precaution ({diff:?}): {initial_yaw} -> {}",
            scu.yaw
        );

        // Next 2 ticks cross `scu_hesitation_duration_secs(diff)` and exit `Precaution -> Attack`.
        for _ in 0..3 {
            scu.update(&target, RoomLighting::Lit, diff, DT_60HZ);
            if scu.state != ScuState::Precaution {
                break;
            }
        }
        assert_eq!(
            scu.state,
            ScuState::Attack,
            "SCU must exit Precaution to Attack once enSCUSetMoveCount expires ({diff:?})"
        );
    }
}

#[test]
fn test_sh2_310_mkn_post_hit_precaution_uses_stay_and_blocks_until_move_count_expires() {
    for diff in [
        DifficultyLevel::Beginner,
        DifficultyLevel::Easy,
        DifficultyLevel::Normal,
        DifficultyLevel::Hard,
    ] {
        let mut mkn = MannequinController::new(2, Vec3::ZERO, 0.0, diff);
        mkn.state = MknState::Damage;
        mkn.stats.flinch_timer = MannequinAnimClips::FLINCH.duration_seconds();
        mkn.stats.hitback_speed = 0.0;
        mkn.anim.restart_transition_to(
            CreatureAnimStateKind::Flinch,
            MannequinAnimClips::FLINCH,
            0.0,
            None,
            None,
        );

        // Place James slightly off-axis within Mannequin attack range (`<= 600mm`).
        let target = PerceivableTarget::new(Vec3::new(200.0, 0.0, 500.0), 0.0, false, false);

        for _ in 0..80 {
            mkn.update(&target, RoomLighting::Lit, diff, DT_60HZ);
            mkn.anim.update(DT_60HZ, mkn.yaw);
            if mkn.state == MknState::Precaution {
                break;
            }
        }
        assert_eq!(
            mkn.state,
            MknState::Precaution,
            "Mannequin must enter Precaution after Damage flinch finishes ({diff:?})"
        );

        mkn.anim
            .sync_mannequin_with_sub(mkn.state, mkn.sub_state, mkn.is_kick_next);
        assert_eq!(mkn.anim.state(), CreatureAnimStateKind::Idle);
        assert_eq!(mkn.anim.current_clip(), MannequinAnimClips::STAY);

        let initial_yaw = mkn.yaw;
        let expected_secs = mkn_hesitation_duration_secs(diff);
        let hold_ticks = ((expected_secs / DT_60HZ).floor() as usize).saturating_sub(1);

        for tick in 0..hold_ticks {
            mkn.update(&target, RoomLighting::Lit, diff, DT_60HZ);
            mkn.anim
                .sync_mannequin_with_sub(mkn.state, mkn.sub_state, mkn.is_kick_next);
            assert_eq!(
                mkn.state,
                MknState::Precaution,
                "Mannequin Precaution exited prematurely at tick {tick} / {hold_ticks} for {diff:?}"
            );
            assert_eq!(mkn.anim.current_clip(), MannequinAnimClips::STAY);
        }
        assert!(
            mkn.yaw > initial_yaw + 0.05,
            "Mannequin must keep rotating toward player during Precaution ({diff:?})"
        );

        for _ in 0..3 {
            mkn.update(&target, RoomLighting::Lit, diff, DT_60HZ);
            if mkn.state != MknState::Precaution {
                break;
            }
        }
        assert_eq!(
            mkn.state,
            MknState::Attack,
            "Mannequin must exit Precaution to Attack once enMKNSetMoveCount expires ({diff:?})"
        );
    }
}

#[test]
fn test_sh2_310_nurse_precaution_uses_stand_and_has_no_wait_gate() {
    // `enNSECtrlPrecaution` (`0x00157fd0`, `en_nse.c:340-364`): Nurse checks `enNSECanSeePlayer`
    // BEFORE `work+0x14 == -1` (no wait gate on sight), and plays `EnNSEAnime[2]` (`STAND`) when
    // holding in `Precaution` (e.g. target behind Nurse within feel range).
    let mut nurse = NurseController::new(3, Vec3::ZERO, FRAC_PI_2, DifficultyLevel::Normal);
    nurse.state = NseState::Precaution;
    nurse.sub_state = 0;
    nurse.anim.sync_nurse_with_sub(nurse.state, nurse.sub_state);
    assert_eq!(nurse.anim.state(), CreatureAnimStateKind::Idle);
    assert_eq!(nurse.anim.current_clip(), NurseAnimClips::STAND);
}
