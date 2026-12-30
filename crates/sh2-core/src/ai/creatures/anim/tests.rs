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

    // Advance past Mode 4 hold (`8/60s`) into particle/damage window (`SH2_ATTACK_LIST[42]` `86..=99`, spawn `87..=97`; 10/30s = 0.34s -> frame 87)
    anim.update(MODE4_POSE_BLEND_DURATION_SECS + 0.34, 0.0);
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

    // Advance past Mode 4 hold (`8/60s`) into arm swing hit window (`SH2_ATTACK_LIST[44]` frames `19..=22` -> `74..=77`)
    // 20 frames into clip -> 20/30 = 0.667s -> frame 75
    anim.update(MODE4_POSE_BLEND_DURATION_SECS + 20.0 / 30.0, 0.0);
    assert!(anim.is_in_hit_window());

    // Sync to Kick Attack (is_kick_next = true)
    anim.sync_mannequin(MknState::Attack, true);
    assert_eq!(anim.state(), CreatureAnimStateKind::AttackSecondary);
    assert_eq!(anim.current_clip().start_frame, 90);
    assert_eq!(anim.current_clip().end_frame, 124);

    // Advance past Mode 4 hold (`8/60s`) into kick hit window (`SH2_ATTACK_LIST[45]` frames `19..=22` -> `109..=112`)
    // 20 frames into clip -> 20/30 = 0.667s -> frame 110
    anim.update(MODE4_POSE_BLEND_DURATION_SECS + 20.0 / 30.0, 0.0);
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

    // Step halfway (4 of 8 VBlanks = `MODE4_POSE_BLEND_DURATION_SECS / 2`)
    anim.update(MODE4_POSE_BLEND_DURATION_SECS * 0.5, 0.0);
    assert!((anim.blend_factor() - 0.5).abs() < 1e-5);

    // Step past transition (remaining 4 VBlanks)
    anim.update(MODE4_POSE_BLEND_DURATION_SECS * 0.5, 0.0);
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

#[test]
fn test_sh2_487_mode4_default_duration_hold_and_overshoot_reset() {
    let vblank = 1.0 / PS2_VBLANK_HZ;
    let mut anim = CreatureAnimationController::new_lying_figure();
    assert_eq!(anim.transition_duration(), MODE4_POSE_BLEND_DURATION_SECS);
    assert!((anim.transition_duration() - (8.0 / 60.0)).abs() < 1e-6);

    // Advance Idle so outgoing `prev_cursor` is non-zero before transitioning.
    anim.update(0.2, 0.0);
    let expected_prev = anim.evaluate_sample_cursor();

    anim.sync_lying_figure(ScuState::Chase);
    let (prev0, cur0, b0) = anim.evaluate_blended_cursor();
    assert_eq!(prev0, Some(expected_prev));
    assert_eq!(cur0, (15, 16, 0.0));
    assert_eq!(b0, 0.0);

    // 4 VBlanks: outgoing stays frozen, incoming stays at frame 0 with zero root motion.
    for tick in 1..=4 {
        anim.update(vblank, 0.0);
        let (prev, cur, blend) = anim.evaluate_blended_cursor();
        assert_eq!(blend, tick as f32 * 0.125);
        assert_eq!(prev, Some(expected_prev));
        assert_eq!(cur, (15, 16, 0.0));
        assert_eq!(anim.clip_time(), 0.0);
        assert_eq!(anim.root_motion_delta(), Vec3::ZERO);
    }

    // Exact 8th VBlank completes blend with `clip_time == 0.0` and clears `previous_state`.
    for _ in 5..=8 {
        anim.update(vblank, 0.0);
    }
    let (prev_done, cur_done, b_done) = anim.evaluate_blended_cursor();
    assert_eq!(b_done, 1.0);
    assert_eq!(prev_done, None);
    assert_eq!(cur_done, (15, 16, 0.0));
    assert_eq!(anim.clip_time(), 0.0);
    assert_eq!(anim.root_motion_delta(), Vec3::ZERO);

    // Overshoot tick with non-zero `clip_time` during blend resets to `0.0`, then advances by remainder.
    anim.sync_lying_figure(ScuState::Precaution);
    anim.sync_lying_figure(ScuState::Chase);
    anim.seek_relative_frame(10);
    assert!(anim.clip_time() > 0.0);
    let rem = 0.1;
    anim.update(MODE4_POSE_BLEND_DURATION_SECS + rem, 0.0);
    assert_eq!(anim.blend_factor(), 1.0);
    assert_eq!(anim.evaluate_blended_cursor().0, None);
    assert!((anim.clip_time() - rem).abs() < 1e-6);
    let expected_z =
        rem * LyingFigureAnimClips::WALK.fps * LyingFigureAnimClips::WALK_ROOT_MOTION_PER_FRAME;
    assert!((anim.root_motion_delta().z - expected_z).abs() < 1e-3);

    // Negative and non-finite `dt` are safely ignored.
    let saved_time = anim.clip_time();
    anim.update(-1.0, 0.0);
    anim.update(f32::NAN, 0.0);
    assert_eq!(anim.clip_time(), saved_time);
    assert_eq!(anim.root_motion_delta(), Vec3::ZERO);
}

#[test]
fn test_sh2_487_blended_cursor_at_alpha_wall_clock_and_edge_cases() {
    let vblank = 1.0 / PS2_VBLANK_HZ;
    let mut anim = CreatureAnimationController::new_lying_figure();
    anim.update(0.2, 0.0);
    let expected_prev = anim.evaluate_sample_cursor();

    anim.sync_lying_figure(ScuState::Attack);
    anim.set_playback_rate_scale(0.25);

    // Mid-blend: `effective_blend` uses wall-clock `sim_alpha / 8.0`, NOT scaled by `0.25`.
    let (prev_sub, cur_sub, blend_sub) = anim.evaluate_blended_cursor_at_alpha(0.5);
    assert!((blend_sub - (0.5 / 8.0)).abs() < 1e-6);
    assert_eq!(prev_sub, Some(expected_prev));
    assert_eq!(cur_sub, (77, 78, 0.0));

    // Cross completion inside `sim_alpha`: remaining 0.5 VBlanks leaves 0.4 VBlanks post-blend.
    anim.update(7.5 * vblank, 0.0);
    assert!((anim.blend_factor() - (7.5 / 8.0)).abs() < 1e-6);
    let (prev_cross, cur_cross, blend_cross) = anim.evaluate_blended_cursor_at_alpha(0.9);
    assert_eq!(blend_cross, 1.0);
    assert_eq!(prev_cross, None);
    let expected_frac = (0.4 * vblank) * 0.25 * LyingFigureAnimClips::ACID_SPRAY.fps;
    assert_eq!(cur_cross.0, 77);
    assert!((cur_cross.2 - expected_frac).abs() < 1e-4);

    // `set_transition_duration` clamps zero and falls back to Mode 4 default for non-finite values.
    anim.set_transition_duration(0.0);
    assert_eq!(anim.transition_duration(), 0.001);
    anim.set_transition_duration(f32::NAN);
    assert_eq!(anim.transition_duration(), MODE4_POSE_BLEND_DURATION_SECS);
    anim.set_transition_duration(f32::INFINITY);
    assert_eq!(anim.transition_duration(), MODE4_POSE_BLEND_DURATION_SECS);
    anim.set_transition_duration(f32::NEG_INFINITY);
    assert_eq!(anim.transition_duration(), MODE4_POSE_BLEND_DURATION_SECS);
    anim.set_transition_duration(0.25);
    assert_eq!(anim.transition_duration(), 0.25);
    anim.sync_lying_figure(ScuState::Chase);
    anim.update(0.125, 0.0);
    assert!((anim.blend_factor() - 0.5).abs() < 1e-6);
}

#[test]
fn test_sh2_487_wall_clock_blend_under_playback_scaling_and_zero_sawtooth() {
    let vblank = 1.0 / PS2_VBLANK_HZ;

    // 0.25x: Mode 4 completes in exactly 8 VBlanks and agrees with `evaluate_blended_cursor_at_alpha`.
    let mut anim = CreatureAnimationController::new_lying_figure();
    anim.sync_lying_figure(ScuState::Chase);
    anim.set_playback_rate_scale(0.25);
    for tick in 0..8 {
        let (_, _, b_alpha0) = anim.evaluate_blended_cursor_at_alpha(0.0);
        let (_, _, b_alpha5) = anim.evaluate_blended_cursor_at_alpha(0.5);
        assert_eq!(b_alpha0, tick as f32 * 0.125);
        assert!((b_alpha5 - ((tick as f32 + 0.5) * 0.125)).abs() < 1e-6);
        anim.update(vblank, 0.0);
        assert_eq!(anim.blend_factor(), (tick + 1) as f32 * 0.125);
        assert_eq!(anim.clip_time(), 0.0);
    }
    assert_eq!(anim.evaluate_blended_cursor().0, None);
    // Post-blend tick scales by 0.25x.
    anim.update(vblank, 0.0);
    assert!((anim.clip_time() - vblank * 0.25).abs() < 1e-6);

    // 0.0x: Mode 4 STILL completes in exactly 8 VBlanks while `clip_time` remains frozen at `0.0`.
    anim.sync_lying_figure(ScuState::Attack);
    anim.set_playback_rate_scale(0.0);
    for tick in 1..=8 {
        anim.update(vblank, 0.0);
        assert_eq!(anim.blend_factor(), tick as f32 * 0.125);
        assert_eq!(anim.clip_time(), 0.0);
    }
    assert_eq!(anim.evaluate_blended_cursor().0, None);
    anim.update(vblank, 0.0);
    assert_eq!(anim.clip_time(), 0.0);
}

#[test]
fn test_sh2_487_cut_alpha0_consistency_and_looping_overshoot_root_motion() {
    let mut anim = CreatureAnimationController::new_lying_figure();
    anim.sync_lying_figure(ScuState::Chase);
    // Mid-blend non-zero seek: `evaluate_blended_cursor_at_alpha(0.0)` still holds incoming at frame 0.
    anim.seek_relative_frame(10);
    let (_, cur0, b0) = anim.evaluate_blended_cursor_at_alpha(0.0);
    assert_eq!(b0, 0.0);
    assert_eq!(cur0, (15, 16, 0.0));

    // `cut_to_relative_frame` clears blend, zeroes `root_motion_delta`, and lands on target frame.
    anim.update(MODE4_POSE_BLEND_DURATION_SECS + 0.1, 0.0);
    assert!(anim.root_motion_delta().z > 0.0);
    anim.sync_lying_figure(ScuState::Attack);
    anim.cut_to_relative_frame(10);
    assert_eq!(anim.blend_factor(), 1.0);
    assert_eq!(anim.evaluate_blended_cursor().0, None);
    assert_eq!(anim.root_motion_delta(), Vec3::ZERO);
    assert_eq!(anim.current_frame_index(), 77 + 10);

    // Looping overshoot >= `clip_dur` reports full unwrapped `advance_dt * fps` root motion.
    anim.sync_lying_figure(ScuState::Chase);
    let walk = LyingFigureAnimClips::WALK;
    let overshoot = walk.duration_seconds() + 0.2;
    anim.update(MODE4_POSE_BLEND_DURATION_SECS + overshoot, 0.0);
    let expected_z = overshoot * walk.fps * LyingFigureAnimClips::WALK_ROOT_MOTION_PER_FRAME;
    assert!((anim.root_motion_delta().z - expected_z).abs() < 1e-2);
}
