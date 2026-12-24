//! Layer 3 & Layer 4 parity tests + visual proof for **SH2-372**:
//! 1. Single Confirm SFX when opening Memo Reader from Inventory (`Item/otn_itemmain.c:529-533`,
//!    `Event/memo.c` `MemoInit` `0x002305f0` — zero duplicate Confirm cue).
//! 2. Full-screen 16:9 widescreen crop framing for scalable memo cutaways (`pic/apt/clock_name.tex`,
//!    `FullscreenImages.h:107` `IsScaled = 1`, `FullscreenImages.cpp:553..578`) vs authentic 4:3
//!    pillarbox under `Fit4x3Pillarbox` and on `pic/etc/p_memo.tex` (`IsScaled = 0`).

use super::harness::save_preview_png_in_env_dir;
use sh2_assets::{AssetPathResolver, TextureLoader};
use sh2_core::events::EventFlags;
use sh2_core::{CutawayAspectMode, FullscreenImageLayout, InventoryManager};
use sh2_ui::inventory::{CornerButton, InventoryFocus, InventoryPlayerSnapshot, InventoryScreen};
use sh2_ui::memo::{
    draw_memo_reader_with_aspect, MemoPhase, MemoReader, MemoRenderTextures,
    DEFAULT_MEMO_BACKDROP_TEX,
};
use sh2_ui::menu::{MenuNavAction, MenuSoundCue};
use sh2_ui::{AtlasFont, TextRasterizer};

#[test]
fn sh2_372_inventory_open_memo_emits_single_confirm_sfx() {
    let mut inv_mgr = InventoryManager::new();
    inv_mgr.restore_items(&[(1, 1)]);
    let mut inv_screen = InventoryScreen::new();
    inv_screen.open(&inv_mgr);
    inv_screen.focus = InventoryFocus::Corner(CornerButton::Memo);

    let snap = InventoryPlayerSnapshot {
        hp: 100.0,
        max_hp: 100.0,
        has_any_memo: true,
        ..Default::default()
    };

    let (primary_cue, _immediate_action) =
        inv_screen.handle_nav(MenuNavAction::Confirm, &inv_mgr, &snap);
    assert_eq!(primary_cue, MenuSoundCue::Confirm);
    let action = inv_screen
        .tick(1.0, &snap)
        .expect("fade-out tick completes with OpenMemo");
    assert_eq!(action, sh2_ui::inventory::InventoryAction::OpenMemo);

    let secondary = crate::ingame_menus::inventory_action_secondary_sound(&action);
    assert_eq!(
        secondary, None,
        "SH2-372: Inventory -> OpenMemo must not emit a duplicate secondary Confirm SFX"
    );
}

#[test]
fn sh2_372_memo_clock_name_fullscreen_16x9_vs_4x3_visual_proof() {
    let resolver = AssetPathResolver::resolve();
    let loader = TextureLoader::new(&resolver.data_dir, resolver.sh2e_dir.as_deref());
    let Ok(tex) = loader.load_texture_for_quality("pic/apt/clock_name.tex", true, false) else {
        return;
    };

    // Flag 74 unlocks Memo catalog entry 13 ("Wall scratches" / "Henry / Mildred / Scott", `clock_name.tex`).
    let mut flags = EventFlags::new();
    flags.set(74, true);

    let mut reader = MemoReader::default();
    reader.open(&flags);
    reader.phase = MemoPhase::ViewingImage;
    reader.dim_alpha = 1.0;
    reader.screen_fade_alpha = 0.0;

    let font = AtlasFont::load_embedded();
    let (w, h) = (1280usize, 720usize);

    // 1. 16:9 Widescreen Crop (`Fill16x9WidescreenCrop`) -> fills edge-to-edge (no pillarboxes, no letterbox bars).
    let fill_layout = FullscreenImageLayout::compute(
        w as f32,
        h as f32,
        "pic/apt/clock_name.tex",
        CutawayAspectMode::Fill16x9WidescreenCrop,
    );
    assert!(fill_layout.is_widescreen_cropped);
    assert!((fill_layout.canvas.canvas_left - 0.0).abs() < 1e-3);
    assert!((fill_layout.canvas.canvas_right - w as f32).abs() < 1e-3);

    let mut rast_fill = TextRasterizer::new(w, h);
    draw_memo_reader_with_aspect(
        &reader,
        None,
        MemoRenderTextures {
            backdrop_rgba: Some((&tex.rgba, tex.width, tex.height)),
            layer_rgba: None,
        },
        None,
        "pic/apt/clock_name.tex",
        CutawayAspectMode::Fill16x9WidescreenCrop,
        &font,
        &mut rast_fill,
    );

    // Left/right outer strips (x=20, x=w-21) and top/bottom inner strips (y=24, y=h-25) must be non-black!
    let px_luma = |rast: &TextRasterizer, x: usize, y: usize| -> u32 {
        let i = (y * rast.width + x) * 4;
        u32::from(rast.pixels[i]) + u32::from(rast.pixels[i + 1]) + u32::from(rast.pixels[i + 2])
    };
    let left_edge_lit = (0..h).filter(|&y| px_luma(&rast_fill, 20, y) > 8).count();
    let top_edge_lit = (0..w).filter(|&x| px_luma(&rast_fill, x, 24) > 8).count();
    assert!(
        left_edge_lit > 100 && top_edge_lit > 200,
        "SH2-372: Fill16x9WidescreenCrop clock_name.tex must fill 16:9 edge-to-edge (left_lit={left_edge_lit}, top_lit={top_edge_lit})"
    );

    save_preview_png_in_env_dir(
        "SH2_PREVIEW_OUT",
        "sh2_372_clock_name_16x9_fill.png",
        &rast_fill.pixels,
        w as u32,
        h as u32,
    );

    // 2. Authentic 4:3 Pillarbox (`Fit4x3Pillarbox`) -> pure black pillarboxes at x=20 and x=w-21.
    let mut rast_fit = TextRasterizer::new(w, h);
    draw_memo_reader_with_aspect(
        &reader,
        None,
        MemoRenderTextures {
            backdrop_rgba: Some((&tex.rgba, tex.width, tex.height)),
            layer_rgba: None,
        },
        None,
        "pic/apt/clock_name.tex",
        CutawayAspectMode::Fit4x3Pillarbox,
        &font,
        &mut rast_fit,
    );
    let fit_left_lit = (0..h).filter(|&y| px_luma(&rast_fit, 20, y) > 0).count();
    assert_eq!(
        fit_left_lit, 0,
        "Fit4x3Pillarbox must preserve pure black 4:3 pillarboxes"
    );
    save_preview_png_in_env_dir(
        "SH2_PREVIEW_OUT",
        "sh2_372_clock_name_4x3_fit.png",
        &rast_fit.pixels,
        w as u32,
        h as u32,
    );

    // 3. `pic/etc/p_memo.tex` (Memo Select list backdrop, `IsScaled = 0`) stays 4:3 even in Fill16x9 mode.
    let list_layout = FullscreenImageLayout::compute(
        w as f32,
        h as f32,
        DEFAULT_MEMO_BACKDROP_TEX,
        CutawayAspectMode::Fill16x9WidescreenCrop,
    );
    assert!(!list_layout.is_widescreen_cropped);
}
