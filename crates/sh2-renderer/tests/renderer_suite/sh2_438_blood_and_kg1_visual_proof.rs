//! Headless GPU visual-proof & regression tests for `SH2-438`:
//! 1. Inverted `sample_floor_surface(pos.x, pos.z, pos.y - 300.0, 2000.0, 1.0)` vs exact
//!    `clCollectCharaHeightNormal` (`0x00135090`, `cl_main.c:1198-1202`)
//!    `(pos.x, pos.z, pos.y, 500.0, 1500.0)` on real retail `.cld` floors (`er01.cld` & sloped
//!    `ps09.cld`), with before/after blood decal PNGs.
//! 2. Retail 0-byte `.kg1` fallback (`hll_jms.mdl` -> `companion_shadow_kg1_path` ->
//!    `data/chr/jms/hhh_jms.kg1`) casting authentic PS2 stencil & floor drop shadows on `er01.map`.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use glam::{Mat4, Vec3};
use sh2_assets::formats::anm::{
    compute_bind_locals, compute_skin_matrices_with_inv_into, evaluate_pose_into, parse_anm,
};
use sh2_assets::formats::cld::parse_cld;
use sh2_assets::formats::kg::{companion_shadow_kg1_path, parse_kg1};
use sh2_assets::formats::mdls::parse_mdl;
use sh2_assets::formats::texture::decode_texture_bytes;
use sh2_assets::TextureLoader;
use sh2_core::collision::CollisionWorld;
use sh2_core::config::{BloodColor, ShadowQualityMode};
use sh2_core::effects::blood::BLOOD_DT_30HZ;
use sh2_core::effects::{BloodEffectSystem, BloodQuadKind, BloodSystemConfig};
use sh2_renderer::effects::GpuBloodQuad;
use sh2_renderer::light::SpotlightUniforms;
use sh2_renderer::post::PostUniforms;
use sh2_renderer::shadow::{
    extrude_kg1_stencil_volume_filtered_into, flatten_kg1_drop_shadow_with_bias,
    ShadowCompositeMode, ShadowVolumeScratch, ShadowVolumeVertex, PC_DROP_SHADOW_FLOOR_BIAS_MM,
};
use sh2_renderer::{GpuSkeletalMesh, RenderContext, RendererConfig};

use super::harness::{readback_ldr_rgba8, save_png_rgba, upload_map_for_tier};

fn find_retail_data_dir() -> Option<PathBuf> {
    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let candidates = [
        manifest_dir.join("../../Silent-Hill-2-Restless-Dreams_Win_EN_Full-Rip/Silent Hill 2/data"),
        manifest_dir.join("../../Silent-Hill-2-Restless-Dreams_Win_EN_Full-Rip/data"),
    ];
    candidates.into_iter().find(|p| {
        p.join("bg/er/er01.map").is_file()
            && p.join("bg/er/er01.cld").is_file()
            && p.join("bg/ps/ps09.cld").is_file()
            && p.join("chr/jms/hll_jms.mdl").is_file()
            && p.join("chr/jms/hhh_jms.kg1").is_file()
    })
}

fn proof_dir() -> Option<PathBuf> {
    std::env::var("SH2_438_PROOF_DIR").ok().map(PathBuf::from)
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

fn rect_mean_luma(rgba: &[u8], w: u32, x0: u32, y0: u32, x1: u32, y1: u32) -> f32 {
    let mut sum = 0.0f64;
    let mut count = 0u64;
    for y in y0..y1 {
        for x in x0..x1 {
            let i = ((y * w + x) * 4) as usize;
            sum += 0.2126 * f64::from(rgba[i])
                + 0.7152 * f64::from(rgba[i + 1])
                + 0.0722 * f64::from(rgba[i + 2]);
            count += 1;
        }
    }
    (sum / count.max(1) as f64) as f32
}

#[test]
fn sh2_438_blood_sample_floor_surface_snaps_to_real_cld_and_renders_proof() {
    let Some(data_dir) = find_retail_data_dir() else {
        eprintln!("Skipping SH2-438 blood floor test: retail assets not present");
        return;
    };

    // 1. Deterministic `.cld` verification on `er01.cld` (flat floor at y = 0.0) and `ps09.cld`
    //    (30.2-degree stairwell): the legacy inverted args `(x, z, y - 300.0, 2000.0, 1.0)`
    //    return `None` on both floors, while `(x, z, y, 500.0, 1500.0)` hits the exact floor.
    let er01_cld = parse_cld(&std::fs::read(data_dir.join("bg/er/er01.cld")).unwrap()).unwrap();
    let er01_world = CollisionWorld::from_cld(&er01_cld);
    let er01_pos = Vec3::new(-19_606.6, 0.0, 20_429.55);
    assert!(
        er01_world
            .sample_floor_surface(er01_pos.x, er01_pos.z, er01_pos.y - 300.0, 2000.0, 1.0)
            .is_none(),
        "Legacy inverted args must miss er01.cld floor (proving the SH2-438 bug)"
    );
    let er01_hit = er01_world
        .sample_floor_surface(er01_pos.x, er01_pos.z, er01_pos.y, 500.0, 1500.0)
        .expect("Fixed clCollectCharaHeightNormal args must hit er01.cld floor");
    assert!(er01_hit.height_y.abs() < 1.0);

    let ps09_cld = parse_cld(&std::fs::read(data_dir.join("bg/ps/ps09.cld")).unwrap()).unwrap();
    let ps09_world = CollisionWorld::from_cld(&ps09_cld);
    let ps09_pos = Vec3::new(-11_520.0, 13_109.3, 93_774.7);
    assert!(
        ps09_world
            .sample_floor_surface(ps09_pos.x, ps09_pos.z, ps09_pos.y - 300.0, 2000.0, 1.0)
            .is_none(),
        "Legacy inverted args must miss ps09.cld stairwell floor"
    );
    let ps09_hit = ps09_world
        .sample_floor_surface(ps09_pos.x, ps09_pos.z, ps09_pos.y, 500.0, 1500.0)
        .expect("Fixed clCollectCharaHeightNormal args must hit ps09.cld stairwell floor");
    assert!((ps09_hit.height_y - ps09_pos.y).abs() < 300.0);

    // 2. Visual proof on real retail `er01.map`: spawn a blood death pool while `player_pos.y`
    //    is offset +250 mm below the floor (simulating a stair/step difference). Under the legacy
    //    inverted probe, `sample_floor_surface` returns `None` and falls back to `player_pos.y`
    //    (burying the pool under the floor); under the fixed probe it snaps cleanly to `y = 0.0`.
    let Some(mut ctx) = RenderContext::new_headless(RendererConfig {
        width: 640,
        height: 480,
        enable_hdr: true,
        enable_fog: false,
        enable_post: true,
    }) else {
        eprintln!("Skipping SH2-438 GPU blood proof: no wgpu adapter available");
        return;
    };

    let blood_path = data_dir.join("pic/effect/bloodtex0.tbn2");
    if blood_path.is_file() {
        let bytes = std::fs::read(&blood_path).unwrap();
        let decoded = decode_texture_bytes(&bytes, &blood_path).unwrap();
        ctx.upload_blood_texture(&decoded.rgba, decoded.width as u32, decoded.height as u32);
    }

    let tex_loader = TextureLoader::new(&data_dir, None::<&Path>);
    let (gpu_map, map_texs) =
        upload_map_for_tier(&ctx, &tex_loader, "bg/er/er01.map", "er01", false);
    ctx.update_spotlight(&SpotlightUniforms {
        ambient_tint: [1.0, 1.0, 1.0, 1.0],
        position: [-19_606.6, -1800.0, 20_429.55, 1.0],
        direction_inner: [0.0, 1.0, 0.0, 0.95],
        color_outer: [1.0, 1.0, 0.95, 0.1],
        fill_and_range: [0.85, 12_000.0, 0.0, 0.0],
        ..Default::default()
    });
    ctx.update_post(&PostUniforms::default());

    let eye = Vec3::new(-19_606.6, -1500.0, 19_000.0);
    let target = Vec3::new(-19_606.6, 0.0, 20_429.55);
    setup_camera(&ctx, eye, target);

    let cfg = BloodSystemConfig {
        blood_color: BloodColor::Normal,
        blood_size_scale: 1.0,
        persistent_room_decals: true,
        non_subtractive_fallback: false,
    };
    let fallback_player_pos = Vec3::new(er01_pos.x, 250.0, er01_pos.z);

    let render_blood = |ctx: &mut RenderContext, use_fixed_probe: bool| -> (Vec<u8>, Vec<f32>) {
        let mut sys = BloodEffectSystem::new();
        // Spawn gunshot blood splashes (`HH_Class_Blood_01` -> `HH_Class_Blood_02` floor stains)
        // which invoke the `sample_floor_y` closure (`effects.rs:61`) when droplets land.
        for dx in [-240.0, -120.0, 0.0, 120.0, 240.0] {
            for dz in [-240.0, -120.0, 0.0, 120.0, 240.0] {
                sys.post_hit_splash(
                    er01_pos + Vec3::new(dx, -220.0, dz),
                    Vec3::new(0.0, 0.9, 0.0),
                );
            }
        }
        for _ in 0..25 {
            sys.step(
                BLOOD_DT_30HZ,
                |pos| {
                    let hit = if use_fixed_probe {
                        er01_world.sample_floor_surface(pos.x, pos.z, pos.y, 500.0, 1500.0)
                    } else {
                        er01_world.sample_floor_surface(pos.x, pos.z, pos.y - 300.0, 2000.0, 1.0)
                    };
                    hit.map_or(fallback_player_pos.y, |s| s.height_y)
                },
                fallback_player_pos,
                0.0,
                false,
                cfg,
            );
        }
        let mut items = Vec::new();
        sys.build_render_items(cfg, &mut items);
        let floor_ys: Vec<f32> = items
            .iter()
            .filter(|i| matches!(i.kind, BloodQuadKind::FloorDecal))
            .map(|i| i.position_mm.y)
            .collect();
        let quads: Vec<GpuBloodQuad> = items.iter().map(GpuBloodQuad::from_render_item).collect();
        ctx.update_blood_quads(&quads, true);
        ctx.render_scene(Some(&gpu_map), Some(&map_texs), &[]);
        (readback_ldr_rgba8(ctx), floor_ys)
    };

    let (before_rgba, before_ys) = render_blood(&mut ctx, false);
    let (after_rgba, after_ys) = render_blood(&mut ctx, true);

    assert!(
        !before_ys.is_empty() && !after_ys.is_empty(),
        "Both runs must spawn floor blood stains (before={}, after={})",
        before_ys.len(),
        after_ys.len()
    );
    assert!(
        before_ys.iter().any(|&y| y > 200.0),
        "Legacy inverted probe must miss er01.cld and bury stains at fallback_player_pos.y (~250 mm), got {before_ys:?}"
    );
    assert!(
        after_ys.iter().all(|&y| y.abs() < 20.0),
        "Fixed probe must snap all stains flush onto er01.cld floor (y ~ 0 mm), got {after_ys:?}"
    );

    let out_dir = proof_dir();
    save_if_requested(
        out_dir.as_deref(),
        "sh2_438_blood_decal_before.png",
        640,
        480,
        &before_rgba,
    );
    save_if_requested(
        out_dir.as_deref(),
        "sh2_438_blood_decal_after.png",
        640,
        480,
        &after_rgba,
    );

    let luma_before = rect_mean_luma(&before_rgba, 640, 200, 180, 460, 420);
    let luma_after = rect_mean_luma(&after_rgba, 640, 200, 180, 460, 420);
    assert!(
        luma_after < luma_before,
        "Snapped subtractive blood stains on er01 floor must darken floor (before={luma_before:.3}, after={luma_after:.3})"
    );
}

#[test]
fn sh2_438_james_hll_kg1_fallback_renders_shadow_proof() {
    let Some(data_dir) = find_retail_data_dir() else {
        eprintln!("Skipping SH2-438 hll_jms .kg1 proof: retail assets not present");
        return;
    };
    let Some(ctx) = RenderContext::new_headless(RendererConfig {
        width: 640,
        height: 480,
        enable_hdr: true,
        enable_fog: false,
        enable_post: true,
    }) else {
        eprintln!("Skipping SH2-438 GPU .kg1 proof: no wgpu adapter available");
        return;
    };

    // Confirm `hll_jms.kg1` is 0 bytes on disk while `companion_shadow_kg1_path` resolves `hhh_jms.kg1`.
    assert_eq!(
        std::fs::metadata(data_dir.join("chr/jms/hll_jms.kg1"))
            .expect("hll_jms.kg1")
            .len(),
        0
    );
    let kg_rel = companion_shadow_kg1_path("data/chr/jms/hll_jms.mdl")
        .expect("hll_jms.mdl must resolve to canonical hhh_jms.kg1");
    let kg_path = data_dir.parent().unwrap().join(kg_rel);
    let kg1 = parse_kg1(&std::fs::read(&kg_path).unwrap()).expect("parse hhh_jms.kg1");
    assert!(!kg1.parts.is_empty());

    // Load real `hll_jms.mdl` + `jms_basic1.anm`.
    let mut model =
        parse_mdl(&std::fs::read(data_dir.join("chr/jms/hll_jms.mdl")).unwrap()).unwrap();
    let anm = parse_anm(
        &std::fs::read(data_dir.join("chr/jms/jms_basic1.anm")).unwrap(),
        model.bone_count,
        &model.parents,
    )
    .unwrap();
    let mut tex_bgs = Vec::new();
    let mut tid_to_slot = HashMap::new();
    let mut tids: Vec<u32> = model.textures.keys().copied().collect();
    tids.sort_unstable();
    for tid in tids {
        let tex = &model.textures[&tid];
        let rgba = tex.to_rgba().unwrap();
        let slot = tex_bgs.len() as u16;
        tex_bgs.push(ctx.create_texture_bind_group(
            tex.width as u32,
            tex.height as u32,
            &rgba,
            Some("SH2-438 hll_jms Tex"),
        ));
        tid_to_slot.insert(tid, slot);
    }
    for pr in &mut model.primitives {
        if let Some(&slot) = tid_to_slot.get(&(pr.texture_index as u32)) {
            pr.texture_index = slot;
        }
    }
    let gpu_mesh = GpuSkeletalMesh::from_model(
        &ctx.device,
        &ctx.skeletal_pipeline.bone_bind_group_layout,
        &ctx.skeletal_pipeline.material_bind_group_layout,
        &model,
    );
    let bind_locals = compute_bind_locals(&model.parents, &model.initial_matrices);
    let mut pose = Vec::new();
    evaluate_pose_into(&model.parents, &bind_locals, &anm.frames[0], &mut pose);
    let mut skin = Vec::new();
    compute_skin_matrices_with_inv_into(&pose, &model.inv_initial_matrices, &mut skin);

    let james_pos = Vec3::new(-19_606.6, 0.0, 20_429.55);
    let world = Mat4::from_translation(james_pos);
    let mut kg_bones = Vec::with_capacity(pose.len());
    for m in &pose {
        let m4 = world * Mat4::from_cols_array_2d(m).transpose();
        kg_bones.push(m4.to_cols_array_2d());
    }
    for m in &mut skin {
        let m4 = world * Mat4::from_cols_array_2d(m).transpose();
        *m = m4.transpose().to_cols_array_2d();
    }

    let tex_loader = TextureLoader::new(&data_dir, None::<&Path>);
    let (gpu_map, map_texs) =
        upload_map_for_tier(&ctx, &tex_loader, "bg/er/er01.map", "er01", false);
    ctx.update_spotlight(&SpotlightUniforms {
        ambient_tint: [1.0, 1.0, 1.0, 1.0],
        position: [-19_606.6, -1800.0, 20_429.55, 1.0],
        direction_inner: [0.0, 1.0, 0.0, 0.95],
        color_outer: [1.0, 1.0, 0.95, 0.1],
        fill_and_range: [0.85, 12_000.0, 0.0, 0.0],
        ..Default::default()
    });
    ctx.update_post(&PostUniforms::default());
    ctx.update_shadow_config(ShadowQualityMode::ClassicPs2Stencil, 0.45, 1.0);
    ctx.set_soft_shadow_blur_enabled(false);
    ctx.set_shadow_composite_mode(ShadowCompositeMode::Multiplicative);
    setup_camera(
        &ctx,
        Vec3::new(-18_400.0, -1650.0, 18_700.0),
        Vec3::new(-19_606.6, -700.0, 20_429.55),
    );

    let mut stencil_verts: Vec<ShadowVolumeVertex> = Vec::new();
    let mut scratch = ShadowVolumeScratch::default();
    // Place light at waist height in the +X/+Z corner so James's `.kg1` silhouette casts across
    // the bright tiled wall & floor in full view of the camera.
    let light_pos = james_pos + Vec3::new(900.0, -750.0, 1200.0);
    extrude_kg1_stencil_volume_filtered_into(
        &kg1,
        &kg_bones,
        light_pos,
        4000.0,
        &[],
        &mut scratch,
        &mut stencil_verts,
    );
    let drop_verts = flatten_kg1_drop_shadow_with_bias(
        &kg1,
        &kg_bones,
        0.0,
        Vec3::new(0.25, -1.0, 0.25).normalize(),
        Some(0x0101),
        0,
        &[],
        PC_DROP_SHADOW_FLOOR_BIAS_MM,
    );
    assert!(
        !stencil_verts.is_empty(),
        "hll_jms fallback kg1 must emit stencil verts"
    );
    assert!(
        !drop_verts.is_empty(),
        "hll_jms fallback kg1 must emit drop verts"
    );

    let items = [(&gpu_mesh, skin.as_slice(), Some(tex_bgs.as_slice()))];
    ctx.update_shadow_volumes(&stencil_verts, &drop_verts, 0.65);
    ctx.render_scene(Some(&gpu_map), Some(&map_texs), &items);
    let with_shadow = readback_ldr_rgba8(&ctx);

    ctx.update_shadow_volumes(&[], &[], 0.0);
    ctx.render_scene(Some(&gpu_map), Some(&map_texs), &items);
    let without_shadow = readback_ldr_rgba8(&ctx);

    let out_dir = proof_dir();
    save_if_requested(
        out_dir.as_deref(),
        "sh2_438_james_hll_kg1_shadow.png",
        640,
        480,
        &with_shadow,
    );

    let mut darkened_px = 0usize;
    let mut max_darkening = 0i32;
    for (a, b) in with_shadow
        .as_chunks::<4>()
        .0
        .iter()
        .zip(without_shadow.as_chunks::<4>().0.iter())
    {
        let d = (i32::from(b[0]) - i32::from(a[0]))
            .max(i32::from(b[1]) - i32::from(a[1]))
            .max(i32::from(b[2]) - i32::from(a[2]));
        if d >= 5 {
            darkened_px += 1;
        }
        max_darkening = max_darkening.max(d);
    }
    assert!(
        darkened_px >= 400 && max_darkening >= 15,
        "Resolved hhh_jms.kg1 shadow for hll_jms.mdl must visibly darken er01 wall/floor (darkened_px={darkened_px}, max_darkening={max_darkening})"
    );
}
