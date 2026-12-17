//! SH2-354 regression & 1:1 parity tests for:
//! 1. Room 208 (`ap42`) dead body cutscene (`demo_no = 10` `kao.dds`, `sh2pc.exe` Stage 7
//!    `ev_prog[12]` `0x0059b130..0x0059b1ef`): `post_pos: None` preserves James's pre-cutscene
//!    gameplay `(pos, yaw)` rather than teleporting onto the roof via `kao.dds`'s elevated
//!    `hhl_jms_pos` Y (`-557.7 mm`), while `post_pos: Some(...)` still applies exact `CharaSetPos`.
//! 2. Room 202 Butterfly Hole (`ap34`, `sh2pc.exe` Stage 7 `ev_prog[8]` `EvProgAnyoneInHole`
//!    `0x0059a860..0x0059ab67` & `ev_prog[9]` `EvProgNooneInHole` `0x0059abb0..0x0059ad9d`):
//!    plays `ana.dds` (`demo_no = 11`) BEFORE granting Clock Key (`item 28`), `msg 19`, and
//!    `flag(79)` (or `msg 3` for `#9`), on both natural completion and skip.
//! 3. Blue Creek Room 203 Toilet Wallet (`sh2pc.exe` Stage 11 `ev_prog[5]` `EvProgWalletInToilet`
//!    `0x00597540..0x00597787`): plays `kitanai.dds` (`demo_no = 17`) BEFORE setting `flag(102)`
//!    and showing the safe combination (`msg 3`), on both natural completion and skip.

use std::path::PathBuf;

use glam::Vec3;
use sh2_assets::formats::demo::{parse_demo_dds, DemoDdsEvaluator};
use sh2_core::campaign::{CampaignEffects, CampaignOrchestrator, CampaignPhase, CampaignTickInput};
use sh2_core::config::{ActionDifficulty, OutdoorStreamingMode, RiddleDifficulty};
use sh2_core::event_camera::PostSequenceRestorePolicy;
use sh2_core::events::stages_act1::{
    ACT1_FLAG_BUTTERFLY_HOLE_TAKEN, ACT1_FLAG_WALLET_PULLED_FROM_TOILET, ACT1_ITEM_CLOCK_KEY,
};
use sh2_core::scenario::ScenarioKind;
use sh2_core::SimulationCore;

fn retail_game_root() -> Option<PathBuf> {
    let candidates = [
        PathBuf::from("Silent-Hill-2-Restless-Dreams_Win_EN_Full-Rip/Silent Hill 2"),
        PathBuf::from("../../Silent-Hill-2-Restless-Dreams_Win_EN_Full-Rip/Silent Hill 2"),
    ];
    candidates
        .into_iter()
        .find(|p| p.join("data/demo/kao/kao.dds").exists())
}

fn new_campaign_at_stage(stage: u16) -> (CampaignOrchestrator, SimulationCore) {
    let mut orch = CampaignOrchestrator::new_game(
        ScenarioKind::LetterFromSilentHeaven,
        ActionDifficulty::Normal,
        RiddleDifficulty::Normal,
        OutdoorStreamingMode::default(),
        false,
    );
    orch.phase = CampaignPhase::ActiveGameplay;
    let mut sim = SimulationCore::new(ScenarioKind::LetterFromSilentHeaven);
    sim.scenario.current_stage = stage;
    sim.camera.cam_file = None;
    (orch, sim)
}

#[test]
fn sh2_354_kao_dds_has_elevated_actor_y_and_campaign_post_pos_none_preserves_pre_cutscene_pose() {
    // 1. Verify retail `kao.dds` (`demo_no = 10`) really places `hhl_jms_pos` at elevated Y
    //    (negative Y is UP in PS2 world mm), which previously caused `step_cutscene_player` to
    //    snap James onto the Room 208 (`ap42`) roof.
    if let Some(root) = retail_game_root() {
        let bytes = std::fs::read(root.join("data/demo/kao/kao.dds")).expect("read kao.dds");
        let dds = parse_demo_dds(&bytes).expect("parse kao.dds");
        let james_idx = dds
            .header
            .character_names
            .iter()
            .position(|name| name.contains("jms"))
            .expect("kao.dds must have James actor");
        let mut eval = DemoDdsEvaluator::new(dds);
        let (state, _) = eval.sample_at(0.0, 0.0, 0.0);
        let james_pos = state.char_positions[james_idx];
        assert!(
            james_pos[1] < -400.0,
            "expected elevated kao.dds James root Y < -400mm (got {james_pos:?})"
        );
    }

    // 2. Stage 7 `ev_prog[12]` (`0x0059b130`) launches `demo_no = 10` with `post_pos: None`.
    //    Completing the cutscene MUST keep James at his exact pre-cutscene `(pos, yaw)`.
    let (mut orch, mut sim) = new_campaign_at_stage(7);
    let pre_pos = Vec3::new(-58_953.0, 0.0, 19_075.0);
    let pre_yaw = -1.126_65;
    sim.snap_player_transform(pre_pos, pre_yaw);

    sim.scenario.prog_runner.start(7, 12, 71);
    let mut fx = CampaignEffects::default();
    orch.step_into(&mut sim, &CampaignTickInput::default(), 1.0 / 60.0, &mut fx);
    assert!(matches!(
        orch.phase,
        CampaignPhase::DramaDemo {
            demo_no: 10,
            post_pos: None,
            post_yaw: None,
            ..
        }
    ));

    // Finish `kao.dds` -> gameplay resumes at exact pre-cutscene pose (Y == 0.0, not -557.7).
    let mut fx_end = CampaignEffects::default();
    orch.step_into(
        &mut sim,
        &CampaignTickInput {
            drama_demo_finished: true,
            ..CampaignTickInput::default()
        },
        1.0 / 60.0,
        &mut fx_end,
    );
    assert!(matches!(orch.phase, CampaignPhase::ActiveGameplay));
    assert_eq!(sim.scenario.player_position, pre_pos);
    assert!((sim.scenario.player_yaw - pre_yaw).abs() < 1e-6);

    // 3. Contrast: a `DramaDemo` with explicit `post_pos: Some(...)` (`CharaSetPos` `0x005396c0`)
    //    MUST still snap James to the exact retail handoff pose.
    let explicit_pos = [19_350.25, 0.0, -507.74];
    let explicit_yaw = std::f32::consts::FRAC_PI_4;
    orch.phase = CampaignPhase::DramaDemo {
        demo_no: 2,
        post_pos: Some(explicit_pos),
        post_yaw: Some(explicit_yaw),
        restore_policy: PostSequenceRestorePolicy::ReevaluateAtPlayerPose,
        chain_cursor: 0,
    };
    let mut fx_explicit = CampaignEffects::default();
    orch.step_into(
        &mut sim,
        &CampaignTickInput {
            drama_demo_finished: true,
            ..CampaignTickInput::default()
        },
        1.0 / 60.0,
        &mut fx_explicit,
    );
    assert!(matches!(orch.phase, CampaignPhase::ActiveGameplay));
    assert_eq!(sim.scenario.player_position, Vec3::from_array(explicit_pos));
    assert!((sim.scenario.player_yaw - explicit_yaw).abs() < 1e-6);
}

#[test]
fn sh2_354_butterfly_hole_grants_clock_key_only_after_ana_dds_completes_or_skips() {
    for skip_demo in [false, true] {
        let (mut orch, mut sim) = new_campaign_at_stage(7);
        sim.scenario.prog_runner.start(7, 8, 79);

        // Step 0 (`0x0059a87c`): shows Yes/No prompt `msg 2`, no demo, no key, no flag(79).
        let mut fx = CampaignEffects::default();
        orch.step_into(&mut sim, &CampaignTickInput::default(), 1.0 / 60.0, &mut fx);
        assert_eq!(fx.stage_message, Some(2));
        assert!(matches!(orch.phase, CampaignPhase::ActiveGameplay));
        assert!(!sim.scenario.inventory_mgr.has_item(ACT1_ITEM_CLOCK_KEY));
        assert!(!sim.scenario.flags.get(ACT1_FLAG_BUTTERFLY_HOLE_TAKEN));

        // Step 1 (`0x0059a8cf` -> `0x0059a90f`): pressing Yes launches `ana.dds` (`demo_no = 11`),
        // clears `msg 2`, sets tension BGM `flag(540)`, and MUST NOT grant Clock Key or `msg 19` yet!
        let mut fx_yes = CampaignEffects::default();
        orch.step_into(
            &mut sim,
            &CampaignTickInput {
                action_pressed: true,
                ..CampaignTickInput::default()
            },
            1.0 / 60.0,
            &mut fx_yes,
        );
        assert!(matches!(
            orch.phase,
            CampaignPhase::DramaDemo { demo_no: 11, .. }
        ));
        assert!(fx_yes.clear_message);
        assert_eq!(fx_yes.stage_message, None);
        assert!(sim.scenario.flags.get(540));
        assert!(
            !sim.scenario.inventory_mgr.has_item(ACT1_ITEM_CLOCK_KEY),
            "Clock Key must NOT be granted before ana.dds completes"
        );
        assert!(
            !sim.scenario.flags.get(ACT1_FLAG_BUTTERFLY_HOLE_TAKEN),
            "flag(79) must NOT be set before ana.dds completes"
        );
        assert!(sim.scenario.prog_runner.is_running());

        // Complete or skip `ana.dds` -> returns to `ActiveGameplay` while keeping player locked
        // for the post-demo `EvSubItemGet(28, 19)` beat.
        let mut fx_demo_end = CampaignEffects::default();
        orch.step_into(
            &mut sim,
            &CampaignTickInput {
                drama_demo_finished: !skip_demo,
                cancel_pressed: skip_demo,
                ..CampaignTickInput::default()
            },
            1.0 / 60.0,
            &mut fx_demo_end,
        );
        assert!(matches!(orch.phase, CampaignPhase::ActiveGameplay));
        assert!(!fx_demo_end.allow_gameplay_sim);
        assert!(!sim.scenario.inventory_mgr.has_item(ACT1_ITEM_CLOCK_KEY));

        // Step 2 (`0x0059aa53` / `0x0059aa92`): FIRST `ActiveGameplay` tick after `ana.dds`
        // grants Clock Key (`item 28`) and shows `msg 19`.
        let mut fx_grant = CampaignEffects::default();
        orch.step_into(
            &mut sim,
            &CampaignTickInput::default(),
            1.0 / 60.0,
            &mut fx_grant,
        );
        assert!(sim.scenario.inventory_mgr.has_item(ACT1_ITEM_CLOCK_KEY));
        assert_eq!(fx_grant.stage_message, Some(19));
        assert!(!fx_grant.allow_gameplay_sim);

        // Step 3 (`0x0059aac9..0x0059ab67`): dismiss `msg 19` -> sets `flag(79)`, clears `flag(540)`, unlocks.
        let mut fx_done = CampaignEffects::default();
        orch.step_into(
            &mut sim,
            &CampaignTickInput {
                action_pressed: true,
                ..CampaignTickInput::default()
            },
            1.0 / 60.0,
            &mut fx_done,
        );
        assert!(fx_done.clear_message);
        assert!(sim.scenario.flags.get(ACT1_FLAG_BUTTERFLY_HOLE_TAKEN));
        assert!(!sim.scenario.flags.get(540));
        assert!(!sim.scenario.prog_runner.is_running());
        assert!(fx_done.allow_gameplay_sim);
    }
}

#[test]
fn sh2_354_butterfly_hole_reexamine_shows_msg3_only_after_ana_dds() {
    let (mut orch, mut sim) = new_campaign_at_stage(7);
    sim.scenario.flags.set(ACT1_FLAG_BUTTERFLY_HOLE_TAKEN, true);
    sim.scenario.prog_runner.start(7, 9, 0);

    // Step 0 (`0x0059abb0`): launches `ana.dds` (`demo_no = 11`) without showing `msg 3` yet.
    let mut fx = CampaignEffects::default();
    orch.step_into(&mut sim, &CampaignTickInput::default(), 1.0 / 60.0, &mut fx);
    assert!(matches!(
        orch.phase,
        CampaignPhase::DramaDemo { demo_no: 11, .. }
    ));
    assert_eq!(fx.stage_message, None);

    // Finish `ana.dds`, then verify `msg 3` appears on the post-demo tick.
    let mut fx_end = CampaignEffects::default();
    orch.step_into(
        &mut sim,
        &CampaignTickInput {
            drama_demo_finished: true,
            ..CampaignTickInput::default()
        },
        1.0 / 60.0,
        &mut fx_end,
    );
    let mut fx_msg = CampaignEffects::default();
    orch.step_into(
        &mut sim,
        &CampaignTickInput::default(),
        1.0 / 60.0,
        &mut fx_msg,
    );
    assert_eq!(fx_msg.stage_message, Some(3));

    // Dismiss `msg 3`.
    let mut fx_done = CampaignEffects::default();
    orch.step_into(
        &mut sim,
        &CampaignTickInput {
            action_pressed: true,
            ..CampaignTickInput::default()
        },
        1.0 / 60.0,
        &mut fx_done,
    );
    assert!(fx_done.clear_message);
    assert!(!sim.scenario.prog_runner.is_running());
}

#[test]
fn sh2_354_blue_creek_toilet_wallet_sets_flag102_and_msg3_only_after_kitanai_dds() {
    for skip_demo in [false, true] {
        let (mut orch, mut sim) = new_campaign_at_stage(11);
        sim.scenario.prog_runner.start(11, 5, 102);

        // Step 0 (`0x0059755b`): Yes/No prompt `msg 2`.
        let mut fx = CampaignEffects::default();
        orch.step_into(&mut sim, &CampaignTickInput::default(), 1.0 / 60.0, &mut fx);
        assert_eq!(fx.stage_message, Some(2));
        assert!(!sim.scenario.flags.get(ACT1_FLAG_WALLET_PULLED_FROM_TOILET));

        // Step 1 (`0x005975ec`): Yes -> plays `kitanai.dds` (`demo_no = 17`), clears `msg 2`,
        // MUST NOT set `flag(102)` or show `msg 3` yet!
        let mut fx_yes = CampaignEffects::default();
        orch.step_into(
            &mut sim,
            &CampaignTickInput {
                action_pressed: true,
                ..CampaignTickInput::default()
            },
            1.0 / 60.0,
            &mut fx_yes,
        );
        assert!(matches!(
            orch.phase,
            CampaignPhase::DramaDemo { demo_no: 17, .. }
        ));
        assert!(fx_yes.clear_message);
        assert_eq!(fx_yes.stage_message, None);
        assert!(!sim.scenario.flags.get(ACT1_FLAG_WALLET_PULLED_FROM_TOILET));

        // Finish or skip `kitanai.dds`.
        let mut fx_end = CampaignEffects::default();
        orch.step_into(
            &mut sim,
            &CampaignTickInput {
                drama_demo_finished: !skip_demo,
                cancel_pressed: skip_demo,
                ..CampaignTickInput::default()
            },
            1.0 / 60.0,
            &mut fx_end,
        );
        assert!(matches!(orch.phase, CampaignPhase::ActiveGameplay));
        assert!(!fx_end.allow_gameplay_sim);

        // Step 2 (`0x005976c9..0x00597716`): shows wallet safe code `msg 3`; `flag(102)` is
        // NOT set yet until dismissal (`0x0059771b..0x00597734`).
        let mut fx_msg = CampaignEffects::default();
        orch.step_into(
            &mut sim,
            &CampaignTickInput::default(),
            1.0 / 60.0,
            &mut fx_msg,
        );
        assert_eq!(fx_msg.stage_message, Some(3));
        assert!(
            !sim.scenario.flags.get(ACT1_FLAG_WALLET_PULLED_FROM_TOILET),
            "flag(102) must be committed on msg 3 dismiss (`0x00597734`), not before"
        );

        // Step 3 (`0x0059771b..0x00597787`): dismiss `msg 3` -> commit `flag(102)`, unlock & finish.
        let mut fx_done = CampaignEffects::default();
        orch.step_into(
            &mut sim,
            &CampaignTickInput {
                action_pressed: true,
                ..CampaignTickInput::default()
            },
            1.0 / 60.0,
            &mut fx_done,
        );
        assert!(fx_done.clear_message);
        assert!(sim.scenario.flags.get(ACT1_FLAG_WALLET_PULLED_FROM_TOILET));
        assert!(!sim.scenario.prog_runner.is_running());
        assert!(fx_done.allow_gameplay_sim);
    }
}

#[test]
fn sh2_354_butterfly_hole_and_toilet_wallet_cancel_path_does_not_launch_demo_or_grant() {
    // 1. Stage 7 #8 (`EvProgAnyoneInHole` `0x0059a8ed`): declining `EvSubQuestion(2)` with No
    //    (`cancel_pressed` -> `PROG_KEY_B`) must NOT launch `ana.dds`, grant Clock Key (`28`),
    //    or set `flag(79)` / `flag(540)`.
    {
        let (mut orch, mut sim) = new_campaign_at_stage(7);
        sim.scenario.prog_runner.start(7, 8, 79);

        let mut fx0 = CampaignEffects::default();
        orch.step_into(
            &mut sim,
            &CampaignTickInput::default(),
            1.0 / 60.0,
            &mut fx0,
        );
        assert_eq!(fx0.stage_message, Some(2));

        let mut fx_no = CampaignEffects::default();
        orch.step_into(
            &mut sim,
            &CampaignTickInput {
                cancel_pressed: true,
                ..CampaignTickInput::default()
            },
            1.0 / 60.0,
            &mut fx_no,
        );
        assert!(matches!(orch.phase, CampaignPhase::ActiveGameplay));
        assert!(fx_no.clear_message);
        assert_eq!(fx_no.stage_message, None);
        assert!(!sim.scenario.inventory_mgr.has_item(ACT1_ITEM_CLOCK_KEY));
        assert!(!sim.scenario.flags.get(ACT1_FLAG_BUTTERFLY_HOLE_TAKEN));
        assert!(!sim.scenario.flags.get(540));
        assert!(!sim.scenario.prog_runner.is_running());
        assert!(fx_no.allow_gameplay_sim);
    }

    // 2. Stage 11 #5 (`EvProgWalletInToilet` `0x005975cb`): declining `EvSubQuestion(2)` with No
    //    (`cancel_pressed` -> `PROG_KEY_B`) must NOT launch `kitanai.dds` or set `flag(102)`.
    {
        let (mut orch, mut sim) = new_campaign_at_stage(11);
        sim.scenario.prog_runner.start(11, 5, 102);

        let mut fx0 = CampaignEffects::default();
        orch.step_into(
            &mut sim,
            &CampaignTickInput::default(),
            1.0 / 60.0,
            &mut fx0,
        );
        assert_eq!(fx0.stage_message, Some(2));

        let mut fx_no = CampaignEffects::default();
        orch.step_into(
            &mut sim,
            &CampaignTickInput {
                cancel_pressed: true,
                ..CampaignTickInput::default()
            },
            1.0 / 60.0,
            &mut fx_no,
        );
        assert!(matches!(orch.phase, CampaignPhase::ActiveGameplay));
        assert!(fx_no.clear_message);
        assert_eq!(fx_no.stage_message, None);
        assert!(!sim.scenario.flags.get(ACT1_FLAG_WALLET_PULLED_FROM_TOILET));
        assert!(!sim.scenario.prog_runner.is_running());
        assert!(fx_no.allow_gameplay_sim);
    }
}
