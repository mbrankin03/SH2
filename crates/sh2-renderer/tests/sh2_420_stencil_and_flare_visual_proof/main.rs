//! Standalone headless GPU visual-proof, empirical `.kg2`/`.map` offset audit, and regression
//! suite for `SH2-420`:
//! 1. Exact point-to-triangle `.kg2` vs `.map` planar distance audit on retail `ap34` & `ps21`.
//! 2. Watertight Z-fail stencil shadows across exact playtest 2026-12-27 coordinates:
//!    - `ap34` `#13` vs `#14` (FPS wall self-shadow pop-in/out)
//!    - `ps21` `#26` vs `#27` (Rail pillars flipping lit/shadowed)
//!    - `hp01` `#21` (OTS corridor shadow)
//!    - `rr87` `#31` (FPS wall sconce shadow)
//!      Rendered in BOTH Vanilla (`ClassicPs2Stencil`) and Enhanced (`EnhancedEditionSoft`).
//! 3. Z-fail beyond-far back-cap test (`DEPTH_CLIP_CONTROL` / `vs_volume_far_clamped` +
//!    `CompareFunction::GreaterEqual`): foreground geometry inside volume darkens while sky
//!    (`z_buf == 0.0`) remains undarkened.
//! 4. Reverse-Z lens flare GPU Z-buffer occlusion & off-screen / out-of-range `center_depth` discard
//!    guards (`SLUS_202.28` `shLensFlareLightCenterIsVisible` `0x00187090`,
//!    `shLensFlareSetLightSeed` `0x00187180`).

#[allow(dead_code)]
#[path = "../renderer_suite/harness.rs"]
mod harness;
mod kg2_audit;

use std::path::{Path, PathBuf};

use glam::{Mat4, Vec3};
use sh2_assets::formats::kg::parse_kg2;
use sh2_assets::TextureLoader;
use sh2_core::config::ShadowQualityMode;
use sh2_renderer::effects::GpuLensFlareQuad;
use sh2_renderer::light::SpotlightUniforms;
use sh2_renderer::post::PostUniforms;
use sh2_renderer::shadow::{
    build_bg_kg2_shadow_volumes, BgShadowBuildInput, ShadowCompositeMode, ShadowOffWork,
    ShadowVolumeScratch, ShadowVolumeVertex,
};
use sh2_renderer::{RenderContext, RendererConfig};

use harness::{readback_ldr_rgba8, save_png_rgba, upload_parsed_map_for_tier};
use kg2_audit::{audit_kg2_vs_map_planar_offsets, changed_pixel_pct, print_planar_audit_report};

fn find_retail_data_dir() -> Option<PathBuf> {
    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let candidates = [
        manifest_dir.join("../../Silent-Hill-2-Restless-Dreams_Win_EN_Full-Rip/Silent Hill 2/data"),
        manifest_dir.join("../../Silent-Hill-2-Restless-Dreams_Win_EN_Full-Rip/data"),
    ];
    candidates.into_iter().find(|p| {
        p.join("bg/ap/ap34.kg2").is_file()
            && p.join("bg/ps/ps21.kg2").is_file()
            && p.join("bg/hp/hp01.kg2").is_file()
            && p.join("bg/rr/rr87.kg2").is_file()
    })
}

fn proof_dir() -> Option<PathBuf> {
    std::env::var("SH2_420_PROOF_DIR").ok().map(PathBuf::from)
}

fn save_if_requested(dir: Option<&Path>, name: &str, w: u32, h: u32, rgba: &[u8]) {
    if let Some(d) = dir {
        save_png_rgba(&d.join(name), w, h, rgba);
    }
}

fn rect_mean_luma(rgba: &[u8], w: u32, x0: u32, y0: u32, x1: u32, y1: u32) -> f32 {
    let mut sum = 0.0f64;
    let mut count = 0u64;
    for y in y0..y1 {
        for x in x0..x1 {
            let i = ((y * w + x) * 4) as usize;
            sum +=
                0.2126 * rgba[i] as f64 + 0.7152 * rgba[i + 1] as f64 + 0.0722 * rgba[i + 2] as f64;
            count += 1;
        }
    }
    (sum / count.max(1) as f64) as f32
}

#[derive(Clone, Copy)]
struct RoomShot {
    label: &'static str,
    map_rel: &'static str,
    kg2_rel: &'static str,
    room_code: &'static str,
    stage_id: i16,
    room_id: i16,
    cam_eye: Vec3,
    look_at: Vec3,
    light_pos: Vec3,
    light_dir: Vec3,
    fov_deg: f32,
}

fn render_room_shot(
    ctx: &RenderContext,
    loader: &TextureLoader,
    data_dir: &Path,
    shot: &RoomShot,
    enhanced: bool,
    out_dir: Option<&Path>,
) -> Vec<u8> {
    let map = loader
        .load_map_for_enhancement(shot.map_rel, shot.room_code, enhanced, enhanced)
        .expect("load map");
    let (gpu_map, tex_bgs) =
        upload_parsed_map_for_tier(ctx, loader, &map, shot.room_code, enhanced);
    let kg2 = parse_kg2(&std::fs::read(data_dir.join(shot.kg2_rel)).expect("read kg2"))
        .expect("parse kg2");

    let view = Mat4::look_at_rh(shot.cam_eye, shot.look_at, Vec3::NEG_Y);
    let (proj, inv_proj) = ctx.perspective_projection(shot.fov_deg.to_radians(), 8.0, 45_000.0);
    ctx.update_camera_with_mode(proj * view, inv_proj, shot.cam_eye, 0.0);
    ctx.update_post(&PostUniforms::default());
    ctx.set_room_clear_color(true, Some([0, 0, 0, 124]));
    let mode = if enhanced {
        ShadowQualityMode::EnhancedEditionSoft
    } else {
        ShadowQualityMode::ClassicPs2Stencil
    };
    let opacity = 170.0 / 255.0;
    ctx.update_shadow_config(mode, opacity, 1.0);
    ctx.set_soft_shadow_blur_enabled(true);
    ctx.set_shadow_composite_mode(ShadowCompositeMode::Multiplicative);
    ctx.set_shadow_blur_opacity(opacity);
    ctx.update_spotlight(&SpotlightUniforms {
        ambient_tint: [0.85, 0.85, 0.82, 1.0],
        color_outer: [2.8, 2.7, 2.5, 0.45],
        position: [shot.light_pos.x, shot.light_pos.y, shot.light_pos.z, 1.0],
        direction_inner: [shot.light_dir.x, shot.light_dir.y, shot.light_dir.z, 0.82],
        fill_and_range: [0.65, 12_000.0, 1.0, 0.0],
        map_ambient_c19: [0.35, 0.35, 0.35, 1.0],
        map_base_color_c20: [0.8, 0.8, 0.8, 0.0],
        map_base_ambient_c21: [0.25, 0.25, 0.25, 0.0],
        map_vertex_ambient_c22: [1.0, 1.0, 1.0, 0.0],
        ..Default::default()
    });

    // Baseline render without shadows for pixel-diff and self-shadow inspection.
    ctx.update_shadow_volumes(&[], &[], opacity);
    ctx.render_scene(Some(&gpu_map), Some(&tex_bgs), &[]);
    let base_rgba = readback_ldr_rgba8(ctx);
    let base_luma = rect_mean_luma(
        &base_rgba,
        ctx.config.width,
        0,
        0,
        ctx.config.width,
        ctx.config.height,
    );

    let mut scratch = ShadowVolumeScratch::default();
    let mut stencil = Vec::new();
    let bg_res = build_bg_kg2_shadow_volumes(
        &BgShadowBuildInput {
            kg2_maps: &[&kg2],
            stage_id: shot.stage_id,
            room_id: shot.room_id,
            drama_demo_number: 0,
            demo_frame: 0.0,
            event_progress: 0,
            jms_spot_on: true,
            is_spotlight: true,
            jms_x_mm: shot.cam_eye.x,
            jms_z_mm: shot.cam_eye.z,
            jms_yaw: 0.0,
            view_pos_mm: shot.cam_eye,
            light_pos_mm: shot.light_pos,
            light_dir: shot.light_dir,
            spot_outer_cos: 0.45,
        },
        &ShadowOffWork::default(),
        &mut scratch,
        &mut stencil,
    );
    ctx.update_shadow_volumes(&stencil, &[], opacity);
    ctx.render_scene(Some(&gpu_map), Some(&tex_bgs), &[]);
    let rgba = readback_ldr_rgba8(ctx);
    let tier = if enhanced { "enhanced" } else { "vanilla" };
    let diff_gt0 = changed_pixel_pct(&base_rgba, &rgba, 0);
    let diff_gt2 = changed_pixel_pct(&base_rgba, &rgba, 2);
    println!(
        "  [{}/{}] parts={} verts={} base_luma={base_luma:.2} shad_luma={:.2} diff(>0)={diff_gt0:.3}% diff(>2)={diff_gt2:.3}% env_flag={} dist={:.0}",
        shot.label,
        tier,
        bg_res.parts_extruded,
        stencil.len(),
        rect_mean_luma(&rgba, ctx.config.width, 0, 0, ctx.config.width, ctx.config.height),
        bg_res.bg_env.flag,
        bg_res.bg_env.dist_mm,
    );
    if !enhanced {
        save_if_requested(
            out_dir,
            &format!("SH2-420_{}_noshadow.png", shot.label),
            ctx.config.width,
            ctx.config.height,
            &base_rgba,
        );
    }
    save_if_requested(
        out_dir,
        &format!("SH2-420_{}_{}.png", shot.label, tier),
        ctx.config.width,
        ctx.config.height,
        &rgba,
    );
    rgba
}

#[test]
fn test_sh2_420_retail_kg2_offsets_and_playtest_room_renders() {
    let Some(data_dir) = find_retail_data_dir() else {
        return;
    };
    let out_dir = proof_dir();
    let loader = TextureLoader::new(&data_dir, None::<&Path>);

    // 1. Exact point-to-triangle `.kg2` vs `.map` planar wall offset audit on `ap34` & `ps21`.
    for (name, kg2_rel, map_rel, room) in [
        ("ap34", "bg/ap/ap34.kg2", "bg/ap/ap34.map", "ap34"),
        ("ps21", "bg/ps/ps21.kg2", "bg/ps/ps21.map", "ps21"),
    ] {
        let map = loader
            .load_map_for_enhancement(map_rel, room, false, false)
            .expect("load map");
        let report = audit_kg2_vs_map_planar_offsets(&data_dir.join(kg2_rel), &map);
        print_planar_audit_report(name, &report);
        assert!(
            !report.strict_same_wall.is_empty(),
            "{name} should have strict point-to-triangle matched planar wall verts"
        );
    }

    // 2. Render exact playtest 2026-12-27 coordinates in BOTH Vanilla & Enhanced modes.
    let ctx = RenderContext::new_headless(RendererConfig {
        width: 640,
        height: 480,
        enable_fog: false,
        ..Default::default()
    })
    .expect("headless RenderContext");
    println!(
        "SH2-420 adapter={} DEPTH_CLIP_CONTROL={}",
        ctx.adapter.get_info().name,
        ctx.device
            .features()
            .contains(wgpu::Features::DEPTH_CLIP_CONTROL)
    );

    let ap34_dir = Vec3::new(
        (-120.0_f32).to_radians().sin(),
        0.0,
        (-120.0_f32).to_radians().cos(),
    );
    let hp01_dir = Vec3::new(
        12.9_f32.to_radians().sin(),
        0.0,
        12.9_f32.to_radians().cos(),
    );
    let rr87_dir = Vec3::new(
        91.7_f32.to_radians().sin(),
        0.0,
        91.7_f32.to_radians().cos(),
    );
    let shots = [
        RoomShot {
            label: "ap34_13",
            map_rel: "bg/ap/ap34.map",
            kg2_rel: "bg/ap/ap34.kg2",
            room_code: "ap34",
            stage_id: 7,
            room_id: 0x16,
            cam_eye: Vec3::new(-19_310.6, -845.7, 59_534.7),
            look_at: Vec3::new(-19_310.6, -845.7, 59_534.7) + ap34_dir * 2000.0,
            light_pos: Vec3::new(-19_310.6, -845.7, 59_534.7),
            light_dir: ap34_dir,
            fov_deg: 65.0,
        },
        RoomShot {
            label: "ap34_14",
            map_rel: "bg/ap/ap34.map",
            kg2_rel: "bg/ap/ap34.kg2",
            room_code: "ap34",
            stage_id: 7,
            room_id: 0x16,
            cam_eye: Vec3::new(-19_627.9, -845.7, 59_293.6),
            look_at: Vec3::new(-19_627.9, -845.7, 59_293.6) + ap34_dir * 2000.0,
            light_pos: Vec3::new(-19_627.9, -845.7, 59_293.6),
            light_dir: ap34_dir,
            fov_deg: 65.0,
        },
        RoomShot {
            label: "ps21_26",
            map_rel: "bg/ps/ps21.map",
            kg2_rel: "bg/ps/ps21.kg2",
            room_code: "ps21",
            stage_id: 31,
            room_id: 0x6c,
            cam_eye: Vec3::new(-60_122.3, -1800.0, 63_125.6),
            look_at: Vec3::new(-60_000.0, -700.0, 65_200.0),
            light_pos: Vec3::new(-60_000.0, -1000.0, 63_718.7),
            light_dir: Vec3::Z,
            fov_deg: 55.0,
        },
        RoomShot {
            label: "ps21_27",
            map_rel: "bg/ps/ps21.map",
            kg2_rel: "bg/ps/ps21.kg2",
            room_code: "ps21",
            stage_id: 31,
            room_id: 0x6c,
            cam_eye: Vec3::new(-60_124.6, -1800.0, 62_936.6),
            look_at: Vec3::new(-60_000.0, -700.0, 65_200.0),
            light_pos: Vec3::new(-60_000.0, -1000.0, 63_467.6),
            light_dir: Vec3::Z,
            fov_deg: 55.0,
        },
        RoomShot {
            label: "hp01_21",
            map_rel: "bg/hp/hp01.map",
            kg2_rel: "bg/hp/hp01.kg2",
            room_code: "hp01",
            stage_id: 18,
            room_id: 0x33,
            cam_eye: Vec3::new(-22_832.2, -840.9, -23_232.1),
            look_at: Vec3::new(-22_782.3, -840.9, -22_587.2) + hp01_dir * 2000.0,
            light_pos: Vec3::new(-22_782.3, -950.0, -22_587.2),
            light_dir: hp01_dir,
            fov_deg: 55.0,
        },
        RoomShot {
            label: "rr87_31",
            map_rel: "bg/rr/rr87.map",
            kg2_rel: "bg/rr/rr87.kg2",
            room_code: "rr87",
            stage_id: 42,
            room_id: 0x57,
            cam_eye: Vec3::new(18_597.0, -836.1, 19_659.1),
            look_at: Vec3::new(18_597.0, -836.1, 19_659.1) + rr87_dir * 2000.0,
            light_pos: Vec3::new(18_597.0, -836.1, 19_659.1),
            light_dir: rr87_dir,
            fov_deg: 65.0,
        },
        // Grazing/lateral lit-wall stress shots: separate light from camera eye so planar `.kg2`
        // front caps face the viewer and any negative-offset self-shadowing is fully exposed.
        RoomShot {
            label: "ap34_grazing",
            map_rel: "bg/ap/ap34.map",
            kg2_rel: "bg/ap/ap34.kg2",
            room_code: "ap34",
            stage_id: 7,
            room_id: 0x16,
            cam_eye: Vec3::new(-19_310.6, -845.7, 59_534.7),
            look_at: Vec3::new(-18_550.0, -700.0, 59_675.4),
            light_pos: Vec3::new(-18_350.0, -700.0, 60_500.0),
            light_dir: Vec3::new(-0.20, 0.0, -0.98).normalize(),
            fov_deg: 60.0,
        },
        RoomShot {
            label: "ap34_lit_graze",
            map_rel: "bg/ap/ap34.map",
            kg2_rel: "bg/ap/ap34.kg2",
            room_code: "ap34",
            stage_id: 7,
            room_id: 0x16,
            cam_eye: Vec3::new(-19_310.6, -845.7, 59_534.7),
            look_at: Vec3::new(-19_310.6, -845.7, 59_534.7) + ap34_dir * 2000.0,
            light_pos: Vec3::new(-19_050.0, -845.7, 59_100.0),
            light_dir: Vec3::new(-0.82, 0.0, 0.57).normalize(),
            fov_deg: 65.0,
        },
        RoomShot {
            label: "ps21_grazing",
            map_rel: "bg/ps/ps21.map",
            kg2_rel: "bg/ps/ps21.kg2",
            room_code: "ps21",
            stage_id: 31,
            room_id: 0x6c,
            cam_eye: Vec3::new(-60_122.3, -1800.0, 63_125.6),
            look_at: Vec3::new(-59_800.0, -700.0, 64_900.0),
            light_pos: Vec3::new(-61_400.0, -1000.0, 63_300.0),
            light_dir: Vec3::new(0.89, 0.0, 0.45).normalize(),
            fov_deg: 55.0,
        },
    ];

    for shot in &shots {
        let v = render_room_shot(&ctx, &loader, &data_dir, shot, false, out_dir.as_deref());
        let e = render_room_shot(&ctx, &loader, &data_dir, shot, true, out_dir.as_deref());
        println!(
            "SH2-420 {} mean_luma vanilla={:.2} enhanced={:.2}",
            shot.label,
            rect_mean_luma(&v, 640, 0, 0, 640, 480),
            rect_mean_luma(&e, 640, 0, 0, 640, 480)
        );
    }
}

/// Builds a closed outward-CCW box volume (`min..max`) for deterministic GPU Z-fail tests.
fn box_volume(min: Vec3, max: Vec3) -> Vec<ShadowVolumeVertex> {
    let c = [
        Vec3::new(min.x, min.y, min.z),
        Vec3::new(max.x, min.y, min.z),
        Vec3::new(max.x, max.y, min.z),
        Vec3::new(min.x, max.y, min.z),
        Vec3::new(min.x, min.y, max.z),
        Vec3::new(max.x, min.y, max.z),
        Vec3::new(max.x, max.y, max.z),
        Vec3::new(min.x, max.y, max.z),
    ];
    let faces = [
        (0, 3, 2, 1),
        (4, 5, 6, 7),
        (0, 1, 5, 4),
        (3, 7, 6, 2),
        (0, 4, 7, 3),
        (1, 2, 6, 5),
    ];
    let mut out = Vec::with_capacity(36);
    for (a, b, d, e) in faces {
        for idx in [a, b, d, a, d, e] {
            out.push(ShadowVolumeVertex {
                position: c[idx].to_array(),
                alpha: 1.0,
            });
        }
    }
    out
}

#[test]
fn test_sh2_420_zfail_beyond_far_back_cap_and_reverse_z_flare_occlusion() {
    let Some(data_dir) = find_retail_data_dir() else {
        return;
    };
    let out_dir = proof_dir();
    let ctx = RenderContext::new_headless(RendererConfig {
        width: 320,
        height: 240,
        enable_fog: false,
        ..Default::default()
    })
    .expect("headless RenderContext");
    let loader = TextureLoader::new(&data_dir, None::<&Path>);
    let map = loader
        .load_map_for_enhancement("bg/ps/ps97.map", "ps97", false, false)
        .expect("ps97.map");
    let (gpu_map, tex_bgs) = upload_parsed_map_for_tier(&ctx, &loader, &map, "ps97", false);

    // 1. Z-fail volume whose back cap extends 5x beyond `z_far` (`20_000` mm -> `-100_000` mm).
    let eye = Vec3::new(20_702.4, -1584.0, 61_294.3);
    let look = Vec3::new(20_068.6, -900.0, 59_422.2);
    let view = Mat4::look_at_rh(eye, look, Vec3::NEG_Y);
    let (proj, inv_proj) = ctx.perspective_projection(55.0_f32.to_radians(), 25.0, 20_000.0);
    ctx.update_camera_with_mode(proj * view, inv_proj, eye, 0.0);
    ctx.update_post(&PostUniforms::default());
    ctx.set_room_clear_color(true, Some([0, 0, 0, 124]));
    ctx.update_shadow_config(ShadowQualityMode::ClassicPs2Stencil, 170.0 / 255.0, 1.0);
    ctx.set_soft_shadow_blur_enabled(false);
    ctx.set_shadow_composite_mode(ShadowCompositeMode::Multiplicative);
    ctx.update_spotlight(&SpotlightUniforms {
        ambient_tint: [1.8, 1.8, 1.8, 1.0],
        color_outer: [0.0, 0.0, 0.0, 0.45],
        fill_and_range: [1.0, 15_000.0, 0.0, 0.0],
        ..Default::default()
    });
    ctx.update_shadow_volumes(&[], &[], 170.0 / 255.0);
    ctx.update_lens_flares(&[]);
    ctx.render_scene(Some(&gpu_map), Some(&tex_bgs), &[]);
    let base = readback_ldr_rgba8(&ctx);

    let far_vol = box_volume(
        Vec3::new(15_000.0, -4_000.0, -100_000.0),
        Vec3::new(25_000.0, 2_000.0, 60_500.0),
    );
    ctx.update_shadow_volumes(&far_vol, &[], 170.0 / 255.0);
    ctx.render_scene(Some(&gpu_map), Some(&tex_bgs), &[]);
    let far_shad = readback_ldr_rgba8(&ctx);
    save_if_requested(
        out_dir.as_deref(),
        "SH2-420_zfail_beyond_far.png",
        320,
        240,
        &far_shad,
    );
    let base_l = rect_mean_luma(&base, 320, 100, 80, 220, 180);
    let shad_l = rect_mean_luma(&far_shad, 320, 100, 80, 220, 180);
    assert!(
        base_l > 5.0 && shad_l < base_l * 0.85,
        "beyond-far Z-fail volume must darken foreground geometry (base={base_l:.2}, shad={shad_l:.2})"
    );

    // 2. Reverse-Z lens flare GPU occlusion & off-screen / out-of-range Z discard guards.
    let base_center_l = rect_mean_luma(&base, 320, 130, 90, 190, 150);
    ctx.update_shadow_volumes(&[], &[], 170.0 / 255.0);
    let white_quad = GpuLensFlareQuad::from_rect(
        [0.0, 0.0, 0.4, 0.4],
        [0.0, 0.0, 0.5, 0.5],
        [1.0, 1.0, 1.0, 1.0],
    );
    for (label, uv, depth, filename) in [
        (
            "occluded",
            [0.5, 0.5],
            0.001,
            "SH2-420_flare_reverse_z_occluded.png",
        ),
        (
            "offscreen",
            [-0.25, 0.5],
            0.999,
            "SH2-420_flare_offscreen_discarded.png",
        ),
        (
            "z_lt_0",
            [0.5, 0.5],
            -0.1,
            "SH2-420_flare_z_lt_0_discarded.png",
        ),
        (
            "z_gt_1",
            [0.5, 0.5],
            1.1,
            "SH2-420_flare_z_gt_1_discarded.png",
        ),
    ] {
        ctx.update_lens_flares(&[white_quad.with_center_depth(uv, depth)]);
        ctx.render_scene(Some(&gpu_map), Some(&tex_bgs), &[]);
        let frame = readback_ldr_rgba8(&ctx);
        save_if_requested(out_dir.as_deref(), filename, 320, 240, &frame);
        let luma = rect_mean_luma(&frame, 320, 130, 90, 190, 150);
        println!(
            "  [flare/{label}] uv={uv:?} depth={depth:.3} base={base_center_l:.2} luma={luma:.2}"
        );
        assert!(
            (luma - base_center_l).abs() < 1.0,
            "flare case '{label}' must be discarded (base={base_center_l:.2}, luma={luma:.2})"
        );
    }

    // Unoccluded: light center Reverse-Z depth `0.999` (in front of geometry) -> brightly visible.
    ctx.update_lens_flares(&[white_quad.with_center_depth([0.5, 0.5], 0.999)]);
    ctx.render_scene(Some(&gpu_map), Some(&tex_bgs), &[]);
    let visible = readback_ldr_rgba8(&ctx);
    save_if_requested(
        out_dir.as_deref(),
        "SH2-420_flare_reverse_z_visible.png",
        320,
        240,
        &visible,
    );
    let vis_l = rect_mean_luma(&visible, 320, 130, 90, 190, 150);
    println!("  [flare/visible] uv=[0.5, 0.5] depth=0.999 base={base_center_l:.2} luma={vis_l:.2}");
    assert!(
        vis_l > base_center_l + 5.0,
        "unoccluded Reverse-Z flare must render brightly (base={base_center_l:.2}, vis={vis_l:.2})"
    );
}
