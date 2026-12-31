use super::*;

const TEST_VIEWPORTS: &[(f32, f32)] = &[
    (640.0, 480.0),   // 4:3 SD
    (1280.0, 720.0),  // 16:9 720p
    (1920.0, 1080.0), // 16:9 1080p
    (3440.0, 1440.0), // 21:9 ultrawide
    (5120.0, 1440.0), // 32:9 super-ultrawide
    (720.0, 1280.0),  // 9:16 portrait
];

#[test]
fn authentic_4x3_is_exact_identity_across_all_anchors() {
    for &(vw, vh) in TEST_VIEWPORTS {
        let vp = UiViewport::ps2_512x480(vw, vh, UiAspectLayoutMode::Authentic4x3Pillarbox);
        assert_eq!(vp.rect(), crate::inventory::ps2_ui_canvas_rect(vw, vh));
        assert_eq!(vp.safe_rect(), vp.rect());
        assert!(!vp.is_responsive_wide());

        for anchor in [
            UiAnchor::TopLeft,
            UiAnchor::TopCenter,
            UiAnchor::TopRight,
            UiAnchor::Left,
            UiAnchor::Center,
            UiAnchor::Right,
            UiAnchor::BottomLeft,
            UiAnchor::BottomCenter,
            UiAnchor::BottomRight,
        ] {
            assert_eq!(vp.anchor_dx(anchor), 0.0, "{vw}x{vh} {anchor:?}");
            assert!(
                (vp.anchor_x(anchor, 123.0) - vp.x(123.0)).abs() < 1e-5,
                "{vw}x{vh} {anchor:?}"
            );
        }
    }
}

#[test]
fn responsive_widescreen_preserves_unstretched_aspect_and_caps_32x9_safe_span() {
    for &(vw, vh) in TEST_VIEWPORTS {
        let vp512 = UiViewport::ps2_512x480(vw, vh, UiAspectLayoutMode::ResponsiveWidescreen);
        let vp448 = UiViewport::ps2_512x448(vw, vh, UiAspectLayoutMode::ResponsiveWidescreen);
        let vp640 = UiViewport::vga_640x480(vw, vh, UiAspectLayoutMode::ResponsiveWidescreen);

        assert!((vp512.font_x_scale() - 1.25).abs() < 1e-4, "{vw}x{vh}");
        assert!(
            (vp448.font_x_scale() - (7.0 / 6.0)).abs() < 1e-4,
            "{vw}x{vh}"
        );
        assert!((vp640.font_x_scale() - 1.0).abs() < 1e-4, "{vw}x{vh}");
        assert!(vp512.safe_x0 >= -1e-4 && vp512.safe_x1 <= vw + 1e-4);

        // Round-trip anchor hit-testing inversion
        for anchor in [UiAnchor::Left, UiAnchor::Center, UiAnchor::Right] {
            let (vx, vy) = (45.0, 210.0);
            let px = vp512.anchor_x(anchor, vx);
            let py = vp512.y(vy);
            let (rvx, rvy) = vp512
                .window_to_virtual_anchored(anchor, px, py)
                .expect("valid inverse");
            assert!((rvx - vx).abs() < 1e-3 && (rvy - vy).abs() < 1e-3);
        }
    }

    // 16:9 expands safe_rect edge-to-edge; 3440x1440 (43:18 = 2.389 > 21:9 = 2.333) centers
    // the exact 21:9 ergonomic span (3360 px -> safe_x0 = 40.0).
    let v16 = UiViewport::ps2_512x480(1280.0, 720.0, UiAspectLayoutMode::ResponsiveWidescreen);
    assert_eq!(v16.safe_x0, 0.0);
    assert_eq!(v16.safe_x1, 1280.0);
    assert!(v16.is_responsive_wide());

    let v21 = UiViewport::ps2_512x480(3440.0, 1440.0, UiAspectLayoutMode::ResponsiveWidescreen);
    assert!((v21.safe_x0 - 40.0).abs() < 1e-2);
    assert!((v21.safe_x1 - 3400.0).abs() < 1e-2);

    // 32:9 clamps safe_rect cleanly to centered 21:9 ergonomic span (3360 px)
    let v32 = UiViewport::ps2_512x480(5120.0, 1440.0, UiAspectLayoutMode::ResponsiveWidescreen);
    let expected_w = 1440.0 * ASPECT_21X9_ULTRAWIDE;
    assert!(((v32.safe_x1 - v32.safe_x0) - expected_w).abs() < 1e-2);
    assert!((v32.safe_x0 - (5120.0 - expected_w) * 0.5).abs() < 1e-2);
    // Core 4:3 rect remains 1920x1440 centered for uncropped IsScaled == false stills
    assert!((v32.core_w - 1920.0).abs() < 1e-2);
    assert!((v32.core_x - 1600.0).abs() < 1e-2);
}

#[test]
fn zero_viewport_is_safe_and_returns_none_inverse() {
    let vp = UiViewport::ps2_512x480(0.0, 0.0, UiAspectLayoutMode::ResponsiveWidescreen);
    assert_eq!(vp.rect(), (0.0, 0.0, 0.0, 0.0));
    assert_eq!(vp.window_to_virtual(10.0, 10.0), None);
}
