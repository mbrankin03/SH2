use super::*;
use crate::locomotion::{LocomotionOutput, LocomotionState};
use glam::Vec3;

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

    // Step halfway through transition (75ms out of 150ms)
    controller.update(Duration::from_millis(75));
    let (_, _, blend) = controller.evaluate_blended_cursor();
    assert!((blend - 0.5).abs() < 0.05);

    // Step past transition
    controller.update(Duration::from_millis(100));
    let (prev, cur, blend) = controller.evaluate_blended_cursor();
    assert!(prev.is_none());
    assert_eq!(blend, 1.0);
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
    controller.update(Duration::from_secs_f32(16.0 / 60.0));
    let (prev_mid, run1_mid, blend_mid) = controller.evaluate_blended_cursor();
    assert!((blend_mid - 0.5).abs() < 1e-3);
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

    // Advance 4 VBlanks (50% of Mode 4 blend): outgoing Run3 cursor MUST remain frozen!
    ctrl.update(Duration::from_secs_f32(4.0 / 60.0));
    let (prev_mid, _cur_mid, blend_mid) = ctrl.evaluate_blended_cursor();
    assert!((blend_mid - 0.5).abs() < 1e-3);
    assert_eq!(
        prev_mid.expect("outgoing pose must exist at 50% Mode 4"),
        frozen_cursor,
        "Mode 4 (`anime.c:1359-1367`) must freeze outgoing Run3 snapshot pose during stop blend"
    );

    // High-refresh sub-tick interpolation (`sim_alpha = 0.5`) must ALSO keep outgoing pose frozen
    let (prev_sub, _, _) = ctrl.evaluate_blended_cursor_at_alpha(0.5);
    assert_eq!(
        prev_sub.expect("outgoing pose must exist at sub-tick"),
        frozen_cursor
    );

    // Advance remaining 4 VBlanks -> blend completes at 8 / 60.0 = 0.1333s
    ctrl.update(Duration::from_secs_f32(4.0 / 60.0));
    let (prev_done, _, blend_done) = ctrl.evaluate_blended_cursor();
    assert_eq!(blend_done, 1.0);
    assert!(prev_done.is_none());
}
