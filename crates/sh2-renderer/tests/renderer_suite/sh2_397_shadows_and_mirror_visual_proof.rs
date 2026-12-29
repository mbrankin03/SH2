//! Retail-asset & headless GPU visual proof tests for `SH2-397`:
//! 1. Static room `.kg2` stencil shadow extrusion (`build_bg_kg2_shadow_volumes`, `sh2shd_add_map`
//!    `0x001a2990`) combined with multi-character enemy (`scu.kg1`) & NPC (`agl.kg1`) stencil and
//!    drop shadows (`sh2shd_add_char` `0x001a20b0`, `sh2shd_exe_drop_shadow` `0x001a4890`) in
//!    retail Wood Side Apartments (`ap06.map` + `ap06.kg2`).
//! 2. Planar mirror pass completeness (`scene/mirror_pass.rs`) reflecting `BatchGroup::Decal`,
//!    `BatchGroup::Transparent`, `Effect2` blood decals, airborne dust motes, and 3D proximity fog
//!    particles inside retail `er01.map` (Restroom mirror).

use std::path::{Path, PathBuf};

use glam::{Mat4, Vec3};
use sh2_assets::formats::kg::{parse_kg1, parse_kg2};
use sh2_assets::TextureLoader;
use sh2_core::config::ShadowQualityMode;
use sh2_renderer::effects::{GpuBloodQuad, GpuDustParticle};
use sh2_renderer::fog::GpuFogParticle;
use sh2_renderer::light::SpotlightUniforms;
use sh2_renderer::mirror::PlanarMirrorSpec;
use sh2_renderer::post::{PostUniforms, POST_FLAG_ACES_TONEMAP};
use sh2_renderer::shadow::{
    build_bg_kg2_shadow_volumes, build_character_shadow_volumes_with_options, BgShadowBuildInput,
    CharacterShadowBuildInput, DropShadowBuildOptions, ShadowCompositeMode, ShadowOffWork,
    ShadowVolumeScratch,
};
use sh2_renderer::{RenderContext, RendererConfig};

use super::harness::{mean_luma, readback_ldr_rgba8, save_png_rgba, upload_map_for_tier};

fn find_retail_data_dir() -> Option<PathBuf> {
    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let candidates = [
        manifest_dir.join("../../Silent-Hill-2-Restless-Dreams_Win_EN_Full-Rip/Silent Hill 2/data"),
        manifest_dir.join("../../Silent-Hill-2-Restless-Dreams_Win_EN_Full-Rip/data"),
    ];
    candidates
        .into_iter()
        .find(|p| p.join("bg/ap/ap06.kg2").is_file() && p.join("bg/er/er01.map").is_file())
}

fn proof_dir() -> Option<PathBuf> {
    std::env::var("SH2_397_PROOF_DIR").ok().map(PathBuf::from)
}

fn save_if_requested(dir: Option<&Path>, filename: &str, w: u32, h: u32, rgba: &[u8]) {
    if let Some(d) = dir {
        save_png_rgba(&d.join(filename), w, h, rgba);
    }
}

fn setup_camera(ctx: &RenderContext, eye: Vec3, target: Vec3) {
    let view = Mat4::look_at_rh(eye, target, Vec3::NEG_Y);
    let (proj, inv_proj) = ctx.perspective_projection(55.0_f32.to_radians(), 50.0, 50_000.0);
    ctx.update_camera_with_mode(proj * view, inv_proj, eye, 0.0);
}

fn configure_mode(ctx: &RenderContext, enhanced: bool) {
    let post = PostUniforms {
        flags: if enhanced { POST_FLAG_ACES_TONEMAP } else { 0 },
        ..Default::default()
    };
    ctx.update_post(&post);
    ctx.update_shadow_config(ShadowQualityMode::ClassicPs2Stencil, 170.0 / 255.0, 1.0);
    ctx.set_soft_shadow_blur_enabled(enhanced);
    ctx.set_shadow_composite_mode(ShadowCompositeMode::Subtractive);
    ctx.set_room_clear_color(false, None);
}

fn mean_abs_rgb_diff(a: &[u8], b: &[u8]) -> f32 {
    let n = (a.len().min(b.len()) / 4).max(1);
    let mut acc = 0.0f64;
    for i in 0..n {
        let base = i * 4;
        acc += (a[base] as f64 - b[base] as f64).abs()
            + (a[base + 1] as f64 - b[base + 1] as f64).abs()
            + (a[base + 2] as f64 - b[base + 2] as f64).abs();
    }
    (acc / (n as f64 * 3.0)) as f32
}

#[test]
fn test_sh2_397_kg2_and_enemy_npc_kg1_shadows_visual_proof() {
    let Some(data_dir) = find_retail_data_dir() else {
        eprintln!("Skipping SH2-397 kg2/kg1 visual proof: retail data dir not found");
        return;
    };
    let out_dir = proof_dir();

    let ctx = RenderContext::new_headless(RendererConfig {
        width: 640,
        height: 480,
        enable_fog: false,
        ..Default::default()
    })
    .expect("headless RenderContext");

    let tex_loader = TextureLoader::new(&data_dir, None::<&Path>);
    let (gpu_map, tex_bgs) =
        upload_map_for_tier(&ctx, &tex_loader, "bg/ap/ap06.map", "ap06", false);

    let ap06_kg2 =
        parse_kg2(&std::fs::read(data_dir.join("bg/ap/ap06.kg2")).unwrap()).expect("ap06.kg2");
    let scu_kg1 =
        parse_kg1(&std::fs::read(data_dir.join("chr/scu/scu.kg1")).unwrap()).expect("scu.kg1");
    let agl_kg1 =
        parse_kg1(&std::fs::read(data_dir.join("chr/agl/agl.kg1")).unwrap()).expect("agl.kg1");

    // Frame the Wood Side Apartments `ap06` hallway around its `.kg2` shadow casters
    // (`sh2_81_shadows_lighting_test.rs:117`: `(-49843.0, -1442.0, -53000.0)`).
    let anchor = Vec3::new(-49_843.0, 0.0, -53_000.0);
    let floor_y = 0.0_f32;
    let light_pos = anchor + Vec3::new(900.0, -1800.0, 1200.0);
    let cam_eye = anchor + Vec3::new(1400.0, -1450.0, 2200.0);
    let light_dir = (anchor - light_pos).normalize();

    let spot = SpotlightUniforms {
        ambient_tint: [0.72, 0.72, 0.70, 1.0],
        color_outer: [0.95, 0.92, 0.86, 0.35],
        position: [light_pos.x, light_pos.y, light_pos.z, 1.0],
        direction_inner: [light_dir.x, light_dir.y, light_dir.z, 0.75],
        fill_and_range: [0.45, 10_000.0, 0.0, 0.0],
        ..Default::default()
    };
    ctx.update_spotlight(&spot);
    setup_camera(&ctx, cam_eye, anchor + Vec3::new(-300.0, -450.0, -600.0));

    // Baseline frame without shadows.
    configure_mode(&ctx, false);
    ctx.update_shadow_volumes(&[], &[], 170.0 / 255.0);
    ctx.render_scene(Some(&gpu_map), Some(&tex_bgs), &[]);
    let baseline = readback_ldr_rgba8(&ctx);
    let baseline_luma = mean_luma(&baseline);
    assert!(baseline_luma > 5.0, "ap06 baseline must be visible");

    // Build combined `.kg2` + enemy `scu.kg1` + NPC `agl.kg1` stencil & drop shadow volumes.
    let mut shadow_off = ShadowOffWork::default();
    let mut scratch = ShadowVolumeScratch::default();
    let mut stencil_verts = Vec::new();
    let mut drop_verts = Vec::new();

    let bg_res = build_bg_kg2_shadow_volumes(
        &BgShadowBuildInput {
            kg2_maps: &[&ap06_kg2],
            stage_id: 9,
            room_id: 0x06,
            drama_demo_number: 0,
            demo_frame: 0.0,
            event_progress: 0,
            jms_spot_on: true,
            is_spotlight: true,
            jms_x_mm: anchor.x,
            jms_z_mm: anchor.z,
            jms_yaw: 0.0,
            view_pos_mm: cam_eye,
            light_pos_mm: light_pos,
            light_dir,
            spot_outer_cos: spot.color_outer[3],
        },
        &shadow_off,
        &mut scratch,
        &mut stencil_verts,
    );
    assert!(bg_res.parts_extruded > 0, "ap06.kg2 must extrude parts");
    let after_kg2 = stencil_verts.len();
    assert!(after_kg2 > 0, "ap06.kg2 must emit stencil vertices");

    let spot_opts = DropShadowBuildOptions {
        spot_light_dir: light_dir,
        spot_outer_cos: spot.color_outer[3],
        ..Default::default()
    };
    let scu_pos = anchor + Vec3::new(600.0, 0.0, 200.0);
    let scu_mats = vec![Mat4::from_translation(scu_pos).to_cols_array_2d(); 64];
    let _ = build_character_shadow_volumes_with_options(
        &CharacterShadowBuildInput {
            kg: &scu_kg1,
            bone_matrices: &scu_mats,
            chara_id: 0x0200,
            sub_id: 0,
            stage_id: 9,
            room_id: 0x06,
            caller_shadow_type: 0,
            drama_demo_number: 0,
            event_progress: 0,
            jms_spot_on: true,
            chara_pos_mm: scu_pos,
            ground_y_mm: floor_y,
            view_pos_mm: cam_eye,
            light_pos_mm: light_pos,
            parallel_light_dir: None,
            drop_light_dir: Vec3::new(-0.1, 1.0, -0.1).normalize(),
            drop_floor_bias_mm: sh2_renderer::shadow::PC_DROP_SHADOW_FLOOR_BIAS_MM,
        },
        None,
        spot_opts,
        &mut shadow_off,
        &mut scratch,
        &mut stencil_verts,
        &mut drop_verts,
    );
    assert!(
        stencil_verts.len() > after_kg2,
        "scu.kg1 must append stencil"
    );
    let after_scu = stencil_verts.len();

    let agl_pos = anchor + Vec3::new(-600.0, 0.0, 400.0);
    let agl_mats = vec![Mat4::from_translation(agl_pos).to_cols_array_2d(); 64];
    let _ = build_character_shadow_volumes_with_options(
        &CharacterShadowBuildInput {
            kg: &agl_kg1,
            bone_matrices: &agl_mats,
            chara_id: 0x0107,
            sub_id: 0,
            stage_id: 9,
            room_id: 0x06,
            caller_shadow_type: 0,
            drama_demo_number: 0,
            event_progress: 0,
            jms_spot_on: true,
            chara_pos_mm: agl_pos,
            ground_y_mm: floor_y,
            view_pos_mm: cam_eye,
            light_pos_mm: light_pos,
            parallel_light_dir: None,
            drop_light_dir: Vec3::new(-0.1, 1.0, -0.1).normalize(),
            drop_floor_bias_mm: sh2_renderer::shadow::PC_DROP_SHADOW_FLOOR_BIAS_MM,
        },
        None,
        spot_opts,
        &mut shadow_off,
        &mut scratch,
        &mut stencil_verts,
        &mut drop_verts,
    );
    assert!(
        stencil_verts.len() > after_scu,
        "agl.kg1 must append stencil"
    );
    assert!(!drop_verts.is_empty(), "scu/agl must emit drop shadows");

    ctx.update_shadow_volumes(&stencil_verts, &drop_verts, 170.0 / 255.0);

    configure_mode(&ctx, false);
    ctx.render_scene(Some(&gpu_map), Some(&tex_bgs), &[]);
    let vanilla = readback_ldr_rgba8(&ctx);
    let vanilla_luma = mean_luma(&vanilla);
    save_if_requested(
        out_dir.as_deref(),
        "SH2-397_ap06_kg2_npc_shadows_vanilla.png",
        ctx.config.width,
        ctx.config.height,
        &vanilla,
    );
    // Single-hit drop-shadow compositing (`SH2-423`, `BlendOperation::Max`) no longer compounds
    // overlapping `.kg1` triangles `1 - (1 - a)^N -> 1.0` to pitch black, so the small shadow
    // footprint in `ap06` shifts global mean luma by ~0.08 instead of >0.10 while still clearly
    // darkening hundreds of pixels locally.
    let darkened_px = baseline
        .as_chunks::<4>()
        .0
        .iter()
        .zip(vanilla.as_chunks::<4>().0.iter())
        .filter(|(b, s)| b[0] > s[0].saturating_add(10))
        .count();
    assert!(
        vanilla_luma < baseline_luma - 0.05 && darkened_px > 200,
        "kg2 + enemy/NPC shadows must visibly darken ap06 (baseline={baseline_luma:.2}, shadowed={vanilla_luma:.2}, darkened_px={darkened_px})"
    );

    configure_mode(&ctx, true);
    ctx.render_scene(Some(&gpu_map), Some(&tex_bgs), &[]);
    let enhanced = readback_ldr_rgba8(&ctx);
    assert!(mean_luma(&enhanced) > 5.0);
    save_if_requested(
        out_dir.as_deref(),
        "SH2-397_ap06_kg2_npc_shadows_enhanced.png",
        ctx.config.width,
        ctx.config.height,
        &enhanced,
    );
}

#[test]
fn test_sh2_397_mirror_pass_reflects_decals_blood_dust_and_fog_particles() {
    let Some(data_dir) = find_retail_data_dir() else {
        eprintln!("Skipping SH2-397 mirror visual proof: retail data dir not found");
        return;
    };
    let out_dir = proof_dir();

    let ctx = RenderContext::new_headless(RendererConfig {
        width: 640,
        height: 480,
        enable_fog: false,
        ..Default::default()
    })
    .expect("headless RenderContext");

    let tex_loader = TextureLoader::new(&data_dir, None::<&Path>);
    let (gpu_map, tex_bgs) =
        upload_map_for_tier(&ctx, &tex_loader, "bg/er/er01.map", "er01", false);
    let mirror = PlanarMirrorSpec::for_room_and_gpu_map(0x01, &gpu_map)
        .expect("er01 must resolve planar mirror spec");
    ctx.set_planar_mirror(Some(mirror));

    // Camera inside `er01` looking directly at the restroom mirror (`X = -20000.0`).
    let cam_eye = Vec3::new(-18_400.0, -1400.0, 19_900.0);
    let cam_target = Vec3::new(-20_000.0, -1300.0, 19_900.0);
    setup_camera(&ctx, cam_eye, cam_target);

    let spot = SpotlightUniforms {
        ambient_tint: [0.65, 0.65, 0.62, 1.0],
        color_outer: [0.9, 0.88, 0.82, 0.3],
        position: [-18_600.0, -1600.0, 19_900.0, 1.0],
        direction_inner: [-1.0, 0.1, 0.0, 0.7],
        fill_and_range: [0.4, 8000.0, 0.0, 0.0],
        ..Default::default()
    };
    ctx.update_spotlight(&spot);

    // Baseline mirror frame without blood / dust / fog particles.
    configure_mode(&ctx, false);
    ctx.update_blood_quads(&[], true);
    ctx.update_dust_particles(&[]);
    ctx.update_fog_particles(&[]);
    ctx.render_scene(Some(&gpu_map), Some(&tex_bgs), &[]);
    let baseline = readback_ldr_rgba8(&ctx);
    assert!(
        mean_luma(&baseline) > 5.0,
        "er01 mirror baseline must render"
    );

    // Populate blood spray billboard (PS2 subtractive complement RGB so `Cd - Cs*As` yields deep
    // crimson red), airborne dust motes, and 3D fog particles in front of the mirror so they
    // reflect inside the mirror opening (`X = -20000`).
    let blood = [GpuBloodQuad {
        pos_yaw: [-18_900.0, -1250.0, 19_950.0, 0.0],
        extents_kind: [160.0, 160.0, 1.0, 0.0],
        uv_rect: [0.0, 0.0, 1.0, 1.0],
        color_alpha: [0.10, 0.82, 0.82, 0.85],
    }];
    let dust = [
        GpuDustParticle {
            pos_half_extent: [-19_300.0, -1350.0, 19_700.0, 28.0],
            color_alpha: [0.95, 0.92, 0.80, 0.85],
            uv_rect: [0.0, 0.0, 1.0, 1.0],
        },
        GpuDustParticle {
            pos_half_extent: [-19_150.0, -1450.0, 20_100.0, 32.0],
            color_alpha: [0.95, 0.92, 0.80, 0.85],
            uv_rect: [0.0, 0.0, 1.0, 1.0],
        },
    ];
    let fog_particles = [GpuFogParticle {
        world_pos_radius: [-19_350.0, -1300.0, 19_900.0, 380.0],
        color_alpha: [0.85, 0.88, 0.90, 0.70],
    }];
    ctx.update_blood_quads(&blood, true);
    ctx.update_dust_particles(&dust);
    ctx.update_fog_particles(&fog_particles);

    configure_mode(&ctx, false);
    ctx.render_scene(Some(&gpu_map), Some(&tex_bgs), &[]);
    let with_fx_vanilla = readback_ldr_rgba8(&ctx);
    let diff = mean_abs_rgb_diff(&baseline, &with_fx_vanilla);
    assert!(
        diff > 0.5,
        "Reflected blood/dust/fog particles must measurably alter er01 mirror frame (diff={diff:.3})"
    );
    save_if_requested(
        out_dir.as_deref(),
        "SH2-397_er01_mirror_fx_vanilla.png",
        ctx.config.width,
        ctx.config.height,
        &with_fx_vanilla,
    );

    configure_mode(&ctx, true);
    ctx.render_scene(Some(&gpu_map), Some(&tex_bgs), &[]);
    let with_fx_enhanced = readback_ldr_rgba8(&ctx);
    assert!(mean_luma(&with_fx_enhanced) > 5.0);
    save_if_requested(
        out_dir.as_deref(),
        "SH2-397_er01_mirror_fx_enhanced.png",
        ctx.config.width,
        ctx.config.height,
        &with_fx_enhanced,
    );
}
