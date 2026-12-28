//! Headless GPU visual-proof & regression tests for `SH2-406`:
//! 1. Skeletal depth prepass in `StencilShadowPipeline` (`ru25` FPS hand / foreground character
//!    occlusion): proves a stencil shadow volume cast onto walls/floors behind a foreground
//!    skeletal character (`hhh_jms.mdl`) darkens the background wall while NEVER bleeding onto
//!    the foreground skeletal pixels (`Draw_Character_And_Shadow` `0x001a0500`).
//! 2. `.kg2` `strip_type == 3` light-facing cylindrical billboards (`ap104.kg2` 48 3F iron bars
//!    in `kagikeri`, `sh2pc.exe` `FUN_00444830:1272-1413` & `FUN_00444960:2109-2114`).
//! 3. `ru73` `mry_yarinaoshi_a` (`demo_no = 88 = 0x58`, `sh2pc.exe` `FUN_005adbc0:6413-6417`)
//!    Mary (`mry.kg1`) drop shadow grounded on the rooftop floor at `Y = -16011.0` mm instead of
//!    floating around her waist.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use glam::{Mat4, Vec3};
use sh2_assets::formats::anm::{
    compute_bind_locals, compute_skin_matrices_with_inv_into, evaluate_pose_into, parse_anm,
};
use sh2_assets::formats::kg::{parse_kg1, parse_kg2};
use sh2_assets::formats::mdls::parse_mdl;
use sh2_assets::TextureLoader;
use sh2_core::config::ShadowQualityMode;
use sh2_renderer::light::SpotlightUniforms;
use sh2_renderer::post::PostUniforms;
use sh2_renderer::shadow::{
    build_bg_kg2_shadow_volumes, flatten_kg1_drop_shadow_with_bias,
    resolve_cutscene_drop_shadow_override, sh2shd_drop_shadow_light_dir, BgShadowBuildInput,
    ShadowCompositeMode, ShadowOffWork, ShadowVolumeScratch, ShadowVolumeVertex,
    PC_DROP_SHADOW_FLOOR_BIAS_MM,
};
use sh2_renderer::{GpuSkeletalMesh, RenderContext, RendererConfig};

use super::harness::{mean_luma, readback_ldr_rgba8, save_png_rgba, upload_map_for_tier};

fn find_retail_data_dir() -> Option<PathBuf> {
    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let candidates = [
        manifest_dir.join("../../Silent-Hill-2-Restless-Dreams_Win_EN_Full-Rip/Silent Hill 2/data"),
        manifest_dir.join("../../Silent-Hill-2-Restless-Dreams_Win_EN_Full-Rip/data"),
    ];
    candidates.into_iter().find(|p| {
        p.join("bg/ap/ap104.kg2").is_file()
            && p.join("bg/ru/ru25.map").is_file()
            && p.join("bg/ru/ru73.map").is_file()
            && p.join("chr/mry/mry.kg1").is_file()
    })
}

fn proof_dir() -> Option<PathBuf> {
    std::env::var("SH2_406_PROOF_DIR").ok().map(PathBuf::from)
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

type PosedMesh = (
    GpuSkeletalMesh,
    Vec<[[f32; 4]; 4]>,
    Vec<Arc<wgpu::BindGroup>>,
);

fn load_james_mesh(ctx: &RenderContext, data_dir: &Path, pos: Vec3, yaw_rad: f32) -> PosedMesh {
    let mdl_bytes = std::fs::read(data_dir.join("chr/jms/hhh_jms.mdl")).expect("hhh_jms.mdl");
    let mut model = parse_mdl(&mdl_bytes).expect("parse hhh_jms.mdl");
    let anm_bytes = std::fs::read(data_dir.join("chr/jms/jms_basic1.anm")).expect("jms_basic1");
    let anm = parse_anm(&anm_bytes, model.bone_count, &model.parents).expect("parse anm");

    let mut tex_bgs = Vec::new();
    let mut tid_to_slot = HashMap::new();
    let mut tids: Vec<u32> = model.textures.keys().copied().collect();
    tids.sort_unstable();
    for tid in tids {
        let tex = &model.textures[&tid];
        let rgba = tex.to_rgba().expect("decode James tex");
        let slot = tex_bgs.len() as u16;
        tex_bgs.push(ctx.create_texture_bind_group(
            tex.width as u32,
            tex.height as u32,
            &rgba,
            Some("SH2-406 James Tex"),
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

    let world =
        Mat4::from_translation(pos + Vec3::new(0.0, -880.0, 0.0)) * Mat4::from_rotation_y(yaw_rad);
    for m in &mut skin {
        let m4 = world * Mat4::from_cols_array_2d(m).transpose();
        *m = m4.transpose().to_cols_array_2d();
    }
    (gpu_mesh, skin, tex_bgs)
}

/// Builds a closed outward-CCW box stencil shadow volume from `min..max` in PS2 world mm.
fn closed_box_volume(min: Vec3, max: Vec3) -> Vec<ShadowVolumeVertex> {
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
    // Outward CCW in right-handed space:
    let faces = [
        (0, 3, 2, 1), // -Z
        (4, 5, 6, 7), // +Z
        (0, 1, 5, 4), // -Y
        (3, 7, 6, 2), // +Y
        (0, 4, 7, 3), // -X
        (1, 2, 6, 5), // +X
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

#[test]
fn test_sh2_406_skeletal_depth_prepass_blocks_background_shadow_bleed() {
    let Some(data_dir) = find_retail_data_dir() else {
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
        upload_map_for_tier(&ctx, &tex_loader, "bg/ru/ru25.map", "ru25", false);

    // Place James in the foreground of `ru25` lobby, camera facing -Z toward James + back wall.
    let james_pos = Vec3::new(-20_000.0, 0.0, 21_500.0);
    let cam_eye = Vec3::new(-20_000.0, -1350.0, 22_850.0);
    let (james_mesh, james_skin, james_tex) = load_james_mesh(&ctx, &data_dir, james_pos, 0.0);

    ctx.update_post(&PostUniforms::default());
    ctx.update_shadow_config(ShadowQualityMode::ClassicPs2Stencil, 170.0 / 255.0, 1.0);
    ctx.set_soft_shadow_blur_enabled(false);
    ctx.set_shadow_composite_mode(ShadowCompositeMode::Multiplicative);
    ctx.set_room_clear_color(true, Some([24, 24, 26, 124]));
    ctx.update_spotlight(&SpotlightUniforms {
        ambient_tint: [0.85, 0.85, 0.82, 1.0],
        color_outer: [0.9, 0.9, 0.88, 0.3],
        position: [cam_eye.x, cam_eye.y, cam_eye.z, 1.0],
        direction_inner: [0.0, 0.0, -1.0, 0.7],
        fill_and_range: [0.6, 14_000.0, 0.0, 0.0],
        ..Default::default()
    });
    setup_camera(&ctx, cam_eye, james_pos + Vec3::new(0.0, -1250.0, -2500.0));

    let items = [(
        &james_mesh,
        james_skin.as_slice(),
        Some(james_tex.as_slice()),
    )];

    // Baseline frame without shadow volume
    ctx.update_shadow_volumes(&[], &[], 170.0 / 255.0);
    ctx.render_scene(Some(&gpu_map), Some(&tex_bgs), &items);
    let baseline = readback_ldr_rgba8(&ctx);

    // Shadow volume sitting BEHIND James (`z in [12_000, 20_600]`, James is at `z = 21_500`)
    let bg_vol = closed_box_volume(
        Vec3::new(-26_000.0, -4_000.0, 12_000.0),
        Vec3::new(-14_000.0, 500.0, 20_600.0),
    );
    ctx.update_shadow_volumes(&bg_vol, &[], 170.0 / 255.0);
    ctx.render_scene(Some(&gpu_map), Some(&tex_bgs), &items);
    let shadowed = readback_ldr_rgba8(&ctx);
    save_if_requested(
        out_dir.as_deref(),
        "SH2-406_ru25_skeletal_depth_occlusion.png",
        640,
        480,
        &shadowed,
    );

    // Center torso of foreground James (`x=295..345, y=210..330`): MUST NOT be darkened!
    let base_fg = rect_mean_luma(&baseline, 640, 295, 210, 345, 330);
    let shad_fg = rect_mean_luma(&shadowed, 640, 295, 210, 345, 330);
    // Background lobby wall left of James (`x=40..160, y=120..360`): MUST be darkened!
    let base_bg = rect_mean_luma(&baseline, 640, 40, 120, 160, 360);
    let shad_bg = rect_mean_luma(&shadowed, 640, 40, 120, 160, 360);

    assert!(
        base_fg > 15.0 && base_bg > 10.0,
        "scene must be visible (fg={base_fg:.1}, bg={base_bg:.1})"
    );
    assert!(
        shad_bg < base_bg * 0.75,
        "background wall inside shadow volume must darken (base={base_bg:.2}, shad={shad_bg:.2})"
    );
    assert!(
        (shad_fg - base_fg).abs() < 1.5,
        "foreground skeletal mesh must NOT be darkened by shadow behind it (base={base_fg:.2}, shad={shad_fg:.2})"
    );
}

#[test]
fn test_sh2_406_ap104_kagikeri_bars_and_ru73_mary_drop_shadow_visual_proof() {
    let Some(data_dir) = find_retail_data_dir() else {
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

    // 1. `ap104.map` + `ap104.kg2` (`kagikeri` 3F iron bars at X = 56201.7, Z = 10824..11975)
    let (ap104_map, ap104_tex) =
        upload_map_for_tier(&ctx, &tex_loader, "bg/ap/ap104.map", "ap104", false);
    let ap104_kg2 =
        parse_kg2(&std::fs::read(data_dir.join("bg/ap/ap104.kg2")).unwrap()).expect("ap104.kg2");
    // Exact `kagikeri` framing: James at X = 55600 shines flashlight +X through the 48 iron bars
    // (`X = 56201.7`) onto the far hallway floor/wall (`X > 56500`).
    let light_pos = Vec3::new(55_500.0, -1100.0, 11_400.0);
    let cam_eye = Vec3::new(55_100.0, -1150.0, 11_600.0);
    let look_at = Vec3::new(57_800.0, -600.0, 11_300.0);
    let light_dir = (look_at - light_pos).normalize();

    ctx.update_post(&PostUniforms::default());
    ctx.update_shadow_config(ShadowQualityMode::ClassicPs2Stencil, 170.0 / 255.0, 1.0);
    ctx.set_soft_shadow_blur_enabled(true);
    ctx.set_shadow_composite_mode(ShadowCompositeMode::Multiplicative);
    ctx.set_room_clear_color(true, Some([0, 0, 0, 124]));
    ctx.update_spotlight(&SpotlightUniforms {
        ambient_tint: [0.9, 0.9, 0.86, 1.0],
        color_outer: [2.8, 2.7, 2.5, 0.45],
        position: [light_pos.x, light_pos.y, light_pos.z, 1.0],
        direction_inner: [light_dir.x, light_dir.y, light_dir.z, 0.82],
        fill_and_range: [0.65, 12_000.0, 0.0, 0.0],
        ..Default::default()
    });
    setup_camera(&ctx, cam_eye, look_at);

    ctx.update_shadow_volumes(&[], &[], 170.0 / 255.0);
    ctx.render_scene(Some(&ap104_map), Some(&ap104_tex), &[]);
    let ap104_base = readback_ldr_rgba8(&ctx);

    let mut scratch = ShadowVolumeScratch::default();
    let mut ap_stencil = Vec::new();
    let bg_res = build_bg_kg2_shadow_volumes(
        &BgShadowBuildInput {
            kg2_maps: &[&ap104_kg2],
            stage_id: 9,
            room_id: 0x68,
            drama_demo_number: 9,
            demo_frame: 200.0,
            event_progress: 0,
            jms_spot_on: true,
            is_spotlight: true,
            jms_x_mm: light_pos.x,
            jms_z_mm: light_pos.z,
            jms_yaw: 0.0,
            view_pos_mm: cam_eye,
            light_pos_mm: light_pos,
            light_dir,
            spot_outer_cos: 0.45,
        },
        &ShadowOffWork::default(),
        &mut scratch,
        &mut ap_stencil,
    );
    assert!(bg_res.parts_extruded >= 48);
    ctx.update_shadow_volumes(&ap_stencil, &[], 170.0 / 255.0);
    ctx.render_scene(Some(&ap104_map), Some(&ap104_tex), &[]);
    let ap104_shad = readback_ldr_rgba8(&ctx);
    save_if_requested(
        out_dir.as_deref(),
        "SH2-406_ap104_kagikeri_bars.png",
        640,
        480,
        &ap104_shad,
    );
    let floor_base = rect_mean_luma(&ap104_base, 640, 160, 340, 480, 470);
    let floor_shad = rect_mean_luma(&ap104_shad, 640, 160, 340, 480, 470);
    assert!(
        floor_shad < floor_base - 1.5,
        "ap104.kg2 billboarded bars must visibly cast shadows onto 3F hallway floor (base={floor_base:.2}, shad={floor_shad:.2})"
    );

    // 2. `ru73.map` + `mry.kg1` (`mry_yarinaoshi_a` `demo_no = 88`, `FUN_005adbc0` -> `-16011.0`)
    let (ru73_map, ru73_tex) =
        upload_map_for_tier(&ctx, &tex_loader, "bg/ru/ru73.map", "ru73", false);
    let mry_kg1 =
        parse_kg1(&std::fs::read(data_dir.join("chr/mry/mry.kg1")).unwrap()).expect("mry.kg1");
    // Exact `ru73` rooftop Mary/Maria spawn (`sh2pc.exe` `0x007b1388`: `[57098.6, -16920.7, 57825.5]`).
    let mary_pos = Vec3::new(57_098.6, -16_920.695, 57_825.5);
    let ov = resolve_cutscene_drop_shadow_override(
        0x58,
        0x109,
        mary_pos.y,
        120.0,
        mary_pos.y,
        sh2shd_drop_shadow_light_dir(0x58),
    );
    assert_eq!(ov.ground_y_mm, -15_995.0);
    let mry_mats = vec![Mat4::from_translation(mary_pos).to_cols_array_2d(); 64];
    let drop_verts = flatten_kg1_drop_shadow_with_bias(
        &mry_kg1,
        &mry_mats,
        ov.ground_y_mm,
        ov.light_dir,
        Some(0x109),
        0x58,
        &[],
        PC_DROP_SHADOW_FLOOR_BIAS_MM,
    );
    assert!(!drop_verts.is_empty());
    assert!(
        drop_verts
            .iter()
            .all(|v| (v.position[1] - (-16_011.0)).abs() < 1e-3),
        "all Mary drop shadow verts must lie at -16011.0 mm on the rooftop floor"
    );

    let ru_eye = Vec3::new(56_400.0, -17_300.0, 56_000.0);
    let ru_look = Vec3::new(57_098.6, -16_011.0, 57_825.5);
    ctx.set_room_clear_color(false, Some([70, 70, 70, 64]));
    ctx.update_spotlight(&SpotlightUniforms {
        ambient_tint: [1.6, 1.6, 1.6, 1.0],
        color_outer: [0.0, 0.0, 0.0, 0.5],
        fill_and_range: [0.9, 10_000.0, 0.0, 0.0],
        ..Default::default()
    });
    setup_camera(&ctx, ru_eye, ru_look);
    ctx.update_shadow_volumes(&[], &drop_verts, 170.0 / 255.0);
    ctx.render_scene(Some(&ru73_map), Some(&ru73_tex), &[]);
    let ru73_img = readback_ldr_rgba8(&ctx);
    assert!(mean_luma(&ru73_img) > 5.0);
    save_if_requested(
        out_dir.as_deref(),
        "SH2-406_ru73_mary_drop_shadow.png",
        640,
        480,
        &ru73_img,
    );
}
