//! Deterministic golden-vector tests and offscreen visual proof snapshots for SH2-351 (`sh2-ui`).
//!
//! Covers Finding 6 across all 5 remediated `sh2-ui` modules:
//! - `atlas_font/mod.rs`: `Sh2TextColor` aligned 1:1 with `SLUS_202.28` `fontSetColor` (`0x002baec0`)
//!   and retail PC `sh2pc.exe` `FUN_0047e7f0` (`0x0047e7f0`).
//! - `results/render.rs`: Retail glyph `0x138` (`'★'`) replacing procedural star polygon.
//! - `options/render/rows.rs`: Exact PS2 GS `fontSetColorDirect(0x3f, 0x3f, 0x3f, 0x60)` conversion
//!   (`[125, 125, 125, 191]`).
//! - `loading/render.rs`: Exact `fontWide(16, 24)` (`sh2pc.exe` `0x00406be0`) and `FontSize[0]`
//!   (`SLUS_202.28` `NowLoadingDraw` `0x00299170`) text heights without `0.7` heuristic.
//! - `menu/render/mod.rs`: Exact `TitleSprChgColor[0]` (`0x0033baa0`) endpoints & `1.0x` `StartPrompt`.

use std::path::PathBuf;

use sh2_assets::formats::mes::char_to_sh2_glyph;
use sh2_assets::{AssetPathResolver, TextureLoader};
use sh2_core::config::{ActionDifficulty, AppConfig, RiddleDifficulty};
use sh2_core::endings::{PlayingInfo, RankingRuleset};
use sh2_ui::atlas_font::{ps2_gs_channel_to_u8, AtlasFont, Sh2TextColor};
use sh2_ui::button_atlas::ButtonSpriteSheet;
use sh2_ui::font::TextRasterizer;
use sh2_ui::loading::{LoadingScreen, LoadingScreenMode};
use sh2_ui::menu::{
    draw_pulsing_title_logo_for_bg, draw_title_screen, TitlePhase, TitleStateMachine,
};
use sh2_ui::options::{draw_options_screen, OptionsMenu, OptionsTab};
use sh2_ui::results::{draw_results_screen, ResultsScreen, RESULT_STAR_CHAR, RESULT_STAR_GLYPH_ID};

fn save_snapshot_if_requested(filename: &str, rast: &TextRasterizer) {
    let Ok(dir) = std::env::var("SH2_351_SNAPSHOT_DIR") else {
        return;
    };
    let dir_path = PathBuf::from(dir);
    std::fs::create_dir_all(&dir_path).expect("create snapshot output dir");
    let out_path = dir_path.join(filename);
    let img =
        image::RgbaImage::from_raw(rast.width as u32, rast.height as u32, rast.pixels.clone())
            .expect("valid RGBA8 buffer");
    img.save(&out_path).expect("save snapshot PNG");
}

#[test]
fn sh2_351_atlas_font_palette_matches_font_set_color_002baec0() {
    assert_eq!(ps2_gs_channel_to_u8(0x80), 255);
    assert_eq!(ps2_gs_channel_to_u8(0x60), 191);
    assert_eq!(ps2_gs_channel_to_u8(0x3f), 125);
    assert_eq!(ps2_gs_channel_to_u8(0x30), 95);
    assert_eq!(ps2_gs_channel_to_u8(0x20), 63);

    // Index 0: White `(128,128,128)` -> `[255,255,255]`.
    assert_eq!(
        Sh2TextColor::White.to_gradient(),
        ([255, 255, 255, 255], [255, 255, 255, 255])
    );
    // Index 4: Yellow `(128,128,48)` -> `[255,255,95]`.
    assert_eq!(
        Sh2TextColor::GoldSelected.to_gradient(),
        ([255, 255, 95, 255], [255, 255, 95, 255])
    );
    // Index 10 (retail PC `0x0047e7f0`): `(128,128,128) -> (32,32,32)` -> `[255,255,255] -> [63,63,63]`.
    assert_eq!(
        Sh2TextColor::SilverUnselected.to_gradient(),
        ([255, 255, 255, 255], [63, 63, 63, 255])
    );
    // Index 5: Cyan `(48,128,128)` -> `[95,255,255]`.
    assert_eq!(
        Sh2TextColor::Cyan.to_gradient(),
        ([95, 255, 255, 255], [95, 255, 255, 255])
    );
    // Index 3: Green `(96,128,96)` -> `[191,255,191]`.
    assert_eq!(
        Sh2TextColor::Green.to_gradient(),
        ([191, 255, 191, 255], [191, 255, 191, 255])
    );
    // Index 7: Results Header Blue->Green `(80,80,160) -> (80,160,80)` -> `[159,159,255] -> [159,255,159]`.
    assert_eq!(
        Sh2TextColor::from_ps2_palette(7, true).to_gradient(),
        ([159, 159, 255, 255], [159, 255, 159, 255])
    );
}

#[test]
fn sh2_351_results_star_uses_retail_glyph_0x138_and_renders_snapshot() {
    assert_eq!(
        char_to_sh2_glyph(RESULT_STAR_CHAR),
        Some(RESULT_STAR_GLYPH_ID)
    );

    let font = AtlasFont::shared(None);
    let info = PlayingInfo {
        savecount: 2,
        time: 7200.0,
        walk_distance: 5_000_000.0,
        run_distance: 2_500_000.0,
        item_get: 160,
        hidden_item_get: 0xff,
        kill_by_shot: 80,
        kill_by_fight: 80,
        boat_clear_time: 75.0,
        boat_max_speed: 1650.0,
        jms_damage_total: 420.0,
        ..PlayingInfo::default()
    };

    let mut screen = ResultsScreen::from_playing_info(
        &info,
        ActionDifficulty::Hard,
        RiddleDifficulty::Hard,
        RankingRuleset::PcDirectorCut,
    );
    // Force 8 Big Stars + 5 Small Stars (`85` points) so both `0x1b0` (Big) & `0x1ca` (Small) rows render.
    screen.breakdown.total_points = 85;

    let mut rast = TextRasterizer::new(640, 480);
    draw_results_screen(&screen, font, &mut rast);

    // Verify yellow `fontSetColor(4)` star pixels exist in both Big Star (`y ≈ 432`) and Small Star (`y ≈ 458`) bands.
    let yellow_in_band = |y0: usize, y1: usize| -> usize {
        let mut count = 0usize;
        for y in y0..y1.min(rast.height) {
            for x in (rast.width / 2)..rast.width {
                let i = (y * rast.width + x) * 4;
                if rast.pixels[i] > 180 && rast.pixels[i + 1] > 180 && rast.pixels[i + 2] < 140 {
                    count += 1;
                }
            }
        }
        count
    };
    assert!(
        yellow_in_band(425, 456) > 50,
        "Big Star row (y=0x1b0) must render visible retail 0x138 star glyphs"
    );
    assert!(
        yellow_in_band(454, 480) > 20,
        "Small Star row (y=0x1ca) must render visible retail 0x138 star glyphs"
    );
    save_snapshot_if_requested("results_10star_retail_glyph.png", &rast);
}

#[test]
fn sh2_351_render_options_loading_and_title_snapshots() {
    let font = AtlasFont::shared(None);

    // 1. Options Audio tab (unselected GS 0x3f/0x60 -> [125,125,125,191] + new Double Footstep Fix row
    //    scrolled into view and visibly highlighted).
    let mut opts = OptionsMenu::new(AppConfig::default());
    opts.active_tab = OptionsTab::Audio;
    opts.selected_index = 12; // Highlight "Double Footstep Fix"
    opts.scroll_offset = 4; // Scroll rows 4..13 into view so row 12 is visibly highlighted
    let mut rast_opts = TextRasterizer::new(800, 600);
    rast_opts.fill_rect(0, 0, 800, 600, [14, 14, 18, 255]);
    draw_options_screen(&opts, font, &mut rast_opts);
    save_snapshot_if_requested("options_audio_unselected_alpha.png", &rast_opts);

    // 2. Retail PC Footsteps loading screen (`fontWide(16, 24)` without `0.7` heuristic).
    let mut load_pc = LoadingScreen::new_with_seed("Town", 2.0, false, 0)
        .with_mode(LoadingScreenMode::RetailPcFootsteps);
    for _ in 0..130 {
        load_pc.tick(1.0 / 60.0);
    }
    let mut rast_load_pc = TextRasterizer::new(640, 480);
    load_pc.render(font, &mut rast_load_pc);
    save_snapshot_if_requested("loading_retail_pc_footsteps.png", &rast_load_pc);

    // 3. PS2 `NowLoadingDraw` jittered text (`FontSize[0]` without `0.7` heuristic).
    let mut load_ps2 = LoadingScreen::new_with_seed("Town", 2.0, false, 0)
        .with_mode(LoadingScreenMode::Ps2NowLoadingJitter);
    for _ in 0..60 {
        load_ps2.tick(1.0 / 60.0);
    }
    let mut rast_load_ps2 = TextRasterizer::new(640, 480);
    load_ps2.render(font, &mut rast_load_ps2);
    save_snapshot_if_requested("loading_ps2_now_loading_jitter.png", &rast_load_ps2);

    // 4. Title screen logo (`TitleSprChgColor[0]` `0x0033baa0`) + retail `StartPrompt` sprite at `1.0x` scale.
    let mut title_sm = TitleStateMachine::new();
    title_sm.phase = TitlePhase::TitleLogo;
    title_sm.elapsed_timer = 1.5;
    let mut rast_title = TextRasterizer::new(640, 480);
    let resolver = AssetPathResolver::resolve();
    let loader = TextureLoader::new(&resolver.data_dir, resolver.sh2e_dir.as_deref());
    if let (Ok(start00), Ok(start01e)) = (
        loader.load_texture("pic/etc/start00.tex"),
        loader.load_texture("pic/etc/start01e.tex"),
    ) {
        for y in 0..rast_title.height {
            let sy = ((y as f32 / rast_title.height as f32) * start00.height as f32)
                .floor()
                .min((start00.height - 1) as f32) as usize;
            for x in 0..rast_title.width {
                let sx = ((x as f32 / rast_title.width as f32) * start00.width as f32)
                    .floor()
                    .min((start00.width - 1) as f32) as usize;
                let src = (sy * start00.width + sx) * 4;
                let dst = (y * rast_title.width + x) * 4;
                rast_title.pixels[dst..dst + 4].copy_from_slice(&start00.rgba[src..src + 4]);
            }
        }
        let atlas = ButtonSpriteSheet::new(start01e.width, start01e.height, start01e.rgba);
        let full_vp = (0.0f32, 0.0f32, 640.0f32, 480.0f32);
        let full_uv = (0.0f32, 0.0f32, 1.0f32, 1.0f32);
        draw_pulsing_title_logo_for_bg(
            &title_sm,
            &atlas,
            &mut rast_title,
            full_uv,
            full_vp,
            full_vp,
        );
        draw_title_screen(&title_sm, Some(&atlas), font, &mut rast_title);
    } else {
        rast_title.fill_rect(0, 0, 640, 480, [10, 12, 16, 255]);
        draw_title_screen(&title_sm, None, font, &mut rast_title);
    }
    save_snapshot_if_requested("title_logo_start_prompt.png", &rast_title);
}
