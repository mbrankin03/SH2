//! Layer 3 deterministic + retail-asset integration tests for SH2-259:
//! - Area 1c: Pete's Bowl-O-Rama (`bw01`, Stage 15) post-`bp_edi_1` seated Eddie & `b_piz`
//!   (`sh2pc.exe` `stg_bowling` `EvRoomInit` `0x00591c00`, `ev_prog[2]` `0x005918e1..0x0059194e`).
//! - Area 2: Brookhaven Hospital 1F (`hp01`, Stage 18) canonical entry pose via `stage_change_mode()`
//!   (Selector `0x10`, `SLUS_202.28` `EventExecMove` `0x001aa670`).
//! - Area 3: Lakeview Hotel 1F Otherworld (`ru69`, Stage 44) James & Mary corridor conversation
//!   (`sh2pc.exe` `stg_hotel_1f_b` `EvAllTime` `0x005767e0`, `FUN_004a02c0`, `0x008c8430`).
//! - Area 4a: Lakeview Hotel Final Boss (`ru73` + `ru74`, Stages `48..=51`) `player_y_mm` visibility
//!   (`sh2pc.exe` `stg_end_recovery` `EvAllTime` `0x00440968..0x00440a8a`).

use std::path::PathBuf;

use sh2_core::campaign::{
    evaluate_stage_room_npcs, resolve_canonical_stage_entry_pose, CampaignNpcKind,
    CampaignOrchestrator, CampaignPhase, CampaignTickInput,
};
use sh2_core::config::{ActionDifficulty, OutdoorStreamingMode, RiddleDifficulty};
use sh2_core::endings::{
    evaluate_ambient_voice_subtitle_msg_id, MaryCorridorMonologueState,
    FLAG_MARY_HALLWAY_MONOLOGUE_COMPLETE, FLAG_MARY_HALLWAY_MONOLOGUE_STARTED,
    MARY_CORRIDOR_SUBTITLE_MSG_START, MARY_CORRIDOR_SUBTITLE_WINDOWS,
    MARY_CORRIDOR_VOICE_AFS_INDEX, SE_MARY_CORRIDOR_MONOLOGUE,
};
use sh2_core::events::stageparts::{stageparts_tick, StagePartsContext, StagePartsState};
use sh2_core::events::EventFlags;
use sh2_core::scenario::ScenarioKind;
use sh2_core::SimulationCore;

#[test]
fn sh2_259_area1c_stage15_bowling_spawns_seated_eddie_and_b_piz_between_flags_159_and_251() {
    let mut flags = EventFlags::new();
    // Before `bp_edi_1` (`flag 159 == false`): neither Eddie nor `b_piz` spawned by `EvRoomInit`.
    assert!(evaluate_stage_room_npcs(15, &flags).is_empty());

    // After `bp_edi_1` (`flag 159 == true`) and before `bp_edi_2` (`flag 251 == false`):
    // seated Eddie (`0x0108`) and `b_piz` (`0x042e`) spawn at exact `0x008dac24` / `0x008dac64`.
    flags.set(159, true);
    let spawns = evaluate_stage_room_npcs(15, &flags);
    assert_eq!(spawns.len(), 2);

    assert_eq!(spawns[0].kind, CampaignNpcKind::Eddie);
    assert_eq!(spawns[0].chara_kind, 0x0108);
    assert_eq!(spawns[0].anm_rel_path, "data/demo/bp_edi_2/hhh_edi.anm");
    assert_eq!(spawns[0].anim_id, 0x12c2);
    assert_eq!(spawns[0].position_mm, [15_148.01, 167.173_52, 17_269.37]);
    assert!((spawns[0].yaw_rad - std::f32::consts::PI).abs() < 1e-6);
    assert_eq!(spawns[0].anim_clip.start_frame, 0);
    assert_eq!(spawns[0].anim_clip.end_frame, 70);

    assert_eq!(spawns[1].kind, CampaignNpcKind::PizzaBox);
    assert_eq!(spawns[1].chara_kind, 0x042e);
    assert_eq!(spawns[1].anm_rel_path, "data/demo/bp_edi_2/b_piz.anm");
    assert_eq!(spawns[1].anim_id, 0x282d);
    assert_eq!(spawns[1].position_mm, [15_094.127, -441.493_84, 17_609.965]);
    assert!((spawns[1].yaw_rad - std::f32::consts::PI).abs() < 1e-6);
    assert_eq!(spawns[1].anim_clip.start_frame, 0);
    assert_eq!(spawns[1].anim_clip.end_frame, 70);

    // After `bp_edi_2` (`flag 251 == true`): Eddie & `b_piz` leave `bw01`.
    flags.set(251, true);
    assert!(evaluate_stage_room_npcs(15, &flags).is_empty());
}

#[test]
fn sh2_259_area2_stage18_hp01_canonical_spawn_is_covered_by_retail_hp01_cam() {
    let (pos, yaw) = resolve_canonical_stage_entry_pose(18);
    assert!(
        (pos[0] - (-20_000.0)).abs() < 1.0
            && pos[1].abs() < 1.0
            && (pos[2] - (-16_300.0)).abs() < 1.0,
        "Expected Stage 14 -> Stage 18 entry at [-20000.0, 0.0, -16300.0], got {pos:?}"
    );
    assert!(yaw.is_finite());

    let cam_path = PathBuf::from(
        "../../Silent-Hill-2-Restless-Dreams_Win_EN_Full-Rip/Silent Hill 2/data/bg/hp/hp01.cam",
    );
    if cam_path.exists() {
        let bytes = std::fs::read(&cam_path).expect("read hp01.cam");
        let cam = sh2_assets::formats::cam::parse_cam(&bytes).expect("parse hp01.cam");
        let covered = cam
            .records
            .iter()
            .any(|r| r.lim_sw.contains_point(pos, 0.0));
        assert!(
            covered,
            "Canonical Stage 18 spawn {pos:?} must fall inside an hp01.cam volume"
        );
    }
}

#[test]
fn sh2_259_area3_stage44_ru69_emits_ambient_voice_stream_flags_and_26_subtitles() {
    // 1. Verify exact 26-entry `(start, end)` table (`sh2pc.exe` `0x008c8430`).
    assert_eq!(MARY_CORRIDOR_SUBTITLE_WINDOWS.len(), 26);
    assert_eq!(
        evaluate_ambient_voice_subtitle_msg_id(
            &MARY_CORRIDOR_SUBTITLE_WINDOWS,
            MARY_CORRIDOR_SUBTITLE_MSG_START,
            36.0
        ),
        None
    );
    assert_eq!(
        evaluate_ambient_voice_subtitle_msg_id(
            &MARY_CORRIDOR_SUBTITLE_WINDOWS,
            MARY_CORRIDOR_SUBTITLE_MSG_START,
            37.0
        ),
        Some(17)
    );
    assert_eq!(
        evaluate_ambient_voice_subtitle_msg_id(
            &MARY_CORRIDOR_SUBTITLE_WINDOWS,
            MARY_CORRIDOR_SUBTITLE_MSG_START,
            1700.0
        ),
        None // gap between window 17 (1617..=1689) and window 18 (1734..=1845)
    );
    assert_eq!(
        evaluate_ambient_voice_subtitle_msg_id(
            &MARY_CORRIDOR_SUBTITLE_WINDOWS,
            MARY_CORRIDOR_SUBTITLE_MSG_START,
            2430.0
        ),
        Some(42)
    );
    assert_eq!(
        evaluate_ambient_voice_subtitle_msg_id(
            &MARY_CORRIDOR_SUBTITLE_WINDOWS,
            MARY_CORRIDOR_SUBTITLE_MSG_START,
            2431.0
        ),
        None
    );

    // 2. Drive `CampaignOrchestrator` in Stage 44 Room `0xba` (`ru69`, cell `0x250`) through delay -> play -> complete.
    let mut sim = SimulationCore::new(ScenarioKind::LetterFromSilentHeaven);
    sim.scenario.current_stage = 44;
    sim.scenario.current_room = "ru69".to_owned();
    sim.scenario.player_position = glam::Vec3::new(45_000.0, 0.0, 5_000.0);
    let mut orch = CampaignOrchestrator::new_game(
        ScenarioKind::LetterFromSilentHeaven,
        ActionDifficulty::Normal,
        RiddleDifficulty::Normal,
        OutdoorStreamingMode::default(),
        false,
    );
    orch.phase = CampaignPhase::ActiveGameplay;
    let input = CampaignTickInput::default();

    // Enter Room `0xba` and wait 3.5 s (`MARY_CORRIDOR_START_DELAY_SECS`).
    let mut emitted_stream = None;
    for _ in 0..220 {
        let eff = orch.step(&mut sim, &input, 1.0 / 60.0);
        if let Some(cmd) = eff.ambient_voice_stream {
            emitted_stream = Some(cmd);
            break;
        }
    }
    let stream = emitted_stream.expect("Entering ru69 for >= 3.5s must emit AmbientVoiceStream");
    assert_eq!(stream.voice_afs_index, MARY_CORRIDOR_VOICE_AFS_INDEX);
    assert_eq!(stream.se_id, SE_MARY_CORRIDOR_MONOLOGUE);
    assert_eq!(stream.stage_id, 44);
    assert_eq!(stream.msg_start, 17);
    assert!(sim.scenario.flags.get(FLAG_MARY_HALLWAY_MONOLOGUE_STARTED));
    assert!(!sim.scenario.flags.get(FLAG_MARY_HALLWAY_MONOLOGUE_COMPLETE));

    // Advance 80.5 seconds (2415 frames @ 30 Hz) to earn Flag 624.
    for _ in 0..81 {
        let _ = orch.step(&mut sim, &input, 1.0);
    }
    assert_eq!(
        sim.scenario.ending_tracker.corridor_monologue,
        MaryCorridorMonologueState::Completed
    );
    assert!(sim.scenario.flags.get(FLAG_MARY_HALLWAY_MONOLOGUE_COMPLETE));
}

#[test]
fn sh2_259_area4a_stages_48_to_51_ru73_ru74_y_boundaries_match_sh2pc() {
    let flags = EventFlags::new();
    let mut state = StagePartsState::default();

    for stage_id in 48..=51u16 {
        // Y = -2500 (catwalk grating): ru73 bits 1,2,3 ON; ru74 hidden.
        let out_cat = stageparts_tick(
            &mut state,
            &StagePartsContext {
                stage_id,
                room_id: 0x49,
                player_y_mm: -2500.0,
                player_pos_xz: [0.0, 0.0],
                cutscene_id: 0,
                cutscene_frame: 0.0,
                dt_secs: 0.0,
                flags: &flags,
                has_blue_gem: false,
                enable_sh2ee_fixes: false,
            },
        );
        assert!(out_cat.visibility.is_batch_visible(0x49, 0, 2)); // bit 1
        assert!(out_cat.visibility.is_batch_visible(0x49, 0, 3)); // bit 2
        assert!(out_cat.visibility.is_batch_visible(0x49, 0, 4)); // bit 3
        assert!(!out_cat.visibility.is_batch_visible(0x49, 0, 1)); // bit 0
        assert!(!out_cat.visibility.is_batch_visible(0x49, 0, 5)); // bit 4
        assert!(!out_cat.visibility.is_batch_visible(0x4c, 0, 1)); // ru74 hidden

        // Y = -14500 (rooftop): ru73 bits 0,4 ON; ru74 bit 0 ON.
        let out_roof = stageparts_tick(
            &mut state,
            &StagePartsContext {
                stage_id,
                room_id: 0x49,
                player_y_mm: -14_500.0,
                player_pos_xz: [0.0, 0.0],
                cutscene_id: 0,
                cutscene_frame: 0.0,
                dt_secs: 0.0,
                flags: &flags,
                has_blue_gem: false,
                enable_sh2ee_fixes: false,
            },
        );
        assert!(out_roof.visibility.is_batch_visible(0x49, 0, 1)); // bit 0
        assert!(out_roof.visibility.is_batch_visible(0x49, 0, 5)); // bit 4
        assert!(out_roof.visibility.is_batch_visible(0x4c, 0, 1)); // ru74 bit 0 visible

        // `SH2-407` (`FinalBossRoomFix.cpp:28-41`): at rooftop `Y = -16005.0`, strict Vanilla
        // hides bottom walkway (`bit 2` -> `geo_id 3`) & bottom floor (`bit 3` -> `geo_id 4`),
        // while `enable_sh2ee_fixes: true` keeps both spawned so looking down through the grating
        // seals the shaft bottom (`Y = +4000`).
        let out_top_vanilla = stageparts_tick(
            &mut state,
            &StagePartsContext {
                stage_id,
                room_id: 0x49,
                player_y_mm: -16_005.0,
                player_pos_xz: [61_318.0, 56_255.0],
                cutscene_id: 0,
                cutscene_frame: 0.0,
                dt_secs: 0.0,
                flags: &flags,
                has_blue_gem: false,
                enable_sh2ee_fixes: false,
            },
        );
        assert!(!out_top_vanilla.visibility.is_batch_visible(0x49, 0, 3)); // bit 2 hidden in Vanilla
        assert!(!out_top_vanilla.visibility.is_batch_visible(0x49, 0, 4)); // bit 3 hidden in Vanilla

        let out_top_sh2ee = stageparts_tick(
            &mut state,
            &StagePartsContext {
                stage_id,
                room_id: 0x49,
                player_y_mm: -16_005.0,
                player_pos_xz: [61_318.0, 56_255.0],
                cutscene_id: 0,
                cutscene_frame: 0.0,
                dt_secs: 0.0,
                flags: &flags,
                has_blue_gem: false,
                enable_sh2ee_fixes: true,
            },
        );
        assert!(out_top_sh2ee.visibility.is_batch_visible(0x49, 0, 3)); // bit 2 bottom walkway visible
        assert!(out_top_sh2ee.visibility.is_batch_visible(0x49, 0, 4)); // bit 3 bottom floor visible
        assert!(!out_top_sh2ee.visibility.is_batch_visible(0x4c, 0, 1)); // ru74 bed still hidden at -16005
    }
}
