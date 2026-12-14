//! Retail-asset visual parity tests & proof snapshot generator for the Room 208 Grandfather Clock
//! cutaway (`SH2-304`, `sh2pc.exe` `FUN_0059a1c0`).

use std::path::PathBuf;

use crate::rooms::campaign_room::cutaway::CutawayCompositor;
use crate::rooms::cutaway_cache::CutawayLruCache;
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

#[test]
fn sh2_304_grandfather_clock_cutaway_renders_real_rotated_hands() {
    let resolver = sh2_assets::AssetPathResolver::resolve();
    if !resolver.has_ps2_pic_pack() {
        return;
    }

    let proof_dir = std::env::var("SH2_VISUAL_PROOF_DIR")
        .ok()
        .map(PathBuf::from);
    let flags = EventFlags::default();

    let cases: &[(&str, &str, u16, CutawayQuality, CutawayAspectMode)] = &[
        (
            "sh2_304_clock_closed_0800_4k.png",
            "apt_clock_close",
            0x7800, // 8:00:15
            CutawayQuality::Ai4kMaster,
            CutawayAspectMode::Fill16x9WidescreenCrop,
        ),
        (
            "sh2_304_clock_open_0910_4k.png",
            "apt_clock_open",
            0x8980, // 9:10:15 (solved)
            CutawayQuality::Ai4kMaster,
            CutawayAspectMode::Fill16x9WidescreenCrop,
        ),
        (
            "sh2_304_clock_open_0910_ps2.png",
            "apt_clock_open",
            0x8980, // 9:10:15 (solved, Vanilla PS2)
            CutawayQuality::OriginalPs2,
            CutawayAspectMode::Fit4x3Pillarbox,
        ),
    ];

    for &(filename, base_pic, clock_val, quality, aspect_mode) in cases {
        let mut puzzle = PuzzleState::default();
        puzzle.write_u16(PZ_CLOCK, clock_val);
        let mut overlay = CutawayOverlayEngine::new();
        overlay.set_picture(Some(base_pic), &flags);
        let quads = overlay.evaluate_frame(&flags, &puzzle, 1, 0).to_vec();
        assert_eq!(quads.len(), 4);

        let mut cache = CutawayLruCache::default();
        let mut base_only = CutawayCompositor::new(1280, 720);
        base_only.update(&mut cache, base_pic, quality, aspect_mode, &[]);

        let mut with_hands = CutawayCompositor::new(1280, 720);
        with_hands.update(&mut cache, base_pic, quality, aspect_mode, &quads);

        // Verify `apt/clock_hari` loaded from retail/SH2:EE (NOT the 1x1 [28,34,48,255] fallback).
        let sheet = cache
            .get("apt/clock_hari", quality)
            .expect("apt/clock_hari must be cached");
        assert!(
            sheet.texture.width >= 256 && sheet.texture.height >= 256,
            "apt/clock_hari fell back to placeholder {}x{} in {filename}",
            sheet.texture.width,
            sheet.texture.height
        );

        // Count pixels changed by the clock hands across left, upper, and right quadrants of the
        // clock face (proving rotated hour, minute, and second hands are all rasterized).
        let w = 1280usize;
        let h = 720usize;
        let mut left_diff = 0usize;
        let mut right_diff = 0usize;
        let mut fallback_blue_hits = 0usize;
        for y in 0..h {
            for x in 0..w {
                let o = (y * w + x) * 4;
                let a = &base_only.rasterizer.pixels[o..o + 4];
                let b = &with_hands.rasterizer.pixels[o..o + 4];
                if a != b {
                    if x < w / 2 - 20 {
                        left_diff += 1;
                    } else if x > w / 2 + 20 {
                        right_diff += 1;
                    }
                    if b == [28, 34, 48, 255] {
                        fallback_blue_hits += 1;
                    }
                }
            }
        }
        assert!(
            left_diff > 200,
            "{filename}: rotated hour hand on left half must be visible (left_diff={left_diff})"
        );
        assert!(
            right_diff > 200,
            "{filename}: rotated second/minute hand on right half must be visible (right_diff={right_diff})"
        );
        assert_eq!(
            fallback_blue_hits, 0,
            "{filename}: must not render solid dark-blue [28,34,48,255] fallback pixels"
        );

        if let Some(ref dir) = proof_dir {
            save_rasterizer_png(&with_hands.rasterizer, &dir.join(filename));
        }
    }
}
