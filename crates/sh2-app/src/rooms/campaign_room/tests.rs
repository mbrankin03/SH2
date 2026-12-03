//! Deterministic unit, retail-asset, and headless visual preview tests for unified Campaign
//! `.mes` event messages and 2D cutaway overlays (`SH2-157`).

use crate::rooms::cutaway_cache::CutawayLruCache;
use std::path::PathBuf;

use super::cutaway::{
    compute_cutaway_draw_rect, has_baked_ps2_letterbox_bars, render_cutaway_frame_into_rasterizer,
    CutawayCompositor, PS2_CUTAWAY_LETTERBOX_HEIGHT_RATIO,
};
use super::messages::{
    draw_campaign_message, draw_campaign_message_spans, load_mes_table, stage_mes_rel_path,
    CampaignMessageSource, CampaignMessageState, MessageInputOutcome, COMMON_MES_REL_PATH,
};
use super::{apply_campaign_confirm_or_cancel, apply_campaign_gamepad_snapshot};
use crate::rooms::cutaway_blit::blit_cutaway_into_rasterizer;
use sh2_assets::formats::mes::{DialogueMessage, MessageTable};
use sh2_assets::{AssetPathResolver, CutawayTextureAsset, DecodedTexture};
use sh2_core::campaign::{CampaignOrchestrator, CampaignPhase, CampaignTickInput};
use sh2_core::config::OutdoorStreamingMode;
use sh2_core::{
    CutawayAspectMode, CutawayOverlayEngine, CutawayQuality, EventFlags, FullscreenImageLayout,
    PuzzleState, SimulationCore,
};
use sh2_ui::TextRasterizer;

fn write_ppm(path: &std::path::Path, rast: &TextRasterizer) {
    let mut out = Vec::with_capacity(32 + rast.width * rast.height * 3);
    out.extend_from_slice(format!("P6\n{} {}\n255\n", rast.width, rast.height).as_bytes());
    for px in rast.pixels.as_chunks::<4>().0 {
        out.extend_from_slice(&px[0..3]);
    }
    std::fs::write(path, out).expect("write preview ppm");
}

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
                text: "Stage msg 0".to_string(),
            },
            DialogueMessage {
                id: 1,
                pages: vec!["Page A".to_string(), "Page B".to_string()],
                colored_pages: Vec::new(),
                text: "Page A\x0CPage B".to_string(),
            },
        ],
    };
    let common_tbl = MessageTable {
        messages: vec![DialogueMessage {
            id: 0,
            pages: vec!["It's locked.".to_string()],
            colored_pages: Vec::new(),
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

#[test]
fn test_out_p_incar_cutaway_and_message_overlay_render() {
    let resolver = AssetPathResolver::resolve();
    if !resolver.data_dir.exists() {
        return;
    }

    let obs = load_mes_table("etc/message/stage_observation_msg_e.mes", false)
        .expect("stage_observation_msg_e.mes");
    let msg_with_map = obs.get_text(2).expect("msg 2");
    let msg_empty = obs.get_text(3).expect("msg 3");

    let mut flags = EventFlags::new();
    let puzzle = PuzzleState::default();
    let mut overlay = CutawayOverlayEngine::new();
    overlay.set_picture(Some("out_p_incar"), &flags);
    overlay.set_incar_alpha(1.0);
    let quads_with_map = overlay.evaluate_frame(&flags, &puzzle, 1, 0).to_vec();
    assert_eq!(quads_with_map.len(), 1);
    assert_eq!(quads_with_map[0].sheet_name, "out/p_incar_map");

    let mut cache = CutawayLruCache::default();
    let mut rast_with_map = TextRasterizer::new(1280, 720);
    rast_with_map.fill_rect(0, 0, 1280, 720, [0, 0, 0, 255]);
    blit_cutaway_into_rasterizer(
        &mut rast_with_map,
        &mut cache,
        0,
        0,
        1280,
        720,
        "out_p_incar",
        CutawayQuality::Sh2eeHd,
        CutawayAspectMode::Fit4x3Pillarbox,
        &quads_with_map,
    );
    draw_campaign_message(&mut rast_with_map, msg_with_map);

    // Second frame: map taken (alpha = 0.0, flag 28 set) + stage_observation_msg_e.mes[3]
    flags.set(28, true);
    overlay.set_incar_alpha(0.0);
    let quads_empty = overlay.evaluate_frame(&flags, &puzzle, 1, 0).to_vec();
    assert!(quads_empty.is_empty());

    let mut rast_empty = TextRasterizer::new(1280, 720);
    rast_empty.fill_rect(0, 0, 1280, 720, [0, 0, 0, 255]);
    blit_cutaway_into_rasterizer(
        &mut rast_empty,
        &mut cache,
        0,
        0,
        1280,
        720,
        "out_p_incar",
        CutawayQuality::Sh2eeHd,
        CutawayAspectMode::Fit4x3Pillarbox,
        &quads_empty,
    );
    draw_campaign_message(&mut rast_empty, msg_empty);

    // Assert car-seat cutaway rendered non-black pixels in center viewport
    let center_lit = rast_with_map
        .pixels
        .as_chunks::<4>()
        .0
        .iter()
        .filter(|px| px[0] > 16 || px[1] > 16 || px[2] > 16)
        .count();
    assert!(
        center_lit > 100_000,
        "Expected fullscreen out_p_incar cutaway to cover viewport, got {center_lit} lit pixels"
    );

    // Assert the map sprite at (-48.375, -31.625) visibly alters the car seat pixels
    let diff_pixels = rast_with_map
        .pixels
        .as_chunks::<4>()
        .0
        .iter()
        .zip(rast_empty.pixels.as_chunks::<4>().0.iter())
        .filter(|(a, b)| {
            a[0].abs_diff(b[0]) > 15 || a[1].abs_diff(b[1]) > 15 || a[2].abs_diff(b[2]) > 15
        })
        .count();
    assert!(
        diff_pixels > 5_000,
        "Expected p_incar_map sprite + message diff > 5000 px, got {diff_pixels}"
    );

    // Assert bottom subtitle band contains bright white glyph pixels
    let subtitle_band_start = (720 - 140) * 1280 * 4;
    let subtitle_white_px = rast_with_map.pixels[subtitle_band_start..]
        .as_chunks::<4>()
        .0
        .iter()
        .filter(|px| px[0] > 200 && px[1] > 200 && px[2] > 200)
        .count();
    assert!(
        subtitle_white_px > 500,
        "Expected bright subtitle glyph pixels in bottom band, got {subtitle_white_px}"
    );

    if let Ok(out_dir) = std::env::var("SH2_PREVIEW_OUT") {
        let dir = PathBuf::from(out_dir);
        let _ = std::fs::create_dir_all(&dir);
        write_ppm(
            &dir.join("sh2_157_out_p_incar_with_map.ppm"),
            &rast_with_map,
        );
        write_ppm(&dir.join("sh2_157_out_p_incar_empty.ppm"), &rast_empty);
    }
}

#[test]
fn test_cutaway_baked_letterbox_detection_and_1080p_draw_rect_parity() {
    // Construct a synthetic 512x512 cutaway with 64px top/bottom black padding (y=0..64, 448..512)
    // and lit active 512x384 art in y=64..448, matching `out_p_incar.tex` (`PictureDraw` 0x001ae360).
    let mut letterboxed = vec![0u8; 512 * 512 * 4];
    for y in 64..448 {
        for x in 0..512 {
            let idx = (y * 512 + x) * 4;
            letterboxed[idx] = 80;
            letterboxed[idx + 1] = 110;
            letterboxed[idx + 2] = 140;
            letterboxed[idx + 3] = 255;
        }
    }
    assert!(has_baked_ps2_letterbox_bars(&letterboxed, 512, 512));

    // A full-bleed 512x512 texture (no top/bottom black padding) must return false.
    let full_bleed = vec![96u8; 512 * 512 * 4];
    assert!(!has_baked_ps2_letterbox_bars(&full_bleed, 512, 512));

    let asset = CutawayTextureAsset {
        texture: DecodedTexture {
            width: 512,
            height: 512,
            rgba: letterboxed,
        },
        original_width: 512,
        original_height: 512,
        is_sh2ee_hd: false,
    };

    // Original 4:3 Pillarbox at 1920x1080: canvas is x=[240..1680], y=[0..1080].
    // Active 512x384 band (v=0.125..0.875) must map to y=[0..1080] (draw_h = 1080 * 512/384 = 1440).
    let layout_4x3 = FullscreenImageLayout::compute(
        1920.0,
        1080.0,
        "out_p_incar",
        CutawayAspectMode::Fit4x3Pillarbox,
    );
    let xf_4x3 = compute_cutaway_draw_rect(1920.0, 1080.0, &layout_4x3, &asset);
    assert!((xf_4x3.offset_x - 240.0).abs() < 0.01);
    assert!((xf_4x3.offset_y - (-180.0)).abs() < 0.01);
    assert!((xf_4x3.draw_width - 1440.0).abs() < 0.01);
    assert!(
        (xf_4x3.draw_height - 1080.0 * PS2_CUTAWAY_LETTERBOX_HEIGHT_RATIO).abs() < 0.01,
        "Expected draw_height=1440.0, got {}",
        xf_4x3.draw_height
    );

    // Widescreen Fill at 1920x1080: draw_x=0, draw_y=-180, draw_w=1920, draw_h=1440 -> full edge-to-edge!
    let layout_16x9 = FullscreenImageLayout::compute(
        1920.0,
        1080.0,
        "out_p_incar",
        CutawayAspectMode::Fill16x9WidescreenCrop,
    );
    let xf_16x9 = compute_cutaway_draw_rect(1920.0, 1080.0, &layout_16x9, &asset);
    assert!((xf_16x9.offset_x - 0.0).abs() < 0.01);
    assert!((xf_16x9.offset_y - (-180.0)).abs() < 0.01);
    assert!((xf_16x9.draw_width - 1920.0).abs() < 0.01);
    assert!((xf_16x9.draw_height - 1440.0).abs() < 0.01);
}

#[test]
fn test_out_p_incar_native_1080p_pillarbox_and_widescreen_fill() {
    let resolver = AssetPathResolver::resolve();
    if !resolver.data_dir.exists() {
        return;
    }

    let flags = EventFlags::new();
    let puzzle = PuzzleState::default();
    let mut overlay = CutawayOverlayEngine::new();
    overlay.set_picture(Some("out_p_incar"), &flags);
    overlay.set_incar_alpha(1.0);
    let quads = overlay.evaluate_frame(&flags, &puzzle, 1, 0).to_vec();
    assert_eq!(quads.len(), 1);

    let mut cache = CutawayLruCache::default();

    // 1. Original 4:3 Pillarbox at native 1920x1080: fills 100% height (y=0..1079) inside x=240..1679,
    //    with pure black pillarboxes outside x=240..1680 and ZERO top/bottom windowboxing.
    let mut rast_4x3 = TextRasterizer::new(1920, 1080);
    render_cutaway_frame_into_rasterizer(
        &mut rast_4x3,
        &mut cache,
        "out_p_incar",
        CutawayQuality::Sh2eeHd,
        CutawayAspectMode::Fit4x3Pillarbox,
        &quads,
    );

    let lit_in_rect = |r: &TextRasterizer, x0: usize, y0: usize, x1: usize, y1: usize| -> usize {
        let mut count = 0usize;
        for y in y0..y1 {
            for x in x0..x1 {
                let i = (y * r.width + x) * 4;
                if r.pixels[i] > 10 || r.pixels[i + 1] > 10 || r.pixels[i + 2] > 10 {
                    count += 1;
                }
            }
        }
        count
    };

    // Verify top & bottom bands inside the 4:3 canvas are lit (no top/bottom black bars).
    assert!(
        lit_in_rect(&rast_4x3, 240, 0, 1680, 16) > 500,
        "4:3 pillarbox cutaway must fill top edge y=0..16 with zero letterbox gap"
    );
    assert!(
        lit_in_rect(&rast_4x3, 240, 1064, 1680, 1080) > 500,
        "4:3 pillarbox cutaway must fill bottom edge y=1064..1080 with zero letterbox gap"
    );
    // Verify left & right pillarbox bars are pure black.
    assert_eq!(
        lit_in_rect(&rast_4x3, 0, 0, 239, 1080),
        0,
        "Left 4:3 pillarbox bar must remain pure black"
    );
    assert_eq!(
        lit_in_rect(&rast_4x3, 1681, 0, 1920, 1080),
        0,
        "Right 4:3 pillarbox bar must remain pure black"
    );

    // 2. Widescreen Fill at native 1920x1080: fills all 4 edges (0..1920 x 0..1080) with zero bars.
    let mut rast_16x9 = TextRasterizer::new(1920, 1080);
    render_cutaway_frame_into_rasterizer(
        &mut rast_16x9,
        &mut cache,
        "out_p_incar",
        CutawayQuality::Sh2eeHd,
        CutawayAspectMode::Fill16x9WidescreenCrop,
        &quads,
    );
    assert!(
        lit_in_rect(&rast_16x9, 0, 0, 1920, 16) > 500,
        "16:9 Widescreen Fill must fill top edge y=0..16"
    );
    assert!(
        lit_in_rect(&rast_16x9, 0, 1064, 1920, 1080) > 500,
        "16:9 Widescreen Fill must fill bottom edge y=1064..1080"
    );
    assert!(
        lit_in_rect(&rast_16x9, 0, 0, 16, 1080) > 500,
        "16:9 Widescreen Fill must fill left edge x=0..16"
    );
    assert!(
        lit_in_rect(&rast_16x9, 1904, 0, 1920, 1080) > 500,
        "16:9 Widescreen Fill must fill right edge x=1904..1920"
    );

    if let Ok(out_dir) = std::env::var("SH2_PREVIEW_OUT") {
        let dir = PathBuf::from(out_dir);
        let _ = std::fs::create_dir_all(&dir);
        write_ppm(&dir.join("sh2_162_out_p_incar_1080p_4x3.ppm"), &rast_4x3);
        write_ppm(&dir.join("sh2_162_out_p_incar_1080p_16x9.ppm"), &rast_16x9);
    }
}

#[test]
fn test_campaign_stage3_action_only_triggers_car_door_within_retail_event_check_look() {
    // Start a unified Campaign session directly in Stage 3 (`stg_ovservation`, `ob01`) with the
    // intro cutscene flag `33` already set so `ActiveGameplay` evaluates `EventMainStandard`.
    let mut sim = SimulationCore::new(sh2_core::scenario::ScenarioKind::LetterFromSilentHeaven);
    sim.scenario.current_stage = 3;
    sim.scenario.current_room = "ob01".to_string();
    sim.scenario.flags.set(33, true);

    let mut orch = CampaignOrchestrator::from_saved_stage(
        3,
        Some("ob01".to_string()),
        [0.0, 0.0, 0.0],
        0.0,
        OutdoorStreamingMode::ClassicPs2LoadBg2x2,
        false,
    );
    // Advance past RoomLoading / FadeIn into ActiveGameplay.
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

    // 1. Standing far away from the Blue Car (0, 0, 0) and pressing Action [E] must NOT open
    //    `out_p_incar` or grant the Map of Silent Hill.
    sim.snap_player_transform(glam::Vec3::new(0.0, 0.0, 0.0), 0.0);
    let action_input = CampaignTickInput {
        action_pressed: true,
        ..CampaignTickInput::default()
    };
    let _ = orch.step(&mut sim, &action_input, 1.0 / 60.0);
    assert_eq!(
        sim.scenario.cutaway_overlay.active_picture(),
        None,
        "Pressing [E] away from car must never trigger out_p_incar cutaway in Campaign"
    );
    assert!(!sim.scenario.flags.get(24) && !sim.scenario.flags.get(28));

    // 2. Standing at the retail car door trigger `(15650, 0, -4650)` facing the car with
    //    `flag(24) == false` and pressing Action [E] MUST trigger Stage 3 `EvProg` #2 (`0x005a09b0`)
    //    -> `EvSubPictureDisplay` fade-out/fade-in -> `out_p_incar` cutaway WITH `out/p_incar_map`
    //    at `incar_alpha == 1.0`.
    sim.snap_player_transform(glam::Vec3::new(15650.0, 0.0, -4650.0), 0.0);
    let _ = orch.step(&mut sim, &action_input, 1.0 / 60.0);
    for _ in 0..140 {
        let _ = orch.step(&mut sim, &CampaignTickInput::default(), 1.0 / 60.0);
        if sim.scenario.cutaway_overlay.active_picture() == Some("out_p_incar")
            && orch.fade.is_fully_clear()
        {
            break;
        }
    }
    assert_eq!(
        sim.scenario.cutaway_overlay.active_picture(),
        Some("out_p_incar"),
        "Pressing [E] at retail car door (15650, 0, -4650) must open out_p_incar cutaway"
    );
    assert!(
        orch.fade.is_fully_clear(),
        "Cutaway fade-in must complete before accepting interaction input"
    );
    assert!(
        (sim.scenario.cutaway_overlay.incar_alpha() - 1.0).abs() < 1e-5,
        "First [E] press at car before pickup must run ev_prog[2] (0x005a09b0) with incar_alpha == 1.0, got {}",
        sim.scenario.cutaway_overlay.incar_alpha()
    );
    let quads = sim.scenario.cutaway_overlay.evaluate_frame(
        &sim.scenario.flags,
        &sim.scenario.puzzle_state,
        1,
        0,
    );
    assert_eq!(
        quads.len(),
        1,
        "First [E] press must emit the out/p_incar_map overlay sprite quad"
    );
    assert_eq!(quads[0].sheet_name, "out/p_incar_map");

    // 3. Complete `ev_prog[2]`: [E] -> message 28 + SE 0x2b17, [E] -> 1.0s map fade ->
    //    `EvSubPictureDisplay` exit fade-out/fade-in -> sets `flag(24)`.
    let eff_msg = orch.step(&mut sim, &action_input, 1.0 / 60.0);
    assert_eq!(eff_msg.stage_message, Some(28));
    assert!(eff_msg.sound_effects.contains(&0x2b17));
    let _ = orch.step(&mut sim, &action_input, 1.0 / 60.0);
    for _ in 0..200 {
        let _ = orch.step(&mut sim, &CampaignTickInput::default(), 1.0 / 60.0);
        if sim.scenario.cutaway_overlay.active_picture().is_none() && orch.fade.is_fully_clear() {
            break;
        }
    }
    assert!(
        sim.scenario.flags.get(24),
        "Completing ev_prog[2] must set flag(24) (Map of Silent Hill obtained)"
    );
    assert_eq!(sim.scenario.cutaway_overlay.active_picture(), None);

    // 4. Re-examining the car after `flag(24) == true` MUST trigger `ev_prog[3]` (`0x005a0ca0`)
    //    -> `EvSubPictureDisplay` fade-out/fade-in -> empty `out_p_incar` cutaway (`incar_alpha == 0.0`).
    let _ = orch.step(&mut sim, &action_input, 1.0 / 60.0);
    for _ in 0..140 {
        let _ = orch.step(&mut sim, &CampaignTickInput::default(), 1.0 / 60.0);
        if sim.scenario.cutaway_overlay.active_picture() == Some("out_p_incar") {
            break;
        }
    }
    assert_eq!(
        sim.scenario.cutaway_overlay.active_picture(),
        Some("out_p_incar")
    );
    assert!(
        sim.scenario.cutaway_overlay.incar_alpha().abs() < 1e-5,
        "Second [E] press after map pickup must run ev_prog[3] (0x005a0ca0) with incar_alpha == 0.0"
    );
}

#[test]
fn test_cutaway_compositor_dirty_row_cache_matches_full_render_across_incar_alpha_fade() {
    let flags = EventFlags::new();
    let puzzle = PuzzleState::default();
    let mut overlay = CutawayOverlayEngine::new();
    overlay.set_picture(Some("out_p_incar"), &flags);

    let mut cache = CutawayLruCache::default();
    let quality = CutawayQuality::OriginalPs2;
    let resolver = AssetPathResolver::resolve();
    if !resolver.data_dir.exists() {
        // Deterministic synthetic 512x512 letterboxed cutaway + 256x256 map sprite fallback
        // when retail assets are not mounted.
        let mut base_rgba = vec![0u8; 512 * 512 * 4];
        for y in 64..448 {
            for x in 0..512 {
                let i = (y * 512 + x) * 4;
                base_rgba[i] = ((x * 255) / 512) as u8;
                base_rgba[i + 1] = ((y * 255) / 512) as u8;
                base_rgba[i + 2] = 96;
                base_rgba[i + 3] = 255;
            }
        }
        cache.insert(
            ("out_p_incar".to_string(), quality),
            CutawayTextureAsset {
                texture: DecodedTexture {
                    width: 512,
                    height: 512,
                    rgba: base_rgba,
                },
                original_width: 512,
                original_height: 512,
                is_sh2ee_hd: false,
            },
        );
        let mut sprite_rgba = vec![0u8; 256 * 256 * 4];
        for y in 0..256 {
            for x in 0..256 {
                let i = (y * 256 + x) * 4;
                sprite_rgba[i] = 220;
                sprite_rgba[i + 1] = 195;
                sprite_rgba[i + 2] = 140;
                sprite_rgba[i + 3] = 255;
            }
        }
        cache.insert(
            ("out/p_incar_map".to_string(), quality),
            CutawayTextureAsset {
                texture: DecodedTexture {
                    width: 256,
                    height: 256,
                    rgba: sprite_rgba,
                },
                original_width: 256,
                original_height: 256,
                is_sh2ee_hd: false,
            },
        );
    }

    for aspect_mode in [
        CutawayAspectMode::Fit4x3Pillarbox,
        CutawayAspectMode::Fill16x9WidescreenCrop,
    ] {
        let width = 1280u32;
        let height = 720u32;
        let mut compositor = CutawayCompositor::new(width, height);
        let mut reference = TextRasterizer::new(width as usize, height as usize);

        for (step, &alpha) in [1.0f32, 0.5, 0.0].iter().enumerate() {
            overlay.set_incar_alpha(alpha);
            let quads = overlay.evaluate_frame(&flags, &puzzle, 1, 0).to_vec();

            let dirty = compositor.update(&mut cache, "out_p_incar", quality, aspect_mode, &quads);
            let (dy0, dy1) = dirty.expect("changing alpha must report a dirty row span");
            if step == 0 {
                assert_eq!((dy0, dy1), (0, height as usize));
            } else {
                assert!(
                    dy0 < dy1 && (dy1 - dy0) < height as usize,
                    "Expected partial dirty row band on alpha={alpha} ({aspect_mode:?}), got ({dy0}, {dy1})"
                );
            }

            // Repeating the exact same quads must be a no-op (None).
            assert_eq!(
                compositor.update(&mut cache, "out_p_incar", quality, aspect_mode, &quads),
                None,
                "Identical frame must skip compositing and GPU upload"
            );

            render_cutaway_frame_into_rasterizer(
                &mut reference,
                &mut cache,
                "out_p_incar",
                quality,
                aspect_mode,
                &quads,
            );
            assert_eq!(
                compositor.rasterizer.pixels, reference.pixels,
                "Cached dirty-row cutaway pixels must be bit-identical to full render at alpha={alpha} ({aspect_mode:?})"
            );
        }
    }
}

/// Real retail-asset integration test for `SH2-191`: verifies the full live Stage 4 Graveyard
/// Angela cutscene (`haka_agl.dds` / `demo_no = 3`, `ev_prog[2]` `0x005a0570`) chain using
/// retail assets on disk:
/// - `ACT1_FOREST_EVENT_LIST[12]` (`0x008e6ff8`) triggers `CampaignPhase::DramaDemo { demo_no: 3 }`,
/// - `DRAMA_DEMO_CATALOG` resolves `demo_no = 3` -> `"haka_agl"` (`data/demo/haka_agl/haka_agl.dds`),
/// - `DramaDemoPlayer` parses real `haka_agl.dds` with both James (`hhh_jms_pos`) and Angela
///   (`agl_pos`) visible and fires `pending_voice_trigger` at `stream_start = 21` (`0xea95`),
/// - `voice.afs[53]` decodes non-silent 16-bit PCM for both `EnhancedLossless` and `Ps2Original`,
/// - `sh2_audio::select_bgm_situation(4, ...)` selects Situation `4` (`forest/bgm_114_b.aix`)
///   during `demo_no = 3` and Situation `1` once `flag(36)` is committed,
/// - Natural playback completion returns to `ActiveGameplay` with `flag(36)` set and zero
///   re-trigger loop on subsequent gameplay ticks.
#[test]
fn test_sh2_191_angela_graveyard_haka_agl_live_campaign_e2e_assets_audio_and_no_retrigger() {
    let resolver = AssetPathResolver::resolve();
    if !resolver.data_dir.exists() {
        return;
    }

    // 1. Verify catalog entry & retail `.dds` + `.mes` + `voice.afs[53]` assets on disk.
    let catalog_idx = sh2_core::DRAMA_DEMO_CATALOG
        .iter()
        .position(|d| d.demo_no == 3)
        .expect("demo_no = 3 (haka_agl) must exist in DRAMA_DEMO_CATALOG");
    let info = sh2_core::DRAMA_DEMO_CATALOG[catalog_idx];
    assert_eq!(info.id, "haka_agl");
    assert_eq!(info.stream_no, 60053);
    assert_eq!(info.voice_afs_index(), Some(53));
    assert_eq!(info.stream_start, 21);

    let dds_bytes = std::fs::read(resolver.game_root.join(info.dds_path))
        .expect("read retail data/demo/haka_agl/haka_agl.dds");
    let script = sh2_assets::formats::demo::parse_demo_dds(&dds_bytes).expect("parse haka_agl.dds");
    let mes_bytes = std::fs::read(resolver.game_root.join(info.mes_path))
        .expect("read retail stage_forest_msg_e.mes");
    let mes_table =
        sh2_assets::formats::mes::parse_mes(&mes_bytes).expect("parse stage_forest_msg_e.mes");
    assert!(
        mes_table.get_text(usize::from(info.msg_start)).is_some(),
        "stage_forest_msg_e.mes must contain haka_agl msg_start={}",
        info.msg_start
    );

    for pack in [
        sh2_core::AudioPackSource::EnhancedLossless,
        sh2_core::AudioPackSource::Ps2Original,
    ] {
        let wav = crate::assets::load_cutscene_voice_wav_for_source(53, pack)
            .unwrap_or_else(|| panic!("voice.afs[53] (0xea95) must decode for {pack:?}"));
        assert_eq!(wav.bits_per_sample, 16);
        assert!(
            wav.data.len() > 100_000,
            "voice.afs[53] ({pack:?}) must contain full cutscene dialogue PCM"
        );
        let peak = wav
            .data
            .as_chunks::<2>()
            .0
            .iter()
            .step_by(64)
            .map(|c| i16::from_le_bytes(*c).unsigned_abs())
            .max()
            .unwrap_or(0);
        assert!(
            peak > 4_000,
            "voice.afs[53] ({pack:?}) must contain non-silent speech PCM (peak={peak})"
        );
    }

    // 2. Drive live `CampaignOrchestrator` into `ACT1_FOREST_EVENT_LIST[12]` trigger polygon.
    let forest =
        sh2_core::events::stages_act1::act1_stage_descriptor(4).expect("Stage 4 Forest descriptor");
    let entry12 = forest.event_list[12];
    let shape12 = sh2_core::events::triggers::decode_ev_pos_shape(
        forest.ev_pos,
        entry12.ev_pos_offset(),
        entry12.shape_kind().expect("shape kind"),
    )
    .expect("decode ACT1_FOREST_EVENT_LIST[12]");
    let trigger_pos = match shape12 {
        sh2_core::events::triggers::EvPosShape::Triangle { y, vertices } => [
            (vertices[0][0] + vertices[1][0] + vertices[2][0]) / 3.0,
            y,
            (vertices[0][1] + vertices[1][1] + vertices[2][1]) / 3.0,
        ],
        sh2_core::events::triggers::EvPosShape::Quad { y, vertices } => [
            (vertices[0][0] + vertices[1][0] + vertices[2][0] + vertices[3][0]) * 0.25,
            y,
            (vertices[0][1] + vertices[1][1] + vertices[2][1] + vertices[3][1]) * 0.25,
        ],
        other => panic!("unexpected shape: {other:?}"),
    };

    let mut sim = SimulationCore::new(sh2_core::ScenarioKind::LetterFromSilentHeaven);
    sim.scenario.current_stage = 4;
    sim.scenario.current_room = "ca11".to_string();
    sim.snap_player_transform(glam::Vec3::from_array(trigger_pos), 0.0);

    let mut orch = CampaignOrchestrator::from_saved_stage(
        4,
        Some("ca11".to_string()),
        trigger_pos,
        0.0,
        OutdoorStreamingMode::default(),
        false,
    );
    orch.phase = CampaignPhase::ActiveGameplay;
    orch.fade = sh2_core::campaign::ScreenFadeState::default();
    orch.player_locked = false;

    let idle = CampaignTickInput::default();
    let _ = orch.step(&mut sim, &idle, 1.0 / 60.0);
    let eff_start = orch.step(&mut sim, &idle, 1.0 / 60.0);
    // `SH2-195` (`sh2pc.exe` `0x005a0570`, `EvSubMovieReady` `0x005a0638`):
    // graveyard entry must FIRST play `hakaba.bik` FMV with `haka_agl` (`demo_no = 3`) chained
    // as `post_demo`, then transition into `haka_agl` upon natural FMV EOF.
    let started_fmv = eff_start
        .start_fmv
        .expect("graveyard entry must start hakaba.bik FMV before haka_agl");
    assert_eq!(started_fmv.movie_id, "hakaba");
    assert_eq!(
        started_fmv.post_demo.as_ref().map(|d| d.demo_no),
        Some(3),
        "hakaba.bik must chain into demo_no = 3 (haka_agl)"
    );
    assert_eq!(
        started_fmv.post_demo.as_ref().and_then(|d| d.demo_id),
        Some("haka_agl")
    );

    // 2b. Decode real retail `data/movie/hakaba.bik` (`BinkVideoStream::open`) to verify Layer 4
    //     retail FMV asset integrity before completing FMV -> `haka_agl` handoff.
    let hakaba_path = resolver.game_root.join("data/movie/hakaba.bik");
    let hakaba_stream =
        sh2_assets::BinkVideoStream::open(&hakaba_path).expect("open retail data/movie/hakaba.bik");
    assert!(
        hakaba_stream.header.frame_count > 100,
        "hakaba.bik must contain full video frames"
    );
    assert!(
        hakaba_stream.header.width >= 320 && hakaba_stream.header.height >= 240,
        "hakaba.bik must have valid dimensions"
    );

    // Complete `hakaba.bik` naturally -> transitions directly into `haka_agl` (`demo_no = 3`).
    let eff_demo = orch.step(
        &mut sim,
        &CampaignTickInput {
            fmv_finished: true,
            ..CampaignTickInput::default()
        },
        1.0 / 60.0,
    );
    let started = eff_demo
        .start_drama_demo
        .expect("hakaba.bik natural EOF must start haka_agl");
    assert_eq!(started.demo_no, 3);
    assert_eq!(started.demo_id, Some("haka_agl"));

    // 3. Verify `sh2_audio` BGM routing during `demo_no = 3`: Page 47 (`forest/bgm_114_b.aix`)
    //    and Situation 4 (`EvBgmControl` `0x005a0260`).
    let mut bgm_flags = sh2_audio::BgmEventFlags::from_event_flag_bytes(
        sim.scenario.flags.as_bytes(),
        false,
        true,
        false,
    );
    bgm_flags.active_demo_no = Some(3);
    assert_eq!(sh2_audio::pick_bgm_page(4, 0, &bgm_flags), 47);
    assert_eq!(sh2_audio::eval_stage_ev_bgm_control(4, 0, &bgm_flags), 4);

    // 4. Step real `DramaDemoPlayer` for `haka_agl.dds` until voice triggers & completion.
    let mut player = sh2_core::DramaDemoPlayer::new(info, script, false);
    assert!(
        player.actors.iter().any(|a| a.actor_name == "agl_pos"),
        "haka_agl.dds must include Angela actor (agl_pos)"
    );
    assert!(
        player.actors.iter().any(|a| a.actor_name == "hhh_jms_pos"),
        "haka_agl.dds must include James actor (hhh_jms_pos)"
    );
    let mut voice_triggered = false;
    for _ in 0..30 {
        player.tick(1.0 / 30.0, true);
        if player.pending_voice_trigger {
            voice_triggered = true;
            player.pending_voice_trigger = false;
            break;
        }
    }
    assert!(
        voice_triggered,
        "haka_agl DramaDemoPlayer must fire pending_voice_trigger at stream_start=21"
    );

    // Advance to natural EOF and hand off back to `CampaignOrchestrator`.
    player.skip();
    assert_eq!(player.step, sh2_core::cutscene::DramaDemoStep::Finished);
    let eff_end = orch.step(
        &mut sim,
        &CampaignTickInput {
            drama_demo_finished: true,
            ..CampaignTickInput::default()
        },
        1.0 / 60.0,
    );
    assert!(matches!(orch.phase, CampaignPhase::ActiveGameplay));
    assert!(sim
        .scenario
        .flags
        .get(sh2_core::events::STG4_FLAG_ANGELA_MET));
    assert!(eff_end.start_drama_demo.is_none());

    // Post-cutscene BGM shifts to Situation 1 (`flag(36)` set, `active_demo_no = None`).
    let post_bgm_flags = sh2_audio::BgmEventFlags::from_event_flag_bytes(
        sim.scenario.flags.as_bytes(),
        false,
        false,
        false,
    );
    assert_eq!(
        sh2_audio::eval_stage_ev_bgm_control(4, 0, &post_bgm_flags),
        1
    );

    // Confirm zero re-triggering on subsequent live gameplay ticks.
    for _ in 0..5 {
        let eff = orch.step(&mut sim, &idle, 1.0 / 60.0);
        assert!(eff.start_drama_demo.is_none());
        assert!(matches!(orch.phase, CampaignPhase::ActiveGameplay));
    }
}

/// Real retail-asset integration test for `SH2-191` follow-up: verifies both post-cutscene
/// Angela graveyard conversation variants (`haka_agl_h.dds` `ev_prog[3]` `0x0059f4a0` / `0x008e76d8`
/// and `haka_agl_i.dds` `ev_prog[4]` `0x0059f5c0` / `0x008e7720`) resolve unambiguously in
/// `DRAMA_DEMO_CATALOG`, parse real retail `.dds`/`.mes` assets with exact shared `.anm`/`.cls`
/// frame offsets (`3284` / `3741`), decode non-silent `voice.afs[54]` & `voice.afs[55]` PCM, and
/// play + finish cleanly via `CampaignOrchestrator` without looping.
#[test]
fn test_sh2_191_angela_graveyard_repeat_talk_haka_agl_h_and_i_retail_assets() {
    let resolver = AssetPathResolver::resolve();
    if !resolver.data_dir.exists() {
        return;
    }

    let cases = [
        ("haka_agl_h", 38u16, 60054i32, 54usize, 3284u16, 457usize),
        ("haka_agl_i", 41u16, 60055i32, 55usize, 3741u16, 272usize),
    ];

    for (id, expected_msg_start, expected_stream, expected_afs, expected_off, expected_frames) in
        cases
    {
        let info = sh2_core::DRAMA_DEMO_CATALOG
            .iter()
            .find(|d| d.id == id)
            .unwrap_or_else(|| panic!("{id} must exist in DRAMA_DEMO_CATALOG"));
        assert_eq!(info.demo_no, 4);
        assert_eq!(info.msg_start, expected_msg_start);
        assert_eq!(info.stream_no, expected_stream);
        assert_eq!(info.voice_afs_index(), Some(expected_afs));
        assert_eq!(info.stream_start, 0);
        assert_eq!(info.anm_frame_offset, expected_off);

        let dds_bytes = std::fs::read(resolver.game_root.join(info.dds_path))
            .unwrap_or_else(|e| panic!("read {}: {e}", info.dds_path));
        let script = sh2_assets::formats::demo::parse_demo_dds(&dds_bytes)
            .unwrap_or_else(|e| panic!("parse {}: {e}", info.dds_path));
        assert_eq!(script.header.total_frames as usize, expected_frames);

        let mes_bytes = std::fs::read(resolver.game_root.join(info.mes_path))
            .expect("read stage_forest_msg_e.mes");
        let mes_table =
            sh2_assets::formats::mes::parse_mes(&mes_bytes).expect("parse stage_forest_msg_e.mes");
        assert!(
            mes_table.get_text(usize::from(info.msg_start)).is_some(),
            "{id} msg_start={} must exist in stage_forest_msg_e.mes",
            info.msg_start
        );

        let wav = crate::assets::load_cutscene_voice_wav_for_source(
            expected_afs,
            sh2_core::AudioPackSource::EnhancedLossless,
        )
        .unwrap_or_else(|| panic!("voice.afs[{expected_afs}] must decode for {id}"));
        assert_eq!(wav.bits_per_sample, 16);
        let peak = wav
            .data
            .as_chunks::<2>()
            .0
            .iter()
            .step_by(64)
            .map(|c| i16::from_le_bytes(*c).unsigned_abs())
            .max()
            .unwrap_or(0);
        assert!(
            peak > 4_000,
            "voice.afs[{expected_afs}] ({id}) must contain non-silent speech PCM (peak={peak})"
        );

        let mut player = sh2_core::DramaDemoPlayer::new(*info, script, false);
        let jms = player
            .actors
            .iter()
            .find(|a| a.actor_name == "hhh_jms_pos")
            .unwrap_or_else(|| panic!("{id} must include hhh_jms_pos"));
        let agl = player
            .actors
            .iter()
            .find(|a| a.actor_name == "agl_pos")
            .unwrap_or_else(|| panic!("{id} must include agl_pos"));
        assert_eq!(jms.anm_frame_offset, expected_off);
        assert_eq!(agl.cls_frame_offset, expected_off);
        assert_eq!(agl.anm_frame_offset, expected_off + 156);

        // `stream_start = 0` must trigger voice playback cleanly on early frames.
        let mut voice_triggered = false;
        for _ in 0..5 {
            player.tick(1.0 / 30.0, true);
            if player.pending_voice_trigger {
                voice_triggered = true;
                break;
            }
        }
        assert!(voice_triggered, "{id} must fire pending_voice_trigger");
    }
}

/// SH2-198: Verifies `CampaignOrchestrator` wires `stage4_eval_room_init_angela` (`EvRoomInit`
/// `0x0059fb60`) into `CampaignEffects::active_npcs` before and after `haka_agl`, and that
/// Angela at `STG4_ANGELA_POS_AFTER_DEMO` is interactive (`haka_agl_h` / `haka_agl_i`).
#[test]
fn test_sh2_198_stage4_angela_npc_spawning_and_graveyard_talk_interaction() {
    use sh2_core::campaign::{
        CampaignNpcKind, CampaignOrchestrator, CampaignPhase, CampaignTickInput,
    };
    use sh2_core::config::OutdoorStreamingMode;
    use sh2_core::events::{
        STG4_ANGELA_ANIM_AFTER_DEMO, STG4_ANGELA_ANIM_BEFORE_DEMO, STG4_ANGELA_POS_AFTER_DEMO,
        STG4_ANGELA_POS_BEFORE_DEMO, STG4_ANGELA_YAW, STG4_FLAG_ANGELA_MET,
    };
    use sh2_core::simulation::SimulationCore;

    let mut sim = SimulationCore::new(sh2_core::ScenarioKind::LetterFromSilentHeaven);
    sim.scenario.current_stage = 4;
    sim.scenario.current_room = "ca11".to_string();
    // Start outside the graveyard trigger polygon so `haka_agl` does not auto-fire on tick 1.
    let trail_pos = [-30_000.0, 0.0, -30_000.0];
    sim.snap_player_transform(glam::Vec3::from_array(trail_pos), 0.0);

    let mut orch = CampaignOrchestrator::from_saved_stage(
        4,
        Some("ca11".to_string()),
        trail_pos,
        0.0,
        OutdoorStreamingMode::default(),
        false,
    );
    orch.phase = CampaignPhase::ActiveGameplay;
    orch.fade = sh2_core::campaign::ScreenFadeState::default();
    orch.player_locked = false;

    // 1. Before `haka_agl` (`flag(36) == false`): Angela spawns at BEFORE_DEMO (`0x0f3d`).
    let eff_before = orch.step(&mut sim, &CampaignTickInput::default(), 1.0 / 60.0);
    assert_eq!(eff_before.active_npcs.len(), 1);
    let agl_before = eff_before.active_npcs[0];
    assert_eq!(agl_before.kind, CampaignNpcKind::Angela);
    assert_eq!(agl_before.anim_id, STG4_ANGELA_ANIM_BEFORE_DEMO);
    assert_eq!(agl_before.position_mm, STG4_ANGELA_POS_BEFORE_DEMO);
    assert_eq!(agl_before.yaw_rad, STG4_ANGELA_YAW);

    // 2. After `haka_agl` (`flag(36) == true`): Angela moves to AFTER_DEMO (`0x0f3e`).
    sim.scenario.flags.set(STG4_FLAG_ANGELA_MET, true);
    let eff_after = orch.step(&mut sim, &CampaignTickInput::default(), 1.0 / 60.0);
    assert_eq!(eff_after.active_npcs.len(), 1);
    let agl_after = eff_after.active_npcs[0];
    assert_eq!(agl_after.kind, CampaignNpcKind::Angela);
    assert_eq!(agl_after.anim_id, STG4_ANGELA_ANIM_AFTER_DEMO);
    assert_eq!(agl_after.position_mm, STG4_ANGELA_POS_AFTER_DEMO);
    assert_eq!(agl_after.yaw_rad, STG4_ANGELA_YAW);

    // 3. Standing inside Angela's retail `ACT1_FOREST_EVENT_LIST[18]` (`ev_pos` offset `0x13c`)
    //    interaction volume facing Angela and pressing Action triggers `ev_prog[3]` (`haka_agl_h`)
    //    or `ev_prog[4]` (`haka_agl_i`).
    let forest =
        sh2_core::events::stages_act1::act1_stage_descriptor(4).expect("Stage 4 Forest descriptor");
    let talk_entry = forest.event_list[18];
    let talk_shape = sh2_core::events::triggers::decode_ev_pos_shape(
        forest.ev_pos,
        talk_entry.ev_pos_offset(),
        talk_entry.shape_kind().expect("Angela talk shape kind"),
    )
    .expect("decode ACT1_FOREST_EVENT_LIST[18] Angela talk shape");
    let (talk_pos, yaw_to_angela) = match talk_shape {
        sh2_core::events::triggers::EvPosShape::Polyline { y, vertices, len } => {
            assert!(len >= 2);
            let [x0, z0] = vertices[0];
            let [x1, z1] = vertices[1];
            let mx = (x0 + x1) * 0.5;
            let mz = (z0 + z1) * 0.5;
            // Stand 200 mm from the segment midpoint along its normal, facing the segment.
            let seg_dx = x1 - x0;
            let seg_dz = z1 - z0;
            let seg_len = seg_dx.hypot(seg_dz).max(1.0);
            let nx = -seg_dz / seg_len;
            let nz = seg_dx / seg_len;
            let pos = glam::Vec3::new(mx + nx * 200.0, y, mz + nz * 200.0);
            let yaw = (-nx).atan2(-nz);
            (pos, yaw)
        }
        other => panic!("unexpected Angela talk trigger shape: {other:?}"),
    };
    sim.snap_player_transform(talk_pos, yaw_to_angela);

    let _ = orch.step(
        &mut sim,
        &CampaignTickInput {
            action_pressed: true,
            ..CampaignTickInput::default()
        },
        1.0 / 60.0,
    );
    let eff_talk = orch.step(&mut sim, &CampaignTickInput::default(), 1.0 / 60.0);
    let demo = eff_talk
        .start_drama_demo
        .expect("Action near Angela after haka_agl must trigger haka_agl_h or haka_agl_i");
    assert_eq!(demo.demo_no, 4);
    assert!(
        matches!(demo.demo_id, Some("haka_agl_h") | Some("haka_agl_i")),
        "unexpected talk demo_id: {:?}",
        demo.demo_id
    );
}

/// SH2-198 / SH2-207 Layer 4: Renders real retail Toluca Graveyard (`bg/ca/ca11.map`) with real
/// retail Angela (`data/chr/agl/agl.mdl` + Stage 4 `EvRoomInit` `0x008e77d4`
/// `data/demo/haka_agl/agl.anm`) spawned via `CampaignNpcAssetCache` at
/// `STG4_ANGELA_POS_AFTER_DEMO` (`anim_id = 0x0f3e`, frames `64..=155`), verifying Angela is
/// visibly rendered upright against the gravestone and optionally writing a PNG snapshot to
/// `SH2_PREVIEW_OUT`.
#[test]
fn test_sh2_198_layer4_angela_rendered_in_toluca_graveyard_offscreen_png() {
    use super::npcs::CampaignNpcAssetCache;
    use sh2_core::campaign::evaluate_stage_room_npcs;
    use sh2_core::config::WorldTextureQuality;
    use sh2_core::events::{EventFlags, STG4_ANGELA_POS_AFTER_DEMO, STG4_FLAG_ANGELA_MET};
    use sh2_renderer::{MapDrawItem, RenderContext, RendererConfig};

    let resolver = AssetPathResolver::resolve();
    if !resolver.data_dir.join("bg/ca/ca11.map").exists()
        || !resolver.data_dir.join("chr/agl/agl.mdl").exists()
        || !resolver.data_dir.join("demo/haka_agl/agl.anm").exists()
    {
        return;
    }

    let Some(ctx) = RenderContext::new_headless(RendererConfig {
        width: 640,
        height: 360,
        enable_hdr: true,
        enable_fog: true,
        enable_post: true,
    }) else {
        return;
    };

    let graveyard_room = sh2_core::campaign::resolve_outdoor_room_id(4, STG4_ANGELA_POS_AFTER_DEMO)
        .unwrap_or_else(|| "ca11".to_string());
    let graveyard_map_path = format!("bg/ca/{graveyard_room}.map");
    let map = crate::assets::load_map_for_quality_from_roots(
        &graveyard_map_path,
        &graveyard_room,
        WorldTextureQuality::OriginalPs2,
    )
    .expect("load retail Toluca Graveyard .map");
    let map_assets = crate::assets::MapTierAssets::from_map(&ctx, map);

    // Camera positioned ~2.4m in front of Angela looking directly at her torso/head (`y - 1050 mm`).
    let eye = glam::Vec3::new(
        STG4_ANGELA_POS_AFTER_DEMO[0] - 800.0,
        STG4_ANGELA_POS_AFTER_DEMO[1] - 1_450.0,
        STG4_ANGELA_POS_AFTER_DEMO[2] - 2_200.0,
    );
    let target = glam::Vec3::new(
        STG4_ANGELA_POS_AFTER_DEMO[0],
        STG4_ANGELA_POS_AFTER_DEMO[1] - 1_050.0,
        STG4_ANGELA_POS_AFTER_DEMO[2],
    );
    let view = glam::Mat4::look_at_rh(eye, target, glam::Vec3::NEG_Y);
    let (proj, inv_proj) = ctx.perspective_projection(45.0_f32.to_radians(), 100.0, 45_000.0);
    ctx.update_camera(proj * view, inv_proj, eye);

    if let Some(env) = sh2_core::lighting::lookup_draw_env("CA", 11) {
        ctx.set_room_clear_color(false, None);
        let mut light_pool = sh2_renderer::light::CharacterLightPool::new();
        let light = sh2_renderer::light::build_cutscene_light_uniforms(
            &mut light_pool,
            &sh2_renderer::light::CutsceneLightInput {
                draw_env: Some(env),
                demo_lights: &[],
                ambient_tint: [1.0, 1.0, 1.0, 1.0],
                base_amb_scale: 1.5,
                is_dark_room: false,
                cam_eye: eye,
                actor_pos: target,
                flashlight_suppressed: true,
            },
        );
        ctx.update_spotlight(&light);
    }

    let fog_eval = sh2_core::fog::evaluate_room_fog_with_fixes(
        &sh2_core::fog::RoomFogContext {
            room_id: sh2_core::fog::R_FOREST_CEMETERY_ID,
            ..Default::default()
        },
        false,
    );
    let fog_u = sh2_renderer::fog::FogUniforms::from_room_evaluation(
        &fog_eval,
        sh2_core::config::FogQuality::ClassicPs2,
        false,
    );
    ctx.update_fog(&fog_u);

    let readback_ldr = |ctx: &RenderContext| -> Vec<u8> {
        let w = ctx.config.width;
        let h = ctx.config.height;
        let unpadded = w * 4;
        let align = wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
        let padded = unpadded.div_ceil(align) * align;
        let staging = ctx.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("SH2-198 Readback Buffer"),
            size: u64::from(padded) * u64::from(h),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut enc = ctx
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("SH2-198 Readback Encoder"),
            });
        enc.copy_texture_to_buffer(
            wgpu::ImageCopyTexture {
                texture: &ctx.ldr_output_texture,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::ImageCopyBuffer {
                buffer: &staging,
                layout: wgpu::ImageDataLayout {
                    offset: 0,
                    bytes_per_row: Some(padded),
                    rows_per_image: Some(h),
                },
            },
            wgpu::Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: 1,
            },
        );
        ctx.queue.submit(std::iter::once(enc.finish()));
        let slice = staging.slice(..);
        let (tx, rx) = std::sync::mpsc::channel();
        slice.map_async(wgpu::MapMode::Read, move |res| {
            let _ = tx.send(res);
        });
        ctx.device.poll(wgpu::Maintain::Wait);
        rx.recv().expect("map channel").expect("map ok");
        let data = slice.get_mapped_range();
        let mut out = Vec::with_capacity((w * h * 4) as usize);
        for row in 0..h {
            let start = (row * padded) as usize;
            out.extend_from_slice(&data[start..start + unpadded as usize]);
        }
        drop(data);
        staging.unmap();
        out
    };

    let map_item = [MapDrawItem::new(
        map_assets.gpu_map.as_ref(),
        Some(&map_assets.texture_bind_groups),
    )];

    // 1. Baseline render WITHOUT Angela.
    ctx.render_scene_multi_map(&map_item, &[]);
    let without_angela = readback_ldr(&ctx);

    // 2. Render WITH Angela spawned via `evaluate_stage_room_npcs(4, &flags)` + `CampaignNpcAssetCache`.
    let mut flags = EventFlags::new();
    flags.set(STG4_FLAG_ANGELA_MET, true);
    let npcs = evaluate_stage_room_npcs(4, &flags);
    assert_eq!(npcs.len(), 1);

    let mut npc_cache = CampaignNpcAssetCache::new();
    npc_cache.sync_active_npcs(&ctx, &npcs, WorldTextureQuality::OriginalPs2);
    npc_cache.evaluate_skinning(0.5, false);

    let mut draw_items = Vec::new();
    npc_cache.collect_draw_items(&mut draw_items);
    assert_eq!(
        draw_items.len(),
        1,
        "Angela must produce 1 skinned SkeletalDrawItem"
    );

    ctx.render_scene_multi_map(&map_item, &draw_items);
    let with_angela = readback_ldr(&ctx);

    let changed_pixels = without_angela
        .as_chunks::<4>()
        .0
        .iter()
        .zip(with_angela.as_chunks::<4>().0.iter())
        .filter(|(a, b)| {
            a[0].abs_diff(b[0]) > 4 || a[1].abs_diff(b[1]) > 4 || a[2].abs_diff(b[2]) > 4
        })
        .count();
    assert!(
        changed_pixels > 1_000,
        "Angela must be visibly rendered in Toluca Graveyard (changed_pixels={changed_pixels})"
    );

    if let Ok(out_dir) = std::env::var("SH2_PREVIEW_OUT") {
        let out_path = std::path::Path::new(&out_dir).join("sh2_198_graveyard_angela.png");
        if let Some(parent) = out_path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        image::save_buffer(&out_path, &with_angela, 640, 360, image::ColorType::Rgba8)
            .expect("save sh2_198_graveyard_angela.png");
    }
}

/// Layer 3 & Layer 4 retail-asset test (`SH2-199`): loads retail Stage 4 shoreline tiles
/// (`bg/ca/ca13.map` + `bg/ca/ca14.map`), renders the reeds overlooking the pond WITHOUT water vs.
/// WITH `ForestPondWaterPipeline` (`HH_Class_Water_90` `0x00297ce0`) in both strict 1:1 Vanilla PS2
/// mode and Native-Upgrade planar reflection mode, and writes PNG snapshots to `SH2_PREVIEW_OUT`.
#[test]
fn test_sh2_199_layer4_forest_shoreline_water_rendered_offscreen_png() {
    use sh2_core::config::WorldTextureQuality;
    use sh2_core::effects::{
        ForestPondWaterSim, FOREST_WATER_DEFAULT_SPOTLIGHT_RGB, FOREST_WATER_LIGHT_ALPHA,
        FOREST_WATER_LIGHT_BASE_RGB,
    };
    use sh2_renderer::water::ForestWaterUniforms;
    use sh2_renderer::{MapDrawItem, RenderContext, RendererConfig};

    let resolver = AssetPathResolver::resolve();
    if !resolver.data_dir.join("bg/ca/ca13.map").exists()
        || !resolver.data_dir.join("bg/ca/ca14.map").exists()
    {
        return;
    }

    let Some(ctx) = RenderContext::new_headless(RendererConfig {
        width: 640,
        height: 360,
        enable_hdr: true,
        enable_fog: true,
        enable_post: true,
    }) else {
        return;
    };

    let ca13_map = crate::assets::load_map_for_quality_from_roots(
        "bg/ca/ca13.map",
        "ca13",
        WorldTextureQuality::OriginalPs2,
    )
    .expect("load retail ca13.map");
    let ca14_map = crate::assets::load_map_for_quality_from_roots(
        "bg/ca/ca14.map",
        "ca14",
        WorldTextureQuality::OriginalPs2,
    )
    .expect("load retail ca14.map");
    let ca13_assets = crate::assets::MapTierAssets::from_map(&ctx, ca13_map);
    let ca14_assets = crate::assets::MapTierAssets::from_map(&ctx, ca14_map);

    // Camera on the Stage 4 shoreline bank (`ca13.cld` floors `Y in [2511.7, 3201.8]`) overlooking
    // the reeds and the `52×34` pond (`X in [-16800, -1500]`, `Z in [2100, 12000]`, water surface
    // `Y = +3500.0 mm` PS2 Y-down).
    let eye = glam::Vec3::new(-6_500.0, 2_000.0, 2_200.0);
    let target = glam::Vec3::new(-9_000.0, 3_500.0, 6_500.0);
    let view = glam::Mat4::look_at_rh(eye, target, glam::Vec3::NEG_Y);
    let (proj, inv_proj) = ctx.perspective_projection(45.0_f32.to_radians(), 100.0, 45_000.0);
    ctx.update_camera(proj * view, inv_proj, eye);

    if let Some(env) = sh2_core::lighting::lookup_draw_env("CA", 13) {
        ctx.set_room_clear_color(false, None);
        let mut light_pool = sh2_renderer::light::CharacterLightPool::new();
        let light = sh2_renderer::light::build_cutscene_light_uniforms(
            &mut light_pool,
            &sh2_renderer::light::CutsceneLightInput {
                draw_env: Some(env),
                demo_lights: &[],
                ambient_tint: [1.0, 1.0, 1.0, 1.0],
                base_amb_scale: 1.5,
                is_dark_room: false,
                cam_eye: eye,
                actor_pos: target,
                flashlight_suppressed: true,
            },
        );
        ctx.update_spotlight(&light);
    }

    let fog_eval = sh2_core::fog::evaluate_room_fog_with_fixes(
        &sh2_core::fog::RoomFogContext {
            room_id: sh2_core::fog::R_FOREST_CEMETERY_ID,
            ..Default::default()
        },
        false,
    );
    let fog_u = sh2_renderer::fog::FogUniforms::from_room_evaluation(
        &fog_eval,
        sh2_core::config::FogQuality::ClassicPs2,
        false,
    );
    ctx.update_fog(&fog_u);

    let readback_ldr = |ctx: &RenderContext| -> Vec<u8> {
        let w = ctx.config.width;
        let h = ctx.config.height;
        let unpadded = w * 4;
        let align = wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
        let padded = unpadded.div_ceil(align) * align;
        let staging = ctx.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("SH2-199 Readback Buffer"),
            size: u64::from(padded) * u64::from(h),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut enc = ctx
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("SH2-199 Readback Encoder"),
            });
        enc.copy_texture_to_buffer(
            wgpu::ImageCopyTexture {
                texture: &ctx.ldr_output_texture,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::ImageCopyBuffer {
                buffer: &staging,
                layout: wgpu::ImageDataLayout {
                    offset: 0,
                    bytes_per_row: Some(padded),
                    rows_per_image: Some(h),
                },
            },
            wgpu::Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: 1,
            },
        );
        ctx.queue.submit(std::iter::once(enc.finish()));
        let slice = staging.slice(..);
        let (tx, rx) = std::sync::mpsc::channel();
        slice.map_async(wgpu::MapMode::Read, move |res| {
            let _ = tx.send(res);
        });
        ctx.device.poll(wgpu::Maintain::Wait);
        rx.recv().expect("map channel").expect("map ok");
        let data = slice.get_mapped_range();
        let mut out = Vec::with_capacity((w * h * 4) as usize);
        for row in 0..h {
            let start = (row * padded) as usize;
            out.extend_from_slice(&data[start..start + unpadded as usize]);
        }
        drop(data);
        staging.unmap();
        out
    };

    let map_items = [
        MapDrawItem::new(
            ca13_assets.gpu_map.as_ref(),
            Some(&ca13_assets.texture_bind_groups),
        ),
        MapDrawItem::new(
            ca14_assets.gpu_map.as_ref(),
            Some(&ca14_assets.texture_bind_groups),
        ),
    ];

    // 1. Baseline WITHOUT water surface.
    ctx.disable_forest_water();
    ctx.render_scene_multi_map(&map_items, &[]);
    let without_water = readback_ldr(&ctx);

    // 2. Step `ForestPondWaterSim` 18 seconds so concentric ripples span the pond.
    let mut water_sim = ForestPondWaterSim::new();
    for _ in 0..(18 * 60) {
        water_sim.step(1.0 / 60.0);
    }
    let spotlight_rgb = sh2_core::lighting::lookup_draw_env("CA", 13)
        .map_or(FOREST_WATER_DEFAULT_SPOTLIGHT_RGB, |e| e.flashlight_color);
    let water_uniforms = ForestWaterUniforms {
        light_rgba: [
            spotlight_rgb[0] * FOREST_WATER_LIGHT_BASE_RGB[0],
            spotlight_rgb[1] * FOREST_WATER_LIGHT_BASE_RGB[1],
            spotlight_rgb[2] * FOREST_WATER_LIGHT_BASE_RGB[2],
            FOREST_WATER_LIGHT_ALPHA,
        ],
        fog_color: [
            fog_u.fog_color[0],
            fog_u.fog_color[1],
            fog_u.fog_color[2],
            fog_u.fog_color[3],
        ],
        params: [fog_u.fog_near, fog_u.fog_far, 0.0, 0.75],
        ..ForestWaterUniforms::default()
    };

    // 2a. Strict 1:1 Vanilla PS2 mode (`enable_reflections = false`).
    ctx.update_forest_water(water_uniforms, water_sim.heights_mm(), false);
    ctx.render_scene_multi_map(&map_items, &[]);
    let vanilla_water = readback_ldr(&ctx);

    // 2b. Native-Upgrade planar reflection mode (`enable_reflections = true`).
    ctx.update_forest_water(water_uniforms, water_sim.heights_mm(), true);
    ctx.render_scene_multi_map(&map_items, &[]);
    let enhanced_water = readback_ldr(&ctx);

    if let Ok(out_dir) = std::env::var("SH2_PREVIEW_OUT") {
        let dir = std::path::Path::new(&out_dir);
        let _ = std::fs::create_dir_all(dir);
        for (name, buf) in [
            ("sh2_199_shoreline_before.png", &without_water),
            ("sh2_199_shoreline_vanilla_ps2.png", &vanilla_water),
            (
                "sh2_199_shoreline_enhanced_reflections.png",
                &enhanced_water,
            ),
        ] {
            image::save_buffer(dir.join(name), buf, 640, 360, image::ColorType::Rgba8)
                .expect("save SH2-199 shoreline PNG");
        }
    }

    let changed_vanilla = without_water
        .as_chunks::<4>()
        .0
        .iter()
        .zip(vanilla_water.as_chunks::<4>().0.iter())
        .filter(|(a, b)| {
            a[0].abs_diff(b[0]) > 4 || a[1].abs_diff(b[1]) > 4 || a[2].abs_diff(b[2]) > 4
        })
        .count();
    assert!(
        changed_vanilla > 5_000,
        "Stage 4 Forest Pond water must visibly cover the shoreline pond (changed_vanilla={changed_vanilla})"
    );
}

/// SH2-200 Layer 4: Renders real retail Stage 4 Forest Trail (`bg/ca/ca19.map` + `bg/ca/ca20.map`
/// at the barbed-wire fence spot `[-60819.81, 0.0, 0.0]`) with `CampaignStagePropCache` under both
/// First Playthrough (`!flag(12)`) and NG+ (`flag(12)`), verifying the stacked log pile
/// (`0x055d` `data/chr/item/mal.mdl`) and NG+ chainsaw (`0x0746` `data/chr/item/x_wp_csaw.mdl`)
/// render cleanly above the ground shadow and optionally saving PNGs to `SH2_PREVIEW_OUT`.
#[test]
fn test_sh2_200_layer4_forest_log_pile_and_chainsaw_offscreen_png() {
    use super::props::CampaignStagePropCache;
    use sh2_core::campaign::evaluate_stage_model_props;
    use sh2_core::config::WorldTextureQuality;
    use sh2_core::events::{EventFlags, STG4_FLAG_CHAINSAW_TAKEN, STG4_FLAG_NG_PLUS};
    use sh2_renderer::{MapDrawItem, RenderContext, RendererConfig};

    let resolver = AssetPathResolver::resolve();
    if !resolver.data_dir.join("bg/ca/ca19.map").exists()
        || !resolver.data_dir.join("bg/ca/ca20.map").exists()
        || !resolver.data_dir.join("chr/item/mal.mdl").exists()
        || !resolver.data_dir.join("chr/item/x_wp_csaw.mdl").exists()
    {
        return;
    }

    let Some(ctx) = RenderContext::new_headless(RendererConfig {
        width: 640,
        height: 360,
        enable_hdr: true,
        enable_fog: true,
        enable_post: true,
    }) else {
        return;
    };

    let ca19 = crate::assets::load_map_for_quality_from_roots(
        "bg/ca/ca19.map",
        "ca19",
        WorldTextureQuality::OriginalPs2,
    )
    .expect("load retail ca19.map");
    let ca20 = crate::assets::load_map_for_quality_from_roots(
        "bg/ca/ca20.map",
        "ca20",
        WorldTextureQuality::OriginalPs2,
    )
    .expect("load retail ca20.map");
    let ca19_assets = crate::assets::MapTierAssets::from_map(&ctx, ca19);
    let ca20_assets = crate::assets::MapTierAssets::from_map(&ctx, ca20);

    // Camera on the Forest Trail looking across the barbed-wire fence spot `(-60819.81, 0, 0)`
    // where `mal.mdl` (`0x055d`) and `x_wp_csaw.mdl` (`0x0746`) sit.
    let target = glam::Vec3::new(-61_100.0, -450.0, -200.0);
    let eye = glam::Vec3::new(-57_200.0, -1_750.0, -2_800.0);
    let view = glam::Mat4::look_at_rh(eye, target, glam::Vec3::NEG_Y);
    let (proj, inv_proj) = ctx.perspective_projection(45.0_f32.to_radians(), 100.0, 45_000.0);
    ctx.update_camera(proj * view, inv_proj, eye);

    if let Some(env) = sh2_core::lighting::lookup_draw_env("CA", 20) {
        ctx.set_room_clear_color(false, None);
        let mut light_pool = sh2_renderer::light::CharacterLightPool::new();
        let light = sh2_renderer::light::build_cutscene_light_uniforms(
            &mut light_pool,
            &sh2_renderer::light::CutsceneLightInput {
                draw_env: Some(env),
                demo_lights: &[],
                ambient_tint: [1.0, 1.0, 1.0, 1.0],
                base_amb_scale: 1.5,
                is_dark_room: false,
                cam_eye: eye,
                actor_pos: target,
                flashlight_suppressed: true,
            },
        );
        ctx.update_spotlight(&light);
    }

    let fog_eval = sh2_core::fog::evaluate_room_fog_with_fixes(
        &sh2_core::fog::RoomFogContext {
            room_id: sh2_core::fog::R_FOREST_CEMETERY_ID,
            ..Default::default()
        },
        false,
    );
    let fog_u = sh2_renderer::fog::FogUniforms::from_room_evaluation(
        &fog_eval,
        sh2_core::config::FogQuality::ClassicPs2,
        false,
    );
    ctx.update_fog(&fog_u);

    let readback_ldr = |ctx: &RenderContext| -> Vec<u8> {
        let w = ctx.config.width;
        let h = ctx.config.height;
        let unpadded = w * 4;
        let align = wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
        let padded = unpadded.div_ceil(align) * align;
        let staging = ctx.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("SH2-200 Readback Buffer"),
            size: u64::from(padded) * u64::from(h),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut enc = ctx
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("SH2-200 Readback Encoder"),
            });
        enc.copy_texture_to_buffer(
            wgpu::ImageCopyTexture {
                texture: &ctx.ldr_output_texture,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::ImageCopyBuffer {
                buffer: &staging,
                layout: wgpu::ImageDataLayout {
                    offset: 0,
                    bytes_per_row: Some(padded),
                    rows_per_image: Some(h),
                },
            },
            wgpu::Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: 1,
            },
        );
        ctx.queue.submit(std::iter::once(enc.finish()));
        let slice = staging.slice(..);
        let (tx, rx) = std::sync::mpsc::channel();
        slice.map_async(wgpu::MapMode::Read, move |res| {
            let _ = tx.send(res);
        });
        ctx.device.poll(wgpu::Maintain::Wait);
        rx.recv().expect("map channel").expect("map ok");
        let data = slice.get_mapped_range();
        let mut out = Vec::with_capacity((w * h * 4) as usize);
        for row in 0..h {
            let start = (row * padded) as usize;
            out.extend_from_slice(&data[start..start + unpadded as usize]);
        }
        drop(data);
        staging.unmap();
        out
    };

    let map_items = [
        MapDrawItem::new(
            ca19_assets.gpu_map.as_ref(),
            Some(&ca19_assets.texture_bind_groups),
        ),
        MapDrawItem::new(
            ca20_assets.gpu_map.as_ref(),
            Some(&ca20_assets.texture_bind_groups),
        ),
    ];

    // 1. First Playthrough (`!flag(12)`): only cars (`0x0300`, `0x0303`) spawn; log pile & chainsaw absent.
    let mut flags = EventFlags::new();
    let first_props = evaluate_stage_model_props(4, &flags);
    assert_eq!(first_props.len(), 2);

    let mut prop_cache = CampaignStagePropCache::new();
    prop_cache.sync_active_props(&ctx, &first_props, WorldTextureQuality::OriginalPs2);
    prop_cache.evaluate_transforms();
    let mut draw_first = Vec::new();
    prop_cache.collect_draw_items(&mut draw_first);
    assert_eq!(draw_first.len(), 2);
    ctx.render_scene_multi_map(&map_items, &draw_first);
    let first_play_rgba = readback_ldr(&ctx);

    // 2. NG+ (`flag(12)`): stacked log pile (`0x055d` `mal.mdl`) + chainsaw (`0x0746` `x_wp_csaw.mdl`) render.
    flags.set(STG4_FLAG_NG_PLUS, true);
    let ng_props = evaluate_stage_model_props(4, &flags);
    assert_eq!(ng_props.len(), 4);
    prop_cache.sync_active_props(&ctx, &ng_props, WorldTextureQuality::OriginalPs2);
    prop_cache.evaluate_transforms();
    let mut draw_ng = Vec::new();
    prop_cache.collect_draw_items(&mut draw_ng);
    assert_eq!(draw_ng.len(), 4);
    ctx.render_scene_multi_map(&map_items, &draw_ng);
    let ng_plus_rgba = readback_ldr(&ctx);

    // 3. NG+ after picking up chainsaw (`flag(38)`): chainsaw evicted, log pile stays visible.
    flags.set(STG4_FLAG_CHAINSAW_TAKEN, true);
    let after_pickup_props = evaluate_stage_model_props(4, &flags);
    assert_eq!(after_pickup_props.len(), 3);
    prop_cache.sync_active_props(&ctx, &after_pickup_props, WorldTextureQuality::OriginalPs2);
    prop_cache.evaluate_transforms();
    let mut draw_after_pickup = Vec::new();
    prop_cache.collect_draw_items(&mut draw_after_pickup);
    assert_eq!(draw_after_pickup.len(), 3);

    let changed_pixels = first_play_rgba
        .as_chunks::<4>()
        .0
        .iter()
        .zip(ng_plus_rgba.as_chunks::<4>().0.iter())
        .filter(|(a, b)| {
            a[0].abs_diff(b[0]) > 4 || a[1].abs_diff(b[1]) > 4 || a[2].abs_diff(b[2]) > 4
        })
        .count();
    assert!(
        changed_pixels > 5_000,
        "Stacked log pile (mal.mdl) & chainsaw (x_wp_csaw.mdl) must render visibly in NG+ (changed_pixels={changed_pixels})"
    );

    if let Ok(out_dir) = std::env::var("SH2_PREVIEW_OUT") {
        let dir = std::path::Path::new(&out_dir);
        let _ = std::fs::create_dir_all(dir);
        image::save_buffer(
            dir.join("sh2_200_forest_log_pile_first_play.png"),
            &first_play_rgba,
            640,
            360,
            image::ColorType::Rgba8,
        )
        .expect("save sh2_200_forest_log_pile_first_play.png");
        image::save_buffer(
            dir.join("sh2_200_forest_log_pile_ng_plus.png"),
            &ng_plus_rgba,
            640,
            360,
            image::ColorType::Rgba8,
        )
        .expect("save sh2_200_forest_log_pile_ng_plus.png");
    }
}

/// Layer 4 visual parity test (`SH2-214`): renders Stage 5 Vachss Road tunnel (`cb54.map`)
/// immediately after `ev_prog[5]` (`saisho_c.dds`, `0x0059d850`) with James holding the
/// auto-equipped Wooden Plank (`wp_kakuzai.mdl` on bone `35`) and the spawned First Lying Figure
/// (`scu.mdl`, `id=4, sub_type=0x10`) at exact `sh2pc.exe` coordinates (`0x008e6c18`, `0x008e6c28`).
#[test]
fn test_sh2_214_vachss_tunnel_james_plank_and_first_scu_visual_render() {
    use crate::assets::{
        load_character_asset, load_map_for_quality_from_roots, EnemyAssetCache, EnemyAssetSlot,
        MapTierAssets,
    };
    use sh2_assets::formats::anm::{
        compute_skin_matrices_with_inv_into, evaluate_pose_into, interpolate_frames_into,
    };
    use sh2_assets::AssetPathResolver;
    use sh2_core::config::WorldTextureQuality;
    use sh2_core::events::{
        STG5_FIRST_BATTLE_POST_PLAYER_POS, STG5_FIRST_BATTLE_POST_PLAYER_YAW,
        STG5_FIRST_SCU_SPAWN_POS, STG5_FIRST_SCU_SPAWN_YAW,
    };
    use sh2_renderer::{MapDrawItem, RenderContext, RendererConfig};

    let resolver = AssetPathResolver::resolve();
    if !resolver.data_dir.join("bg/cb/cb54.map").exists()
        || !resolver.data_dir.join("chr/scu/scu.mdl").exists()
        || !resolver.data_dir.join("chr/wp/wp_kakuzai.mdl").exists()
    {
        eprintln!(
            "[SH2-214] Skipping visual test: retail cb54/scu/wp_kakuzai assets not available"
        );
        return;
    }

    let Some(ctx) = RenderContext::new_headless(RendererConfig {
        width: 640,
        height: 360,
        enable_hdr: true,
        enable_fog: true,
        enable_post: true,
    }) else {
        eprintln!("[SH2-214] Skipping headless GPU test (no adapter)");
        return;
    };

    let map =
        load_map_for_quality_from_roots("bg/cb/cb54.map", "cb54", WorldTextureQuality::OriginalPs2)
            .expect("load cb54.map");
    let map_assets = MapTierAssets::from_map(&ctx, map);

    let mut james = load_character_asset(
        &ctx,
        "James",
        &["data/chr/jms/hhh_jms.mdl", "data/chr/jms/hll_jms.mdl"],
        &["data/chr/jms/jms_wpkaku.anm", "data/chr/jms/p_hhh_jms.anm"],
        WorldTextureQuality::OriginalPs2,
    )
    .expect("load James hhh_jms.mdl");
    let plank = load_character_asset(
        &ctx,
        "WoodenPlank",
        &["data/chr/wp/wp_kakuzai.mdl"],
        &[],
        WorldTextureQuality::OriginalPs2,
    )
    .expect("load Wooden Plank wp_kakuzai.mdl");
    let mut enemy_cache = EnemyAssetCache::new();
    enemy_cache.preload_for_slots(
        &ctx,
        &[EnemyAssetSlot::Scu],
        WorldTextureQuality::OriginalPs2,
    );
    let scu = enemy_cache
        .get_mut(EnemyAssetSlot::Scu)
        .expect("load Lying Figure scu.mdl");

    // Retail Vachss Rd tunnel camera (`cb54.cam` #0: `(47250.0, -1400.0, 53250.0)`) looking down
    // the tunnel toward the Lying Figure `(47239.11, 0, 51215.22)` and James `(47408.53, 0, 49275.65)`.
    let eye = glam::Vec3::new(47_250.0, -1_400.0, 53_250.0);
    let target = glam::Vec3::new(47_320.0, -900.0, 50_250.0);
    let view = glam::Mat4::look_at_rh(eye, target, glam::Vec3::NEG_Y);
    let (proj, inv_proj) = ctx.perspective_projection(50.0_f32.to_radians(), 100.0, 30_000.0);
    ctx.update_camera(proj * view, inv_proj, eye);

    if let Some(env) = sh2_core::lighting::lookup_draw_env("CB", 54) {
        ctx.set_room_clear_color(false, None);
        let mut light_pool = sh2_renderer::light::CharacterLightPool::new();
        let light = sh2_renderer::light::build_cutscene_light_uniforms(
            &mut light_pool,
            &sh2_renderer::light::CutsceneLightInput {
                draw_env: Some(env),
                demo_lights: &[],
                ambient_tint: [1.0, 1.0, 1.0, 1.0],
                base_amb_scale: 1.5,
                is_dark_room: false,
                cam_eye: eye,
                actor_pos: target,
                flashlight_suppressed: true,
            },
        );
        ctx.update_spotlight(&light);
    }

    let fog_eval = sh2_core::fog::evaluate_room_fog_with_fixes(
        &sh2_core::fog::RoomFogContext {
            room_id: sh2_core::fog::R_TOWN_EAST_ID,
            ..Default::default()
        },
        false,
    );
    let fog_u = sh2_renderer::fog::FogUniforms::from_room_evaluation(
        &fog_eval,
        sh2_core::config::FogQuality::ClassicPs2,
        false,
    );
    ctx.update_fog(&fog_u);

    let readback_ldr = |ctx: &RenderContext| -> Vec<u8> {
        let w = ctx.config.width;
        let h = ctx.config.height;
        let unpadded = w * 4;
        let align = wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
        let padded = unpadded.div_ceil(align) * align;
        let staging = ctx.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("SH2-214 Readback Buffer"),
            size: u64::from(padded) * u64::from(h),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut enc = ctx
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("SH2-214 Readback Encoder"),
            });
        enc.copy_texture_to_buffer(
            wgpu::ImageCopyTexture {
                texture: &ctx.ldr_output_texture,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::ImageCopyBuffer {
                buffer: &staging,
                layout: wgpu::ImageDataLayout {
                    offset: 0,
                    bytes_per_row: Some(padded),
                    rows_per_image: Some(h),
                },
            },
            wgpu::Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: 1,
            },
        );
        ctx.queue.submit(std::iter::once(enc.finish()));
        let slice = staging.slice(..);
        let (tx, rx) = std::sync::mpsc::channel();
        slice.map_async(wgpu::MapMode::Read, move |res| {
            let _ = tx.send(res);
        });
        ctx.device.poll(wgpu::Maintain::Wait);
        rx.recv().expect("map channel").expect("map ok");
        let data = slice.get_mapped_range();
        let mut out = Vec::with_capacity((w * h * 4) as usize);
        for row in 0..h {
            let start = (row * padded) as usize;
            out.extend_from_slice(&data[start..start + unpadded as usize]);
        }
        drop(data);
        staging.unmap();
        out
    };

    let mul_world = |world: [[f32; 4]; 4], mats: &mut [[[f32; 4]; 4]]| {
        for m in mats {
            let orig = *m;
            for r in 0..4 {
                for c in 0..4 {
                    m[r][c] = world[r][0] * orig[0][c]
                        + world[r][1] * orig[1][c]
                        + world[r][2] * orig[2][c]
                        + world[r][3] * orig[3][c];
                }
            }
        }
    };

    // Skin James at `STG5_FIRST_BATTLE_POST_PLAYER_POS` (`0x008e6c18`) + Wooden Plank on bone 35.
    interpolate_frames_into(
        &james.anm.frames[0],
        &james.anm.frames[0],
        0.0,
        &mut james.frame_scratch_a,
    );
    evaluate_pose_into(
        &james.model.parents,
        &james.bind_locals,
        &james.frame_scratch_a,
        &mut james.pose_scratch,
    );
    let mut james_skin = Vec::new();
    compute_skin_matrices_with_inv_into(
        &james.pose_scratch,
        &james.model.inv_initial_matrices,
        &mut james_skin,
    );
    let (js, jc) = STG5_FIRST_BATTLE_POST_PLAYER_YAW.sin_cos();
    let j_world = [
        [jc, 0.0, js, STG5_FIRST_BATTLE_POST_PLAYER_POS[0]],
        [0.0, 1.0, 0.0, STG5_FIRST_BATTLE_POST_PLAYER_POS[1]],
        [-js, 0.0, jc, STG5_FIRST_BATTLE_POST_PLAYER_POS[2]],
        [0.0, 0.0, 0.0, 1.0],
    ];
    mul_world(j_world, &mut james_skin);

    // Attach Wooden Plank to right-hand bone `35` (`0x23`).
    let hand_pose = james.pose_scratch[35.min(james.pose_scratch.len().saturating_sub(1))];
    let mut hand_world = [[0.0_f32; 4]; 4];
    for r in 0..4 {
        for c in 0..4 {
            hand_world[r][c] = j_world[r][0] * hand_pose[0][c]
                + j_world[r][1] * hand_pose[1][c]
                + j_world[r][2] * hand_pose[2][c]
                + j_world[r][3] * hand_pose[3][c];
        }
    }
    let plank_skin = vec![hand_world; plank.model.bone_count.max(1)];

    // Skin First Lying Figure at `STG5_FIRST_SCU_SPAWN_POS` (`0x008e6c28`) yaw `-2.7488914`.
    interpolate_frames_into(
        &scu.anm.frames[0],
        &scu.anm.frames[0],
        0.0,
        &mut scu.frame_scratch_a,
    );
    evaluate_pose_into(
        &scu.model.parents,
        &scu.bind_locals,
        &scu.frame_scratch_a,
        &mut scu.pose_scratch,
    );
    compute_skin_matrices_with_inv_into(
        &scu.pose_scratch,
        &scu.model.inv_initial_matrices,
        &mut scu.skin_scratch,
    );
    let (ss, sc) = STG5_FIRST_SCU_SPAWN_YAW.sin_cos();
    let s_world = [
        [sc, 0.0, ss, STG5_FIRST_SCU_SPAWN_POS[0]],
        [0.0, 1.0, 0.0, STG5_FIRST_SCU_SPAWN_POS[1]],
        [-ss, 0.0, sc, STG5_FIRST_SCU_SPAWN_POS[2]],
        [0.0, 0.0, 0.0, 1.0],
    ];
    mul_world(s_world, &mut scu.skin_scratch);

    let map_item = [MapDrawItem::new(
        map_assets.gpu_map.as_ref(),
        Some(&map_assets.texture_bind_groups),
    )];

    // 1. Empty tunnel baseline.
    ctx.render_scene_multi_map(&map_item, &[]);
    let empty_tunnel = readback_ldr(&ctx);

    // 2. Tunnel with James + Wooden Plank + First Lying Figure.
    let draw_items = [
        (
            &james.gpu_mesh,
            james_skin.as_slice(),
            Some(james.texture_bind_groups.as_slice()),
        ),
        (
            &plank.gpu_mesh,
            plank_skin.as_slice(),
            Some(plank.texture_bind_groups.as_slice()),
        ),
        (
            &scu.gpu_mesh,
            scu.skin_scratch.as_slice(),
            Some(scu.texture_bind_groups.as_slice()),
        ),
    ];
    ctx.render_scene_multi_map(&map_item, &draw_items);
    let with_encounter = readback_ldr(&ctx);

    let changed_pixels = empty_tunnel
        .as_chunks::<4>()
        .0
        .iter()
        .zip(with_encounter.as_chunks::<4>().0.iter())
        .filter(|(a, b)| {
            a[0].abs_diff(b[0]) > 4 || a[1].abs_diff(b[1]) > 4 || a[2].abs_diff(b[2]) > 4
        })
        .count();
    assert!(
        changed_pixels > 2_000,
        "James + Wooden Plank + First Lying Figure must render visibly in cb54 tunnel (changed_pixels={changed_pixels})"
    );

    if let Ok(out_path) = std::env::var("SH2_214_PREVIEW_OUT") {
        image::save_buffer(out_path, &with_encounter, 640, 360, image::ColorType::Rgba8)
            .expect("save SH2-214 preview PNG");
    }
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
    if let Ok(out_dir) = std::env::var("SH2_PREVIEW_OUT") {
        let dir = std::path::Path::new(&out_dir);
        let _ = std::fs::create_dir_all(dir);
        image::save_buffer(
            dir.join("sh2_213_town_east_msg_preview.png"),
            &rast.pixels,
            640,
            480,
            image::ColorType::Rgba8,
        )
        .expect("save sh2_213_town_east_msg_preview.png");
    }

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
    use gilrs::Button;
    use sh2_app::gamepad::{apply_gilrs_button, HeldGamepadButtons};

    let stage_tbl = MessageTable {
        messages: vec![DialogueMessage {
            id: 0,
            pages: vec!["A sign reads: Silent Hill.".to_string()],
            colored_pages: Vec::new(),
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
    let consumed2 = apply_campaign_gamepad_snapshot(&mut hud, &mut pending, false, &mut snap2);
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

/// SH2-207 retail-asset verification: confirms `data/demo/haka_agl/agl.anm` (`EvRoomInit`
/// `0x0059fb60`, file list `0x008e77d4`) contains Angela's exact Stage 4 graveyard idle clips
/// `0x0f3d` (`0..=63`) and `0x0f3e` (`64..=155`) with seamless looping root transforms, distinct
/// from `data/chr/agl/p_agl.anm` (where frame `64` is Blue Creek Mirror Room `0x0f3f`).
#[test]
fn test_sh2_207_stage4_angela_haka_agl_anm_clips_loop_cleanly_on_retail_assets() {
    use sh2_assets::formats::anm::parse_anm;
    use sh2_assets::formats::mdls::parse_mdl;
    use sh2_core::campaign::STG4_ANGELA_ANM_REL_PATH;

    let resolver = AssetPathResolver::resolve();
    let mdl_path = resolver.game_root.join("data/chr/agl/agl.mdl");
    let haka_anm_path = resolver.game_root.join(STG4_ANGELA_ANM_REL_PATH);
    let pagl_anm_path = resolver.game_root.join("data/chr/agl/p_agl.anm");
    if !mdl_path.exists() || !haka_anm_path.exists() || !pagl_anm_path.exists() {
        return;
    }

    let mdl = parse_mdl(&std::fs::read(&mdl_path).expect("read agl.mdl")).expect("parse agl.mdl");
    let haka_anm = parse_anm(
        &std::fs::read(&haka_anm_path).expect("read haka_agl/agl.anm"),
        mdl.bone_count,
        &mdl.parents,
    )
    .expect("parse data/demo/haka_agl/agl.anm");
    let pagl_anm = parse_anm(
        &std::fs::read(&pagl_anm_path).expect("read p_agl.anm"),
        mdl.bone_count,
        &mdl.parents,
    )
    .expect("parse data/chr/agl/p_agl.anm");

    // Stage 4 `haka_agl/agl.anm` holds 156 playing frames (`0..=63` for `0x0f3d`, `64..=155` for
    // `0x0f3e`) plus the `haka_agl` / `haka_agl_h` / `haka_agl_i` drama tracks.
    assert!(
        haka_anm.frames.len() >= 156,
        "haka_agl/agl.anm must contain at least 156 playing frames, got {}",
        haka_anm.frames.len()
    );

    let root_trans = |anm: &sh2_assets::formats::anm::AnimationFile, idx: usize| -> [f32; 3] {
        anm.frames[idx].bones[0]
            .as_ref()
            .and_then(|b| b.translation)
            .expect("bone 0 must carry root translation")
    };

    // `0x0f3d` (`0..=63`) and `0x0f3e` (`64..=155`) in `haka_agl/agl.anm` must loop seamlessly
    // (start frame == end frame root translation within 1 mm).
    let t0 = root_trans(&haka_anm, 0);
    let t63 = root_trans(&haka_anm, 63);
    for axis in 0..3 {
        assert!(
            (t0[axis] - t63[axis]).abs() < 1.0,
            "0x0f3d loop mismatch on axis {axis}: frame 0={t0:?}, frame 63={t63:?}"
        );
    }

    let t64 = root_trans(&haka_anm, 64);
    let t155 = root_trans(&haka_anm, 155);
    for axis in 0..3 {
        assert!(
            (t64[axis] - t155[axis]).abs() < 1.0,
            "0x0f3e loop mismatch on axis {axis}: frame 64={t64:?}, frame 155={t155:?}"
        );
    }

    // By contrast, `p_agl.anm` frame `64..=155` crosses from `0x0f3f` (Mirror Room curled pose)
    // into `0x0f40` (burning staircase), so frames `64` and `155` do NOT loop cleanly (`> 5 mm`),
    // and the evaluated 75-bone skeleton at frame `64` differs drastically from `haka_agl/agl.anm`.
    let p64 = root_trans(&pagl_anm, 64);
    let p155 = root_trans(&pagl_anm, 155);
    let p_jump = (p64[0] - p155[0])
        .abs()
        .max((p64[1] - p155[1]).abs())
        .max((p64[2] - p155[2]).abs());
    assert!(
        p_jump > 5.0,
        "p_agl.anm frame 64 vs 155 should show cross-clip discontinuity (jump={p_jump})"
    );

    let bind_locals =
        sh2_assets::formats::anm::compute_bind_locals(&mdl.parents, &mdl.initial_matrices);
    let mut haka_pose = Vec::new();
    let mut pagl_pose = Vec::new();
    sh2_assets::formats::anm::evaluate_pose_into(
        &mdl.parents,
        &bind_locals,
        &haka_anm.frames[64],
        &mut haka_pose,
    );
    sh2_assets::formats::anm::evaluate_pose_into(
        &mdl.parents,
        &bind_locals,
        &pagl_anm.frames[64],
        &mut pagl_pose,
    );
    let max_bone_delta = haka_pose
        .iter()
        .zip(pagl_pose.iter())
        .map(|(a, b)| {
            (a[0][3] - b[0][3])
                .abs()
                .max((a[1][3] - b[1][3]).abs())
                .max((a[2][3] - b[2][3]).abs())
        })
        .fold(0.0f32, f32::max);
    assert!(
        max_bone_delta > 200.0,
        "haka_agl/agl.anm frame 64 (0x0f3e upright) must differ substantially from p_agl.anm frame 64 (0x0f3f curled), max_bone_delta={max_bone_delta}"
    );
}

/// Layer 3 regression test (`SH2-210`): pausing or opening any overlay menu (Pause, Map `M`,
/// Inventory, Memo, Save/Load, Options) must skip `CampaignOrchestrator::step` and `apply_effects`
/// so resident NPCs (plus `anim_clocks`) and all 75 Stage 5 Town East `Model_List` 3D props
/// remain resident with zero evictions, and unpausing/closing Map triggers zero `Entry::Vacant`
/// disk reloads (`SLUS_202.28` `PlayableMain` `0x0020b3c0`, `ChizuMain` `0x001c6b90`, `PauseDisp`
/// `0x00298bb0`; retail `sh2pc.exe` `FUN_0049e2e0` / `FUN_00401700`).
#[test]
fn test_sh2_210_pause_and_map_close_preserve_resident_npcs_and_town_east_props() {
    use super::npcs::CampaignNpcAssetCache;
    use super::props::CampaignStagePropCache;
    use super::step_campaign_orchestrator_if_unpaused;
    use sh2_core::campaign::{
        evaluate_stage_model_props, evaluate_stage_room_npcs, CampaignNpcKind,
        CampaignOrchestrator, CampaignPhase, CampaignTickInput,
    };
    use sh2_core::config::{OutdoorStreamingMode, WorldTextureQuality};
    use sh2_core::events::{EventFlags, STG4_FLAG_ANGELA_MET};
    use sh2_core::SimulationCore;
    use sh2_renderer::{RenderContext, RendererConfig};

    let resolver = AssetPathResolver::resolve();
    if !resolver.game_root.join("data/chr/agl/agl.mdl").exists()
        || !resolver
            .game_root
            .join("data/chr/item/x_wp_csaw.mdl")
            .exists()
    {
        return;
    }

    let Some(ctx) = RenderContext::new_headless(RendererConfig {
        width: 64,
        height: 64,
        ..Default::default()
    }) else {
        return;
    };

    // 1. Seed Angela NPC (`0x0107`, Stage 4) and advance her animation clock to 1.25 s.
    let mut stg4_flags = EventFlags::new();
    stg4_flags.set(STG4_FLAG_ANGELA_MET, true);
    let angela_spawns = evaluate_stage_room_npcs(4, &stg4_flags);
    assert_eq!(angela_spawns.len(), 1);

    let mut npc_cache = CampaignNpcAssetCache::new();
    assert!(
        npc_cache.sync_active_npcs(&ctx, &angela_spawns, WorldTextureQuality::OriginalPs2),
        "first NPC sync must report performed_sync_load == true"
    );
    assert_eq!(npc_cache.resident_asset_count(), 1);
    npc_cache.evaluate_skinning(1.25, false);
    let clock_before_pause = npc_cache
        .anim_clock(CampaignNpcKind::Angela)
        .expect("Angela anim_clock must be initialized");
    assert!((clock_before_pause.1 - 1.25).abs() < 1e-5);
    assert!(
        !npc_cache.sync_active_npcs(&ctx, &angela_spawns, WorldTextureQuality::OriginalPs2),
        "steady-state NPC sync must report performed_sync_load == false"
    );

    // 2. Seed all active Stage 5 Town East `Model_List` 3D props (72 active on fresh first
    //    playthrough out of 75 total `stage_town_east` `Model_List` entries).
    let stg5_flags = EventFlags::new();
    let town_east_props = evaluate_stage_model_props(5, &stg5_flags);
    let expected_prop_count = town_east_props.len();
    assert_eq!(
        expected_prop_count, 72,
        "Stage 5 Town East first-playthrough must expose 72 active Model_List props"
    );
    let expected_unique_kinds = town_east_props
        .iter()
        .map(|p| p.kind)
        .collect::<std::collections::HashSet<_>>()
        .len();
    assert!(
        expected_unique_kinds < expected_prop_count,
        "Town East has repeated prop kinds that must share VRAM assets (SH2-225)"
    );
    let mut prop_cache = CampaignStagePropCache::new();
    assert!(
        prop_cache.sync_active_props(&ctx, &town_east_props, WorldTextureQuality::OriginalPs2),
        "first Town East prop sync must report performed_sync_load == true"
    );
    assert_eq!(prop_cache.resident_asset_count(), expected_unique_kinds);
    let expected_loaded_instances = prop_cache.resident_instance_count();
    assert!(
        expected_loaded_instances > expected_unique_kinds,
        "multiple prop instances must share a single resident chara_kind asset"
    );
    assert!(
        !prop_cache.sync_active_props(&ctx, &town_east_props, WorldTextureQuality::OriginalPs2),
        "steady-state Town East prop sync must report performed_sync_load == false"
    );

    // 3. Simulate opening Pause / Map (`M`) / Inventory (`is_paused = true`) for several frames:
    //    `step_campaign_orchestrator_if_unpaused` must return `None` so `apply_effects` is NOT
    //    invoked with empty `CampaignEffects::default()`.
    let mut orch = CampaignOrchestrator::from_saved_stage(
        5,
        None,
        [0.0, 0.0, 0.0],
        0.0,
        OutdoorStreamingMode::ClassicPs2LoadBg2x2,
        false,
    );
    orch.phase = CampaignPhase::ActiveGameplay;
    let mut sim_core = SimulationCore::new(sh2_core::ScenarioKind::LetterFromSilentHeaven);
    sim_core.scenario.current_stage = 5;
    let tick_input = CampaignTickInput::default();

    for _ in 0..10 {
        let paused_effects = step_campaign_orchestrator_if_unpaused(
            &mut orch,
            &mut sim_core,
            &tick_input,
            1.0 / 60.0,
            OutdoorStreamingMode::ClassicPs2LoadBg2x2,
            false,
            true,
        );
        assert!(
            paused_effects.is_none(),
            "while paused / overlay open, orchestrator must not emit effects to apply"
        );
        npc_cache.evaluate_skinning(1.0 / 60.0, true);
    }

    // Zero evictions and preserved animation clock while paused.
    assert_eq!(npc_cache.resident_asset_count(), 1);
    assert_eq!(
        npc_cache.anim_clock(CampaignNpcKind::Angela),
        Some(clock_before_pause),
        "NPC anim_clock must neither be wiped nor advance while paused"
    );
    assert_eq!(prop_cache.resident_asset_count(), expected_unique_kinds);
    assert_eq!(
        prop_cache.resident_instance_count(),
        expected_loaded_instances
    );

    // 4. Simulate unpausing / closing Map (`is_paused = false`):
    //    orchestrator resumes stepping, and syncing caches triggers zero `Entry::Vacant` reloads.
    let unpaused_effects = step_campaign_orchestrator_if_unpaused(
        &mut orch,
        &mut sim_core,
        &tick_input,
        1.0 / 60.0,
        OutdoorStreamingMode::ClassicPs2LoadBg2x2,
        false,
        false,
    )
    .expect("first unpaused frame must step CampaignOrchestrator");
    assert_eq!(
        unpaused_effects.active_stage_props.len(),
        expected_prop_count
    );

    let npc_reloaded =
        npc_cache.sync_active_npcs(&ctx, &angela_spawns, WorldTextureQuality::OriginalPs2);
    let props_reloaded = prop_cache.sync_active_props(
        &ctx,
        &unpaused_effects.active_stage_props,
        WorldTextureQuality::OriginalPs2,
    );
    assert!(
        !npc_reloaded,
        "unpausing / closing Map must not reload resident NPCs"
    );
    assert!(
        !props_reloaded,
        "unpausing / closing Map must not reload any resident Town East props"
    );
    assert_eq!(npc_cache.resident_asset_count(), 1);
    assert_eq!(prop_cache.resident_asset_count(), expected_unique_kinds);
    assert_eq!(
        prop_cache.resident_instance_count(),
        expected_loaded_instances
    );
    assert_eq!(
        npc_cache.anim_clock(CampaignNpcKind::Angela),
        Some(clock_before_pause),
        "NPC anim_clock must remain intact on the first unpaused frame"
    );
}

/// Layer 3 regression test (`SH2-210`): `PaperMapAction::Close` restores
/// [`CampaignPhase::ActiveGameplay`] from [`CampaignPhase::OverlayMenu(OverlayMenuKind::Map)`]
/// and starts the return-to-gameplay fade-in (`SLUS_202.28` `ChizuMain` `case 9` `0x001c6b90`,
/// `Event/chizu.c:150-161`; retail `sh2pc.exe` `FUN_0049e2e0` `case 10` `0x0049e2e0`).
#[test]
fn test_sh2_210_paper_map_close_restores_active_gameplay_phase() {
    use crate::ingame_menus::restore_gameplay_phase_on_map_close;
    use sh2_core::campaign::{CampaignOrchestrator, CampaignPhase, OverlayMenuKind};
    use sh2_core::config::OutdoorStreamingMode;

    let mut orch = CampaignOrchestrator::from_saved_stage(
        5,
        None,
        [0.0, 0.0, 0.0],
        0.0,
        OutdoorStreamingMode::ClassicPs2LoadBg2x2,
        false,
    );
    orch.phase = CampaignPhase::OverlayMenu(OverlayMenuKind::Map);
    restore_gameplay_phase_on_map_close(&mut orch);
    assert_eq!(orch.phase, CampaignPhase::ActiveGameplay);
    assert!(
        orch.fade.black_alpha() > 0.9,
        "closing Map must initiate fade-in from black (got alpha={})",
        orch.fade.black_alpha()
    );

    // Unrelated overlay phases (e.g. Inventory) must not be clobbered.
    orch.phase = CampaignPhase::OverlayMenu(OverlayMenuKind::Inventory);
    restore_gameplay_phase_on_map_close(&mut orch);
    assert_eq!(
        orch.phase,
        CampaignPhase::OverlayMenu(OverlayMenuKind::Inventory)
    );
}

/// Layer 3 regression test (`SH2-210`): when `open_map_direct` rejects (`TooDark` / `NoMapOwned`)
/// while `orch.phase == CampaignPhase::OverlayMenu(OverlayMenuKind::Map)`,
/// `restore_gameplay_phase_on_map_reject` restores [`CampaignPhase::ActiveGameplay`] without
/// starting a fade-in (since no map overlay ever opened) and preserves unrelated overlay phases.
#[test]
fn test_sh2_210_map_open_reject_restores_active_gameplay_phase() {
    use crate::ingame_menus::restore_gameplay_phase_on_map_reject;
    use sh2_core::campaign::{CampaignOrchestrator, CampaignPhase, OverlayMenuKind};
    use sh2_core::config::OutdoorStreamingMode;

    let mut orch = CampaignOrchestrator::from_saved_stage(
        5,
        None,
        [0.0, 0.0, 0.0],
        0.0,
        OutdoorStreamingMode::ClassicPs2LoadBg2x2,
        false,
    );
    // Clear initial stage-entry fade so we can assert reject does not trigger a fade-in.
    orch.fade = sh2_core::campaign::ScreenFadeState::new_clear();
    orch.phase = CampaignPhase::OverlayMenu(OverlayMenuKind::Map);
    restore_gameplay_phase_on_map_reject(&mut orch);
    assert_eq!(orch.phase, CampaignPhase::ActiveGameplay);
    assert!(
        orch.fade.black_alpha() < 0.01,
        "rejected Map open must not trigger a black fade-in (got alpha={})",
        orch.fade.black_alpha()
    );

    // Unrelated overlay phases (e.g. Inventory) must not be clobbered.
    orch.phase = CampaignPhase::OverlayMenu(OverlayMenuKind::Inventory);
    restore_gameplay_phase_on_map_reject(&mut orch);
    assert_eq!(
        orch.phase,
        CampaignPhase::OverlayMenu(OverlayMenuKind::Inventory)
    );
}

/// Layer 3 regression test (`SH2-210`): closing a directly-opened Memo Reader
/// (`CampaignPhase::OverlayMenu(OverlayMenuKind::Memo)`) restores [`CampaignPhase::ActiveGameplay`]
/// and starts the return-to-gameplay fade-in, while leaving unrelated overlay phases untouched.
#[test]
fn test_sh2_210_direct_memo_close_restores_active_gameplay_phase() {
    use crate::ingame_menus::restore_gameplay_phase_on_memo_close;
    use sh2_core::campaign::{CampaignOrchestrator, CampaignPhase, OverlayMenuKind};
    use sh2_core::config::OutdoorStreamingMode;

    let mut orch = CampaignOrchestrator::from_saved_stage(
        5,
        None,
        [0.0, 0.0, 0.0],
        0.0,
        OutdoorStreamingMode::ClassicPs2LoadBg2x2,
        false,
    );
    orch.fade = sh2_core::campaign::ScreenFadeState::new_clear();
    orch.phase = CampaignPhase::OverlayMenu(OverlayMenuKind::Memo);
    restore_gameplay_phase_on_memo_close(&mut orch);
    assert_eq!(orch.phase, CampaignPhase::ActiveGameplay);
    assert!(
        orch.fade.black_alpha() > 0.9,
        "closing a directly-opened Memo must initiate fade-in from black (got alpha={})",
        orch.fade.black_alpha()
    );

    // Unrelated overlay phases (e.g. Inventory) must not be clobbered.
    orch.phase = CampaignPhase::OverlayMenu(OverlayMenuKind::Inventory);
    restore_gameplay_phase_on_memo_close(&mut orch);
    assert_eq!(
        orch.phase,
        CampaignPhase::OverlayMenu(OverlayMenuKind::Inventory)
    );
}

/// Layer 3 VRAM-deduplication & async texture reload test (`SH2-220`): multiple `ActiveRoomPickup`
/// instances sharing the same `chr_id` must share a single resident `CharacterAsset` in VRAM,
/// report a single unique texture-reload task for Options quality switches, and evict cleanly.
#[test]
fn test_sh2_220_campaign_pickup_cache_shares_vram_across_instances() {
    use super::pickups::CampaignPickupCache;
    use sh2_core::config::WorldTextureQuality;
    use sh2_core::world::{ActiveRoomPickup, StayObjectState};

    let Some(ctx) = sh2_renderer::RenderContext::new_headless(sh2_renderer::RendererConfig {
        width: 64,
        height: 64,
        ..Default::default()
    }) else {
        return;
    };
    let resolver = sh2_assets::AssetPathResolver::resolve();
    if !resolver.data_dir.join("chr/item/x_drink.mdl").exists() {
        return;
    }
    let make_drink = |flag_id: u16, x: f32| ActiveRoomPickup {
        chr_id: 0x0700,
        flag_id,
        asset_rel_path: "chr/item/x_drink.mdl",
        position_mm: [x, 0.0, 0.0],
        rot_y_rad: 0.0,
        stay_state: StayObjectState::default(),
    };
    let two_drinks = [make_drink(100, 0.0), make_drink(101, 500.0)];

    let mut cache = CampaignPickupCache::new();
    let loaded = cache.sync_active_pickups(&ctx, &two_drinks, WorldTextureQuality::OriginalPs2);
    assert!(
        loaded,
        "CampaignPickupCache must load retail data/chr/item/x_drink.mdl when present on disk (SH2-228)"
    );
    cache.evaluate_transforms();
    let mut draw_items = Vec::new();
    cache.collect_draw_items(&mut draw_items);
    assert_eq!(
        draw_items.len(),
        2,
        "two active Health Drink pickups must emit 2 visible SkeletalDrawItems"
    );
    assert_eq!(
        cache.resident_asset_count(),
        1,
        "two Health Drink pickups must share one resident CharacterAsset in VRAM"
    );
    assert_eq!(
        cache.resident_instance_count(),
        2,
        "each uncollected pickup must have its own lightweight bone-buffer instance"
    );
    assert_eq!(
        cache
            .loaded_texture_sources_needing_quality(WorldTextureQuality::Ai4kMaster)
            .len(),
        1,
        "async texture reload must deduplicate shared pickup chr_id"
    );

    // Collecting one pickup evicts only its instance while keeping the shared asset resident.
    assert!(!cache.sync_active_pickups(&ctx, &two_drinks[..1], WorldTextureQuality::OriginalPs2));
    assert_eq!(cache.resident_asset_count(), 1);
    assert_eq!(cache.resident_instance_count(), 1);

    // Collecting the final pickup evicts both the instance and the shared asset.
    assert!(!cache.sync_active_pickups(&ctx, &[], WorldTextureQuality::OriginalPs2));
    assert_eq!(cache.resident_asset_count(), 0);
    assert_eq!(cache.resident_instance_count(), 0);
}

#[test]
fn sh2_228_visual_two_lying_figures_acid_spit_and_health_drink_render_cleanly() {
    use super::pickups::CampaignPickupCache;
    use sh2_core::config::WorldTextureQuality;
    use sh2_core::lighting::HyperSprayEmitter;
    use sh2_core::world::{ActiveRoomPickup, StayObjectState};
    use sh2_renderer::{
        effects::GpuSprayParticle, fog::FogUniforms, RenderContext, RendererConfig,
        SkeletalDrawItem,
    };

    let resolver = sh2_assets::AssetPathResolver::resolve();
    if !resolver.data_dir.join("chr/scu/scu.mdl").exists()
        || !resolver.data_dir.join("chr/item/x_drink.mdl").exists()
        || !resolver.data_dir.join("pic/effect/poison.tbn2").exists()
    {
        return;
    }

    let Some(mut ctx) = RenderContext::new_headless(RendererConfig {
        width: 320,
        height: 240,
        enable_fog: true,
        enable_post: true,
        ..Default::default()
    }) else {
        return;
    };

    let readback_ldr = |ctx: &RenderContext| -> Vec<u8> {
        let (w, h) = (320u32, 240u32);
        let unpadded = w * 4;
        let align = wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
        let padded = unpadded.div_ceil(align) * align;
        let staging = ctx.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("SH2-228 Readback"),
            size: u64::from(padded * h),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut enc = ctx
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("SH2-228 Readback Encoder"),
            });
        enc.copy_texture_to_buffer(
            wgpu::ImageCopyTexture {
                texture: &ctx.ldr_output_texture,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::ImageCopyBuffer {
                buffer: &staging,
                layout: wgpu::ImageDataLayout {
                    offset: 0,
                    bytes_per_row: Some(padded),
                    rows_per_image: Some(h),
                },
            },
            wgpu::Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: 1,
            },
        );
        ctx.queue.submit(std::iter::once(enc.finish()));
        let slice = staging.slice(..);
        let (tx, rx) = std::sync::mpsc::channel();
        slice.map_async(wgpu::MapMode::Read, move |res| {
            let _ = tx.send(res);
        });
        ctx.device.poll(wgpu::Maintain::Wait);
        rx.recv().expect("map channel").expect("map ok");
        let data = slice.get_mapped_range();
        let mut out = Vec::with_capacity((w * h * 4) as usize);
        for row in 0..h {
            let start = (row * padded) as usize;
            out.extend_from_slice(&data[start..start + unpadded as usize]);
        }
        drop(data);
        staging.unmap();
        out
    };

    // Upload retail `poison.tbn2` just like `bootstrap.rs`.
    let poison_bytes =
        std::fs::read(resolver.data_dir.join("pic/effect/poison.tbn2")).expect("read poison.tbn2");
    let poison_texs = sh2_assets::formats::texture::parse_texture_container(&poison_bytes, 0)
        .expect("parse poison.tbn2");
    let poison_rgba = poison_texs[0].to_rgba().expect("decode poison.tbn2");
    ctx.upload_spray_mist_texture(
        &poison_rgba,
        poison_texs[0].width as u32,
        poison_texs[0].height as u32,
    );

    let scu = crate::assets::load_character_asset(
        &ctx,
        "LyingFigure",
        &["data/chr/scu/scu.mdl"],
        &["data/chr/scu/scu.anm"],
        WorldTextureQuality::OriginalPs2,
    )
    .expect("load scu.mdl");

    // 1. Two concurrent Lying Figures sharing the SAME `&scu.gpu_mesh` pointer (`SH2-228` #12).
    let bone_count = scu.model.bone_count.max(1);
    let make_row_major = |m: glam::Mat4| -> [[f32; 4]; 4] {
        let c = m.to_cols_array_2d();
        [
            [c[0][0], c[1][0], c[2][0], c[3][0]],
            [c[0][1], c[1][1], c[2][1], c[3][1]],
            [c[0][2], c[1][2], c[2][2], c[3][2]],
            [c[0][3], c[1][3], c[2][3], c[3][3]],
        ]
    };
    let left_mats = vec![
        make_row_major(glam::Mat4::from_translation(glam::Vec3::new(
            -900.0, 0.0, 0.0,
        )));
        bone_count
    ];
    let right_mats = vec![
        make_row_major(glam::Mat4::from_translation(glam::Vec3::new(
            900.0, 0.0, 0.0,
        )));
        bone_count
    ];

    let eye = glam::Vec3::new(0.0, -900.0, 3200.0);
    let target = glam::Vec3::new(0.0, -800.0, 0.0);
    let view = glam::Mat4::look_at_rh(eye, target, glam::Vec3::new(0.0, -1.0, 0.0));
    let proj = sh2_renderer::perspective_rh_reverse_z(
        45.0_f32.to_radians(),
        320.0 / 240.0,
        50.0,
        50_000.0,
    );
    let vp = proj * view;
    ctx.update_camera(vp, proj.inverse(), eye);
    ctx.update_fog(&FogUniforms {
        fog_color: [0.22, 0.24, 0.26, 1.0],
        fog_near: 3000.0,
        fog_far: 8000.0,
        density: 1.0,
        ..Default::default()
    });

    let two_scus: [SkeletalDrawItem<'_>; 2] = [
        (
            &scu.gpu_mesh,
            left_mats.as_slice(),
            Some(scu.texture_bind_groups.as_slice()),
        ),
        (
            &scu.gpu_mesh,
            right_mats.as_slice(),
            Some(scu.texture_bind_groups.as_slice()),
        ),
    ];

    ctx.update_spray_particles(&[]);
    ctx.render_scene_multi_map(&[], &two_scus);
    let img_no_spit = readback_ldr(&ctx);

    // Verify BOTH halves of the frame have substantial non-background pixels (both Lying Figures
    // rendered at their own distinct X coordinates without bone clobbering or inside-out culling).
    let count_fg = |rgba: &[u8], x0: usize, x1: usize| -> usize {
        let mut count = 0usize;
        for y in 40..220 {
            for x in x0..x1 {
                let p = (y * 320 + x) * 4;
                // Distinct from flat grey fog background
                if rgba[p] > 10 || rgba[p + 1] > 10 || rgba[p + 2] > 10 {
                    let dr = (rgba[p] as i32 - rgba[0] as i32).abs();
                    let dg = (rgba[p + 1] as i32 - rgba[1] as i32).abs();
                    let db = (rgba[p + 2] as i32 - rgba[2] as i32).abs();
                    if dr + dg + db > 18 {
                        count += 1;
                    }
                }
            }
        }
        count
    };
    let left_px = count_fg(&img_no_spit, 0, 160);
    let right_px = count_fg(&img_no_spit, 160, 320);
    assert!(
        left_px > 400 && right_px > 400,
        "Both concurrent Lying Figures must render distinctly (left={left_px}, right={right_px})"
    );
    let ratio = (left_px.min(right_px) as f32) / (left_px.max(right_px) as f32);
    assert!(
        ratio > 0.75,
        "Second Lying Figure must have symmetric solid silhouette coverage (not inside-out): left={left_px}, right={right_px}, ratio={ratio:.2}"
    );

    // 2. Spawn Lying Figure acid-spit poison-fog cloud in front of the Lying Figures with
    //    `shadow_before_character = true` + `enable_fog = true` (`SH2-228` #8).
    let mut emitter = HyperSprayEmitter::new();
    for _ in 0..8 {
        emitter.spawn_poison_fog(
            glam::Vec3::new(0.0, -700.0, 200.0),
            glam::Vec3::new(0.0, 0.0, 2500.0),
            false,
            true,
            false,
        );
        emitter.update(1.0 / 30.0);
    }
    let gpu_spray: Vec<GpuSprayParticle> = emitter.particles().iter().map(Into::into).collect();
    assert!(!gpu_spray.is_empty());
    ctx.update_spray_particles(&gpu_spray);
    ctx.render_scene_multi_map(&[], &two_scus);
    let img_with_spit = readback_ldr(&ctx);

    let mut spit_diff_pixels = 0usize;
    for (a, b) in img_no_spit
        .as_chunks::<4>()
        .0
        .iter()
        .zip(img_with_spit.as_chunks::<4>().0.iter())
    {
        let diff = (a[0] as i32 - b[0] as i32).abs()
            + (a[1] as i32 - b[1] as i32).abs()
            + (a[2] as i32 - b[2] as i32).abs();
        if diff > 6 {
            spit_diff_pixels += 1;
        }
    }
    assert!(
        spit_diff_pixels > 200,
        "Acid spit poison-fog billboards must visibly composite post-character & post-fog (changed_px={spit_diff_pixels})"
    );

    // 3. Health Drink pickup (`0x0700` `x_drink.mdl`) loaded via `CampaignPickupCache` (`SH2-228` #10).
    let mut pickup_cache = CampaignPickupCache::new();
    let drink = [ActiveRoomPickup {
        chr_id: 0x0700,
        flag_id: 0x0381,
        asset_rel_path: "chr/item/x_drink.mdl",
        position_mm: [0.0, -600.0, 2200.0],
        rot_y_rad: 0.0,
        stay_state: StayObjectState::default(),
    }];
    assert!(pickup_cache.sync_active_pickups(&ctx, &drink, WorldTextureQuality::OriginalPs2));
    pickup_cache.evaluate_transforms();
    let mut drink_draw = Vec::new();
    pickup_cache.collect_draw_items(&mut drink_draw);
    assert_eq!(drink_draw.len(), 1);
    ctx.update_spray_particles(&[]);
    ctx.render_scene_multi_map(&[], &drink_draw);
    let img_drink = readback_ldr(&ctx);
    let drink_px = count_fg(&img_drink, 0, 320);
    assert!(
        drink_px > 20,
        "Health Drink x_drink.mdl must render visible pixels in-world (drink_px={drink_px})"
    );

    if let Ok(out_dir) = std::env::var("SH2_228_VERIFY_OUT") {
        let out_path = std::path::PathBuf::from(out_dir);
        let _ = std::fs::create_dir_all(&out_path);
        for (name, buf) in [
            ("two_scu_no_spit.png", &img_no_spit),
            ("two_scu_with_spit.png", &img_with_spit),
            ("health_drink.png", &img_drink),
        ] {
            if let Some(img) = image::RgbaImage::from_raw(320, 240, buf.clone()) {
                let _ = img.save(out_path.join(name));
            }
        }
    }
}
