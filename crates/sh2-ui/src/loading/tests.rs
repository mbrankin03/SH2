use super::*;
use crate::atlas_font::AtlasFont;
use crate::font::TextRasterizer;

#[test]
fn test_loading_screen_retail_cadence_decay_and_audio_flag() {
    let mut loading = LoadingScreen::new_with_seed("Observation Deck", 2.0, true, 0);
    assert_eq!(loading.step_cadence, 1.0);
    assert!(!loading.step_spawned_this_tick);

    // First tick stamps step 1 and sets `step_spawned_this_tick` (`FUN_00406be0`)
    loading.tick(0.016);
    assert_eq!(loading.footsteps.len(), 1);
    assert!(loading.step_spawned_this_tick);
    assert_eq!(loading.spawned_step_this_tick(), Some(true));
    assert!((loading.footsteps[0].alpha - (1.0 - 0.016 / 4.0)).abs() < 1e-4);

    // Mid-cadence tick must clear `step_spawned_this_tick`
    loading.tick(0.1);
    assert!(!loading.step_spawned_this_tick);
    assert_eq!(loading.spawned_step_this_tick(), None);

    // 0.9s later (total 1.0s since step 1) stamps step 2 with opposite foot side (`FUN_004c8bc0`)
    loading.tick(0.9);
    assert_eq!(loading.footsteps.len(), 2);
    assert!(loading.step_spawned_this_tick);
    assert_eq!(loading.spawned_step_this_tick(), Some(false));
    assert_ne!(loading.footsteps[0].is_right, loading.footsteps[1].is_right);

    // Confirm gated until load_completed && elapsed >= min_duration
    assert!(!loading.handle_confirm());
    loading.mark_completed();
    assert!(!loading.handle_confirm());
    loading.tick(1.0);
    assert!(loading.handle_confirm());
    assert!(loading.transition_ready);
}

#[test]
fn test_ps2_now_loading_jitter_formula_matches_slus_decomp() {
    // Exact `SLUS_202.28` `NowLoadingDraw` (`0x00299170`):
    // count = 0 -> (0 % 5 + 254, 0 % 5 + 254) = (254, 254)
    assert_eq!(LoadingScreen::ps2_now_loading_jitter_xy(0), (254, 254));
    // count = 64 -> x = (64 * 0xce5fdd) % 5 + 254 = 256, y = (64 * 0x2f6f) % 5 + 254 = 258
    let (x64, y64) = LoadingScreen::ps2_now_loading_jitter_xy(64);
    assert_eq!(x64, (64_i32.wrapping_mul(0x00ce_5fdd) % 5) + 0xfe);
    assert_eq!(y64, (64_i32.wrapping_mul(0x2f6f) % 5) + 0xfe);
    assert!((250..=258).contains(&x64));
    assert!((250..=258).contains(&y64));

    // Verify Ps2NowLoadingJitter mode never spawns footsteps and decays at exact 4.0s rate
    // identically across single-step, 60 Hz, 120 Hz, and 240 Hz frame pacing.
    let mut loading = LoadingScreen::new_with_seed("PS2 Test", 1.0, false, 0)
        .with_mode(LoadingScreenMode::Ps2NowLoadingJitter);
    loading.tick(1.0);
    assert!(loading.footsteps.is_empty());
    assert!(!loading.step_spawned_this_tick);
    let expected_after_1s = 1.0 - (29.0 / 30.0) / FOOTSTEP_DECAY_SECS;
    assert!((loading.ps2_text_alpha - expected_after_1s).abs() < 1e-4);

    for &hz in &[60usize, 120, 240] {
        let mut paced = LoadingScreen::new_with_seed("PS2 Paced", 1.0, false, 0)
            .with_mode(LoadingScreenMode::Ps2NowLoadingJitter);
        let dt = 1.0 / hz as f32;
        for _ in 0..hz {
            paced.tick(dt);
        }
        assert!(
            (paced.ps2_text_alpha - expected_after_1s).abs() < 1e-3,
            "Expected exact 4.0s decay parity at {hz} Hz: got {}, expected {expected_after_1s}",
            paced.ps2_text_alpha
        );
    }

    // Render both modes and verify non-empty output
    let font = AtlasFont::load_embedded();
    let mut rast = TextRasterizer::new(640, 480);
    loading.render(&font, &mut rast);
    let non_zero = rast.pixels.iter().step_by(4).filter(|&&p| p > 0).count();
    assert!(non_zero > 20);
}

#[test]
fn test_loading_screen_rendering_and_retail_footmark_sprite() {
    let mut loading = LoadingScreen::new_with_seed("Restroom Start", 0.5, false, 3);
    loading.tick(0.016);
    loading.tick(1.0);
    loading.tick(1.0);
    loading.mark_completed();

    let font = AtlasFont::load_embedded();
    let mut rast = TextRasterizer::new(640, 480);
    loading.render(&font, &mut rast);

    let non_zero = rast.pixels.iter().step_by(4).filter(|&&p| p > 0).count();
    assert!(non_zero > 50);

    if let Ok(out_dir) = std::env::var("SH2_PREVIEW_OUT") {
        let _ = std::fs::create_dir_all(&out_dir);
        let _ = image::save_buffer(
            format!("{out_dir}/loading_screen_footsteps.png"),
            &rast.pixels,
            rast.width as u32,
            rast.height as u32,
            image::ColorType::Rgba8,
        );

        let mut ps2_loading = LoadingScreen::new_with_seed("PS2 Jitter", 1.0, false, 0)
            .with_mode(LoadingScreenMode::Ps2NowLoadingJitter);
        ps2_loading.tick(0.033);
        let mut ps2_rast = TextRasterizer::new(640, 480);
        ps2_loading.render(&font, &mut ps2_rast);
        let _ = image::save_buffer(
            format!("{out_dir}/loading_screen_ps2_jitter.png"),
            &ps2_rast.pixels,
            ps2_rast.width as u32,
            ps2_rast.height as u32,
            image::ColorType::Rgba8,
        );
    }

    let sprite = FootstepSprite::get();
    assert!(sprite.width > 0 && sprite.height > 0);
    assert!(sprite.rgba.as_chunks::<4>().0.iter().any(|px| px[3] > 128));
}

#[test]
fn test_retail_footmark_tbn2_asset_loads_when_present() {
    let retail_path = std::path::Path::new(
        "../../Silent-Hill-2-Restless-Dreams_Win_EN_Full-Rip/Silent Hill 2/data/etc/effect/footmark.tbn2",
    );
    if !retail_path.is_file() {
        return;
    }
    // Strict 1:1 Vanilla 64×64 (`data/etc/effect/footmark.tbn2`)
    let vanilla = FootstepSprite::load_from_retail_assets_with_hd(false)
        .expect("retail data/etc/effect/footmark.tbn2 must resolve and decode");
    assert!(vanilla.from_retail_asset);
    assert!(!vanilla.is_hd_override);
    assert_eq!(vanilla.width, 64);
    assert_eq!(vanilla.height, 64);
    assert_eq!(vanilla.rgba.len(), 64 * 64 * 4);
    let pixels = vanilla.rgba.as_chunks::<4>().0;
    assert!(pixels.iter().any(|px| px[3] > 128));
    // Verify full RGBA tread detail is preserved (not overwritten with flat solid white):
    // retail `footmark.tbn2` has opaque interior pixels (`alpha > 200`) with dark sole-tread RGB.
    assert!(pixels.iter().any(|px| px[3] > 200 && px[0] < 128));
    assert!(pixels.iter().any(|px| px[3] > 200 && px[0] > 160));

    // SH2:EE HD 256×256 (`sh2e/effect/footmark.tbn2`) when present
    let hd_path = std::path::Path::new(
        "../../Silent-Hill-2-Restless-Dreams_Win_EN_Full-Rip/Silent Hill 2/sh2e/effect/footmark.tbn2",
    );
    if hd_path.is_file() {
        let hd = FootstepSprite::load_from_retail_assets_with_hd(true)
            .expect("SH2:EE sh2e/effect/footmark.tbn2 must resolve and decode");
        assert!(hd.from_retail_asset);
        assert!(hd.is_hd_override);
        assert_eq!(hd.width, 256);
        assert_eq!(hd.height, 256);
        assert_eq!(hd.rgba.len(), 256 * 256 * 4);
        let hd_pixels = hd.rgba.as_chunks::<4>().0;
        assert!(hd_pixels.iter().any(|px| px[3] > 200 && px[0] > 160));
        assert!(hd_pixels.iter().any(|px| px[3] > 0 && px[3] < 200));

        // Compare rendered 64x64 vs 256x256 (and optional 1024x1024 4K) outputs
        let font = AtlasFont::load_embedded();
        let render_tier = |use_hd: bool, use_4k: bool| -> Vec<u8> {
            let mut ls = LoadingScreen::new_with_seed("Compare", 1.0, false, 0);
            ls.use_hd_footmark = use_hd;
            ls.use_4k_footmark = use_4k;
            ls.tick(0.016);
            ls.tick(1.0);
            let mut rast = TextRasterizer::new(640, 480);
            ls.render(&font, &mut rast);
            rast.pixels
        };
        let px_64 = render_tier(false, false);
        let px_256 = render_tier(true, false);
        assert_ne!(
            px_64, px_256,
            "64x64 vanilla and 256x256 SH2:EE HD footstep renders must produce distinct pixel buffers"
        );
        if let Ok(out_dir) = std::env::var("SH2_PREVIEW_OUT") {
            let _ = std::fs::create_dir_all(&out_dir);
            let _ = image::save_buffer(
                format!("{out_dir}/loading_screen_footsteps_64.png"),
                &px_64,
                640,
                480,
                image::ColorType::Rgba8,
            );
            let _ = image::save_buffer(
                format!("{out_dir}/loading_screen_footsteps_256.png"),
                &px_256,
                640,
                480,
                image::ColorType::Rgba8,
            );
            let sprite_4k = FootstepSprite::get_for_tier(FootstepSpriteTier::Ai4k1024);
            if sprite_4k.width >= 1024 {
                let px_4k = render_tier(true, true);
                assert_ne!(px_256, px_4k);
                let _ = image::save_buffer(
                    format!("{out_dir}/loading_screen_footsteps_1024.png"),
                    &px_4k,
                    640,
                    480,
                    image::ColorType::Rgba8,
                );
            }
        }
    }
}

#[test]
fn test_loading_screen_from_config_honors_all_styles_and_sprite_tiers() {
    use sh2_core::config::{AppConfig, LoadingScreenStyle, WorldTextureQuality};

    // 1. RetailFootstepsOriginal strictly enforces 64x64 even if WorldTextureQuality is Ai4kMaster
    let mut cfg = AppConfig::default();
    cfg.video.texture_quality = WorldTextureQuality::Ai4kMaster;
    cfg.game.loading_screen_style = LoadingScreenStyle::RetailFootstepsOriginal;
    let ls_orig = LoadingScreen::from_config("Stage", &cfg).expect("non-instant");
    assert_eq!(ls_orig.mode, LoadingScreenMode::RetailPcFootsteps);
    assert!(!ls_orig.use_hd_footmark);
    assert!(!ls_orig.use_4k_footmark);

    // 2. RetailFootstepsSh2eeHd uses 256x256 when Sh2eeHd and upgrades to 4K when Ai4kMaster
    cfg.game.loading_screen_style = LoadingScreenStyle::RetailFootstepsSh2eeHd;
    cfg.video.texture_quality = WorldTextureQuality::Sh2eeHd;
    let ls_ee = LoadingScreen::from_config("Stage", &cfg).expect("non-instant");
    assert_eq!(ls_ee.mode, LoadingScreenMode::RetailPcFootsteps);
    assert!(ls_ee.use_hd_footmark);
    assert!(!ls_ee.use_4k_footmark);

    cfg.video.texture_quality = WorldTextureQuality::Ai4kMaster;
    let ls_4k = LoadingScreen::from_config("Stage", &cfg).expect("non-instant");
    assert_eq!(ls_4k.mode, LoadingScreenMode::RetailPcFootsteps);
    assert!(ls_4k.use_hd_footmark);
    assert!(ls_4k.use_4k_footmark);

    // 3. Ps2PrototypeText switches to Ps2NowLoadingJitter
    cfg.game.loading_screen_style = LoadingScreenStyle::Ps2PrototypeText;
    let mut ls_ps2 = LoadingScreen::from_config("Stage", &cfg).expect("non-instant");
    assert_eq!(ls_ps2.mode, LoadingScreenMode::Ps2NowLoadingJitter);
    assert!(!ls_ps2.use_hd_footmark);
    assert!(!ls_ps2.use_4k_footmark);

    // apply_config_style updates an existing instance in place
    cfg.game.loading_screen_style = LoadingScreenStyle::RetailFootstepsOriginal;
    ls_ps2.apply_config_style(&cfg);
    assert_eq!(ls_ps2.mode, LoadingScreenMode::RetailPcFootsteps);
    assert!(!ls_ps2.use_hd_footmark);

    // 4. Instant (or legacy debug.instant_room_transitions) returns None
    cfg.game.loading_screen_style = LoadingScreenStyle::Instant;
    assert!(LoadingScreen::from_config("Stage", &cfg).is_none());
    cfg.game.loading_screen_style = LoadingScreenStyle::RetailFootstepsOriginal;
    cfg.debug.instant_room_transitions = true;
    assert!(LoadingScreen::from_config("Stage", &cfg).is_none());

    // 5. FootstepSpriteTier cycle & flag conversions
    let t0 = FootstepSpriteTier::Original64;
    assert_eq!(t0.footmark_flags(), (false, false));
    assert_eq!(t0.next(), FootstepSpriteTier::Sh2eeHd256);
    assert_eq!(t0.next().footmark_flags(), (true, false));
    assert_eq!(t0.next().next(), FootstepSpriteTier::Ai4k1024);
    assert_eq!(t0.next().next().footmark_flags(), (true, true));
    assert_eq!(t0.next().next().next(), FootstepSpriteTier::Original64);
    assert_eq!(t0.prev(), FootstepSpriteTier::Ai4k1024);
    assert_eq!(
        FootstepSpriteTier::from_flags(true, false),
        FootstepSpriteTier::Sh2eeHd256
    );
}
