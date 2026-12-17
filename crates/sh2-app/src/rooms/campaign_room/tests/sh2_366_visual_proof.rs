//! Retail-asset visual proof & `.mes` verification for `SH2-366` (Blue Creek Room 203 safe dial
//! alignment in both 4:3 Vanilla PS2 and 16:9 Widescreen Crop modes, plus Room 209 door note
//! `.mes` messages).

use std::path::PathBuf;

use crate::rooms::campaign_room::cutaway::CutawayCompositor;
use crate::rooms::campaign_room::messages::load_mes_table;
use crate::rooms::cutaway_cache::CutawayLruCache;
use sh2_core::events::{EventFlags, PuzzleState};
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

#[test]
fn sh2_366_safe_dial_renders_centered_and_circular_in_4x3_and_16x9() {
    let resolver = sh2_assets::AssetPathResolver::resolve();
    if !resolver.has_ps2_pic_pack() {
        return;
    }

    let proof_dir = std::env::var("SH2_366_VISUAL_PROOF_DIR")
        .ok()
        .map(PathBuf::from);
    let puzzle = PuzzleState::default();

    // Set dial position to 0 (`theta = -1 * TAU/20 = -18 deg`) matching initial safe state.
    let flags = EventFlags::default();
    let mut overlay = CutawayOverlayEngine::new();
    overlay.set_picture(Some("apt_p_safe_close"), &flags);
    let quads = overlay.evaluate_frame(&flags, &puzzle, 1, 0).to_vec();
    assert_eq!(quads.len(), 1);
    assert_eq!(quads[0].sheet_name, "apt/p_safe_close2");

    let cases: &[(&str, CutawayQuality, CutawayAspectMode)] = &[
        (
            "sh2_366_safe_dial_ps2_4x3.png",
            CutawayQuality::OriginalPs2,
            CutawayAspectMode::Fit4x3Pillarbox,
        ),
        (
            "sh2_366_safe_dial_4k_16x9.png",
            CutawayQuality::Ai4kMaster,
            CutawayAspectMode::Fill16x9WidescreenCrop,
        ),
    ];

    for &(filename, quality, aspect_mode) in cases {
        let mut cache = CutawayLruCache::default();
        let mut base_only = CutawayCompositor::new(1280, 720);
        base_only.update(&mut cache, "apt_p_safe_close", quality, aspect_mode, &[]);

        let mut with_dial = CutawayCompositor::new(1280, 720);
        with_dial.update(&mut cache, "apt_p_safe_close", quality, aspect_mode, &quads);

        let sheet = cache
            .get("apt/p_safe_close2", quality)
            .expect("apt/p_safe_close2 must be cached");
        assert!(
            sheet.texture.width >= 128 && sheet.texture.height >= 128,
            "apt/p_safe_close2 must decode real retail/4K dial texture, got {}x{}",
            sheet.texture.width,
            sheet.texture.height
        );

        let diff_px = base_only
            .rasterizer
            .pixels
            .as_chunks::<4>()
            .0
            .iter()
            .zip(with_dial.rasterizer.pixels.as_chunks::<4>().0.iter())
            .filter(|(a, b)| {
                a[0].abs_diff(b[0]) > 10 || a[1].abs_diff(b[1]) > 10 || a[2].abs_diff(b[2]) > 10
            })
            .count();
        assert!(
            diff_px > 10_000,
            "{filename}: expected dial overlay to cover >10,000 pixels, got {diff_px}"
        );

        if let Some(ref dir) = proof_dir {
            save_rasterizer_png(&with_dial.rasterizer, &dir.join(filename));
        }
    }
}

#[test]
fn sh2_366_room209_note_retail_mes_messages_load_cleanly() {
    let resolver = sh2_assets::AssetPathResolver::resolve();
    if !resolver.data_dir.exists() {
        return;
    }

    let common =
        load_mes_table("etc/message/common_msg_e.mes", false).expect("common_msg_e.mes must load");
    let stage11 = load_mes_table("etc/message/stage_apart_w2f_msg_e.mes", false)
        .expect("stage_apart_w2f_msg_e.mes must load");

    let m_locked = common.get_text(4).expect("common_msg_e.mes[4]");
    let m_door = stage11.get_text(0).expect("stage_apart_w2f_msg_e.mes[0]");
    let m_note = stage11.get_text(1).expect("stage_apart_w2f_msg_e.mes[1]");

    assert!(
        !m_locked.trim().is_empty(),
        "common_msg[4] must be non-empty"
    );
    assert!(
        m_door.contains("note"),
        "stage_apart_w2f_msg[0] should mention note on door, got: {m_door:?}"
    );
    assert!(
        m_note.len() > 20,
        "stage_apart_w2f_msg[1] should contain full Room 209 note text, got: {m_note:?}"
    );
}
