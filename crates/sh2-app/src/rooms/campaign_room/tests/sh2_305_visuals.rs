//! Retail-asset visual parity tests & proof snapshot generator for SH2-305:
//! Wood Side 2F `ap42` Grandfather Clock (`sh2pc.exe` `0x0059bff0`) and `ap50` Trash Chute
//! (`sh2pc.exe` `0x0059ade0`) two-step cutaway-before-text presentation (`EvSubPictureDisplay`
//! `0x001aca00` / `0x004a3600` + `EvSubPictureFilter` `0x001acdf0` 50% dim overlay).

use std::path::PathBuf;

use crate::rooms::campaign_room::cutaway::{CutawayCompositor, EV_SUB_PICTURE_FILTER_ALPHA_U8};
use crate::rooms::campaign_room::messages::{
    draw_campaign_message, load_mes_table, stage_mes_rel_path,
};
use crate::rooms::cutaway_cache::CutawayLruCache;
use sh2_assets::formats::mes::interpolate_mes_slots;
use sh2_core::events::{EventFlags, PuzzleState, PZ_CLOCK};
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

fn count_bright_subtitle_pixels(rast: &sh2_ui::TextRasterizer) -> usize {
    let y_start = (rast.height * 72) / 100;
    let y_end = (rast.height * 94) / 100;
    let mut count = 0usize;
    for y in y_start..y_end {
        for x in 0..rast.width {
            let o = (y * rast.width + x) * 4;
            let (r, g, b) = (rast.pixels[o], rast.pixels[o + 1], rast.pixels[o + 2]);
            if r >= 200 && g >= 200 && b >= 200 {
                count += 1;
            }
        }
    }
    count
}

#[test]
fn sh2_305_clock_and_trash_chute_cutaway_step1_unobstructed_and_step2_filtered_text() {
    let resolver = sh2_assets::AssetPathResolver::resolve();
    if !resolver.has_ps2_pic_pack() {
        return;
    }
    let stage7_mes = load_mes_table(stage_mes_rel_path(7).expect("stage 7 mes path"), false)
        .expect("retail stage_apart_e2f_msg_e.mes must load");

    let proof_dir = std::env::var("SH2_VISUAL_PROOF_DIR")
        .ok()
        .map(PathBuf::from);
    let flags = EventFlags::default();
    let mut puzzle = PuzzleState::default();
    puzzle.write_u16(PZ_CLOCK, 0x7800); // 8:00:15

    let mut slots: [Option<String>; 10] = Default::default();
    slots[0] = Some("8".to_owned());
    slots[1] = Some("00".to_owned());
    let clock_msg = interpolate_mes_slots(&stage7_mes.messages[11].pages[0], &slots);
    assert!(
        clock_msg.contains("8:00"),
        "expected interpolated 8:00 in msg 11, got {clock_msg:?}"
    );
    let chute_msg = stage7_mes.messages[15].pages[0].clone();
    assert!(
        chute_msg.to_lowercase().contains("trash chute"),
        "expected trash chute text in msg 15, got {chute_msg:?}"
    );

    let cases: &[(&str, &str, &str, &str)] = &[
        (
            "apt_clock_close",
            &clock_msg,
            "sh2_305_clock_step1_unobstructed.png",
            "sh2_305_clock_step2_with_text.png",
        ),
        (
            "apt_p_dust_in",
            &chute_msg,
            "sh2_305_trash_chute_step1_unobstructed.png",
            "sh2_305_trash_chute_step2_with_text.png",
        ),
    ];

    let mut cache = CutawayLruCache::default();
    for &(pic_key, msg_text, step1_png, step2_png) in cases {
        let mut overlay_engine = CutawayOverlayEngine::new();
        overlay_engine.set_picture(Some(pic_key), &flags);
        let quads = overlay_engine
            .evaluate_frame(&flags, &puzzle, 1, 0)
            .to_vec();

        // Step 1 (`0x0059c0dc` / `0x0059ae84`): unobstructed cutaway still, no dim filter, no text.
        let mut step1 = CutawayCompositor::new(1280, 720);
        step1.update(
            &mut cache,
            pic_key,
            CutawayQuality::OriginalPs2,
            CutawayAspectMode::Fit4x3Pillarbox,
            &quads,
        );

        // Step 2 (`0x0059c124` / `0x0059aed6`): 50% `EvSubPictureFilter` dim (`alpha = 128`) + subtitle.
        let mut step2 = sh2_ui::TextRasterizer::new(1280, 720);
        step2.pixels.copy_from_slice(&step1.rasterizer.pixels);
        let mut hud = sh2_ui::TextRasterizer::new(1280, 720);
        hud.clear();
        hud.fill_rect(0, 0, 1280, 720, [0, 0, 0, EV_SUB_PICTURE_FILTER_ALPHA_U8]);
        draw_campaign_message(&mut hud, msg_text);
        alpha_blend_overlay(&mut step2, &hud);

        let bright_step2 = count_bright_subtitle_pixels(&step2);
        assert!(
            bright_step2 > 200,
            "{pic_key}: step 2 must render visible white subtitle glyphs (bright_step2={bright_step2})"
        );
        // Verify top-center cutaway pixel darkened by ~50% in step 2 (`EvSubPictureFilter`).
        let sample_o = (200 * 1280 + 640) * 4;
        let luma1 = u32::from(step1.rasterizer.pixels[sample_o])
            + u32::from(step1.rasterizer.pixels[sample_o + 1])
            + u32::from(step1.rasterizer.pixels[sample_o + 2]);
        let luma2 = u32::from(step2.pixels[sample_o])
            + u32::from(step2.pixels[sample_o + 1])
            + u32::from(step2.pixels[sample_o + 2]);
        if luma1 > 20 {
            assert!(
                luma2 < luma1,
                "{pic_key}: EvSubPictureFilter must dim cutaway in step 2 (luma1={luma1}, luma2={luma2})"
            );
        }

        if let Some(ref dir) = proof_dir {
            save_rasterizer_png(&step1.rasterizer, &dir.join(step1_png));
            save_rasterizer_png(&step2, &dir.join(step2_png));
        }
    }
}
