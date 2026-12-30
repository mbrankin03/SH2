use super::*;
use crate::locomotion::{LocomotionOutput, LocomotionState};
use glam::Vec3;
use std::time::Duration;

#[test]
fn test_clip_durations_and_frames() {
    let idle = JamesBasicClips::IDLE;
    assert_eq!(idle.frame_count(), 10);
    assert!(idle.looping);
    assert!((idle.fps - 3.75).abs() < 1e-4);
    assert!((idle.duration_seconds() - (10.0 / 3.75)).abs() < 1e-4);
    assert_eq!(MariaLocomotionClips::IDLE, idle);

    let walk = JamesBasicClips::WALK;
    assert_eq!(walk.frame_count(), 24);
    assert!(walk.looping);
    assert!((walk.fps - 20.625).abs() < 1e-4);

    let back = JamesBasicClips::BACK;
    assert_eq!(back.frame_count(), 24);
    assert!((back.fps - 22.5).abs() < 1e-4);

    let run1 = JamesBasicClips::RUN1;
    let run2 = JamesBasicClips::RUN2;
    let run3 = JamesBasicClips::RUN3;
    assert_eq!(run1.frame_count(), 24);
    assert_eq!(run2.frame_count(), 24);
    assert_eq!(run3.frame_count(), 24);
    assert!((run1.fps - 22.5).abs() < 1e-4);
    assert!((run2.fps - 26.25).abs() < 1e-4);
    assert!((run3.fps - 30.0).abs() < 1e-4);

    let hg_ready = weapon_tables::HandgunClips::READY_HOLD;
    assert_eq!(hg_ready.start_frame, 741);
    assert!(hg_ready.looping);
    let hg_shot = weapon_tables::HandgunClips::SHOT;
    assert_eq!(hg_shot.start_frame, 772);
    assert_eq!(hg_shot.frame_count(), 15);
    assert!(!hg_shot.looping);
}

#[test]
fn test_animation_controller_transitions() {
    let mut controller =
        CharacterAnimationController::new(AnimationStateKind::Idle, JamesBasicClips::IDLE);
    assert_eq!(controller.state(), AnimationStateKind::Idle);

    // Advance 0.2s in idle
    controller.update(Duration::from_millis(200));
    let (f0, f1, alpha) = controller.evaluate_sample_cursor();
    assert!((1..=10).contains(&f0));
    assert!((1..=10).contains(&f1));
    assert!((0.0..=1.0).contains(&alpha));

    // Transition to Walk
    controller.transition_to(AnimationStateKind::Walk, JamesBasicClips::WALK);
    assert_eq!(controller.state(), AnimationStateKind::Walk);

    let (prev, cur, blend) = controller.evaluate_blended_cursor();
    assert!(prev.is_some());
    assert_eq!(cur.0, 51); // First frame of walk
    assert_eq!(blend, 0.0);

    // Step halfway through default 8-VBlank Mode 4 transition (4/60s out of 8/60s)
    controller.update(Duration::from_secs_f32(4.0 / 60.0));
    let (_, cur_mid, blend) = controller.evaluate_blended_cursor();
    assert!((blend - 0.5).abs() < 1e-3);
    assert_eq!(controller.clip_time(), 0.0);
    assert_eq!(cur_mid.0, 51);
    assert_eq!(cur_mid.2, 0.0);

    // Step past transition (6/60s -> 2/60s post-blend remainder)
    controller.update(Duration::from_secs_f32(6.0 / 60.0));
    let (prev, cur, blend) = controller.evaluate_blended_cursor();
    assert!(prev.is_none());
    assert_eq!(blend, 1.0);
    assert!((controller.clip_time() - (2.0 / 60.0)).abs() < 1e-4);
    assert!(cur.0 >= 51 && cur.0 <= 74);
}

#[test]
fn test_sh2_26_tilt_and_linear_speed_playback_scaling() {
    let clips = CharacterLocomotionClips::JAMES;

    // 1. Half-tilt walk (375 units/s = 0.5 * 750 units/s) vs Full-tilt walk (750 units/s)
    let mut ctrl_half = CharacterAnimationController::default();
    let mut ctrl_full = CharacterAnimationController::default();

    let out_half = LocomotionOutput {
        delta_position: Vec3::ZERO,
        turn_speed_rad_per_sec: 0.0,
        state: LocomotionState::Walk,
        linear_speed: 375.0,
        footstep_triggered: false,
        footstep_volume: 0.5,
    };
    let out_full = LocomotionOutput {
        linear_speed: 750.0,
        ..out_half
    };

    ctrl_half.apply_locomotion_command(LocomotionAnimationSync::resolve(
        ctrl_half.state(),
        &out_half,
        &clips,
    ));
    ctrl_full.apply_locomotion_command(LocomotionAnimationSync::resolve(
        ctrl_full.state(),
        &out_full,
        &clips,
    ));

    // Half-tilt walk (ty = 0.5): PS2 fixed-point speed = 512 + 896 * 0.5 = 960 (14.0625 fps, scale = 960 / 1408)
    // Full-tilt walk (ty = 1.0): PS2 fixed-point speed = 512 + 896 * 1.0 = 1408 (20.625 fps, scale = 1.0)
    assert!((ctrl_half.playback_rate_scale() - (960.0 / 1408.0)).abs() < 1e-4);
    assert!((ctrl_full.playback_rate_scale() - 1.0).abs() < 1e-4);
    assert!((ctrl_half.effective_fps() - 14.0625).abs() < 1e-4);
    assert!((ctrl_full.effective_fps() - 20.625).abs() < 1e-4);

    // Advance both by 0.5 seconds
    ctrl_half.update(Duration::from_millis(500));
    ctrl_full.update(Duration::from_millis(500));

    // Full tilt vs half tilt frame ratio matches 1408 / 960
    let rel_half = ctrl_half.relative_frame_offset();
    let rel_full = ctrl_full.relative_frame_offset();
    assert!((rel_full - rel_half * (1408.0 / 960.0)).abs() < 1e-3);

    // 2. Turn-on-spot scaling (Clip 102/103 @ 1280 + (-384) = 896 fixed-point, boosted 1.5x with run)
    let out_turn_run = LocomotionOutput {
        delta_position: Vec3::ZERO,
        turn_speed_rad_per_sec: 3.6, // 2.4 * 1.5 with run held
        state: LocomotionState::TurnLeft,
        linear_speed: 0.0,
        footstep_triggered: false,
        footstep_volume: 0.5,
    };
    let cmd_turn =
        LocomotionAnimationSync::resolve(AnimationStateKind::Idle, &out_turn_run, &clips);
    assert_eq!(cmd_turn.state, AnimationStateKind::TurnLeft);
    assert_eq!(cmd_turn.clip, JamesBasicClips::TURN_LEFT);
    assert!((cmd_turn.playback_rate_scale - (896.0 / 1280.0) * 1.5).abs() < 1e-4);
}

#[test]
fn test_sh2_26_mode10_gait_phase_sync_across_walk_strafe_and_run_stages() {
    let clips = CharacterLocomotionClips::JAMES;
    let mut controller = CharacterAnimationController::new(AnimationStateKind::Walk, clips.walk);

    // Advance Walk (51..=74, 24 frames @ 20.625 fps) to exactly relative frame 10.5
    let target_rel_frame = 10.5f32;
    let walk_time = target_rel_frame / clips.walk.fps;
    controller.update(Duration::from_secs_f32(walk_time));
    assert!((controller.relative_frame_offset() - target_rel_frame).abs() < 1e-3);

    // Transition Walk (Clip 104) -> Run 1 (Clip 106, 99..=122 @ 22.5 fps)
    let out_run1 = LocomotionOutput {
        delta_position: Vec3::ZERO,
        turn_speed_rad_per_sec: 0.0,
        state: LocomotionState::Run1,
        linear_speed: 1750.0,
        footstep_triggered: false,
        footstep_volume: 0.8,
    };
    let cmd_run1 = LocomotionAnimationSync::resolve(controller.state(), &out_run1, &clips);
    assert_eq!(
        cmd_run1.blend_mode,
        BlendMode::GaitPhaseSync {
            duration_secs: MODE10_GAIT_SYNC_BLEND_DURATION_SECS
        }
    );
    controller.apply_locomotion_command(cmd_run1);

    // Verify Mode 10 preserved exact relative stride frame 10.5 in Run 1 (frame 99 + 10 = 109, alpha 0.5)
    assert!(controller.is_gait_phase_synced_blend());
    assert!((controller.relative_frame_offset() - target_rel_frame).abs() < 1e-3);
    let (prev_cur, run1_cur, blend) = controller.evaluate_blended_cursor();
    assert_eq!(blend, 0.0);
    assert_eq!(run1_cur.0, 99 + 10);
    assert!((run1_cur.2 - 0.5).abs() < 1e-3);
    let prev_cur = prev_cur.expect("previous cursor must be present during Mode 10 blend");
    assert_eq!(prev_cur.0, 51 + 10);
    assert!((prev_cur.2 - 0.5).abs() < 1e-3);

    // Advance 16 VBlanks at 60 Hz (0.2667s = exactly 50% of the 32-VBlank Mode 10 crossfade,
    // `SLUS_202.28` `anime.c:1467-1469`: `0x80 * shGetDF()` to `0x1000` => 32 / 60.0s).
    let expected_run1_time = (target_rel_frame / clips.run.fps) + (16.0 / 60.0);
    controller.update(Duration::from_secs_f32(16.0 / 60.0));
    let (prev_mid, run1_mid, blend_mid) = controller.evaluate_blended_cursor();
    assert!((blend_mid - 0.5).abs() < 1e-3);
    assert!(
        (controller.clip_time() - expected_run1_time).abs() < 1e-4,
        "Mode 10 must keep advancing incoming clip_time throughout the 32-VBlank crossfade"
    );
    let prev_mid = prev_mid.expect("still in 32-VBlank crossfade");
    // Outgoing Walk clip and incoming Run1 clip must remain locked at the exact same relative frame offset!
    assert_eq!(
        prev_mid.0 - clips.walk.start_frame,
        run1_mid.0 - clips.run.start_frame
    );
    assert!((prev_mid.2 - run1_mid.2).abs() < 1e-3);

    // Transition Run 1 (Clip 106) -> Run 2 (Clip 107, 123..=146 @ 26.25 fps) -> Run 3 (Clip 108, 147..=170 @ 30.0 fps)
    let rel_before_run2 = controller.relative_frame_offset();
    let out_run2 = LocomotionOutput {
        state: LocomotionState::Run2,
        linear_speed: 2000.0,
        ..out_run1
    };
    controller.apply_locomotion_command(LocomotionAnimationSync::resolve(
        controller.state(),
        &out_run2,
        &clips,
    ));
    assert_eq!(controller.state(), AnimationStateKind::Run2);
    assert_eq!(controller.current_clip(), JamesBasicClips::RUN2);
    assert!((controller.relative_frame_offset() - rel_before_run2).abs() < 1e-3);

    let out_run3 = LocomotionOutput {
        state: LocomotionState::Run3,
        linear_speed: 2400.0,
        ..out_run1
    };
    controller.apply_locomotion_command(LocomotionAnimationSync::resolve(
        controller.state(),
        &out_run3,
        &clips,
    ));
    assert_eq!(controller.state(), AnimationStateKind::Run3);
    assert_eq!(controller.current_clip(), JamesBasicClips::RUN3);
    assert!((controller.relative_frame_offset() - rel_before_run2).abs() < 1e-3);
}

#[test]
fn sh2_338_mode4_and_mode10_use_60hz_vblank_durations_and_mode4_freezes_outgoing_pose() {
    assert!((MODE4_POSE_BLEND_DURATION_SECS - (8.0 / 60.0)).abs() < 1e-6);
    assert!((MODE10_GAIT_SYNC_BLEND_DURATION_SECS - (32.0 / 60.0)).abs() < 1e-6);
    assert!((MODE6_WEAPON_BLEND_DURATION_SECS - (1.0 / 60.0)).abs() < 1e-6);

    // Start in Run3 midway through stride (frame 12.0 of 24)
    let mut ctrl =
        CharacterAnimationController::new(AnimationStateKind::Run3, JamesBasicClips::RUN3);
    ctrl.update(Duration::from_secs_f32(12.0 / JamesBasicClips::RUN3.fps));
    let frozen_cursor = ctrl.evaluate_sample_cursor();

    // Transition Run3 -> Idle via Mode 4 (`MODE4_POSE_BLEND_DURATION_SECS = 8 / 60.0s`)
    ctrl.transition_to_with_mode(
        AnimationStateKind::Idle,
        JamesBasicClips::IDLE,
        BlendMode::PoseCrossfade {
            duration_secs: MODE4_POSE_BLEND_DURATION_SECS,
        },
    );

    // Advance 4 VBlanks (50% of Mode 4 blend): outgoing Run3 cursor MUST remain frozen
    // AND incoming Idle clip_time MUST stay held at 0.0 (frame 0).
    ctrl.update(Duration::from_secs_f32(4.0 / 60.0));
    let (prev_mid, cur_mid, blend_mid) = ctrl.evaluate_blended_cursor();
    assert!((blend_mid - 0.5).abs() < 1e-3);
    assert_eq!(ctrl.clip_time(), 0.0);
    assert_eq!(cur_mid.0, JamesBasicClips::IDLE.start_frame);
    assert_eq!(cur_mid.2, 0.0);
    assert_eq!(
        prev_mid.expect("outgoing pose must exist at 50% Mode 4"),
        frozen_cursor,
        "Mode 4 (`anime.c:1359-1367`) must freeze outgoing Run3 snapshot pose during stop blend"
    );

    // High-refresh sub-tick interpolation (`sim_alpha = 0.5`) must ALSO keep outgoing pose frozen
    // and hold incoming clip at frame 0.
    let (prev_sub, cur_sub, _) = ctrl.evaluate_blended_cursor_at_alpha(0.5);
    assert_eq!(
        prev_sub.expect("outgoing pose must exist at sub-tick"),
        frozen_cursor
    );
    assert_eq!(cur_sub.0, JamesBasicClips::IDLE.start_frame);
    assert_eq!(cur_sub.2, 0.0);

    // Advance remaining 4 VBlanks -> blend completes at exactly 8 / 60.0 = 0.1333s with clip_time still 0.0.
    ctrl.update(Duration::from_secs_f32(4.0 / 60.0));
    let (prev_done, cur_done, blend_done) = ctrl.evaluate_blended_cursor();
    assert_eq!(blend_done, 1.0);
    assert!(prev_done.is_none());
    assert_eq!(ctrl.clip_time(), 0.0);
    assert_eq!(cur_done.0, JamesBasicClips::IDLE.start_frame);

    // Next 60 Hz tick advances normally from frame 0.
    ctrl.update(Duration::from_secs_f32(1.0 / 60.0));
    assert!((ctrl.clip_time() - (1.0 / 60.0)).abs() < 1e-4);
}

#[test]
fn sh2_479_mode4_default_duration_overshoot_subtick_and_reverse_clip() {
    // 1. Default `CharacterAnimationController::new` uses `MODE4_POSE_BLEND_DURATION_SECS` (8/60s).
    let mut ctrl =
        CharacterAnimationController::new(AnimationStateKind::Idle, JamesBasicClips::IDLE);
    ctrl.transition_to(AnimationStateKind::Walk, JamesBasicClips::WALK);
    ctrl.set_playback_rate_scale(2.0);
    ctrl.update(Duration::from_secs_f32(4.0 / 60.0));
    let (prev_mid, _, blend_mid) = ctrl.evaluate_blended_cursor();
    assert!(prev_mid.is_some());
    assert!((blend_mid - 0.5).abs() < 1e-3);
    assert_eq!(ctrl.clip_time(), 0.0);

    // 2. Overshooting the remaining 4 VBlanks by 2 VBlanks (6/60s total step) finishes blend
    //    and advances incoming clip_time ONLY by the 2/60s post-blend remainder * playback_rate_scale.
    ctrl.update(Duration::from_secs_f32(6.0 / 60.0));
    let (prev_done, _, blend_done) = ctrl.evaluate_blended_cursor();
    assert!(prev_done.is_none());
    assert_eq!(blend_done, 1.0);
    let expected_post_blend = (2.0 / 60.0) * 2.0;
    assert!((ctrl.clip_time() - expected_post_blend).abs() < 1e-4);

    // 3. Sub-tick crossing end of Mode 4 blend advances `cur` only by the post-blend remainder.
    let mut sub_ctrl =
        CharacterAnimationController::new(AnimationStateKind::Idle, JamesBasicClips::IDLE);
    sub_ctrl.transition_to_with_mode(
        AnimationStateKind::Walk,
        JamesBasicClips::WALK,
        BlendMode::PoseCrossfade {
            duration_secs: MODE4_POSE_BLEND_DURATION_SECS,
        },
    );
    sub_ctrl.set_playback_rate_scale(1.5);
    sub_ctrl.update(Duration::from_secs_f32(7.5 / 60.0));
    assert_eq!(sub_ctrl.clip_time(), 0.0);
    assert_eq!(sub_ctrl.evaluate_sample_cursor_at_alpha(0.25).2, 0.0);
    let (prev_cross, cur_cross, blend_cross) = sub_ctrl.evaluate_blended_cursor_at_alpha(1.0);
    assert!(prev_cross.is_none());
    assert_eq!(blend_cross, 1.0);
    let expected_sub_alpha = (0.5 / 60.0) * 1.5 * JamesBasicClips::WALK.fps;
    assert_eq!(cur_cross.0, JamesBasicClips::WALK.start_frame);
    assert!((cur_cross.2 - expected_sub_alpha).abs() < 1e-3);

    // 4. Reverse clip (`fps < 0.0`) holds at `end_frame` throughout Mode 4, then steps backward.
    let reverse_clip = AnimationClip::from_ps2_speed(10, 20, -2048, false);
    let mut rev_ctrl =
        CharacterAnimationController::new(AnimationStateKind::Idle, JamesBasicClips::IDLE);
    rev_ctrl.transition_to(AnimationStateKind::Attack, reverse_clip);
    rev_ctrl.update(Duration::from_secs_f32(4.0 / 60.0));
    assert_eq!(rev_ctrl.clip_time(), 0.0);
    assert_eq!(rev_ctrl.evaluate_sample_cursor(), (20, 19, 0.0));
    assert_eq!(rev_ctrl.evaluate_sample_cursor_at_alpha(0.5), (20, 19, 0.0));
    rev_ctrl.update(Duration::from_secs_f32(7.0 / 60.0));
    assert!(!rev_ctrl.is_transitioning());
    assert!((rev_ctrl.clip_time() - (3.0 / 60.0)).abs() < 1e-4);
    let (rf0, rf1, ralpha) = rev_ctrl.evaluate_sample_cursor();
    assert_eq!((rf0, rf1), (19, 18));
    assert!((ralpha - 0.5).abs() < 1e-3);
}

#[test]
fn sh2_479_default_duration_isolation_zero_dt_mode6_and_blend_default() {
    // 1. `BlendMode::default()` uses `MODE4_POSE_BLEND_DURATION_SECS` (8 / 60.0s).
    assert_eq!(
        BlendMode::default(),
        BlendMode::PoseCrossfade {
            duration_secs: MODE4_POSE_BLEND_DURATION_SECS
        }
    );

    // 2. Mode 10 (32 / 60s) must NOT leak its duration into a subsequent `transition_to`.
    let mut ctrl =
        CharacterAnimationController::new(AnimationStateKind::Walk, JamesBasicClips::WALK);
    ctrl.transition_to_with_mode(
        AnimationStateKind::Run,
        JamesBasicClips::RUN1,
        BlendMode::GaitPhaseSync {
            duration_secs: MODE10_GAIT_SYNC_BLEND_DURATION_SECS,
        },
    );
    ctrl.transition_to(AnimationStateKind::Idle, JamesBasicClips::IDLE);
    ctrl.update(Duration::from_secs_f32(4.0 / 60.0));
    let (prev_mid, _, blend_mid) = ctrl.evaluate_blended_cursor();
    assert!(prev_mid.is_some());
    assert!((blend_mid - 0.5).abs() < 1e-3);
    assert_eq!(ctrl.clip_time(), 0.0);
    ctrl.update(Duration::from_secs_f32(4.0 / 60.0));
    assert!(!ctrl.is_transitioning());
    assert_eq!(ctrl.evaluate_blended_cursor().2, 1.0);

    // 3. Mode 6 (1 / 60s) must NOT leak its duration into a subsequent `transition_to`.
    ctrl.transition_to_with_mode(
        AnimationStateKind::Aim,
        weapon_tables::HandgunClips::READY_HOLD,
        BlendMode::PoseCrossfade {
            duration_secs: MODE6_WEAPON_BLEND_DURATION_SECS,
        },
    );
    ctrl.transition_to(AnimationStateKind::Idle, JamesBasicClips::IDLE);
    ctrl.update(Duration::from_secs_f32(1.0 / 60.0));
    assert!(ctrl.is_transitioning());
    assert!((ctrl.evaluate_blended_cursor().2 - 0.125).abs() < 1e-3);
    assert_eq!(ctrl.clip_time(), 0.0);

    // 4. `set_transition_duration` persists independently of explicit Mode 10 transitions.
    ctrl.set_transition_duration(0.25);
    ctrl.transition_to_with_mode(
        AnimationStateKind::Walk,
        JamesBasicClips::WALK,
        BlendMode::PoseCrossfade {
            duration_secs: MODE10_GAIT_SYNC_BLEND_DURATION_SECS,
        },
    );
    ctrl.transition_to(AnimationStateKind::Idle, JamesBasicClips::IDLE);
    ctrl.update(Duration::from_millis(125));
    assert!((ctrl.evaluate_blended_cursor().2 - 0.5).abs() < 1e-3);

    // 5. `dt == Duration::ZERO` during Mode 4 hold keeps `clip_time == 0.0` and `blend_factor` unchanged.
    ctrl.update(Duration::ZERO);
    assert!(ctrl.is_transitioning());
    assert!((ctrl.evaluate_blended_cursor().2 - 0.5).abs() < 1e-3);
    assert_eq!(ctrl.clip_time(), 0.0);

    // 6. Mode 6 (`1 / 60.0s`) holds frame 0 mid-tick and completes at tick 1 with `clip_time == 0.0`.
    let mut m6_ctrl =
        CharacterAnimationController::new(AnimationStateKind::Idle, JamesBasicClips::IDLE);
    m6_ctrl.transition_to_with_mode(
        AnimationStateKind::Aim,
        weapon_tables::HandgunClips::READY_HOLD,
        BlendMode::PoseCrossfade {
            duration_secs: MODE6_WEAPON_BLEND_DURATION_SECS,
        },
    );
    let (_, cur_sub, blend_sub) = m6_ctrl.evaluate_blended_cursor_at_alpha(0.5);
    assert_eq!(
        cur_sub.0,
        weapon_tables::HandgunClips::READY_HOLD.start_frame
    );
    assert_eq!(cur_sub.2, 0.0);
    assert!((blend_sub - 0.5).abs() < 1e-3);
    m6_ctrl.update(Duration::from_secs_f32(1.0 / 60.0));
    assert!(!m6_ctrl.is_transitioning());
    assert_eq!(m6_ctrl.evaluate_blended_cursor().2, 1.0);
    assert_eq!(m6_ctrl.clip_time(), 0.0);
}
