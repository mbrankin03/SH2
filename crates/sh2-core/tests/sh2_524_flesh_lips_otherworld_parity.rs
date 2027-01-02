//! `SH2-524` 1:1 parity tests for Stage 22 (`stg_hospital_1fw_b`) Flesh Lips -> Otherworld Shift
//! (`go_to_ura_a` #42 -> `hp170` preload -> `go_to_ura_b` #43 -> seamless `hp170` gameplay):
//! - Mid-cutscene frame hooks: `go_to_ura_a` `frame > 132.0` (`0x0058b850`, `0x007307d0`) ->
//!   `flag(213)` (guarded to Stage 22 so Stage 5 `machi.dds` is untouched) and `go_to_ura_b`
//!   `frame > 430.0` (`0x0058b9cf`, `0x006388e8`) -> `flag(214)`.
//! - Stage 22 Room `0x49` (`hp170`) `EvMain` (`0x0058c005..0x0058c130`) siren `0x2716` fade-out
//!   and rain SE `0x4db8` 32-step fade-in once `flag(214)` flips during `go_to_ura_b`.
//! - Direct `go_to_ura_b` launch from `hp37` also preloads `hp170` first (`Event_List[4]`
//!   `act_type = 5` `MovePlusProgram` `0x008d6e58`) and cuts seamlessly into gameplay on frame 490.

use std::f32::consts::FRAC_PI_2;

use sh2_core::campaign::cutscene_handoff::{
    tick_demo_stage_hooks, DramaDemoTrigger, STG22_FLAG_GO_TO_URA_A_DONE,
    STG22_FLAG_GO_TO_URA_B_DONE, STG22_GO_TO_URA_A_DEMO_NO, STG22_GO_TO_URA_A_FLAG213_FRAME,
    STG22_GO_TO_URA_B_DEMO_NO, STG22_GO_TO_URA_B_FLAG214_FRAME, STG22_GO_TO_URA_B_POST_POS_MM,
    STG22_GO_TO_URA_B_ROOM_ID,
};
use sh2_core::campaign::stage_audio::{
    StageAudioCoordinator, FLAG_HOSPITAL_COURTYARD_RAIN_SEEN, ROOM_HOSPITAL_1FW_B_COURTYARD,
    SE_HOSPITAL_SIREN, SE_RAIN_AMBIENT, STG22_COURTYARD_RAIN_STEPS, STG22_COURTYARD_RAIN_STEP_SECS,
};
use sh2_core::campaign::{CampaignEffects, CampaignOrchestrator, CampaignPhase, CampaignTickInput};
use sh2_core::config::{ActionDifficulty, OutdoorStreamingMode, RiddleDifficulty};
use sh2_core::event_camera::PostSequenceRestorePolicy;
use sh2_core::events::horror_triggers::StageEventDispatcher;
use sh2_core::events::{EventFlags, Sh2Rng};
use sh2_core::scenario::ScenarioKind;
use sh2_core::simulation::SimulationCore;

#[test]
fn sh2_524_mid_cutscene_stage22_frame_hooks_fire_at_retail_thresholds() {
    let mut flags = EventFlags::default();

    // `go_to_ura_a` (`demo_no == 42`, `0x0058b850`): strictly `frame > 132.0`.
    tick_demo_stage_hooks(
        22,
        STG22_GO_TO_URA_A_DEMO_NO,
        Some(STG22_GO_TO_URA_A_FLAG213_FRAME),
        &mut flags,
    );
    assert!(!flags.get(STG22_FLAG_GO_TO_URA_A_DONE));

    // Stage 5 `machi.dds` shares `demo_no == 42` and must NEVER raise Stage 22 `flag(213)`.
    tick_demo_stage_hooks(5, STG22_GO_TO_URA_A_DEMO_NO, Some(200.0), &mut flags);
    assert!(!flags.get(STG22_FLAG_GO_TO_URA_A_DONE));

    // Stage 22 `frame > 132.0` raises `flag(213)`.
    tick_demo_stage_hooks(22, STG22_GO_TO_URA_A_DEMO_NO, Some(132.5), &mut flags);
    assert!(flags.get(STG22_FLAG_GO_TO_URA_A_DONE));

    // `go_to_ura_b` (`demo_no == 43`, `0x0058b9cf`): strictly `frame > 430.0`.
    tick_demo_stage_hooks(
        22,
        STG22_GO_TO_URA_B_DEMO_NO,
        Some(STG22_GO_TO_URA_B_FLAG214_FRAME),
        &mut flags,
    );
    assert!(!flags.get(STG22_FLAG_GO_TO_URA_B_DONE));

    tick_demo_stage_hooks(22, STG22_GO_TO_URA_B_DEMO_NO, Some(430.5), &mut flags);
    assert!(flags.get(STG22_FLAG_GO_TO_URA_B_DONE));
}

#[test]
fn sh2_524_stage22_courtyard_audio_fades_siren_out_and_rain_in_after_flag214() {
    let mut coord = StageAudioCoordinator::new();
    let mut flags = EventFlags::default();
    let mut horror = StageEventDispatcher::new();
    let mut rng = Sh2Rng::new(0x5348_0524);
    let mut fx = CampaignEffects::default();

    // First entry into Room `0x49` (`hp170`): starts `0x4db8` at vol 0.0 and sets `flag(216)`.
    coord.on_stage_or_room_enter(
        22,
        ROOM_HOSPITAL_1FW_B_COURTYARD,
        &mut flags,
        &mut horror,
        &mut rng,
        &mut fx,
    );
    assert!(flags.get(FLAG_HOSPITAL_COURTYARD_RAIN_SEEN));
    assert!(fx.looping_se_starts.contains(&(SE_RAIN_AMBIENT, 0.0)));
    assert_eq!(coord.stg22_courtyard.rain_steps, 0);

    // Before `flag(214)` (frames `0..=430` of `go_to_ura_b`), rain stays silent and siren stays at 1.0.
    fx.looping_se_volumes.clear();
    let _ = coord.tick_all_time_full(
        22,
        ROOM_HOSPITAL_1FW_B_COURTYARD,
        STG22_GO_TO_URA_B_POST_POS_MM,
        -FRAC_PI_2,
        0.0,
        1.0,
        true,
        &[],
        &mut flags,
        &mut horror,
        &mut rng,
        &mut fx,
    );
    assert_eq!(coord.stg22_courtyard.rain_steps, 0);
    assert!((coord.stg22_courtyard.siren_vol - 1.0).abs() < 1e-6);

    // Raise `flag(214)` (`go_to_ura_b` frame > 430.0): siren fades out at 0.25/s (4.0s to 0.0)
    // and rain ramps in 32 steps of 0.5s (16.0s total) to volume 1.0.
    flags.set(STG22_FLAG_GO_TO_URA_B_DONE, true);
    let mut saw_siren_stop = false;
    let mut last_rain_vol = 0.0_f32;
    for _ in 0..32 {
        fx.looping_se_volumes.clear();
        fx.stop_sound_effects.clear();
        let _ = coord.tick_all_time_full(
            22,
            ROOM_HOSPITAL_1FW_B_COURTYARD,
            STG22_GO_TO_URA_B_POST_POS_MM,
            -FRAC_PI_2,
            0.0,
            STG22_COURTYARD_RAIN_STEP_SECS,
            false,
            &[],
            &mut flags,
            &mut horror,
            &mut rng,
            &mut fx,
        );
        if fx.stop_sound_effects.contains(&SE_HOSPITAL_SIREN) {
            saw_siren_stop = true;
        }
        for &(id, vol) in &fx.looping_se_volumes {
            if id == SE_RAIN_AMBIENT {
                last_rain_vol = vol;
            }
        }
    }
    assert!(saw_siren_stop, "siren 0x2716 must stop once faded to 0.0");
    assert_eq!(coord.stg22_courtyard.siren_vol, 0.0);
    assert_eq!(coord.stg22_courtyard.rain_steps, STG22_COURTYARD_RAIN_STEPS);
    assert!((last_rain_vol - 1.0).abs() < 1e-6);
}

#[test]
fn sh2_524_direct_go_to_ura_b_from_hp37_preloads_hp170_and_exits_seamlessly() {
    let mut orch = CampaignOrchestrator::new_game(
        ScenarioKind::LetterFromSilentHeaven,
        ActionDifficulty::Normal,
        RiddleDifficulty::Normal,
        OutdoorStreamingMode::default(),
        false,
    );
    let mut sim = SimulationCore::new(ScenarioKind::LetterFromSilentHeaven);
    sim.scenario.current_stage = 22;
    sim.scenario.current_room = "hp37".to_string();
    orch.active_manifest = Some(sh2_core::campaign::resolve_stage_manifest(
        22,
        Some("hp37"),
        false,
        false,
    ));

    let mut effects = CampaignEffects::default();
    orch.start_drama_demo(
        DramaDemoTrigger {
            demo_no: STG22_GO_TO_URA_B_DEMO_NO,
            demo_id: Some("go_to_ura_b"),
            post_pos: None,
            post_yaw: None,
            restore_policy: PostSequenceRestorePolicy::ReevaluateAtPlayerPose,
        },
        &mut effects,
    );
    assert!(matches!(orch.phase, CampaignPhase::DoorTransition { .. }));

    // Complete `connectMain` into `hp170` -> `go_to_ura_b` starts automatically.
    let idle = CampaignTickInput::default();
    for _ in 0..16 {
        orch.step_into(&mut sim, &idle, 1.0 / 60.0, &mut effects);
        if effects.load_room.is_some() {
            orch.notify_room_assets_loaded();
        }
        if matches!(orch.phase, CampaignPhase::DramaDemo { .. }) {
            break;
        }
    }
    assert!(matches!(
        orch.phase,
        CampaignPhase::DramaDemo {
            demo_no: STG22_GO_TO_URA_B_DEMO_NO,
            ..
        }
    ));
    assert_eq!(
        orch.active_manifest.as_ref().map(|m| m.room_id.as_str()),
        Some(STG22_GO_TO_URA_B_ROOM_ID)
    );

    // Tick `go_to_ura_b` past frame 430.0 -> `flag(214)` flips mid-cutscene and fade-in completes.
    for _ in 0..120 {
        let frame_in = CampaignTickInput {
            drama_demo_frame: Some(435.0),
            drama_demo_dt_secs: Some(1.0 / 60.0),
            ..CampaignTickInput::default()
        };
        orch.step_into(&mut sim, &frame_in, 1.0 / 60.0, &mut effects);
    }
    assert!(sim.scenario.flags.get(STG22_FLAG_GO_TO_URA_B_DONE));
    assert_eq!(orch.fade.black_alpha(), 0.0);

    // Finish `go_to_ura_b` at frame 490 -> seamless cut into `ActiveGameplay` with zero black fade.
    let finish = CampaignTickInput {
        drama_demo_finished: true,
        drama_demo_frame: Some(490.0),
        ..CampaignTickInput::default()
    };
    orch.step_into(&mut sim, &finish, 1.0 / 60.0, &mut effects);
    assert!(matches!(orch.phase, CampaignPhase::ActiveGameplay));
    assert_eq!(orch.fade.black_alpha(), 0.0);
    assert!(effects.load_room.is_none());
}
