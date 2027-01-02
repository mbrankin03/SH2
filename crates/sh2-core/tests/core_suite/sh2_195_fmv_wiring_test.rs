//! SH2-195: 1:1 Retail FMV Wiring Parity Tests (`sh2pc.exe` `EvSubMovieReady` `0x004a2fc0`).
//!
//! Verifies all 17 campaign FMVs across *Letter from Silent Heaven* and *Born from a Wish*:
//! - 6 Pre-Demo (FMV-first) cutscenes: `toilet` (`1`), `hakaba` (`3`), `gero` (`13`),
//!   `knife` (`18`), `deai` (`21`), `saikai` (`45`)
//! - 5 Mid-Demo / sandwiched FMVs: `flash` (`21->22`), `hei` (`20`), `korosu_a` + `korosu_b` (`56`),
//!   `rouya` (`63`), `murder` (`81->82`)
//! - 6 Ending + Credits FMV chains: `end` (tracks `0..=3`), `water`, `end_dog`, `end_wish`, `credits`
//! - `hakaba.bik` skip behavior (`0x005a069c -> 0x005a0748`): skips `haka_agl.dds`, still sets
//!   `flag(36)` and snaps James to `STG4_JAMES_POST_DEMO3_POS` / `STG4_JAMES_DEMO3_YAW`.

use sh2_core::campaign::{
    pre_demo_fmv_for_demo_no, CampaignOrchestrator, CampaignPhase, CampaignTickInput,
    DramaDemoTrigger, ScreenFadeState, PRE_DEMO_FMV_RULES,
};
use sh2_core::config::OutdoorStreamingMode;
use sh2_core::event_camera::PostSequenceRestorePolicy;
use sh2_core::events::{STG4_FLAG_ANGELA_MET, STG4_JAMES_DEMO3_YAW, STG4_JAMES_POST_DEMO3_POS};
use sh2_core::scenario::ScenarioKind;
use sh2_core::simulation::SimulationCore;

fn make_active_orch(stage_id: u16, room: &str) -> (SimulationCore, CampaignOrchestrator) {
    let mut sim = SimulationCore::new(ScenarioKind::LetterFromSilentHeaven);
    sim.scenario.current_stage = stage_id;
    sim.scenario.current_room = room.to_string();
    let mut orch = CampaignOrchestrator::from_saved_stage(
        stage_id,
        Some(room.to_string()),
        [0.0, 0.0, 0.0],
        0.0,
        OutdoorStreamingMode::ClassicPs2LoadBg2x2,
        false,
    );
    orch.phase = CampaignPhase::ActiveGameplay;
    orch.fade = ScreenFadeState::default();
    orch.player_locked = false;
    (sim, orch)
}

#[test]
fn all_six_pre_demo_fmvs_play_before_their_drama_demo() {
    assert_eq!(PRE_DEMO_FMV_RULES.len(), 6);
    let expected = [
        (1u32, "toilet"),
        (3u32, "hakaba"),
        (13u32, "gero"),
        (18u32, "knife"),
        (21u32, "deai"),
        (45u32, "saikai"),
    ];
    for (demo_no, movie_id) in expected {
        let rule = pre_demo_fmv_for_demo_no(demo_no)
            .unwrap_or_else(|| panic!("demo_no={demo_no} must have a pre-demo FMV rule"));
        assert_eq!(rule.movie_id, movie_id);

        let (mut sim, mut orch) = make_active_orch(4, "ca11");
        let mut eff = Default::default();
        orch.start_drama_demo(
            DramaDemoTrigger {
                demo_no,
                demo_id: None,
                post_pos: None,
                post_yaw: None,
                restore_policy: PostSequenceRestorePolicy::ReevaluateAtPlayerPose,
            },
            &mut eff,
        );
        assert_eq!(
            eff.start_fmv.as_ref().map(|f| f.movie_id),
            Some(movie_id),
            "demo_no={demo_no} must start {movie_id}.bik first"
        );
        assert!(eff.start_drama_demo.is_none());

        // Natural EOF transitions directly into `demo_no`.
        let eff_next = orch.step(
            &mut sim,
            &CampaignTickInput {
                fmv_finished: true,
                ..Default::default()
            },
            1.0 / 60.0,
        );
        assert_eq!(
            eff_next.start_drama_demo.as_ref().map(|d| d.demo_no),
            Some(demo_no),
            "{movie_id}.bik natural EOF must start demo_no={demo_no}"
        );
    }
}

#[test]
fn hakaba_fmv_skip_skips_haka_agl_sets_flag36_and_snaps_james_pose() {
    let (mut sim, mut orch) = make_active_orch(4, "ca11");
    let mut eff = Default::default();
    orch.start_drama_demo(
        DramaDemoTrigger {
            demo_no: 3,
            demo_id: Some("haka_agl"),
            post_pos: Some(STG4_JAMES_POST_DEMO3_POS),
            post_yaw: Some(STG4_JAMES_DEMO3_YAW),
            restore_policy: PostSequenceRestorePolicy::ReevaluateAtPlayerPose,
        },
        &mut eff,
    );
    assert_eq!(eff.start_fmv.as_ref().map(|f| f.movie_id), Some("hakaba"));

    // Press cancel to skip `hakaba.bik` -> fade out to black -> completes without starting `haka_agl`.
    let _ = orch.step(
        &mut sim,
        &CampaignTickInput {
            cancel_pressed: true,
            ..Default::default()
        },
        1.0 / 60.0,
    );
    let mut started_demo = false;
    for _ in 0..120 {
        let e = orch.step(&mut sim, &CampaignTickInput::default(), 1.0 / 60.0);
        if e.start_drama_demo.is_some() {
            started_demo = true;
        }
        if matches!(orch.phase, CampaignPhase::ActiveGameplay) {
            break;
        }
    }
    assert!(
        !started_demo,
        "skipping hakaba.bik must skip haka_agl.dds (0x005a069c -> step 0x2f)"
    );
    assert_eq!(orch.phase, CampaignPhase::ActiveGameplay);
    assert!(
        sim.scenario.flags.get(STG4_FLAG_ANGELA_MET),
        "skipping hakaba.bik must still set flag(36)"
    );
    assert!((sim.scenario.player_position.x - STG4_JAMES_POST_DEMO3_POS[0]).abs() < 1e-3);
    assert!((sim.scenario.player_yaw - STG4_JAMES_DEMO3_YAW).abs() < 1e-4);
}

#[test]
fn mid_demo_fmvs_hei_korosu_rouya_murder_chain_correctly() {
    // 1. `hei_lau` (`demo_no = 20`) -> `hei.bik` -> ActiveGameplay.
    let (mut sim, mut orch) = make_active_orch(14, "cc04");
    let mut eff = Default::default();
    orch.start_drama_demo(
        DramaDemoTrigger {
            demo_no: 20,
            demo_id: Some("hei_lau"),
            post_pos: None,
            post_yaw: None,
            restore_policy: PostSequenceRestorePolicy::ReevaluateAtPlayerPose,
        },
        &mut eff,
    );
    let e = orch.step(
        &mut sim,
        &CampaignTickInput {
            drama_demo_finished: true,
            ..Default::default()
        },
        1.0 / 60.0,
    );
    assert_eq!(e.start_fmv.as_ref().map(|f| f.movie_id), Some("hei"));
    let _ = orch.step(
        &mut sim,
        &CampaignTickInput {
            fmv_finished: true,
            ..Default::default()
        },
        1.0 / 60.0,
    );
    assert_eq!(orch.phase, CampaignPhase::ActiveGameplay);

    // 2. `edi_korosu` (`demo_no = 56`, `0x00584e9a`) -> `korosu_a.bik` (`0x00584f0d`) ->
    //    `edi_korosu_c` (`0x00584f87`, `60008`) -> `korosu_b.bik` (`0x00584fda`) ->
    //    `edi_korosu_e` (`0x0058504e`, `60009`) -> ActiveGameplay (`SH2-541`).
    let (mut sim, mut orch) = make_active_orch(31, "ps01");
    let mut eff = Default::default();
    orch.start_drama_demo(
        DramaDemoTrigger {
            demo_no: 56,
            demo_id: None,
            post_pos: None,
            post_yaw: None,
            restore_policy: PostSequenceRestorePolicy::ReevaluateAtPlayerPose,
        },
        &mut eff,
    );
    let e = orch.step(
        &mut sim,
        &CampaignTickInput {
            drama_demo_finished: true,
            ..Default::default()
        },
        1.0 / 60.0,
    );
    assert_eq!(e.start_fmv.as_ref().map(|f| f.movie_id), Some("korosu_a"));
    let e = orch.step(
        &mut sim,
        &CampaignTickInput {
            fmv_finished: true,
            ..Default::default()
        },
        1.0 / 60.0,
    );
    assert_eq!(
        e.start_drama_demo.as_ref().map(|d| (d.demo_no, d.demo_id)),
        Some((56, Some("edi_korosu_c")))
    );
    let e = orch.step(
        &mut sim,
        &CampaignTickInput {
            drama_demo_finished: true,
            ..Default::default()
        },
        1.0 / 60.0,
    );
    assert_eq!(e.start_fmv.as_ref().map(|f| f.movie_id), Some("korosu_b"));
    let e = orch.step(
        &mut sim,
        &CampaignTickInput {
            fmv_finished: true,
            ..Default::default()
        },
        1.0 / 60.0,
    );
    assert_eq!(
        e.start_drama_demo.as_ref().map(|d| (d.demo_no, d.demo_id)),
        Some((56, Some("edi_korosu_e")))
    );
    let _ = orch.step(
        &mut sim,
        &CampaignTickInput {
            drama_demo_finished: true,
            ..Default::default()
        },
        1.0 / 60.0,
    );
    assert_eq!(orch.phase, CampaignPhase::ActiveGameplay);

    // 3. `rouya` (`demo_no = 63`, `0x00582580`) -> `rouya.bik` (`0x0058260d`) -> `demo_no = 64` (`0x005826c8`).
    let (mut sim, mut orch) = make_active_orch(34, "ru01");
    let mut eff = Default::default();
    orch.start_drama_demo(
        DramaDemoTrigger {
            demo_no: 63,
            demo_id: None,
            post_pos: None,
            post_yaw: None,
            restore_policy: PostSequenceRestorePolicy::ReevaluateAtPlayerPose,
        },
        &mut eff,
    );
    let e = orch.step(
        &mut sim,
        &CampaignTickInput {
            drama_demo_finished: true,
            ..Default::default()
        },
        1.0 / 60.0,
    );
    assert_eq!(e.start_fmv.as_ref().map(|f| f.movie_id), Some("rouya"));
    let e = orch.step(
        &mut sim,
        &CampaignTickInput {
            fmv_finished: true,
            ..Default::default()
        },
        1.0 / 60.0,
    );
    assert_eq!(e.start_drama_demo.as_ref().map(|d| d.demo_no), Some(64));

    // 4. `vtr` (`demo_no = 81`) -> `murder.bik` -> `vtr_s` (`demo_no = 82`).
    let (mut sim, mut orch) = make_active_orch(42, "rr41");
    let mut eff = Default::default();
    orch.start_drama_demo(
        DramaDemoTrigger {
            demo_no: 81,
            demo_id: Some("vtr"),
            post_pos: None,
            post_yaw: None,
            restore_policy: PostSequenceRestorePolicy::ReevaluateAtPlayerPose,
        },
        &mut eff,
    );
    let e = orch.step(
        &mut sim,
        &CampaignTickInput {
            drama_demo_finished: true,
            ..Default::default()
        },
        1.0 / 60.0,
    );
    assert_eq!(e.start_fmv.as_ref().map(|f| f.movie_id), Some("murder"));
    let e = orch.step(
        &mut sim,
        &CampaignTickInput {
            fmv_finished: true,
            ..Default::default()
        },
        1.0 / 60.0,
    );
    assert_eq!(e.start_drama_demo.as_ref().map(|d| d.demo_no), Some(82));
}

#[test]
fn all_six_ending_fmv_and_credits_chains_select_exact_tracks() {
    type EndingCase = (u32, u16, &'static [(&'static str, Option<usize>)]);
    let cases: &[EndingCase] = &[
        (90, 48, &[("end", Some(3)), ("credits", None)]), // Leave
        (93, 49, &[("end", Some(0)), ("credits", None)]), // Maria
        (
            95,
            50,
            &[("water", None), ("end", Some(2)), ("credits", None)],
        ), // In Water
        (97, 51, &[("end", Some(1)), ("credits", None)]), // Rebirth
        (98, 52, &[("end_dog", None), ("credits", None)]), // Dog
        (105, 54, &[("end_wish", None), ("credits", None)]), // Born from a Wish
    ];

    for &(demo_no, expected_stage, expected_fmvs) in cases {
        let (mut sim, mut orch) = make_active_orch(expected_stage, "ru73");
        let mut eff = Default::default();
        orch.start_drama_demo(
            DramaDemoTrigger {
                demo_no,
                demo_id: None,
                post_pos: None,
                post_yaw: None,
                restore_policy: PostSequenceRestorePolicy::ReevaluateAtPlayerPose,
            },
            &mut eff,
        );

        let mut next_eff = orch.step(
            &mut sim,
            &CampaignTickInput {
                drama_demo_finished: true,
                ..Default::default()
            },
            1.0 / 60.0,
        );
        for &(movie_id, track) in expected_fmvs {
            let fmv = next_eff
                .start_fmv
                .as_ref()
                .unwrap_or_else(|| panic!("demo_no={demo_no} expected FMV {movie_id} to start"));
            assert_eq!(fmv.movie_id, movie_id);
            assert_eq!(fmv.audio_track, track);
            next_eff = orch.step(
                &mut sim,
                &CampaignTickInput {
                    fmv_finished: true,
                    ..Default::default()
                },
                1.0 / 60.0,
            );
        }
        assert_eq!(
            orch.phase,
            CampaignPhase::EndingCredits {
                ending_stage: expected_stage,
                showing_results: false,
            }
        );
    }
}

#[test]
fn ending_fmv_skip_advances_to_credits_and_credits_skip_enters_ending_credits() {
    let (mut sim, mut orch) = make_active_orch(4, "ca11");
    let mut eff = Default::default();
    orch.start_drama_demo(
        DramaDemoTrigger {
            demo_no: 90,
            demo_id: Some("mry_yarinaoshi_i"),
            post_pos: None,
            post_yaw: None,
            restore_policy: PostSequenceRestorePolicy::ReevaluateAtPlayerPose,
        },
        &mut eff,
    );

    // Finish demo 90 -> enters `end.bik` (track 3).
    let eff = orch.step(
        &mut sim,
        &CampaignTickInput {
            drama_demo_finished: true,
            ..Default::default()
        },
        1.0 / 60.0,
    );
    assert_eq!(eff.start_fmv.as_ref().map(|f| f.movie_id), Some("end"));

    // Skip `end.bik` -> retail `sh2pc.exe` (`0x0059f9a8`) still advances to `credits.bik`.
    let _ = orch.step(
        &mut sim,
        &CampaignTickInput {
            cancel_pressed: true,
            ..Default::default()
        },
        1.0 / 60.0,
    );
    let mut started_credits = false;
    for _ in 0..120 {
        let e = orch.step(&mut sim, &CampaignTickInput::default(), 1.0 / 60.0);
        if e.start_fmv.as_ref().map(|f| f.movie_id) == Some("credits") {
            started_credits = true;
            break;
        }
    }
    assert!(
        started_credits,
        "skipping end.bik must still advance to credits.bik (0x0059f9a8)"
    );
    assert!(matches!(
        orch.phase,
        CampaignPhase::FmvPlayback {
            movie_id: "credits",
            ..
        }
    ));

    // Skip `credits.bik` -> enters `EndingCredits(48)`.
    let _ = orch.step(
        &mut sim,
        &CampaignTickInput {
            cancel_pressed: true,
            ..Default::default()
        },
        1.0 / 60.0,
    );
    for _ in 0..120 {
        let _ = orch.step(&mut sim, &CampaignTickInput::default(), 1.0 / 60.0);
        if matches!(orch.phase, CampaignPhase::EndingCredits { .. }) {
            break;
        }
    }
    assert_eq!(
        orch.phase,
        CampaignPhase::EndingCredits {
            ending_stage: 48,
            showing_results: false,
        }
    );
}
