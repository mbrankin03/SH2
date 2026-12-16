//! Layer 3 & Layer 4 parity tests and offscreen visual proofs for `SH2-103`:
//! PS2 / SH2:EE grimy window & hospital glass door flashlight specular glint
//! (`FlashlightReflection.cpp` / `FlashlightReflection.h`, `SLUS_202.28` `sh2gfw_Set_SpecularAlpha` `0x00181be0`).

use std::path::PathBuf;
use std::sync::Arc;

use glam::{Mat4, Vec3};
use sh2_assets::formats::map::{MapFile, MapTexture};
use sh2_assets::formats::mdls::parse_mdl;
use sh2_assets::formats::texture::TextureLoader;
use sh2_assets::AssetPathResolver;
use sh2_core::lighting::lookup_draw_env;
use sh2_renderer::fog::FogUniforms;
use sh2_renderer::light::{SpotlightUniforms, HOSPITAL_DOOR_BRIGHTNESS_DIVISOR};
use sh2_renderer::{GpuSkeletalMesh, RenderContext, RendererConfig};

use super::harness::{mean_luma, readback_ldr_rgba8, save_png_rgba, upload_map_for_tier};

const PREVIEW_W: u32 = 960;
const PREVIEW_H: u32 = 540;

fn preview_out_dir() -> Option<PathBuf> {
    std::env::var_os("SH2_PREVIEW_OUT").map(PathBuf::from)
}

fn save_if_requested(name: &str, rgba: &[u8]) {
    if let Some(dir) = preview_out_dir() {
        save_png_rgba(&dir.join(name), PREVIEW_W, PREVIEW_H, rgba);
    }
}

/// Computes the centroid and average unit surface normal of the largest batch referencing `target_tid`.
fn find_glass_batch_anchor(map: &MapFile, target_tid: u16) -> Option<(Vec3, Vec3)> {
    let mut best: Option<(usize, Vec3, Vec3)> = None;
    for batch in &map.batches {
        let Some(mat) = map.materials.get(batch.material_index) else {
            continue;
        };
        if mat.texture_id != target_tid || batch.positions.is_empty() {
            continue;
        }
        let mut center = Vec3::ZERO;
        let mut norm = Vec3::ZERO;
        for (i, p) in batch.positions.iter().enumerate() {
            center += Vec3::from_array(*p);
            if let Some(n) = batch.normals.get(i) {
                norm += Vec3::from_array(*n);
            }
        }
        let count = batch.positions.len();
        center /= count as f32;
        let n_unit = norm.normalize_or(Vec3::Z);
        if best.is_none_or(|(best_n, _, _)| count > best_n) {
            best = Some((count, center, n_unit));
        }
    }
    best.map(|(_, c, n)| (c, n))
}

fn peak_luma(rgba: &[u8]) -> u8 {
    rgba.as_chunks::<4>()
        .0
        .iter()
        .map(|px| {
            ((px[0] as u32 * 77 + px[1] as u32 * 150 + px[2] as u32 * 29) >> 8).min(255) as u8
        })
        .max()
        .unwrap_or(0)
}

#[test]
fn sh2_103_dxt4_parsing_and_strict_vanilla_isolation() {
    let resolver = AssetPathResolver::resolve();
    let Some(ref sh2e_dir) = resolver.sh2e_dir else {
        return;
    };
    if !sh2e_dir.join("bg/ap/ap01.map").is_file()
        || !sh2e_dir.join("bg/hp/hp01.map").is_file()
        || !sh2e_dir.join("chr/item/b_dor.mdl").is_file()
    {
        return;
    }

    let loader = TextureLoader::new(&resolver.data_dir, Some(sh2e_dir.as_path()));

    // 1. SH2:EE ap01.map preserves DXT4 tag and grime alpha mask on tid=1863 (not force-opaqued!).
    let ap01_sh2e = loader
        .load_sh2e_map("bg/ap/ap01.map", "ap01")
        .expect("load sh2e ap01.map");
    let tex_1863 = ap01_sh2e.textures.get(&1863).expect("ap01 tid=1863");
    assert_eq!(tex_1863.kind, MapTexture::KIND_DXT4);
    let rgba_1863 = tex_1863.to_rgba().expect("decode DXT4 tid=1863");
    let min_alpha_1863 = rgba_1863
        .as_chunks::<4>()
        .0
        .iter()
        .map(|p| p[3])
        .min()
        .unwrap_or(255);
    assert!(
        min_alpha_1863 < 200,
        "SH2:EE ap01 tid=1863 grime alpha mask must be preserved (min_alpha={min_alpha_1863})"
    );

    // 2. SH2:EE hp01.map preserves DXT4 tag on tid=6233 and tid=6237.
    let hp01_sh2e = loader
        .load_sh2e_map("bg/hp/hp01.map", "hp01")
        .expect("load sh2e hp01.map");
    assert_eq!(
        hp01_sh2e.textures.get(&6233).map(|t| t.kind),
        Some(MapTexture::KIND_DXT4)
    );
    assert_eq!(
        hp01_sh2e.textures.get(&6237).map(|t| t.kind),
        Some(MapTexture::KIND_DXT4)
    );

    // 3. Strict Vanilla isolation: load_vanilla_map never exposes KIND_DXT4 (even on ap.map tid=11290).
    let ap01_van = loader
        .load_vanilla_map("bg/ap/ap01.map", "ap01")
        .expect("load vanilla ap01.map");
    assert!(
        ap01_van.textures.values().all(|t| !t.is_dxt4()),
        "Vanilla ap01.map must never tag textures as SH2:EE DXT4"
    );
    let ap_shared_van = loader
        .load_vanilla_map("bg/ap/ap.map", "ap")
        .expect("load vanilla ap.map");
    assert!(
        ap_shared_van.textures.values().all(|t| !t.is_dxt4()),
        "Vanilla ap.map (including tid=11290 fmt=3) must be demoted from KIND_DXT4"
    );

    // 4. Hospital glass door `.mdl` files: sh2e/ has KIND_DXT4, vanilla data/ does not.
    let b_dor_sh2e =
        parse_mdl(&std::fs::read(sh2e_dir.join("chr/item/b_dor.mdl")).unwrap()).expect("b_dor");
    assert!(b_dor_sh2e.is_dxt4_texture(1459));
    let b_d01_sh2e =
        parse_mdl(&std::fs::read(sh2e_dir.join("chr/item/b_d01.mdl")).unwrap()).expect("b_d01");
    assert!(b_d01_sh2e.is_dxt4_texture(1411));
    let b_do4_sh2e =
        parse_mdl(&std::fs::read(sh2e_dir.join("chr/item/b_do4.mdl")).unwrap()).expect("b_do4");
    assert!(b_do4_sh2e.is_dxt4_texture(1444));

    let b_dor_van =
        parse_mdl(&std::fs::read(resolver.data_dir.join("chr/item/b_dor.mdl")).unwrap())
            .expect("vanilla b_dor");
    assert!(
        b_dor_van.dxt4_texture_ids.is_empty(),
        "Vanilla b_dor.mdl uses DXT5 (fmt=4), never DXT4"
    );
}

#[test]
fn sh2_103_ap01_window_and_hp01_hospital_door_visual_proof() {
    let resolver = AssetPathResolver::resolve();
    let Some(ref sh2e_dir) = resolver.sh2e_dir else {
        return;
    };
    if !sh2e_dir.join("bg/ap/ap01.map").is_file()
        || !sh2e_dir.join("bg/hp/hp01.map").is_file()
        || !sh2e_dir.join("chr/item/b_dor.mdl").is_file()
    {
        return;
    }

    let Some(ctx) = RenderContext::new_headless(RendererConfig {
        width: PREVIEW_W,
        height: PREVIEW_H,
        enable_hdr: true,
        enable_fog: false,
        enable_post: true,
    }) else {
        return;
    };

    let loader = TextureLoader::new(&resolver.data_dir, Some(sh2e_dir.as_path()));
    let ap01_sh2e = loader
        .load_sh2e_map("bg/ap/ap01.map", "ap01")
        .expect("sh2e ap01");

    let (glass_center, glass_norm) =
        find_glass_batch_anchor(&ap01_sh2e, 1863).expect("ap01 tid=1863 glass batch");
    // Place camera & flashlight perpendicular to the upper glass panes (`y = glass_center.y - 120 mm`)
    // so `dot(H, N) ≈ 1.0` sweeps squarely across the grimy DXT4 window panes.
    let glass_aim = glass_center + Vec3::new(0.0, -120.0, 0.0);
    let eye = glass_aim + glass_norm * 1450.0;
    let view = Mat4::look_at_rh(eye, glass_aim, Vec3::NEG_Y);
    let (proj, inv_proj) = ctx.perspective_projection(50.0_f32.to_radians(), 100.0, 30_000.0);
    ctx.update_camera(proj * view, inv_proj, eye);
    ctx.update_fog(&FogUniforms::default());

    let dir = (glass_aim - eye).normalize();
    let mut spot_on = SpotlightUniforms {
        position: [eye.x, eye.y, eye.z, 1.0],
        direction_inner: [dir.x, dir.y, dir.z, 0.92],
        color_outer: [1.18, 1.12, 0.96, 0.72],
        ..Default::default()
    };
    if let Some(env) = lookup_draw_env("AP", 1) {
        spot_on.set_draw_env_constants(
            env,
            0.0,
            0.5,
            true,
            sh2_core::config::LightingProfile::EnhancedEdition,
        );
    }
    spot_on.set_ps2_falloff(1500.0, 6000.0, false);
    spot_on.set_flashlight_reflection(true, 0x06, [0, 0, 0], HOSPITAL_DOOR_BRIGHTNESS_DIVISOR);

    // 1. ap01 SH2:EE Flashlight ON
    let (gpu_sh2e, bgs_sh2e) = upload_map_for_tier(&ctx, &loader, "bg/ap/ap01.map", "ap01", true);
    ctx.update_spotlight(&spot_on);
    ctx.render_scene(Some(&gpu_sh2e), Some(&bgs_sh2e), &[]);
    let rgba_on = readback_ldr_rgba8(&ctx);
    save_if_requested("sh2_103_ap01_flashlight_on.png", &rgba_on);

    // 2. ap01 SH2:EE Flashlight OFF
    let mut spot_off = spot_on;
    spot_off.color_outer = [0.0, 0.0, 0.0, 0.72];
    spot_off.set_flashlight_reflection(true, 0x06, [0, 0, 0], 0.0);
    ctx.update_spotlight(&spot_off);
    ctx.render_scene(Some(&gpu_sh2e), Some(&bgs_sh2e), &[]);
    let rgba_off = readback_ldr_rgba8(&ctx);
    save_if_requested("sh2_103_ap01_flashlight_off.png", &rgba_off);

    // 3. ap01 Strict Vanilla PS2 mode (flashlight ON, flashlight_reflection disabled)
    let (gpu_van, bgs_van) = upload_map_for_tier(&ctx, &loader, "bg/ap/ap01.map", "ap01", false);
    let mut spot_van = spot_on;
    spot_van.set_flashlight_reflection(false, 0x06, [0, 0, 0], 0.0);
    ctx.update_spotlight(&spot_van);
    ctx.render_scene(Some(&gpu_van), Some(&bgs_van), &[]);
    let rgba_van = readback_ldr_rgba8(&ctx);
    save_if_requested("sh2_103_ap01_vanilla.png", &rgba_van);

    // Verify specular glint visibly brightens the grimy glass when flashlight is ON vs OFF.
    assert!(
        mean_luma(&rgba_on) > mean_luma(&rgba_off) + 1.0,
        "ap01 flashlight ON ({:.2}) must be brighter than OFF ({:.2})",
        mean_luma(&rgba_on),
        mean_luma(&rgba_off)
    );
    assert!(
        peak_luma(&rgba_on) > peak_luma(&rgba_off) + 15,
        "ap01 flashlight ON peak ({}) must show crisp specular glint over OFF ({})",
        peak_luma(&rgba_on),
        peak_luma(&rgba_off)
    );

    // 4. Brookhaven Hospital `hp01.map` + `sh2e/chr/item/b_dor.mdl` glass glint proof.
    let hp01_sh2e = loader
        .load_sh2e_map("bg/hp/hp01.map", "hp01")
        .expect("sh2e hp01");
    let (hp_center, hp_norm) =
        find_glass_batch_anchor(&hp01_sh2e, 6233).expect("hp01 tid=6233 glass batch");
    let hp_eye = hp_center + hp_norm * 1800.0 + Vec3::new(0.0, -100.0, 0.0);
    let hp_view = Mat4::look_at_rh(hp_eye, hp_center, Vec3::NEG_Y);
    ctx.update_camera(proj * hp_view, inv_proj, hp_eye);

    let b_dor_bytes = std::fs::read(sh2e_dir.join("chr/item/b_dor.mdl")).unwrap();
    let b_dor_mdl = parse_mdl(&b_dor_bytes).expect("parse sh2e b_dor.mdl");
    let mut b_dor_gpu = GpuSkeletalMesh::from_model(
        &ctx.device,
        &ctx.skeletal_pipeline.bone_bind_group_layout,
        &ctx.skeletal_pipeline.material_bind_group_layout,
        &b_dor_mdl,
    );
    let b_dor_tex = b_dor_mdl.textures.get(&1459).expect("b_dor tid=1459");
    let b_dor_rgba = b_dor_tex.to_rgba().expect("decode b_dor DXT4");
    let b_dor_bg = ctx.create_texture_bind_group(
        b_dor_tex.width as u32,
        b_dor_tex.height as u32,
        &b_dor_rgba,
        Some("SH2:EE b_dor.mdl DXT4"),
    );
    for pr in &mut b_dor_gpu.primitives {
        pr.texture_index = 0;
    }
    let door_pos = hp_center + hp_norm * 650.0 + Vec3::new(0.0, 700.0, 0.0);
    let door_yaw = hp_norm.x.atan2(hp_norm.z);
    let door_world = Mat4::from_translation(door_pos) * Mat4::from_rotation_y(door_yaw);
    let door_bones: Vec<[[f32; 4]; 4]> = (0..b_dor_mdl.bone_count.max(1))
        .map(|_| door_world.transpose().to_cols_array_2d())
        .collect();

    // Aim camera & flashlight directly at the left wire-mesh glass pane of `b_dor.mdl`
    // so `dot(H, N) ≈ 1.0` illuminates the grimy hospital door glass pane cleanly.
    let door_right = Vec3::NEG_Y.cross(hp_norm).normalize_or(Vec3::X);
    let pane_target = door_pos + door_right * (-280.0) + Vec3::new(0.0, -620.0, 0.0);
    let hp_eye = pane_target + hp_norm * 1300.0;
    let hp_view = Mat4::look_at_rh(hp_eye, pane_target, Vec3::NEG_Y);
    ctx.update_camera(proj * hp_view, inv_proj, hp_eye);

    let hp_dir = (pane_target - hp_eye).normalize();
    let mut hp_spot = SpotlightUniforms {
        position: [hp_eye.x, hp_eye.y, hp_eye.z, 1.0],
        direction_inner: [hp_dir.x, hp_dir.y, hp_dir.z, 0.92],
        color_outer: [1.18, 1.12, 0.96, 0.72],
        ..Default::default()
    };
    if let Some(env) = lookup_draw_env("HP", 1) {
        hp_spot.set_draw_env_constants(
            env,
            0.0,
            0.5,
            true,
            sh2_core::config::LightingProfile::EnhancedEdition,
        );
    }
    hp_spot.set_ps2_falloff(1500.0, 6000.0, false);
    hp_spot.set_flashlight_reflection(true, 0x0B, [0, 0, 0], HOSPITAL_DOOR_BRIGHTNESS_DIVISOR);

    let (gpu_hp, bgs_hp) = upload_map_for_tier(&ctx, &loader, "bg/hp/hp01.map", "hp01", true);
    let door_bgs: Vec<Arc<wgpu::BindGroup>> = vec![b_dor_bg];
    let items = [(&b_dor_gpu, door_bones.as_slice(), Some(door_bgs.as_slice()))];

    ctx.update_spotlight(&hp_spot);
    ctx.render_scene(Some(&gpu_hp), Some(&bgs_hp), &items);
    let rgba_hp_on = readback_ldr_rgba8(&ctx);
    save_if_requested("sh2_103_hp01_glass_glint.png", &rgba_hp_on);

    // Compare hp01 + b_dor with flashlight_reflection disabled vs enabled.
    let mut hp_spot_no_refl = hp_spot;
    hp_spot_no_refl.set_flashlight_reflection(false, 0x0B, [0, 0, 0], 0.0);
    ctx.update_spotlight(&hp_spot_no_refl);
    ctx.render_scene(Some(&gpu_hp), Some(&bgs_hp), &items);
    let rgba_hp_no_refl = readback_ldr_rgba8(&ctx);

    assert!(
        peak_luma(&rgba_hp_on) >= peak_luma(&rgba_hp_no_refl),
        "hp01/b_dor flashlight reflection peak ({}) must be >= disabled ({})",
        peak_luma(&rgba_hp_on),
        peak_luma(&rgba_hp_no_refl)
    );
    assert!(
        mean_luma(&rgba_hp_on) > mean_luma(&rgba_hp_no_refl),
        "hp01/b_dor flashlight reflection mean luma ({:.4}) must exceed disabled ({:.4})",
        mean_luma(&rgba_hp_on),
        mean_luma(&rgba_hp_no_refl)
    );
}
