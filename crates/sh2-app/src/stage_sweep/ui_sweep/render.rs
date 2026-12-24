//! Headless CPU UI & cutaway renderer orchestrator for `--ui-sweep` (`SH2-382`).
//!
//! Renders retail Silent Hill 2 Memo cutaways and Paper Maps directly, and delegates Puzzle
//! Cutaways, Inventory, and Save/Load screens to `super::cutaways`.

use std::path::Path;

use sh2_assets::formats::mes::load_localized_mes_table;
use sh2_assets::{AssetPathResolver, DecodedTexture, TextureLoader};
use sh2_core::config::RiddleDifficulty;
use sh2_core::events::{EventFlags, PuzzleState};
use sh2_ui::atlas_font::AtlasFont;
use sh2_ui::font::TextRasterizer;
use sh2_ui::map::{
    draw_paper_map, map_spec, PaperMapPlayerState, PaperMapTextures, PaperMapViewer,
    CHIZU_CURSOR_TEX_PATH,
};
use sh2_ui::memo::{
    draw_memo_reader, resolve_memo_textures, MemoPhase, MemoReader, MemoRenderContext,
    MemoRenderTextures, DEFAULT_MEMO_BACKDROP_TEX,
};
use sh2_ui::puzzle_hud::CARSOL_TEX_PATH;

use crate::stage_sweep::report::save_rgba_png;

use super::checks::{analyze_frame_borders, evaluate_ui_framing, UiAnomalyFlag};
use super::cutaways::{render_inventory_screen, render_puzzle_cutaways, render_save_load_screens};
use super::report::{UiScreenAuditEntry, UiVariantAuditEntry};

/// Helper to load a retail `.tex` or `.tbn2` image from `data/` (strict Vanilla PS2 / retail PC).
pub(super) fn load_retail_tex(loader: &TextureLoader, rel_path: &str) -> Option<DecodedTexture> {
    loader.load_texture_for_quality(rel_path, false, false).ok()
}

/// Loads the retail `font000.png` atlas if present, falling back to the embedded atlas.
pub(super) fn load_sweep_font(resolver: &AssetPathResolver) -> AtlasFont {
    let candidates = [
        AtlasFont::retail_font_path(&resolver.game_root),
        resolver.data_dir.join("etc/font/font000.png"),
    ];
    for p in candidates {
        if p.is_file() {
            if let Some(f) = AtlasFont::load_png(&p) {
                return f;
            }
        }
    }
    AtlasFont::load_embedded()
}

pub(super) fn aspect_label(w: u32, h: u32) -> String {
    let ratio = (w as f32) / (h.max(1) as f32);
    if (ratio - 4.0 / 3.0).abs() < 0.02 {
        format!("4:3 ({w}x{h})")
    } else if (ratio - 16.0 / 9.0).abs() < 0.02 {
        format!("16:9 ({w}x{h})")
    } else {
        format!("{w}x{h}")
    }
}

/// Renders one screen across all requested `(width, height)` resolutions, writes PNGs, and runs
/// automated framing checks.
#[allow(clippy::too_many_arguments)]
pub(super) fn audit_screen_variants<F>(
    screen_id: &str,
    category: &str,
    title: &str,
    source_asset: &str,
    allow_four_sided_margins: bool,
    note: Option<String>,
    resolutions: &[(u32, u32)],
    out_dir: &Path,
    mut render_fn: F,
) -> UiScreenAuditEntry
where
    F: FnMut(&mut TextRasterizer),
{
    let mut variants = Vec::with_capacity(resolutions.len());
    let mut all_ok = true;

    for &(w, h) in resolutions {
        let mut rast = TextRasterizer::new(w as usize, h as usize);
        rast.fill_rect(0, 0, w as usize, h as usize, [0, 0, 0, 255]);
        render_fn(&mut rast);

        let png_rel = format!("pngs/{screen_id}_{w}x{h}.png");
        let png_abs = out_dir.join(&png_rel);
        let save_err = save_rgba_png(&png_abs, w, h, &rast.pixels).err();

        let metrics = analyze_frame_borders(&rast.pixels, w, h);
        let mut anomalies = evaluate_ui_framing(&metrics, w, h, allow_four_sided_margins);
        if save_err.is_some() {
            anomalies.push(UiAnomalyFlag::AssetLoadFailed);
        }
        let passed = anomalies.is_empty();
        if !passed {
            all_ok = false;
        }
        variants.push(UiVariantAuditEntry {
            aspect_label: aspect_label(w, h),
            width: w,
            height: h,
            png_rel_path: png_rel,
            metrics,
            anomalies,
            passed,
        });
    }

    UiScreenAuditEntry {
        screen_id: screen_id.to_string(),
        category: category.to_string(),
        title: title.to_string(),
        source_asset: source_asset.to_string(),
        variants,
        passed: all_ok,
        note,
    }
}

/// Renders all curated retail UI & cutaway screens (Memos, Maps, Puzzles, Inventory, Save/Load)
/// at each resolution in `resolutions` and returns their audit records.
pub(super) fn render_all_ui_screens(
    resolver: &AssetPathResolver,
    font: &AtlasFont,
    resolutions: &[(u32, u32)],
    out_dir: &Path,
) -> Vec<UiScreenAuditEntry> {
    let loader = TextureLoader::new(resolver.data_dir.clone(), resolver.sh2e_dir.clone());
    let mut entries = Vec::new();

    let carsol_tex = load_retail_tex(&loader, CARSOL_TEX_PATH);
    let carsol_ref = carsol_tex
        .as_ref()
        .map(|t| (t.rgba.as_slice(), t.width, t.height));

    // 1. Memo Cutaways (List + Hospital Box Numbers with overlay layer)
    let memo_mes = load_localized_mes_table(
        &[resolver.game_root.as_path()],
        "data/etc/message/memo_x_msg_e.mes",
        'e',
        false,
    );
    let mut memo_flags = EventFlags::new();
    for fid in [50usize, 52, 54, 74, 102, 192] {
        memo_flags.set(fid, true);
    }
    let memo_puzzle = PuzzleState::new();
    let memo_ctx = MemoRenderContext {
        flags: &memo_flags,
        puzzle: &memo_puzzle,
        riddle: RiddleDifficulty::Normal,
    };

    let default_memo_bg = load_retail_tex(&loader, DEFAULT_MEMO_BACKDROP_TEX);
    let mut memo_list = MemoReader::default();
    memo_list.open(&memo_flags);
    memo_list.screen_fade_alpha = 0.0;
    // `p_memo.tex` is an authentic centered notebook floating on a pure-black background.
    entries.push(audit_screen_variants(
        "memo_list",
        "Memo",
        "Memo List (MemoSelect)",
        DEFAULT_MEMO_BACKDROP_TEX,
        true,
        None,
        resolutions,
        out_dir,
        |rast| {
            let texs = MemoRenderTextures {
                backdrop_rgba: default_memo_bg
                    .as_ref()
                    .map(|t| (t.rgba.as_slice(), t.width, t.height)),
                layer_rgba: None,
            };
            draw_memo_reader(
                &memo_list,
                memo_mes.as_ref(),
                texs,
                Some(memo_ctx),
                font,
                rast,
            );
        },
    ));

    let mut memo_box = MemoReader::default();
    memo_box.open(&memo_flags);
    memo_box.screen_fade_alpha = 0.0;
    if let Some(pos) = memo_box.entries.iter().position(|e| e.index == 32) {
        memo_box.selected_index = pos;
        memo_box.phase = MemoPhase::ViewingImage;
        memo_box.dim_alpha = 1.0;
    }
    let (bg_path, layer_path) = memo_box
        .selected_entry()
        .map(|e| resolve_memo_textures(e, &memo_flags))
        .unwrap_or((DEFAULT_MEMO_BACKDROP_TEX, None));
    let box_bg = load_retail_tex(&loader, bg_path);
    let box_layer = layer_path.and_then(|p| load_retail_tex(&loader, p));
    entries.push(audit_screen_variants(
        "memo_hsp_boxnumber",
        "Memo",
        "Memo Cutaway: Hospital Box Numbers",
        bg_path,
        false,
        None,
        resolutions,
        out_dir,
        |rast| {
            let texs = MemoRenderTextures {
                backdrop_rgba: box_bg
                    .as_ref()
                    .map(|t| (t.rgba.as_slice(), t.width, t.height)),
                layer_rgba: box_layer
                    .as_ref()
                    .map(|t| (t.rgba.as_slice(), t.width, t.height)),
            };
            sh2_ui::memo::draw_memo_reader_with_aspect(
                &memo_box,
                memo_mes.as_ref(),
                texs,
                Some(memo_ctx),
                bg_path,
                sh2_core::CutawayAspectMode::Fill16x9WidescreenCrop,
                font,
                rast,
            );
        },
    ));

    // 2. Retail Paper Maps (Town East = 1, Wood Side Apts = 2, Brookhaven Hospital = 3, Hotel = 4)
    let cursor_map_tex = load_retail_tex(&loader, CHIZU_CURSOR_TEX_PATH);
    let cursor_map_ref = cursor_map_tex
        .as_ref()
        .map(|t| (t.rgba.as_slice(), t.width, t.height));
    let map_targets: [(u8, &str, &str); 4] = [
        (1, "map_town_east", "Paper Map: Town East (map1)"),
        (2, "map_woodside", "Paper Map: Wood Side Apartments (map2)"),
        (3, "map_hospital", "Paper Map: Brookhaven Hospital (map3)"),
        (4, "map_hotel", "Paper Map: Lakeview Hotel (map4)"),
    ];
    for (map_id, sid, title) in map_targets {
        let Some(spec) = map_spec(map_id) else {
            continue;
        };
        let sheet = load_retail_tex(&loader, spec.base_tex_path);
        let mark = load_retail_tex(&loader, spec.mark_tex_path);
        let mut viewer = PaperMapViewer::default();
        viewer.open(map_id, false);
        viewer.screen_fade_alpha = 0.0;
        let player = PaperMapPlayerState {
            room_id: 0,
            pos_ps2: (0.0, 0.0),
            yaw_rad: 0.0,
        };
        entries.push(audit_screen_variants(
            sid,
            "Map",
            title,
            spec.base_tex_path,
            false,
            None,
            resolutions,
            out_dir,
            |rast| {
                let texs = PaperMapTextures {
                    sheet_rgba: sheet
                        .as_ref()
                        .map(|t| (t.rgba.as_slice(), t.width, t.height)),
                    mark_atlas_rgba: mark
                        .as_ref()
                        .map(|t| (t.rgba.as_slice(), t.width, t.height)),
                    cursor_rgba: cursor_map_ref,
                };
                draw_paper_map(&viewer, &memo_flags, player, texs, rast);
            },
        ));
    }

    // 3. Puzzle Cutaways, Inventory, and Save/Load
    render_puzzle_cutaways(&loader, carsol_ref, resolutions, out_dir, &mut entries);
    render_inventory_screen(&loader, font, resolutions, out_dir, &mut entries);
    render_save_load_screens(&loader, font, resolutions, out_dir, &mut entries);

    entries
}
