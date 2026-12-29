//! Unit tests for audio-locked FMV frame stepping and Vanilla post-filter gating (`SH2-475`).

use super::*;

#[test]
fn hitch_recovery_catches_up_4_4_4_3_to_zero_drift() {
    let mut displayed = 0u32;
    let mut fallback = 0.0;
    let expected_steps = [4, 4, 4, 3];
    for expected in expected_steps {
        let step = compute_fmv_step(
            displayed,
            30.0,
            1.0 / 60.0,
            Some(0.5),
            &mut fallback,
            FMV_MAX_CATCHUP_FRAMES_PER_TICK,
        );
        assert_eq!(step, expected);
        displayed += step;
    }
    assert_eq!(displayed, 15);
    assert!((fallback - 0.5).abs() < 1e-12);
    assert_eq!(
        compute_fmv_step(
            displayed,
            30.0,
            1.0 / 60.0,
            Some(0.5),
            &mut fallback,
            FMV_MAX_CATCHUP_FRAMES_PER_TICK,
        ),
        0
    );
}

#[test]
fn video_ahead_holds_at_zero_steps() {
    let mut fallback = 0.0;
    let step = compute_fmv_step(10, 30.0, 1.0 / 60.0, Some(0.2), &mut fallback, 4);
    assert_eq!(step, 0);
    assert!((fallback - 0.2).abs() < 1e-12);
}

#[test]
fn audio_eof_handoff_is_monotonic() {
    let mut fallback = 0.0;
    // Audio reaches 10.0 s (frame 300 at 30 fps); displayed frame already 300.
    assert_eq!(
        compute_fmv_step(300, 30.0, 1.0 / 60.0, Some(10.0), &mut fallback, 4),
        0
    );
    assert!((fallback - 10.0).abs() < 1e-12);

    // Next tick audio reports None (EOF); fallback continues monotonically from 10.0.
    let step1 = compute_fmv_step(300, 30.0, 1.0 / 60.0, None, &mut fallback, 4);
    assert_eq!(step1, 0);
    assert!(fallback > 10.0);

    let step2 = compute_fmv_step(300, 30.0, 1.0 / 60.0, None, &mut fallback, 4);
    assert_eq!(step2, 1);
    assert!((fallback - (10.0 + 2.0 / 60.0)).abs() < 1e-6);
}

#[test]
fn loop_restart_resets_fallback_and_audio_clock() {
    let mut fallback = 0.0;
    let _ = compute_fmv_step(0, 30.0, 0.016, Some(12.5), &mut fallback, 4);
    assert!((fallback - 12.5).abs() < 1e-12);
    fallback = 0.0;
    assert_eq!(
        compute_fmv_step(0, 30.0, 0.016, Some(0.0), &mut fallback, 4),
        0
    );
    assert_eq!(fallback, 0.0);
    assert_eq!(
        compute_fmv_step(0, 30.0, 0.016, Some(1.0 / 30.0), &mut fallback, 4),
        1
    );
}

#[test]
fn guards_invalid_fps_and_invalid_audio_clock() {
    let mut fallback = 0.0;
    for bad_fps in [0.0, -30.0, f64::NAN, f64::INFINITY] {
        assert_eq!(
            compute_fmv_step(0, bad_fps, 0.05, Some(1.0), &mut fallback, 4),
            0
        );
        assert_eq!(fallback, 0.0);
    }

    // Negative or NaN audio clock falls back cleanly without rewinding or poisoning fallback.
    assert_eq!(
        compute_fmv_step(0, 30.0, 0.04, Some(-2.0), &mut fallback, 4),
        1
    );
    assert!((fallback - 0.04).abs() < 1e-6);
    assert_eq!(
        compute_fmv_step(1, 30.0, 0.04, Some(f64::NAN), &mut fallback, 4),
        1
    );
    assert!((fallback - 0.08).abs() < 1e-6);
    assert_eq!(
        compute_fmv_step(2, 30.0, f32::NAN, Some(f64::INFINITY), &mut fallback, 4),
        0
    );
    assert!((fallback - 0.08).abs() < 1e-6);
}

#[test]
fn vanilla_pc_forces_zero_grain_and_zero_sharpen() {
    assert_eq!(compute_fmv_post_filters(true, true, 100, 3), (0.0, 0.0));
    assert_eq!(compute_fmv_post_filters(true, true, 50, 1), (0.0, 0.0));

    let (grain, sharpen) = compute_fmv_post_filters(false, true, 100, 2);
    assert!((grain - FMV_NATIVE_UPGRADE_GRAIN_MAX_INTENSITY).abs() < 1e-6);
    assert!((sharpen - FMV_NATIVE_UPGRADE_SHARPEN_TIERS[2]).abs() < 1e-6);
    assert_eq!(compute_fmv_post_filters(false, false, 100, 99), (0.0, 1.0));
}
