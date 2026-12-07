//! Layer 4 offscreen visual proof for the 3-column 3D Silent Hill 2 HDR Calibration Wizard (`SH2-97`).
//!
//! Renders all 3 requested retail 3D scenes (`cb52` Town East daytime fog, `ap22` Wood Side
//! Apartments entrance facing the door, and `ps21` Toluca Prison dark corridor with highlights),
//! registers them via `sh2_ui::options::set_custom_wizard_scenes`, and composites the full
//! 1920x1080 3-column calibration wizard screen.

use std::path::Path;

use sh2_renderer::post::render_hdr_wizard_scenes;
use sh2_ui::options::{
    draw_hdr_calibration_wizard, set_custom_wizard_scenes, OptionsMenu, OptionsSubScreen,
    WizardSceneImage, WizardSceneTriptych,
};
use sh2_ui::{AtlasFont, TextRasterizer};

fn mean_luma_column(rgba: &[u8], w: usize, h: usize, x0: usize, x1: usize) -> f32 {
    let mut sum = 0.0f64;
    let mut count = 0u64;
    for y in (h / 4)..((h * 3) / 4) {
        for x in x0..x1 {
            let i = (y * w + x) * 4;
            sum += 0.2126 * f64::from(rgba[i])
                + 0.7152 * f64::from(rgba[i + 1])
                + 0.0722 * f64::from(rgba[i + 2]);
            count += 1;
        }
    }
    (sum / count.max(1) as f64) as f32
}

#[test]
fn sh2_97_hdr_wizard_3d_scenes_render_and_composite() {
    let rendered = render_hdr_wizard_scenes();
    let proof_dir = std::env::var("SH2_97_WIZARD_PROOF_DIR").ok();
    if let Some(ref dir) = proof_dir {
        let _ = std::fs::create_dir_all(dir);
        for (name, buf) in [
            ("scene_1_town_east_fog.png", &rendered.town_fog),
            (
                "scene_2_wood_side_entrance.png",
                &rendered.apartments_entrance,
            ),
            ("scene_3_toluca_prison.png", &rendered.toluca_prison),
        ] {
            if let Some(rgba) = buf {
                let _ = image::save_buffer(
                    Path::new(dir).join(name),
                    rgba,
                    rendered.width as u32,
                    rendered.height as u32,
                    image::ColorType::Rgba8,
                );
            }
        }
    }

    let wrap = |rgba: Option<Vec<u8>>| {
        rgba.map(|rgba| WizardSceneImage {
            width: rendered.width,
            height: rendered.height,
            rgba,
            has_baked_letterbox: false,
        })
    };
    set_custom_wizard_scenes(WizardSceneTriptych {
        outdoor_fog: wrap(rendered.town_fog),
        dim_indoor: wrap(rendered.apartments_entrance),
        dark_night: wrap(rendered.toluca_prison),
    });

    let font = AtlasFont::load_embedded();
    let mut menu = OptionsMenu::new(sh2_core::AppConfig::default());
    menu.sub_screen = OptionsSubScreen::HdrCalibrationWizard;
    menu.draft_config.video.hdr_output = true;
    menu.hdr_wizard_row = 2; // Brightness highlighted

    let mut rast = TextRasterizer::new(1920, 1080);
    draw_hdr_calibration_wizard(&menu, &font, &mut rast);

    let left_luma = mean_luma_column(&rast.pixels, 1920, 1080, 0, 640);
    let mid_luma = mean_luma_column(&rast.pixels, 1920, 1080, 640, 1280);
    let right_luma = mean_luma_column(&rast.pixels, 1920, 1080, 1280, 1920);
    assert!(
        left_luma > 10.0,
        "Town East fog column should be visibly bright (luma={left_luma:.2})"
    );
    assert!(
        mid_luma > 3.0,
        "Apartments entrance column should be visible (luma={mid_luma:.2})"
    );
    assert!(
        right_luma > 0.5,
        "Toluca Prison column should have visible highlights (luma={right_luma:.2})"
    );

    if let Some(ref dir) = proof_dir {
        image::save_buffer(
            Path::new(dir).join("hdr_wizard_3column_sh2.png"),
            &rast.pixels,
            1920,
            1080,
            image::ColorType::Rgba8,
        )
        .expect("save 3D HDR calibration wizard proof PNG");
    }
}
