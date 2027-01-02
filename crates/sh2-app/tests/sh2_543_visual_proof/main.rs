//! Layer 4 4K offscreen visual proof & 0-upload parity tests for `SH2-543`:
//! Inventory, Paper Map, Save/Load, Game Over, and Credits in both
//! `Authentic4x3Pillarbox` and `ResponsiveWidescreen`.

mod harness;

use harness::{mean_abs_rgb_diff, save_side_by_side_if_requested, HeadlessUiGpu, PROOF_H, PROOF_W};
use sh2_assets::formats::TextureLoader;
use sh2_assets::AssetPathResolver;
use sh2_core::campaign::{CampaignSaveSnapshot, SaveSlotEntry, SaveSlotKind, SAVE_FORMAT_VERSION};
use sh2_core::config::{ActionDifficulty, RiddleDifficulty};
use sh2_core::endings::{GameEnding, LETTER_MSG_E_ENTRIES, TEAM_SILENT_STAFF_SECTIONS};
use sh2_core::events::{ClearData, EventFlags};
use sh2_core::scenario::ScenarioKind;
use sh2_core::InventoryManager;
use sh2_renderer::Ui2dDrawBatch;
use sh2_ui::credits::{
    credits_strip_visible_quads, rasterize_letter_scroll_strip, rasterize_staff_roll_strip,
    CreditsSequencePhase, EndingCreditsSequence,
};
use sh2_ui::gameover::{
    draw_gameover_screen, gameover_gpu_quads, GameOverScreen, GAMEOVER_TEX_PATH,
};
use sh2_ui::inventory::{
    draw_inventory_screen_with_options, inventory_dynamic_gpu_primitives,
    inventory_render_fingerprint_with_options, InventoryFocus, InventoryPlayerSnapshot,
    InventoryScreen,
};
use sh2_ui::map::{
    build_paper_map_gpu_draw_list, draw_paper_map, PaperMapPlayerState, PaperMapTextures,
    PaperMapViewer, CHIZU_CURSOR_TEX_PATH,
};
use sh2_ui::save_load::{
    draw_save_load_foreground_with_options, draw_save_load_screen, save_load_blink_bar_quads,
    SaveLoadConfig, SaveLoadMode, SaveLoadScreen, SAVEBG_TBN2_PATH,
};
use sh2_ui::{AtlasFont, TextRasterizer, UiAspectLayoutMode};

fn load_retail_tex(path: &str, prefer_sh2ee: bool) -> Option<(usize, usize, Vec<u8>)> {
    let resolver = AssetPathResolver::resolve();
    let loader = TextureLoader::new(&resolver.data_dir, resolver.sh2e_dir.as_deref());
    loader
        .load_texture_for_quality(path, prefer_sh2ee, false)
        .ok()
        .map(|t| (t.width, t.height, t.rgba))
}

#[test]
fn sh2_543_visual_proof_inventory_4k_both_modes() {
    let Some(mut gpu) = HeadlessUiGpu::new(PROOF_W, PROOF_H) else {
        return;
    };
    let font = AtlasFont::load_embedded();
    let atlas = load_retail_tex("pic/etc/itemmenu2.tex", true);
    let atlas_ref = atlas.as_ref().map(|(w, h, r)| (r.as_slice(), *w, *h));

    let mut inv = InventoryManager::new();
    for id in [1u8, 2, 4, 6, 18, 19] {
        inv.item_get_now(id);
    }
    let snap = InventoryPlayerSnapshot {
        hp: 40.0,
        max_hp: 100.0,
        equipped_weapon_item_id: Some(6),
        equipped_magazine_rounds: Some(10),
        flashlight_on: true,
        radio_on: true,
        ..Default::default()
    };

    for (mode, fname) in [
        (
            UiAspectLayoutMode::Authentic4x3Pillarbox,
            "sh2_543_inventory_4x3.png",
        ),
        (
            UiAspectLayoutMode::ResponsiveWidescreen,
            "sh2_543_inventory_widescreen.png",
        ),
    ] {
        let mut screen = InventoryScreen::new();
        screen.open(&inv);
        screen.ui_layout_mode = mode;
        screen.focus = InventoryFocus::CommandWindow;
        screen.active_commands = vec![
            sh2_ui::ItemCommand::Use,
            sh2_ui::ItemCommand::Look,
            sh2_ui::ItemCommand::Combine,
        ];
        screen.arrow_fade = 32.0;
        screen.arrow_pulse = 45.0;
        screen.tab_pulse = 0.8;
        screen.command_cursor_y = 0.0;
        screen.command_glow = 40.0;
        screen.health_ecg.pulse_brightness = 0.65;

        let vp = (PROOF_W as usize, PROOF_H as usize);
        let fp0 = inventory_render_fingerprint_with_options(
            &screen, &inv, &snap, atlas_ref, None, vp, false, false,
        );
        // Simulate 10 animated ticks: static fingerprint must remain constant (0 CPU uploads).
        let mut tick_screen = screen.clone();
        for _ in 0..10 {
            tick_screen.arrow_pulse += 6.0;
            tick_screen.tab_pulse = (tick_screen.tab_pulse + 0.1) % 2.0;
            tick_screen.health_ecg.pulse_brightness = 0.55;
            let fp_n = inventory_render_fingerprint_with_options(
                &tick_screen,
                &inv,
                &snap,
                atlas_ref,
                None,
                vp,
                false,
                false,
            );
            assert_eq!(fp0, fp_n, "0-upload invariant broken for Inventory {fname}");
        }

        // CPU reference (full dynamic + static)
        let mut cpu_rast = TextRasterizer::new(PROOF_W as usize, PROOF_H as usize);
        cpu_rast.fill_rect(0, 0, PROOF_W as usize, PROOF_H as usize, [0, 0, 0, 255]);
        draw_inventory_screen_with_options(
            &screen,
            &inv,
            &snap,
            atlas_ref,
            None,
            &font,
            &mut cpu_rast,
            false,
            true,
        );

        // GPU composited: dynamic GPU layers behind static CPU overlay
        let mut static_rast = TextRasterizer::new(PROOF_W as usize, PROOF_H as usize);
        draw_inventory_screen_with_options(
            &screen,
            &inv,
            &snap,
            atlas_ref,
            None,
            &font,
            &mut static_rast,
            false,
            false,
        );
        let (_tex, bg) = gpu.upload_overlay_bind_group(PROOF_W, PROOF_H, &static_rast.pixels);
        let prims = inventory_dynamic_gpu_primitives(&screen, &inv, &snap, vp);
        let raw_q: Vec<_> = prims
            .quads
            .iter()
            .map(|q| (q.rect, q.uv, q.color))
            .collect();
        let raw_t: Vec<_> = prims.tris.iter().map(|t| (t.pos, t.uv, t.color)).collect();

        gpu.ui_2d.begin_frame();
        let mut enc = gpu
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        gpu.draw_solid_quads(
            &mut enc,
            wgpu::LoadOp::Clear(wgpu::Color::BLACK),
            (0.0, 0.0, PROOF_W as f32, PROOF_H as f32),
            (PROOF_W as f32, PROOF_H as f32),
            &raw_q,
            &raw_t,
        );
        gpu.blitter.render_with_bind_group_and_load_op(
            &mut enc,
            &bg,
            &gpu.target_view,
            wgpu::LoadOp::Load,
        );
        gpu.queue.submit(Some(enc.finish()));
        let gpu_rgba = gpu.readback(PROOF_W, PROOF_H);

        let mae = mean_abs_rgb_diff(&cpu_rast.pixels, &gpu_rgba);
        assert!(
            mae < 2.0,
            "Inventory {fname} CPU vs GPU MAE too high: {mae:.3}"
        );
        save_side_by_side_if_requested(fname, PROOF_W, PROOF_H, &cpu_rast.pixels, &gpu_rgba);
    }
}

#[test]
fn sh2_543_visual_proof_paper_map_4k_both_sheets() {
    let Some(mut gpu) = HeadlessUiGpu::new(PROOF_W, PROOF_H) else {
        return;
    };
    let flags = EventFlags::new();
    let cursor = load_retail_tex(CHIZU_CURSOR_TEX_PATH, true);
    let marks = load_retail_tex("pic/map/outmapmark.tex", true);

    for (prefer_sh2ee, fname) in [
        (false, "sh2_543_map_1024_4x3.png"),
        (true, "sh2_543_map_5464_widescreen.png"),
    ] {
        let sheet = load_retail_tex("pic/map/outmap.tex", prefer_sh2ee);
        let Some((sw, sh, ref sheet_rgba)) = sheet else {
            continue;
        };
        let mut viewer = PaperMapViewer::new();
        viewer.is_open = true;
        viewer.current_map_id = 1;
        viewer.selected_map_id = 1;
        viewer.zoom_t = 0.0;
        let player = PaperMapPlayerState {
            room_id: 2,
            pos_ps2: (20.0, -15.0),
            yaw_rad: 0.6,
        };

        let mut cpu_rast = TextRasterizer::new(PROOF_W as usize, PROOF_H as usize);
        draw_paper_map(
            &viewer,
            &flags,
            player,
            PaperMapTextures {
                sheet_rgba: Some((sheet_rgba.as_slice(), sw, sh)),
                mark_atlas_rgba: marks.as_ref().map(|(w, h, r)| (r.as_slice(), *w, *h)),
                cursor_rgba: cursor.as_ref().map(|(w, h, r)| (r.as_slice(), *w, *h)),
            },
            &mut cpu_rast,
        );

        let sheet_gpu = gpu.ui_2d.create_texture(
            &gpu.device,
            &gpu.queue,
            sw as u32,
            sh as u32,
            sheet_rgba,
            None,
        );
        let marks_gpu = marks.as_ref().map(|(w, h, r)| {
            gpu.ui_2d
                .create_texture(&gpu.device, &gpu.queue, *w as u32, *h as u32, r, None)
        });
        let cursor_gpu = cursor.as_ref().map(|(w, h, r)| {
            gpu.ui_2d
                .create_texture(&gpu.device, &gpu.queue, *w as u32, *h as u32, r, None)
        });

        let list = build_paper_map_gpu_draw_list(
            &viewer,
            &flags,
            player,
            Some((sw, sh)),
            marks_gpu.is_some(),
            cursor_gpu.is_some(),
            (PROOF_W as usize, PROOF_H as usize),
        );
        let sheet_q: Vec<_> = list
            .sheet_quad
            .iter()
            .map(|q| (q.rect, q.uv, q.color))
            .collect();
        let mark_q: Vec<_> = list
            .marker_quads
            .iter()
            .map(|q| (q.rect, q.uv, q.color))
            .collect();
        let arrow_q: Vec<_> = list
            .connect_arrow_quads
            .iter()
            .map(|q| (q.rect, q.uv, q.color))
            .collect();
        let player_t: Vec<_> = list
            .player_arrow_tris
            .iter()
            .map(|t| (t.pos, t.uv, t.color))
            .collect();
        let pillar_q: Vec<_> = list
            .pillarbox_quads
            .iter()
            .map(|q| (q.rect, q.uv, q.color))
            .collect();

        let mut batches = vec![Ui2dDrawBatch {
            texture: Some(&sheet_gpu),
            quads: &sheet_q,
            tris: &[],
        }];
        if let Some(ref m) = marks_gpu {
            if !mark_q.is_empty() {
                batches.push(Ui2dDrawBatch {
                    texture: Some(m),
                    quads: &mark_q,
                    tris: &[],
                });
            }
        }
        if let Some(ref c) = cursor_gpu {
            if !arrow_q.is_empty() || !player_t.is_empty() {
                batches.push(Ui2dDrawBatch {
                    texture: Some(c),
                    quads: &arrow_q,
                    tris: &player_t,
                });
            }
        }
        if !pillar_q.is_empty() {
            batches.push(Ui2dDrawBatch {
                texture: None,
                quads: &pillar_q,
                tris: &[],
            });
        }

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
        let gpu_rgba = gpu.readback(PROOF_W, PROOF_H);

        // Bilinear GPU vs nearest CPU sampling on high-res map textures has small subpixel diff.
        let mae = mean_abs_rgb_diff(&cpu_rast.pixels, &gpu_rgba);
        assert!(
            mae < 8.0,
            "Paper Map {fname} CPU vs GPU MAE too high: {mae:.3}"
        );
        save_side_by_side_if_requested(fname, PROOF_W, PROOF_H, &cpu_rast.pixels, &gpu_rgba);
    }
}

#[test]
fn sh2_543_visual_proof_save_load_gameover_credits_4k() {
    let Some(mut gpu) = HeadlessUiGpu::new(PROOF_W, PROOF_H) else {
        return;
    };
    let font = AtlasFont::load_embedded();
    let savebg = load_retail_tex(SAVEBG_TBN2_PATH, true);
    let savebg_ref = savebg.as_ref().map(|(w, h, r)| (r.as_slice(), *w, *h));

    // 1. Save/Load in both layout modes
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
        draw_save_load_screen(&sl, savebg_ref, &font, &mut cpu_rast);

        let mut fg_rast = TextRasterizer::new(PROOF_W as usize, PROOF_H as usize);
        draw_save_load_foreground_with_options(&sl, &font, &mut fg_rast, false);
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

    // 2. Game Over in both layout modes
    if let Some((gw, gh, go_rgba)) = load_retail_tex(GAMEOVER_TEX_PATH, true) {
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
            draw_gameover_screen(&go, Some((&go_rgba, gw, gh)), &font, &mut cpu_rast);

            let quads: Vec<_> =
                gameover_gpu_quads(&go, (gw, gh), (PROOF_W as usize, PROOF_H as usize))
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

    // 3. Credits MaryLetterScroll & ScrollingStaffRoll GPU UV-scrolled strip tiles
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
    seq.render(&mut cpu_letter, &font);

    let strip = rasterize_letter_scroll_strip(
        PROOF_W as usize,
        PROOF_H as usize,
        &font,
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
    seq.render(&mut cpu_staff, &font);

    let s_strip = rasterize_staff_roll_strip(
        PROOF_W as usize,
        PROOF_H as usize,
        &font,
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
