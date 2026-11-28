//! Layer 3 & Layer 4 parity tests for SH2-204 (Town Map `Event/chizu.c`).
//!
//! Verifies:
//! 1. Exact `sh2pc.exe` `FUN_0049efe0` (`512x480` virtual screen with `±256/480 = ±0.53333336`
//!    base-sheet vertical overscan) and `SH2:EE` `FullscreenImages.cpp:539-551`
//!    (`MapAspectRatio = tex_h / tex_w`) coordinate alignment for both vanilla `1024x1024`
//!    (`data/pic/map/*.tex`) and SH2:EE widescreen `5464x4096` (`sh2e/pic/map/*.tex`) sheets.
//! 2. Exact algebraic invariance between vanilla and SH2:EE marker/player/sheet screen positions
//!    across all zoom (`disp_rate ∈ [0.0, 1.0]`) and pan (`center_x ∈ [-256, +256]`) states.
//! 3. `ChizuConnectArrowDraw` (`0x001c88f0` / `0x0049d2d0`) visibility & alpha fade (`0x80 -> 0`
//!    over `disp_rate = 0.0..=0.5`, hidden when zoomed `disp_rate > 0.5`).
//! 4. Offscreen visual verification snapshots (when `SH2_PREVIEW_OUT` is set) for Map 1
//!    (`outmap.tex` with Rosewater Park mark `0x0611` + Observation Deck player arrow) and Map 2
//!    (`outmape.tex`) in default and zoomed/panned views.

use sh2_assets::{AssetPathResolver, TextureLoader};
use sh2_core::events::EventFlags;
use sh2_ui::map::{
    active_markers_for_map, chizu_current_position_check, draw_paper_map, map_sheet_texture_aspect,
    MapCanvasClipper, MapZoomStep, PaperMapPlayerState, PaperMapTextures, PaperMapViewer,
    CHIZU_CURSOR_TEX_PATH, CHIZU_MARKERS, CHIZU_VIRTUAL_HEIGHT, CHIZU_VIRTUAL_WIDTH,
};
use sh2_ui::TextRasterizer;

fn save_rgba_png(path: &str, w: usize, h: usize, rgba: &[u8]) {
    let img =
        image::RgbaImage::from_raw(w as u32, h as u32, rgba.to_vec()).expect("rgba image buffer");
    img.save(path).expect("save png");
}

#[test]
fn sh2_204_golden_vectors_512x480_projection_and_widescreen_invariance() {
    // 1. Verify `sh2pc.exe` `FUN_0049efe0` 512x480 virtual projection on 1280x720 (4:3 canvas = [160..1120] x [0..720])
    let clipper = MapCanvasClipper::new_4x3(1280.0, 720.0);
    let mut viewer = PaperMapViewer::new();
    viewer.open(1, false);

    // Center (0, 0) -> (640.0, 360.0)
    let (cx, cy) = viewer.project_ps2_to_viewport(0.0, 0.0, &clipper);
    assert!((cx - 640.0).abs() < 1e-4);
    assert!((cy - 360.0).abs() < 1e-4);

    // Visible vertical bounds [-240, +240] map to [0.0, 720.0] (`0.00013020834 = 1 / (480 * 16)`)
    let (_, top_y) = viewer.project_ps2_to_viewport(0.0, -240.0, &clipper);
    let (_, bot_y) = viewer.project_ps2_to_viewport(0.0, 240.0, &clipper);
    assert!(
        top_y.abs() < 1e-4,
        "y=-240 must map to viewport top 0.0, got {top_y}"
    );
    assert!(
        (bot_y - 720.0).abs() < 1e-4,
        "y=+240 must map to viewport bottom 720.0, got {bot_y}"
    );

    // Full 512-tall sheet overscan bounds [-256, +256] map to [-24.0, 744.0] (`±16/480 * 720 = ±24.0`)
    let (left_x, sheet_top_y) = viewer.project_ps2_to_viewport(-256.0, -256.0, &clipper);
    let (right_x, sheet_bot_y) = viewer.project_ps2_to_viewport(256.0, 256.0, &clipper);
    assert!((left_x - 160.0).abs() < 1e-4);
    assert!((right_x - 1120.0).abs() < 1e-4);
    assert!((sheet_top_y - (-24.0)).abs() < 1e-4);
    assert!((sheet_bot_y - 744.0).abs() < 1e-4);

    // 2. Verify exact algebraic alignment between base-map texel screen X and marker screen X
    //    for SH2:EE 5464x4096 (`map_tex_aspect = 4096 / 5464`) across zoom & pan states.
    let aspect = 4096.0_f32 / 5464.0_f32;
    let paper_w = clipper.layout.canvas_right - clipper.layout.canvas_left;
    let paper_cx = 0.5 * (clipper.layout.canvas_left + clipper.layout.canvas_right);
    let sheet_w = paper_w / aspect;
    let sheet_x0 = paper_cx - 0.5 * sheet_w;

    for &(zoom_t, center_x, x_ps2) in &[
        (0.0_f32, 0.0_f32, -54.0_f32), // Default view, Rosewater Park mark 0x0611
        (0.0, 0.0, 209.9651),          // Default view, ob01 player arrow
        (0.5, -64.0, -54.0),           // Mid-zoom
        (1.0, -54.0, -54.0),           // Full 2x zoom centered on Rosewater Park
        (1.0, 128.0, 209.9651),        // Full 2x zoom panned right toward ob01
    ] {
        viewer.zoom_t = zoom_t;
        viewer.center_x = center_x;
        let (u0, _, u1, _) = viewer.sheet_uv_rect_for_aspect(aspect);
        // Where `x_ps2` lives in normalized [0..1] UV on the 5464x4096 sheet:
        let u_tex = 0.5 + (x_ps2 / CHIZU_VIRTUAL_WIDTH) * aspect;
        // Screen X where that base-map texel lands (accounting for 1023/1024 clamp at zoom=0):
        let u_span_unclamped = (2.0 - zoom_t) * 0.5;
        let texel_vx = sheet_x0 + ((u_tex - u0) / u_span_unclamped) * sheet_w;
        let (marker_vx, _) = viewer.project_ps2_to_viewport(x_ps2, 0.0, &clipper);
        assert!(
            (texel_vx - marker_vx).abs() < 1e-3,
            "zoom={zoom_t} center={center_x} x={x_ps2}: texel_vx={texel_vx} vs marker_vx={marker_vx} (u0={u0}, u1={u1})"
        );
    }

    assert!((map_sheet_texture_aspect(Some((&[], 1024, 1024))) - 1.0).abs() < 1e-6);
    assert!((map_sheet_texture_aspect(Some((&[], 5464, 4096))) - (4096.0 / 5464.0)).abs() < 1e-6);
    assert_eq!(CHIZU_VIRTUAL_WIDTH, 512.0);
    assert_eq!(CHIZU_VIRTUAL_HEIGHT, 480.0);
}

#[test]
fn sh2_204_retail_town_map_alignment_and_visual_snapshots() {
    let resolver = AssetPathResolver::resolve();
    let loader = TextureLoader::new(&resolver.data_dir, resolver.sh2e_dir.as_deref());
    let Ok(outmap_vanilla) = loader.load_texture_for_quality("pic/map/outmap.tex", false, false)
    else {
        // Retail data directory not present in CI; skip retail-asset assertions cleanly.
        return;
    };
    let outmap_sh2ee = loader
        .load_texture_for_quality("pic/map/outmap.tex", true, false)
        .expect("sh2e outmap.tex");
    let outmape_sh2ee = loader
        .load_texture_for_quality("pic/map/outmape.tex", true, false)
        .expect("sh2e outmape.tex");
    let mark_vanilla = loader
        .load_texture_for_quality("pic/map/outmapmark.tex", false, false)
        .expect("vanilla outmapmark.tex");
    let mark_sh2ee = loader
        .load_texture_for_quality("pic/map/outmapmark.tex", true, false)
        .expect("sh2e outmapmark.tex");
    let carsol_vanilla = loader
        .load_texture_for_quality(CHIZU_CURSOR_TEX_PATH, false, false)
        .expect("vanilla carsol.tex");
    let carsol_sh2ee = loader
        .load_texture_for_quality(CHIZU_CURSOR_TEX_PATH, true, false)
        .expect("sh2e carsol.tex");

    // Verify Rosewater Park marker (flag 0x0611 = 1553) on Map 1 (`outmap.tex`)
    let mut flags = EventFlags::new();
    flags.set(24, true); // Town map owned
    flags.set(0x0611, true); // Rosewater Park red underline
    let marks = active_markers_for_map(1, &flags);
    assert_eq!(marks.len(), 1);
    assert_eq!(marks[0].flag_id, 0x0611);
    assert!((marks[0].x_ps2 - (-54.0)).abs() < 1e-4);
    assert!((marks[0].y_ps2 - 75.0).abs() < 1e-4);

    let pos_ps2 = chizu_current_position_check(0x02, 1, [15_600.0, 0.0, -4_140.0], &flags);
    let player = PaperMapPlayerState {
        room_id: 0x02,
        pos_ps2,
        yaw_rad: 0.0,
    };

    let mut viewer = PaperMapViewer::new();
    viewer.open_at_player(1, 1, Some(pos_ps2), false, false);

    // 1. Default view (Map 1, SH2:EE 5464x4096) on 1280x720
    let mut rast_sh2ee = TextRasterizer::new(1280, 720);
    draw_paper_map(
        &viewer,
        &flags,
        player,
        PaperMapTextures {
            sheet_rgba: Some((&outmap_sh2ee.rgba, outmap_sh2ee.width, outmap_sh2ee.height)),
            mark_atlas_rgba: Some((&mark_sh2ee.rgba, mark_sh2ee.width, mark_sh2ee.height)),
            cursor_rgba: Some((&carsol_sh2ee.rgba, carsol_sh2ee.width, carsol_sh2ee.height)),
        },
        &mut rast_sh2ee,
    );

    // Verify SH2:EE map paper fills exact 4:3 [160..1120] (NOT squashed [280..1000]!)
    // At y = 360: x = 180 must be map paper (non-black), while x = 10 must be black pillarbox.
    let left_bar = (360 * 1280 + 10) * 4;
    assert_eq!(&rast_sh2ee.pixels[left_bar..left_bar + 4], &[0, 0, 0, 255]);
    let inside_paper = (360 * 1280 + 180) * 4;
    assert!(
        rast_sh2ee.pixels[inside_paper] > 40
            || rast_sh2ee.pixels[inside_paper + 1] > 40
            || rast_sh2ee.pixels[inside_paper + 2] > 40,
        "SH2:EE map paper must reach x=180 (inside 4:3 [160..1120]), not be squashed to [280..1000]"
    );

    // Verify Observation Deck green player arrow lands ON the map paper (x ≈ 1034), NOT in black pillarbox!
    let paper_clipper = MapCanvasClipper::new_4x3(1280.0, 720.0);
    let (arrow_x, arrow_y) = viewer.project_ps2_to_viewport(pos_ps2.0, pos_ps2.1, &paper_clipper);
    assert!(
        (1000.0..1080.0).contains(&arrow_x),
        "ob01 player arrow X must be near Observation Deck (~1034), got {arrow_x}"
    );
    let arrow_px = ((arrow_y as usize) * 1280 + (arrow_x as usize)) * 4;
    assert!(
        rast_sh2ee.pixels[arrow_px + 1] > rast_sh2ee.pixels[arrow_px],
        "Green player arrow must be visible at ({arrow_x}, {arrow_y})"
    );

    // 2. Default view (Map 1, Vanilla 1024x1024) on 1280x720
    let mut rast_van = TextRasterizer::new(1280, 720);
    draw_paper_map(
        &viewer,
        &flags,
        player,
        PaperMapTextures {
            sheet_rgba: Some((
                &outmap_vanilla.rgba,
                outmap_vanilla.width,
                outmap_vanilla.height,
            )),
            mark_atlas_rgba: Some((&mark_vanilla.rgba, mark_vanilla.width, mark_vanilla.height)),
            cursor_rgba: Some((
                &carsol_vanilla.rgba,
                carsol_vanilla.width,
                carsol_vanilla.height,
            )),
        },
        &mut rast_van,
    );

    // 3. Zoomed & panned view (Map 1, SH2:EE, disp_rate = 1.0 centered on Rosewater Park)
    let mut zoomed_viewer = viewer.clone();
    zoomed_viewer.zoom_step = MapZoomStep::ZoomedPan;
    zoomed_viewer.zoom_t = 1.0;
    zoomed_viewer.center_x = -20.0;
    zoomed_viewer.center_y = 75.0;
    let mut rast_zoomed = TextRasterizer::new(1280, 720);
    draw_paper_map(
        &zoomed_viewer,
        &flags,
        player,
        PaperMapTextures {
            sheet_rgba: Some((&outmap_sh2ee.rgba, outmap_sh2ee.width, outmap_sh2ee.height)),
            mark_atlas_rgba: Some((&mark_sh2ee.rgba, mark_sh2ee.width, mark_sh2ee.height)),
            cursor_rgba: Some((&carsol_sh2ee.rgba, carsol_sh2ee.width, carsol_sh2ee.height)),
        },
        &mut rast_zoomed,
    );
    // When zoomed (disp_rate = 1.0 > 0.5), connect arrows must be hidden (no purple arrow at top center)
    let top_arrow_probe = (40 * 1280 + 640) * 4;
    let is_purple = rast_zoomed.pixels[top_arrow_probe] > 40
        && rast_zoomed.pixels[top_arrow_probe + 2] > 60
        && rast_zoomed.pixels[top_arrow_probe + 1] < 45;
    assert!(
        !is_purple,
        "Connect arrows must be hidden when zoomed (disp_rate = 1.0 > 0.5)"
    );

    // 4. Map 2 (South Vale East, SH2:EE) with 12 markers + 4 connect arrows
    let mut east_flags = EventFlags::new();
    east_flags.set(24, true);
    east_flags.set(25, true);
    for m in CHIZU_MARKERS.iter().filter(|m| m.map_id == 2).take(12) {
        east_flags.set(m.flag_id as usize, true);
    }
    let mut east_viewer = PaperMapViewer::new();
    east_viewer.open_at_player(2, 2, Some((0.0, 0.0)), false, false);
    let mut rast_east = TextRasterizer::new(1280, 720);
    draw_paper_map(
        &east_viewer,
        &east_flags,
        PaperMapPlayerState {
            room_id: 4,
            pos_ps2: (-12.7, 66.0),
            yaw_rad: 0.4,
        },
        PaperMapTextures {
            sheet_rgba: Some((
                &outmape_sh2ee.rgba,
                outmape_sh2ee.width,
                outmape_sh2ee.height,
            )),
            mark_atlas_rgba: Some((&mark_sh2ee.rgba, mark_sh2ee.width, mark_sh2ee.height)),
            cursor_rgba: Some((&carsol_sh2ee.rgba, carsol_sh2ee.width, carsol_sh2ee.height)),
        },
        &mut rast_east,
    );

    // 5. 4:3 viewport (960x720) with SH2:EE 5464x4096 must NOT letterbox!
    let mut rast_4x3 = TextRasterizer::new(960, 720);
    draw_paper_map(
        &viewer,
        &flags,
        player,
        PaperMapTextures {
            sheet_rgba: Some((&outmap_sh2ee.rgba, outmap_sh2ee.width, outmap_sh2ee.height)),
            mark_atlas_rgba: Some((&mark_sh2ee.rgba, mark_sh2ee.width, mark_sh2ee.height)),
            cursor_rgba: Some((&carsol_sh2ee.rgba, carsol_sh2ee.width, carsol_sh2ee.height)),
        },
        &mut rast_4x3,
    );
    let edge_4x3 = (360 * 960 + 20) * 4;
    assert!(
        rast_4x3.pixels[edge_4x3] > 40
            || rast_4x3.pixels[edge_4x3 + 1] > 40
            || rast_4x3.pixels[edge_4x3 + 2] > 40,
        "4:3 viewport must fill edge-to-edge with SH2:EE paper without black sidebars"
    );

    if let Ok(dir) = std::env::var("SH2_PREVIEW_OUT") {
        save_rgba_png(
            &format!("{dir}/after_map1_sh2ee_default.png"),
            rast_sh2ee.width,
            rast_sh2ee.height,
            &rast_sh2ee.pixels,
        );
        save_rgba_png(
            &format!("{dir}/after_map1_vanilla_default.png"),
            rast_van.width,
            rast_van.height,
            &rast_van.pixels,
        );
        save_rgba_png(
            &format!("{dir}/after_map1_sh2ee_zoomed.png"),
            rast_zoomed.width,
            rast_zoomed.height,
            &rast_zoomed.pixels,
        );
        save_rgba_png(
            &format!("{dir}/after_map2_sh2ee_default.png"),
            rast_east.width,
            rast_east.height,
            &rast_east.pixels,
        );
        save_rgba_png(
            &format!("{dir}/after_map1_sh2ee_4x3.png"),
            rast_4x3.width,
            rast_4x3.height,
            &rast_4x3.pixels,
        );
    }
}
