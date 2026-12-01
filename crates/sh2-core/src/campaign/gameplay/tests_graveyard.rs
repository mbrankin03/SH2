use crate::campaign::io::CampaignTickInput;
use crate::campaign::state::ScreenFadeState;
use crate::campaign::{CampaignOrchestrator, CampaignPhase};
use crate::config::OutdoorStreamingMode;
use crate::scenario::ScenarioKind;
use crate::simulation::SimulationCore;
use glam::Vec3;

/// Regression test for `SH2-191`: walking into any Stage 4 (`stg_forest.c`) Graveyard
/// Angela trigger polygon (`ACT1_FOREST_EVENT_LIST[12..=17]`, `0x008e6ff8`) must:
/// 1. Fire `ev_prog[2]` (`0x005a0570`) and transition to `CampaignPhase::DramaDemo { demo_no: 3 }`
///    with `event_engine` cleanly returned to `EventExecMode::Idle`,
/// 2. Keep `flag(36)` unset during playback so `EvBgmControl` (`0x005a0260`) stays on
///    Situation `4` (`forest/bgm_114_b.aix`),
/// 3. Commit `flag(36)`, snap James to `STG4_JAMES_POST_DEMO3_POS` / `STG4_JAMES_DEMO3_YAW`
///    (`0x005a07b6..0x005a07c1`), and return to `ActiveGameplay` on completion,
/// 4. Never re-trigger `demo_no = 3` on subsequent gameplay ticks (no infinite re-trigger loop).
#[test]
fn sh2_191_stage4_angela_graveyard_cutscene_triggers_once_and_does_not_loop() {
    use crate::events::engine::EventExecMode;
    use crate::events::stages_act1::act1_stage_descriptor;
    use crate::events::triggers::{decode_ev_pos_shape, EvPosShape};
    use crate::events::{
        STG4_ANGELA_GRAVE_DEMO_NO, STG4_FLAG_ANGELA_MET, STG4_JAMES_DEMO3_YAW,
        STG4_JAMES_POST_DEMO3_POS,
    };

    // Decode the centroid of retail trigger `ACT1_FOREST_EVENT_LIST[12]` (`0x008e6ff8`).
    let forest = act1_stage_descriptor(4).expect("Stage 4 Forest descriptor");
    let entry12 = forest.event_list[12];
    let shape12 = decode_ev_pos_shape(
        forest.ev_pos,
        entry12.ev_pos_offset(),
        entry12.shape_kind().expect("valid shape kind"),
    )
    .expect("decode ACT1_FOREST_EVENT_LIST[12] trigger polygon");
    let trigger_pos = match shape12 {
        EvPosShape::Triangle { y, vertices } => [
            (vertices[0][0] + vertices[1][0] + vertices[2][0]) / 3.0,
            y,
            (vertices[0][1] + vertices[1][1] + vertices[2][1]) / 3.0,
        ],
        EvPosShape::Quad { y, vertices } => [
            (vertices[0][0] + vertices[1][0] + vertices[2][0] + vertices[3][0]) * 0.25,
            y,
            (vertices[0][1] + vertices[1][1] + vertices[2][1] + vertices[3][1]) * 0.25,
        ],
        other => panic!("unexpected shape for ACT1_FOREST_EVENT_LIST[12]: {other:?}"),
    };

    let mut sim = SimulationCore::new(ScenarioKind::LetterFromSilentHeaven);
    sim.scenario.current_stage = 4;
    sim.scenario.current_room = "ca11".to_string();
    sim.snap_player_transform(Vec3::from_array(trigger_pos), 0.0);

    let mut orch = CampaignOrchestrator::from_saved_stage(
        4,
        Some("ca11".to_string()),
        trigger_pos,
        0.0,
        OutdoorStreamingMode::default(),
        false,
    );
    orch.phase = CampaignPhase::ActiveGameplay;
    orch.fade = ScreenFadeState::default();
    orch.player_locked = false;

    let idle = CampaignTickInput::default();

    // Tick 1: `EventCheck` matches `ACT1_FOREST_EVENT_LIST[12]` and starts `ev_prog[2]`.
    let _ = orch.step(&mut sim, &idle, 1.0 / 60.0);
    assert!(sim.scenario.prog_runner.is_running());

    // Tick 2: `ev_prog[2]` (`0x005a0570`) emits `hakaba.bik` FMV (`0x005a0638`) first with
    // `haka_agl` (`demo_no = 3`) chained as `post_demo`, AND `event_engine` returns to `Idle`.
    let eff_fmv = orch.step(&mut sim, &idle, 1.0 / 60.0);
    let fmv = eff_fmv
        .start_fmv
        .expect("ev_prog[2] must emit hakaba.bik FMV before haka_agl");
    assert_eq!(fmv.movie_id, "hakaba");
    assert_eq!(
        fmv.post_demo.as_ref().map(|d| d.demo_no),
        Some(STG4_ANGELA_GRAVE_DEMO_NO)
    );
    assert_eq!(
        orch.event_engine.step_state.ev_m_step,
        EventExecMode::Idle,
        "EventEngine must leave EventExecMode::Program when ev_prog[2] finishes"
    );
    assert!(matches!(
        orch.phase,
        CampaignPhase::FmvPlayback {
            movie_id: "hakaba",
            ..
        }
    ));

    // Tick 2b: `hakaba.bik` finishes naturally -> starts `haka_agl` (`demo_no = 3`).
    let eff_start = orch.step(
        &mut sim,
        &CampaignTickInput {
            fmv_finished: true,
            ..CampaignTickInput::default()
        },
        1.0 / 60.0,
    );
    let trigger = eff_start
        .start_drama_demo
        .expect("hakaba.bik EOF must emit start_drama_demo for haka_agl");
    assert_eq!(trigger.demo_no, STG4_ANGELA_GRAVE_DEMO_NO);
    assert_eq!(trigger.demo_id, Some("haka_agl"));
    assert!(matches!(
        orch.phase,
        CampaignPhase::DramaDemo {
            demo_no: STG4_ANGELA_GRAVE_DEMO_NO,
            ..
        }
    ));
    assert!(
        !sim.scenario.flags.get(STG4_FLAG_ANGELA_MET),
        "flag(36) must stay unset during playback so BGM Situation 4 stays active"
    );
    assert_eq!(
        eff_start.bgm_control_mask,
        Some(4),
        "Stage 4 EvBgmControl (0x005a0260) must return Situation 4 during demo_no = 3"
    );

    // Tick 3: Cutscene finishes -> sets `flag(36)`, snaps James to post-pose, returns to gameplay.
    let finish_input = CampaignTickInput {
        drama_demo_finished: true,
        ..CampaignTickInput::default()
    };
    let eff_done = orch.step(&mut sim, &finish_input, 1.0 / 60.0);
    assert!(matches!(orch.phase, CampaignPhase::ActiveGameplay));
    assert!(sim.scenario.flags.get(STG4_FLAG_ANGELA_MET));
    assert!(!orch.player_locked);
    assert!(eff_done.start_drama_demo.is_none());
    assert_eq!(
        sim.scenario.player_position.to_array(),
        STG4_JAMES_POST_DEMO3_POS
    );
    assert!((sim.scenario.player_yaw - STG4_JAMES_DEMO3_YAW).abs() < 1e-5);

    // Subsequent gameplay ticks at post-pose AND back inside the original trigger polygon
    // must NEVER re-trigger `demo_no = 3`.
    for tick in 0..10 {
        if tick == 5 {
            sim.snap_player_transform(Vec3::from_array(trigger_pos), 0.0);
        }
        let eff = orch.step(&mut sim, &idle, 1.0 / 60.0);
        assert!(
            eff.start_drama_demo.is_none(),
            "haka_agl re-triggered on post-cutscene tick {tick}"
        );
        assert!(
            matches!(orch.phase, CampaignPhase::ActiveGameplay),
            "campaign must stay in ActiveGameplay on tick {tick}, got {:?}",
            orch.phase
        );
    }
}

/// Regression test for `SH2-191` follow-up: Stage 4 post-cutscene Angela conversations
/// (`ev_prog[3]` `0x0059f4a0` -> `"haka_agl_h"` and `ev_prog[4]` `0x0059f5c0` -> `"haka_agl_i"`)
/// share `demo_no = 4` (`STG4_ANGELA_TALK_DEMO_NO`) and must emit distinct `demo_id`s, snap
/// James to their respective post-poses (`0x008e7700` / `0x008e7748`), and return cleanly to
/// `ActiveGameplay` without looping.
#[test]
fn sh2_191_stage4_angela_repeat_talk_disambiguates_haka_agl_h_and_i_without_looping() {
    use crate::events::engine::EventExecMode;
    use crate::events::{
        STG4_ANGELA_TALK_DEMO_NO, STG4_FLAG_ANGELA_MET, STG4_JAMES_POST_PROG3_POS,
        STG4_JAMES_POST_PROG3_YAW, STG4_JAMES_POST_PROG4_POS, STG4_JAMES_POST_PROG4_YAW,
    };

    for (prog_no, expected_id, expected_pos, expected_yaw) in [
        (
            3u8,
            "haka_agl_h",
            STG4_JAMES_POST_PROG3_POS,
            STG4_JAMES_POST_PROG3_YAW,
        ),
        (
            4u8,
            "haka_agl_i",
            STG4_JAMES_POST_PROG4_POS,
            STG4_JAMES_POST_PROG4_YAW,
        ),
    ] {
        let mut sim = SimulationCore::new(ScenarioKind::LetterFromSilentHeaven);
        sim.scenario.current_stage = 4;
        sim.scenario.current_room = "ca11".to_string();
        sim.scenario.flags.set(STG4_FLAG_ANGELA_MET, true);

        let mut orch = CampaignOrchestrator::from_saved_stage(
            4,
            Some("ca11".to_string()),
            expected_pos,
            expected_yaw,
            OutdoorStreamingMode::default(),
            false,
        );
        orch.phase = CampaignPhase::ActiveGameplay;
        orch.fade = ScreenFadeState::default();
        orch.player_locked = false;

        sim.scenario.prog_runner.start(4, prog_no, 0);
        let idle = CampaignTickInput::default();
        let eff_start = orch.step(&mut sim, &idle, 1.0 / 60.0);
        let trigger = eff_start
            .start_drama_demo
            .unwrap_or_else(|| panic!("ev_prog[{prog_no}] must emit start_drama_demo"));
        assert_eq!(trigger.demo_no, STG4_ANGELA_TALK_DEMO_NO);
        assert_eq!(trigger.demo_id, Some(expected_id));
        assert_eq!(orch.event_engine.step_state.ev_m_step, EventExecMode::Idle);

        let eff_done = orch.step(
            &mut sim,
            &CampaignTickInput {
                drama_demo_finished: true,
                ..CampaignTickInput::default()
            },
            1.0 / 60.0,
        );
        assert!(matches!(orch.phase, CampaignPhase::ActiveGameplay));
        assert!(eff_done.start_drama_demo.is_none());
        assert_eq!(sim.scenario.player_position.to_array(), expected_pos);
        assert!((sim.scenario.player_yaw - expected_yaw).abs() < 1e-5);

        // Next idle ticks must stay in ActiveGameplay without re-triggering.
        for _ in 0..5 {
            let eff = orch.step(&mut sim, &idle, 1.0 / 60.0);
            assert!(eff.start_drama_demo.is_none());
            assert!(matches!(orch.phase, CampaignPhase::ActiveGameplay));
        }
    }
}

/// Regression test for `SH2-196`: during Stage 4 Graveyard `hakaba.bik` FMV -> `haka_agl`
/// (`demo_no = 3`) and repeat-talk `haka_agl_h` / `haka_agl_i` (`demo_no = 4`),
/// `CampaignOrchestrator` must keep `OutdoorTileStreamer` active (`SLUS_202.28` `GameMain`
/// `0x0020a860` `loadBgCommon_SetInfo` + `PlayableMain` `0x0020b3c0` case `4` & `0xe`
/// `LoadBgSync(0, 1)`) so all 4 graveyard corner tiles (`ca10`, `ca11`, `ca13`, `ca14`)
/// are requested and retained throughout playback even as James crosses `(X = 0, Z < 0)`.
#[test]
fn sh2_196_stage4_graveyard_cutscenes_stream_and_retain_all_four_corner_tiles() {
    use crate::events::{
        STG4_FLAG_ANGELA_MET, STG4_JAMES_POST_DEMO3_POS, STG4_JAMES_POST_PROG3_POS,
        STG4_JAMES_POST_PROG4_POS, STG4_JAMES_PRE_DEMO3_POS,
    };
    use crate::world::OutdoorArea;

    let mut sim = SimulationCore::new(ScenarioKind::LetterFromSilentHeaven);
    sim.scenario.current_stage = 4;
    sim.scenario.current_room = "ca11".to_string();
    sim.snap_player_transform(Vec3::from_array(STG4_JAMES_PRE_DEMO3_POS), 0.0);

    let mut orch = CampaignOrchestrator::from_saved_stage(
        4,
        Some("ca11".to_string()),
        STG4_JAMES_PRE_DEMO3_POS,
        0.0,
        OutdoorStreamingMode::ClassicPs2LoadBg2x2,
        false,
    );
    orch.phase = CampaignPhase::ActiveGameplay;
    orch.fade = ScreenFadeState::default();
    orch.player_locked = false;
    // Simulate only the initial `ca11` tile seeded before `ev_prog[2]` fires.
    orch.outdoor_streamer
        .mark_resident_for_area(OutdoorArea::Ca, 11);

    // Start `ev_prog[2]` directly -> transitions into `FmvPlayback("hakaba")` with `haka_agl` chained.
    sim.scenario.prog_runner.start(4, 2, 0);
    let idle = CampaignTickInput::default();
    let eff_fmv = orch.step(&mut sim, &idle, 1.0 / 60.0);
    assert!(matches!(
        orch.phase,
        CampaignPhase::FmvPlayback {
            movie_id: "hakaba",
            ..
        }
    ));
    let fmv_plan = eff_fmv
        .outdoor_plan
        .expect("entering hakaba.bik FMV must immediately plan all 4 graveyard corner tiles");
    assert_eq!(fmv_plan.area, Some(OutdoorArea::Ca));
    for &tile in &[10u16, 11, 13, 14] {
        assert!(
            fmv_plan.desired_blocks.contains(&tile),
            "hakaba.bik FMV outdoor plan must include ca{tile:02}, got {:?}",
            fmv_plan.desired_blocks
        );
    }
    for &tile in &[10u16, 13, 14] {
        orch.outdoor_streamer.mark_resident(tile);
    }

    // FMV finishes -> transitions into `DramaDemo` (`haka_agl`).
    let eff_demo = orch.step(
        &mut sim,
        &CampaignTickInput {
            fmv_finished: true,
            ..CampaignTickInput::default()
        },
        1.0 / 60.0,
    );
    assert!(matches!(
        orch.phase,
        CampaignPhase::DramaDemo { demo_no: 3, .. }
    ));
    if let Some(plan) = eff_demo.outdoor_plan {
        assert!(
            plan.evict_blocks.is_empty(),
            "none of ca10/ca11/ca13/ca14 may be evicted on haka_agl start: {:?}",
            plan.evict_blocks
        );
    }

    // Simulate `DdsPlay` moving James across X=0 from `ca14` (-20.8 mm) into `ca11` (+330.8 mm)
    // during `haka_agl`: all 4 tiles must remain desired with zero evictions.
    sim.snap_player_transform(Vec3::from_array(STG4_JAMES_POST_DEMO3_POS), 0.0);
    let eff_mid = orch.step(&mut sim, &idle, 1.0 / 60.0);
    let mid_plan = eff_mid
        .outdoor_plan
        .expect("crossing X=0 during haka_agl must replan outdoor quadrant");
    for &tile in &[10u16, 11, 13, 14] {
        assert!(
            mid_plan.desired_blocks.contains(&tile),
            "mid-haka_agl outdoor plan must retain ca{tile:02}, got {:?}",
            mid_plan.desired_blocks
        );
    }
    assert!(
        mid_plan.evict_blocks.is_empty(),
        "mid-haka_agl must not evict any graveyard corner tiles: {:?}",
        mid_plan.evict_blocks
    );

    // Repeat-talk cutscenes `haka_agl_h` (`ev_prog[3]`) and `haka_agl_i` (`ev_prog[4]`)
    // must likewise emit plans covering `ca10, ca11, ca13, ca14`.
    for (prog_no, pos) in [
        (3u8, STG4_JAMES_POST_PROG3_POS),
        (4u8, STG4_JAMES_POST_PROG4_POS),
    ] {
        let mut sim2 = SimulationCore::new(ScenarioKind::LetterFromSilentHeaven);
        sim2.scenario.current_stage = 4;
        sim2.scenario.current_room = "ca11".to_string();
        sim2.scenario.flags.set(STG4_FLAG_ANGELA_MET, true);
        sim2.snap_player_transform(Vec3::from_array(pos), 0.0);

        let mut orch2 = CampaignOrchestrator::from_saved_stage(
            4,
            Some("ca11".to_string()),
            pos,
            0.0,
            OutdoorStreamingMode::ClassicPs2LoadBg2x2,
            false,
        );
        orch2.phase = CampaignPhase::ActiveGameplay;
        orch2.fade = ScreenFadeState::default();
        orch2.player_locked = false;
        orch2
            .outdoor_streamer
            .mark_resident_for_area(OutdoorArea::Ca, 11);

        sim2.scenario.prog_runner.start(4, prog_no, 0);
        let eff = orch2.step(&mut sim2, &idle, 1.0 / 60.0);
        assert!(matches!(
            orch2.phase,
            CampaignPhase::DramaDemo { demo_no: 4, .. }
        ));
        let plan = eff
            .outdoor_plan
            .unwrap_or_else(|| panic!("ev_prog[{prog_no}] must plan graveyard tiles"));
        for &tile in &[10u16, 11, 13, 14] {
            assert!(
                plan.desired_blocks.contains(&tile),
                "ev_prog[{prog_no}] plan must include ca{tile:02}, got {:?}",
                plan.desired_blocks
            );
        }
    }
}

/// Regression test for `SH2-207`: verifies full Stage 4 Graveyard handoff from
/// `hakaba.bik` -> `haka_agl` (`ev_prog[2]` `0x005a0570`) -> interacting with Angela into
/// `"It sure is quiet"` (`ev_prog[3]` `0x0059f4a0`, `haka_agl_h.dds`) and return to gameplay:
/// - Angela spawns with Stage 4's `data/demo/haka_agl/agl.anm` (`EvRoomInit` `0x008e77d4`),
///   `0x0f3d` before `flag(36)` and `0x0f3e` at `STG4_ANGELA_POS_AFTER_DEMO` after `flag(36)`.
/// - Exiting `haka_agl` and `haka_agl_h` resets James's locomotion velocity & skeletal animation
///   to `Stand`/`Idle` (`sh2pc.exe` `0x005395a0`), snaps James to exact `CharaSetPos` coordinates
///   (`0x008e76b4` / `0x008e7700`), warps camera (`prev_snapshot == curr_snapshot`), and keeps
///   Angela present at the gravestone (`0x0f3e`) until Leave Ending (`flag(512)`).
#[test]
fn sh2_207_stage4_graveyard_handoff_resets_locomotion_camera_and_angela_state() {
    use crate::animation::AnimationStateKind;
    use crate::campaign::{CampaignNpcKind, STG4_ANGELA_ANM_REL_PATH};
    use crate::events::{
        STG4_ANGELA_ANIM_AFTER_DEMO, STG4_ANGELA_ANIM_BEFORE_DEMO, STG4_ANGELA_POS_AFTER_DEMO,
        STG4_ANGELA_POS_BEFORE_DEMO, STG4_ANGELA_YAW, STG4_FLAG_ANGELA_MET,
        STG4_FLAG_ANGELA_TALK_VARIANT, STG4_FLAG_LEAVE_ENDING_REQ, STG4_JAMES_DEMO3_YAW,
        STG4_JAMES_POST_DEMO3_POS, STG4_JAMES_POST_PROG3_POS, STG4_JAMES_POST_PROG3_YAW,
    };
    use crate::locomotion::LocomotionState;

    let mut sim = SimulationCore::new(ScenarioKind::LetterFromSilentHeaven);
    sim.scenario.current_stage = 4;
    sim.scenario.current_room = "ca14".to_string();
    // Simulate James sprinting into the graveyard trigger so leftover locomotion must be cleared.
    sim.locomotion.speed_mps = 3.2;
    sim.locomotion.state = LocomotionState::Run1;
    sim.animation
        .transition_to(AnimationStateKind::Run, sim.locomotion_clips.run);

    let mut orch = CampaignOrchestrator::from_saved_stage(
        4,
        Some("ca14".to_string()),
        [0.0, 2500.0, -1500.0],
        0.0,
        OutdoorStreamingMode::default(),
        false,
    );
    orch.phase = CampaignPhase::ActiveGameplay;
    orch.fade = ScreenFadeState::default();
    orch.player_locked = false;

    // 1. Pre-`haka_agl` Angela spawn uses `data/demo/haka_agl/agl.anm` (`0x0f3d`).
    let idle = CampaignTickInput::default();
    let eff_pre = orch.step(&mut sim, &idle, 1.0 / 60.0);
    assert_eq!(eff_pre.active_npcs.len(), 1);
    assert_eq!(eff_pre.active_npcs[0].kind, CampaignNpcKind::Angela);
    assert_eq!(
        eff_pre.active_npcs[0].anm_rel_path,
        STG4_ANGELA_ANM_REL_PATH
    );
    assert_eq!(eff_pre.active_npcs[0].anim_id, STG4_ANGELA_ANIM_BEFORE_DEMO);
    assert_eq!(
        eff_pre.active_npcs[0].position_mm,
        STG4_ANGELA_POS_BEFORE_DEMO
    );

    // 2. Start `ev_prog[2]` -> `hakaba.bik` -> `haka_agl` -> finish naturally.
    sim.scenario
        .prog_runner
        .start(4, 2, STG4_FLAG_ANGELA_MET as u16);
    let eff_fmv = orch.step(&mut sim, &idle, 1.0 / 60.0);
    assert_eq!(
        eff_fmv.start_fmv.as_ref().map(|f| f.movie_id),
        Some("hakaba")
    );

    let eff_demo = orch.step(
        &mut sim,
        &CampaignTickInput {
            fmv_finished: true,
            ..CampaignTickInput::default()
        },
        1.0 / 60.0,
    );
    assert_eq!(
        eff_demo.start_drama_demo.as_ref().and_then(|d| d.demo_id),
        Some("haka_agl")
    );

    let eff_after_haka = orch.step(
        &mut sim,
        &CampaignTickInput {
            drama_demo_finished: true,
            ..CampaignTickInput::default()
        },
        1.0 / 60.0,
    );
    assert!(matches!(orch.phase, CampaignPhase::ActiveGameplay));
    assert!(sim.scenario.flags.get(STG4_FLAG_ANGELA_MET));
    assert_eq!(
        sim.scenario.player_position.to_array(),
        STG4_JAMES_POST_DEMO3_POS
    );
    assert!((sim.scenario.player_yaw - STG4_JAMES_DEMO3_YAW).abs() < 1e-5);
    assert_eq!(sim.locomotion.state, LocomotionState::Stand);
    assert_eq!(sim.locomotion.speed_mps, 0.0);
    assert_eq!(sim.animation.state(), AnimationStateKind::Idle);
    assert_eq!(sim.camera.prev_snapshot.eye, sim.camera.curr_snapshot.eye);
    assert_eq!(eff_after_haka.active_npcs.len(), 1);
    assert_eq!(
        eff_after_haka.active_npcs[0].anm_rel_path,
        STG4_ANGELA_ANM_REL_PATH
    );
    assert_eq!(
        eff_after_haka.active_npcs[0].anim_id,
        STG4_ANGELA_ANIM_AFTER_DEMO
    );
    assert_eq!(
        eff_after_haka.active_npcs[0].position_mm,
        STG4_ANGELA_POS_AFTER_DEMO
    );
    assert_eq!(eff_after_haka.active_npcs[0].yaw_rad, STG4_ANGELA_YAW);

    // 3. Force `flag(37) = true` so interacting with Angela triggers `ev_prog[3]` (`haka_agl_h`
    //    "It sure is quiet"), simulate James walking into interaction, and verify clean handoff.
    sim.scenario.flags.set(STG4_FLAG_ANGELA_TALK_VARIANT, true);
    sim.locomotion.speed_mps = 1.6;
    sim.locomotion.state = LocomotionState::Walk;
    sim.animation
        .transition_to(AnimationStateKind::Walk, sim.locomotion_clips.walk);
    sim.scenario.prog_runner.start(4, 3, 0);

    let eff_quiet_start = orch.step(&mut sim, &idle, 1.0 / 60.0);
    assert_eq!(
        eff_quiet_start
            .start_drama_demo
            .as_ref()
            .and_then(|d| d.demo_id),
        Some("haka_agl_h")
    );

    let eff_quiet_done = orch.step(
        &mut sim,
        &CampaignTickInput {
            drama_demo_finished: true,
            ..CampaignTickInput::default()
        },
        1.0 / 60.0,
    );
    assert!(matches!(orch.phase, CampaignPhase::ActiveGameplay));
    assert_eq!(
        sim.scenario.player_position.to_array(),
        STG4_JAMES_POST_PROG3_POS
    );
    assert!((sim.scenario.player_yaw - STG4_JAMES_POST_PROG3_YAW).abs() < 1e-5);
    assert_eq!(sim.locomotion.state, LocomotionState::Stand);
    assert_eq!(sim.locomotion.speed_mps, 0.0);
    assert_eq!(sim.animation.state(), AnimationStateKind::Idle);
    assert_eq!(sim.camera.prev_snapshot.eye, sim.camera.curr_snapshot.eye);
    // Angela remains at gravestone (`0x0f3e`) after "It sure is quiet" until Leave Ending `flag(512)`.
    assert_eq!(eff_quiet_done.active_npcs.len(), 1);
    assert_eq!(
        eff_quiet_done.active_npcs[0].anim_id,
        STG4_ANGELA_ANIM_AFTER_DEMO
    );
    assert_eq!(
        eff_quiet_done.active_npcs[0].position_mm,
        STG4_ANGELA_POS_AFTER_DEMO
    );

    sim.scenario.flags.set(STG4_FLAG_LEAVE_ENDING_REQ, true);
    let eff_leave = orch.step(&mut sim, &idle, 1.0 / 60.0);
    assert!(eff_leave.active_npcs.is_empty());
}
