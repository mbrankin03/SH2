//! Unit tests for SH2:EE lighting & shadow parity fixes (`lighting/fixes`).

use super::*;
use crate::config::{LightingProfile, ShadowQualityMode};
use crate::lighting::draw_env::lookup_draw_env;

#[test]
fn ps2_authentic_leaves_draw_env_unmodified() {
    let ps = lookup_draw_env("PS", 0).expect("PS");
    let unchanged = apply_draw_env_fixes(ps, "ps189", LightingProfile::Ps2Authentic);
    assert_eq!(unchanged.vertex_ambient, ps.vertex_ambient);
    assert_eq!(unchanged.flashlight_range, ps.flashlight_range);
}

#[test]
fn sh2ee_fixes_patch_catacombs_and_flashlight_range() {
    let ps = lookup_draw_env("PS", 0).expect("PS");
    let small = apply_draw_env_fixes(ps, "ps189", LightingProfile::EnhancedEdition);
    assert_eq!(small.vertex_ambient, [2.5, 2.0, 2.0]);
    assert_eq!(small.flashlight_range, 8500.0);

    let large = apply_draw_env_fixes(ps, "ps193", LightingProfile::EnhancedEdition);
    assert_eq!(large.vertex_ambient, [3.15, 2.8, 2.8]);
    assert_eq!(large.directional_lights[0].color, [0.0, -0.1, -0.1]);
}

#[test]
fn movable_object_room_brightness_overrides_match_lighting_transition_cpp() {
    // 1. Blue Creek Apt Room 203 (`ap64`, `0x007f7bf0`): `[6.0, 6.0, 6.0]` -> `[1.0, 1.0, 1.0]`
    let ap64_raw = lookup_draw_env("AP", 64).expect("AP room 64");
    let ap64_ps2 = apply_draw_env_fixes(ap64_raw, "ap64", LightingProfile::Ps2Authentic);
    assert_eq!(
        ap64_ps2.point_lights[0].color,
        ap64_raw.point_lights[0].color
    );
    let ap64_ee = apply_draw_env_fixes(ap64_raw, "ap64", LightingProfile::EnhancedEdition);
    assert_eq!(ap64_ee.point_lights[0].color, [1.0, 1.0, 1.0]);
    if let Some(bg) = ap64_ee.bg_spotlight {
        assert_eq!(bg.color, [1.0, 1.0, 1.0]);
    }

    // 2. Baldwin Mansion 2F Hallway (`mn13`/`ma13`, `0x00801120`): `[3.0, 3.0, 3.0]` -> `[1.0, 1.0, 1.0]`
    let mut mn13 = *ap64_raw;
    mn13.stage_id = 16;
    mn13.room_no = 13;
    mn13.point_lights[0].color = [3.0, 3.0, 3.0];
    let mn13_ps2 = apply_draw_env_fixes(&mn13, "mn13", LightingProfile::Ps2Authentic);
    assert_eq!(mn13_ps2.point_lights[0].color, [3.0, 3.0, 3.0]);
    let mn13_ee = apply_draw_env_fixes(&mn13, "mn13", LightingProfile::EnhancedEdition);
    assert_eq!(mn13_ee.point_lights[0].color, [1.0, 1.0, 1.0]);

    // 3. Normal Hotel Kitchen (`rr05`, `0x007fc1b0`): `[2.0, 2.0, 2.0]` -> `[0.8, 0.8, 0.8]`
    let rr05_raw = lookup_draw_env("RR", 5).expect("RR room 5");
    let rr05_ps2 = apply_draw_env_fixes(rr05_raw, "rr05", LightingProfile::Ps2Authentic);
    assert_eq!(
        rr05_ps2.point_lights[0].color,
        rr05_raw.point_lights[0].color
    );
    let rr05_ee = apply_draw_env_fixes(rr05_raw, "rr05", LightingProfile::EnhancedEdition);
    assert_eq!(rr05_ee.point_lights[0].color, [0.8, 0.8, 0.8]);

    // 4. Hotel Room 202/204 (`rr83`, `0x007fe2a0`): `[1.4, 1.4, 1.4]` -> `[1.0, 1.0, 1.0]`,
    //    `near_dist/far_dist` `[500.0, 1500.0]` -> `[500.0, 500.0]`
    let rr83_raw = lookup_draw_env("RR", 83).expect("RR room 83");
    let rr83_ps2 = apply_draw_env_fixes(rr83_raw, "rr83", LightingProfile::Ps2Authentic);
    assert_eq!(
        rr83_ps2.point_lights[0].far_dist,
        rr83_raw.point_lights[0].far_dist
    );
    let rr83_ee = apply_draw_env_fixes(rr83_raw, "rr83", LightingProfile::EnhancedEdition);
    assert_eq!(rr83_ee.point_lights[0].color, [1.0, 1.0, 1.0]);
    assert_eq!(rr83_ee.point_lights[0].near_dist, 500.0);
    assert_eq!(rr83_ee.point_lights[0].far_dist, 500.0);
    if let Some(bg) = rr83_ee.bg_spotlight {
        assert_eq!(bg.color, [1.0, 1.0, 1.0]);
        assert_eq!(bg.near_dist, 500.0);
        assert_eq!(bg.far_dist, 500.0);
    }
}

#[test]
fn disable_shadow_cutscene_uses_exact_patches_h_cutscene_ids() {
    // All 6 unconditional cutscenes (`DisableShadowCutscene.cpp:44`)
    for cs in [0x03, 0x18, 0x2E, 0x33, 0x5C, 0x61] {
        assert!(
            should_disable_cutscene_shadows(cs, 0.0),
            "expected shadows disabled for cutscene {cs:#x}"
        );
    }
    // Conditional camera-X cutscenes (`DisableShadowCutscene.cpp:45`)
    assert!(should_disable_cutscene_shadows(0x0E, -20_133.998));
    assert!(!should_disable_cutscene_shadows(0x0E, 0.0));
    assert!(should_disable_cutscene_shadows(0x54, -19_808.115));
    assert!(!should_disable_cutscene_shadows(0x54, 0.0));

    // Previously wrong IDs must NOT match
    for wrong in [0x05, 0x10, 0x16, 0x26, 0x2B, 0x50, 0x5D, 0x5F] {
        assert!(
            !should_disable_cutscene_shadows(wrong, -20_133.998),
            "legacy wrong cutscene ID {wrong:#x} must not disable shadows"
        );
    }
}

#[test]
fn shadow_fade_controller_ramps_over_33_frames_at_30hz() {
    let mut ctrl = ShadowFadeController::default();
    ctrl.update(true, 0.0);
    assert_eq!(ctrl.phase, ShadowFadePhase::FadingIn);
    assert_eq!(ctrl.intensity, 0.0);

    for _ in 0..33 {
        ctrl.update(true, 1.0 / 30.0);
    }
    assert_eq!(ctrl.phase, ShadowFadePhase::Steady);
    assert!((ctrl.intensity - 1.0).abs() < 1e-4);
}

#[test]
fn enemy_reveal_and_halogen_room_checks() {
    assert!(is_halogen_fullbright_room("ap26"));
    assert!(is_halogen_fullbright_room("rr49"));
    assert!(!is_halogen_fullbright_room("er01"));

    assert_eq!(
        evaluate_enemy_reveal_lighting(
            Some(6),
            500.0,
            "cc01",
            true,
            LightingProfile::EnhancedEdition
        ),
        0.065
    );
    assert_eq!(
        evaluate_enemy_reveal_lighting(
            Some(6),
            706.0,
            "cc01",
            true,
            LightingProfile::EnhancedEdition
        ),
        0.7
    );
}

#[test]
fn lighting_transition_cemetery_and_attic_fixes_respect_profile() {
    // LightingTransition.cpp: Point (2) for James in all 6 Blue Creek/Hotel rooms, Spot (3) for others/vanilla
    for room in [0x27, 0xA0, 0xAB, 0xB1, 0xB2, 0xB4] {
        assert_eq!(
            lighting_transition_mode(room, true, LightingProfile::Ps2Authentic),
            SpotLightTransitionMode::Spot
        );
        assert_eq!(
            lighting_transition_mode(room, true, LightingProfile::EnhancedEdition),
            SpotLightTransitionMode::Point
        );
        assert_eq!(
            lighting_transition_mode(room, false, LightingProfile::EnhancedEdition),
            SpotLightTransitionMode::Spot
        );
    }
    // Baldwin Mansion 2F Hallway (`R_MAN_S_HALL_2F = 0xD0`): Point for all objects in Enhanced
    assert_eq!(
        lighting_transition_mode(0xD0, false, LightingProfile::EnhancedEdition),
        SpotLightTransitionMode::Point
    );
    assert_eq!(
        lighting_transition_mode(0xD0, true, LightingProfile::Ps2Authentic),
        SpotLightTransitionMode::Spot
    );

    assert!(should_disable_cutscene_flashlight(
        0x19,
        LightingProfile::EnhancedEdition
    ));
    assert!(should_disable_cutscene_flashlight(
        0x5C,
        LightingProfile::EnhancedEdition
    ));
    assert!(!should_disable_cutscene_flashlight(
        0x5D,
        LightingProfile::EnhancedEdition
    ));
    assert!(!should_disable_cutscene_flashlight(
        0x19,
        LightingProfile::Ps2Authentic
    ));

    // LightingPatch.cpp: CemeteryLightingASM (`ca14` remaps to `CA_DrawEnvData[1]` in Enhanced)
    assert_eq!(
        cemetery_lighting_id(0x0001_000E, LightingProfile::EnhancedEdition),
        0x0001_000D
    );
    assert_eq!(
        cemetery_lighting_id(0x0001_000E, LightingProfile::Ps2Authentic),
        0x0001_000E
    );
    let ca14_raw = lookup_draw_env("CA", 14).expect("CA room 14");
    let ca14_ps2 = apply_draw_env_fixes(ca14_raw, "ca14", LightingProfile::Ps2Authentic);
    assert_eq!(ca14_ps2.room_no, 14);
    assert!((ca14_ps2.ambient[0] - 0.9).abs() < 1e-4);
    let ca14_ee = apply_draw_env_fixes(ca14_raw, "ca14", LightingProfile::EnhancedEdition);
    assert_eq!(ca14_ee.room_no, 0xFFFF);
    assert!((ca14_ee.ambient[0] - 0.65).abs() < 1e-4);
    assert_eq!(ca14_ee.fog_far, 0.0);

    // AtticShadowFixes.cpp: R_MAN_ATTIC = 0xC7
    assert_eq!(bfaw_attic_shadow_cutoff_y_gated(0xC7, -1450.0, true), -10.0);
    assert_eq!(bfaw_attic_shadow_cutoff_y_gated(0xC7, -1450.0, false), 10.0);
}

#[test]
fn resolve_room_shadow_opacity_honors_ps2_draw_env_shadow_color_and_sh2ee_overrides() {
    let ps85 = lookup_draw_env("PS", 85).expect("PS room 85");
    assert_eq!(ps85.shadow_color, 35);
    let expected_ps85 = 35.0 / PS2_GS_ALPHA_UNIT;
    // Ps2Authentic and ClassicPs2Stencil honor DrawEnvData +0x0A (`35 / 128 = 0.2734375`)
    assert!(
        (resolve_room_shadow_opacity(
            Some(ps85),
            false,
            ShadowChapter::MainScenario,
            0x55,
            LightingProfile::Ps2Authentic,
            ShadowQualityMode::ClassicPs2Stencil
        ) - expected_ps85)
            .abs()
            < 1e-6
    );
    // EnhancedEditionSoft also honors explicit `ps85` `shadow_color = 35` since SH2:EE has no override
    assert!(
        (resolve_room_shadow_opacity(
            Some(ps85),
            false,
            ShadowChapter::MainScenario,
            0x55,
            LightingProfile::EnhancedEdition,
            ShadowQualityMode::EnhancedEditionSoft
        ) - expected_ps85)
            .abs()
            < 1e-6
    );
    // Default (`-1`) uses `0x50 / 0x80 = 0.625` in ClassicPs2Stencil, `0x28 / 0x80 = 0.3125` in BFW,
    // and `170 / 255` in EnhancedEditionSoft.
    let ps189 = lookup_draw_env("PS", 189).expect("PS room 189");
    assert_eq!(ps189.shadow_color, -1);
    assert!(
        (resolve_room_shadow_opacity(
            Some(ps189),
            false,
            ShadowChapter::MainScenario,
            0xBD,
            LightingProfile::Ps2Authentic,
            ShadowQualityMode::ClassicPs2Stencil
        ) - PS2_DEFAULT_SHADOW_OPACITY)
            .abs()
            < 1e-6
    );
    assert!(
        (resolve_room_shadow_opacity(
            Some(ps189),
            true,
            ShadowChapter::BornFromAWish,
            0xBD,
            LightingProfile::Ps2Authentic,
            ShadowQualityMode::ClassicPs2Stencil
        ) - (0x28 as f32 / PS2_GS_ALPHA_UNIT))
            .abs()
            < 1e-6
    );
    // Default (`-1`) on a room without an SH2:EE override (e.g. `0x00`) uses `170 / 255`.
    assert!(
        (resolve_room_shadow_opacity(
            Some(ps189),
            false,
            ShadowChapter::MainScenario,
            0x00,
            LightingProfile::EnhancedEdition,
            ShadowQualityMode::EnhancedEditionSoft
        ) - (f32::from(SH2EE_DEFAULT_SHADOW_OPACITY_U8) / 255.0))
            .abs()
            < 1e-6
    );
    // Explicit SH2:EE per-room override (`0xBD` = 128/255, `0x27` = 40/255) takes precedence.
    assert!(
        (resolve_room_shadow_opacity(
            Some(ps189),
            false,
            ShadowChapter::MainScenario,
            0xBD,
            LightingProfile::EnhancedEdition,
            ShadowQualityMode::EnhancedEditionSoft
        ) - (128.0 / 255.0))
            .abs()
            < 1e-6
    );
    assert!(
        (resolve_room_shadow_opacity(
            Some(ps189),
            false,
            ShadowChapter::MainScenario,
            0x27,
            LightingProfile::EnhancedEdition,
            ShadowQualityMode::EnhancedEditionSoft
        ) - (40.0 / 255.0))
            .abs()
            < 1e-6
    );
}

#[test]
fn sh2_441_room205_enemy_reveal_activates_on_ap30_not_ap46() {
    assert_eq!(
        evaluate_enemy_reveal_lighting(None, 0.0, "ap30", false, LightingProfile::EnhancedEdition),
        ENEMY_REVEAL_MIN_LEVEL
    );
    assert_eq!(
        evaluate_enemy_reveal_lighting(None, 0.0, "ap30", true, LightingProfile::EnhancedEdition),
        ENEMY_REVEAL_MAX_LEVEL
    );
    assert_eq!(
        evaluate_enemy_reveal_lighting(None, 0.0, "ap30", false, LightingProfile::Ps2Authentic),
        1.0
    );
    // Legacy wrong room code `ap46` must not activate Room 205 reveal lighting.
    assert_eq!(
        evaluate_enemy_reveal_lighting(None, 0.0, "ap46", false, LightingProfile::EnhancedEdition),
        1.0
    );
}
