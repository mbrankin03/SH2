//! Visual & pixel-bound parity verification for Title Screen (`start00.tex` + `start01e.tex`)
//! and Options Menu (`otn_option.c`).

use sh2_assets::{AssetPathResolver, TextureLoader};
use sh2_core::config::AppConfig;
use sh2_ui::button_atlas::ButtonSpriteSheet;
use sh2_ui::font::TextRasterizer;
use sh2_ui::menu::{
    draw_difficulty_selection, draw_pulsing_title_logo_for_bg, draw_scenario_selection,
    draw_title_screen, TitlePhase, TitleStateMachine,
};
use sh2_ui::options::{draw_options_screen, OptionsMenu};
use sh2_ui::AtlasFont;

fn save_png(path: &str, rast: &TextRasterizer) {
    let img =
        image::RgbaImage::from_raw(rast.width as u32, rast.height as u32, rast.pixels.clone())
            .expect("valid rgba buffer");
    img.save(path).expect("save png");
}

fn fill_bg_cropped(
    rast: &mut TextRasterizer,
    bg_rgba: &[u8],
    bg_w: usize,
    bg_h: usize,
    uv_rect: (f32, f32, f32, f32),
) {
    let (u0, v0, u1, v1) = uv_rect;
    for y in 0..rast.height {
        let v = v0 + (y as f32 / rast.height as f32) * (v1 - v0);
        let sy = ((v * bg_h as f32).floor() as usize).min(bg_h - 1);
        for x in 0..rast.width {
            let u = u0 + (x as f32 / rast.width as f32) * (u1 - u0);
            let sx = ((u * bg_w as f32).floor() as usize).min(bg_w - 1);
            let src = (sy * bg_w + sx) * 4;
            let dst = (y * rast.width + x) * 4;
            rast.pixels[dst..dst + 4].copy_from_slice(&bg_rgba[src..src + 4]);
        }
    }
}

#[test]
fn render_title_and_options_headless_snapshots() {
    let resolver = AssetPathResolver::resolve();
    let loader = TextureLoader::new(&resolver.data_dir, resolver.sh2e_dir.as_deref());
    let Ok(start00) = loader.load_texture("pic/etc/start00.tex") else {
        return;
    };
    let Ok(start01e) = loader.load_texture("pic/etc/start01e.tex") else {
        return;
    };
    let mut atlas = ButtonSpriteSheet::new(start01e.width, start01e.height, start01e.rgba);
    let font = AtlasFont::shared(None);
    let out_dir = std::env::var("SH2_PREVIEW_OUT").ok();

    // 16:9 aspect-preserving UV crop for 2732x2048 start00.tex
    let tex_aspect = 2732.0 / 2048.0;
    let win_aspect = 16.0 / 9.0;
    let v_span = tex_aspect / win_aspect;
    let pad = (1.0 - v_span) * 0.5;
    let uv_rect = (0.0f32, pad, 1.0f32, 1.0 - pad);

    // 1. Main Menu (16:9, bright logo phase)
    let mut sm = TitleStateMachine::new();
    sm.show_phase_immediately(TitlePhase::MainMenu);
    sm.elapsed_timer = 0.0; // bright white logo phase
    let mut rast_main = TextRasterizer::new(1280, 720);
    fill_bg_cropped(
        &mut rast_main,
        &start00.rgba,
        start00.width,
        start00.height,
        uv_rect,
    );
    let full_vp = (0.0f32, 0.0f32, 1280.0f32, 720.0f32);
    draw_pulsing_title_logo_for_bg(&sm, &atlas, &mut rast_main, uv_rect, full_vp, full_vp);
    draw_title_screen(&sm, Some(&atlas), font, &mut rast_main);
    if let Some(ref dir) = out_dir {
        save_png(&format!("{dir}/title_main_menu_16x9.png"), &rast_main);
    }

    // 2. Scenario Select (16:9, mid-cycle logo phase)
    sm.show_phase_immediately(TitlePhase::ScenarioSelect);
    sm.elapsed_timer = 2.5;
    let mut rast_scen = TextRasterizer::new(1280, 720);
    fill_bg_cropped(
        &mut rast_scen,
        &start00.rgba,
        start00.width,
        start00.height,
        uv_rect,
    );
    draw_pulsing_title_logo_for_bg(&sm, &atlas, &mut rast_scen, uv_rect, full_vp, full_vp);
    draw_scenario_selection(&sm, Some(&atlas), font, &mut rast_scen);
    if let Some(ref dir) = out_dir {
        save_png(&format!("{dir}/title_scenario_16x9.png"), &rast_scen);
    }

    // 3. Difficulty Select (RiddleDifficultySelect — only confirmed Action row visible)
    sm.show_phase_immediately(TitlePhase::RiddleDifficultySelect);
    sm.elapsed_timer = 1.2;
    let mut rast_diff = TextRasterizer::new(1280, 720);
    fill_bg_cropped(
        &mut rast_diff,
        &start00.rgba,
        start00.width,
        start00.height,
        uv_rect,
    );
    draw_pulsing_title_logo_for_bg(&sm, &atlas, &mut rast_diff, uv_rect, full_vp, full_vp);
    draw_difficulty_selection(&sm, Some(&atlas), font, &mut rast_diff);
    if let Some(ref dir) = out_dir {
        save_png(&format!("{dir}/title_difficulty_16x9.png"), &rast_diff);
    }

    // 4. 10-Row Root O P T I O N S screen
    let opt_menu = OptionsMenu::new(AppConfig::default());
    let mut rast_opt = TextRasterizer::new(1280, 720);
    rast_opt.fill_rect(0, 0, 1280, 720, [0, 0, 0, 255]);
    draw_options_screen(&opt_menu, font, &mut rast_opt);
    if let Some(ref dir) = out_dir {
        save_png(&format!("{dir}/options_root_10row.png"), &rast_opt);
        let mut adv_menu = OptionsMenu::new(AppConfig::default());
        adv_menu.navigate_vertical(1); // Advanced Options
        adv_menu.enter_submenu();
        adv_menu.handle_mouse_wheel(3, Some((256.0, 150.0)));
        let mut rast_adv = TextRasterizer::new(1280, 720);
        rast_adv.fill_rect(0, 0, 1280, 720, [0, 0, 0, 255]);
        draw_options_screen(&adv_menu, font, &mut rast_adv);
        save_png(&format!("{dir}/options_advanced_scrolled.png"), &rast_adv);
        let ps2_dir = resolver.game_root.join("sh2e/ps2");
        let ps2_loader = TextureLoader::new(&ps2_dir, None::<&std::path::Path>);
        if let (Some(s0), Some(s1)) = (
            loader
                .load_4k_named_override("ps2", "etc/start00")
                .or_else(|| ps2_loader.load_texture("etc/start00.tex").ok()),
            loader
                .load_4k_named_override("ps2", "etc/start01")
                .or_else(|| ps2_loader.load_texture("etc/start01.tex").ok()),
        ) {
            if resolver.has_4k_texture_pack() {
                assert_eq!((s0.width, s0.height), (2732, 2048));
                assert_eq!((s1.width, s1.height), (2048, 2048));
            }
            atlas.set_original_title_logo(s1.width, s1.height, s1.rgba);
            let mut sm_orig = TitleStateMachine::new();
            sm_orig.show_phase_immediately(TitlePhase::MainMenu);
            sm_orig.elapsed_timer = 0.0;
            let mut rast_orig = TextRasterizer::new(1280, 720);
            fill_bg_cropped(&mut rast_orig, &s0.rgba, s0.width, s0.height, uv_rect);
            // White pulsing logo overlay is SH2:EE-only; Original PS2 splash draws only the 4K pack background + menu buttons.
            draw_title_screen(&sm_orig, Some(&atlas), font, &mut rast_orig);
            save_png(&format!("{dir}/title_main_menu_original.png"), &rast_orig);
        }
    }
}

#[test]
fn test_sh2_166_title_load_routes_to_load_menu_and_splash_skip_delegates() {
    use sh2_ui::menu::{
        BootLogoStage, BootProfile, BootSequenceState, LaunchTarget, MainMenuOption, MenuNavAction,
        MenuSoundCue, SaveAvailability,
    };

    // 1. SplashIntro defaults to Retail PC (`sh2pc.exe` `0x00405e80`, `0x00406280`, `0x004062a0`)
    //    and delegates skip input to `BootSequenceState::handle_skip`.
    let mut sm = TitleStateMachine::new();
    assert_eq!(sm.phase, TitlePhase::SplashIntro);
    assert_eq!(sm.boot_sequence.profile, BootProfile::RetailPc);

    //    Explicit PS2 prototype profile (`BootProfile::Ps2Original`, `allow_ps2_boot_skip == false`) ignores skip.
    sm.boot_sequence = BootSequenceState::new(BootProfile::Ps2Original);
    assert_eq!(sm.handle_input(MenuNavAction::Confirm), MenuSoundCue::None);
    assert_eq!(sm.phase, TitlePhase::SplashIntro);
    assert_eq!(sm.boot_sequence.stage, BootLogoStage::FadeIn);

    //    Retail PC (`sh2pc.exe` `0x00405e80`) advances one logo per single press/click:
    //    1st press skips KonamiLogo -> SplashLogo; 2nd press skips SplashLogo -> TitleLogo;
    //    3rd press advances TitleLogo -> MainMenu.
    sm.boot_sequence = BootSequenceState::new(BootProfile::RetailPc);
    assert_eq!(
        sm.handle_input(MenuNavAction::Confirm),
        MenuSoundCue::Confirm
    );
    assert_eq!(sm.boot_sequence.logo_index, 1);
    assert_eq!(sm.phase, TitlePhase::SplashIntro);
    assert_eq!(
        sm.handle_input(MenuNavAction::Confirm),
        MenuSoundCue::Confirm
    );
    assert_eq!(sm.boot_sequence.stage, BootLogoStage::Complete);
    assert_eq!(sm.phase, TitlePhase::TitleLogo);
    assert_eq!(
        sm.handle_input(MenuNavAction::Confirm),
        MenuSoundCue::Confirm
    );
    assert_eq!(sm.phase, TitlePhase::MainMenu);

    // 2. Title `LOAD` routes to `TitlePhase::LoadMenu` (`mcLoadMenu` `0x00243e20`),
    //    while `CONTINUE` launches `Campaign { is_continue: true }` directly.
    sm.set_save_availability(SaveAvailability::LoadAndContinue);
    sm.show_phase_immediately(TitlePhase::MainMenu);
    sm.main_menu_index = 0; // MainMenuOption::Load
    assert_eq!(sm.selected_main_menu_option(), MainMenuOption::Load);
    let cue = sm.handle_input(MenuNavAction::Confirm);
    assert_eq!(cue, MenuSoundCue::Confirm);
    assert_eq!(sm.phase, TitlePhase::LoadMenu);

    // `CONTINUE` (index 1) launches Campaign directly
    sm.show_phase_immediately(TitlePhase::MainMenu);
    sm.main_menu_index = 1; // MainMenuOption::Continue
    assert_eq!(sm.selected_main_menu_option(), MainMenuOption::Continue);
    let cue_cont = sm.handle_input(MenuNavAction::Confirm);
    assert_eq!(cue_cont, MenuSoundCue::GameStartTransition);
    assert_eq!(sm.phase, TitlePhase::TransitionToGame);
    assert!(matches!(
        sm.launch_target,
        LaunchTarget::Campaign {
            is_continue: true,
            ..
        }
    ));
}

#[test]
fn test_sh2_278_main_menu_button_atlas_rects_have_zero_edge_clipping() {
    use sh2_ui::button_atlas::AuthenticButtonSprite;

    let resolver = AssetPathResolver::resolve();
    let loader = TextureLoader::new(&resolver.data_dir, resolver.sh2e_dir.as_deref());
    let Ok(start01e) = loader.load_texture("pic/etc/start01e.tex") else {
        return;
    };
    assert_eq!((start01e.width, start01e.height), (2048, 2048));

    let alpha_at = |x: usize, y: usize| -> u8 { start01e.rgba[(y * start01e.width + x) * 4 + 3] };

    let sprites = [
        AuthenticButtonSprite::Load,
        AuthenticButtonSprite::Continue,
        AuthenticButtonSprite::NewGame,
        AuthenticButtonSprite::Options,
        AuthenticButtonSprite::Movies,
        AuthenticButtonSprite::Exit,
    ];

    for sprite in sprites {
        let r = sprite.atlas_rect();
        assert!(
            r.x + r.width <= start01e.width && r.y + r.height <= start01e.height,
            "{sprite:?} rect {r:?} out of 2048x2048 bounds"
        );

        // 1 px outer perimeter must have alpha == 0 on all 4 sides (no clipped glow or stroke).
        if r.x > 0 {
            let max_left = (r.y..r.y + r.height)
                .map(|y| alpha_at(r.x - 1, y))
                .max()
                .unwrap_or(0);
            assert_eq!(
                max_left,
                0,
                "{sprite:?} left outer border at x={} has non-zero alpha {max_left}",
                r.x - 1
            );
        }
        if r.x + r.width < start01e.width {
            let max_right = (r.y..r.y + r.height)
                .map(|y| alpha_at(r.x + r.width, y))
                .max()
                .unwrap_or(0);
            assert_eq!(
                max_right,
                0,
                "{sprite:?} right outer border at x={} has non-zero alpha {max_right}",
                r.x + r.width
            );
        }
        if r.y > 0 {
            let max_top = (r.x..r.x + r.width)
                .map(|x| alpha_at(x, r.y - 1))
                .max()
                .unwrap_or(0);
            assert_eq!(
                max_top,
                0,
                "{sprite:?} top outer border at y={} has non-zero alpha {max_top}",
                r.y - 1
            );
        }
        if r.y + r.height < start01e.height {
            let max_bot = (r.x..r.x + r.width)
                .map(|x| alpha_at(x, r.y + r.height))
                .max()
                .unwrap_or(0);
            assert_eq!(
                max_bot,
                0,
                "{sprite:?} bottom outer border at y={} has non-zero alpha {max_bot}",
                r.y + r.height
            );
        }

        // Verify tight inner bounds (all 4 inner edges contain at least one alpha > 0 pixel).
        assert!(
            (r.y..r.y + r.height).any(|y| alpha_at(r.x, y) > 0),
            "{sprite:?} left inner edge x={} is empty",
            r.x
        );
        assert!(
            (r.y..r.y + r.height).any(|y| alpha_at(r.x + r.width - 1, y) > 0),
            "{sprite:?} right inner edge x={} is empty",
            r.x + r.width - 1
        );
        assert!(
            (r.x..r.x + r.width).any(|x| alpha_at(x, r.y) > 0),
            "{sprite:?} top inner edge y={} is empty",
            r.y
        );
        assert!(
            (r.x..r.x + r.width).any(|x| alpha_at(x, r.y + r.height - 1) > 0),
            "{sprite:?} bottom inner edge y={} is empty",
            r.y + r.height - 1
        );
    }

    // Optional visual proof PNG: full 1280x720 Title Main Menu with MOVIES selected + 2x zoomed
    // crop of MOVIES inset in the bottom-right corner for direct visual verification.
    if let Ok(out_path) = std::env::var("SH2_278_PROOF_PNG") {
        let Ok(start00) = loader.load_texture("pic/etc/start00.tex") else {
            return;
        };
        let atlas = ButtonSpriteSheet::new(start01e.width, start01e.height, start01e.rgba);
        let font = AtlasFont::shared(None);
        let mut sm = TitleStateMachine::new();
        sm.set_save_availability(sh2_ui::menu::SaveAvailability::LoadAndContinue);
        sm.show_phase_immediately(TitlePhase::MainMenu);
        sm.elapsed_timer = 0.0;
        let slots = sm.visible_main_menu_options();
        if let Some(movies_idx) = slots
            .iter()
            .position(|o| *o == sh2_ui::menu::MainMenuOption::Movies)
        {
            sm.main_menu_index = movies_idx;
        }

        let tex_aspect = 2732.0 / 2048.0;
        let win_aspect = 16.0 / 9.0;
        let v_span = tex_aspect / win_aspect;
        let pad = (1.0 - v_span) * 0.5;
        let uv_rect = (0.0f32, pad, 1.0f32, 1.0 - pad);
        let full_vp = (0.0f32, 0.0f32, 1280.0f32, 720.0f32);

        let mut rast = TextRasterizer::new(1280, 720);
        fill_bg_cropped(
            &mut rast,
            &start00.rgba,
            start00.width,
            start00.height,
            uv_rect,
        );
        draw_pulsing_title_logo_for_bg(&sm, &atlas, &mut rast, uv_rect, full_vp, full_vp);
        draw_title_screen(&sm, Some(&atlas), font, &mut rast);

        // Stamp a 2x nearest-neighbor zoom inset of the rendered MOVIES button region
        // (around x=530..750, y=545..620) into the bottom-right corner with a 2 px border.
        let (cx0, cy0, cw, ch) = (530usize, 545usize, 220usize, 75usize);
        let zoom = 2usize;
        let (ix0, iy0) = (1280 - cw * zoom - 20, 720 - ch * zoom - 20);
        for dy in 0..(ch * zoom + 4) {
            for dx in 0..(cw * zoom + 4) {
                let is_border = dy < 2 || dy >= ch * zoom + 2 || dx < 2 || dx >= cw * zoom + 2;
                let dst = ((iy0 - 2 + dy) * 1280 + (ix0 - 2 + dx)) * 4;
                if is_border {
                    rast.pixels[dst..dst + 4].copy_from_slice(&[220, 200, 120, 255]);
                } else {
                    let sx = cx0 + (dx - 2) / zoom;
                    let sy = cy0 + (dy - 2) / zoom;
                    let src = (sy * 1280 + sx) * 4;
                    let px = [
                        rast.pixels[src],
                        rast.pixels[src + 1],
                        rast.pixels[src + 2],
                        rast.pixels[src + 3],
                    ];
                    rast.pixels[dst..dst + 4].copy_from_slice(&px);
                }
            }
        }
        save_png(&out_path, &rast);
    }
}
