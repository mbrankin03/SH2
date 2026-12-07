//! Unit & headless visual verification tests for the Photo Mode & Director Inspector HUD (`SH2-89`).

use glam::Vec3;
use sh2_debug::{
    DirectorActorSummary, DirectorCameraReadout, PhotoModeState, PhotoModeTab, SafeFrameGuide,
};

use super::*;
use crate::font::TextRasterizer;

fn write_png_if_env_or_artifact(rasterizer: &TextRasterizer, filename: &str) {
    if let Ok(dir) = std::env::var("SH2_PHOTO_MODE_PROOF_DIR") {
        let path = std::path::PathBuf::from(dir).join(filename);
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let img = image::RgbaImage::from_raw(
            rasterizer.width as u32,
            rasterizer.height as u32,
            rasterizer.pixels.clone(),
        )
        .expect("valid RGBA rasterizer buffer");
        img.save(&path).expect("save Photo Mode proof PNG");
    }
}

fn fill_foggy_backdrop(rasterizer: &mut TextRasterizer) {
    let w = rasterizer.width;
    let h = rasterizer.height;
    for y in 0..h {
        let t = (y as f32) / (h.max(1) as f32);
        let r = (36.0 + t * 28.0) as u8;
        let g = (42.0 + t * 30.0) as u8;
        let b = (48.0 + t * 32.0) as u8;
        for x in 0..w {
            let idx = (y * w + x) * 4;
            rasterizer.pixels[idx] = r;
            rasterizer.pixels[idx + 1] = g;
            rasterizer.pixels[idx + 2] = b;
            rasterizer.pixels[idx + 3] = 255;
        }
    }
}

#[test]
fn photo_mode_overlay_renders_cleanly_and_respects_hide_hud() {
    let mut pm = PhotoModeState::default();
    pm.enter(
        Vec3::new(1240.0, -1480.0, 3820.0),
        Vec3::new(1240.0, -1350.0, 2200.0),
        0.0,
        sh2_debug::fov_y_from_focal_mm(35.0),
        None,
    );
    pm.overrides.vignette_strength = 0.25;
    pm.set_toast("Saved screenshots/photo_20261207_220000.png");

    let mut rast = TextRasterizer::new(1280, 720);
    draw_photo_mode_overlay(&pm, 100, &mut rast);
    let non_zero = rast
        .pixels
        .as_chunks::<4>()
        .0
        .iter()
        .filter(|p| p[3] > 0)
        .count();
    assert!(non_zero > 5000, "Photo Mode HUD must draw visible pixels");

    // Composite over a Silent Hill foggy backdrop if generating visual proof PNG
    let mut proof = TextRasterizer::new(1280, 720);
    fill_foggy_backdrop(&mut proof);
    for (dst, src) in proof
        .pixels
        .as_chunks_mut::<4>()
        .0
        .iter_mut()
        .zip(rast.pixels.as_chunks::<4>().0.iter())
    {
        let a = src[3] as f32 / 255.0;
        dst[0] = (src[0] as f32 * a + dst[0] as f32 * (1.0 - a)) as u8;
        dst[1] = (src[1] as f32 * a + dst[1] as f32 * (1.0 - a)) as u8;
        dst[2] = (src[2] as f32 * a + dst[2] as f32 * (1.0 - a)) as u8;
    }
    write_png_if_env_or_artifact(&proof, "sh2_89_photo_mode.png");

    // Hiding HUD suppresses panels & guides cleanly
    pm.overrides.hide_hud = true;
    pm.toast_message = None;
    draw_photo_mode_overlay(&pm, 100, &mut rast);
    let hidden_non_zero = rast
        .pixels
        .as_chunks::<4>()
        .0
        .iter()
        .filter(|p| p[3] > 0)
        .count();
    assert_eq!(
        hidden_non_zero, 0,
        "hide_hud must leave overlay transparent"
    );
}

#[test]
fn director_inspector_overlay_and_safe_frame_guides_render_cleanly() {
    let mut pm = PhotoModeState::default();
    pm.enter(
        Vec3::new(-420.0, -1420.0, 1850.0),
        Vec3::new(0.0, -1380.0, 0.0),
        0.08,
        sh2_debug::fov_y_from_focal_mm(50.0),
        None,
    );
    pm.in_cutscene = true;
    pm.active_tab = PhotoModeTab::Director;
    pm.director.show_overlay = true;
    pm.director.cutscene_paused = true;
    pm.director.safe_frame_guide = SafeFrameGuide::All;
    pm.director.demo_no = 1;
    pm.director.stage_name = "er01".to_string();
    pm.director.scene_frame = 246.0;
    pm.director.max_scene_frame = 869.0;
    pm.director.total_frames = 870;
    pm.director.authored_camera = Some(DirectorCameraReadout {
        eye: Vec3::new(-420.0, -1420.0, 1850.0),
        interest: Vec3::new(0.0, -1380.0, 0.0),
        roll_deg: 4.6,
        plane: 448.0,
        fov_y_deg: 53.1,
        focal_mm: 24.0,
        is_hard_cut: false,
    });
    pm.director.actors = vec![
        DirectorActorSummary {
            slot_index: 0,
            actor_name: "hhh_jms_pos".to_string(),
            visible: true,
            culled_offscreen_4x3: false,
            current_aid: 12,
            subclip_index: 0,
            local_anm_frame: 246.0,
            global_anm_frame: 246.0,
            global_cls_frame: 246.0,
            has_cls: true,
            position: Vec3::new(0.0, 0.0, 0.0),
        },
        DirectorActorSummary {
            slot_index: 1,
            actor_name: "i_letter_pos".to_string(),
            visible: false,
            culled_offscreen_4x3: true,
            current_aid: 4,
            subclip_index: 0,
            local_anm_frame: 246.0,
            global_anm_frame: 246.0,
            global_cls_frame: 0.0,
            has_cls: false,
            position: Vec3::new(1400.0, 0.0, -800.0),
        },
    ];

    let mut rast = TextRasterizer::new(1280, 720);
    draw_photo_mode_overlay(&pm, 100, &mut rast);
    let non_zero = rast
        .pixels
        .as_chunks::<4>()
        .0
        .iter()
        .filter(|p| p[3] > 0)
        .count();
    assert!(
        non_zero > 12000,
        "Director Inspector + safe-frame guides must draw substantial pixels"
    );

    let mut proof = TextRasterizer::new(1280, 720);
    fill_foggy_backdrop(&mut proof);
    for (dst, src) in proof
        .pixels
        .as_chunks_mut::<4>()
        .0
        .iter_mut()
        .zip(rast.pixels.as_chunks::<4>().0.iter())
    {
        let a = src[3] as f32 / 255.0;
        dst[0] = (src[0] as f32 * a + dst[0] as f32 * (1.0 - a)) as u8;
        dst[1] = (src[1] as f32 * a + dst[1] as f32 * (1.0 - a)) as u8;
        dst[2] = (src[2] as f32 * a + dst[2] as f32 * (1.0 - a)) as u8;
    }
    write_png_if_env_or_artifact(&proof, "sh2_89_director_inspector.png");
}
