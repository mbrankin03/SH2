//! Layer 3 deterministic & retail-asset parity tests for `SH2-427`:
//! - Shot-aware `UltrawideHorPlusSmartCull` prevents mid-shot actor pop-in/pop-out during camera
//!   pans in `killer_edi` (`ps189`), `piano_lau` (`rr41`), and `papa_agl_a` (`ps97`), without
//!   disturbing parked off-screen actors or strict `4:3` Vanilla PS2 mode.
//! - Outgoing `Key 0x10` cut frames (`is_cut == true` returning `eval.last`) do not pollute the
//!   incoming shot's visibility table (`killer_edi` Shot 30 at frame `2346`).
//! - Stage 22 `go_to_ura_a` (`42`) -> `go_to_ura_b` (`43`) handoff sets flags `212..=215`, clears
//!   `521`, despawns Flesh Lips `0x0a..=0x0c`, restores `can_quicksave = true`, snaps James to
//!   `hp170` (`[-68146.0, 0.0, -299992.0625]`, `-PI/2`), and transitions the room manifest to
//!   `hp170` under black fade — while Stage 5 `machi.dds` (`demo_no = 42`) stays untouched.

use std::f32::consts::FRAC_PI_2;

use sh2_assets::formats::demo::parse_demo_dds;
use sh2_core::campaign::cutscene_handoff::{
    apply_post_demo_stage_effects, apply_post_demo_stage_flags, DramaDemoTrigger,
    STG22_FLAG_FLESH_LIPS_DESPAWNED, STG22_FLAG_GO_TO_URA_A_DONE, STG22_FLAG_GO_TO_URA_B_DONE,
    STG22_FLAG_GO_TO_URA_B_EVENT_DONE, STG22_GO_TO_URA_A_DEMO_NO, STG22_GO_TO_URA_B_DEMO_NO,
    STG22_GO_TO_URA_B_POST_POS_MM, STG22_GO_TO_URA_B_POST_YAW_RAD, STG22_GO_TO_URA_B_ROOM_ID,
};
use sh2_core::campaign::{CampaignEffects, CampaignOrchestrator, CampaignPhase, CampaignTickInput};
use sh2_core::config::{ActionDifficulty, OutdoorStreamingMode, RiddleDifficulty};
use sh2_core::cutscene::{find_drama_demo_by_id, DramaDemoPlayer};
use sh2_core::event_camera::PostSequenceRestorePolicy;
use sh2_core::events::EventFlags;
use sh2_core::scenario::ScenarioKind;
use sh2_core::simulation::SimulationCore;
use sh2_core::{CutsceneWidescreenMode, STANDARD_16X9_ASPECT};

const RETAIL_DATA_BASE: &str = "../../Silent-Hill-2-Restless-Dreams_Win_EN_Full-Rip/Silent Hill 2";

fn load_retail_player(id: &str, mode: CutsceneWidescreenMode) -> Option<DramaDemoPlayer> {
    let info = find_drama_demo_by_id(id)?;
    let full = format!("{RETAIL_DATA_BASE}/{}", info.dds_path);
    let bytes = std::fs::read(&full).ok()?;
    let dds = parse_demo_dds(&bytes).ok()?;
    Some(DramaDemoPlayer::new_with_widescreen(
        *info,
        dds,
        STANDARD_16X9_ASPECT,
        mode,
    ))
}

#[test]
fn sh2_427_killer_edi_shot0_has_no_mid_shot_pop_in_and_respects_shot30_cut() {
    let Some(mut player) = load_retail_player(
        "killer_edi",
        CutsceneWidescreenMode::UltrawideHorPlusSmartCull,
    ) else {
        return;
    };

    // Shot 0 (`f = 0..=407`): Eddie, revolver, and door sweep into 4:3 from the 16:9 side margin
    // and must stay visible from frame 0 with zero pop-in.
    for f in [0u16, 50, 112, 113, 158, 171, 407] {
        player.seek_to_frame(f as f32, false);
        for name in ["hhh_edi_pos", "b_d06_pos", "i_colt_pos"] {
            let actor = player
                .actors
                .iter()
                .find(|a| a.actor_name == name)
                .expect("actor exists in killer_edi");
            assert!(
                actor.visible && !actor.culled_offscreen_4x3,
                "killer_edi Shot 0 frame {f}: {name} must not pop in mid-shot"
            );
        }
    }

    // Frame `2346` is the outgoing `Key 0x10` cut frame (rendering `eval.last` from Shot 29).
    // Shot 30 starts at frame `2347`; Eddie is outside 4:3 throughout Shot 30 and must NOT be
    // marked visible by Shot 29's outgoing cut frame.
    let edi_idx = player
        .actors
        .iter()
        .position(|a| a.actor_name == "hhh_edi_pos")
        .unwrap();
    assert!(
        !player
            .shot_visibility
            .actor_enters_4x3_in_shot(2347.0, edi_idx),
        "Outgoing cut frame 2346 must not leak Shot 29 visibility into Shot 30"
    );
}

#[test]
fn sh2_427_piano_lau_and_papa_agl_a_stay_continuous_within_shots() {
    let Some(mut piano) = load_retail_player(
        "piano_lau",
        CutsceneWidescreenMode::UltrawideHorPlusSmartCull,
    ) else {
        return;
    };
    for f in [0u16, 8, 240, 241, 242] {
        piano.seek_to_frame(f as f32, false);
        let lau = piano
            .actors
            .iter()
            .find(|a| a.actor_name == "lau_pos")
            .unwrap();
        assert!(
            lau.visible && !lau.culled_offscreen_4x3,
            "piano_lau Shot 0 frame {f}: lau_pos must remain visible until cut"
        );
    }
    // Parked James stays culled in Shot 0.
    piano.seek_to_frame(10.0, false);
    let jms = piano
        .actors
        .iter()
        .find(|a| a.actor_name == "hhh_jms_pos")
        .unwrap();
    assert!(jms.culled_offscreen_4x3 && !jms.visible);

    let Some(mut papa) = load_retail_player(
        "papa_agl_a",
        CutsceneWidescreenMode::UltrawideHorPlusSmartCull,
    ) else {
        return;
    };
    for f in [0u16, 12, 120, 121] {
        papa.seek_to_frame(f as f32, false);
        let pap = papa
            .actors
            .iter()
            .find(|a| a.actor_name == "pap_pos")
            .unwrap();
        assert!(
            pap.visible && !pap.culled_offscreen_4x3,
            "papa_agl_a Shot 0 frame {f}: pap_pos must not pop in mid-shot"
        );
    }
    // Frame `270` is the outgoing `Key 0x10` cut frame of Shot 2; Shot 3 starts at `271`.
    for f in [271u16, 307, 378, 392] {
        papa.seek_to_frame(f as f32, false);
        let door = papa
            .actors
            .iter()
            .find(|a| a.actor_name == "b_d00_pos")
            .unwrap();
        assert!(
            door.visible && !door.culled_offscreen_4x3,
            "papa_agl_a Shot 3 frame {f}: b_d00_pos must not pop in/out mid-shot"
        );
    }

    // Strict 4:3 Vanilla PS2 framing never culls any script-visible actor.
    let Some(mut vanilla) = load_retail_player("killer_edi", CutsceneWidescreenMode::Pillarbox4x3)
    else {
        return;
    };
    vanilla.seek_to_frame(0.0, false);
    for actor in &vanilla.actors {
        assert!(!actor.culled_offscreen_4x3);
    }
}

#[test]
fn sh2_427_go_to_ura_chain_transitions_to_hp170_with_retail_flags_and_pose() {
    for caller_post_pos in [None, Some([-140_000.0, 0.0, -20_000.0])] {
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
        sim.scenario.flags.set(521, true);
        sim.scenario.can_quicksave = false;
        orch.active_manifest = Some(sh2_core::campaign::resolve_stage_manifest(
            22,
            Some("hp37"),
            false,
            false,
        ));

        let mut effects = CampaignEffects::default();
        orch.start_drama_demo(
            DramaDemoTrigger {
                demo_no: STG22_GO_TO_URA_A_DEMO_NO,
                demo_id: Some("go_to_ura_a"),
                post_pos: caller_post_pos,
                post_yaw: caller_post_pos.map(|_| 0.0),
                restore_policy: PostSequenceRestorePolicy::ReevaluateAtPlayerPose,
            },
            &mut effects,
        );

        // Finishing `go_to_ura_a` (42) must run Stage 22 #3's post-demo cleanup (despawn Flesh
        // Lips `0x0a..=0x0c`, set flags `213`/`215`, clear `521`) AND pre-load `hp170` via
        // `DoorTransition` BEFORE `go_to_ura_b` (43) starts (matching retail `Event_List[4]`
        // `act_type = 5` `MovePlusProgram` `0x008d6e58`, `SH2-524`).
        let input = CampaignTickInput {
            drama_demo_finished: true,
            ..CampaignTickInput::default()
        };
        orch.step_into(&mut sim, &input, 1.0 / 60.0, &mut effects);
        assert!(sim.scenario.flags.get(STG22_FLAG_GO_TO_URA_A_DONE));
        assert!(sim.scenario.flags.get(STG22_FLAG_FLESH_LIPS_DESPAWNED));
        assert!(!sim.scenario.flags.get(521));
        assert_eq!(effects.scripted_enemy_despawns.len(), 3);
        let despawned_ids: Vec<i16> = effects
            .scripted_enemy_despawns
            .iter()
            .map(|d| {
                assert_eq!(d.kind, 0x0203);
                d.id
            })
            .collect();
        assert_eq!(despawned_ids, vec![0x0a, 0x0b, 0x0c]);
        match &orch.phase {
            CampaignPhase::DoorTransition {
                command,
                resolved_room,
                ..
            } => {
                assert_eq!(command.dest_stage, 22);
                assert_eq!(resolved_room, STG22_GO_TO_URA_B_ROOM_ID);
                assert_eq!(command.dest_pos, STG22_GO_TO_URA_B_POST_POS_MM);
            }
            other => panic!("expected pre-demo DoorTransition to hp170, got {other:?}"),
        }

        // Drive `connectMain` for `hp170` to completion; it must launch `go_to_ura_b` (43)
        // with `hp170` already resident as `active_manifest`.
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
                chain_cursor: 1,
                ..
            }
        ));
        assert_eq!(
            orch.active_manifest.as_ref().map(|m| m.room_id.as_str()),
            Some(STG22_GO_TO_URA_B_ROOM_ID)
        );

        // Advance past the initial fade-in during `go_to_ura_b` playback (`~16s` / 490 frames).
        for _ in 0..120 {
            orch.step_into(&mut sim, &idle, 1.0 / 60.0, &mut effects);
        }
        assert_eq!(orch.fade.black_alpha(), 0.0);

        // Finishing `go_to_ura_b` (43) sets flags 212 & 214, restores `can_quicksave = true`,
        // places James at `0x008d73a4` yaw `-PI/2`, and cuts SEAMLESSLY into `ActiveGameplay`
        // with zero black fade and zero redundant `DoorTransition` disk reload (`SH2-524`).
        orch.step_into(&mut sim, &input, 1.0 / 60.0, &mut effects);
        assert!(sim.scenario.flags.get(STG22_FLAG_GO_TO_URA_B_EVENT_DONE));
        assert!(sim.scenario.flags.get(STG22_FLAG_GO_TO_URA_B_DONE));
        assert!(sim.scenario.can_quicksave);
        assert_eq!(
            sim.scenario.player_position.to_array(),
            STG22_GO_TO_URA_B_POST_POS_MM
        );
        assert!((sim.scenario.player_yaw - (-FRAC_PI_2)).abs() < 1e-6);
        assert!((STG22_GO_TO_URA_B_POST_YAW_RAD - (-FRAC_PI_2)).abs() < 1e-6);
        assert_eq!(orch.fade.black_alpha(), 0.0);
        assert!(
            matches!(orch.phase, CampaignPhase::ActiveGameplay),
            "expected seamless ActiveGameplay in hp170, got {:?}",
            orch.phase
        );
        assert!(effects.load_room.is_none());
    }
}

#[test]
fn sh2_427_stage5_machi_does_not_trigger_hospital_go_to_ura_a_effects() {
    let mut sim = SimulationCore::new(ScenarioKind::LetterFromSilentHeaven);
    sim.scenario.current_stage = 5;
    sim.scenario.flags.set(521, true);
    let mut effects = CampaignEffects::default();
    apply_post_demo_stage_effects(STG22_GO_TO_URA_A_DEMO_NO, &mut sim, &mut effects);
    assert!(!sim.scenario.flags.get(STG22_FLAG_GO_TO_URA_A_DONE));
    assert!(!sim.scenario.flags.get(STG22_FLAG_FLESH_LIPS_DESPAWNED));
    assert!(sim.scenario.flags.get(521));
    assert!(effects.scripted_enemy_despawns.is_empty());

    // Conversely, Stage 22 `demo_no == 42` despawns all 3 Flesh Lips and updates flags 213/215/521.
    sim.scenario.current_stage = 22;
    apply_post_demo_stage_effects(STG22_GO_TO_URA_A_DEMO_NO, &mut sim, &mut effects);
    assert!(sim.scenario.flags.get(STG22_FLAG_GO_TO_URA_A_DONE));
    assert!(sim.scenario.flags.get(STG22_FLAG_FLESH_LIPS_DESPAWNED));
    assert!(!sim.scenario.flags.get(521));
    assert_eq!(effects.scripted_enemy_despawns.len(), 3);

    // `apply_post_demo_stage_flags` also handles unique `demo_no == 43` (`flag(214)`).
    let mut flags = EventFlags::default();
    apply_post_demo_stage_flags(STG22_GO_TO_URA_B_DEMO_NO, &mut flags);
    assert!(flags.get(STG22_FLAG_GO_TO_URA_B_DONE));
}
