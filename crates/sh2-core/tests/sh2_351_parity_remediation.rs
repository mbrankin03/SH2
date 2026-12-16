//! Deterministic golden-vector tests for SH2-351 MEDIUM parity remediations (`sh2-core`).
//!
//! Covers Findings 1, 2, 3, and 4:
//! - Finding 1: `AudioOptions::enable_double_footstep_fix` gating & `PlayerCheckSoundLower`
//!   (`SLUS_202.28` `0x002843f0:254-272`) Great Knife (`3`/`14`) and Turn (`6`/`13`) heel-strikes.
//! - Finding 2: `GrappleAnchor::try_for_species` (`SLUS_202.28` `PlayerCheckHuggingAttack`
//!   `0x00110070` / `hugging_pos[5]` `0x0034c200`) returning `Some` only for the 4 authentic
//!   grappling species and zero-offset for non-grappling species.
//! - Finding 3: Reconciled non-skinned weapon/stomp fallback offsets (`hhh_jms.mdl` bone 3
//!   `-693.52` from `shGetJamesLightPos_Calc_Chest` `0x0010f0f0`, forward `200.0` from
//!   `PlayerSetColumn_SetTarget` `0x00107d40`).
//! - Finding 4: `ClassicPs2Stencil` shadow opacity (`0x50 / 0x80 = 0.625` from `SLUS_202.28`
//!   `Get_NowRoomShadowColor` `0x00250ee0` & `shdw_Composite_Shadow` `0x001761e0`).

use glam::Vec3;
use sh2_core::collision::character::{JAMES_MOVE_RADIUS, PLAYER_BASE_FORWARD_OFFSET};
use sh2_core::combat::{
    james_weapon_end_ray, james_weapon_start_ray, BestiaryId, GrappleAnchor, PlayerCombatBonePose,
    WeaponGrip, FALLBACK_WEAPON_CHEST_Y_OFFSET_MM, FALLBACK_WEAPON_FORWARD_OFFSET_MM,
    PS2_HUGGING_POS,
};
use sh2_core::config::{AppConfig, EnhancedPreset, ShadowQualityMode};
use sh2_core::lighting::fixes::{
    ShadowChapter, ShadowFadeController, PS2_DEFAULT_SHADOW_ALPHA_GS, PS2_DEFAULT_SHADOW_OPACITY,
    SH2EE_DEFAULT_SHADOW_OPACITY_U8,
};
use sh2_core::locomotion::{
    LocomotionInput, LocomotionState, PlayerLocomotionController, HEEL_STRIKE_FRAMES_GREAT_KNIFE,
    HEEL_STRIKE_FRAMES_STANDARD, HEEL_STRIKE_FRAMES_TURN,
};
use sh2_core::timing::FlashlightSweepState;

#[test]
fn finding1_double_footstep_fix_option_gating_and_presets() {
    // Vanilla default: OFF (strict 1:1 PS2 `PlayerCheckSoundLower` 0x002843f0).
    let default_cfg = AppConfig::default();
    assert!(!default_cfg.audio.enable_double_footstep_fix);

    // Ps2Authentic preset keeps it OFF; Sh2ee & NativeUpgrade enable it.
    let mut cfg = AppConfig::default();
    cfg.apply_enhanced_preset(EnhancedPreset::Sh2ee);
    assert!(cfg.audio.enable_double_footstep_fix);
    assert!(cfg.sh2ee_effectively_enabled(true));

    // SH2:EE install gate clamps it OFF when `sh2e/` is not installed.
    cfg.enforce_sh2ee_install_gate(false);
    assert!(!cfg.audio.enable_double_footstep_fix);

    cfg.apply_enhanced_preset(EnhancedPreset::NativeEnhanced);
    assert!(cfg.audio.enable_double_footstep_fix);

    cfg.apply_enhanced_preset(EnhancedPreset::Ps2Authentic);
    assert!(!cfg.audio.enable_double_footstep_fix);
}

#[test]
fn finding1_heel_strike_frames_great_knife_and_turn_in_place() {
    // Golden constants from `SLUS_202.28` `Chacter/m3_play_efect.c` `PlayerCheckSoundLower` (`0x002843f0:254-272`).
    assert_eq!(HEEL_STRIKE_FRAMES_STANDARD, [5.0, 17.0]);
    assert_eq!(HEEL_STRIKE_FRAMES_GREAT_KNIFE, [3.0, 14.0]);
    assert_eq!(HEEL_STRIKE_FRAMES_TURN, [6.0, 13.0]);

    let dt = 1.0 / 60.0;

    // 1. TurnLeft in-place triggers footsteps at frames 6 and 13 (`20.625` fps -> ~0.29s and ~0.63s).
    let mut turn_ctrl = PlayerLocomotionController::new();
    let mut yaw = 0.0f32;
    let turn_input = LocomotionInput {
        stick_x: -1.0,
        is_digital_input: true,
        ..Default::default()
    };
    let mut turn_steps = Vec::new();
    for tick in 0..80 {
        let out = turn_ctrl.update(&turn_input, &mut yaw, dt, true);
        if tick > 0 {
            assert_eq!(out.state, LocomotionState::TurnLeft);
        }
        if out.footstep_triggered {
            turn_steps.push((tick, out.footstep_volume));
        }
    }
    assert!(
        turn_steps.len() >= 2,
        "TurnLeft must trigger heel-strike footsteps at frames 6 & 13 (got {turn_steps:?})"
    );
    assert!((turn_steps[0].1 - 0.5).abs() < 1e-6);

    // 2. Great Knife forward walk triggers first heel-strike earlier (frame 3/24) than standard (frame 5/24).
    let mut std_ctrl = PlayerLocomotionController::new();
    let mut gk_ctrl = PlayerLocomotionController::new();
    let mut yaw_std = 0.0f32;
    let mut yaw_gk = 0.0f32;
    let std_in = LocomotionInput {
        stick_y: 1.0,
        is_digital_input: true,
        is_great_knife: false,
        ..Default::default()
    };
    let gk_in = LocomotionInput {
        stick_y: 1.0,
        is_digital_input: true,
        is_great_knife: true,
        ..Default::default()
    };
    let mut first_std_tick = None;
    let mut first_gk_tick = None;
    for tick in 0..60 {
        if first_std_tick.is_none()
            && std_ctrl
                .update(&std_in, &mut yaw_std, dt, true)
                .footstep_triggered
        {
            first_std_tick = Some(tick);
        }
        if first_gk_tick.is_none()
            && gk_ctrl
                .update(&gk_in, &mut yaw_gk, dt, true)
                .footstep_triggered
        {
            first_gk_tick = Some(tick);
        }
    }
    let t_std = first_std_tick.expect("standard walk must trigger footstep");
    let t_gk = first_gk_tick.expect("Great Knife walk must trigger footstep");
    assert!(
        t_gk < t_std,
        "Great Knife frame-3 heel strike ({t_gk}) must precede standard frame-5 ({t_std})"
    );
}

#[test]
fn finding1_double_footstep_fix_throttles_rapid_steps_only_when_enabled() {
    // 1. `PlayerLocomotionController`: trigger a footstep, briefly drop to Stand (resetting
    //    `footstep_phase = 0.0`), then re-enter Great Knife Walk (frame 3/24 ≈ 0.14 s < 0.20 s).
    //    When `enable_double_footstep_fix == false` (Vanilla PS2), BOTH footsteps fire.
    //    When `enable_double_footstep_fix == true` (SH2:EE), the second rapid step is throttled.
    let run_rapid_sequence = |enable_fix: bool| -> usize {
        let mut ctrl = PlayerLocomotionController::new();
        ctrl.enable_double_footstep_fix = enable_fix;
        let mut yaw = 0.0f32;
        let dt = 1.0 / 60.0;
        let gk_walk = LocomotionInput {
            stick_y: 1.0,
            is_digital_input: true,
            is_great_knife: true,
            // `GREAT_KNIFE_WALK_SPEEDS[8] = 1.425 m/s` -> `effective_anim_fps ≈ 20.0 fps`
            // -> frame `3/24` heel-strike occurs at `3 / 20.0 = 0.150 s` (9 ticks < 0.20 s cooldown).
            anim_frame: 8,
            ..Default::default()
        };
        let stand = LocomotionInput::default();

        let mut steps = 0usize;
        // Walk until first heel-strike fires.
        for _ in 0..30 {
            if ctrl.update(&gk_walk, &mut yaw, dt, true).footstep_triggered {
                steps += 1;
                break;
            }
        }
        assert_eq!(steps, 1, "first heel-strike must fire");

        // 1 tick in Stand resets `footstep_phase = 0.0` (simulating rapid Stand/Walk re-entry).
        ctrl.update(&stand, &mut yaw, dt, true);

        // Immediately resume Great Knife walk for 10 ticks (~0.167 s < 0.20 s cooldown), enough
        // to cross frame 3/24 (`~0.14 s`) while still inside `MIN_FOOTSTEP_INTERVAL_SECS`.
        for _ in 0..10 {
            if ctrl.update(&gk_walk, &mut yaw, dt, true).footstep_triggered {
                steps += 1;
            }
        }
        steps
    };

    assert_eq!(
        run_rapid_sequence(false),
        2,
        "Vanilla PS2 (`enable_double_footstep_fix == false`) must allow rapid re-entry footstep"
    );
    assert_eq!(
        run_rapid_sequence(true),
        1,
        "SH2:EE (`enable_double_footstep_fix == true`) must throttle second step within 0.20 s"
    );
}

#[test]
fn finding2_grapple_anchors_match_ps2_hugging_pos_and_reject_non_grapplers() {
    // Only the 4 authentic `PlayerCheckHuggingAttack` (`0x00110070`) species return `Some`.
    let ph = GrappleAnchor::try_for_species(BestiaryId::PyramidHead).unwrap();
    assert_eq!(ph.forward_dist, PS2_HUGGING_POS[1][2]);
    assert_eq!(ph.lateral_dist, PS2_HUGGING_POS[1][0]);

    let ad = GrappleAnchor::try_for_species(BestiaryId::AbstractDaddy).unwrap();
    assert_eq!(ad.forward_dist, PS2_HUGGING_POS[2][2]);

    let fl = GrappleAnchor::try_for_species(BestiaryId::FleshLips).unwrap();
    assert_eq!(fl.forward_dist, PS2_HUGGING_POS[0][2]);
    assert_eq!(fl.vertical_offset, -PS2_HUGGING_POS[0][1]);

    let mary = GrappleAnchor::try_for_species(BestiaryId::MaryBoss).unwrap();
    assert_eq!(mary.forward_dist, PS2_HUGGING_POS[4][2]);
    assert_eq!(mary.vertical_offset, -PS2_HUGGING_POS[4][1]);

    // Non-grappling species have no Type-6 hug attacks in `SLUS_202.28` / `sh2pc.exe`.
    for non_grappler in [
        BestiaryId::LyingFigure,
        BestiaryId::Mannequin,
        BestiaryId::BubbleHeadNurse,
        BestiaryId::Mandarin,
        BestiaryId::Creeper,
    ] {
        assert!(
            GrappleAnchor::try_for_species(non_grappler).is_none(),
            "{non_grappler:?} must not report a Type-6 grapple anchor"
        );
        let fallback = GrappleAnchor::for_species(non_grappler);
        assert_eq!(fallback.forward_dist, 0.0);
        assert_eq!(fallback.lateral_dist, 0.0);
    }
    assert_eq!(GrappleAnchor::default_fallback().forward_dist, 0.0);
}

#[test]
fn finding3_weapon_fallback_offsets_single_verified_source_of_truth() {
    assert_eq!(
        FALLBACK_WEAPON_CHEST_Y_OFFSET_MM,
        FlashlightSweepState::CHEST_HEIGHT_OFFSET
    );
    assert_eq!(FALLBACK_WEAPON_CHEST_Y_OFFSET_MM, -693.52);
    assert_eq!(
        FALLBACK_WEAPON_FORWARD_OFFSET_MM,
        JAMES_MOVE_RADIUS + PLAYER_BASE_FORWARD_OFFSET
    );
    assert_eq!(FALLBACK_WEAPON_FORWARD_OFFSET_MM, 200.0);

    let pose = PlayerCombatBonePose::default();
    let player_pos = Vec3::new(100.0, -50.0, 200.0);
    let aim_dir = Vec3::Z;
    let (start_origin, start_dir) = james_weapon_start_ray(&pose, player_pos, aim_dir);
    let (end_origin, end_dir) =
        james_weapon_end_ray(WeaponGrip::Handgun, &pose, player_pos, aim_dir, false);

    assert_eq!(start_origin, end_origin);
    assert_eq!(start_dir, end_dir);
    assert_eq!(
        start_origin,
        Vec3::new(
            100.0,
            -50.0 + FALLBACK_WEAPON_CHEST_Y_OFFSET_MM,
            200.0 + FALLBACK_WEAPON_FORWARD_OFFSET_MM
        )
    );
}

#[test]
fn finding4_classic_ps2_stencil_shadow_opacity_is_exact_gs_0x50_over_0x80() {
    assert_eq!(PS2_DEFAULT_SHADOW_ALPHA_GS, 0x50);
    assert!((PS2_DEFAULT_SHADOW_OPACITY - 0.625).abs() < 1e-6);

    let ctrl = ShadowFadeController::default();
    let ps2_opacity = ctrl.effective_opacity(
        ShadowQualityMode::ClassicPs2Stencil,
        ShadowChapter::MainScenario,
        0x00,
    );
    assert!(
        (ps2_opacity - 0.625).abs() < 1e-6,
        "ClassicPs2Stencil must use PS2 GS 0x50/0x80 = 0.625, got {ps2_opacity}"
    );

    let sh2ee_opacity = ctrl.effective_opacity(
        ShadowQualityMode::EnhancedEditionSoft,
        ShadowChapter::MainScenario,
        0x00,
    );
    assert!(
        (sh2ee_opacity - f32::from(SH2EE_DEFAULT_SHADOW_OPACITY_U8) / 255.0).abs() < 1e-6,
        "EnhancedEditionSoft must keep SH2:EE 170/255, got {sh2ee_opacity}"
    );
}
