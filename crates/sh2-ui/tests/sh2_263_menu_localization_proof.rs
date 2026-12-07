//! Layer 3 & Layer 4 verification for localized Inventory (`item_x_msg_<lang>.mes`) and
//! Options (`option_msg_<lang>.mes`) menus across retail languages (`SH2-263`).
//!
//! Set `SH2_VISUAL_PROOF_OUT=<dir>` to emit offscreen PNG snapshots for side-by-side inspection.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use sh2_assets::formats::mes::load_localized_mes_table;
use sh2_core::config::{AppConfig, GameLanguage};
use sh2_core::InventoryManager;
use sh2_ui::atlas_font::AtlasFont;
use sh2_ui::font::TextRasterizer;
use sh2_ui::inventory::{
    draw_inventory_screen, ExaminePhase, InventoryFocus, InventoryPlayerSnapshot, InventoryScreen,
};
use sh2_ui::options::{draw_options_screen, OptionsMenu, OptionsTab};
use sh2_ui::pause::{draw_pause_screen, PauseMenu};

fn find_retail_root() -> Option<PathBuf> {
    [
        PathBuf::from("Silent-Hill-2-Restless-Dreams_Win_EN_Full-Rip/Silent Hill 2"),
        PathBuf::from("../../Silent-Hill-2-Restless-Dreams_Win_EN_Full-Rip/Silent Hill 2"),
    ]
    .into_iter()
    .find(|p| p.join("data/etc/message").is_dir() && p.join("sh2e/font/font000.png").is_file())
}

fn save_rasterizer_png(rast: &TextRasterizer, path: &Path) {
    let img =
        image::RgbaImage::from_raw(rast.width as u32, rast.height as u32, rast.pixels.clone())
            .expect("valid RGBA image buffer");
    img.save(path).expect("save visual proof PNG");
}

fn count_non_black_pixels(rast: &TextRasterizer) -> usize {
    rast.pixels
        .as_chunks::<4>()
        .0
        .iter()
        .filter(|px| px[0] > 16 || px[1] > 16 || px[2] > 16)
        .count()
}

#[test]
fn test_sh2_263_french_and_japanese_inventory_and_options_localization() {
    let Some(root) = find_retail_root() else {
        return;
    };
    let roots = [root.as_path()];
    let font = AtlasFont::load_png(&AtlasFont::retail_font_path(&root))
        .expect("load retail sh2e/font/font000.png");

    // 1. Verify French `item_x_msg_f.mes` decodes authentic retail strings at 1:1 indices
    let item_fr = Arc::new(
        load_localized_mes_table(&roots, "etc/message/item_x_msg_e.mes", 'f', true)
            .expect("load item_x_msg_f.mes"),
    );
    assert_eq!(item_fr.get(0x00).unwrap().pages[0].trim(), "Utiliser");
    assert_eq!(item_fr.get(0x06).unwrap().pages[0].trim(), "Examiner");
    assert_eq!(item_fr.get(0x0C).unwrap().pages[0].trim(), "Etat");
    assert_eq!(item_fr.get(0x0D).unwrap().pages[0].trim(), "Equipement");
    assert_eq!(item_fr.get(0x0E).unwrap().pages[0].trim(), "Commande");
    assert_eq!(item_fr.get(0x3A).unwrap().pages[0].trim(), "Photo de Mary");
    // Letter from Mary (`0x15` -> `item_x_msg` `0xCF`, `sh2pc.exe` `FUN_004710e0:1578`)
    let letter_fr = item_fr.get(0xCF).expect("French Letter from Mary 0xCF");
    assert!(
        letter_fr.pages.len() >= 2,
        "French Letter from Mary should be multi-page"
    );
    assert!(
        letter_fr.pages[0].contains("Silent Hill"),
        "expected Silent Hill in French Letter from Mary page 0, got: {:?}",
        letter_fr.pages[0]
    );
    assert!(
        !letter_fr.pages[0].contains("restless dreams"),
        "French Letter from Mary must not be English"
    );

    // Render French Inventory screen focused on Photo of Mary (item_id = 20)
    let mut inv_mgr = InventoryManager::new();
    inv_mgr.item_get_now(20); // Photo of Mary
    inv_mgr.item_get_now(21); // Letter from Mary
    let snapshot = InventoryPlayerSnapshot {
        has_any_memo: true,
        ..Default::default()
    };
    let mut inv_screen = InventoryScreen::new();
    inv_screen.open(&inv_mgr);
    inv_screen.screen_fade_alpha = 0.0;
    inv_screen.focus = InventoryFocus::Carousel;
    inv_screen.localized_messages = Some(Arc::clone(&item_fr));

    let mut rast_inv_fr = TextRasterizer::new(1024, 768);
    draw_inventory_screen(
        &inv_screen,
        &inv_mgr,
        &snapshot,
        None,
        None,
        &font,
        &mut rast_inv_fr,
    );
    assert!(count_non_black_pixels(&rast_inv_fr) > 10_000);

    // 1b. Render French Letter from Mary fullscreen Examine overlay (item_id = 21, page 0)
    let mut examine_fr = InventoryScreen::new();
    examine_fr.open(&inv_mgr);
    examine_fr.screen_fade_alpha = 0.0;
    examine_fr.selected_index = 1; // Letter from Mary (`item_id = 21`)
    examine_fr.focus = InventoryFocus::ExamineOverlay;
    examine_fr.examine_phase = ExaminePhase::FullscreenReading;
    examine_fr.examine_rgb = 69.0;
    examine_fr.examine_page = 0;
    examine_fr.localized_messages = Some(Arc::clone(&item_fr));

    let mut rast_examine_fr = TextRasterizer::new(1024, 768);
    draw_inventory_screen(
        &examine_fr,
        &inv_mgr,
        &snapshot,
        None,
        None,
        &font,
        &mut rast_examine_fr,
    );
    assert!(count_non_black_pixels(&rast_examine_fr) > 5_000);

    // 2. Verify French `option_msg_f.mes` renders localized Options Root
    let opt_fr = Arc::new(
        load_localized_mes_table(&roots, "etc/message/option_msg_e.mes", 'f', true)
            .expect("load option_msg_f.mes"),
    );
    assert_eq!(opt_fr.get(0x4C).unwrap().pages[0].trim(), "Langue");
    assert_eq!(opt_fr.get(0x51).unwrap().pages[0].trim(), "Français");

    let mut cfg_fr = AppConfig::default();
    cfg_fr.game.language = GameLanguage::French;
    let mut opt_menu_fr = OptionsMenu::new(cfg_fr);
    opt_menu_fr.set_localized_messages(Some(Arc::clone(&opt_fr)));
    opt_menu_fr.active_tab = OptionsTab::Root;
    opt_menu_fr.selected_index = 6;

    let mut rast_opt_fr = TextRasterizer::new(960, 540);
    draw_options_screen(&opt_menu_fr, &font, &mut rast_opt_fr);
    assert!(count_non_black_pixels(&rast_opt_fr) > 10_000);

    // 2b. Verify French Pause Menu (`option_msg_f.mes` + `m_card_x_msg_f.mes`)
    let mc_fr = Arc::new(
        load_localized_mes_table(&roots, "etc/message/m_card_x_msg_e.mes", 'f', true)
            .expect("load m_card_x_msg_f.mes"),
    );
    let mut pause_fr = PauseMenu::new();
    pause_fr.open(true, "", 0.0);
    pause_fr.selected_index = 2; // CHARGER
    pause_fr.localized_option_messages = Some(opt_fr);
    pause_fr.localized_mc_messages = Some(mc_fr);
    let mut rast_pause_fr = TextRasterizer::new(960, 540);
    draw_pause_screen(&pause_fr, &font, &mut rast_pause_fr);
    assert!(count_non_black_pixels(&rast_pause_fr) > 5_000);

    // 3. Verify Japanese `item_x_msg_j.mes` renders cleanly via lazy 15k-cell AtlasFont
    let item_ja = Arc::new(
        load_localized_mes_table(&roots, "etc/message/item_x_msg_e.mes", 'j', true)
            .expect("load item_x_msg_j.mes"),
    );
    inv_screen.localized_messages = Some(item_ja);
    let mut rast_inv_ja = TextRasterizer::new(1024, 768);
    draw_inventory_screen(
        &inv_screen,
        &inv_mgr,
        &snapshot,
        None,
        None,
        &font,
        &mut rast_inv_ja,
    );
    assert!(count_non_black_pixels(&rast_inv_ja) > 10_000);

    if let Ok(out_dir) = std::env::var("SH2_VISUAL_PROOF_OUT") {
        let dir = Path::new(&out_dir);
        std::fs::create_dir_all(dir).expect("create SH2_VISUAL_PROOF_OUT dir");
        save_rasterizer_png(&rast_inv_fr, &dir.join("sh2_263_inventory_french.png"));
        save_rasterizer_png(
            &rast_examine_fr,
            &dir.join("sh2_263_examine_letter_french.png"),
        );
        save_rasterizer_png(&rast_opt_fr, &dir.join("sh2_263_options_french.png"));
        save_rasterizer_png(&rast_pause_fr, &dir.join("sh2_263_pause_french.png"));
        save_rasterizer_png(&rast_inv_ja, &dir.join("sh2_263_inventory_japanese.png"));
    }
}
