//! Unit tests for audio-locked FMV frame stepping and Vanilla post-filter gating (`SH2-475`).

use std::path::Path;

use super::*;

#[test]
fn hitch_recovery_catches_up_4_4_4_3_to_zero_drift() {
    let mut displayed = 0u32;
    let mut fallback = 0.0;
    for expected in [4, 4, 4, 3] {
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
    assert_eq!(
        compute_fmv_step(10, 30.0, 1.0 / 60.0, Some(0.2), &mut fallback, 4),
        0
    );
    assert!((fallback - 0.2).abs() < 1e-12);
    // Transient backward audio reading never rewinds `fallback_clock_sec`.
    assert_eq!(
        compute_fmv_step(10, 30.0, 1.0 / 60.0, Some(0.1), &mut fallback, 4),
        0
    );
    assert!((fallback - 0.2).abs() < 1e-12);
}

#[test]
fn audio_eof_handoff_is_monotonic_and_caps_fallback_dt() {
    let mut fallback = 0.0;
    assert_eq!(
        compute_fmv_step(300, 30.0, 1.0 / 60.0, Some(10.0), &mut fallback, 4),
        0
    );
    assert!((fallback - 10.0).abs() < 1e-12);

    let step1 = compute_fmv_step(300, 30.0, 1.0 / 60.0, None, &mut fallback, 4);
    assert_eq!(step1, 0);
    assert!(fallback > 10.0);

    let step2 = compute_fmv_step(300, 30.0, 1.0 / 60.0, None, &mut fallback, 4);
    assert_eq!(step2, 1);
    assert!((fallback - (10.0 + 2.0 / 60.0)).abs() < 1e-6);

    // Large stall on the fallback branch is clamped to `FMV_FALLBACK_MAX_DT_SEC` (0.1 s).
    let before_stall = fallback;
    let stall_steps = compute_fmv_step(301, 30.0, 0.5, None, &mut fallback, 4);
    assert!((fallback - (before_stall + f64::from(FMV_FALLBACK_MAX_DT_SEC))).abs() < 1e-9);
    assert_eq!(stall_steps, 3);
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
fn guards_invalid_fps_max_catchup_zero_and_poison_audio_clocks() {
    let mut fallback = 0.0;
    for bad_fps in [0.0, -30.0, f64::NAN, f64::INFINITY] {
        assert_eq!(
            compute_fmv_step(0, bad_fps, 0.05, Some(1.0), &mut fallback, 4),
            0
        );
        assert_eq!(fallback, 0.0);
    }
    assert_eq!(
        compute_fmv_step(0, 30.0, 0.05, Some(1.0), &mut fallback, 0),
        0
    );
    assert_eq!(fallback, 0.0);

    // `f64::MAX` must NOT poison `fallback_clock_sec` (`audio_t * fps` overflows to +inf).
    assert_eq!(
        compute_fmv_step(0, 30.0, 0.04, Some(f64::MAX), &mut fallback, 4),
        1
    );
    assert!((fallback - 0.04).abs() < 1e-6);

    // Negative zero normalizes to positive zero.
    let mut neg_zero_fb = 0.0;
    assert_eq!(
        compute_fmv_step(0, 30.0, 0.016, Some(-0.0), &mut neg_zero_fb, 4),
        0
    );
    assert!(neg_zero_fb.is_sign_positive());

    // Negative, NaN, and +inf audio clocks fall back cleanly without rewinding.
    assert_eq!(
        compute_fmv_step(1, 30.0, 0.04, Some(-2.0), &mut fallback, 4),
        1
    );
    assert!((fallback - 0.08).abs() < 1e-6);
    assert_eq!(
        compute_fmv_step(2, 30.0, 0.04, Some(f64::NAN), &mut fallback, 4),
        1
    );
    assert!((fallback - 0.12).abs() < 1e-6);
    assert_eq!(
        compute_fmv_step(3, 30.0, f32::NAN, Some(f64::INFINITY), &mut fallback, 4),
        0
    );
    assert!((fallback - 0.12).abs() < 1e-6);
}

#[test]
fn multi_second_ntsc_2997_and_5994_stay_locked_to_48khz_audio() {
    for fps in [2997.0 / 100.0, 2997.0 / 50.0] {
        let mut displayed = 0u32;
        let mut fallback = 0.0;
        let mut max_drift_frames = 0i64;
        // Simulate 10 minutes (600 s) stepped at 60 Hz using exact 48 kHz integer sample counts.
        for tick in 0..36_000u64 {
            let samples_48k = tick * 800; // 48_000 / 60 = 800 stereo frames per tick
            let audio_secs = samples_48k as f64 / 48_000.0;
            displayed += compute_fmv_step(
                displayed,
                fps,
                1.0 / 60.0,
                Some(audio_secs),
                &mut fallback,
                FMV_MAX_CATCHUP_FRAMES_PER_TICK,
            );
            let ideal = (audio_secs * fps).floor() as i64;
            max_drift_frames = max_drift_frames.max((i64::from(displayed) - ideal).abs());
        }
        assert_eq!(max_drift_frames, 0, "drift at fps={fps} must be 0 frames");
    }
}

#[test]
fn retail_bik_header_duration_matches_stepped_frame_count() {
    let repo_root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let candidates = [
        repo_root.join(
            "Silent-Hill-2-Restless-Dreams_Win_EN_Full-Rip/Silent Hill 2/data/movie/toilet.bik",
        ),
        repo_root.join(
            "Silent-Hill-2-Restless-Dreams_Win_EN_Full-Rip/Silent Hill 2/data/movie/open.bik",
        ),
    ];
    let Some(path) = candidates.iter().find(|p| p.is_file()) else {
        return;
    };
    let header =
        sh2_assets::formats::bink::parse_bink_file_header(path).expect("parse retail Bink header");
    let fps = header.fps();
    assert!(fps.is_finite() && fps > 0.0);

    let mut displayed = 0u32;
    let mut fallback = 0.0;
    let ticks = (header.duration_secs() * 60.0).ceil() as u64;
    for tick in 0..=ticks {
        let t = (tick as f64 / 60.0).min(header.duration_secs());
        displayed += compute_fmv_step(
            displayed,
            fps,
            1.0 / 60.0,
            Some(t),
            &mut fallback,
            FMV_MAX_CATCHUP_FRAMES_PER_TICK,
        );
    }
    let diff = (i64::from(displayed) - i64::from(header.frame_count)).abs();
    assert!(
        diff <= 1,
        "retail {}: stepped={displayed}, header.frame_count={}",
        path.display(),
        header.frame_count
    );
}

#[test]
fn vanilla_pc_forces_zero_grain_and_zero_sharpen() {
    assert_eq!(compute_fmv_post_filters(true, true, 100, 3), (0.0, 0.0));
    assert_eq!(compute_fmv_post_filters(true, true, 50, 1), (0.0, 0.0));

    assert_eq!(
        compute_fmv_post_filters(false, true, 100, 2),
        (
            FMV_NATIVE_UPGRADE_GRAIN_MAX_INTENSITY,
            sh2_core::config::FmvSharpenLevel::Medium.strength()
        )
    );
    assert_eq!(
        compute_fmv_post_filters(false, false, 100, 99),
        (0.0, sh2_core::config::FmvSharpenLevel::Strong.strength())
    );
}

#[test]
fn fmv_playback_state_defaults_and_syncs_from_presets() {
    use sh2_core::config::{AppConfig, EnhancedPreset, FmvCutsceneSource, FmvSharpenLevel};

    let def = super::super::FmvPlaybackState::default();
    assert!(!def.film_grain_enabled);
    assert_eq!(def.sharpen_level, 0);

    let mut cfg = AppConfig::default();
    let mut pb = super::super::FmvPlaybackState::default();

    // Default / Ps2Authentic / Sh2ee produce strictly (0.0, 0.0).
    for preset in [EnhancedPreset::Ps2Authentic, EnhancedPreset::Sh2ee] {
        cfg.apply_enhanced_preset(preset);
        let src = super::super::FmvPlaybackSource::from_config(cfg.video.fmv_source, false);
        pb.sync_from_config(&cfg, src);
        assert!(!pb.film_grain_enabled);
        assert_eq!(pb.sharpen_level, 0);
        assert_eq!(
            compute_fmv_post_filters(
                src == super::super::FmvPlaybackSource::VanillaPc,
                pb.film_grain_enabled,
                cfg.video.grain_intensity,
                pb.sharpen_level,
            ),
            (0.0, 0.0)
        );
    }

    // Opt-in FMV film grain & soft sharpening on non-VanillaPc sources.
    cfg.apply_enhanced_preset(EnhancedPreset::Sh2ee);
    cfg.video.fmv_film_grain_enabled = true;
    cfg.video.fmv_sharpen_level = FmvSharpenLevel::Soft;
    let src = super::super::FmvPlaybackSource::from_config(cfg.video.fmv_source, false);
    pb.sync_from_config(&cfg, src);
    assert!(pb.film_grain_enabled);
    assert_eq!(pb.sharpen_level, FmvSharpenLevel::Soft.tier());
    assert_eq!(
        compute_fmv_post_filters(
            src == super::super::FmvPlaybackSource::VanillaPc,
            pb.film_grain_enabled,
            cfg.video.grain_intensity,
            pb.sharpen_level,
        ),
        (
            FMV_NATIVE_UPGRADE_GRAIN_MAX_INTENSITY,
            FmvSharpenLevel::Soft.strength()
        )
    );

    // Explicitly forcing VanillaPc overrides even Strong + grain ON to (0.0, 0.0).
    cfg.video.fmv_source = FmvCutsceneSource::VanillaPc;
    cfg.video.fmv_sharpen_level = FmvSharpenLevel::Strong;
    let pc_src = super::super::FmvPlaybackSource::from_config(cfg.video.fmv_source, true);
    pb.sync_from_config(&cfg, pc_src);
    assert_eq!(
        compute_fmv_post_filters(
            pc_src == super::super::FmvPlaybackSource::VanillaPc,
            pb.film_grain_enabled,
            cfg.video.grain_intensity,
            pb.sharpen_level,
        ),
        (0.0, 0.0)
    );
}

#[test]
fn resolve_fmv_subtitles_enabled_isolates_viewer_from_campaign_attract_credits() {
    // Inside `FmvCutsceneViewer`: theater HUD subtitle toggle (`viewer_enabled`) wins.
    assert!(resolve_fmv_subtitles_enabled(true, true, false));
    assert!(!resolve_fmv_subtitles_enabled(true, false, true));
    assert!(resolve_fmv_subtitles_enabled(true, true, true));
    assert!(!resolve_fmv_subtitles_enabled(true, false, false));

    // Outside `FmvCutsceneViewer` (Campaign, Title Attract, Credits): committed `playback_enabled`
    // wins and theater HUD toggles never bleed through.
    assert!(!resolve_fmv_subtitles_enabled(false, true, false));
    assert!(resolve_fmv_subtitles_enabled(false, false, true));
    assert!(resolve_fmv_subtitles_enabled(false, true, true));
    assert!(!resolve_fmv_subtitles_enabled(false, false, false));
}
