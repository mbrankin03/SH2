//! Golden SSIM visual regression tests for canonical CPU-rendered `sh2-ui` screens (`SH2-293`).
//!
//! Pins the 5 canonical UI screens under [`GoldenTier::CpuUi`] (`global >= 0.9999`,
//! `min_tile >= 0.9999`):
//! 1. `ui_title_main_menu` — Title Screen (`start00.tex` + `start01e.tex`)
//! 2. `ui_inventory_screen` — Inventory Screen (`otn_itemmain.c`)
//! 3. `ui_paper_map` — Paper Map (`Event/chizu.c`, Town East)
//! 4. `ui_options_menu` — 10-Row Root Options Screen (`otn_option.c`)
//! 5. `ui_save_load_screen` — Memory Card Save/Load Screen (`MC/mc_menu.c`)

#[allow(dead_code)]
#[path = "../../sh2-renderer/tests/renderer_suite/golden/ssim.rs"]
mod ssim;

#[allow(dead_code)]
#[path = "../../sh2-renderer/tests/renderer_suite/golden/diff_image.rs"]
mod diff_image;

#[allow(dead_code)]
#[path = "../../sh2-renderer/tests/renderer_suite/golden/baseline.rs"]
mod baseline;

use std::sync::Arc;

use sh2_assets::formats::mes::{load_localized_mes_table, parse_mes};
use sh2_assets::{AssetPathResolver, TextureLoader};
use sh2_core::campaign::{CampaignSaveSnapshot, SaveSlotEntry, SaveSlotKind, SAVE_FORMAT_VERSION};
use sh2_core::config::{ActionDifficulty, AppConfig, RiddleDifficulty};
use sh2_core::events::{ClearData, EventFlags};
use sh2_core::scenario::ScenarioKind;
use sh2_core::InventoryManager;
use sh2_ui::button_atlas::ButtonSpriteSheet;
use sh2_ui::font::TextRasterizer;
use sh2_ui::inventory::{
    draw_inventory_screen, InventoryFocus, InventoryPlayerSnapshot, InventoryScreen,
};
use sh2_ui::map::{
    draw_paper_map, PaperMapPlayerState, PaperMapTextures, PaperMapViewer, CHIZU_CURSOR_TEX_PATH,
    CHIZU_MARKERS,
};
use sh2_ui::menu::{
    draw_pulsing_title_logo_for_bg, draw_title_screen, TitlePhase, TitleStateMachine,
};
use sh2_ui::options::{draw_options_screen, OptionsMenu};
use sh2_ui::save_load::{
    draw_save_load_screen, SaveLoadConfig, SaveLoadMode, SaveLoadScreen, MC_MSG_REL_PATH,
    SAVEBG_TBN2_PATH,
};
use sh2_ui::AtlasFont;

use baseline::{assert_golden_rgba, GoldenTier};

const UI_W: usize = 640;
const UI_H: usize = 360;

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

fn sample_save_entry(card: usize, file: usize, save_point_id: u16, secs: f64) -> SaveSlotEntry {
    SaveSlotEntry {
        card_index: card,
        file_index: file,
        kind: SaveSlotKind::Manual,
        is_corrupted: false,
        snapshot: CampaignSaveSnapshot {
            scenario: ScenarioKind::LetterFromSilentHeaven,
            stage_id: 4,
            room_id: "ap01".to_string(),
            player_position: [0.0, 0.0, 0.0],
            player_yaw: 0.0,
            action_difficulty: ActionDifficulty::Normal,
            riddle_difficulty: RiddleDifficulty::Normal,
            play_time_secs: secs,
            save_count: 2,
            save_version: SAVE_FORMAT_VERSION,
            save_point_name_id: save_point_id,
            secondary_timer_secs: 120.0,
            player_hp: 100.0,
            player_max_hp: 100.0,
            clear_data: ClearData {
                cleared_levels: ClearData::ALL_BASE_RIDDLES_CLEARED,
                endings_seen: ClearData::ENDING_LEAVE,
                clear_count: 1,
            },
            previous_total_rank: 80,
            spray_pow: 1,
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

#[test]
fn golden_ssim_canonical_ui_screens() {
    let strict = baseline::is_strict_mode();
    let resolver = AssetPathResolver::resolve();
    let loader = TextureLoader::new(&resolver.data_dir, resolver.sh2e_dir.as_deref());
    let start00 = match loader.load_texture("pic/etc/start00.tex") {
        Ok(tex) => tex,
        Err(e) if strict => {
            panic!("SH2_GOLDEN_STRICT=1: missing retail UI texture `pic/etc/start00.tex`: {e:?}")
        }
        Err(_) => return,
    };
    let start01e = match loader.load_texture("pic/etc/start01e.tex") {
        Ok(tex) => tex,
        Err(e) if strict => {
            panic!("SH2_GOLDEN_STRICT=1: missing retail UI texture `pic/etc/start01e.tex`: {e:?}")
        }
        Err(_) => return,
    };
    let font = AtlasFont::shared(None);

    // 1. Title Main Menu
    let atlas = ButtonSpriteSheet::new(start01e.width, start01e.height, start01e.rgba);
    let tex_aspect = 2732.0 / 2048.0;
    let win_aspect = 16.0 / 9.0;
    let pad = (1.0 - tex_aspect / win_aspect) * 0.5;
    let uv_rect = (0.0f32, pad, 1.0f32, 1.0 - pad);

    let mut sm = TitleStateMachine::new();
    sm.show_phase_immediately(TitlePhase::MainMenu);
    sm.elapsed_timer = 0.0;
    let mut rast_title = TextRasterizer::new(UI_W, UI_H);
    fill_bg_cropped(
        &mut rast_title,
        &start00.rgba,
        start00.width,
        start00.height,
        uv_rect,
    );
    let full_vp = (0.0f32, 0.0f32, UI_W as f32, UI_H as f32);
    draw_pulsing_title_logo_for_bg(&sm, &atlas, &mut rast_title, uv_rect, full_vp, full_vp);
    draw_title_screen(&sm, Some(&atlas), font, &mut rast_title);
    assert_golden_rgba(
        "ui_title_main_menu",
        UI_W as u32,
        UI_H as u32,
        &rast_title.pixels,
        GoldenTier::CpuUi,
    );

    // 2. Inventory Screen
    let mut inv = InventoryManager::new();
    inv.item_get_now(20); // Photo of Mary
    inv.item_get_now(21); // Letter from Mary
    let snapshot = InventoryPlayerSnapshot {
        has_any_memo: true,
        ..Default::default()
    };
    let mut inv_screen = InventoryScreen::new();
    inv_screen.open(&inv);
    inv_screen.screen_fade_alpha = 0.0;
    inv_screen.selected_index = 1;
    inv_screen.focus = InventoryFocus::Carousel;
    let roots = [resolver.game_root.as_path()];
    if let Some(item_en) =
        load_localized_mes_table(&roots, "etc/message/item_x_msg_e.mes", 'e', true)
    {
        inv_screen.localized_messages = Some(Arc::new(item_en));
    }
    let mut rast_inv = TextRasterizer::new(UI_W, UI_H);
    draw_inventory_screen(
        &inv_screen,
        &inv,
        &snapshot,
        None,
        None,
        font,
        &mut rast_inv,
    );
    assert_golden_rgba(
        "ui_inventory_screen",
        UI_W as u32,
        UI_H as u32,
        &rast_inv.pixels,
        GoldenTier::CpuUi,
    );

    // 3. Paper Map (Town East)
    match (
        loader.load_texture("pic/map/outmape.tex"),
        loader.load_texture("pic/map/outmapmark.tex"),
        loader.load_texture(CHIZU_CURSOR_TEX_PATH),
    ) {
        (Ok(outmape), Ok(outmapmark), Ok(carsol)) => {
            let mut flags = EventFlags::new();
            flags.set(24, true);
            flags.set(25, true);
            for m in CHIZU_MARKERS.iter().filter(|m| m.map_id == 2).take(12) {
                flags.set(m.flag_id as usize, true);
            }
            let mut viewer = PaperMapViewer::new();
            viewer.open_at_player(2, 2, Some((0.0, 0.0)), false, false);
            let mut rast_map = TextRasterizer::new(UI_W, UI_H);
            draw_paper_map(
                &viewer,
                &flags,
                PaperMapPlayerState {
                    room_id: 4,
                    pos_ps2: (-12.7, 66.0),
                    yaw_rad: 0.4,
                },
                PaperMapTextures {
                    sheet_rgba: Some((&outmape.rgba, outmape.width, outmape.height)),
                    mark_atlas_rgba: Some((&outmapmark.rgba, outmapmark.width, outmapmark.height)),
                    cursor_rgba: Some((&carsol.rgba, carsol.width, carsol.height)),
                },
                &mut rast_map,
            );
            assert_golden_rgba(
                "ui_paper_map",
                UI_W as u32,
                UI_H as u32,
                &rast_map.pixels,
                GoldenTier::CpuUi,
            );
        }
        _ if strict => {
            panic!(
                "SH2_GOLDEN_STRICT=1: missing retail Paper Map textures (`outmape.tex` / `outmapmark.tex` / `{CHIZU_CURSOR_TEX_PATH}`)"
            );
        }
        _ => {}
    }

    // 4. Options Menu (10-Row Root)
    let opt_menu = OptionsMenu::new(AppConfig::default());
    let mut rast_opt = TextRasterizer::new(UI_W, UI_H);
    rast_opt.fill_rect(0, 0, UI_W, UI_H, [0, 0, 0, 255]);
    draw_options_screen(&opt_menu, font, &mut rast_opt);
    assert_golden_rgba(
        "ui_options_menu",
        UI_W as u32,
        UI_H as u32,
        &rast_opt.pixels,
        GoldenTier::CpuUi,
    );

    // 5. Save/Load Screen
    match loader.load_texture(SAVEBG_TBN2_PATH) {
        Ok(savebg) => {
            let mut sl = SaveLoadScreen::new(
                SaveLoadMode::Save,
                ScenarioKind::LetterFromSilentHeaven,
                SaveLoadConfig::default(),
            );
            if let Ok(bytes) = std::fs::read(resolver.data_dir.join(MC_MSG_REL_PATH)) {
                if let Ok(table) = parse_mes(&bytes) {
                    sl.set_mc_messages(table.messages.into_iter().map(|m| m.text).collect());
                }
            }
            sl.set_slots(vec![
                sample_save_entry(0, 0, 2, 1845.0),
                sample_save_entry(0, 1, 6, 4210.0),
            ]);
            let mut rast_sl = TextRasterizer::new(UI_W, UI_H);
            draw_save_load_screen(
                &sl,
                Some((&savebg.rgba, savebg.width, savebg.height)),
                font,
                &mut rast_sl,
            );
            assert_golden_rgba(
                "ui_save_load_screen",
                UI_W as u32,
                UI_H as u32,
                &rast_sl.pixels,
                GoldenTier::CpuUi,
            );
        }
        Err(e) if strict => {
            panic!(
                "SH2_GOLDEN_STRICT=1: missing retail Save/Load texture `{SAVEBG_TBN2_PATH}`: {e:?}"
            );
        }
        Err(_) => {}
    }
}
