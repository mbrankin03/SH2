use super::overlays::compute_inline_examine_atlas_rect;
use super::*;
use crate::inventory::atlas::item_icon_rect;

#[test]
fn test_draw_inventory_and_examine_overlay_opaque_black() {
    let mut inv = InventoryManager::new();
    for id in [1u8, 2, 4, 18, 19, 20, 21] {
        inv.item_get_now(id);
    }
    let mut screen = InventoryScreen::new();
    screen.open(&inv);
    screen.screen_fade_alpha = 0.0;
    let snap = InventoryPlayerSnapshot::default();
    let font = AtlasFont::shared(None);

    let mut rast = TextRasterizer::new(1280, 960);
    draw_inventory_screen(&screen, &inv, &snap, None, None, font, &mut rast);
    // Top-left Status snapshot area receives retail `sh2pc.exe` (`160/255` base dim + `0x1680FF80`
    // green health tint) at 100% HP with straight-alpha compositing (`G > R == B`, `alpha > 0`).
    let status_px = &rast.pixels[(200 * 1280 + 160) * 4..][..4];
    assert!(status_px[3] > 0 && status_px[3] < 255);
    assert!(status_px[1] > status_px[0] && status_px[0] == status_px[2]);

    if let Ok(out_path) = std::env::var("SH2_PREVIEW_OUT") {
        let _ = image::save_buffer(&out_path, &rast.pixels, 1280, 960, image::ColorType::Rgba8);
    }

    // Fullscreen Examine overlay (`Letter from Mary`) must fill opaque black with zero bleed-through
    screen.focus = InventoryFocus::ExamineOverlay;
    screen.examine_phase = ExaminePhase::FullscreenReading;
    rast.clear();
    draw_inventory_screen(&screen, &inv, &snap, None, None, font, &mut rast);
    assert_eq!(rast.pixels[3], 255);
}

#[test]
fn test_draw_inventory_all_parity_modes() {
    let mut inv = InventoryManager::new();
    for id in [1u8, 4, 18, 19, 24] {
        inv.item_get_now(id);
    }
    let mut screen = InventoryScreen::new();
    screen.open(&inv);
    screen.screen_fade_alpha = 0.0;
    let snap = InventoryPlayerSnapshot {
        hp: 35.0,
        max_hp: 100.0,
        equipped_weapon_item_id: Some(4),
        equipped_magazine_rounds: Some(10),
        flashlight_on: true,
        radio_on: true,
        radio_volume: 10,
        has_any_memo: true,
        ..Default::default()
    };
    let font = AtlasFont::shared(None);
    let mut rast = TextRasterizer::new(512, 480);

    // 1. CommandWindow: green-teal `look_command` glow + active `Command` bar pulse
    screen.focus = InventoryFocus::CommandWindow;
    screen.active_commands = screen.commands_for_item(24, &inv, &snap);
    screen.command_index = 1;
    for _ in 0..10 {
        screen.tick(1.0 / 30.0, &snap);
    }
    screen.tab_pulse = 1.0; // Peak active pulse -> bright white-cyan on Command bar
    draw_inventory_screen(&screen, &inv, &snap, None, None, font, &mut rast);
    // Status bar (col 0, x=26..166, y=35+16=51 in 512x480) must remain inactive cyan-blue [0, 60, 180]
    let status_bar_px = &rast.pixels[(51 * 512 + 40) * 4..][..3];
    assert_eq!(status_bar_px, &[0, 60, 180]);
    // Command bar (col 2, x=346..486, y=35+16=51) must pulse bright white-cyan [240, 240, 240]
    let cmd_bar_px = &rast.pixels[(51 * 512 + 355) * 4..][..3];
    assert_eq!(cmd_bar_px, &[240, 240, 240]);
    // Green-teal `look_command` bar spans full column (check x = 470, y = 98+16 = 114)
    let cmd_glow_px = &rast.pixels[(114 * 512 + 470) * 4..][..3];
    assert!(
        cmd_glow_px[1] > cmd_glow_px[2] && cmd_glow_px[0] == 0,
        "expected green-teal glow at x=470, got {cmd_glow_px:?}"
    );

    // 2. RadioVolume: 16-bar green meter (y = 114+16 = 130)
    screen.focus = InventoryFocus::RadioVolume;
    rast.clear();
    draw_inventory_screen(&screen, &inv, &snap, None, None, font, &mut rast);
    assert_eq!(&rast.pixels[(130 * 512 + 362) * 4..][..3], &[0, 0xb0, 0]);
    assert_eq!(
        &rast.pixels[(130 * 512 + (361 + 15 * 7 + 1)) * 4..][..3],
        &[0, 0x30, 0]
    );

    // 3. CombineTarget: 3 green-tinted combine preview slots (y = 290+16 = 306)
    screen.focus = InventoryFocus::CombineTarget;
    screen.combine_first_item_id = Some(24);
    for _ in 0..15 {
        screen.tick(1.0 / 30.0, &snap);
    }
    rast.clear();
    draw_inventory_screen(&screen, &inv, &snap, None, None, font, &mut rast);
    let combine_px = &rast.pixels[(306 * 512 + 370) * 4..][..4];
    assert_eq!(combine_px[3], 160);
    assert!(combine_px[1] > combine_px[0]);

    // 4. Optional Layer 4 visual snapshots for SH2-152 (CommandWindow + Letter Examine)
    if let Ok(out_dir) = std::env::var("SH2_INV_BEAT4_DIR") {
        let _ = std::fs::create_dir_all(&out_dir);
        let mut inv_mary = InventoryManager::new();
        inv_mary.item_get_now(20); // Photo of Mary
        inv_mary.item_get_now(21); // Letter from Mary
        let mut scr = InventoryScreen::new();
        scr.open(&inv_mary);
        let snap_mary = InventoryPlayerSnapshot::default();
        let mut big = TextRasterizer::new(1024, 768);

        // CommandWindow focused on Photo of Mary (matches inv_02.png)
        scr.focus = InventoryFocus::CommandWindow;
        scr.active_commands = scr.commands_for_item(20, &inv_mary, &snap_mary);
        scr.command_index = 0;
        for _ in 0..10 {
            scr.tick(1.0 / 30.0, &snap_mary);
        }
        big.fill_rect(0, 0, 1024, 768, [0, 0, 0, 255]);
        draw_inventory_screen(&scr, &inv_mary, &snap_mary, None, None, font, &mut big);
        let _ = image::save_buffer(
            format!("{out_dir}/inv_cmd_window.png"),
            &big.pixels,
            1024,
            768,
            image::ColorType::Rgba8,
        );

        // ExamineOverlay on Letter from Mary (Phase 1 reading, periwinkle-blue centered over letter)
        scr.selected_index = 1;
        scr.focus = InventoryFocus::ExamineOverlay;
        scr.examine_phase = ExaminePhase::FullscreenReading;
        scr.examine_rgb = 69.0;
        scr.examine_page = 0;
        big.clear();
        draw_inventory_screen(&scr, &inv_mary, &snap_mary, None, None, font, &mut big);
        let _ = image::save_buffer(
            format!("{out_dir}/inv_letter_examine.png"),
            &big.pixels,
            1024,
            768,
            image::ColorType::Rgba8,
        );

        // Ammo counter parity snapshot: Handgun equipped (10) + Handgun bullets selected (50)
        let mut inv_ammo = InventoryManager::new();
        inv_ammo.give_raw(4, 1);
        inv_ammo.give_raw(5, 50);
        let mut scr_ammo = InventoryScreen::new();
        scr_ammo.open(&inv_ammo);
        scr_ammo.screen_fade_alpha = 0.0;
        scr_ammo.selected_index = 1; // Handgun bullets (50)
        let snap_ammo = InventoryPlayerSnapshot {
            equipped_weapon_item_id: Some(4),
            equipped_magazine_rounds: Some(10),
            equipped_magazine_capacity: Some(10),
            equipped_reserve_ammo: Some(50),
            ..Default::default()
        };
        big.fill_rect(0, 0, 1024, 768, [0, 0, 0, 255]);
        draw_inventory_screen(&scr_ammo, &inv_ammo, &snap_ammo, None, None, font, &mut big);
        let _ = image::save_buffer(
            format!("{out_dir}/inv_ammo_counter.png"),
            &big.pixels,
            1024,
            768,
            image::ColorType::Rgba8,
        );
    }
}

#[test]
fn test_sh2_236_inline_examine_atlas_aspect_and_consumable_use_only() {
    // 1. Consumables (`1..=3`) expose `Use` only per `SLUS_202.28` `command_main` `0x001cf9e0`
    // `case 2` & `sh2pc.exe` `FUN_0046a110` `0x0046a110` `case 2`.
    let mut inv = InventoryManager::new();
    inv.give_raw(1, 2); // Health drink(s)
    inv.give_raw(2, 1); // First-aid kit(s)
    inv.give_raw(3, 1); // Ampoule(s)
    let snap = InventoryPlayerSnapshot::default();
    let screen = InventoryScreen::new();
    for id in [1u8, 2, 3] {
        assert_eq!(
            screen.commands_for_item(id, &inv, &snap),
            vec![crate::inventory::ItemCommand::Use],
            "consumable item {id} must expose Use only (1:1 PS2/PC parity)"
        );
    }

    // 2. `compute_inline_examine_atlas_rect` preserves native physical aspect ratio on 4:3
    // (`Ps2Canvas::from_viewport(1024, 768)`) so tall sprites like Health Drink (`59x128`,
    // `0.461:1`) are never stretched to the `200x200` PS2-space popup (`~1.25:1` on 4:3).
    let c = Ps2Canvas::from_viewport(1024, 768);
    let drink_rect = item_icon_rect(1).expect("Health drink atlas rect");
    let x0 = c.xi(156.0);
    let y0 = c.yi(74.0);
    let w = c.xi(356.0) - x0;
    let h = c.yi(274.0) - y0;
    let (dx0, dy0, dx1, dy1) =
        compute_inline_examine_atlas_rect(x0, y0, w, h, drink_rect.aspect(), c);
    let draw_w = dx1 - dx0;
    let draw_h = dy1 - dy0;
    // On a 1024x768 (4:3) canvas, texture pixels are square, so `draw_w / draw_h == aspect`.
    assert!(
        ((draw_w / draw_h) - drink_rect.aspect()).abs() < 0.01,
        "expected aspect {:.3}, got {:.3} (draw_w={draw_w}, draw_h={draw_h})",
        drink_rect.aspect(),
        draw_w / draw_h
    );
    assert!(dx0 > x0 as f32 && dx1 < (x0 + w) as f32);

    // 3. Optional Layer 4 PNG visual proof when `SH2_PREVIEW_OUT` is set.
    if let Ok(out_dir) = std::env::var("SH2_PREVIEW_OUT") {
        let _ = std::fs::create_dir_all(&out_dir);
        let font = AtlasFont::shared(None);
        let resolver = sh2_assets::AssetPathResolver::resolve();
        let loader =
            sh2_assets::TextureLoader::new(&resolver.data_dir, resolver.sh2e_dir.as_deref());
        let atlas = loader
            .load_texture("pic/etc/itemmenu2.tex")
            .ok()
            .map(|t| (t.rgba, t.width, t.height));
        let atlas_ref = atlas.as_ref().map(|(r, w, h)| (r.as_slice(), *w, *h));

        // (a) Health Drink command window (`Use` only) at 97/100 HP
        let mut scr = InventoryScreen::new();
        scr.open(&inv);
        scr.screen_fade_alpha = 0.0;
        scr.focus = InventoryFocus::CommandWindow;
        scr.active_commands = scr.commands_for_item(1, &inv, &snap);
        let snap_97 = InventoryPlayerSnapshot {
            hp: 97.0,
            max_hp: 100.0,
            ..Default::default()
        };
        let mut big = TextRasterizer::new(1024, 768);
        big.fill_rect(0, 0, 1024, 768, [0, 0, 0, 255]);
        draw_inventory_screen(&scr, &inv, &snap_97, atlas_ref, None, font, &mut big);
        let _ = image::save_buffer(
            format!("{out_dir}/sh2_236_health_drink_use_only.png"),
            &big.pixels,
            1024,
            768,
            image::ColorType::Rgba8,
        );

        // (b) Inline Examine popup with non-square atlas fallback (`itemmenu2.tex` Health Drink)
        scr.focus = InventoryFocus::ExamineOverlay;
        scr.examine_phase = ExaminePhase::InlinePopup;
        scr.examine_popup_rect = [156.0, 74.0, 356.0, 274.0];
        big.fill_rect(0, 0, 1024, 768, [0, 0, 0, 255]);
        draw_inventory_screen(&scr, &inv, &snap, atlas_ref, None, font, &mut big);
        let _ = image::save_buffer(
            format!("{out_dir}/sh2_236_inline_examine_aspect_fixed.png"),
            &big.pixels,
            1024,
            768,
            image::ColorType::Rgba8,
        );
    }
}

#[test]
fn sh2_405_fullscreen_examine_fingerprint_ignores_hidden_background_timers() {
    let mut inv = InventoryManager::new();
    inv.give_raw(144, 1); // Letter from Mary (`ITEM_LETTER_FROM_MARY`)
    let snap = InventoryPlayerSnapshot::default();
    let mut scr = InventoryScreen::new();
    scr.open(&inv);
    scr.screen_fade_alpha = 0.0;
    scr.focus = InventoryFocus::ExamineOverlay;
    scr.examine_phase = ExaminePhase::FullscreenInspect;
    scr.examine_rgb = 128.0;
    assert!(scr.is_fullscreen_examine());

    let tex_rgba = vec![255u8; 4 * 4 * 4];
    let examine_tex = Some((tex_rgba.as_slice(), 4, 4));
    let fp_before =
        inventory_render_fingerprint(&scr, &inv, &snap, None, examine_tex, (3840, 2160));

    // Mutate invisible background inventory animations (ECG sweep, pulse, carousel, arrows).
    scr.health_ecg.sweep_x += 17.5;
    scr.health_ecg.pulse_timer += 0.25;
    scr.health_ecg.pulse_brightness = 0.42;
    scr.health_ecg.static_frame = scr.health_ecg.static_frame.wrapping_add(1);
    scr.arrow_pulse += 0.3;
    scr.tab_pulse += 0.5;
    scr.command_glow += 0.2;
    scr.carousel_anim_offset += 0.1;

    let fp_after = inventory_render_fingerprint(&scr, &inv, &snap, None, examine_tex, (3840, 2160));
    assert_eq!(
        fp_before, fp_after,
        "fullscreen examine fingerprint must ignore occluded background inventory animations"
    );

    // Changing examine-visible state (e.g. dimming into FullscreenReading or turning a page) MUST dirty it.
    scr.examine_phase = ExaminePhase::FullscreenReading;
    let fp_reading =
        inventory_render_fingerprint(&scr, &inv, &snap, None, examine_tex, (3840, 2160));
    assert_ne!(fp_before, fp_reading);
}

#[test]
fn sh2_410_base_inventory_fingerprint_skips_unused_ecg_and_unfocused_tab_pulse() {
    let mut inv = InventoryManager::new();
    inv.give_raw(21, 1); // Single item (`Letter from Mary`) -> no pulsing carousel arrows
    let snap = InventoryPlayerSnapshot::default();
    let font = AtlasFont::shared(None);
    let mut scr = InventoryScreen::new();
    scr.open(&inv);
    scr.screen_fade_alpha = 0.0;
    scr.selected_scale = 1.0;

    let fp0 = inventory_render_fingerprint(&scr, &inv, &snap, None, None, (512, 480));
    let mut rast0 = TextRasterizer::new(512, 480);
    draw_inventory_screen(&scr, &inv, &snap, None, None, font, &mut rast0);

    // Mutate unused `health_ecg` timers (`sweep_x`, `pulse_timer`, GPU-blitted `static_frame`)
    // and unfocused `tab_pulse` (Carousel has no active tab bar).
    scr.health_ecg.sweep_x = -120.0;
    scr.health_ecg.pulse_timer = 0.17;
    scr.health_ecg.static_frame = 99;
    scr.tab_pulse = 1.25;
    scr.arrow_pulse = 220.0;

    let fp1 = inventory_render_fingerprint(&scr, &inv, &snap, None, None, (512, 480));
    assert_eq!(
        fp0, fp1,
        "unused health_ecg timers and unfocused tab_pulse must not invalidate base inventory cache"
    );

    // Rendered pixels must remain 100% bit-identical.
    let mut rast1 = TextRasterizer::new(512, 480);
    draw_inventory_screen(&scr, &inv, &snap, None, None, font, &mut rast1);
    assert_eq!(
        rast0.pixels, rast1.pixels,
        "pixels must remain bit-identical when only ignored timers advance"
    );

    // Changing `pulse_brightness` (when HP < 80%) MUST dirty the fingerprint.
    scr.health_ecg.pulse_brightness = 0.65;
    let fp_bright = inventory_render_fingerprint(&scr, &inv, &snap, None, None, (512, 480));
    assert_ne!(fp0, fp_bright);
    scr.health_ecg.pulse_brightness = 1.0;

    // Focusing any tab bar (`CommandWindow`, `RadioVolume`, `Corner(_)`) MUST dirty on `tab_pulse`.
    for focus in [
        InventoryFocus::CommandWindow,
        InventoryFocus::RadioVolume,
        InventoryFocus::Corner(crate::inventory::CornerButton::Map),
    ] {
        scr.focus = focus;
        scr.tab_pulse = 0.2;
        let a = inventory_render_fingerprint(&scr, &inv, &snap, None, None, (512, 480));
        scr.tab_pulse = 0.9;
        let b = inventory_render_fingerprint(&scr, &inv, &snap, None, None, (512, 480));
        assert_ne!(a, b, "focused tab {focus:?} must dirty on tab_pulse change");
    }
}

#[test]
fn sh2_410_fullscreen_examine_gpu_backdrop_and_sparse_foreground_state() {
    let mut inv = InventoryManager::new();
    inv.give_raw(21, 1); // Letter from Mary (`0x15`)
    inv.give_raw(22, 1); // Laura's Letter (`0x16`)
    let mut scr = InventoryScreen::new();
    scr.open(&inv);
    scr.focus = InventoryFocus::ExamineOverlay;
    scr.examine_phase = ExaminePhase::FullscreenInspect;
    scr.examine_rgb = 128.0;
    scr.screen_fade_alpha = 1.0;

    // 1. Backdrop framing inside 4K 16:9 centered 4:3 canvas (`480, 0, 2880, 2160`)
    let canvas_4k = crate::inventory::ps2_ui_canvas_rect(3840.0, 2160.0);
    let square_vp = fullscreen_examine_backdrop_viewport(canvas_4k, 2048, 2048);
    assert!((square_vp.0 - 840.0).abs() < 1e-3);
    assert!((square_vp.1 - 0.0).abs() < 1e-3);
    assert!((square_vp.2 - 2160.0).abs() < 1e-3);
    assert!((square_vp.3 - 2160.0).abs() < 1e-3);

    // Wide aspect texture (> 4:3) clamps cleanly to canvas width
    let wide_vp = fullscreen_examine_backdrop_viewport(canvas_4k, 1600, 900);
    assert!((wide_vp.0 - 480.0).abs() < 1e-3);
    assert!((wide_vp.2 - 2880.0).abs() < 1e-3);
    assert!((wide_vp.3 - 1620.0).abs() < 1e-3);

    // 2. Backdrop brightness (`examine_main` `0x001d3a00`: `128 -> 69`) & fade scrim alpha
    assert!((fullscreen_examine_backdrop_srgb_brightness(&scr) - 1.0).abs() < 1e-6);
    assert_eq!(fullscreen_examine_fade_scrim_alpha(&scr), 255);
    scr.examine_phase = ExaminePhase::FullscreenReading;
    scr.examine_rgb = 69.0;
    scr.screen_fade_alpha = 0.0;
    assert!((fullscreen_examine_backdrop_srgb_brightness(&scr) - (69.0 / 128.0)).abs() < 1e-6);
    assert_eq!(fullscreen_examine_fade_scrim_alpha(&scr), 0);

    // 3. Foreground fingerprint ignores GPU-handled `examine_rgb` dim and `screen_fade_alpha`
    let fp_dim0 = fullscreen_examine_foreground_fingerprint(&scr, (2880, 2160));
    scr.examine_rgb = 128.0;
    scr.screen_fade_alpha = 0.5;
    scr.health_ecg.sweep_x += 40.0;
    scr.health_ecg.pulse_timer += 0.3;
    scr.health_ecg.static_frame += 5;
    let fp_dim1 = fullscreen_examine_foreground_fingerprint(&scr, (2880, 2160));
    assert_eq!(
        fp_dim0, fp_dim1,
        "GPU dim (`examine_rgb`) and fade scrim (`screen_fade_alpha`) must not dirty foreground text cache"
    );

    // Page turn, phase switch, and item change MUST dirty foreground text cache
    scr.examine_page = 1;
    assert_ne!(
        fp_dim0,
        fullscreen_examine_foreground_fingerprint(&scr, (2880, 2160))
    );
    scr.examine_page = 0;
    scr.selected_index = 1;
    assert_ne!(
        fp_dim0,
        fullscreen_examine_foreground_fingerprint(&scr, (2880, 2160))
    );
    scr.selected_index = 0;
    scr.examine_phase = ExaminePhase::FullscreenInspect;
    assert_ne!(
        fp_dim0,
        fullscreen_examine_foreground_fingerprint(&scr, (2880, 2160))
    );

    // 4. `draw_fullscreen_examine_foreground` draws nothing in `FullscreenInspect` and leaves
    //    outer pixels transparent (`alpha == 0`) while rendering reading text in `FullscreenReading`.
    let font = AtlasFont::shared(None);
    let mut rast = TextRasterizer::new(640, 480);
    draw_fullscreen_examine_foreground(&scr, font, &mut rast);
    assert!(
        rast.pixels.iter().all(|&b| b == 0),
        "FullscreenInspect must produce zero foreground pixels"
    );

    scr.examine_phase = ExaminePhase::FullscreenReading;
    draw_fullscreen_examine_foreground(&scr, font, &mut rast);
    assert_eq!(
        rast.pixels[3], 0,
        "corner background must remain transparent so GPU examine backdrop shows through"
    );
    let opaque_text_px = rast
        .pixels
        .as_chunks::<4>()
        .0
        .iter()
        .filter(|px| px[3] > 0)
        .count();
    assert!(
        opaque_text_px > 50,
        "FullscreenReading must rasterize examine text glyphs (got {opaque_text_px} pixels)"
    );
}
