use super::*;

#[test]
fn delayed_fade_in_fix_holds_black_before_ramping_while_vanilla_ps2_ramps_immediately() {
    let mut enhanced = ScreenFadeState::new_black();
    enhanced.start_fade_in(PS2_DEFAULT_FADE_SPEED, true);
    assert_eq!(enhanced.black_alpha(), 1.0);
    // Advance less than |SH2EE_DELAYED_FADE_IN_START| / PS2_DEFAULT_FADE_SPEED (~0.111s):
    enhanced.tick(0.05);
    assert_eq!(
        enhanced.black_alpha(),
        1.0,
        "SH2:EE DelayedFadeIn ({SH2EE_DELAYED_FADE_IN_START}) must stay opaque black during pre-roll"
    );
    enhanced.tick(0.20);
    assert!(enhanced.black_alpha() < 1.0);

    let mut vanilla = ScreenFadeState::new_black();
    vanilla.start_fade_in(PS2_DEFAULT_FADE_SPEED, false);
    vanilla.tick(0.05);
    assert!(
        vanilla.black_alpha() < 1.0,
        "1:1 vanilla PS2 fade-in must ramp immediately on the first tick"
    );
}

#[test]
fn fmv_overlay_gameover_and_ending_credits_lifecycle() {
    let mut sim = SimulationCore::new(ScenarioKind::LetterFromSilentHeaven);
    sim.scenario.flags.set(0x0020, true);
    let mut orch = CampaignOrchestrator::from_saved_stage(
        2,
        Some("er01".to_string()),
        [0.0, 0.0, 0.0],
        0.0,
        OutdoorStreamingMode::ClassicPs2LoadBg2x2,
        false,
    );
    let _ = drive_connect_to_completion(&mut orch, &mut sim, 0.1);

    // 1. OverlayMenu: Map advances play_time_secs, Pause does not.
    let _ = orch.step(
        &mut sim,
        &CampaignTickInput {
            overlay_toggle: Some(OverlayMenuKind::Map),
            ..Default::default()
        },
        0.016,
    );
    assert_eq!(orch.phase, CampaignPhase::OverlayMenu(OverlayMenuKind::Map));
    let t_before_map = orch.play_time_secs;
    let _ = orch.step(&mut sim, &CampaignTickInput::default(), 1.0);
    assert!(orch.play_time_secs > t_before_map);
    let _ = orch.step(
        &mut sim,
        &CampaignTickInput {
            overlay_toggle: Some(OverlayMenuKind::Map),
            ..Default::default()
        },
        0.016,
    );
    assert_eq!(orch.phase, CampaignPhase::ActiveGameplay);

    // 2. FMV Playback -> returns cleanly to ActiveGameplay.
    let mut dummy_eff = Default::default();
    orch.start_fmv(
        FmvTrigger {
            movie_id: "murder",
            post_stage: None,
            post_pos: None,
            post_yaw: None,
            post_demo: None,
            post_fmv: None,
            audio_track: None,
            post_ending_stage: None,
            completion_flag: None,
            chain_cursor: 0,
        },
        &mut dummy_eff,
    );
    assert!(matches!(
        orch.phase,
        CampaignPhase::FmvPlayback {
            movie_id: "murder",
            ..
        }
    ));
    let _ = orch.step(
        &mut sim,
        &CampaignTickInput {
            fmv_finished: true,
            ..Default::default()
        },
        0.016,
    );
    assert_eq!(orch.phase, CampaignPhase::ActiveGameplay);

    // 3. EndingCredits -> Results -> Return to Title.
    orch.trigger_ending(52);
    assert_eq!(
        orch.phase,
        CampaignPhase::EndingCredits {
            ending_stage: 52,
            showing_results: false
        }
    );
    let eff_res = orch.step(
        &mut sim,
        &CampaignTickInput {
            confirm_terminal_exit: true,
            ..Default::default()
        },
        0.016,
    );
    assert!(!eff_res.return_to_title);
    assert_eq!(
        orch.phase,
        CampaignPhase::EndingCredits {
            ending_stage: 52,
            showing_results: true
        }
    );
    let eff_exit = orch.step(
        &mut sim,
        &CampaignTickInput {
            confirm_terminal_exit: true,
            ..Default::default()
        },
        0.016,
    );
    assert!(eff_exit.return_to_title);

    // 4. 2-stage death flow (`SLUS_202.28` `EventMain` `0x001a785c`, `SH2-226`):
    //    - While `player_death_anim_in_progress == true` (`PlayerEventJamesDeadly`), player is
    //      locked in `ActiveGameplay` so the death collapse animation plays out.
    //    - Once `player_death_anim_in_progress == false` (`PlayerEventDeadAnimeFinish`),
    //      `SE_GAME_OVER` (`0x3f4`) fires and `GameOverFadeOut` fades to black before `GameOver`.
    orch.phase = CampaignPhase::ActiveGameplay;
    sim.scenario.health = 0.0;
    let eff_dying = orch.step(
        &mut sim,
        &CampaignTickInput {
            player_death_anim_in_progress: true,
            ..Default::default()
        },
        0.016,
    );
    assert_eq!(orch.phase, CampaignPhase::ActiveGameplay);
    assert!(orch.player_locked);
    assert!(
        eff_dying.allow_gameplay_sim,
        "3D sim must stay unpaused while CombatMode::Dying plays DEATH_COLLAPSE"
    );
    assert!(eff_dying.sound_effects.is_empty());

    let eff_dead = orch.step(&mut sim, &CampaignTickInput::default(), 0.016);
    assert_eq!(orch.phase, CampaignPhase::GameOverFadeOut);
    assert!(eff_dead.sound_effects.contains(&SE_GAME_OVER));
    assert!(eff_dead.allow_gameplay_sim);

    // Step fade-out to completion -> enters `CampaignPhase::GameOver`.
    for _ in 0..80 {
        if orch.phase == CampaignPhase::GameOver {
            break;
        }
        orch.step(&mut sim, &CampaignTickInput::default(), 1.0 / 60.0);
    }
    assert_eq!(orch.phase, CampaignPhase::GameOver);

    // Natural `GameOverScreen` completion (`gameover_finished == true`) returns to Title.
    let eff_go_done = orch.step(
        &mut sim,
        &CampaignTickInput {
            gameover_finished: true,
            ..Default::default()
        },
        0.016,
    );
    assert!(eff_go_done.return_to_title);
}

#[test]
fn delayed_fade_in_option_integrates_with_enhanced_presets() {
    let mut cfg = sh2_core::config::AppConfig::default();
    cfg.apply_enhanced_preset(sh2_core::config::EnhancedPreset::Ps2Authentic);
    assert!(!cfg.game.enable_delayed_fade_in);
    assert_eq!(
        cfg.detect_enhanced_preset(),
        sh2_core::config::EnhancedPreset::Ps2Authentic
    );

    cfg.game.enable_delayed_fade_in = true;
    assert_eq!(
        cfg.detect_enhanced_preset(),
        sh2_core::config::EnhancedPreset::Custom
    );

    cfg.apply_enhanced_preset(sh2_core::config::EnhancedPreset::Sh2ee);
    assert!(cfg.game.enable_delayed_fade_in);
    assert_eq!(
        cfg.detect_enhanced_preset(),
        sh2_core::config::EnhancedPreset::Sh2ee
    );
}

#[test]
fn test_sh2_150_fmv_exit_and_skip_fade_envelopes() {
    use sh2_core::campaign::{FadeDirection, FmvExitState};

    // 1. Real retail `toilet.bik` end-to-end decode to true EOF -> `first_toilet` fade-in
    //    (SH2:EE `DelayedFadeIn.cpp` `-0.133334f` black hold vs strict Vanilla PS2 `0.0 -> 1.0`).
    let resolver = sh2_assets::AssetPathResolver::resolve();
    let retail_toilet = [
        resolver.game_root.join("sh2e/movie/toilet.bik"),
        resolver.game_root.join("data/movie/toilet.bik"),
    ]
    .into_iter()
    .find(|p| p.exists());

    let mut decoded_frames = 0u32;
    if let Some(ref toilet_path) = retail_toilet {
        let mut stream = sh2_assets::formats::bink::BinkVideoStream::open(toilet_path)
            .expect("retail toilet.bik should open cleanly");
        while stream.next_frame().is_some() {
            decoded_frames += 1;
        }
        assert!(
            decoded_frames >= 550,
            "retail toilet.bik must decode full movie to true EOF, got only {decoded_frames} frames"
        );
    }

    for delayed_fade in [true, false] {
        let mut sim = SimulationCore::new(ScenarioKind::LetterFromSilentHeaven);
        let mut orch = CampaignOrchestrator::new_game(
            ScenarioKind::LetterFromSilentHeaven,
            ActionDifficulty::Normal,
            RiddleDifficulty::Normal,
            OutdoorStreamingMode::ClassicPs2LoadBg2x2,
            delayed_fade,
        );
        // Drive Prologue -> RoomLoading -> automatic `toilet` FmvPlayback
        for _ in 0..16 {
            let eff = orch.step(
                &mut sim,
                &CampaignTickInput {
                    prefer_sh2ee: delayed_fade,
                    ..Default::default()
                },
                1.0 / 60.0,
            );
            if eff.load_room.is_some() {
                orch.notify_room_assets_loaded();
            }
            if matches!(orch.phase, CampaignPhase::FmvPlayback { .. }) {
                break;
            }
        }
        assert!(matches!(
            orch.phase,
            CampaignPhase::FmvPlayback {
                movie_id: "toilet",
                exit_state: FmvExitState::Playing,
                ..
            }
        ));

        // Let the initial fade-in finish so we are clearly visible during FMV playback
        for _ in 0..90 {
            let _ = orch.step(&mut sim, &CampaignTickInput::default(), 1.0 / 60.0);
        }
        assert!(orch.fade.black_alpha() < 0.01);

        // Natural EOF hands off seamlessly to preloaded `first_toilet` DramaDemo without an
        // extra 0.83s black fade-in (`SLUS_202.28` `gamemain.c:593-610` & SH2:EE).
        let eff_eof = orch.step(
            &mut sim,
            &CampaignTickInput {
                fmv_finished: true,
                prefer_sh2ee: delayed_fade,
                ..Default::default()
            },
            1.0 / 60.0,
        );
        assert!(matches!(
            orch.phase,
            CampaignPhase::DramaDemo { demo_no, .. } if demo_no == u32::from(CS_INTRO_BATHROOM_DEMO_NO)
        ));
        assert_eq!(eff_eof.fade_alpha, 0.0);

        // Standalone FMV (no chained `post_demo`) returning directly to `ActiveGameplay`
        // starts `FadeDirection::FadeInFromBlack` (respecting `delayed_fade_in_fix`).
        let mut dummy_eff = sh2_core::campaign::CampaignEffects::default();
        orch.start_fmv(
            FmvTrigger {
                movie_id: "murder",
                post_stage: None,
                post_pos: None,
                post_yaw: None,
                post_demo: None,
                post_fmv: None,
                audio_track: None,
                post_ending_stage: None,
                completion_flag: None,
                chain_cursor: 0,
            },
            &mut dummy_eff,
        );
        let eff_gameplay_eof = orch.step(
            &mut sim,
            &CampaignTickInput {
                fmv_finished: true,
                prefer_sh2ee: delayed_fade,
                ..Default::default()
            },
            1.0 / 60.0,
        );
        assert_eq!(orch.phase, CampaignPhase::ActiveGameplay);
        assert_eq!(orch.fade.direction, FadeDirection::FadeInFromBlack);
        assert_eq!(eff_gameplay_eof.fade_alpha, 1.0);

        // After 1 tick (1/60s): SH2:EE delayed fade-in still holds black (`-0.133334 + 0.02 < 0`),
        // while strict Vanilla PS2 immediately starts ramping down (`1.0 - 0.02 = 0.98`).
        let eff_t1 = orch.step(&mut sim, &CampaignTickInput::default(), 1.0 / 60.0);
        if delayed_fade {
            assert_eq!(
                eff_t1.fade_alpha, 1.0,
                "SH2:EE DelayedFadeIn must hold black for ~4 frames"
            );
        } else {
            assert!(
                eff_t1.fade_alpha < 0.99,
                "Vanilla PS2 fade-in must ramp immediately"
            );
        }
        // After ~1.2s total, fade-in completes cleanly to transparent
        for _ in 0..75 {
            let _ = orch.step(&mut sim, &CampaignTickInput::default(), 1.0 / 60.0);
        }
        assert_eq!(orch.fade.black_alpha(), 0.0);
    }

    // 2. Mid-FMV skip (`cancel_pressed`) fades smoothly to black (`FadingOutSkip`) before
    //    handing off to `ActiveGameplay` with a fresh `FadeInFromBlack` (zero hard pop).
    let mut sim = SimulationCore::new(ScenarioKind::LetterFromSilentHeaven);
    let mut orch = CampaignOrchestrator::new_game(
        ScenarioKind::LetterFromSilentHeaven,
        ActionDifficulty::Normal,
        RiddleDifficulty::Normal,
        OutdoorStreamingMode::ClassicPs2LoadBg2x2,
        true,
    );
    for _ in 0..16 {
        let eff = orch.step(&mut sim, &CampaignTickInput::default(), 1.0 / 60.0);
        if eff.load_room.is_some() {
            orch.notify_room_assets_loaded();
        }
        if matches!(orch.phase, CampaignPhase::FmvPlayback { .. }) {
            break;
        }
    }
    for _ in 0..90 {
        let _ = orch.step(&mut sim, &CampaignTickInput::default(), 1.0 / 60.0);
    }
    assert_eq!(orch.fade.black_alpha(), 0.0);

    // Press Cancel mid-FMV -> must enter FadingOutSkip, NOT hard-pop to ActiveGameplay
    let eff_skip = orch.step(
        &mut sim,
        &CampaignTickInput {
            cancel_pressed: true,
            ..Default::default()
        },
        1.0 / 60.0,
    );
    assert!(matches!(
        orch.phase,
        CampaignPhase::FmvPlayback {
            movie_id: "toilet",
            exit_state: FmvExitState::FadingOutSkip,
            ..
        }
    ));
    assert_eq!(orch.fade.direction, FadeDirection::FadeOutToBlack);
    assert!(!eff_skip.allow_gameplay_sim);

    // Advance fade-out at PS2_DEFAULT_FADE_SPEED (1.2/s => ~0.833s = 50 ticks @ 60 Hz)
    let mut handed_off = false;
    for _ in 0..60 {
        let eff = orch.step(&mut sim, &CampaignTickInput::default(), 1.0 / 60.0);
        if orch.phase == CampaignPhase::ActiveGameplay {
            assert_eq!(orch.fade.direction, FadeDirection::FadeInFromBlack);
            assert_eq!(eff.fade_alpha, 1.0);
            assert!(eff.allow_gameplay_sim);
            assert!(sim.scenario.flags.get(0x0020));
            handed_off = true;
            break;
        }
    }
    assert!(
        handed_off,
        "FadingOutSkip must hand off to ActiveGameplay once fade reaches black"
    );
}
