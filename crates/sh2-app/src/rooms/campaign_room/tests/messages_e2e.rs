//! Retail `.mes` decoding, `voice.afs` audio pack parity, and `SH2-213` multi-page
//! event-message + gamepad confirm/dismiss E2E tests.

use super::super::messages::{
    draw_campaign_message, draw_campaign_message_spans, load_mes_table, stage_mes_rel_path,
    CampaignMessageSource, CampaignMessageState, MessageInputOutcome, COMMON_MES_REL_PATH,
};
use super::super::{apply_campaign_confirm_or_cancel, apply_campaign_gamepad_snapshot};
use sh2_assets::formats::mes::{DialogueMessage, MessageTable};
use sh2_assets::AssetPathResolver;
use sh2_core::campaign::{CampaignOrchestrator, CampaignPhase, CampaignTickInput};
use sh2_core::config::OutdoorStreamingMode;
use sh2_core::SimulationCore;
use sh2_ui::TextRasterizer;

#[test]
fn test_all_58_stages_resolve_to_existing_retail_mes_files() {
    let resolver = AssetPathResolver::resolve();
    if !resolver.data_dir.exists() {
        return;
    }

    for stage_id in 1..=58u16 {
        let rel = stage_mes_rel_path(stage_id)
            .unwrap_or_else(|| panic!("Stage {stage_id} must map to a retail .mes path"));
        let table = load_mes_table(rel, false)
            .unwrap_or_else(|| panic!("Stage {stage_id} retail .mes failed to load from {rel}"));
        assert!(
            !table.messages.is_empty(),
            "Stage {stage_id} ({rel}) must contain at least one message"
        );
    }

    let common = load_mes_table(COMMON_MES_REL_PATH, false)
        .expect("common_msg_e.mes must load from retail assets");
    assert_eq!(common.get_text(4), Some("It's locked."));
    assert_eq!(common.get_text(5), Some("Now it's unlocked."));
    assert_eq!(common.get_text(9), Some("I got handgun bullets."));
    assert_eq!(common.get_text(17), Some("DUALSHOCK®2 not connected"));
    for msg in &common.messages {
        // Message 8 legitimately contains "What's this...?"
        if msg.id != 8 {
            assert!(
                !msg.text.contains('?'),
                "Unexpected '?' leak in common_msg_e.mes[{}]: {:?}",
                msg.id,
                msg.text
            );
        }
    }
}

#[test]
fn test_stage_observation_mes_clean_decoding_and_pagination_lifecycle() {
    let resolver = AssetPathResolver::resolve();
    if !resolver.data_dir.exists() {
        return;
    }

    let obs = load_mes_table("etc/message/stage_observation_msg_e.mes", false)
        .expect("stage_observation_msg_e.mes must load");
    assert_eq!(
        obs.get_text(2),
        Some("There's a map in the car.\nIt might be a good idea to take it.")
    );
    assert_eq!(obs.get_text(3), Some("There's nothing else worth taking."));

    let msg5 = obs.get(5).expect("stage_observation_msg_e.mes[5]");
    assert_eq!(msg5.pages.len(), 2);
    assert_eq!(msg5.pages[0], "There's nothing on the\npassenger's seat.");
    assert_eq!(msg5.pages[1], "The map is on the driver's seat.");

    // Verify zero unexpected control-code '?' leaks across stage_observation_msg_e.mes.
    for msg in &obs.messages {
        for ch in msg.text.chars() {
            assert!(
                ch == '\n' || ch == '\x0C' || !ch.is_control(),
                "Unexpected control char {ch:?} in stage_observation_msg_e.mes[{}]",
                msg.id
            );
        }
    }

    // Standalone multi-page dismiss lifecycle (page 0 -> page 1 -> cleared).
    let mut hud = CampaignMessageState::default();
    hud.apply_effects(3, false, Some(5), None, false, false);
    assert_eq!(
        hud.active_page_text(),
        Some("There's nothing on the\npassenger's seat.")
    );
    assert_eq!(
        hud.handle_dismiss_input(),
        MessageInputOutcome::AdvancedPage
    );
    assert_eq!(
        hud.active_page_text(),
        Some("The map is on the driver's seat.")
    );
    assert_eq!(hud.handle_dismiss_input(), MessageInputOutcome::Dismissed);
    assert_eq!(hud.active_page_text(), None);
    assert_eq!(hud.handle_dismiss_input(), MessageInputOutcome::NotActive);
}

#[test]
fn test_sh2_188_first_toilet_voice_afs_loader_respects_audio_pack_and_decodes_non_silent_pcm() {
    let resolver = AssetPathResolver::resolve();
    if !resolver.data_dir.exists() {
        return;
    }

    for pack in [
        sh2_core::AudioPackSource::EnhancedLossless,
        sh2_core::AudioPackSource::Ps2Original,
    ] {
        let wav = crate::assets::load_cutscene_voice_wav_for_source(117, pack)
            .unwrap_or_else(|| panic!("voice.afs[117] must decode for {pack:?}"));
        assert_eq!(wav.sample_rate, 44_100);
        assert_eq!(wav.channels, 2);
        assert_eq!(wav.bits_per_sample, 16);

        // Speech window (`11.0s..14.6s`, frames `576..684`) must contain non-silent 16-bit PCM.
        let bytes_per_sec = 44_100 * 2 * 2;
        let speech_end = wav.data.len().min(14 * bytes_per_sec + bytes_per_sec / 2);
        let speech_slice = &wav.data[11 * bytes_per_sec..speech_end];
        let peak = speech_slice
            .as_chunks::<2>()
            .0
            .iter()
            .map(|c| i16::from_le_bytes(*c).unsigned_abs())
            .max()
            .unwrap_or(0);
        assert!(
            peak > 8_000,
            "voice.afs[117] ({pack:?}) speech window must have strong non-silent PCM (peak={peak})"
        );
    }
}

#[test]
fn test_program_driven_message_and_clear_lifecycle() {
    let stage_tbl = MessageTable {
        messages: vec![
            DialogueMessage {
                id: 0,
                pages: vec!["Stage msg 0".to_string()],
                colored_pages: Vec::new(),
                page_meta: Vec::new(),
                text: "Stage msg 0".to_string(),
            },
            DialogueMessage {
                id: 1,
                pages: vec!["Page A".to_string(), "Page B".to_string()],
                colored_pages: Vec::new(),
                page_meta: Vec::new(),
                text: "Page A\x0CPage B".to_string(),
            },
        ],
    };
    let common_tbl = MessageTable {
        messages: vec![DialogueMessage {
            id: 0,
            pages: vec!["It's locked.".to_string()],
            colored_pages: Vec::new(),
            page_meta: Vec::new(),
            text: "It's locked.".to_string(),
        }],
    };

    let mut hud = CampaignMessageState::default();
    hud.set_tables_for_test(3, stage_tbl, common_tbl);

    // Program-driven message stays active until `clear_message` is emitted.
    hud.apply_effects(3, false, Some(0), None, false, true);
    assert_eq!(
        hud.active().map(|a| a.source),
        Some(CampaignMessageSource::Stage)
    );
    assert_eq!(hud.active_page_text(), Some("Stage msg 0"));
    assert_eq!(hud.handle_dismiss_input(), MessageInputOutcome::NotActive);
    assert_eq!(hud.active_page_text(), Some("Stage msg 0"));

    // Clear message resets active display.
    hud.apply_effects(3, false, None, None, true, false);
    assert_eq!(hud.active_page_text(), None);

    // Common message displays and dismisses on user confirm.
    hud.apply_effects(3, false, None, Some(0), false, false);
    assert_eq!(
        hud.active().map(|a| a.source),
        Some(CampaignMessageSource::Common)
    );
    assert_eq!(hud.active_page_text(), Some("It's locked."));
    assert_eq!(hud.handle_dismiss_input(), MessageInputOutcome::Dismissed);
    assert_eq!(hud.active_page_text(), None);
}

/// End-to-end regression test (`SH2-213`): pressing Interact at retail `EvKind::Message` trigger
/// volumes in Stage 5 Town East (`ACT1_TOWN_EAST_EVENT_LIST[38]`, `stage_town_east_msg_e.mes[1]`)
/// and Stage 3 Observation Deck (`ACT1_OBSERVATION_EVENT_LIST[4]`, multi-page
/// `stage_observation_msg_e.mes[5]`) must:
/// 1. Display the exact decoded `.mes` string on screen without self-dismissing on frame 0,
/// 2. Lock player locomotion while the message is open (`orch.player_locked == true`),
/// 3. Advance multi-page messages without prematurely dismissing `EventEngine`, and
/// 4. Dismiss the message and unlock the player only on the final Confirm press.
#[test]
fn test_sh2_213_stage5_town_east_and_stage3_observation_evkind_message_e2e_and_multipage_lifecycle()
{
    let resolver = AssetPathResolver::resolve();
    if !resolver.data_dir.exists() {
        return;
    }

    // --- Part A: Stage 5 Silent Hill Town East (`ACT1_TOWN_EAST_EVENT_LIST[38]`, `msg = 1`) ---
    let mut sim = SimulationCore::new(sh2_core::ScenarioKind::LetterFromSilentHeaven);
    let mut orch = CampaignOrchestrator::from_saved_stage(
        5,
        Some("cb01".to_string()),
        [-60_000.0, 0.0, 41_450.0],
        0.0,
        OutdoorStreamingMode::ClassicPs2LoadBg2x2,
        false,
    );
    orch.phase = CampaignPhase::ActiveGameplay;
    orch.fade = Default::default();
    orch.player_locked = false;
    sim.scenario.current_stage = 5;
    sim.snap_player_transform(glam::Vec3::new(-60_000.0, 0.0, 41_450.0), 0.0);

    let mut hud = CampaignMessageState::default();
    let mut pending = CampaignTickInput::default();

    // Frame 0: Press Interact (Confirm edge, no message active).
    let consumed = apply_campaign_confirm_or_cancel(&mut hud, &mut pending, false, true, false);
    assert!(!consumed);
    assert!(pending.action_pressed);
    assert!(
        !pending.message_dismissed,
        "SH2-213: triggering Interact when no message is active must NOT set message_dismissed"
    );

    let tick0 = std::mem::take(&mut pending);
    let eff0 = orch.step(&mut sim, &tick0, 1.0 / 60.0);
    assert_eq!(eff0.stage_message, Some(1));
    assert!(!eff0.clear_message);
    assert!(
        orch.player_locked,
        "EventExecMessage must lock player control while flavor text is displayed"
    );
    assert!(!eff0.allow_gameplay_sim);

    hud.apply_effects(
        5,
        false,
        eff0.stage_message,
        eff0.common_message,
        eff0.clear_message,
        sim.scenario.prog_runner.is_running(),
    );
    let town_east_tbl =
        load_mes_table("etc/message/stage_town_east_msg_e.mes", false).expect("town east .mes");
    let expected_page0 = town_east_tbl
        .get(1)
        .and_then(|m| m.pages.first())
        .map(String::as_str)
        .expect("stage_town_east_msg_e.mes[1] page 0");
    assert_eq!(hud.active_page_text(), Some(expected_page0));

    // Render Stage 5 Town East flavor text into an offscreen rasterizer and verify crisp pixels.
    let mut rast = TextRasterizer::new(640, 480);
    rast.fill_rect(0, 0, 640, 480, [18, 20, 24, 255]);
    if let Some(spans) = hud.active_page_spans() {
        draw_campaign_message_spans(&mut rast, spans);
    } else if let Some(text) = hud.active_page_text() {
        draw_campaign_message(&mut rast, text);
    }
    let lit_pixels = rast
        .pixels
        .as_chunks::<4>()
        .0
        .iter()
        .filter(|px| px[0] > 180 && px[1] > 180 && px[2] > 180)
        .count();
    assert!(
        lit_pixels > 200,
        "Decoded Stage 5 Town East flavor text must render visibly (lit_pixels={lit_pixels})"
    );
    super::harness::save_preview_png_in_env_dir(
        "SH2_PREVIEW_OUT",
        "sh2_213_town_east_msg_preview.png",
        &rast.pixels,
        640,
        480,
    );

    // Idle frames: message stays visible and player remains locked.
    for _ in 0..10 {
        let eff_idle = orch.step(&mut sim, &CampaignTickInput::default(), 1.0 / 60.0);
        hud.apply_effects(
            5,
            false,
            eff_idle.stage_message,
            eff_idle.common_message,
            eff_idle.clear_message,
            sim.scenario.prog_runner.is_running(),
        );
        assert!(orch.player_locked);
        assert_eq!(hud.active_page_text(), Some(expected_page0));
    }

    // Confirm through any remaining pages of stage_town_east_msg_e.mes[1] until dismissed.
    let total_pages = town_east_tbl.get(1).map_or(1, |m| m.pages.len().max(1));
    for page in 0..total_pages {
        let consumed_next =
            apply_campaign_confirm_or_cancel(&mut hud, &mut pending, false, true, false);
        assert!(consumed_next);
        assert!(!pending.action_pressed);
        if page + 1 < total_pages {
            assert!(!pending.message_dismissed);
        } else {
            assert!(pending.message_dismissed);
        }
        let tick_n = std::mem::take(&mut pending);
        let eff_n = orch.step(&mut sim, &tick_n, 1.0 / 60.0);
        hud.apply_effects(
            5,
            false,
            eff_n.stage_message,
            eff_n.common_message,
            eff_n.clear_message,
            sim.scenario.prog_runner.is_running(),
        );
    }
    assert_eq!(hud.active_page_text(), None);
    assert!(
        !orch.player_locked,
        "Player must unlock after dismissing the final page of EventExecMessage"
    );

    // --- Part B: Stage 3 Observation Deck multi-page `EvKind::Message` (`msg = 5`, 2 pages) ---
    let mut sim3 = SimulationCore::new(sh2_core::ScenarioKind::LetterFromSilentHeaven);
    let mut orch3 = CampaignOrchestrator::from_saved_stage(
        3,
        Some("ob01".to_string()),
        [16_328.9, 0.0, -3_537.7],
        (-0.848f32).atan2(-0.530),
        OutdoorStreamingMode::ClassicPs2LoadBg2x2,
        false,
    );
    orch3.phase = CampaignPhase::ActiveGameplay;
    orch3.fade = Default::default();
    orch3.player_locked = false;
    sim3.scenario.current_stage = 3;
    sim3.scenario.flags.set(24, false);
    sim3.scenario.flags.set(34, true);
    sim3.snap_player_transform(
        glam::Vec3::new(16_328.9, 0.0, -3_537.7),
        (-0.848f32).atan2(-0.530),
    );

    let mut hud3 = CampaignMessageState::default();
    let mut pending3 = CampaignTickInput::default();
    assert!(!apply_campaign_confirm_or_cancel(
        &mut hud3,
        &mut pending3,
        false,
        true,
        false,
    ));
    let eff3_0 = orch3.step(&mut sim3, &std::mem::take(&mut pending3), 1.0 / 60.0);
    assert_eq!(eff3_0.stage_message, Some(5));
    assert!(orch3.player_locked);
    hud3.apply_effects(
        3,
        false,
        eff3_0.stage_message,
        None,
        eff3_0.clear_message,
        false,
    );
    assert_eq!(
        hud3.active_page_text(),
        Some("There's nothing on the\npassenger's seat.")
    );

    // Page 0 -> Page 1: must NOT set `message_dismissed` or unlock player.
    assert!(apply_campaign_confirm_or_cancel(
        &mut hud3,
        &mut pending3,
        false,
        true,
        false,
    ));
    assert!(!pending3.message_dismissed);
    let eff3_1 = orch3.step(&mut sim3, &std::mem::take(&mut pending3), 1.0 / 60.0);
    assert!(!eff3_1.clear_message);
    assert!(orch3.player_locked);
    hud3.apply_effects(
        3,
        false,
        eff3_1.stage_message,
        None,
        eff3_1.clear_message,
        false,
    );
    assert_eq!(
        hud3.active_page_text(),
        Some("The map is on the driver's seat.")
    );

    // Page 1 -> Dismissed: sets `message_dismissed`, clears message, unlocks player.
    assert!(apply_campaign_confirm_or_cancel(
        &mut hud3,
        &mut pending3,
        false,
        true,
        false,
    ));
    assert!(pending3.message_dismissed);
    let eff3_2 = orch3.step(&mut sim3, &std::mem::take(&mut pending3), 1.0 / 60.0);
    assert!(eff3_2.clear_message);
    assert!(!orch3.player_locked);
    hud3.apply_effects(
        3,
        false,
        eff3_2.stage_message,
        None,
        eff3_2.clear_message,
        false,
    );
    assert_eq!(hud3.active_page_text(), None);
}

/// Regression test (`SH2-213`): gamepad Confirm (`Button::South`) rising edge triggers Campaign
/// interaction, held button frames do not prematurely dismiss, and a fresh press dismisses.
#[test]
fn test_sh2_213_gamepad_confirm_edge_triggers_and_dismisses_campaign_message() {
    use crate::gamepad::{apply_gilrs_button, HeldGamepadButtons};
    use gilrs::Button;

    let stage_tbl = MessageTable {
        messages: vec![DialogueMessage {
            id: 0,
            pages: vec!["A sign reads: Silent Hill.".to_string()],
            colored_pages: Vec::new(),
            page_meta: Vec::new(),
            text: "A sign reads: Silent Hill.".to_string(),
        }],
    };
    let common_tbl = MessageTable { messages: vec![] };

    let mut hud = CampaignMessageState::default();
    hud.set_tables_for_test(5, stage_tbl, common_tbl);
    let mut held = HeldGamepadButtons::default();
    let mut pending = CampaignTickInput::default();

    // 1. Initial gamepad South press -> rising edge triggers `action_pressed`, NOT `message_dismissed`.
    let mut snap0 = sh2_core::GamepadSnapshot::default();
    apply_gilrs_button(&mut held, &mut snap0, Button::South, true);
    assert!(snap0.action_triggered);
    let consumed0 = apply_campaign_confirm_or_cancel(
        &mut hud,
        &mut pending,
        false,
        snap0.action_triggered,
        snap0.cancel_triggered,
    );
    assert!(!consumed0);
    assert!(pending.action_pressed);
    assert!(!pending.message_dismissed);

    // Message opens from `EventExecMessage`.
    hud.apply_effects(5, false, Some(0), None, false, false);
    assert_eq!(hud.active_page_text(), Some("A sign reads: Silent Hill."));

    // 2. Subsequent frame while South is still held -> `action_triggered == false`, stays open.
    pending = CampaignTickInput::default();
    let mut snap1 = sh2_core::GamepadSnapshot::default();
    apply_gilrs_button(&mut held, &mut snap1, Button::South, true);
    assert!(!snap1.action_triggered);
    let consumed1 = apply_campaign_confirm_or_cancel(
        &mut hud,
        &mut pending,
        false,
        snap1.action_triggered,
        snap1.cancel_triggered,
    );
    assert!(!consumed1);
    assert!(!pending.message_dismissed);
    assert_eq!(hud.active_page_text(), Some("A sign reads: Silent Hill."));

    // 3. Release South, then press South again -> rising edge dismisses message AND suppresses
    //    `action_pressed` / `action_triggered` / `cancel_*` on the cached snapshot so dismissing
    //    a message never leaks an unintended attack into `CombatArenaRoomController`.
    let mut snap_rel = sh2_core::GamepadSnapshot::default();
    apply_gilrs_button(&mut held, &mut snap_rel, Button::South, false);
    assert!(!snap_rel.action_triggered);

    let mut snap2 = sh2_core::GamepadSnapshot {
        ready_weapon_pressed: true,
        cancel_pressed: true,
        ..Default::default()
    };
    apply_gilrs_button(&mut held, &mut snap2, Button::South, true);
    assert!(snap2.action_pressed);
    assert!(snap2.action_triggered);
    let consumed2 =
        apply_campaign_gamepad_snapshot(&mut hud, &mut pending, false, false, &mut snap2);
    assert!(consumed2);
    assert!(!pending.action_pressed);
    assert!(pending.message_dismissed);
    assert_eq!(hud.active_page_text(), None);
    assert!(
        !snap2.action_pressed && !snap2.action_triggered,
        "Consumed gamepad Confirm must be cleared from frame_gamepad_snapshot"
    );
    assert!(
        !snap2.cancel_pressed && !snap2.cancel_triggered,
        "Consumed gamepad Cancel must be cleared from frame_gamepad_snapshot"
    );
    assert!(
        snap2.ready_weapon_pressed,
        "Unrelated gamepad state must remain untouched when suppressing consumed Confirm"
    );
}
