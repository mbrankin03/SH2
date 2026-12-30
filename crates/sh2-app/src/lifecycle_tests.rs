use super::*;

#[test]
fn initial_resume_bootstraps_and_duplicate_resume_is_noop() {
    let mut ctrl = SurfaceLifecycleController::new();
    assert_eq!(ctrl.state(), SurfaceLifecycleState::Uninitialized);
    assert!(!ctrl.should_render());
    assert!(!ctrl.should_request_redraw());

    assert_eq!(ctrl.on_resumed(), LifecycleAction::BootstrapApp);
    assert_eq!(ctrl.state(), SurfaceLifecycleState::Active);
    assert_eq!(ctrl.resume_count(), 1);
    assert_eq!(ctrl.suspend_count(), 0);
    assert!(ctrl.should_render());
    assert!(ctrl.should_request_redraw());

    // Desktop/Android duplicate resumed while already active must not re-bootstrap.
    assert_eq!(ctrl.on_resumed(), LifecycleAction::NoOp);
    assert_eq!(ctrl.state(), SurfaceLifecycleState::Active);
    assert_eq!(ctrl.resume_count(), 1);
}

#[test]
fn suspend_before_bootstrap_is_noop() {
    let mut ctrl = SurfaceLifecycleController::new();
    assert_eq!(ctrl.on_suspended(), LifecycleAction::NoOp);
    assert_eq!(ctrl.state(), SurfaceLifecycleState::Uninitialized);
    assert_eq!(ctrl.suspend_count(), 0);
}

#[test]
fn suspend_drops_surface_and_resume_recreates_without_rebootstrap() {
    let mut ctrl = SurfaceLifecycleController::new();
    assert_eq!(ctrl.on_resumed(), LifecycleAction::BootstrapApp);

    // Backgrounding drops surface and pauses rendering/redraw requests.
    assert_eq!(ctrl.on_suspended(), LifecycleAction::DropSurface);
    assert_eq!(ctrl.state(), SurfaceLifecycleState::Suspended);
    assert_eq!(ctrl.suspend_count(), 1);
    assert!(!ctrl.should_render());
    assert!(!ctrl.should_request_redraw());

    // Duplicate suspend is a no-op.
    assert_eq!(ctrl.on_suspended(), LifecycleAction::NoOp);
    assert_eq!(ctrl.suspend_count(), 1);

    // Foregrounding recreates surface without re-running bootstrap.
    assert_eq!(ctrl.on_resumed(), LifecycleAction::RecreateSurface);
    assert_eq!(ctrl.state(), SurfaceLifecycleState::Active);
    assert_eq!(ctrl.resume_count(), 2);
    assert!(ctrl.should_render());
    assert!(ctrl.should_request_redraw());
}

#[test]
fn repeated_suspend_resume_cycles_preserve_counters() {
    let mut ctrl = SurfaceLifecycleController::new();
    assert_eq!(ctrl.on_resumed(), LifecycleAction::BootstrapApp);
    for cycle in 1..=5 {
        assert_eq!(ctrl.on_suspended(), LifecycleAction::DropSurface);
        assert_eq!(ctrl.suspend_count(), cycle);
        assert_eq!(ctrl.on_resumed(), LifecycleAction::RecreateSurface);
        assert_eq!(ctrl.resume_count(), cycle + 1);
    }
    assert!(ctrl.should_render());
}

#[test]
fn suspend_audio_normal_gameplay_unpauses_all_active_streams_on_resume() {
    let mut tracker = SuspendAudioTracker::new();
    assert!(!tracker.is_suspended());
    let snap = SuspendAudioSnapshot {
        master_volume: 0.85,
        bgm_already_paused: false,
        radio_already_paused: false,
        spatial_se_already_paused: false,
        voice_was_playing: true,
        fmv_active: false,
        fmv_playback_already_paused: false,
        fmv_audio_already_paused: false,
    };
    assert!(tracker.on_suspended(snap));
    assert!(tracker.is_suspended());

    let plan = tracker
        .on_resumed()
        .expect("resume after suspend must return a restore plan");
    assert!(!tracker.is_suspended());
    assert_eq!(
        plan,
        SuspendAudioResumePlan {
            master_volume: 0.85,
            unpause_bgm: true,
            unpause_radio: true,
            unpause_spatial_se: true,
            resume_voice: true,
            unpause_fmv_playback: false,
            restore_fmv_audio_paused: None,
        }
    );
}

#[test]
fn suspend_audio_user_paused_stays_paused_on_resume() {
    let mut tracker = SuspendAudioTracker::new();
    let snap = SuspendAudioSnapshot {
        master_volume: 0.75,
        bgm_already_paused: true,
        radio_already_paused: true,
        spatial_se_already_paused: true,
        voice_was_playing: false,
        fmv_active: false,
        fmv_playback_already_paused: false,
        fmv_audio_already_paused: false,
    };
    assert!(tracker.on_suspended(snap));

    let plan = tracker.on_resumed().expect("expected restore plan");
    assert_eq!(
        plan,
        SuspendAudioResumePlan {
            master_volume: 0.75,
            unpause_bgm: false,
            unpause_radio: false,
            unpause_spatial_se: false,
            resume_voice: false,
            unpause_fmv_playback: false,
            restore_fmv_audio_paused: None,
        }
    );
}

#[test]
fn suspend_audio_active_fmv_playing_and_user_paused_restore_correctly() {
    let mut tracker = SuspendAudioTracker::new();
    // Playing FMV -> suspend -> resume unpauses FMV playback & FMV audio.
    assert!(tracker.on_suspended(SuspendAudioSnapshot {
        master_volume: 1.0,
        bgm_already_paused: false,
        radio_already_paused: true,
        spatial_se_already_paused: true,
        voice_was_playing: false,
        fmv_active: true,
        fmv_playback_already_paused: false,
        fmv_audio_already_paused: false,
    }));
    let playing_plan = tracker.on_resumed().expect("expected playing FMV plan");
    assert!(playing_plan.unpause_fmv_playback);
    assert_eq!(playing_plan.restore_fmv_audio_paused, Some(false));

    // User-paused FMV (fmv_playback.is_paused == true) -> suspend -> resume keeps both paused.
    assert!(tracker.on_suspended(SuspendAudioSnapshot {
        master_volume: 1.0,
        bgm_already_paused: false,
        radio_already_paused: true,
        spatial_se_already_paused: true,
        voice_was_playing: false,
        fmv_active: true,
        fmv_playback_already_paused: true,
        fmv_audio_already_paused: true,
    }));
    let paused_plan = tracker.on_resumed().expect("expected paused FMV plan");
    assert!(!paused_plan.unpause_fmv_playback);
    assert_eq!(paused_plan.restore_fmv_audio_paused, Some(true));
}

#[test]
fn suspend_audio_modal_paused_fmv_restores_playback_flag_while_keeping_audio_paused() {
    let mut tracker = SuspendAudioTracker::new();
    // Active campaign FMV paused ONLY by Pause menu (`fmv_playback.is_paused == false`,
    // `pause_menu.is_open == true` -> `fmv_audio_already_paused == true`).
    assert!(tracker.on_suspended(SuspendAudioSnapshot {
        master_volume: 0.8,
        bgm_already_paused: true,
        radio_already_paused: true,
        spatial_se_already_paused: true,
        voice_was_playing: false,
        fmv_active: true,
        fmv_playback_already_paused: false,
        fmv_audio_already_paused: true,
    }));

    let plan = tracker
        .on_resumed()
        .expect("expected modal-paused FMV plan");
    // `fmv_playback.is_paused` must be cleared back to `false` so dismissing the Pause menu
    // resumes the FMV, while FMV audio remains paused until the Pause menu actually closes.
    assert!(plan.unpause_fmv_playback);
    assert_eq!(plan.restore_fmv_audio_paused, Some(true));
    assert!(!plan.unpause_bgm);
    assert!(!plan.unpause_radio);
    assert!(!plan.unpause_spatial_se);
}

#[test]
fn suspend_audio_double_suspend_is_idempotent_and_preserves_original_state() {
    let mut tracker = SuspendAudioTracker::new();
    let initial = SuspendAudioSnapshot {
        master_volume: 0.9,
        bgm_already_paused: false,
        radio_already_paused: false,
        spatial_se_already_paused: false,
        voice_was_playing: true,
        fmv_active: true,
        fmv_playback_already_paused: false,
        fmv_audio_already_paused: false,
    };
    assert!(tracker.on_suspended(initial));

    // Second suspend sees everything already paused by the first suspend; must not overwrite!
    let second = SuspendAudioSnapshot {
        master_volume: 0.0,
        bgm_already_paused: true,
        radio_already_paused: true,
        spatial_se_already_paused: true,
        voice_was_playing: false,
        fmv_active: true,
        fmv_playback_already_paused: true,
        fmv_audio_already_paused: true,
    };
    assert!(!tracker.on_suspended(second));

    let plan = tracker.on_resumed().expect("expected original plan");
    assert_eq!(plan.master_volume, 0.9);
    assert!(plan.unpause_bgm);
    assert!(plan.unpause_radio);
    assert!(plan.unpause_spatial_se);
    assert!(plan.resume_voice);
    assert!(plan.unpause_fmv_playback);
    assert_eq!(plan.restore_fmv_audio_paused, Some(false));

    // Duplicate resume without another suspend is a no-op.
    assert_eq!(tracker.on_resumed(), None);
}
