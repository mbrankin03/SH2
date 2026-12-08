//! Layer 4 offscreen visual proof tests for `SH2-288`:
//! 1. Vanilla PS2 room baseline vs. active E3 2001 Rosetta Stone (`SLPM_123.45`) fog/spot/gamma/noise tuners.
//! 2. E3 2001 wireframe collision primitives (`clDbgDrawPolySPHERE`, `clDbgDrawPolyFAN`,
//!    `clDbgDrawScissorHitPolygon`) rendered over real retail `bg/ca/ca11.map`.
//! 3. Save thumbnail capture downscaling (`160×90` RGBA8) from the rendered 3D framebuffer.

use sh2_assets::AssetPathResolver;
use sh2_core::config::WorldTextureQuality;
use sh2_core::events::STG4_ANGELA_POS_AFTER_DEMO;
use sh2_renderer::{MapDrawItem, RenderContext, RendererConfig};

use super::harness::{
    count_diff_pixels_gt, readback_ldr, save_preview_png_in_env_dir, setup_classic_ps2_fog,
    setup_daytime_draw_env_lighting,
};

#[test]
fn test_sh2_288_layer4_rosetta_tuners_wireframes_and_save_thumbnail() {
    let resolver = AssetPathResolver::resolve();
    if !resolver.data_dir.join("bg/ca/ca11.map").exists() {
        return;
    }

    let Some(ctx) = RenderContext::new_headless(RendererConfig {
        width: 640,
        height: 360,
        enable_hdr: true,
        enable_fog: true,
        enable_post: true,
    }) else {
        return;
    };

    let map = crate::assets::load_map_for_quality_from_roots(
        "bg/ca/ca11.map",
        "ca11",
        WorldTextureQuality::OriginalPs2,
    )
    .expect("load retail ca11.map");
    let map_assets = crate::assets::MapTierAssets::from_map(&ctx, map);

    let eye = glam::Vec3::new(
        STG4_ANGELA_POS_AFTER_DEMO[0] - 900.0,
        STG4_ANGELA_POS_AFTER_DEMO[1] - 1_500.0,
        STG4_ANGELA_POS_AFTER_DEMO[2] - 2_600.0,
    );
    let target = glam::Vec3::new(
        STG4_ANGELA_POS_AFTER_DEMO[0],
        STG4_ANGELA_POS_AFTER_DEMO[1] - 950.0,
        STG4_ANGELA_POS_AFTER_DEMO[2],
    );
    let view = glam::Mat4::look_at_rh(eye, target, glam::Vec3::NEG_Y);
    let (proj, inv_proj) = ctx.perspective_projection(45.0_f32.to_radians(), 100.0, 45_000.0);
    ctx.update_camera(proj * view, inv_proj, eye);
    setup_daytime_draw_env_lighting(&ctx, "CA", 11, eye, target);
    setup_classic_ps2_fog(&ctx, sh2_core::fog::R_FOREST_CEMETERY_ID);

    let map_item = [MapDrawItem::new(
        map_assets.gpu_map.as_ref(),
        Some(&map_assets.texture_bind_groups),
    )];

    // 1. Strict Vanilla PS2 baseline (Rosetta inactive).
    ctx.render_scene_multi_map(&map_item, &[]);
    let vanilla_rgba = readback_ldr(&ctx, "SH2-288 Vanilla Baseline");
    save_preview_png_in_env_dir(
        "SH2_PREVIEW_OUT",
        "sh2_288_vanilla_baseline.png",
        &vanilla_rgba,
        640,
        360,
    );

    // 2. E3 2001 Rosetta Stone (`SLPM_123.45`) live tuners active:
    // `dbg_fogparm_ctl` + `dbg_ambifog_ctl` + `dbg_spotL_ctl` + `dbg_gamma_ctl` + `dbg_noise_set`.
    let mut tuner = sh2_debug::RosettaTunerState::default();
    tuner.apply_command(sh2_debug::RosettaCommand::FogNear(400.0));
    tuner.apply_command(sh2_debug::RosettaCommand::FogFar(6_500.0));
    tuner.apply_command(sh2_debug::RosettaCommand::AmbiFogRgb([180, 95, 75]));
    tuner.apply_command(sh2_debug::RosettaCommand::GammaRgb([176, 176, 176]));
    tuner.apply_command(sh2_debug::RosettaCommand::NoiseIntensity(110));
    assert!(tuner.active);

    let rgb = tuner.ambifog.fog_color_norm().unwrap();
    let fog_u = sh2_renderer::fog::FogUniforms {
        fog_near: tuner.fog.fog_near_mm.unwrap(),
        fog_far: tuner.fog.fog_far_mm.unwrap(),
        density: 1.0,
        fog_color: [rgb[0], rgb[1], rgb[2], 1.0],
        ..sh2_renderer::fog::FogUniforms::default()
    };
    ctx.update_fog(&fog_u);

    ctx.update_post(&sh2_renderer::post::PostUniforms {
        time: 1.0,
        grain_intensity: tuner.noise.effective_grain_intensity(0.0),
        exposure: tuner.gamma.effective_exposure_scale().unwrap_or(1.0),
        frame_count: 1,
        flags: sh2_renderer::post::POST_FLAG_PS2_LCG_NOISE,
        ..sh2_renderer::post::PostUniforms::default()
    });
    ctx.render_scene_multi_map(&map_item, &[]);
    let tuned_rgba = readback_ldr(&ctx, "SH2-288 Rosetta Tuned");
    let tuned_diff = count_diff_pixels_gt(&vanilla_rgba, &tuned_rgba, 8);
    assert!(
        tuned_diff > 5_000,
        "Rosetta fog/gamma/noise tuners must visibly alter rendered scene (diff={tuned_diff})"
    );
    save_preview_png_in_env_dir(
        "SH2_PREVIEW_OUT",
        "sh2_288_rosetta_tuned.png",
        &tuned_rgba,
        640,
        360,
    );

    // 3. E3 2001 wireframe collision primitives over Vanilla room (`PolySPHERE`, `PolyFAN`, `ScissorHitPolygon`).
    let clear_fog = sh2_renderer::fog::FogUniforms {
        density: 0.0,
        ..sh2_renderer::fog::FogUniforms::default()
    };
    ctx.update_fog(&clear_fog);
    ctx.update_post(&sh2_renderer::post::PostUniforms::default());

    let mut debug_lines = Vec::new();
    let cx = STG4_ANGELA_POS_AFTER_DEMO[0] - 200.0;
    let cy = STG4_ANGELA_POS_AFTER_DEMO[1];
    let cz = STG4_ANGELA_POS_AFTER_DEMO[2] - 700.0;

    // `clDbgDrawPolySPHERE` (`0x00143a80`) — red (material 1)
    sh2_debug::build_poly_sphere_debug_lines(
        [cx - 480.0, cy - 950.0, cz],
        300.0,
        1,
        None,
        &mut debug_lines,
    );

    // `clDbgDrawPolyFAN` (`0x00145af0`) — cyan convex 6-gon fan
    let fan_verts: Vec<[f32; 3]> = (0..6)
        .map(|i| {
            let a = (i as f32) * std::f32::consts::TAU / 6.0;
            [
                cx + 420.0 + a.cos() * 280.0,
                cy - 950.0 + a.sin() * 240.0,
                cz,
            ]
        })
        .collect();
    sh2_debug::build_poly_fan_debug_lines(&fan_verts, [0.1, 0.95, 1.0, 1.0], &mut debug_lines);

    // `clDbgDrawScissorHitPolygon` (`0x00143610`) — yellow quad (material 4) + green triangle (material 2)
    sh2_debug::build_scissor_hit_polygon_debug_lines(
        sh2_debug::ScissorHitPolygon::Quad([
            [cx - 220.0, cy - 550.0, cz - 150.0],
            [cx + 220.0, cy - 550.0, cz - 150.0],
            [cx + 220.0, cy - 250.0, cz + 150.0],
            [cx - 220.0, cy - 250.0, cz + 150.0],
        ]),
        4,
        None,
        &mut debug_lines,
    );
    sh2_debug::build_scissor_hit_polygon_debug_lines(
        sh2_debug::ScissorHitPolygon::Triangle([
            [cx - 200.0, cy - 1_250.0, cz],
            [cx + 200.0, cy - 1_250.0, cz],
            [cx, cy - 1_600.0, cz],
        ]),
        2,
        None,
        &mut debug_lines,
    );

    ctx.render_scene_multi_map_with_debug_lines(&map_item, &[], &debug_lines);
    let wire_rgba = readback_ldr(&ctx, "SH2-288 Wireframe Primitives");
    let wire_diff = count_diff_pixels_gt(&vanilla_rgba, &wire_rgba, 8);
    assert!(
        wire_diff > 1_000,
        "E3 wireframe collision primitives must be visibly rendered (diff={wire_diff})"
    );
    save_preview_png_in_env_dir(
        "SH2_PREVIEW_OUT",
        "sh2_288_wireframe_primitives.png",
        &wire_rgba,
        640,
        360,
    );

    // 4. Downscaled save thumbnail (`160×90` RGBA8) from the unobstructed Vanilla gameplay frame.
    let (tw, th, thumb_rgba) = crate::frame::capture::downscale_rgba_thumbnail(
        &vanilla_rgba,
        640,
        360,
        crate::frame::capture::SAVE_THUMBNAIL_WIDTH,
        crate::frame::capture::SAVE_THUMBNAIL_HEIGHT,
    )
    .expect("downscale save thumbnail");
    assert_eq!((tw, th), (160, 90));
    assert_eq!(thumb_rgba.len(), 160 * 90 * 4);
    assert!(
        thumb_rgba
            .as_chunks::<4>()
            .0
            .iter()
            .any(|px| px[0] > 16 || px[1] > 16 || px[2] > 16),
        "Save thumbnail must contain non-blank gameplay pixels"
    );
    save_preview_png_in_env_dir(
        "SH2_PREVIEW_OUT",
        "sh2_288_save_thumbnail.png",
        &thumb_rgba,
        u32::from(tw),
        u32::from(th),
    );
}
