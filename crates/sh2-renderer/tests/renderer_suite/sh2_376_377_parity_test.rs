//! Layer 3 & Layer 4 parity tests for:
//! - **`SH2-376`**: Flashlight lens flare GPU Z-buffer occlusion (`SLUS_202.28`
//!   `shLensFlareLightCenterIsVisible` `0x00187090`, `Lens/lens_flare.c:63`) survives
//!   `RenderContext::resize()` so the flare never bleeds through James's back (`ap50`) or arm.
//! - **`SH2-377`**: Apartment door number-plate vertical center seam (`ap50` doors `207`, `208`,
//!   `tid=2121`) caused by `sh2e/` `DXT4` black-gutter 4x4 block compression crush is repaired
//!   while preserving `KIND_DXT4` and its `FlashlightReflection` alpha mask.

use std::collections::HashMap;
use std::path::PathBuf;

use glam::{Mat4, Vec3};
use sh2_assets::formats::anm::{
    compute_bind_locals, compute_skin_matrices_with_inv_into, evaluate_pose_into, parse_anm,
};
use sh2_assets::formats::mdls::parse_mdl;
use sh2_assets::formats::texture::TextureLoader;
use sh2_core::config::{FogQuality, LightingProfile};
use sh2_core::lighting::lookup_draw_env;
use sh2_core::timing::FlashlightSweepState;
use sh2_renderer::effects::GpuLensFlareQuad;
use sh2_renderer::fog::FogUniforms;
use sh2_renderer::light::SpotlightUniforms;
use sh2_renderer::post::PostUniforms;
use sh2_renderer::{perspective_rh_reverse_z, GpuSkeletalMesh, RenderContext, RendererConfig};

use super::harness::{readback_ldr_rgba8, save_png_rgba, upload_map_for_tier};

fn game_root() -> Option<PathBuf> {
    let p = PathBuf::from("../../Silent-Hill-2-Restless-Dreams_Win_EN_Full-Rip/Silent Hill 2");
    p.exists().then_some(p)
}

fn max_channel_diff(a: &[u8], b: &[u8]) -> u8 {
    a.iter()
        .zip(b.iter())
        .map(|(&x, &y)| x.abs_diff(y))
        .max()
        .unwrap_or(0)
}

#[test]
fn sh2_376_lens_flare_depth_occlusion_survives_resize() {
    let Some(root) = game_root() else {
        return;
    };
    let proof_dir = std::env::var_os("SH2_376_377_PROOF_DIR").map(PathBuf::from);
    let loader = TextureLoader::new(root.join("data"), Some(root.join("sh2e")));

    // Start at 640x360 and immediately resize to 960x540 BEFORE the first render (reproducing
    // startup 1280x720 -> fullscreen 3840x2160 where stale `lens_flare_bind_group` previously
    // sampled an empty initial `depth_view` with `z_buf == 0.0`).
    let Some(mut ctx) = RenderContext::new_headless(RendererConfig {
        width: 640,
        height: 360,
        enable_hdr: true,
        enable_fog: true,
        enable_post: true,
    }) else {
        return;
    };
    let (w, h) = (960, 540);
    ctx.resize(w, h);
    ctx.update_post(&PostUniforms {
        grain_intensity: 0.0,
        ..Default::default()
    });

    // Exact `note_20261218_002217_light_is_visible_through_james` pose in `ap50`.
    let plr_pos = Vec3::new(-113_767.77, -5.0, 11_624.401);
    let yaw_rad = (-92.89134_f32).to_radians();
    let cam_back = Vec3::new(-112_685.086, -1142.5022, 11_404.195);
    let cam_target = plr_pos + Vec3::new(0.0, -950.0, 0.0);

    let mdl_bytes = std::fs::read(root.join("data/chr/jms/hhh_jms.mdl")).expect("read hhh_jms.mdl");
    let mut model = parse_mdl(&mdl_bytes).expect("parse hhh_jms.mdl");
    let anm_bytes =
        std::fs::read(root.join("data/chr/jms/jms_basic1.anm")).expect("read jms_basic1.anm");
    let anm = parse_anm(&anm_bytes, model.bone_count, &model.parents).expect("parse jms_basic1");

    let mut tex_bgs = Vec::new();
    let mut tid_to_slot = HashMap::new();
    let mut tids: Vec<u32> = model.textures.keys().copied().collect();
    tids.sort_unstable();
    for tid in tids {
        let tex = &model.textures[&tid];
        let rgba = tex.to_rgba().expect("decode James texture");
        let slot = tex_bgs.len() as u16;
        tex_bgs.push(ctx.create_texture_bind_group(
            tex.width as u32,
            tex.height as u32,
            &rgba,
            Some(&format!("SH2-376 James Tex {tid}")),
        ));
        tid_to_slot.insert(tid, slot);
    }
    for pr in &mut model.primitives {
        if let Some(&slot) = tid_to_slot.get(&(pr.texture_index as u32)) {
            pr.texture_index = slot;
        }
    }
    let mut gpu_mesh = GpuSkeletalMesh::from_model(
        &ctx.device,
        &ctx.skeletal_pipeline.bone_bind_group_layout,
        &ctx.skeletal_pipeline.material_bind_group_layout,
        &model,
    );
    gpu_mesh.set_pose_visible(0x15, true);

    let bind_locals = compute_bind_locals(&model.parents, &model.initial_matrices);
    let mut pose = Vec::new();
    let frame_idx = 123usize.min(anm.frames.len().saturating_sub(1));
    evaluate_pose_into(
        &model.parents,
        &bind_locals,
        &anm.frames[frame_idx],
        &mut pose,
    );
    let mut skin = Vec::new();
    compute_skin_matrices_with_inv_into(&pose, &model.inv_initial_matrices, &mut skin);

    let world = Mat4::from_translation(plr_pos) * Mat4::from_rotation_y(yaw_rad);
    for m in &mut skin {
        let m4 = world * Mat4::from_cols_array_2d(m).transpose();
        *m = m4.transpose().to_cols_array_2d();
    }

    let b3_world = world * Mat4::from_cols_array_2d(&pose[3]).transpose();
    let b3_rows = b3_world.transpose().to_cols_array_2d();
    let b3_pos = Vec3::new(b3_rows[0][3], b3_rows[1][3], b3_rows[2][3]);
    let b3_rot = [
        [b3_rows[0][0], b3_rows[0][1], b3_rows[0][2]],
        [b3_rows[1][0], b3_rows[1][1], b3_rows[1][2]],
        [b3_rows[2][0], b3_rows[2][1], b3_rows[2][2]],
    ];
    let (pocket_pos, pocket_dir) =
        FlashlightSweepState::compute_chest_bone_light_original(b3_pos, &b3_rot);

    let (ap50_map, ap50_bgs) = upload_map_for_tier(&ctx, &loader, "bg/ap/ap50.map", "ap50", false);
    ctx.set_room_clear_color(true, None);
    let mut spot = SpotlightUniforms {
        position: [pocket_pos.x, pocket_pos.y, pocket_pos.z, 1.0],
        direction_inner: [pocket_dir.x, pocket_dir.y, pocket_dir.z, 0.90],
        color_outer: [1.0, 0.95, 0.85, 0.65],
        ambient_tint: [1.0, 1.0, 1.0, 0.15],
        fill_and_range: [0.0, 6000.0, 1.0, 0.0],
        ..Default::default()
    };
    spot.set_ps2_falloff(1500.0, 6000.0, false);
    if let Some(env) = lookup_draw_env("AP", 50) {
        spot.set_draw_env_constants(env, 0.0, 0.0, true, LightingProfile::NativeEnhanced);
    }
    ctx.update_spotlight(&spot);
    let mut fog = FogUniforms {
        fog_color: [0.0, 0.0, 0.0, 1.0],
        fog_near: 5000.0,
        fog_far: 8000.0,
        density: 1.0,
        ..Default::default()
    };
    fog.apply_video_options(FogQuality::ModernVolumetric, true);
    ctx.update_fog(&fog);

    let proj =
        perspective_rh_reverse_z(45.0_f32.to_radians(), w as f32 / h as f32, 25.0, 120_000.0);

    // 1. Negative control: camera behind James (`note_20261218_002217` pose) after resize.
    //    James's torso occludes `pocket_pos`, so `LensFlarePipeline::fs_main` must discard 100%.
    let view_back = Mat4::look_at_rh(cam_back, cam_target, Vec3::NEG_Y);
    ctx.update_camera(proj * view_back, proj.inverse(), cam_back);
    ctx.update_lens_flares(&[]);
    ctx.render_scene(
        Some(&ap50_map),
        Some(&ap50_bgs),
        &[(&gpu_mesh, &skin[..], Some(&tex_bgs[..]))],
    );
    let back_no_flare = readback_ldr_rgba8(&ctx);

    let clip_back = proj * view_back * pocket_pos.extend(1.0);
    let ndc_back = clip_back.truncate() / clip_back.w;
    let uv_back = [ndc_back.x * 0.5 + 0.5, 0.5 - ndc_back.y * 0.5];
    let back_flare = GpuLensFlareQuad::from_rect(
        [ndc_back.x, ndc_back.y, 0.14, 0.18],
        [0.0, 0.0, 0.5, 0.5],
        [1.0, 1.0, 1.0, 1.0],
    )
    .with_center_depth(uv_back, ndc_back.z);
    ctx.update_lens_flares(&[back_flare]);
    ctx.render_scene(
        Some(&ap50_map),
        Some(&ap50_bgs),
        &[(&gpu_mesh, &skin[..], Some(&tex_bgs[..]))],
    );
    let back_with_flare = readback_ldr_rgba8(&ctx);
    let back_diff = max_channel_diff(&back_no_flare, &back_with_flare);
    assert_eq!(
        back_diff, 0,
        "SH2-376: flashlight lens flare must be 100% occluded by James's back after resize (got max diff {back_diff})"
    );

    // 2. Positive control: camera in front of James looking at his unoccluded pocket flashlight.
    let cam_front = pocket_pos + pocket_dir * 900.0 + Vec3::new(0.0, -200.0, 0.0);
    let view_front = Mat4::look_at_rh(cam_front, pocket_pos, Vec3::NEG_Y);
    ctx.update_camera(proj * view_front, proj.inverse(), cam_front);
    ctx.update_lens_flares(&[]);
    ctx.render_scene(
        Some(&ap50_map),
        Some(&ap50_bgs),
        &[(&gpu_mesh, &skin[..], Some(&tex_bgs[..]))],
    );
    let front_no_flare = readback_ldr_rgba8(&ctx);

    let clip_front = proj * view_front * pocket_pos.extend(1.0);
    let ndc_front = clip_front.truncate() / clip_front.w;
    let uv_front = [ndc_front.x * 0.5 + 0.5, 0.5 - ndc_front.y * 0.5];
    let front_flare = GpuLensFlareQuad::from_rect(
        [ndc_front.x, ndc_front.y, 0.14, 0.18],
        [0.0, 0.0, 0.5, 0.5],
        [1.0, 1.0, 1.0, 1.0],
    )
    .with_center_depth(uv_front, ndc_front.z);
    ctx.update_lens_flares(&[front_flare]);
    ctx.render_scene(
        Some(&ap50_map),
        Some(&ap50_bgs),
        &[(&gpu_mesh, &skin[..], Some(&tex_bgs[..]))],
    );
    let front_with_flare = readback_ldr_rgba8(&ctx);
    let front_diff = max_channel_diff(&front_no_flare, &front_with_flare);
    assert!(
        front_diff > 40,
        "SH2-376 positive control: unoccluded front-facing lens flare must render visibly after resize (got max diff {front_diff})"
    );

    if let Some(ref dir) = proof_dir {
        save_png_rgba(
            &dir.join("sh2_376_ap50_back_occluded_after_resize.png"),
            w,
            h,
            &back_with_flare,
        );
        save_png_rgba(
            &dir.join("sh2_376_ap50_front_visible_after_resize.png"),
            w,
            h,
            &front_with_flare,
        );
    }
}

#[test]
fn sh2_377_ap50_door_plates_sh2e_and_4k_gutter_seam_parity() {
    let Some(root) = game_root() else {
        return;
    };
    let proof_dir = std::env::var_os("SH2_376_377_PROOF_DIR").map(PathBuf::from);
    let loader = TextureLoader::new(root.join("data"), Some(root.join("sh2e")));

    // 1. Layer 3 retail texture parity: `ap50.map` `tid=2121` (`SH2:EE` `DXT4`) must preserve
    //    `is_dxt4() == true` while repairing the `x=323` door number-plate seam column to match
    //    retail `data/bg/ap/ap50.map` (`y=98` brass top rim R >= 80 instead of crushed 49).
    let ap50_van = loader
        .load_map_for_enhancement("bg/ap/ap50.map", "ap50", false, false)
        .expect("load vanilla ap50");
    let ap50_sh2e = loader
        .load_map_for_enhancement("bg/ap/ap50.map", "ap50", true, false)
        .expect("load sh2e ap50");
    let t_van = ap50_van.textures.get(&2121).expect("vanilla tid=2121");
    let t_sh2e = ap50_sh2e.textures.get(&2121).expect("sh2e tid=2121");
    assert!(
        t_sh2e.is_dxt4(),
        "sh2e ap50 tid=2121 must remain KIND_DXT4 for FlashlightReflection grime glass"
    );
    let van_rgba = t_van.to_rgba().expect("decode vanilla 2121");
    let sh2e_rgba = t_sh2e.to_rgba().expect("decode sh2e 2121");
    let seam_off = (98 * t_sh2e.width + 323) * 4;
    let van_r = van_rgba[seam_off];
    let sh2e_r = sh2e_rgba[seam_off];
    assert!(
        sh2e_r.abs_diff(van_r) <= 8,
        "SH2-377: ap50 tid=2121 seam column (323, 98) R must match vanilla ({van_r}), got {sh2e_r}"
    );

    // 2. Layer 4 headless offscreen verification for Door 207 & Door 208 (`ap50`).
    let (w, h) = (960, 540);
    let Some(ctx) = RenderContext::new_headless(RendererConfig {
        width: w,
        height: h,
        enable_fog: true,
        enable_post: true,
        ..Default::default()
    }) else {
        return;
    };
    ctx.update_post(&PostUniforms {
        grain_intensity: 0.0,
        ..Default::default()
    });
    ctx.set_room_clear_color(true, None);
    ctx.update_fog(&FogUniforms {
        fog_color: [0.0, 0.0, 0.0, 1.0],
        fog_near: 4182.0,
        fog_far: 7182.0,
        density: 1.0,
        ..Default::default()
    });
    let proj =
        perspective_rh_reverse_z(55.0_f32.to_radians(), w as f32 / h as f32, 25.0, 120_000.0);

    let (van_map, van_bgs) = upload_map_for_tier(&ctx, &loader, "bg/ap/ap50.map", "ap50", false);
    let (k4_map, k4_bgs) = upload_map_for_tier(&ctx, &loader, "bg/ap/ap50.map", "ap50", true);

    for (name, eye, yaw_deg) in [
        (
            "door207",
            Vec3::new(-99_346.625, -835.9551, 19_941.566),
            78.82141_f32,
        ),
        (
            "door208",
            Vec3::new(-99_312.9, -832.8249, 26_312.344),
            82.16997_f32,
        ),
    ] {
        let yaw = yaw_deg.to_radians();
        let fwd = Vec3::new(yaw.sin(), 0.0, yaw.cos());
        let view = Mat4::look_at_rh(eye, eye + fwd * 800.0, Vec3::NEG_Y);
        ctx.update_camera(proj * view, proj.inverse(), eye);
        let mut spot = SpotlightUniforms {
            position: [eye.x, eye.y, eye.z, 1.0],
            direction_inner: [fwd.x, fwd.y, fwd.z, 0.90],
            color_outer: [0.95, 0.90, 0.80, 0.65],
            ambient_tint: [1.0, 1.0, 1.0, 0.15],
            ..Default::default()
        };
        spot.set_ps2_falloff(1500.0, 6000.0, false);
        if let Some(env) = lookup_draw_env("AP", 50) {
            spot.set_draw_env_constants(env, 0.0, 0.0, true, LightingProfile::NativeEnhanced);
        }
        ctx.update_spotlight(&spot);

        ctx.render_scene(Some(&van_map), Some(&van_bgs), &[]);
        let van_img = readback_ldr_rgba8(&ctx);
        ctx.render_scene(Some(&k4_map), Some(&k4_bgs), &[]);
        let k4_img = readback_ldr_rgba8(&ctx);

        // Center-band mean absolute RGB diff between Vanilla and repaired 4K must stay small
        // (no 35-50% black vertical seam stripe bisecting the door number plaque).
        let mut diff_sum = 0u64;
        let mut count = 0u64;
        for y in (h * 55 / 100)..(h * 82 / 100) {
            for x in (w * 42 / 100)..(w * 60 / 100) {
                let o = ((y * w + x) * 4) as usize;
                diff_sum += u64::from(van_img[o].abs_diff(k4_img[o]));
                diff_sum += u64::from(van_img[o + 1].abs_diff(k4_img[o + 1]));
                diff_sum += u64::from(van_img[o + 2].abs_diff(k4_img[o + 2]));
                count += 3;
            }
        }
        let mean_diff = diff_sum as f32 / count as f32;
        assert!(
            mean_diff < 5.0,
            "SH2-377 {name}: repaired Ai4kMaster plaque must closely match Vanilla (mean_diff={mean_diff:.2})"
        );

        if let Some(ref dir) = proof_dir {
            save_png_rgba(
                &dir.join(format!("sh2_377_ap50_{name}_vanilla.png")),
                w,
                h,
                &van_img,
            );
            save_png_rgba(
                &dir.join(format!("sh2_377_ap50_{name}_ai4k.png")),
                w,
                h,
                &k4_img,
            );
        }
    }
}
