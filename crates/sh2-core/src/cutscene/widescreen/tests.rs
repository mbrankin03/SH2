//! Unit tests for aspect-aware cutscene widescreen scaling and letterbox policy (`SH2-77`, `SH2-493`).

use super::*;

#[test]
fn test_widescreen_scr_z_and_fov_across_aspects() {
    let plane = 300.0;
    let scale = 1.0;

    // 1. Pillarbox4x3 & UltrawideHorPlusSmartCull preserve vertical scr_z across all aspects
    let z_4_3 = compute_widescreen_scr_z(
        plane,
        scale,
        AUTHORED_4X3_ASPECT,
        CutsceneWidescreenMode::UltrawideHorPlusSmartCull,
    );
    for aspect in [
        -1.0,
        0.0,
        1.0,
        AUTHORED_4X3_ASPECT,
        1.6,
        STANDARD_16X9_ASPECT,
        1.78, // upstream WidescreenFixesPack > 1.78f clamp threshold
        20.0 / 9.0,
        ULTRAWIDE_21X9_ASPECT,
        SUPER_ULTRAWIDE_32X9_ASPECT,
    ] {
        for mode in [
            CutsceneWidescreenMode::Pillarbox4x3,
            CutsceneWidescreenMode::UltrawideHorPlusSmartCull,
        ] {
            let z = compute_widescreen_scr_z(plane, scale, aspect, mode);
            assert!((z - z_4_3).abs() < 1e-5, "{mode:?} @ {aspect}");
        }
    }

    // 2. Sh2eeZoom16x9 matches WidescreenFixesPack ReduceCutsceneFOV:
    //    1.0x at <= 4:3, aspect / (4/3) in (4:3, 16:9), clamped at SH2EE_16X9_SCR_Z_ZOOM for >= 16:9
    for narrow in [-1.0, 0.0, 1.0, AUTHORED_4X3_ASPECT] {
        let z =
            compute_widescreen_scr_z(plane, scale, narrow, CutsceneWidescreenMode::Sh2eeZoom16x9);
        assert!((z - z_4_3).abs() < 1e-5, "narrow aspect {narrow}");
    }
    let z_zoom_16_10 =
        compute_widescreen_scr_z(plane, scale, 1.6, CutsceneWidescreenMode::Sh2eeZoom16x9);
    let z_zoom_16_9 = compute_widescreen_scr_z(
        plane,
        scale,
        STANDARD_16X9_ASPECT,
        CutsceneWidescreenMode::Sh2eeZoom16x9,
    );
    assert!((z_zoom_16_10 / z_4_3 - 1.2).abs() < 1e-5);
    assert!((z_zoom_16_9 - z_4_3 * SH2EE_16X9_SCR_Z_ZOOM).abs() < 1e-4);
    for wide in [
        1.78, // clamped to STANDARD_16X9_ASPECT (no +0.0022 overshoot)
        20.0 / 9.0,
        ULTRAWIDE_21X9_ASPECT,
        SUPER_ULTRAWIDE_32X9_ASPECT,
    ] {
        let z = compute_widescreen_scr_z(plane, scale, wide, CutsceneWidescreenMode::Sh2eeZoom16x9);
        assert!((z - z_zoom_16_9).abs() < 1e-5, "wide aspect {wide}");
    }

    // Bit-exact IEEE-754 agreement with WidescreenFixesPack f1472 & f1043 clamps (dllmain.cpp:602-603):
    //   sh2pc.exe 0x006B06AC = 1.14702f   * 0x3faaaaaa -> 1.529359937f (0x3fc3c211)
    //   sh2pc.exe 0x0074CBA4 = 1.0437882f * 0x3faaaaaa -> 1.391717553f (0x3fb223cd)
    assert_eq!(SH2EE_16X9_SCR_Z_ZOOM.to_bits(), 0x3faa_aaaa);
    let f1472_clamped = sh2_assets::formats::demo::DEMO_SCR_Z_SCALE * SH2EE_16X9_SCR_Z_ZOOM;
    assert_eq!(f1472_clamped.to_bits(), 0x3fc3_c211); // WidescreenFixesPack dllmain.cpp:602
    let f1043_retail: f32 = 1.043_788_2; // sh2pc.exe .rdata 0x0074CBA4
    assert_eq!(
        (f1043_retail * SH2EE_16X9_SCR_Z_ZOOM).to_bits(),
        0x3fb2_23cd // WidescreenFixesPack dllmain.cpp:603
    );

    // 3. Authored 4:3 horizontal FOV is wider than vertical FOV by atan(tan(fov_y/2) * 4/3)
    let (fov_y, fov_x) = authored_4x3_fov_radians(plane, scale);
    assert!(fov_x > fov_y);
    let expected_fov_x = 2.0 * ((fov_y * 0.5).tan() * (4.0 / 3.0)).atan();
    assert!((fov_x - expected_fov_x).abs() < 1e-6);

    // 4. compute_widescreen_vertical_fov_radians matches native 4:3 formula in Pillarbox4x3/Hor+
    let fov_native = compute_widescreen_vertical_fov_radians(
        plane,
        scale,
        STANDARD_16X9_ASPECT,
        CutsceneWidescreenMode::Pillarbox4x3,
    );
    assert!((fov_native - fov_y).abs() < 1e-6);
    let fov_zoom = compute_widescreen_vertical_fov_radians(
        plane,
        scale,
        STANDARD_16X9_ASPECT,
        CutsceneWidescreenMode::Sh2eeZoom16x9,
    );
    let expected_zoom_fov = 2.0 * (DEMO_SCREEN_SY * 0.5 / z_zoom_16_9).atan();
    assert!((fov_zoom - expected_zoom_fov).abs() < 1e-6);

    // 5. Non-finite inputs fall back cleanly to DEMO_SCREEN_SY / unzoomed 4:3 aspect.
    for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        assert_eq!(
            compute_widescreen_scr_z(
                bad,
                1.0,
                STANDARD_16X9_ASPECT,
                CutsceneWidescreenMode::Sh2eeZoom16x9,
            ),
            DEMO_SCREEN_SY
        );
        assert!(
            (compute_widescreen_scr_z(
                plane,
                bad,
                STANDARD_16X9_ASPECT,
                CutsceneWidescreenMode::Pillarbox4x3,
            ) - z_4_3)
                .abs()
                < 1e-5
        );
        assert!(
            (compute_widescreen_scr_z(plane, 1.0, bad, CutsceneWidescreenMode::Sh2eeZoom16x9)
                - z_4_3)
                .abs()
                < 1e-5
        );
    }

    // 6. Zoom-before-fallback ordering: exact cutoff above `37.5` (`MIN_VALID_SCR_Z / (4/3)`).
    //    `37.5 * 0x3faaaaaa = 49.999996 < 50.0` falls back to `DEMO_SCREEN_SY`, while `38.0`
    //    zooms to `50.666664 >= 50.0` at 16:9 instead of snapping to `448.0`.
    let demo_scale = sh2_assets::formats::demo::DEMO_SCR_Z_SCALE;
    assert_eq!((37.5_f32 * SH2EE_16X9_SCR_Z_ZOOM).to_bits(), 0x4247_ffff);
    assert_eq!(
        compute_widescreen_scr_z(
            37.4 / demo_scale,
            1.0,
            STANDARD_16X9_ASPECT,
            CutsceneWidescreenMode::Sh2eeZoom16x9,
        ),
        DEMO_SCREEN_SY
    );
    let edge_plane = 38.0 / demo_scale;
    assert_eq!(
        compute_widescreen_scr_z(
            edge_plane,
            1.0,
            AUTHORED_4X3_ASPECT,
            CutsceneWidescreenMode::Sh2eeZoom16x9,
        ),
        DEMO_SCREEN_SY
    );
    let edge_zoomed = compute_widescreen_scr_z(
        edge_plane,
        1.0,
        STANDARD_16X9_ASPECT,
        CutsceneWidescreenMode::Sh2eeZoom16x9,
    );
    assert!((edge_zoomed - 38.0 * SH2EE_16X9_SCR_Z_ZOOM).abs() < 1e-4);
}

#[test]
fn test_cutscene_border_mode_auto() {
    assert!(!CutsceneBorderMode::Auto.should_hide_letterbox_bars(
        AUTHORED_4X3_ASPECT,
        CutsceneWidescreenMode::UltrawideHorPlusSmartCull
    ));
    assert!(CutsceneBorderMode::Auto.should_hide_letterbox_bars(
        STANDARD_16X9_ASPECT,
        CutsceneWidescreenMode::UltrawideHorPlusSmartCull
    ));
    assert!(CutsceneBorderMode::Auto
        .should_hide_letterbox_bars(ULTRAWIDE_21X9_ASPECT, CutsceneWidescreenMode::Sh2eeZoom16x9));
    assert!(!CutsceneBorderMode::Auto
        .should_hide_letterbox_bars(ULTRAWIDE_21X9_ASPECT, CutsceneWidescreenMode::Pillarbox4x3));
}
