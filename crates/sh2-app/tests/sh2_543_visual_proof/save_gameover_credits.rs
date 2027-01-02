//! 4K offscreen CPU-vs-GPU visual proof tests for Save/Load (`MC/mc_menu.c`), Game Over
//! (`GameoverMain` `0x001c4c70`), and Ending Credits (`0x00482f60`) (`SH2-543`).

use crate::harness::{
    load_retail_tex, mean_abs_rgb_diff, save_side_by_side_if_requested, HeadlessUiGpu, PROOF_H,
    PROOF_W,
};
use sh2_core::campaign::{CampaignSaveSnapshot, SaveSlotEntry, SaveSlotKind, SAVE_FORMAT_VERSION};
use sh2_core::config::{ActionDifficulty, RiddleDifficulty};
use sh2_core::endings::{GameEnding, LETTER_MSG_E_ENTRIES, TEAM_SILENT_STAFF_SECTIONS};
use sh2_core::events::ClearData;
use sh2_core::scenario::ScenarioKind;
use sh2_renderer::Ui2dDrawBatch;
use sh2_ui::credits::{
    credits_strip_visible_quads, rasterize_letter_scroll_strip, rasterize_staff_roll_strip,
    CreditsSequencePhase, EndingCreditsSequence,
};
use sh2_ui::gameover::{
    draw_gameover_screen, gameover_gpu_quads, GameOverScreen, GAMEOVER_TEX_PATH,
};
use sh2_ui::save_load::{
    draw_save_load_foreground_with_options, draw_save_load_screen, save_load_blink_bar_quads,
    SaveLoadConfig, SaveLoadMode, SaveLoadScreen, SAVEBG_TBN2_PATH,
};
use sh2_ui::{AtlasFont, TextRasterizer, UiAspectLayoutMode};

#[test]
fn sh2_543_visual_proof_save_load_gameover_credits_4k() {
    let Some(mut gpu) = HeadlessUiGpu::new(PROOF_W, PROOF_H) else {
        return;
    };
    let font = AtlasFont::load_embedded();
    verify_save_load_4k(&mut gpu, &font);
    verify_gameover_4k(&mut gpu, &font);
    verify_credits_4k(&mut gpu, &font);
}

fn verify_save_load_4k(gpu: &mut HeadlessUiGpu, font: &AtlasFont) {
    let savebg = load_retail_tex(SAVEBG_TBN2_PATH, true);
    let savebg_ref = savebg.as_ref().map(|(w, h, r)| (r.as_slice(), *w, *h));

    for (mode, fname) in [
        (
            UiAspectLayoutMode::Authentic4x3Pillarbox,
            "sh2_543_save_load_4x3.png",
        ),
        (
            UiAspectLayoutMode::ResponsiveWidescreen,
            "sh2_543_save_load_widescreen.png",
        ),
    ] {
        let mut sl = SaveLoadScreen::new(
            SaveLoadMode::Save,
            ScenarioKind::LetterFromSilentHeaven,
            SaveLoadConfig::default(),
        );
        sl.ui_layout_mode = mode;
        sl.blink_phase = 0.25;
        sl.set_slots(vec![SaveSlotEntry {
            card_index: 0,
            file_index: 0,
            kind: SaveSlotKind::Manual,
            is_corrupted: false,
            snapshot: CampaignSaveSnapshot {
                scenario: ScenarioKind::LetterFromSilentHeaven,
                stage_id: 3,
                room_id: "ob01".to_string(),
                player_position: [0.0; 3],
                player_yaw: 0.0,
                action_difficulty: ActionDifficulty::Normal,
                riddle_difficulty: RiddleDifficulty::Normal,
                play_time_secs: 452.0,
                save_count: 3,
                save_version: SAVE_FORMAT_VERSION,
                save_point_name_id: 0,
                secondary_timer_secs: 0.0,
                player_hp: 100.0,
                player_max_hp: 100.0,
                clear_data: ClearData::default(),
                previous_total_rank: 0,
                spray_pow: 0,
                event_flags_words: Vec::new(),
                inventory_items: Vec::new(),
                thumbnail_rgba: None,
                ending_tracker: sh2_core::endings::EndingPointTracker::default(),
                jms_damage_total: 0.0,
                mar_damage_by_enemy: 0.0,
                mar_damage_by_jms: 0.0,
            },
        }]);

        let mut cpu_rast = TextRasterizer::new(PROOF_W as usize, PROOF_H as usize);
        draw_save_load_screen(&sl, savebg_ref, font, &mut cpu_rast);

        let mut fg_rast = TextRasterizer::new(PROOF_W as usize, PROOF_H as usize);
        draw_save_load_foreground_with_options(&sl, font, &mut fg_rast, false);
        let (_fg_t, fg_bg) = gpu.upload_overlay_bind_group(PROOF_W, PROOF_H, &fg_rast.pixels);
        let bg_gpu = savebg.as_ref().map(|(w, h, r)| {
            gpu.ui_2d
                .create_texture(&gpu.device, &gpu.queue, *w as u32, *h as u32, r, None)
        });
        let blink_q: Vec<_> = save_load_blink_bar_quads(&sl, (PROOF_W as usize, PROOF_H as usize))
            .iter()
            .map(|q| (q.rect, q.uv, q.color))
            .collect();

        gpu.ui_2d.begin_frame();
        let mut enc = gpu
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        if let (Some(ref tex), Some((bw, bh, _))) = (&bg_gpu, &savebg) {
            let uv = sh2_ui::save_load::savebg_cover_uv_rect(
                PROOF_W as usize,
                PROOF_H as usize,
                *bw,
                *bh,
            );
            let q = [(
                [0.0, 0.0, PROOF_W as f32, PROOF_H as f32],
                uv,
                [128, 128, 128, 255],
            )];
            let b = [Ui2dDrawBatch {
                texture: Some(tex),
                quads: &q,
                tris: &[],
            }];
            gpu.ui_2d.draw_batches(
                &gpu.device,
                &gpu.queue,
                &mut enc,
                &gpu.target_view,
                wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                (0.0, 0.0, PROOF_W as f32, PROOF_H as f32),
                (PROOF_W as f32, PROOF_H as f32),
                &b,
            );
        }
        gpu.blitter.render_with_bind_group_and_load_op(
            &mut enc,
            &fg_bg,
            &gpu.target_view,
            wgpu::LoadOp::Load,
        );
        gpu.draw_solid_quads(
            &mut enc,
            wgpu::LoadOp::Load,
            (0.0, 0.0, PROOF_W as f32, PROOF_H as f32),
            (PROOF_W as f32, PROOF_H as f32),
            &blink_q,
            &[],
        );
        gpu.queue.submit(Some(enc.finish()));
        let gpu_rgba = gpu.readback(PROOF_W, PROOF_H);

        let mae = mean_abs_rgb_diff(&cpu_rast.pixels, &gpu_rgba);
        assert!(
            mae < 6.0,
            "Save/Load {fname} CPU vs GPU MAE too high: {mae:.3}"
        );
        save_side_by_side_if_requested(fname, PROOF_W, PROOF_H, &cpu_rast.pixels, &gpu_rgba);
    }
}

fn verify_gameover_4k(gpu: &mut HeadlessUiGpu, font: &AtlasFont) {
    let Some((gw, gh, go_rgba)) = load_retail_tex(GAMEOVER_TEX_PATH, true) else {
        return;
    };
    let go_gpu = gpu.ui_2d.create_texture(
        &gpu.device,
        &gpu.queue,
        gw as u32,
        gh as u32,
        &go_rgba,
        None,
    );
    for (mode, fname) in [
        (
            UiAspectLayoutMode::Authentic4x3Pillarbox,
            "sh2_543_gameover_4x3.png",
        ),
        (
            UiAspectLayoutMode::ResponsiveWidescreen,
            "sh2_543_gameover_widescreen.png",
        ),
    ] {
        let mut go = GameOverScreen::at_peak_hold();
        go.ui_layout_mode = mode;
        let mut cpu_rast = TextRasterizer::new(PROOF_W as usize, PROOF_H as usize);
        draw_gameover_screen(&go, Some((&go_rgba, gw, gh)), font, &mut cpu_rast);

        let quads: Vec<_> = gameover_gpu_quads(&go, (gw, gh), (PROOF_W as usize, PROOF_H as usize))
            .iter()
            .map(|q| (q.rect, q.uv, q.color))
            .collect();
        let b = [Ui2dDrawBatch {
            texture: Some(&go_gpu),
            quads: &quads,
            tris: &[],
        }];
        gpu.ui_2d.begin_frame();
        let mut enc = gpu
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        gpu.ui_2d.draw_batches(
            &gpu.device,
            &gpu.queue,
            &mut enc,
            &gpu.target_view,
            wgpu::LoadOp::Clear(wgpu::Color::BLACK),
            (0.0, 0.0, PROOF_W as f32, PROOF_H as f32),
            (PROOF_W as f32, PROOF_H as f32),
            &b,
        );
        gpu.queue.submit(Some(enc.finish()));
        let gpu_rgba = gpu.readback(PROOF_W, PROOF_H);

        let mae = mean_abs_rgb_diff(&cpu_rast.pixels, &gpu_rgba);
        assert!(
            mae < 3.0,
            "Game Over {fname} CPU vs GPU MAE too high: {mae:.3}"
        );
        save_side_by_side_if_requested(fname, PROOF_W, PROOF_H, &cpu_rast.pixels, &gpu_rgba);
    }
}

fn verify_credits_4k(gpu: &mut HeadlessUiGpu, font: &AtlasFont) {
    let mut seq = EndingCreditsSequence::start(GameEnding::Leave);
    seq.phase = CreditsSequencePhase::MaryLetterScroll {
        entries: &LETTER_MSG_E_ENTRIES,
        elapsed_secs: 28.0,
        duration_secs: 180.0,
        voice_stream_id: None,
        voice_trigger_secs: 0.8,
        voice_triggered: true,
    };
    let mut cpu_letter = TextRasterizer::new(PROOF_W as usize, PROOF_H as usize);
    cpu_letter.fill_rect(0, 0, PROOF_W as usize, PROOF_H as usize, [0, 0, 0, 255]);
    seq.render(&mut cpu_letter, font);

    let strip = rasterize_letter_scroll_strip(
        PROOF_W as usize,
        PROOF_H as usize,
        font,
        &LETTER_MSG_E_ENTRIES,
    );
    let bounds: Vec<_> = strip
        .tiles
        .iter()
        .map(|t| (t.y_offset_px, t.height))
        .collect();
    let gpu_tiles: Vec<_> = strip
        .tiles
        .iter()
        .map(|t| {
            gpu.ui_2d.create_texture(
                &gpu.device,
                &gpu.queue,
                t.width as u32,
                t.height as u32,
                &t.rgba,
                None,
            )
        })
        .collect();
    let scroll_y = seq.gpu_strip_scroll_top_y(PROOF_H as usize).unwrap();
    let vis = credits_strip_visible_quads(&bounds, PROOF_W as usize, scroll_y, PROOF_H as usize);
    let raw_q: Vec<_> = vis.iter().map(|(_, q)| (q.rect, q.uv, q.color)).collect();
    let batches: Vec<_> = vis
        .iter()
        .enumerate()
        .map(|(i, &(ti, _))| Ui2dDrawBatch {
            texture: Some(&gpu_tiles[ti]),
            quads: &raw_q[i..=i],
            tris: &[],
        })
        .collect();
    gpu.ui_2d.begin_frame();
    let mut enc = gpu
        .device
        .create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    gpu.ui_2d.draw_batches(
        &gpu.device,
        &gpu.queue,
        &mut enc,
        &gpu.target_view,
        wgpu::LoadOp::Clear(wgpu::Color::BLACK),
        (0.0, 0.0, PROOF_W as f32, PROOF_H as f32),
        (PROOF_W as f32, PROOF_H as f32),
        &batches,
    );
    gpu.queue.submit(Some(enc.finish()));
    let gpu_letter = gpu.readback(PROOF_W, PROOF_H);
    let mae_letter = mean_abs_rgb_diff(&cpu_letter.pixels, &gpu_letter);
    assert!(
        mae_letter < 1.5,
        "Credits MaryLetterScroll MAE too high: {mae_letter:.3}"
    );
    save_side_by_side_if_requested(
        "sh2_543_credits_letter_scroll.png",
        PROOF_W,
        PROOF_H,
        &cpu_letter.pixels,
        &gpu_letter,
    );

    seq.phase = CreditsSequencePhase::ScrollingStaffRoll { elapsed_secs: 25.0 };
    let mut cpu_staff = TextRasterizer::new(PROOF_W as usize, PROOF_H as usize);
    cpu_staff.fill_rect(0, 0, PROOF_W as usize, PROOF_H as usize, [0, 0, 0, 255]);
    seq.render(&mut cpu_staff, font);

    let s_strip = rasterize_staff_roll_strip(
        PROOF_W as usize,
        PROOF_H as usize,
        font,
        &TEAM_SILENT_STAFF_SECTIONS,
        seq.descriptor.music_theme.title(),
    );
    let s_bounds: Vec<_> = s_strip
        .tiles
        .iter()
        .map(|t| (t.y_offset_px, t.height))
        .collect();
    let s_tiles: Vec<_> = s_strip
        .tiles
        .iter()
        .map(|t| {
            gpu.ui_2d.create_texture(
                &gpu.device,
                &gpu.queue,
                t.width as u32,
                t.height as u32,
                &t.rgba,
                None,
            )
        })
        .collect();
    let s_scroll_y = seq.gpu_strip_scroll_top_y(PROOF_H as usize).unwrap();
    let s_vis =
        credits_strip_visible_quads(&s_bounds, PROOF_W as usize, s_scroll_y, PROOF_H as usize);
    let s_raw: Vec<_> = s_vis.iter().map(|(_, q)| (q.rect, q.uv, q.color)).collect();
    let s_batches: Vec<_> = s_vis
        .iter()
        .enumerate()
        .map(|(i, &(ti, _))| Ui2dDrawBatch {
            texture: Some(&s_tiles[ti]),
            quads: &s_raw[i..=i],
            tris: &[],
        })
        .collect();
    gpu.ui_2d.begin_frame();
    let mut enc = gpu
        .device
        .create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    gpu.ui_2d.draw_batches(
        &gpu.device,
        &gpu.queue,
        &mut enc,
        &gpu.target_view,
        wgpu::LoadOp::Clear(wgpu::Color::BLACK),
        (0.0, 0.0, PROOF_W as f32, PROOF_H as f32),
        (PROOF_W as f32, PROOF_H as f32),
        &s_batches,
    );
    gpu.queue.submit(Some(enc.finish()));
    let gpu_staff = gpu.readback(PROOF_W, PROOF_H);
    let mae_staff = mean_abs_rgb_diff(&cpu_staff.pixels, &gpu_staff);
    assert!(
        mae_staff < 1.5,
        "Credits ScrollingStaffRoll MAE too high: {mae_staff:.3}"
    );
    save_side_by_side_if_requested(
        "sh2_543_credits_staff_roll.png",
        PROOF_W,
        PROOF_H,
        &cpu_staff.pixels,
        &gpu_staff,
    );
}
