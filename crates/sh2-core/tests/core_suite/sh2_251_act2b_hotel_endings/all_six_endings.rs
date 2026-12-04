//! Automated All-6-Endings (`0x01..=0x20`) & Rooftop Final Boss (`Stages 48..=52`)
//! end-to-end verification suite (`SH2-251`).

use sh2_core::ai::AiBossEvents;
use sh2_core::campaign::{CampaignPhase, CampaignTickInput};
use sh2_core::cutscene::{find_drama_demo_by_no, ACT2B_DRAMA_DEMO_CATALOG};
use sh2_core::endings::UFO_TEXTURE_PATHS;
use sh2_core::events::STG3_FLAG_EXTRA_DEMO_REQ;

use super::{make_stage_orch, DT_60HZ};

/// Helper: runs a terminal epilogue `ev_prog` (`stage`, `prog_no`), steps through its `DramaDemo`
/// and every chained `.bik` FMV, and asserts the orchestrator enters `EndingCredits { ending_stage }`.
fn verify_epilogue_chain_to_credits(
    stage_id: u16,
    room_id: &str,
    prog_no: u8,
    setup: impl FnOnce(&mut sh2_core::simulation::SimulationCore),
    expected_demo: u32,
    expected_fmvs: &[(&str, Option<usize>)],
    expected_ending_stage: u16,
) {
    let (mut sim, mut orch) = make_stage_orch(stage_id, room_id);
    if matches!(orch.phase, CampaignPhase::DramaDemo { .. }) {
        // Stage 3 `ob01` auto-plays `tenbou` (`demo 2`) unless `flag 33` was already set earlier
        // in the campaign; finish it to settle into `ActiveGameplay`.
        let _ = orch.step(
            &mut sim,
            &CampaignTickInput {
                drama_demo_finished: true,
                ..Default::default()
            },
            DT_60HZ,
        );
    }
    assert_eq!(orch.phase, CampaignPhase::ActiveGameplay);
    setup(&mut sim);

    sim.scenario.prog_runner.start(stage_id as u8, prog_no, 0);
    let eff = orch.step(&mut sim, &CampaignTickInput::default(), DT_60HZ);
    assert_eq!(
        eff.start_drama_demo.as_ref().map(|d| d.demo_no),
        Some(expected_demo),
        "Stage {stage_id} #{prog_no} must start epilogue demo {expected_demo}"
    );

    let mut next_eff = orch.step(
        &mut sim,
        &CampaignTickInput {
            drama_demo_finished: true,
            ..Default::default()
        },
        DT_60HZ,
    );
    for &(movie_id, track) in expected_fmvs {
        let fmv = next_eff.start_fmv.as_ref().unwrap_or_else(|| {
            panic!("Stage {stage_id} #{prog_no} expected chained FMV {movie_id}")
        });
        assert_eq!(fmv.movie_id, movie_id);
        assert_eq!(fmv.audio_track, track);
        next_eff = orch.step(
            &mut sim,
            &CampaignTickInput {
                fmv_finished: true,
                ..Default::default()
            },
            DT_60HZ,
        );
    }
    assert_eq!(
        orch.phase,
        CampaignPhase::EndingCredits {
            ending_stage: expected_ending_stage,
            showing_results: false,
        }
    );

    // Confirm Credits -> Results -> Return to Title.
    let _ = orch.step(
        &mut sim,
        &CampaignTickInput {
            action_pressed: true,
            ..Default::default()
        },
        DT_60HZ,
    );
    assert_eq!(
        orch.phase,
        CampaignPhase::EndingCredits {
            ending_stage: expected_ending_stage,
            showing_results: true,
        }
    );
    let exit_eff = orch.step(
        &mut sim,
        &CampaignTickInput {
            action_pressed: true,
            ..Default::default()
        },
        DT_60HZ,
    );
    assert!(exit_eff.return_to_title);
}

#[test]
fn stages_48_to_52_enter_active_gameplay_and_mary_boss_sets_flags_506_and_508() {
    // Verify `connect.rs` no longer short-circuits Stages 48..=52 straight to `EndingCredits`.
    for (stage_id, room_id, pre_boss_demo) in [
        (48u16, "ru73", Some(88u32)),
        (49, "ru73", Some(91)),
        (50, "ru73", Some(94)),
        (51, "ru73", Some(96)),
        (52, "qp05", None),
    ] {
        let (mut sim, mut orch) = make_stage_orch(stage_id, room_id);
        assert_eq!(
            orch.phase,
            CampaignPhase::ActiveGameplay,
            "Stage {stage_id} must enter ActiveGameplay, not skip to EndingCredits"
        );

        if let Some(demo_no) = pre_boss_demo {
            // Run pre-boss cutscene `#1` and verify finishing it returns to `ActiveGameplay`
            // (so the Mary/Maria Final Boss fight is playable, never skipped).
            sim.scenario.prog_runner.start(stage_id as u8, 1, 505);
            let eff = orch.step(&mut sim, &CampaignTickInput::default(), DT_60HZ);
            assert_eq!(
                eff.start_drama_demo.as_ref().map(|d| d.demo_no),
                Some(demo_no)
            );
            let _ = orch.step(
                &mut sim,
                &CampaignTickInput {
                    drama_demo_finished: true,
                    ..Default::default()
                },
                DT_60HZ,
            );
            assert_eq!(
                orch.phase,
                CampaignPhase::ActiveGameplay,
                "Finishing pre-boss demo {demo_no} on Stage {stage_id} must return to ActiveGameplay"
            );

            // Verify Mary Boss Phase 1 & Phase 2 completion signals raise retail flags 506 & 508.
            sim.scenario.apply_boss_events(&AiBossEvents {
                mary_phase1_cleared: true,
                ..Default::default()
            });
            assert!(sim.scenario.flags.get(506));
            assert!(!sim.scenario.flags.get(508));

            sim.scenario.apply_boss_events(&AiBossEvents {
                mary_ending_triggered: true,
                ..Default::default()
            });
            assert!(sim.scenario.flags.get(508));
        }
    }
}

#[test]
fn all_six_main_endings_reach_ending_credits_with_zero_softlocks() {
    // 1. Leave Ending (`0x01`): Stage 4 #6 (`demo 90` -> `end.bik` track 3 -> `credits.bik` -> Stage 48).
    verify_epilogue_chain_to_credits(
        4,
        "ca11",
        6,
        |sim| sim.scenario.flags.set(512, true),
        90,
        &[("end", Some(3)), ("credits", None)],
        48,
    );

    // 2. Maria Ending (`0x02`): Stage 3 #6 (`demo 93` -> `end.bik` track 0 -> `credits.bik` -> Stage 49).
    verify_epilogue_chain_to_credits(
        3,
        "ob01",
        6,
        |sim| sim.scenario.flags.set(STG3_FLAG_EXTRA_DEMO_REQ, true),
        93,
        &[("end", Some(0)), ("credits", None)],
        49,
    );

    // 3. In Water Ending (`0x04`): Stage 50 #4 (`demo 95` -> `water.bik` -> `end.bik` track 2 -> `credits.bik` -> Stage 50).
    verify_epilogue_chain_to_credits(
        50,
        "ru73",
        4,
        |_| {},
        95,
        &[("water", None), ("end", Some(2)), ("credits", None)],
        50,
    );

    // 4. Rebirth Ending (`0x08`): Stage 38 #4 (`0x0057ddc0`, `demo 97` -> `end.bik` track 1 -> `credits.bik` -> Stage 51).
    verify_epilogue_chain_to_credits(
        38,
        "cd01",
        4,
        |_| {},
        97,
        &[("end", Some(1)), ("credits", None)],
        51,
    );

    // 5. Dog Ending (`0x10`): Stage 52 #1 (`demo 98` -> `end_dog.bik` -> `credits.bik` -> Stage 52).
    verify_epilogue_chain_to_credits(
        52,
        "qp05",
        1,
        |_| {},
        98,
        &[("end_dog", None), ("credits", None)],
        52,
    );

    // 6. UFO Ending (`0x20`): Stage 42 #5 (`EvProgUfoMado` 35-slide comic -> `EndingCredits(42)`).
    let (mut sim, mut orch) = make_stage_orch(42, "rr91");
    sim.scenario.prog_runner.start(42, 5, 0);
    // Step 0 starts UfoSlideShowPlayer.
    let eff = orch.step(&mut sim, &CampaignTickInput::default(), DT_60HZ);
    assert!(eff.sound_effects.contains(&0xeafc));
    assert!(sim.scenario.prog_runner.ufo_slideshow().is_some());
    // Advance full 35-slide slideshow (~85s total) until completion triggers EndingCredits(42).
    for _ in 0..100 {
        let _ = orch.step(&mut sim, &CampaignTickInput::default(), 1.0);
        if matches!(orch.phase, CampaignPhase::EndingCredits { .. }) {
            break;
        }
    }
    assert_eq!(
        orch.phase,
        CampaignPhase::EndingCredits {
            ending_stage: 42,
            showing_results: false,
        }
    );
    // `sh2pc.exe` `0x00578ee2..0x00578ef3`: `EvProgUfoMado` sets retail `flag 727` (`0x01f7aa38 |= 0x800000`).
    assert!(
        sim.scenario.flags.get(727),
        "UFO ending must set retail flag 727"
    );
}

#[test]
fn act2b_retail_dds_mes_map_and_ufo_tex_assets_exist_and_parse() {
    let root = "../../Silent-Hill-2-Restless-Dreams_Win_EN_Full-Rip/Silent Hill 2";
    if !std::path::Path::new(&format!("{root}/data/demo/inu/end_inu.dds")).exists() {
        return;
    }

    // Verify every Act 2B / Ending catalog entry parses cleanly from retail disk.
    for entry in ACT2B_DRAMA_DEMO_CATALOG {
        assert!(find_drama_demo_by_no(entry.demo_no).is_some());
        let dds_bytes = std::fs::read(format!("{root}/{}", entry.dds_path))
            .unwrap_or_else(|e| panic!("Missing {}: {e}", entry.dds_path));
        let dds = sh2_assets::formats::demo::parse_demo_dds(&dds_bytes)
            .unwrap_or_else(|e| panic!("Failed to parse {}: {e}", entry.dds_path));
        assert!(dds.header.total_frames > 0, "{} has 0 frames", entry.id);

        let mes_bytes = std::fs::read(format!("{root}/{}", entry.mes_path))
            .unwrap_or_else(|e| panic!("Missing {}: {e}", entry.mes_path));
        let mes = sh2_assets::formats::mes::parse_mes(&mes_bytes)
            .unwrap_or_else(|e| panic!("Failed to parse {}: {e}", entry.mes_path));
        assert!(!mes.messages.is_empty());

        assert!(
            std::path::Path::new(&format!("{root}/data/{}", entry.stage_map_path)).exists(),
            "Missing stage map {}",
            entry.stage_map_path
        );
    }

    // Verify all 26 retail UFO slideshow `.tex` files exist on disk.
    for tex_path in UFO_TEXTURE_PATHS {
        assert!(
            std::path::Path::new(&format!("{root}/{tex_path}")).exists(),
            "Missing UFO texture {tex_path}"
        );
    }
}
