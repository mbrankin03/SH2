//! Deterministic unit tests ensuring `carsol.tex` interactive cutaway cursors never render over
//! the 3D scene before a cutaway mounts or during entry/exit fades (`SH2-455`).
//!
//! Covers all fade phases against `SLUS_202.28` `EvSubFileLoadAndFadeOut` (`0x001ac780`),
//! `EvSubPictureDisplay` (`0x001aca00`), and `sh2pc.exe` `FUN_0058ea10` (`0x0058ea10`:
//! `if (DAT_01f7a948 == 8) { FUN_004a2a50(4); }`).

use super::super::cutaway::{resolve_cutaway_cursor, should_render_cutaway_cursor};
use sh2_core::campaign::state::CutawayFadeState;
use sh2_core::campaign::{
    CampaignOrchestrator, CampaignPhase, CampaignTickInput, ScreenFadeState, PS2_DEFAULT_FADE_SPEED,
};
use sh2_core::config::OutdoorStreamingMode;
use sh2_core::events::stage_programs::ActivePuzzleHudSnapshot;
use sh2_core::scenario::ScenarioKind;
use sh2_core::world::{ElevatorFloor, ElevatorKind, MultiFloorElevatorPanel};
use sh2_core::SimulationCore;
use sh2_ui::{draw_elevator_panel_hud, draw_puzzle_hud, CutawayCursorRect, TextRasterizer};

#[test]
fn cutaway_cursor_gate_rejects_every_unsettled_phase() {
    // 1. Entry fade-out (`FadingOutToCutaway`): cutaway picture cleared while 3D scene fades out.
    assert!(!should_render_cutaway_cursor(false, false, false, 0.0));
    assert!(!should_render_cutaway_cursor(false, true, false, 0.0));
    assert!(!should_render_cutaway_cursor(false, true, true, 0.0));

    // 2. Fade-in to cutaway (`has_cutaway = true`, `fade.is_fully_clear() = false`).
    assert!(!should_render_cutaway_cursor(true, false, true, 0.0));

    // 3. Exit fade-out (`FadingOutToGameplay`, `cutaway_fade_idle = false`).
    assert!(!should_render_cutaway_cursor(true, true, false, 0.0));
    assert!(!should_render_cutaway_cursor(true, false, false, 0.0));

    // 4. Active drama cutscene fade (`drama_fade_alpha > 0.005`).
    assert!(!should_render_cutaway_cursor(true, true, true, 0.01));
    assert!(!should_render_cutaway_cursor(true, true, true, 1.0));

    // 5. Settled cutaway (`DAT_01f7a948 == 8`): picture mounted, fade clear, cutaway_fade idle.
    assert!(should_render_cutaway_cursor(true, true, true, 0.0));
    assert!(should_render_cutaway_cursor(true, true, true, 0.005));
}

#[test]
fn hospital_otherworld_elevator_fade_lifecycle_gates_cursor_until_settled() {
    let mut sim = SimulationCore::new(ScenarioKind::LetterFromSilentHeaven);
    sim.scenario.current_stage = 26;
    sim.scenario.current_room = "hp158".to_string();

    let mut orch = CampaignOrchestrator::from_saved_stage(
        26,
        Some("hp158".to_string()),
        [-20300.0, 0.0, -300250.0],
        0.0,
        OutdoorStreamingMode::ClassicPs2LoadBg2x2,
        false,
    );
    for _ in 0..120 {
        let eff = orch.step(&mut sim, &CampaignTickInput::default(), 1.0 / 60.0);
        if eff.load_room.is_some() {
            orch.notify_room_assets_loaded();
        }
        if matches!(orch.phase, CampaignPhase::ActiveGameplay) {
            break;
        }
    }
    assert!(matches!(orch.phase, CampaignPhase::ActiveGameplay));

    // Trigger Stage 26 #5 (`hp158` Brookhaven Otherworld Elevator, `hsp_p_h_elevator_2`).
    sim.scenario.prog_runner.start(26, 5, 0);
    let _ = orch.step(&mut sim, &CampaignTickInput::default(), 1.0 / 60.0);
    assert!(
        sim.scenario.active_elevator.is_some(),
        "Stage 26 #5 must populate active_elevator immediately on step 0"
    );
    assert!(
        matches!(
            orch.cutaway_fade,
            CutawayFadeState::FadingOutToCutaway { .. }
        ),
        "Must enter FadingOutToCutaway before revealing hsp_p_h_elevator_2"
    );
    assert!(
        sim.scenario.cutaway_overlay.active_picture().is_none(),
        "Cutaway picture must stay hidden during 3D fade-out"
    );
    assert!(
        !should_render_cutaway_cursor(
            sim.scenario.cutaway_overlay.active_picture().is_some(),
            orch.fade.is_fully_clear(),
            matches!(orch.cutaway_fade, CutawayFadeState::Idle),
            0.0,
        ),
        "Cursor MUST stay hidden on FadingOutToCutaway (hp158 regression)"
    );

    // Advance into cutaway fade-in (`has_cutaway = true`, `!fade.is_fully_clear()`).
    let mut saw_fade_in = false;
    for _ in 0..120 {
        let _ = orch.step(&mut sim, &CampaignTickInput::default(), 1.0 / 60.0);
        let has_cut = sim.scenario.cutaway_overlay.active_picture().is_some();
        let clear = orch.fade.is_fully_clear();
        let idle = matches!(orch.cutaway_fade, CutawayFadeState::Idle);
        if has_cut && !clear {
            saw_fade_in = true;
            assert!(
                !should_render_cutaway_cursor(has_cut, clear, idle, 0.0),
                "Cursor MUST stay hidden during cutaway fade-in"
            );
        }
        if has_cut && clear && idle {
            break;
        }
    }
    assert!(saw_fade_in, "Expected to observe cutaway fade-in phase");
    assert_eq!(
        sim.scenario.cutaway_overlay.active_picture(),
        Some("hsp_p_h_elevator_2")
    );
    assert!(should_render_cutaway_cursor(
        true,
        orch.fade.is_fully_clear(),
        matches!(orch.cutaway_fade, CutawayFadeState::Idle),
        0.0,
    ));

    // Cancel exits via FadingOutToGameplay — cursor must hide immediately.
    let cancel_in = CampaignTickInput {
        cancel_pressed: true,
        ..CampaignTickInput::default()
    };
    let _ = orch.step(&mut sim, &cancel_in, 1.0 / 60.0);
    assert!(matches!(
        orch.cutaway_fade,
        CutawayFadeState::FadingOutToGameplay { .. }
    ));
    assert!(!should_render_cutaway_cursor(
        sim.scenario.cutaway_overlay.active_picture().is_some(),
        orch.fade.is_fully_clear(),
        matches!(orch.cutaway_fade, CutawayFadeState::Idle),
        0.0,
    ));
}

#[test]
fn cursor_requires_explicit_rect_and_draws_for_all_ten_cursor_cutaways_when_settled() {
    let mut fade = ScreenFadeState::new_clear();
    fade.start_fade_out(PS2_DEFAULT_FADE_SPEED);
    assert!(!fade.is_fully_clear());
    assert!(!should_render_cutaway_cursor(
        true,
        fade.is_fully_clear(),
        true,
        0.0,
    ));

    // Synthetic 256x128 opaque white carsol sheet to verify draw output with Some(rect).
    let carsol_rgba = vec![255u8; 256 * 128 * 4];
    let rect = CutawayCursorRect::for_ps2_4x3_viewport(640, 480);

    // 4 elevator cursor cutaways + 6 puzzle cursor cutaways = 10 total `FUN_004a2a50` cutaways.
    let elevators = [
        MultiFloorElevatorPanel::new(ElevatorKind::HospitalNormal, ElevatorFloor::Floor1, false),
        MultiFloorElevatorPanel::new(
            ElevatorKind::HospitalOtherworld,
            ElevatorFloor::Floor1,
            false,
        ),
        MultiFloorElevatorPanel::new(ElevatorKind::HotelEmployee, ElevatorFloor::Floor1, false),
        MultiFloorElevatorPanel::new(ElevatorKind::HotelEmployee, ElevatorFloor::Floor2, false),
    ];
    for panel in &elevators {
        assert_eq!(
            resolve_cutaway_cursor(true, Some(panel), None),
            None,
            "resolve_cutaway_cursor must reject missing rect for elevator {:?}",
            panel.kind
        );
        let mut rast = TextRasterizer::new(640, 480);
        let (p, r) = resolve_cutaway_cursor(
            should_render_cutaway_cursor(true, true, true, 0.0),
            Some(panel),
            Some(rect),
        )
        .expect("settled elevator cutaway with rect must resolve cursor");
        draw_elevator_panel_hud(p, Some((&carsol_rgba, 256, 128)), Some(r), &mut rast);
        assert!(
            rast.pixels.as_chunks::<4>().0.iter().any(|px| px[3] > 0),
            "Settled elevator {:?} cutaway must draw carsol pointer with Some(rect)",
            panel.kind
        );
    }

    let puzzles = [
        ActivePuzzleHudSnapshot::CoinDesk {
            cursor_slot: 0,
            selected_coin_id: 50,
            placed: [0; 5],
        },
        ActivePuzzleHudSnapshot::LouiseBox {
            wheel_mode: false,
            cursor: 0,
            keypad_digits: [0; 4],
            wheels: [1; 4],
            locks_open: [false; 4],
        },
        ActivePuzzleHudSnapshot::HospitalKeypad {
            cursor: 0,
            digits: [0; 4],
        },
        ActivePuzzleHudSnapshot::QuizChest {
            row: 0,
            col: 0,
            answers: [0; 3],
        },
        ActivePuzzleHudSnapshot::RoachKeypad {
            cursor: 0,
            entered_len: 0,
            lit_buttons: [0, 1, 2],
        },
        ActivePuzzleHudSnapshot::BriefcaseDrums {
            cursor: 0,
            letters: *b"AAAA",
            hint_word: None,
        },
    ];
    for snap in &puzzles {
        let mut rast_none = TextRasterizer::new(640, 480);
        let resolved_none = resolve_cutaway_cursor(
            should_render_cutaway_cursor(true, true, true, 0.0),
            Some(snap),
            None,
        );
        assert_eq!(resolved_none, None);
        if let Some((s, r)) = resolved_none {
            draw_puzzle_hud(s, Some((&carsol_rgba, 256, 128)), Some(r), &mut rast_none);
        }
        assert!(
            rast_none
                .pixels
                .as_chunks::<4>()
                .0
                .iter()
                .all(|p| p[3] == 0),
            "Missing cutaway_cursor_rect must emit zero cursor pixels"
        );

        let mut rast_some = TextRasterizer::new(640, 480);
        let (s, r) = resolve_cutaway_cursor(
            should_render_cutaway_cursor(true, true, true, 0.0),
            Some(snap),
            Some(rect),
        )
        .expect("settled puzzle cutaway with rect must resolve cursor");
        draw_puzzle_hud(s, Some((&carsol_rgba, 256, 128)), Some(r), &mut rast_some);
        assert!(
            rast_some.pixels.as_chunks::<4>().0.iter().any(|p| p[3] > 0),
            "Settled puzzle {snap:?} cutaway must draw carsol pointer with Some(rect)"
        );
    }
}
