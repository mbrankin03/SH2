//! Anchor-aware UI aspect layout invariants, render-vs-hit-test parity, and CPU offscreen
//! multi-aspect PNG preview generator (`SH2-512`).

use std::path::Path;

use sh2_core::campaign::{CampaignSaveSnapshot, SaveSlotEntry, SaveSlotKind, SAVE_FORMAT_VERSION};
use sh2_core::config::{ActionDifficulty, AppConfig, EnhancedPreset, RiddleDifficulty};
use sh2_core::endings::{GameEnding, PlayingInfo, RankingRuleset};
use sh2_core::events::ClearData;
use sh2_core::scenario::ScenarioKind;
use sh2_core::InventoryManager;
use sh2_ui::inventory::{
    corner_button_anchor, draw_inventory_screen, fullscreen_examine_backdrop_viewport,
    ps2_ui_canvas_rect, ps2_ui_canvas_rect_with_mode, CornerButton, HealthEcgState, InventoryFocus,
    InventoryPlayerSnapshot, InventoryScreen, RedCrossIconState,
};
use sh2_ui::layout::{UiAnchor, UiAspectLayoutMode, UiViewport};
use sh2_ui::loading::{LoadingScreen, LoadingScreenMode};
use sh2_ui::map::MapCanvasClipper;
use sh2_ui::menu::{test_rooms, TitlePhase, TitleStateMachine};
use sh2_ui::pause::{draw_pause_screen, pause_ui_viewport, PauseMenu, PauseMenuOption};
use sh2_ui::puzzle_hud::CutawayCursorRect;
use sh2_ui::results::{draw_results_screen, ResultsScreen};
use sh2_ui::save_load::{
    draw_save_load_screen, McCanvas, SaveLoadConfig, SaveLoadMode, SaveLoadScreen,
};
use sh2_ui::subtitle::compute_ps2_subtitle_layout_with_mode;
use sh2_ui::{AtlasFont, TextRasterizer};

const ASPECTS: &[(f32, f32)] = &[
    (640.0, 480.0),   // 4:3
    (1280.0, 720.0),  // 16:9
    (3440.0, 1440.0), // 21:9
    (5120.0, 1440.0), // 32:9
];

#[test]
fn authentic_4x3_identity_and_uncropped_cutaways_across_all_helpers() {
    for &(vw, vh) in ASPECTS {
        let auth = UiAspectLayoutMode::Authentic4x3Pillarbox;
        let resp = UiAspectLayoutMode::ResponsiveWidescreen;

        let legacy_rect = ps2_ui_canvas_rect(vw, vh);
        assert_eq!(ps2_ui_canvas_rect_with_mode(vw, vh, auth), legacy_rect);
        assert_eq!(ps2_ui_canvas_rect_with_mode(vw, vh, resp), legacy_rect);

        // `McCanvas` matches exact `4:3` core geometry.
        let mc_auth = McCanvas::from_viewport_f32_with_mode(vw, vh, auth);
        let mc_legacy = McCanvas::from_viewport_f32(vw, vh);
        assert_eq!(mc_auth, mc_legacy);

        // `IsScaled == false` cutaway stills, map sheets, and examine backdrops stay uncropped `4:3`.
        let cut_auth = CutawayCursorRect::for_viewport_with_mode(vw as usize, vh as usize, auth);
        let cut_resp = CutawayCursorRect::for_viewport_with_mode(vw as usize, vh as usize, resp);
        assert_eq!(cut_auth, cut_resp);
        assert!((cut_resp.draw_width - legacy_rect.2).abs() < 1e-3);

        let map_auth = MapCanvasClipper::new_with_mode(vw, vh, auth);
        let map_resp = MapCanvasClipper::new_with_mode(vw, vh, resp);
        assert_eq!(map_auth.layout.canvas_left, map_resp.layout.canvas_left);
        assert_eq!(map_auth.layout.canvas_right, map_resp.layout.canvas_right);

        let ex_vp = fullscreen_examine_backdrop_viewport(legacy_rect, 512, 384);
        assert!((ex_vp.2 / ex_vp.3 - (4.0 / 3.0)).abs() < 1e-3);

        // Subtitles preserve unstretched `1.25` horizontal aspect ratio on every monitor.
        let sub_resp = compute_ps2_subtitle_layout_with_mode(vw as usize, vh as usize, 2, resp);
        assert!((sub_resp.x_scale - 1.25).abs() < 1e-4);
    }
}

#[test]
fn render_and_hit_test_stay_locked_across_16x9_21x9_and_32x9() {
    for &(vw, vh) in ASPECTS {
        for mode in [
            UiAspectLayoutMode::Authentic4x3Pillarbox,
            UiAspectLayoutMode::ResponsiveWidescreen,
        ] {
            // 1. Inventory bottom buttons & Status snapshot box share the exact same `UiViewport`.
            let vp = UiViewport::ps2_512x480(vw, vh, mode);
            let mut inv = InventoryManager::new();
            for id in [1u8, 2, 18, 19] {
                inv.item_get_now(id);
            }
            let mut inv_screen = InventoryScreen::new();
            inv_screen.ui_layout_mode = mode;
            inv_screen.open(&inv);
            inv_screen.screen_fade_alpha = 0.0;
            let snap = InventoryPlayerSnapshot {
                hp: 85.0,
                max_hp: 100.0,
                has_any_memo: true,
                ..InventoryPlayerSnapshot::default()
            };

            let (sx, sy, sw, sh) = HealthEcgState::snapshot_viewport_rect_with_mode(vw, vh, mode);
            assert!((sx - vp.anchor_x(UiAnchor::Left, 26.0)).abs() < 1e-3);
            assert!((sw - vp.w(140.0)).abs() < 1e-3);
            assert!((sh - vp.h(105.0)).abs() < 1e-3);
            assert!(sx >= 0.0 && sx + sw <= vw + 1e-3 && sy >= 0.0 && sy + sh <= vh + 1e-3);

            for btn in CornerButton::ALL {
                let (x0, y0, x1, y1) = btn.hitbox_512x448();
                let anchor = corner_button_anchor(btn);
                let mx = vp.anchor_x(anchor, (x0 + x1) * 0.5);
                let my = vp.y((y0 + y1) * 0.5);
                inv_screen.focus = InventoryFocus::Carousel;
                inv_screen.handle_mouse_move(mx, my, vw, vh);
                assert_eq!(
                    inv_screen.focus,
                    InventoryFocus::Corner(btn),
                    "{vw}x{vh} {mode:?} {btn:?}"
                );
            }

            // Command window row 1 hit-test uses Right anchor matching `draw_look_command`.
            inv_screen.focus = InventoryFocus::CommandWindow;
            inv_screen.active_commands = vec![
                sh2_ui::inventory::ItemCommand::Use,
                sh2_ui::inventory::ItemCommand::Look,
            ];
            inv_screen.command_index = 0;
            let cmd_mx = vp.anchor_x(UiAnchor::Right, 400.0);
            let cmd_my = vp.y(100.0);
            inv_screen.handle_mouse_move(cmd_mx, cmd_my, vw, vh);
            assert_eq!(inv_screen.command_index, 1, "{vw}x{vh} {mode:?}");

            // 2. Pause menu row 2 hit-test matches `pause_ui_viewport`.
            let mut pause = PauseMenu::new();
            pause.ui_layout_mode = mode;
            pause.open(true, "Observation Deck", 10.0);
            let pvp = pause_ui_viewport(vw, vh, mode);
            let pmx = pvp.x(256.0);
            let pmy = pvp.y(230.0 + 2.0 * 30.0 + 10.0);
            assert!(pause.handle_mouse_move(pmx, pmy, vw, vh));
            assert_eq!(pause.selected_index, PauseMenuOption::Load as usize);

            // 3. Test rooms hit-test matches `UiViewport::vga_640x480`.
            let tvp = UiViewport::vga_640x480(vw, vh, mode);
            let r5 = test_rooms::test_rooms_row_rect(5).expect("row 5");
            let (rcx, rcy) = r5.center();
            assert_eq!(
                test_rooms::hit_test_test_rooms_with_mode(tvp.x(rcx), tvp.y(rcy), vw, vh, mode,),
                Some(test_rooms::TestRoomsHitTarget::Row(5))
            );
            let _ = inv;
            let _ = snap;
        }
    }
}

#[test]
fn preset_coercion_locks_ps2_and_sh2ee_to_authentic_4x3() {
    let mut cfg = AppConfig::default();
    cfg.apply_enhanced_preset(EnhancedPreset::Ps2Authentic);
    assert_eq!(
        cfg.effective_ui_aspect_layout_mode(),
        UiAspectLayoutMode::Authentic4x3Pillarbox
    );

    cfg.apply_enhanced_preset(EnhancedPreset::Sh2ee);
    assert_eq!(
        cfg.effective_ui_aspect_layout_mode(),
        UiAspectLayoutMode::Authentic4x3Pillarbox
    );

    cfg.video.ui_aspect_layout_mode = UiAspectLayoutMode::ResponsiveWidescreen;
    assert_eq!(
        cfg.effective_ui_aspect_layout_mode(),
        UiAspectLayoutMode::ResponsiveWidescreen
    );
}

#[test]
fn cross_anchor_focus_transition_stays_attached_without_teleport() {
    use sh2_ui::inventory::widgets::{draw_look_zanzo_transition, Ps2Canvas};

    let mut inv = InventoryManager::new();
    inv.item_get_now(1);
    let snap = InventoryPlayerSnapshot::default();
    let dt_30hz = 1.0 / 30.0;

    for (vw, vh) in [(3440usize, 1440usize), (5120usize, 1440usize)] {
        // Authentic 4:3 collapses all continuous anchor factors to zero offset.
        let auth_vp = UiViewport::ps2_512x480(
            vw as f32,
            vh as f32,
            UiAspectLayoutMode::Authentic4x3Pillarbox,
        );
        for t in [-1.0f32, -0.5, 0.0, 0.5, 1.0] {
            assert_eq!(auth_vp.anchor_dx_factor(t), 0.0);
        }

        // ResponsiveWidescreen: Carousel (Center, 0.0) -> Option (Left, -1.0).
        let mut screen = InventoryScreen::new();
        screen.ui_layout_mode = UiAspectLayoutMode::ResponsiveWidescreen;
        screen.open(&inv);
        screen.focus = InventoryFocus::Corner(CornerButton::Option);
        screen.tick(dt_30hz, &snap);
        assert_eq!(screen.prev_focus_anchor_t, 0.0);
        assert!(
            screen.focus_anchor_t < 0.0 && screen.focus_anchor_t > -0.6,
            "first tick should ease smoothly from Center toward Left, got {}",
            screen.focus_anchor_t
        );
        assert!(!screen.is_focus_rect_settled());

        // `look_zanzo` trail originates at the Center carousel rect, not teleported to Left.
        let c = Ps2Canvas::from_viewport_with_mode(vw, vh, screen.ui_layout_mode);
        let mut trail_rast = TextRasterizer::new(vw, vh);
        draw_look_zanzo_transition(
            &mut trail_rast,
            c,
            screen.prev_focus_anchor_t,
            screen.prev_focus_rect,
            screen.focus_anchor_t,
            screen.focus_rect,
        );
        let origin_x = c.layout.anchor_x(UiAnchor::Center, 201.0).round() as usize;
        let origin_y = c.y(159.0).round() as usize;
        let has_origin_pixel = (origin_y..origin_y + 16).any(|y| {
            (origin_x.saturating_sub(24)..origin_x + 24).any(|x| {
                let off = (y * vw + x) * 4;
                trail_rast.pixels[off + 3] > 0
            })
        });
        assert!(
            has_origin_pixel,
            "{vw}x{vh}: trail must touch origin Carousel anchor"
        );

        for _ in 0..20 {
            screen.tick(dt_30hz, &snap);
        }
        assert!(screen.is_focus_rect_settled());
        assert!((screen.focus_anchor_t - (-1.0)).abs() < 1e-4);

        // Option (Left, -1.0) -> Map (Right, +1.0): verify monotonic glide with zero teleport.
        screen.focus = InventoryFocus::Corner(CornerButton::Map);
        let mut prev_screen_x = c
            .layout
            .anchor_x_factor(screen.focus_anchor_t, screen.focus_rect[0]);
        for step in 0..20 {
            screen.tick(dt_30hz, &snap);
            if step == 0 {
                assert_eq!(screen.prev_focus_anchor_t, -1.0);
                // First tick must keep `prev` pinned at Left Option widget (`x = 16`).
                let prev_px = c
                    .layout
                    .anchor_x_factor(screen.prev_focus_anchor_t, screen.prev_focus_rect[0]);
                let opt_px = c.layout.anchor_x(UiAnchor::Left, 16.0);
                assert!((prev_px - opt_px).abs() < 1e-2);
            }
            let cur_screen_x = c
                .layout
                .anchor_x_factor(screen.focus_anchor_t, screen.focus_rect[0]);
            assert!(
                cur_screen_x >= prev_screen_x - 1e-3,
                "Option -> Map reticle moved backward at step {step}: {prev_screen_x} -> {cur_screen_x}"
            );
            prev_screen_x = cur_screen_x;
        }
        assert!(screen.is_focus_rect_settled());
        assert!((screen.focus_anchor_t - 1.0).abs() < 1e-4);
        let map_px = c.layout.anchor_x(UiAnchor::Right, 336.0);
        assert!((prev_screen_x - map_px).abs() < 1.0);
    }
}

fn sample_slot(file_index: usize) -> SaveSlotEntry {
    SaveSlotEntry {
        card_index: 0,
        file_index,
        kind: SaveSlotKind::Manual,
        is_corrupted: false,
        snapshot: CampaignSaveSnapshot {
            scenario: ScenarioKind::LetterFromSilentHeaven,
            stage_id: 2,
            room_id: "ob01".to_string(),
            player_position: [0.0, 0.0, 0.0],
            player_yaw: 0.0,
            action_difficulty: ActionDifficulty::Normal,
            riddle_difficulty: RiddleDifficulty::Normal,
            play_time_secs: 742.0,
            save_count: 1,
            save_version: SAVE_FORMAT_VERSION,
            save_point_name_id: 1,
            secondary_timer_secs: 0.0,
            player_hp: 85.0,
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
    }
}

fn save_png(dir: &Path, name: &str, rast: &TextRasterizer) {
    let img =
        image::RgbaImage::from_raw(rast.width as u32, rast.height as u32, rast.pixels.clone())
            .expect("valid RGBA image");
    img.save(dir.join(name)).expect("save UI preview PNG");
}

#[test]
#[ignore = "generates CPU offscreen UI PNG previews into SH2_512_PREVIEW_DIR"]
fn generate_sh2_512_ui_previews() {
    let out_dir = std::env::var("SH2_512_PREVIEW_DIR")
        .unwrap_or_else(|_| "reports/sh2_512_ui_previews".to_string());
    let dir = Path::new(&out_dir);
    std::fs::create_dir_all(dir).expect("create preview dir");
    let font = AtlasFont::load_embedded();

    let inv_cases = [
        (
            "inventory_4x3_640x480_authentic.png",
            640,
            480,
            UiAspectLayoutMode::Authentic4x3Pillarbox,
        ),
        (
            "inventory_16x9_1280x720_authentic.png",
            1280,
            720,
            UiAspectLayoutMode::Authentic4x3Pillarbox,
        ),
        (
            "inventory_16x9_1280x720_responsive.png",
            1280,
            720,
            UiAspectLayoutMode::ResponsiveWidescreen,
        ),
        (
            "inventory_21x9_3440x1440_responsive.png",
            3440,
            1440,
            UiAspectLayoutMode::ResponsiveWidescreen,
        ),
        (
            "inventory_32x9_5120x1440_responsive.png",
            5120,
            1440,
            UiAspectLayoutMode::ResponsiveWidescreen,
        ),
    ];

    for (name, w, h, mode) in inv_cases {
        let mut rast = TextRasterizer::new(w, h);
        rast.fill_rect(0, 0, w, h, [16, 18, 22, 255]);
        let mut inv = InventoryManager::new();
        for id in [1u8, 1, 1, 2, 4, 18, 19] {
            inv.item_get_now(id);
        }
        let mut screen = InventoryScreen::new();
        screen.ui_layout_mode = mode;
        screen.open(&inv);
        screen.screen_fade_alpha = 0.0;
        let snap = InventoryPlayerSnapshot {
            hp: 75.0,
            max_hp: 100.0,
            equipped_weapon_item_id: Some(4),
            has_any_memo: true,
            flashlight_on: true,
            radio_on: true,
            ..InventoryPlayerSnapshot::default()
        };
        if mode == UiAspectLayoutMode::Authentic4x3Pillarbox && w * 3 > h * 4 {
            // Mirror `sh2-app`'s exact pipeline: render onto a dedicated 4:3 `inventory_rasterizer`
            // and composite centered inside `ps2_ui_canvas_rect`.
            let (ox, oy, cw, ch) = ps2_ui_canvas_rect(w as f32, h as f32);
            let (ox, oy, cw, ch) = (
                ox.round() as usize,
                oy.round() as usize,
                cw.round() as usize,
                ch.round() as usize,
            );
            let mut inner = TextRasterizer::new(cw, ch);
            inner.fill_rect(0, 0, cw, ch, [16, 18, 22, 255]);
            let (sx, sy, sw, sh) =
                HealthEcgState::snapshot_viewport_rect_with_mode(cw as f32, ch as f32, mode);
            inner.fill_rect(
                sx.round() as usize,
                sy.round() as usize,
                sw.round() as usize,
                sh.round() as usize,
                [68, 76, 82, 255],
            );
            draw_inventory_screen(&screen, &inv, &snap, None, None, &font, &mut inner);
            // Draw black pillarboxes matching `sh2-app` 4:3 presentation.
            rast.fill_rect(0, 0, w, h, [0, 0, 0, 255]);
            for row in 0..ch.min(h.saturating_sub(oy)) {
                let src_off = row * cw * 4;
                let dst_off = ((oy + row) * w + ox) * 4;
                let copy_len = cw.min(w.saturating_sub(ox)) * 4;
                rast.pixels[dst_off..dst_off + copy_len]
                    .copy_from_slice(&inner.pixels[src_off..src_off + copy_len]);
            }
        } else {
            let (sx, sy, sw, sh) =
                HealthEcgState::snapshot_viewport_rect_with_mode(w as f32, h as f32, mode);
            rast.fill_rect(
                sx.round() as usize,
                sy.round() as usize,
                sw.round() as usize,
                sh.round() as usize,
                [68, 76, 82, 255],
            );
            draw_inventory_screen(&screen, &inv, &snap, None, None, &font, &mut rast);
        }
        save_png(dir, name, &rast);
    }

    for (name, w, h) in [
        ("pause_16x9_1280x720_responsive.png", 1280, 720),
        ("pause_32x9_5120x1440_responsive.png", 5120, 1440),
    ] {
        let mut rast = TextRasterizer::new(w, h);
        rast.fill_rect(0, 0, w, h, [28, 34, 40, 255]);
        let mut pause = PauseMenu::new();
        pause.ui_layout_mode = UiAspectLayoutMode::ResponsiveWidescreen;
        pause.open(true, "Observation Deck", 321.0);
        draw_pause_screen(&pause, &font, &mut rast);
        save_png(dir, name, &rast);
    }

    let mut sl_rast = TextRasterizer::new(3440, 1440);
    let mut sl = SaveLoadScreen::new(
        SaveLoadMode::Load,
        ScenarioKind::LetterFromSilentHeaven,
        SaveLoadConfig::default(),
    );
    sl.ui_layout_mode = UiAspectLayoutMode::ResponsiveWidescreen;
    sl.set_slots(vec![sample_slot(0), sample_slot(1)]);
    draw_save_load_screen(&sl, None, &font, &mut sl_rast);
    save_png(dir, "save_load_21x9_3440x1440_responsive.png", &sl_rast);

    let mut res_rast = TextRasterizer::new(3440, 1440);
    let info = PlayingInfo::default();
    let mut res = ResultsScreen::from_playing_info_with_ending(
        &info,
        GameEnding::Leave,
        ActionDifficulty::Normal,
        RiddleDifficulty::Normal,
        RankingRuleset::PcDirectorCut,
    );
    res.ui_layout_mode = UiAspectLayoutMode::ResponsiveWidescreen;
    draw_results_screen(&res, &font, &mut res_rast);
    save_png(dir, "results_21x9_3440x1440_responsive.png", &res_rast);

    let mut load_rast = TextRasterizer::new(5120, 1440);
    let mut ls = LoadingScreen::new_with_seed("Observation Deck", 2.0, false, 0)
        .with_mode(LoadingScreenMode::RetailPcFootsteps);
    ls.ui_layout_mode = UiAspectLayoutMode::ResponsiveWidescreen;
    ls.tick(0.8);
    ls.render(&font, &mut load_rast);
    save_png(dir, "loading_32x9_5120x1440_responsive.png", &load_rast);

    let mut rc_rast = TextRasterizer::new(5120, 1440);
    rc_rast.fill_rect(0, 0, 5120, 1440, [18, 22, 26, 255]);
    let mut rc = RedCrossIconState::new();
    rc.tick(0.1, 20.0, 100.0);
    rc.draw_with_mode(None, UiAspectLayoutMode::ResponsiveWidescreen, &mut rc_rast);
    save_png(dir, "red_cross_32x9_5120x1440_responsive.png", &rc_rast);

    // Also render Title screen baseline preview for completeness
    let mut t_rast = TextRasterizer::new(1280, 720);
    t_rast.fill_rect(0, 0, 1280, 720, [12, 14, 18, 255]);
    let mut sm = TitleStateMachine::new();
    sm.ui_layout_mode = UiAspectLayoutMode::ResponsiveWidescreen;
    sm.show_phase_immediately(TitlePhase::MainMenu);
    sh2_ui::draw_title_screen(&sm, None, &font, &mut t_rast);
    save_png(dir, "title_16x9_1280x720_responsive.png", &t_rast);
}
