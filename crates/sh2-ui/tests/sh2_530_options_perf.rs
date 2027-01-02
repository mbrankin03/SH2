//! Unit tests, equivalence proofs, 4K timing checks, and offscreen visual proof generator
//! for `SH2-530` (Options Menu zero-upload steady state & fast dirty-frame rasterization).

use sh2_core::config::AppConfig;
use sh2_ui::options::{
    arrow_pulse_alpha, draw_options_screen, draw_options_screen_without_arrows, draw_polygon,
    options_pulsing_arrows, options_render_fingerprint, options_static_render_fingerprint,
    ArrowDir, OptionsMenu, OptionsSubScreen, OptionsTab,
};
use sh2_ui::{AtlasFont, TextRasterizer};

/// Reference f32 Porter-Duff source-over composite (the pre-SH2-530 formula).
fn reference_porter_duff_over(dst: [u8; 4], src: [u8; 4]) -> [u8; 4] {
    let s_a = src[3] as f32 / 255.0;
    let d_a = dst[3] as f32 / 255.0;
    let out_a = s_a + d_a * (1.0 - s_a);
    if out_a <= 0.0 {
        return dst;
    }
    let r = (src[0] as f32 * s_a + dst[0] as f32 * d_a * (1.0 - s_a)) / out_a;
    let g = (src[1] as f32 * s_a + dst[1] as f32 * d_a * (1.0 - s_a)) / out_a;
    let b = (src[2] as f32 * s_a + dst[2] as f32 * d_a * (1.0 - s_a)) / out_a;
    [
        r.clamp(0.0, 255.0) as u8,
        g.clamp(0.0, 255.0) as u8,
        b.clamp(0.0, 255.0) as u8,
        (out_a * 255.0).clamp(0.0, 255.0) as u8,
    ]
}

/// Composites `options_pulsing_arrows` onto `rast` using the exact same triangle geometry &
/// lavender color (`0xb0, 0xa0, 0xff`) as `options_arrows_gpu.rs` for pixel-parity testing.
fn composite_arrows_from_query(menu: &OptionsMenu, font: &AtlasFont, rast: &mut TextRasterizer) {
    let Some(arrows) = options_pulsing_arrows(menu, font, (rast.width, rast.height)) else {
        return;
    };
    for arrow in arrows {
        let color = [0xb0, 0xa0, 0xff, arrow.alpha];
        let verts = match arrow.dir {
            ArrowDir::Left => [
                (arrow.x, arrow.y + arrow.h * 0.5),
                (arrow.x + arrow.w, arrow.y),
                (arrow.x + arrow.w, arrow.y + arrow.h),
            ],
            ArrowDir::Right => [
                (arrow.x + arrow.w, arrow.y + arrow.h * 0.5),
                (arrow.x, arrow.y),
                (arrow.x, arrow.y + arrow.h),
            ],
            _ => continue,
        };
        rast.fill_triangle(verts, color);
    }
}

#[test]
fn static_fingerprint_invariant_across_arrow_pulse_cycle() {
    let vp = (1920, 1440);

    // 1. Main Options tabs (`Video`, `Audio`, `Root`)
    for tab in [OptionsTab::Root, OptionsTab::Video, OptionsTab::Audio] {
        let mut menu = OptionsMenu::new(AppConfig::default());
        menu.active_tab = tab;
        menu.selected_index = 1;
        let base_static = options_static_render_fingerprint(&menu, vp);
        let base_full = options_render_fingerprint(&menu, vp);
        let mut saw_full_change = false;
        for f in 0..40 {
            menu.anim_frame = f;
            assert_eq!(
                options_static_render_fingerprint(&menu, vp),
                base_static,
                "static fingerprint must remain invariant at anim_frame={f} on {tab:?}"
            );
            if options_render_fingerprint(&menu, vp) != base_full {
                saw_full_change = true;
            }
        }
        assert!(
            saw_full_change,
            "full fingerprint should still track anim_frame % 40"
        );
    }

    // 2. Brightness Calibration subscreen
    let mut bright = OptionsMenu::new(AppConfig::default());
    bright.open_sub_screen(OptionsSubScreen::BrightnessCalibration);
    let base_bright = options_static_render_fingerprint(&bright, vp);
    for f in 0..40 {
        bright.anim_frame = f;
        assert_eq!(
            options_static_render_fingerprint(&bright, vp),
            base_bright,
            "BrightnessCalibration static fingerprint must remain invariant at anim_frame={f}"
        );
    }
    bright.draft_config.game.brightness_level = 6;
    assert_ne!(
        options_static_render_fingerprint(&bright, vp),
        base_bright,
        "BrightnessCalibration static fingerprint must invalidate on level change"
    );

    // 3. Selection / viewport changes still invalidate static fingerprint immediately
    let mut menu = OptionsMenu::new(AppConfig::default());
    menu.active_tab = OptionsTab::Video;
    let fp_a = options_static_render_fingerprint(&menu, vp);
    menu.selected_index = 2;
    let fp_b = options_static_render_fingerprint(&menu, vp);
    assert_ne!(fp_a, fp_b);
    assert_ne!(fp_b, options_static_render_fingerprint(&menu, (1280, 960)));
}

#[test]
fn options_pulsing_arrows_layout_and_alpha_match_ps2_pc_ground_truth() {
    let font = AtlasFont::shared(None);
    let vp = (1024, 896); // Exact 2x scale of 512x448 with x_offset = 0, scale_x = 2, scale_y = 2

    // 1. BrightnessCalibration: `bright_main` (`0x00212ec0`) `allow_l(10, 180)`, `allow_r(90, 180)`
    let mut bright = OptionsMenu::new(AppConfig::default());
    bright.open_sub_screen(OptionsSubScreen::BrightnessCalibration);
    for f in [0u32, 10, 20, 30, 39] {
        bright.anim_frame = f;
        let [l, r] = options_pulsing_arrows(&bright, font, vp).expect("brightness arrows");
        let expected_alpha = arrow_pulse_alpha(f, false);
        assert_eq!(l.dir, ArrowDir::Left);
        assert_eq!(r.dir, ArrowDir::Right);
        assert_eq!(l.alpha, expected_alpha);
        assert_eq!(r.alpha, expected_alpha);
        // `x_off = (1024 - 896 * 4/3)/2` -> 896*4/3 = 1194.67 > 1024 => x_off = 0, sx = 2, sy = 2
        assert!((l.x - (10.0 + 256.0) * 2.0).abs() < 1e-3);
        assert!((l.y - (180.0 - 18.0 + 224.0) * 2.0).abs() < 1e-3);
        assert!((l.w - 24.0).abs() < 1e-3);
        assert!((l.h - 72.0).abs() < 1e-3);
        assert!((r.x - (90.0 - 12.0 + 256.0) * 2.0).abs() < 1e-3);
        assert!((r.w - 24.0).abs() < 1e-3);
        assert!((r.h - 72.0).abs() < 1e-3);
    }

    // 2. Audio slider row (`BGM Volume`)
    let mut audio = OptionsMenu::new(AppConfig::default());
    audio.active_tab = OptionsTab::Audio;
    let bgm_idx = (0..audio.item_count())
        .find(|&i| audio.item_display(i).map(|(l, _)| l) == Some("BGM Volume"))
        .expect("BGM Volume row");
    audio.selected_index = bgm_idx;
    audio.anim_frame = 20; // peak alpha = 110
    let [l, r] = options_pulsing_arrows(&audio, font, vp).expect("slider arrows");
    assert_eq!(l.alpha, 110);
    assert_eq!(r.alpha, 110);
    assert!((l.x - (-3.0 + 256.0) * 2.0).abs() < 1e-3);
    assert!((r.x - (195.0 - 10.0 + 256.0) * 2.0).abs() < 1e-3);
    assert!((l.w - 20.0).abs() < 1e-3);
    assert!((l.h - 46.0).abs() < 1e-3);

    // 3. Non-adjustable subscreens return None
    let mut sub = OptionsMenu::new(AppConfig::default());
    for s in [
        OptionsSubScreen::ControllerConfig,
        OptionsSubScreen::HdrCalibrationWizard,
        OptionsSubScreen::CreditsAttribution,
        OptionsSubScreen::UnsavedChangesPrompt,
    ] {
        sub.sub_screen = s;
        assert!(
            options_pulsing_arrows(&sub, font, vp).is_none(),
            "subscreen {s:?} should not emit pulsing arrows"
        );
    }
}

#[test]
fn options_menu_tick_advances_at_authentic_60hz_regardless_of_fps() {
    // 240 FPS for 1.0 second -> exactly 60 ticks (`SLUS_202.28` `option_main` `0x002108c0`, `shGetDF()`)
    let mut menu_240 = OptionsMenu::new(AppConfig::default());
    for _ in 0..240 {
        menu_240.tick(1.0 / 240.0);
    }
    assert_eq!(menu_240.anim_frame, 60);

    // 30 FPS for 1.0 second -> also exactly 60 ticks
    let mut menu_30 = OptionsMenu::new(AppConfig::default());
    for _ in 0..30 {
        menu_30.tick(1.0 / 30.0);
    }
    assert_eq!(menu_30.anim_frame, 60);

    // Stall clamp: huge dt_sec clamped to 0.1 s (6 ticks max)
    let mut menu_stall = OptionsMenu::new(AppConfig::default());
    menu_stall.tick(5.0);
    assert_eq!(menu_stall.anim_frame, 6);
}

#[test]
fn draw_polygon_fast_paths_match_reference_porter_duff() {
    let rect = [(10, 10), (50, 10), (50, 40), (10, 40)];

    // 1. Transparent canvas (`dst_a == 0`): direct 4-byte copy must match `fill_color` bit-for-bit.
    let fill = [0x20, 0x20, 0x20, 0xd8];
    let mut rast = TextRasterizer::new(64, 64);
    draw_polygon(&mut rast, &rect, Some(fill), None);
    let idx = (25 * 64 + 25) * 4;
    assert_eq!(&rast.pixels[idx..idx + 4], &fill);

    // 2. Non-transparent canvas (`dst_a > 0`): integer Porter-Duff within ±1 LSB of f32 reference.
    let dst = [0x44, 0x88, 0xcc, 0x90];
    let src = [0xb0, 0xa0, 0xff, 0x6e];
    let mut rast_blend = TextRasterizer::new(64, 64);
    rast_blend.fill_rect(0, 0, 64, 64, dst);
    draw_polygon(&mut rast_blend, &rect, Some(src), None);
    let expected = reference_porter_duff_over(dst, src);
    let actual = &rast_blend.pixels[idx..idx + 4];
    for c in 0..4 {
        let diff = (actual[c] as i32 - expected[c] as i32).abs();
        assert!(
            diff <= 1,
            "channel {c} mismatch: actual={} expected={}",
            actual[c],
            expected[c]
        );
    }
}

#[test]
fn cpu_reference_matches_static_layer_plus_arrow_composite_and_visual_proof() {
    let font = AtlasFont::shared(None);
    let proof_dir = std::env::var("SH2_530_VISUAL_PROOF_DIR").ok();
    let (w, h) = if proof_dir.is_some() {
        (1280, 960)
    } else {
        (640, 480)
    };

    // Scenario 1: Advanced Options (`Noise Effect: 65%`)
    let mut adv = OptionsMenu::new(AppConfig::default());
    adv.active_tab = OptionsTab::Video;
    let noise_idx = (0..adv.item_count())
        .find(|&i| adv.item_display(i).map(|(l, _)| l) == Some("Film Grain / Noise"))
        .expect("Film Grain / Noise row");
    adv.selected_index = noise_idx;
    adv.scroll_offset = noise_idx.saturating_sub(3);
    adv.draft_config.video.grain_intensity = 65;
    adv.anim_frame = 20; // Peak pulse alpha = 110

    // Scenario 2: Audio Options (BGM Volume slider)
    let mut audio = OptionsMenu::new(AppConfig::default());
    audio.active_tab = OptionsTab::Audio;
    let bgm_idx = (0..audio.item_count())
        .find(|&i| audio.item_display(i).map(|(l, _)| l) == Some("BGM Volume"))
        .expect("BGM Volume row");
    audio.selected_index = bgm_idx;
    audio.anim_frame = 20;

    // Scenario 3: Brightness Calibration (`bright_main`, level 4)
    let mut bright = OptionsMenu::new(AppConfig::default());
    bright.draft_config.game.brightness_level = 4;
    bright.open_sub_screen(OptionsSubScreen::BrightnessCalibration);
    bright.anim_frame = 20;

    for (name, menu) in [
        ("advanced_noise_65", &adv),
        ("audio_sliders", &audio),
        ("brightness_calibration", &bright),
    ] {
        let mut cpu_ref = TextRasterizer::new(w, h);
        draw_options_screen(menu, font, &mut cpu_ref);

        let mut split_comp = TextRasterizer::new(w, h);
        draw_options_screen_without_arrows(menu, font, &mut split_comp);
        // Static layer must differ from CPU reference (arrows omitted on static pass)
        assert_ne!(
            cpu_ref.pixels, split_comp.pixels,
            "{name}: static pass must omit arrows"
        );
        composite_arrows_from_query(menu, font, &mut split_comp);

        // Compare pixel-by-pixel: exact match expected!
        let mut diff_pixels = 0usize;
        for (a, b) in cpu_ref
            .pixels
            .as_chunks::<4>()
            .0
            .iter()
            .zip(split_comp.pixels.as_chunks::<4>().0.iter())
        {
            if a != b {
                diff_pixels += 1;
            }
        }
        assert_eq!(
            diff_pixels, 0,
            "{name}: static layer + arrow query composite must match CPU reference 1:1 (diff_pixels={diff_pixels})"
        );

        if let Some(ref dir) = proof_dir {
            std::fs::create_dir_all(dir).expect("create proof dir");
            // Save side-by-side comparison PNG: left = CPU reference, right = Static + GPU-query arrows
            let mut side_by_side = image::RgbaImage::new((w * 2) as u32, h as u32);
            for y in 0..h {
                for x in 0..w {
                    let i = (y * w + x) * 4;
                    let l_px = image::Rgba([
                        cpu_ref.pixels[i],
                        cpu_ref.pixels[i + 1],
                        cpu_ref.pixels[i + 2],
                        255,
                    ]);
                    let r_px = image::Rgba([
                        split_comp.pixels[i],
                        split_comp.pixels[i + 1],
                        split_comp.pixels[i + 2],
                        255,
                    ]);
                    side_by_side.put_pixel(x as u32, y as u32, l_px);
                    side_by_side.put_pixel((w + x) as u32, y as u32, r_px);
                }
            }
            let out_path = std::path::Path::new(dir).join(format!("sh2_530_{name}_comparison.png"));
            side_by_side.save(&out_path).expect("save visual proof PNG");
        }
    }
}

#[test]
fn four_k_options_dirty_redraw_benchmark() {
    let font = AtlasFont::shared(None);
    let mut menu = OptionsMenu::new(AppConfig::default());
    menu.active_tab = OptionsTab::Video;
    menu.selected_index = 2;

    // 4K 4:3 inventory_rasterizer dimensions (`2880×2160`)
    let mut rast = TextRasterizer::new(2880, 2160);
    // Warm up font glyph cache once
    draw_options_screen_without_arrows(&menu, font, &mut rast);

    let t0 = std::time::Instant::now();
    rast.clear();
    draw_options_screen_without_arrows(&menu, font, &mut rast);
    let elapsed_ms = t0.elapsed().as_secs_f64() * 1000.0;
    eprintln!("[SH2-530] 2880x2160 dirty Options redraw: {elapsed_ms:.2} ms");

    // In release builds this is ~3-8 ms (down from ~47.5 ms); keep generous debug-build ceiling
    // so unoptimized CI runners never flake.
    let max_ms = if cfg!(debug_assertions) { 1500.0 } else { 25.0 };
    assert!(
        elapsed_ms < max_ms,
        "2880x2160 dirty Options redraw took {elapsed_ms:.2} ms (limit {max_ms:.1} ms)"
    );
}
