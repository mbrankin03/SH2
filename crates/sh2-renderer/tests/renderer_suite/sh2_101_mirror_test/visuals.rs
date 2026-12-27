//! Headless GPU visual verification tests for Stenciled Planar Mirror Rendering (`SH2-101`).

use glam::{Mat4, Vec3};
use sh2_assets::formats::texture::{decode_texture_bytes, TextureLoader};
use sh2_renderer::light::SpotlightUniforms;
use sh2_renderer::mirror::PlanarMirrorSpec;
use sh2_renderer::{GpuMap, RenderContext, RendererConfig};

use super::{
    build_map_texture_bgs, game_root, load_james_er01_mesh_and_skin, readback_ldr_rgba8,
    write_ppm_rgb,
};

#[test]
fn headless_render_er01_restroom_mirror_with_james_and_flashlight() {
    let Some(root) = game_root() else {
        return;
    };
    let Some(mut ctx) = RenderContext::new_headless(RendererConfig {
        width: 640,
        height: 360,
        enable_fog: false,
        enable_post: true,
        ..Default::default()
    }) else {
        return;
    };
    ctx.pcss_enabled
        .store(false, std::sync::atomic::Ordering::Relaxed);

    let loader = TextureLoader::new(root.join("data"), Some(root.join("sh2e")));
    let map = loader
        .load_vanilla_map("bg/er/er01.map", "er01")
        .expect("load er01.map");
    let gpu_map = GpuMap::from_map(&ctx.device, &map);
    let map_tex_bgs = build_map_texture_bgs(&ctx, &map, "er01");

    let glas_path = root.join("data/pic/effect/glas03.tbn2");
    let glas_bytes = std::fs::read(&glas_path).expect("read glas03.tbn2");
    let glas = decode_texture_bytes(&glas_bytes, &glas_path).expect("decode glas03.tbn2");
    ctx.upload_mirror_glass_texture(glas.width as u32, glas.height as u32, &glas.rgba);

    let mirror_spec = PlanarMirrorSpec::for_room_and_map(0x01, &map).expect("er01 mirror");
    ctx.set_planar_mirror(Some(mirror_spec));

    let (gpu_mesh, skin, chr_tex_bgs) =
        load_james_er01_mesh_and_skin(&ctx, &root, [-19_606.6, 0.0, 20_429.55]);

    // Camera over James's right shoulder looking into the mirror at X = -20000.0
    let eye = Vec3::new(-18_950.0, -1350.0, 20_650.0);
    let target = Vec3::new(-20_000.0, -1100.0, 20_450.0);
    let view = Mat4::look_at_rh(eye, target, Vec3::new(0.0, -1.0, 0.0));
    let proj =
        sh2_renderer::perspective_rh_reverse_z(45.0_f32.to_radians(), 16.0 / 9.0, 20.0, 50_000.0);
    ctx.update_camera(proj * view, proj.inverse(), eye);

    let mut spot = SpotlightUniforms {
        position: [-19_620.0, -1150.0, 20_430.0, 1.0],
        direction_inner: [-1.0, 0.05, 0.0, 0.90],
        color_outer: [2.2, 2.1, 1.9, 0.65],
        ambient_tint: [1.0, 1.0, 1.0, 2.5],
        fill_and_range: [0.35, 0.0, 0.0, 0.0],
        ps2_falloff_params: [-1.0 / 6000.0, 1.2, 0.0, 0.0],
        ..Default::default()
    };
    spot.point_positions[0] = [-19_000.0, -1300.0, 20_400.0, 500.0];
    spot.point_colors[0] = [0.85, 0.85, 0.80, 6000.0];
    ctx.update_spotlight(&spot);

    ctx.render_scene(
        Some(&gpu_map),
        Some(&map_tex_bgs),
        &[(&gpu_mesh, skin.as_slice(), Some(chr_tex_bgs.as_slice()))],
    );

    let rgba = readback_ldr_rgba8(&ctx);
    if let Ok(out_path) = std::env::var("SH2_MIRROR_ER01_PPM") {
        write_ppm_rgb(&out_path, 640, 360, &rgba);
    }
    let avg_luma: f32 = rgba
        .as_chunks::<4>()
        .0
        .iter()
        .map(|p| 0.299 * p[0] as f32 + 0.587 * p[1] as f32 + 0.114 * p[2] as f32)
        .sum::<f32>()
        / (640.0 * 360.0);
    assert!(
        avg_luma > 2.0,
        "er01 mirror render should be non-black (avg_luma={avg_luma:.2})"
    );
}

#[test]
fn headless_render_ap84_blue_creek_109_mirror() {
    let Some(root) = game_root() else {
        return;
    };
    let Some(ctx) = RenderContext::new_headless(RendererConfig {
        width: 640,
        height: 360,
        enable_fog: false,
        enable_post: true,
        ..Default::default()
    }) else {
        return;
    };
    ctx.pcss_enabled
        .store(false, std::sync::atomic::Ordering::Relaxed);

    let loader = TextureLoader::new(root.join("data"), Some(root.join("sh2e")));
    let map = loader
        .load_vanilla_map("bg/ap/ap84.map", "ap84")
        .expect("load ap84.map");
    let gpu_map = GpuMap::from_map(&ctx.device, &map);
    let map_tex_bgs = build_map_texture_bgs(&ctx, &map, "ap84");

    let mirror_spec = PlanarMirrorSpec::for_room_and_map(0x24, &map).expect("ap84 mirror");
    ctx.set_planar_mirror(Some(mirror_spec));

    // Camera inside Blue Creek Rm 109 looking toward the wall-to-wall mirror at Z = -99995.0
    let eye = Vec3::new(60_000.0, -900.0, -98_800.0);
    let target = Vec3::new(59_900.0, -650.0, -99_995.0);
    let view = Mat4::look_at_rh(eye, target, Vec3::new(0.0, -1.0, 0.0));
    let proj =
        sh2_renderer::perspective_rh_reverse_z(45.0_f32.to_radians(), 16.0 / 9.0, 20.0, 50_000.0);
    ctx.update_camera(proj * view, proj.inverse(), eye);

    let mut spot = SpotlightUniforms {
        position: [60_000.0, -900.0, -99_000.0, 1.0],
        direction_inner: [0.0, 0.1, -1.0, 0.88],
        color_outer: [2.0, 1.9, 1.7, 0.60],
        ambient_tint: [1.0, 1.0, 1.0, 3.0],
        fill_and_range: [0.35, 0.0, 0.0, 0.0],
        ps2_falloff_params: [-1.0 / 6000.0, 1.2, 0.0, 0.0],
        ..Default::default()
    };
    spot.point_positions[0] = [59_900.0, -900.0, -99_000.0, 500.0];
    spot.point_colors[0] = [0.9, 0.85, 0.8, 6000.0];
    ctx.update_spotlight(&spot);

    ctx.render_scene(Some(&gpu_map), Some(&map_tex_bgs), &[]);

    let rgba = readback_ldr_rgba8(&ctx);
    if let Ok(out_path) = std::env::var("SH2_MIRROR_AP84_PPM") {
        write_ppm_rgb(&out_path, 640, 360, &rgba);
    }
    let avg_luma: f32 = rgba
        .as_chunks::<4>()
        .0
        .iter()
        .map(|p| 0.299 * p[0] as f32 + 0.587 * p[1] as f32 + 0.114 * p[2] as f32)
        .sum::<f32>()
        / (640.0 * 360.0);
    assert!(
        avg_luma > 2.0,
        "ap84 mirror render should be non-black (avg_luma={avg_luma:.2})"
    );
}

#[test]
fn headless_render_er01_sh2ee_camera_has_intact_concrete_wall_and_zero_clear_seam() {
    let Some(root) = game_root() else {
        return;
    };
    let Some(ctx) = RenderContext::new_headless(RendererConfig {
        width: 960,
        height: 540,
        enable_fog: false,
        enable_post: true,
        ..Default::default()
    }) else {
        return;
    };
    ctx.pcss_enabled
        .store(false, std::sync::atomic::Ordering::Relaxed);
    ctx.set_room_clear_color(false, Some([0, 255, 255, 255]));

    let loader = TextureLoader::new(root.join("data"), Some(root.join("sh2e")));
    let map = loader
        .load_map_with_hd_overrides("bg/er/er01.map", "er01")
        .expect("load sh2e er01.map");
    let gpu_map = GpuMap::from_map(&ctx.device, &map);
    let map_tex_bgs = build_map_texture_bgs(&ctx, &map, "er01");

    let mirror_spec = PlanarMirrorSpec::for_room_and_gpu_map(0x01, &gpu_map)
        .expect("er01 mirror spec from GpuMap");
    assert!(
        mirror_spec.decal_batch_index.is_some(),
        "er01 GpuMap must resolve authentic mat=10 mirror decal batch"
    );
    ctx.set_planar_mirror(Some(mirror_spec));

    let (gpu_mesh, skin, chr_tex_bgs) =
        load_james_er01_mesh_and_skin(&ctx, &root, [-19_475.0, 0.0, 20_429.6]);

    // Exact `er01.cam` Record #2 camera matching `er_04.png` / opening restroom view
    let eye = Vec3::new(-18_684.0, -1003.0, 20_361.0);
    let target = Vec3::new(-20_036.3, -342.7, 20_513.5);
    let view = Mat4::look_at_rh(eye, target, Vec3::new(0.0, -1.0, 0.0));
    let proj =
        sh2_renderer::perspective_rh_reverse_z(33.0_f32.to_radians(), 16.0 / 9.0, 25.0, 50_000.0);
    ctx.update_camera(proj * view, proj.inverse(), eye);

    let er01_env = sh2_core::lighting::lookup_draw_env("ER", 1).expect("ER room 1 DrawEnv");
    let mut pool = sh2_renderer::light::CharacterLightPool::new();
    let spot = sh2_renderer::light::build_cutscene_light_uniforms(
        &mut pool,
        &sh2_renderer::light::CutsceneLightInput {
            draw_env: Some(er01_env),
            demo_lights: &[],
            ambient_tint: [1.0, 1.0, 1.0, 1.0],
            base_amb_scale: (er01_env.ambient[0]
                .max(er01_env.ambient[1])
                .max(er01_env.ambient[2])
                * 2.2)
                .clamp(0.25, 2.2),
            is_dark_room: false,
            cam_eye: eye,
            actor_pos: Vec3::new(-19_475.0, 0.0, 20_429.6),
            flashlight_suppressed: false,
            dark_trim: 0.0,
        },
    );
    ctx.update_spotlight(&spot);

    ctx.render_scene(
        Some(&gpu_map),
        Some(&map_tex_bgs),
        &[(&gpu_mesh, skin.as_slice(), Some(chr_tex_bgs.as_slice()))],
    );

    let rgba = readback_ldr_rgba8(&ctx);
    if let Ok(out_path) = std::env::var("SH2_MIRROR_ER01_SH2EE_PPM") {
        write_ppm_rgb(&out_path, 960, 540, &rgba);
    }

    let cyan_leak_pixels = rgba
        .as_chunks::<4>()
        .0
        .iter()
        .filter(|p| p[0] < 40 && p[1] > 200 && p[2] > 200)
        .count();
    assert_eq!(
        cyan_leak_pixels, 0,
        "er01 restroom wall/tile junction must have zero clear-color leak pixels"
    );
}
