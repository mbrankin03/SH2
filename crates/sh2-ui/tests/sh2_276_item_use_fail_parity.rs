//! Layer 3 & Layer 4 verification for `SH2-276`: Mary's Letter inventory `Use` action parity.
//!
//! Ground truth:
//! - `SLUS_202.28` `command_kind` (`0x001d3610`) / `sh2pc.exe` `FUN_0046a110` (`0x0046a110`):
//!   Mary's Letter (`0x15` = 21) exposes BOTH `Use` (`item_msg_e[0]`) and `Examine` (`item_msg_e[6]`).
//! - `SLUS_202.28` `event_item_use` (`0x001d3840`, `Item/otn_itemmain.c:1599-1617`) & `font_print`
//!   (`0x001d4c00`, `Item/otn_itemmain.c:2012-2029`): when `ItemEventCheck` (`0x001ae1f0`) returns
//!   `-1`, retail SH2 stays in the Inventory screen and sets `DAT_0116e620 = 1`, displaying
//!   `item_msg_e.mes[0x10]` (`"It looks like I can't use that here."`) in the description box
//!   until Confirm or Cancel is pressed (never closing to gameplay or emitting `common_msg_e[1]` `"No."`).
//!
//! Set `SH2_VISUAL_PROOF_OUT=<dir>` to emit offscreen PNG visual proof.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use sh2_assets::formats::mes::{load_localized_mes_table, parse_mes};
use sh2_core::InventoryManager;
use sh2_ui::atlas_font::AtlasFont;
use sh2_ui::font::TextRasterizer;
use sh2_ui::inventory::{
    draw_inventory_screen, inventory_render_fingerprint, InventoryAction, InventoryFadeTransition,
    InventoryFocus, InventoryPlayerSnapshot, InventoryScreen, ItemCommand, ITEM_MSG_CANT_USE_HERE,
};
use sh2_ui::menu::{MenuNavAction, MenuSoundCue};

const ITEM_ID_MARYS_LETTER: u8 = 0x15; // 21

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

#[test]
fn test_sh2_276_marys_letter_commands_and_cant_use_here_flow() {
    let mut inv = InventoryManager::new();
    inv.item_get_now(ITEM_ID_MARYS_LETTER);
    let snapshot = InventoryPlayerSnapshot::default();

    let mut screen = InventoryScreen::new();
    screen.open(&inv);
    screen.screen_fade_alpha = 0.0;

    // (a) Mary's Letter (`0x15` = 21) MUST expose `[Use, Look]` (`command_kind` `0x001d3610` /
    // `sh2pc.exe` `FUN_0046a110` `0x0046a110`).
    let cmds = screen.commands_for_item(ITEM_ID_MARYS_LETTER, &inv, &snapshot);
    assert_eq!(cmds, vec![ItemCommand::Use, ItemCommand::Look]);

    // Open CommandWindow -> Confirm `Use` -> emits `UseKeyOrPuzzleItem(21)`.
    let (cue_open, act_open) = screen.handle_nav(MenuNavAction::Confirm, &inv, &snapshot);
    assert_eq!(cue_open, MenuSoundCue::Confirm);
    assert_eq!(act_open, InventoryAction::None);
    assert_eq!(screen.focus, InventoryFocus::CommandWindow);

    let (cue_use, act_use) = screen.handle_nav(MenuNavAction::Confirm, &inv, &snapshot);
    assert_eq!(cue_use, MenuSoundCue::Confirm);
    assert_eq!(
        act_use,
        InventoryAction::UseKeyOrPuzzleItem(ITEM_ID_MARYS_LETTER)
    );

    // (b) When `ItemEventCheck` fails, Inventory stays open and displays `item_msg_e[0x10]`.
    let fp_before = inventory_render_fingerprint(&screen, &inv, &snapshot, None, None, (1024, 768));
    screen.show_system_message(ITEM_MSG_CANT_USE_HERE);
    assert!(screen.is_open);
    assert_eq!(screen.fade_transition, InventoryFadeTransition::None);
    assert_eq!(screen.system_message_id, Some(ITEM_MSG_CANT_USE_HERE));
    assert_eq!(
        screen.active_system_message_text(),
        Some("It looks like I can't use that here.")
    );
    let fp_msg = inventory_render_fingerprint(&screen, &inv, &snapshot, None, None, (1024, 768));
    assert_ne!(
        fp_before, fp_msg,
        "render fingerprint must change when system_message_id is active"
    );

    // Directional inputs are ignored while `DAT_0116e620 != 0` (`otn_itemmain.c:2018-2029`).
    let (cue_dir, act_dir) = screen.handle_nav(MenuNavAction::Left, &inv, &snapshot);
    assert_eq!(cue_dir, MenuSoundCue::None);
    assert_eq!(act_dir, InventoryAction::None);
    assert_eq!(screen.system_message_id, Some(ITEM_MSG_CANT_USE_HERE));

    // Confirm dismisses `DAT_0116e620` back to `Carousel`.
    let (cue_dismiss, act_dismiss) = screen.handle_nav(MenuNavAction::Confirm, &inv, &snapshot);
    assert_eq!(cue_dismiss, MenuSoundCue::Cancel);
    assert_eq!(act_dismiss, InventoryAction::None);
    assert_eq!(screen.system_message_id, None);
    assert_eq!(screen.focus, InventoryFocus::Carousel);
    assert!(screen.is_open);

    // Cancel also dismisses `DAT_0116e620` back to `Carousel`.
    screen.show_system_message(ITEM_MSG_CANT_USE_HERE);
    let (cue_cancel, _) = screen.handle_nav(MenuNavAction::Cancel, &inv, &snapshot);
    assert_eq!(cue_cancel, MenuSoundCue::Cancel);
    assert_eq!(screen.system_message_id, None);
    assert_eq!(screen.focus, InventoryFocus::Carousel);
}

#[test]
fn test_sh2_276_retail_mes_indices_and_visual_proof() {
    let Some(root) = find_retail_root() else {
        return;
    };
    let roots = [root.as_path()];

    // (c) Regression guard against retail `item_msg_e.mes` and `common_msg_e.mes`:
    // - `item_msg_e.mes[0x10]` (`16`) MUST be `"It looks like I can't use that here."`
    // - `common_msg_e.mes[1]` MUST be `"No."` (explaining the root cause of SH2-276)
    let item_msg_bytes = std::fs::read(root.join("data/etc/message/item_msg_e.mes"))
        .expect("read retail item_msg_e.mes");
    let item_msg = parse_mes(&item_msg_bytes).expect("parse item_msg_e.mes");
    assert_eq!(
        item_msg.get(ITEM_MSG_CANT_USE_HERE).unwrap().pages[0].trim(),
        "It looks like I can't use that here."
    );

    let common_msg_bytes = std::fs::read(root.join("data/etc/message/common_msg_e.mes"))
        .expect("read retail common_msg_e.mes");
    let common_msg = parse_mes(&common_msg_bytes).expect("parse common_msg_e.mes");
    assert_eq!(common_msg.get(1).unwrap().pages[0].trim(), "No.");

    // Render offscreen Inventory frame showing Mary's Letter with `item_msg_e[0x10]` in the
    // description box (`DAT_0116e620 = 1`).
    let item_en = Arc::new(
        load_localized_mes_table(&roots, "etc/message/item_x_msg_e.mes", 'e', true)
            .expect("load item_x_msg_e.mes"),
    );
    let font = AtlasFont::load_png(&AtlasFont::retail_font_path(&root))
        .expect("load retail sh2e/font/font000.png");

    let mut inv = InventoryManager::new();
    inv.item_get_now(20); // Photo of Mary
    inv.item_get_now(ITEM_ID_MARYS_LETTER); // Letter from Mary
    let snapshot = InventoryPlayerSnapshot {
        has_any_memo: true,
        ..Default::default()
    };

    let mut screen = InventoryScreen::new();
    screen.open(&inv);
    screen.screen_fade_alpha = 0.0;
    screen.selected_index = 1; // Letter from Mary (`0x15`)
    screen.focus = InventoryFocus::Carousel;
    screen.localized_messages = Some(item_en);
    screen.show_system_message(ITEM_MSG_CANT_USE_HERE);
    assert_eq!(
        screen.active_system_message_text(),
        Some("It looks like I can't use that here.")
    );

    let mut rast = TextRasterizer::new(1024, 768);
    draw_inventory_screen(&screen, &inv, &snapshot, None, None, &font, &mut rast);

    let non_black = rast
        .pixels
        .as_chunks::<4>()
        .0
        .iter()
        .filter(|px| px[0] > 16 || px[1] > 16 || px[2] > 16)
        .count();
    assert!(non_black > 10_000, "expected rendered inventory pixels");

    if let Ok(out_dir) = std::env::var("SH2_VISUAL_PROOF_OUT") {
        let out_path = PathBuf::from(out_dir).join("sh2_276_marys_letter_cant_use_here.png");
        save_rasterizer_png(&rast, &out_path);
    }
}
