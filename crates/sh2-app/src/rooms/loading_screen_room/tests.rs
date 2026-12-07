use super::*;

#[test]
fn test_loading_screen_test_state_controls() {
    let mut state = LoadingScreenTestState::default();
    assert_eq!(state.current_pattern(), LoadingPathPattern::TopEdgeRight);
    assert_eq!(state.mode, LoadingScreenMode::RetailPcFootsteps);
    assert_eq!(state.cadence_secs, FOOTSTEP_CADENCE_SECS);
    assert_eq!(state.current_material(), SurfaceMaterial::Concrete);

    // Cycle through all 8 patterns and wrap around
    for i in 1..=8 {
        state.cycle_pattern(1);
        assert_eq!(state.current_pattern(), LoadingPathPattern::from_index(i));
    }
    assert_eq!(state.current_pattern(), LoadingPathPattern::TopEdgeRight);

    // Reverse wrap
    state.cycle_pattern(-1);
    assert_eq!(state.current_pattern(), LoadingPathPattern::LeftEdgeUp);

    // Toggle PS2 jitter mode and back
    state.toggle_mode();
    assert_eq!(state.mode, LoadingScreenMode::Ps2NowLoadingJitter);
    assert_eq!(
        state.loading_screen.mode,
        LoadingScreenMode::Ps2NowLoadingJitter
    );
    // No footstep SFX should fire in PS2 jitter mode
    assert!(!state.tick(0.033));

    state.toggle_mode();
    assert_eq!(state.mode, LoadingScreenMode::RetailPcFootsteps);
    // Default is 1:1 retail silent (`sfx_enabled == false`): no SFX emitted on stamp
    assert!(!state.sfx_enabled);
    assert!(!state.tick(0.016));
    assert_eq!(state.last_sfx_trigger_count, 0);

    // Enabling preview SFX (`[V]`) emits SFX on subsequent footprint stamps
    state.sfx_enabled = true;
    assert!(state.tick(1.0));
    assert_eq!(state.last_sfx_trigger_count, 1);

    // Disabling suppresses SFX emission again
    state.sfx_enabled = false;
    assert!(!state.tick(1.0));
    assert_eq!(state.last_sfx_trigger_count, 1);

    // Cadence clamping and surface material cycling
    state.adjust_cadence(-10.0);
    assert_eq!(state.cadence_secs, 0.25);
    state.adjust_cadence(10.0);
    assert_eq!(state.cadence_secs, 2.50);

    state.cycle_material(1);
    assert_eq!(state.current_material(), SurfaceMaterial::Wood);
    let prev_restarts = state.restart_count;
    state.restart_transition();
    assert_eq!(state.restart_count, prev_restarts + 1);

    // [E] Live sprite tier cycling updates flags in place without restarting or dropping footsteps
    let steps_before = state.loading_screen.footsteps.len();
    assert_eq!(state.sprite_tier, FootstepSpriteTier::Sh2eeHd256);
    assert!(state.loading_screen.use_hd_footmark);
    assert!(!state.loading_screen.use_4k_footmark);
    state.cycle_sprite_tier(1);
    assert_eq!(state.sprite_tier, FootstepSpriteTier::Ai4k1024);
    assert!(state.loading_screen.use_hd_footmark);
    assert!(state.loading_screen.use_4k_footmark);
    state.cycle_sprite_tier(1);
    assert_eq!(state.sprite_tier, FootstepSpriteTier::Original64);
    assert!(!state.loading_screen.use_hd_footmark);
    assert!(!state.loading_screen.use_4k_footmark);
    assert_eq!(state.loading_screen.footsteps.len(), steps_before);
    assert_eq!(state.restart_count, prev_restarts + 1);
    state.restart_transition();
    assert!(!state.loading_screen.use_hd_footmark);

    // from_config seeds mode + sprite tier from AppConfig
    let mut cfg = sh2_core::config::AppConfig::default();
    cfg.game.loading_screen_style = sh2_core::LoadingScreenStyle::Ps2PrototypeText;
    let seeded_ps2 = LoadingScreenTestState::from_config(&cfg);
    assert_eq!(seeded_ps2.mode, LoadingScreenMode::Ps2NowLoadingJitter);

    cfg.game.loading_screen_style = sh2_core::LoadingScreenStyle::RetailFootstepsOriginal;
    cfg.video.texture_quality = sh2_core::WorldTextureQuality::Ai4kMaster;
    let seeded_orig = LoadingScreenTestState::from_config(&cfg);
    assert_eq!(seeded_orig.mode, LoadingScreenMode::RetailPcFootsteps);
    assert_eq!(seeded_orig.sprite_tier, FootstepSpriteTier::Original64);
    assert!(!seeded_orig.loading_screen.use_hd_footmark);

    // HUD lines reflect active [E] tier and optionally render full chamber PNG snapshots
    let font = AtlasFont::load_embedded();
    let mut chamber = LoadingScreenTestState::default();
    chamber.tick(0.016);
    chamber.tick(1.0);
    for (tier, expected_substr) in [
        (FootstepSpriteTier::Sh2eeHd256, "SH2:EE HD (256x256)"),
        (FootstepSpriteTier::Ai4k1024, "4K AI Master (1024x1024)"),
        (FootstepSpriteTier::Original64, "Original (64x64)"),
    ] {
        chamber.sprite_tier = tier;
        chamber.apply_sprite_tier_flags();
        let hud_lines = chamber.build_hud_lines();
        assert!(hud_lines.iter().any(|(l, _)| l.contains(expected_substr)));

        if let Ok(out_dir) = std::env::var("SH2_PREVIEW_OUT") {
            let _ = std::fs::create_dir_all(&out_dir);
            let mut rast = sh2_ui::TextRasterizer::new(1280, 960);
            chamber.loading_screen.render(&font, &mut rast);
            let mut y = 18usize;
            for (line, color) in hud_lines {
                font.draw_line_styled(&mut rast, &line, (20, y), 18, color, true);
                y += 22;
            }
            let tag = match tier {
                FootstepSpriteTier::Original64 => "64",
                FootstepSpriteTier::Sh2eeHd256 => "256",
                FootstepSpriteTier::Ai4k1024 => "1024",
            };
            let _ = image::save_buffer(
                format!("{out_dir}/loading_screen_chamber_{tag}.png"),
                &rast.pixels,
                rast.width as u32,
                rast.height as u32,
                image::ColorType::Rgba8,
            );
        }
    }
}
