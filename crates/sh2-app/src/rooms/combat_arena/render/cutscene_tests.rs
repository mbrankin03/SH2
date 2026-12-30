//! Unit tests for `cutscene.rs` (`SH2-354`, `SH2-474`).

use super::helpers::{
    evaluate_closet_bonus_audio_action, should_reset_closet_bonus_audio_on_scrub,
    should_sync_piston_retraction_now, ClosetBonusAudioAction,
};
use super::should_mirror_demo_actor_to_sim_player;
use crate::rooms::sh2ee_glb_hooks::is_b_doo_glb_overlay_active;
use sh2_core::CS_APT_RPT_CLOSET_DEMO_NO;

#[test]
fn sh2_354_campaign_cutscenes_never_mirror_demo_actor_root_into_sim_player() {
    // Retail `SLUS_202.28` `DramaDemoInit` (`0x001b1130`) / `sh2pc.exe` Stage 7 `ev_prog[12]`
    // (`0x0059b130`): Campaign cutscenes leave gameplay James (`0x1fb7c80`) untouched unless
    // `CharaSetPos` (`post_pos: Some`) is explicitly invoked on exit.
    assert!(!should_mirror_demo_actor_to_sim_player(true));
    // Standalone Debug Cutscene Viewer (non-Campaign) still mirrors the demo actor pose.
    assert!(should_mirror_demo_actor_to_sim_player(false));
}

#[test]
fn sh2_474_closet_bonus_audio_action_enforces_vanilla_glb_oneshot_and_stop_gates() {
    // Vanilla mode never starts and immediately stops if previously playing.
    assert_eq!(
        evaluate_closet_bonus_audio_action(false, true, true, false),
        ClosetBonusAudioAction::None
    );
    assert_eq!(
        evaluate_closet_bonus_audio_action(false, true, true, true),
        ClosetBonusAudioAction::Stop
    );
    // SH2:EE without `b_doo.glb` never starts (`PlayWavSound.cpp:321..332`) and stops if playing.
    assert_eq!(
        evaluate_closet_bonus_audio_action(true, false, true, false),
        ClosetBonusAudioAction::None
    );
    assert_eq!(
        evaluate_closet_bonus_audio_action(true, false, true, true),
        ClosetBonusAudioAction::Stop
    );
    // All gates satisfied: starts once, then holds `None`.
    assert_eq!(
        evaluate_closet_bonus_audio_action(true, true, true, false),
        ClosetBonusAudioAction::Start
    );
    assert_eq!(
        evaluate_closet_bonus_audio_action(true, true, true, true),
        ClosetBonusAudioAction::None
    );
    // Scrubbing backward (`bonus_audio_triggered == false`) stops playback immediately.
    assert_eq!(
        evaluate_closet_bonus_audio_action(true, true, false, true),
        ClosetBonusAudioAction::Stop
    );
}

#[test]
fn sh2_474_scrub_reset_piston_same_tick_and_non_cutscene_b_doo_guard() {
    assert!(should_reset_closet_bonus_audio_on_scrub(
        CS_APT_RPT_CLOSET_DEMO_NO
    ));
    assert!(!should_reset_closet_bonus_audio_on_scrub(12));
    assert!(!should_reset_closet_bonus_audio_on_scrub(68));

    assert!(should_sync_piston_retraction_now(false, true, true));
    assert!(!should_sync_piston_retraction_now(true, true, true));
    assert!(!should_sync_piston_retraction_now(false, true, false));
    assert!(!should_sync_piston_retraction_now(false, false, true));

    // Non-cutscene Room 307 (`active_demo_no == None`) must never render `b_doo.glb` frozen at t=0.
    assert!(!is_b_doo_glb_overlay_active(true, true, None, true));
    assert!(!is_b_doo_glb_overlay_active(true, true, Some(19), true));
    assert!(!is_b_doo_glb_overlay_active(
        false,
        true,
        Some(CS_APT_RPT_CLOSET_DEMO_NO),
        true
    ));
    assert!(!is_b_doo_glb_overlay_active(
        true,
        false,
        Some(CS_APT_RPT_CLOSET_DEMO_NO),
        true
    ));
    assert!(!is_b_doo_glb_overlay_active(
        true,
        true,
        Some(CS_APT_RPT_CLOSET_DEMO_NO),
        false
    ));
    assert!(is_b_doo_glb_overlay_active(
        true,
        true,
        Some(CS_APT_RPT_CLOSET_DEMO_NO),
        true
    ));
}
