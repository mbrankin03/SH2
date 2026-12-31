//! Deterministic unit & retail-asset tests for `SH2-515` seamless indoor doorway streaming.

use std::f32::consts::{FRAC_PI_2, PI};

use crate::config::{AppConfig, EnhancedPreset};
use crate::fog::{evaluate_stage_fog_with_fixes, room_id_from_stage_code, RoomFogContext};
use crate::lighting::lookup_draw_env;
use crate::types::EventResultKind;

use super::*;

fn sample_portal() -> DoorPortalDescriptor {
    let trigger = [1000.0, 0.0, 2000.0];
    let yaw = 0.0;
    let width = 900.0;
    let height = 2100.0;
    DoorPortalDescriptor {
        source_stage_id: 6,
        source_room_id: "ap01".to_string(),
        dest_stage_id: 6,
        dest_room_id: "ap02".to_string(),
        trigger_anchor_mm: trigger,
        trigger_yaw_rad: yaw,
        dest_anchor_mm: [41_000.0, 0.0, 2000.0],
        dest_pos_mm: [41_000.0, 0.0, 2250.0],
        dest_yaw_rad: yaw,
        portal_width_mm: width,
        portal_height_mm: height,
        portal_quad_mm: build_door_portal_quad(trigger, yaw, width, height),
    }
}

#[test]
fn eligibility_enforces_every_mandatory_fallback_reason() {
    let portal = sample_portal();
    let base = SeamlessDoorQuery {
        toggle_enabled: true,
        low_ram_mode: false,
        source_stage_id: 6,
        source_room_id: "ap01",
        dest_stage_id: 6,
        dest_room_id: "ap02",
        result_kind: EventResultKind::Move,
        has_active_room_translation: false,
        portal_descriptor: Some(&portal),
    };

    assert!(matches!(
        classify_seamless_door(&base),
        SeamlessDoorEligibility::Eligible(_)
    ));

    // Toggle off
    assert_eq!(
        classify_seamless_door(&SeamlessDoorQuery {
            toggle_enabled: false,
            ..base
        }),
        SeamlessDoorEligibility::FallbackFade(SeamlessFallbackReason::ToggleDisabled)
    );

    // Handheld low-RAM mode
    assert_eq!(
        classify_seamless_door(&SeamlessDoorQuery {
            low_ram_mode: true,
            ..base
        }),
        SeamlessDoorEligibility::FallbackFade(SeamlessFallbackReason::LowRamMode)
    );

    // Outdoor stage (Town East stage 5)
    assert_eq!(
        classify_seamless_door(&SeamlessDoorQuery {
            source_stage_id: 5,
            source_room_id: "cb64",
            dest_stage_id: 5,
            dest_room_id: "cb65",
            ..base
        }),
        SeamlessDoorEligibility::FallbackFade(SeamlessFallbackReason::OutdoorStage)
    );

    // Cross-stage door
    assert_eq!(
        classify_seamless_door(&SeamlessDoorQuery {
            dest_stage_id: 7,
            ..base
        }),
        SeamlessDoorEligibility::FallbackFade(SeamlessFallbackReason::CrossStageTransition)
    );

    // MovePlusProgram (`rslt == 5`)
    assert_eq!(
        classify_seamless_door(&SeamlessDoorQuery {
            result_kind: EventResultKind::MovePlusProgram,
            ..base
        }),
        SeamlessDoorEligibility::FallbackFade(SeamlessFallbackReason::MovePlusProgram)
    );

    // Locked / Broken / Unlocked feedback doors (`rslt ∈ {7, 8, 9}`)
    for rslt in [
        EventResultKind::DoorLocked,
        EventResultKind::DoorBroken,
        EventResultKind::DoorUnlocked,
    ] {
        assert_eq!(
            classify_seamless_door(&SeamlessDoorQuery {
                result_kind: rslt,
                ..base
            }),
            SeamlessDoorEligibility::FallbackFade(SeamlessFallbackReason::LockedOrBrokenDoor),
            "rslt {rslt:?} must fall back"
        );
    }

    // Active FUN_0047d260 room translation override
    assert_eq!(
        classify_seamless_door(&SeamlessDoorQuery {
            has_active_room_translation: true,
            ..base
        }),
        SeamlessDoorEligibility::FallbackFade(SeamlessFallbackReason::SpecialScrollOrCompanionRoom)
    );

    // Every excluded companion/scroll room on source OR destination
    for excluded in [
        "ps66", "ps67", "ps68", "ps69", "ru73", "ru74", "ap104", "ap62", "ru13", "ru65", "PS67",
    ] {
        assert_eq!(
            classify_seamless_door(&SeamlessDoorQuery {
                source_room_id: excluded,
                ..base
            }),
            SeamlessDoorEligibility::FallbackFade(
                SeamlessFallbackReason::SpecialScrollOrCompanionRoom
            ),
            "source room {excluded} must fall back"
        );
        assert_eq!(
            classify_seamless_door(&SeamlessDoorQuery {
                dest_room_id: excluded,
                ..base
            }),
            SeamlessDoorEligibility::FallbackFade(
                SeamlessFallbackReason::SpecialScrollOrCompanionRoom
            ),
            "dest room {excluded} must fall back"
        );
    }

    // Missing portal opening
    assert_eq!(
        classify_seamless_door(&SeamlessDoorQuery {
            portal_descriptor: None,
            ..base
        }),
        SeamlessDoorEligibility::FallbackFade(SeamlessFallbackReason::MissingPortalOpening)
    );

    // Non-finite portal geometry
    let mut bad = portal.clone();
    bad.portal_width_mm = 0.0;
    assert_eq!(
        classify_seamless_door(&SeamlessDoorQuery {
            portal_descriptor: Some(&bad),
            ..base
        }),
        SeamlessDoorEligibility::FallbackFade(SeamlessFallbackReason::NonFiniteGeometry)
    );
    let mut nan_portal = portal.clone();
    nan_portal.trigger_anchor_mm[0] = f32::NAN;
    assert_eq!(
        classify_seamless_door(&SeamlessDoorQuery {
            portal_descriptor: Some(&nan_portal),
            ..base
        }),
        SeamlessDoorEligibility::FallbackFade(SeamlessFallbackReason::NonFiniteGeometry)
    );
}

#[test]
fn config_default_and_preset_overrides_keep_seamless_disabled() {
    let mut cfg = AppConfig::default();
    assert!(!cfg.video.seamless_door_streaming);

    cfg.video.seamless_door_streaming = true;
    assert_eq!(cfg.detect_enhanced_preset(), EnhancedPreset::Custom);

    cfg.apply_enhanced_preset(EnhancedPreset::Ps2Authentic);
    assert!(!cfg.video.seamless_door_streaming);
    assert_eq!(cfg.detect_enhanced_preset(), EnhancedPreset::Ps2Authentic);

    cfg.video.seamless_door_streaming = true;
    cfg.apply_enhanced_preset(EnhancedPreset::Sh2ee);
    assert!(!cfg.video.seamless_door_streaming);
    assert_eq!(cfg.detect_enhanced_preset(), EnhancedPreset::Sh2ee);

    cfg.video.seamless_door_streaming = true;
    cfg.apply_handheld_low_ram_profile();
    assert!(!cfg.video.seamless_door_streaming);
}

#[test]
fn portal_quad_matches_sh2_y_down_yaw_convention() {
    let q0 = build_door_portal_quad([100.0, 0.0, 200.0], 0.0, 1000.0, 2000.0);
    // yaw = 0 -> forward +Z, right +X, up -Y
    assert!((q0[0][0] - (-400.0)).abs() < 1e-3);
    assert!((q0[1][0] - 600.0).abs() < 1e-3);
    assert!((q0[0][2] - 200.0).abs() < 1e-3);
    assert!((q0[2][1] - (-2000.0)).abs() < 1e-3);

    let q90 = build_door_portal_quad([0.0, 0.0, 0.0], FRAC_PI_2, 1000.0, 2000.0);
    // yaw = +PI/2 -> forward +X, right -Z
    assert!((q90[0][2] - 500.0).abs() < 1e-3);
    assert!((q90[1][2] - (-500.0)).abs() < 1e-3);
    assert!(q90[0][0].abs() < 1e-3);

    let mut desc = sample_portal();
    desc.trigger_yaw_rad = 0.0;
    desc.dest_yaw_rad = FRAC_PI_2;
    let (_, _, yaw_delta) = desc.dest_to_source_alignment();
    assert!((yaw_delta - (-FRAC_PI_2)).abs() < 1e-5);

    desc.trigger_yaw_rad = PI;
    desc.dest_yaw_rad = 0.0;
    let (_, _, yaw_pi) = desc.dest_to_source_alignment();
    assert!((yaw_pi.abs() - PI).abs() < 1e-5);
}

#[test]
fn draw_env_and_fog_eval_interpolate_for_ap_hp_ru_without_fcl() {
    // Retail `ap`, `hp`, and `ru` have zero `.fcl` files; cross-fade operates on DrawEnvData +
    // evaluate_stage_fog_with_fixes.
    let ap_a = lookup_draw_env("AP", 7).expect("AP[7] courtyard");
    let ap_b = lookup_draw_env("AP", 30).expect("AP[30] Room 205");
    assert_eq!(lerp_draw_env_data(ap_a, ap_b, 0.0), *ap_a);
    assert_eq!(lerp_draw_env_data(ap_a, ap_b, 1.0), *ap_b);
    let mid_ap = lerp_draw_env_data(ap_a, ap_b, 0.5);
    assert!(
        (mid_ap.ambient[0] - 0.5 * (ap_a.ambient[0] + ap_b.ambient[0])).abs() < 1e-5,
        "ambient[0] must blend linearly at t=0.5"
    );
    assert!(
        (mid_ap.flashlight_range - 0.5 * (ap_a.flashlight_range + ap_b.flashlight_range)).abs()
            < 1e-4
    );

    let hp_a = lookup_draw_env("HP", 1).expect("HP default");
    let ru_b = lookup_draw_env("RU", 73).expect("RU[73] final boss rooftop");
    let mid_hr = lerp_draw_env_data(hp_a, ru_b, 0.5);
    assert!(
        (mid_hr.fog_far - 0.5 * (hp_a.fog_far + ru_b.fog_far)).abs() < 1e-3,
        "fog_far must blend smoothly across hp <-> ru without .fcl"
    );

    let fog_ap = evaluate_stage_fog_with_fixes(
        "ap07",
        &RoomFogContext {
            room_id: room_id_from_stage_code("ap07"),
            ..Default::default()
        },
        false,
    );
    let fog_ru = evaluate_stage_fog_with_fixes(
        "ru73",
        &RoomFogContext {
            room_id: room_id_from_stage_code("ru73"),
            camera_pos_y_mm: -20_000.0,
            ..Default::default()
        },
        false,
    );
    assert_eq!(lerp_room_fog_evaluation(&fog_ap, &fog_ru, 0.0), fog_ap);
    assert_eq!(lerp_room_fog_evaluation(&fog_ap, &fog_ru, 1.0), fog_ru);
    let mid_fog = lerp_room_fog_evaluation(&fog_ap, &fog_ru, 0.5);
    assert!(
        (mid_fog.fog_color[0] - 0.5 * (fog_ap.fog_color[0] + fog_ru.fog_color[0])).abs() < 1e-5
    );
    assert!((mid_fog.fog_far_mm - 0.5 * (fog_ap.fog_far_mm + fog_ru.fog_far_mm)).abs() < 1e-3);
}

#[test]
fn crossfade_state_progresses_and_terminates_cleanly() {
    let mut cf = SeamlessDoorCrossFadeState::new();
    assert!(!cf.is_active());
    assert_eq!(cf.tick(1.0 / 60.0), None);
    cf.start(0.5);
    assert!(cf.is_active());
    let t1 = cf.tick(0.25).expect("active at midpoint");
    assert!((t1 - 0.5).abs() < 1e-5);
    let t2 = cf.tick(0.30).expect("completes at 1.0");
    assert_eq!(t2, 1.0);
    assert!(!cf.is_active());
    assert_eq!(cf.tick(0.1), None);
}

#[test]
fn retail_ap_hp_rr_ps_ru_door_candidates_and_exclusions() {
    // Stage 6 (Wood Side 1F `ap06`), Stage 18 (Brookhaven 1F `hp01`), Stage 40 (Hotel 1F `rr25`).
    let mut total_intra_stage_moves = 0usize;
    for (stage_id, room_id) in [(6u16, "ap06"), (18u16, "hp01"), (40u16, "rr25")] {
        let cands = extract_event_door_candidates(stage_id, room_id);
        for c in &cands {
            assert!(c.trigger_anchor_mm.iter().all(|v| v.is_finite()));
            if c.result_kind == EventResultKind::Move && c.dest_stage_id == stage_id {
                total_intra_stage_moves += 1;
            }
            if matches!(
                c.result_kind,
                EventResultKind::DoorLocked
                    | EventResultKind::DoorBroken
                    | EventResultKind::DoorUnlocked
            ) {
                assert_eq!(
                    classify_seamless_warm_transition(&SeamlessWarmTransitionQuery {
                        toggle_enabled: true,
                        low_ram_mode: false,
                        source_stage_id: stage_id,
                        source_room_id: room_id,
                        dest_stage_id: c.dest_stage_id,
                        dest_room_id: c.dest_room_id.as_deref().unwrap_or(""),
                        result_kind: c.result_kind,
                        has_active_room_translation: false,
                        dest_preloaded: true,
                    }),
                    Err(SeamlessFallbackReason::LockedOrBrokenDoor)
                );
            }
        }
    }
    if crate::campaign::resolve_indoor_room_id(18, [0.0, 0.0, 0.0]).is_some()
        || !extract_event_door_candidates(18, "hp01").is_empty()
    {
        assert!(
            total_intra_stage_moves > 0,
            "expected retail ap01/hp01/rr01 to expose intra-stage Move doors"
        );
    }

    // Verify excluded companion/scroll rooms (`ps66..=ps69`, `ru73`/`ru74`) are never eligible.
    for (stage_id, room_id) in [(34u16, "ps66"), (48u16, "ru73")] {
        assert!(is_excluded_seamless_room(room_id));
        assert!(lookup_verified_door_portal(stage_id, room_id, "ps67").is_none());
        assert_eq!(
            classify_seamless_warm_transition(&SeamlessWarmTransitionQuery {
                toggle_enabled: true,
                low_ram_mode: false,
                source_stage_id: stage_id,
                source_room_id: room_id,
                dest_stage_id: stage_id,
                dest_room_id: "ps68",
                result_kind: EventResultKind::Move,
                has_active_room_translation: false,
                dest_preloaded: true,
            }),
            Err(SeamlessFallbackReason::SpecialScrollOrCompanionRoom)
        );
    }
}
