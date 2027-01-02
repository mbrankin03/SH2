//! 4K offscreen CPU-vs-GPU visual proof tests for Inventory (`Item/otn_itemmain.c`) and
//! Paper Map (`Event/chizu.c`) (`SH2-543`).

use crate::harness::{
    load_retail_tex, mean_abs_rgb_diff, save_side_by_side_if_requested, HeadlessUiGpu, PROOF_H,
    PROOF_W,
};
use sh2_core::events::EventFlags;
use sh2_core::InventoryManager;
use sh2_renderer::Ui2dDrawBatch;
use sh2_ui::inventory::{
    draw_inventory_screen_with_options, inventory_dynamic_gpu_primitives,
    inventory_render_fingerprint_with_options, InventoryFocus, InventoryPlayerSnapshot,
    InventoryScreen,
};
use sh2_ui::map::{
    build_paper_map_gpu_draw_list, draw_paper_map, PaperMapPlayerState, PaperMapTextures,
    PaperMapViewer, CHIZU_CURSOR_TEX_PATH,
};
use sh2_ui::{AtlasFont, TextRasterizer, UiAspectLayoutMode};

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

        let mae = mean_abs_rgb_diff(&cpu_rast.pixels, &gpu_rgba);
        assert!(
            mae < 8.0,
            "Paper Map {fname} CPU vs GPU MAE too high: {mae:.3}"
        );
        save_side_by_side_if_requested(fname, PROOF_W, PROOF_H, &cpu_rast.pixels, &gpu_rgba);
    }
}
