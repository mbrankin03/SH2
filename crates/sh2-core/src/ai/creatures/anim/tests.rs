use super::*;
use crate::ai::creatures::lying_figure::ScuState;
use crate::ai::creatures::mannequin::MknState;
use crate::ai::creatures::nurse::NseState;

#[test]
fn test_lying_figure_animation_bounds_and_sync() {
    let mut anim = CreatureAnimationController::new_lying_figure();
    assert_eq!(anim.state(), CreatureAnimStateKind::Idle);
    assert_eq!(anim.current_clip().start_frame, 0);
    assert_eq!(anim.current_clip().end_frame, 14);

    // Sync to Walk
    anim.sync_lying_figure(ScuState::Chase);
    assert_eq!(anim.state(), CreatureAnimStateKind::Locomotion);
    assert_eq!(anim.current_clip().start_frame, 15);
    assert_eq!(anim.current_clip().end_frame, 45);

    // Advance 0.5s walking at yaw 0 (forward along Z)
    anim.update(0.5, 0.0);
    let cursor = anim.evaluate_sample_cursor();
    assert!(cursor.0 >= 15 && cursor.0 <= 45);
    assert!(anim.root_motion_delta().z > 0.0);

    // Sync to Acid Spray Attack
    anim.sync_lying_figure(ScuState::Attack);
    assert_eq!(anim.state(), CreatureAnimStateKind::AttackPrimary);
    assert_eq!(anim.current_clip().start_frame, 77);
    assert_eq!(anim.current_clip().end_frame, 100);

    // Advance to particle/damage window (`SH2_ATTACK_LIST[42]` `86..=99`, spawn `87..=97`; 10/30s = 0.34s -> frame 87)
    anim.update(0.34, 0.0);
    let frame = anim.current_frame_index();
    assert!((87..=97).contains(&frame));
    assert!(anim.is_in_hit_window() && anim.is_in_particle_window());
}

#[test]
fn test_mannequin_attack_and_kick_sync() {
    let mut anim = CreatureAnimationController::new_mannequin();
    assert_eq!(anim.state(), CreatureAnimStateKind::Idle);

    // Sync to Arm Swing Attack (is_kick_next = false)
    anim.sync_mannequin(MknState::Attack, false);
    assert_eq!(anim.state(), CreatureAnimStateKind::AttackPrimary);
    assert_eq!(anim.current_clip().start_frame, 55);
    assert_eq!(anim.current_clip().end_frame, 89);

    // Advance into arm swing hit window (`SH2_ATTACK_LIST[44]` frames `19..=22` -> `74..=77`)
    // 20 frames into clip -> 20/30 = 0.667s -> frame 75
    anim.update(20.0 / 30.0, 0.0);
    assert!(anim.is_in_hit_window());

    // Sync to Kick Attack (is_kick_next = true)
    anim.sync_mannequin(MknState::Attack, true);
    assert_eq!(anim.state(), CreatureAnimStateKind::AttackSecondary);
    assert_eq!(anim.current_clip().start_frame, 90);
    assert_eq!(anim.current_clip().end_frame, 124);

    // Advance into kick hit window (`SH2_ATTACK_LIST[45]` frames `19..=22` -> `109..=112`)
    // 20 frames into clip -> 20/30 = 0.667s -> frame 110
    anim.update(20.0 / 30.0, 0.0);
    assert!(anim.is_in_hit_window());
}

#[test]
fn test_crossfade_blending() {
    let mut anim = CreatureAnimationController::new_nurse();
    assert_eq!(anim.blend_factor(), 1.0);

    // Transition from Idle to Twitch Walk
    anim.sync_nurse(NseState::Chase);
    assert_eq!(anim.blend_factor(), 0.0);

    let (prev, cur, blend) = anim.evaluate_blended_cursor();
    assert!(prev.is_some());
    assert_eq!(blend, 0.0);
    assert_eq!(cur.0, 17); // Start frame of nurse walk (EnNSEAnime slot 0x01 / nse_anim aid 5502: 17..=50)

    // Step halfway (75ms of 150ms)
    anim.update(0.075, 0.0);
    assert!((anim.blend_factor() - 0.5).abs() < 0.05);

    // Step past transition
    anim.update(0.1, 0.0);
    assert_eq!(anim.blend_factor(), 1.0);
    let (prev, _, blend) = anim.evaluate_blended_cursor();
    assert!(prev.is_none());
    assert_eq!(blend, 1.0);
}

#[test]
fn test_sh2_343_attack_hit_windows_derived_from_attack_list() {
    use crate::combat::attack_list::SH2_ATTACK_LIST;

    let cases: &[(&str, AnimationClip, usize, (u32, u32))] = &[
        (
            "SCU ACID_SPRAY",
            LyingFigureAnimClips::ACID_SPRAY,
            42,
            (
                LyingFigureAnimClips::ACID_SPRAY_DAMAGE_FRAME_START,
                LyingFigureAnimClips::ACID_SPRAY_DAMAGE_FRAME_END,
            ),
        ),
        (
            "MKN ARM_SWING",
            MannequinAnimClips::ARM_SWING,
            44,
            (
                MannequinAnimClips::ARM_SWING_HIT_START,
                MannequinAnimClips::ARM_SWING_HIT_END,
            ),
        ),
        (
            "MKN KICK",
            MannequinAnimClips::KICK,
            45,
            (
                MannequinAnimClips::KICK_HIT_START,
                MannequinAnimClips::KICK_HIT_END,
            ),
        ),
        (
            "NSE PIPE_SWING",
            NurseAnimClips::PIPE_SWING,
            46,
            (
                NurseAnimClips::PIPE_SWING_HIT_START,
                NurseAnimClips::PIPE_SWING_HIT_END,
            ),
        ),
        (
            "NSE LUNGE_SWING",
            NurseAnimClips::LUNGE_SWING,
            47,
            (
                NurseAnimClips::LUNGE_SWING_HIT_START,
                NurseAnimClips::LUNGE_SWING_HIT_END,
            ),
        ),
        (
            "RED KNIFE_SWING",
            PyramidHeadAnimClips::KNIFE_SWING,
            50,
            (
                PyramidHeadAnimClips::ATTACK_HIT_START,
                PyramidHeadAnimClips::ATTACK_HIT_END,
            ),
        ),
        (
            "RED OVERHEAD_EXECUTION",
            PyramidHeadAnimClips::OVERHEAD_EXECUTION,
            51,
            (
                PyramidHeadAnimClips::OVERHEAD_HIT_START,
                PyramidHeadAnimClips::OVERHEAD_HIT_END,
            ),
        ),
        (
            "EDB SHOOT_REVOLVER",
            EddieBossAnimClips::SHOOT_REVOLVER,
            58,
            (
                EddieBossAnimClips::SHOOT_HIT_START,
                EddieBossAnimClips::SHOOT_HIT_END,
            ),
        ),
        (
            "EDB MELEE_PUNCH",
            EddieBossAnimClips::MELEE_PUNCH,
            59,
            (
                EddieBossAnimClips::PUNCH_HIT_START,
                EddieBossAnimClips::PUNCH_HIT_END,
            ),
        ),
        (
            "IKE GRAB_DESCEND",
            FleshLipsAnimClips::GRAB_DESCEND,
            60,
            (
                FleshLipsAnimClips::ATTACK_HIT_START,
                FleshLipsAnimClips::ATTACK_HIT_END,
            ),
        ),
        (
            "IKE KICK_THRASH",
            FleshLipsAnimClips::KICK_THRASH,
            62,
            (
                FleshLipsAnimClips::KICK_HIT_START,
                FleshLipsAnimClips::KICK_HIT_END,
            ),
        ),
        (
            "PAP LUNGE_GRAB",
            AbstractDaddyAnimClips::LUNGE_GRAB,
            63,
            (
                AbstractDaddyAnimClips::ATTACK_HIT_START,
                AbstractDaddyAnimClips::ATTACK_HIT_END,
            ),
        ),
        (
            "BOS LUNGE_CATCH",
            MaryBossAnimClips::LUNGE_CATCH,
            65,
            (
                MaryBossAnimClips::ATTACK_HIT_START,
                MaryBossAnimClips::ATTACK_HIT_END,
            ),
        ),
        (
            "ARM TENTACLE_STRIKE",
            MandarinAnimClips::TENTACLE_STRIKE,
            70,
            (
                MandarinAnimClips::ATTACK_HIT_START,
                MandarinAnimClips::ATTACK_HIT_END,
            ),
        ),
    ];

    for &(label, clip, idx, (start, end)) in cases {
        let spec = &SH2_ATTACK_LIST[idx];
        assert_eq!(
            start,
            clip.start_frame + u32::from(spec.first_hit_frame),
            "{label} hit start mismatch against SH2_ATTACK_LIST[{idx}]"
        );
        assert_eq!(
            end,
            clip.start_frame + u32::from(spec.last_hit_frame),
            "{label} hit end mismatch against SH2_ATTACK_LIST[{idx}]"
        );
        assert!(end <= clip.end_frame, "{label} hit end exceeds clip bounds");
    }

    // `enSCUAnimeExec` (`0x001642f0` / `sh2pc` `0x004c4170`): `0x5dc0..=0xbb80` / `0x960` = `10..=20` -> `87..=97`.
    assert_eq!(LyingFigureAnimClips::ACID_SPRAY_SPAWN_FRAME_START, 87);
    assert_eq!(LyingFigureAnimClips::ACID_SPRAY_SPAWN_FRAME_END, 97);

    // `enEDBAnimeExec` (`0x0014d1d0`): `0x4b00 / 0x960` = `8` -> `197 + 8 = 205`.
    assert_eq!(EddieBossAnimClips::RELOAD_CARTRIDGE_FRAME, 205);
}

#[test]
fn test_sh2_343_explicit_velocity_and_npc_root_motion_parity() {
    // Category A: explicit `SLUS_202.28` mm/s velocity functions (`mm/frame * clip.fps == base_mm_s`).
    assert!(
        (LyingFigureAnimClips::CRAWL_ROOT_MOTION_PER_FRAME * LyingFigureAnimClips::PRONE_CRAWL.fps
            - 1500.0)
            .abs()
            < 1e-3
    );
    assert!(
        (FleshLipsAnimClips::SWING_ROOT_MOTION_PER_FRAME * FleshLipsAnimClips::GLIDE_ADVANCE.fps
            - 500.0)
            .abs()
            < 1e-3
    );
    assert!(
        (MaryBossAnimClips::HOVER_ROOT_MOTION_PER_FRAME * MaryBossAnimClips::HOVER_IDLE.fps
            - 500.0)
            .abs()
            < 1e-3
    );
    assert!(
        (CreeperAnimClips::SCUTTLE_ROOT_MOTION_PER_FRAME * CreeperAnimClips::SCUTTLE.fps - 1250.0)
            .abs()
            < 1e-3
    );
    assert!(
        (EddieBossAnimClips::WALK_ROOT_MOTION_PER_FRAME * EddieBossAnimClips::WALK.fps - 1000.0)
            .abs()
            < 1e-3
    );
    assert!(
        (EddieBossAnimClips::RUN_ROOT_MOTION_PER_FRAME * EddieBossAnimClips::RUN.fps - 1400.0)
            .abs()
            < 1e-3
    );
    assert!(
        (MariaAnimClips::WALK_ROOT_MOTION_PER_FRAME * MariaAnimClips::WALK.fps - 700.0).abs()
            < 1e-3
    );
    assert!(
        (MariaAnimClips::RUN_ROOT_MOTION_PER_FRAME * MariaAnimClips::RUN.fps - 1750.0).abs() < 1e-3
    );

    // Category C: event/cutscene-driven NPCs have zero animation root motion.
    assert_eq!(AngelaAnimClips::WALK_A_ROOT_MOTION_PER_FRAME, 0.0);
    assert_eq!(AngelaAnimClips::WALK_B_ROOT_MOTION_PER_FRAME, 0.0);
    assert_eq!(LauraAnimClips::WALK_ROOT_MOTION_PER_FRAME, 0.0);
    assert_eq!(MaryNpcAnimClips::WALK_ROOT_MOTION_PER_FRAME, 0.0);
}
