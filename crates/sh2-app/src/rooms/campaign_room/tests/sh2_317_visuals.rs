//! Retail-asset visual verification & proof PNG generator for **SH2-317**:
//! 1. SaveLoadScreen composited with mid-fade pure-red overlay (`0xFFFF0000`, `alpha = 0.5`,
//!    `mcSaveMenu` `0x00242c70` / `sh2pc.exe` `0x00453d60` `FUN_004eeab0(0xc, 1.5f)`).
//! 2. Neely's Bar (`er09`) map cutaway (`data/pic/out/p_outmape.tex`, `sh2pc.exe` `0x005a1830`).
//! 3. Room 208 (`ap42`) wall-writing cutaway (`data/pic/apt/clock_name.tex`, `sh2pc.exe` `0x00599d90`).

use std::path::PathBuf;

use crate::rooms::campaign_room::cutaway::{CutawayCompositor, EV_SUB_PICTURE_FILTER_ALPHA_U8};
use crate::rooms::campaign_room::messages::{
    draw_campaign_message, load_mes_table, stage_mes_rel_path,
};
use crate::rooms::cutaway_cache::CutawayLruCache;
use sh2_core::campaign::SAVE_FADE_RED_RGB;
use sh2_core::events::{EventFlags, PuzzleState};
use sh2_core::scenario::ScenarioKind;
use sh2_core::{CutawayAspectMode, CutawayOverlayEngine, CutawayQuality};

fn save_rasterizer_png(rast: &sh2_ui::TextRasterizer, out_path: &std::path::Path) {
    if let Some(parent) = out_path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let img =
        image::RgbaImage::from_raw(rast.width as u32, rast.height as u32, rast.pixels.clone())
            .expect("valid RGBA rasterizer buffer");
    img.save(out_path).expect("write visual proof PNG");
}

fn alpha_blend_overlay(base: &mut sh2_ui::TextRasterizer, overlay: &sh2_ui::TextRasterizer) {
    assert_eq!(base.width, overlay.width);
    assert_eq!(base.height, overlay.height);
    for (dst, src) in base
        .pixels
        .as_chunks_mut::<4>()
        .0
        .iter_mut()
        .zip(overlay.pixels.as_chunks::<4>().0.iter())
    {
        let a = f32::from(src[3]) / 255.0;
        let inv = 1.0 - a;
        dst[0] = (f32::from(src[0]) * a + f32::from(dst[0]) * inv).round() as u8;
        dst[1] = (f32::from(src[1]) * a + f32::from(dst[1]) * inv).round() as u8;
        dst[2] = (f32::from(src[2]) * a + f32::from(dst[2]) * inv).round() as u8;
        dst[3] = 255;
    }
}

#[test]
fn sh2_317_save_red_fade_and_cutaways_visual_proof() {
    let resolver = sh2_assets::AssetPathResolver::resolve();
    if !resolver.has_ps2_pic_pack() {
        return;
    }
    let proof_dir = std::env::var("SH2_VISUAL_PROOF_DIR")
        .ok()
        .map(PathBuf::from);
    let font = sh2_ui::AtlasFont::shared(None);

    // 1. Save UI with mid-fade pure-red overlay (`0xFFFF0000`, alpha = 128 -> 50% red fade-in)
    let tex_loader =
        sh2_assets::TextureLoader::new(&resolver.data_dir, resolver.sh2e_dir.as_deref());
    let bg_tex = tex_loader.load_texture("pic/etc/savebg.tex").ok();
    let bg_ref = bg_tex
        .as_ref()
        .map(|t| (t.rgba.as_slice(), t.width, t.height));
    let save_screen = sh2_ui::SaveLoadScreen::new(
        sh2_ui::SaveLoadMode::Save,
        ScenarioKind::LetterFromSilentHeaven,
        sh2_ui::SaveLoadConfig::default(),
    );
    let mut save_rast = sh2_ui::TextRasterizer::new(1280, 720);
    sh2_ui::draw_save_load_screen(&save_screen, bg_ref, font, &mut save_rast);
    save_rast.fill_rect(
        0,
        0,
        1280,
        720,
        [
            SAVE_FADE_RED_RGB[0],
            SAVE_FADE_RED_RGB[1],
            SAVE_FADE_RED_RGB[2],
            128,
        ],
    );
    // Verify red channel dominates after pure-red fade compositing
    let (mut sum_r, mut sum_g, mut sum_b) = (0u64, 0u64, 0u64);
    for px in save_rast.pixels.as_chunks::<4>().0 {
        sum_r += u64::from(px[0]);
        sum_g += u64::from(px[1]);
        sum_b += u64::from(px[2]);
    }
    assert!(
        sum_r > sum_g * 2 && sum_r > sum_b * 2,
        "pure-red save fade must strongly tint SaveLoadScreen red (r={sum_r}, g={sum_g}, b={sum_b})"
    );
    if let Some(ref dir) = proof_dir {
        save_rasterizer_png(&save_rast, &dir.join("sh2_317_save_red_fade.png"));
    }

    // 2. Neely's Bar (`er09`) map cutaway (`data/pic/out/p_outmape.tex`)
    // 3. Room 208 (`ap42`) wall-writing cutaway (`data/pic/apt/clock_name.tex`) + dimmed msg 8
    let flags = EventFlags::default();
    let puzzle = PuzzleState::default();
    let mut cache = CutawayLruCache::default();

    let mut bar_comp = CutawayCompositor::new(1280, 720);
    let mut bar_overlay = CutawayOverlayEngine::new();
    bar_overlay.set_picture(Some("out_p_outmape"), &flags);
    let bar_quads = bar_overlay.evaluate_frame(&flags, &puzzle, 1, 0).to_vec();
    bar_comp.update(
        &mut cache,
        "out_p_outmape",
        CutawayQuality::OriginalPs2,
        CutawayAspectMode::Fit4x3Pillarbox,
        &bar_quads,
    );
    assert!(
        bar_comp.rasterizer.pixels.iter().any(|&b| b != 0),
        "Neely's Bar cutaway out_p_outmape must render non-black pixels"
    );
    if let Some(ref dir) = proof_dir {
        save_rasterizer_png(
            &bar_comp.rasterizer,
            &dir.join("sh2_317_neelys_bar_map_cutaway.png"),
        );
    }

    let stage7_mes = load_mes_table(stage_mes_rel_path(7).expect("stage 7 mes path"), false)
        .expect("retail stage_apart_e2f_msg_e.mes must load");
    let wall_msg = stage7_mes.messages[8].pages[0].clone();
    let mut wall_comp = CutawayCompositor::new(1280, 720);
    let mut wall_overlay = CutawayOverlayEngine::new();
    wall_overlay.set_picture(Some("apt_clock_name"), &flags);
    let wall_quads = wall_overlay.evaluate_frame(&flags, &puzzle, 1, 0).to_vec();
    wall_comp.update(
        &mut cache,
        "apt_clock_name",
        CutawayQuality::OriginalPs2,
        CutawayAspectMode::Fit4x3Pillarbox,
        &wall_quads,
    );
    let mut hud_overlay = sh2_ui::TextRasterizer::new(1280, 720);
    hud_overlay.fill_rect(0, 0, 1280, 720, [0, 0, 0, EV_SUB_PICTURE_FILTER_ALPHA_U8]);
    draw_campaign_message(&mut hud_overlay, &wall_msg);
    alpha_blend_overlay(&mut wall_comp.rasterizer, &hud_overlay);
    assert!(
        wall_comp.rasterizer.pixels.iter().any(|&b| b != 0),
        "Room 208 wall-writing cutaway apt_clock_name must render non-black pixels"
    );
    if let Some(ref dir) = proof_dir {
        save_rasterizer_png(
            &wall_comp.rasterizer,
            &dir.join("sh2_317_room208_wall_writing_cutaway.png"),
        );
    }

    // 4. Representative newly wired campaign cutaways across Act 1 & Act 2 (`SH2-317`):
    //    - Room 208 Clock Memo (`apt_clock_memo`, Stage 7 #2)
    //    - Town West Map (`out_p_outmapw`, Stage 14 #2)
    //    - Labyrinth Hanging Man Riddle (`dls_p_hanging_normal`, Stage 36 #3)
    for (pic_key, out_name) in [
        ("apt_clock_memo", "sh2_317_room208_clock_memo.png"),
        ("out_p_outmapw", "sh2_317_town_west_map.png"),
        ("dls_p_hanging_normal", "sh2_317_hanging_riddle.png"),
    ] {
        let mut comp = CutawayCompositor::new(1280, 720);
        let mut ov = CutawayOverlayEngine::new();
        ov.set_picture(Some(pic_key), &flags);
        let quads = ov.evaluate_frame(&flags, &puzzle, 1, 0).to_vec();
        comp.update(
            &mut cache,
            pic_key,
            CutawayQuality::OriginalPs2,
            CutawayAspectMode::Fit4x3Pillarbox,
            &quads,
        );
        assert!(
            comp.rasterizer.pixels.iter().any(|&b| b != 0),
            "{pic_key} must render non-black pixels"
        );
        if let Some(ref dir) = proof_dir {
            save_rasterizer_png(&comp.rasterizer, &dir.join(out_name));
        }
    }
}

#[test]
fn sh2_317_pause_menu_save_load_not_cleared_during_active_gameplay() {
    use crate::rooms::campaign_room::tick::should_clear_save_load_on_active_gameplay;

    // Pause Menu `Save Anywhere` / `Load Game` closes `pause_menu` while `CampaignPhase` stays
    // `ActiveGameplay` (`was_save_menu_fade_out == false`) -> must NOT clear `save_load`.
    assert!(!should_clear_save_load_on_active_gameplay(false));
    // Exiting a world Red Square save point transitions `SaveMenuFadeOut -> ActiveGameplay`
    // (`was_save_menu_fade_out == true`) -> MUST clear `save_load`.
    assert!(should_clear_save_load_on_active_gameplay(true));
}
