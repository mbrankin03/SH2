//! Layer 3 & Layer 4 parity tests for **SH2-360**:
//! - Removes BG `.map`-only `camera_fill` (`SLUS_202.28` `Programed_Light_Set` `0x0028eaf0:513` ->
//!   `sh2gfw_Set_PallarelLight(..., 1)`; `sh2pc.exe` `FUN_0050ab80` `0x0050ab80:7238-7249` /
//!   `0x0050b036` -> `FUN_0047b210(..., 1)`) from `Model3` character shading in `skinning.wgsl`.
//! - Gates the retail PC `+ 0.3 * min(dark_trim, 1.0)` character ambient boost (`sh2pc.exe`
//!   `FUN_0050dd00` `0x0050dd00:8928-8935`, `DAT_008a0074 = 0.3f`) off in
//!   `LightingProfile::Ps2Authentic` and `LightingProfile::NativeEnhanced` for strict `SLUS_202.28`
//!   `Model3UpdateGlobalAmbient` (`0x00128e70`, `Chacter_Draw/model3_sub_n.c:216-223`) parity
//!   (retaining it only in retail PC `LightingProfile::EnhancedEdition`).

use std::path::PathBuf;
use std::sync::Arc;

use glam::{Mat4, Vec3};
use sh2_assets::formats::mdls::parse_mdl;
use sh2_assets::formats::texture::TextureLoader;
use sh2_core::config::LightingProfile;
use sh2_renderer::fog::FogUniforms;
use sh2_renderer::light::uniforms::{PS2_CHAR_AMBIENT_INDOOR_MULT, PS2_CHAR_DARK_TRIM_ADD};
use sh2_renderer::light::SpotlightUniforms;
use sh2_renderer::post::PostUniforms;
use sh2_renderer::{GpuSkeletalMesh, RenderContext, RendererConfig, SkeletalDrawItem};

use super::harness::{readback_ldr_rgba8, save_png_rgba, upload_map_for_tier};

fn game_root() -> Option<PathBuf> {
    let p = PathBuf::from("../../Silent-Hill-2-Restless-Dreams_Win_EN_Full-Rip/Silent Hill 2");
    p.exists().then_some(p)
}

#[test]
fn sh2_360_ap104_char_global_ambient_ps2_vs_retail_pc_parity() {
    let ap104 = sh2_core::lighting::lookup_draw_env("AP", 104).expect("AP room 104 DrawEnvData");
    assert!(
        (ap104.ambient[0] - 0.15).abs() < 1e-5,
        "ap104 uses AP_DrawEnvData[14] ambient = 0.15"
    );

    let expected_ps2 = 0.15 * 2.0 * PS2_CHAR_AMBIENT_INDOOR_MULT; // 0.315
    for dark_trim in [0.0_f32, 0.3, 0.5, 1.0, 1.5] {
        for profile in [
            LightingProfile::Ps2Authentic,
            LightingProfile::NativeEnhanced,
        ] {
            let mut u_ps2 = SpotlightUniforms::default();
            u_ps2.set_draw_env_constants(ap104, 0.0, dark_trim, true, profile);
            assert!(
                (u_ps2.char_global_ambient[0] - expected_ps2).abs() < 1e-6,
                "{profile:?} must match SLUS_202.28 0x00128e70 (0.315) at dark_trim={dark_trim}, got {}",
                u_ps2.char_global_ambient[0]
            );
        }

        let expected_pc = expected_ps2 + PS2_CHAR_DARK_TRIM_ADD * dark_trim.min(1.0);
        let mut u_ee = SpotlightUniforms::default();
        u_ee.set_draw_env_constants(
            ap104,
            0.0,
            dark_trim,
            true,
            LightingProfile::EnhancedEdition,
        );
        assert!(
            (u_ee.char_global_ambient[0] - expected_pc).abs() < 1e-6,
            "EnhancedEdition must match sh2pc.exe 0x0050dd00 ({expected_pc}) at dark_trim={dark_trim}, got {}",
            u_ee.char_global_ambient[0]
        );
    }
}

#[test]
fn sh2_360_offscreen_ap104_dark_character_no_camera_fill_double_dip() {
    let Some(root) = game_root() else {
        return;
    };
    let proof_dir = std::env::var_os("SH2_360_PROOF_DIR").map(PathBuf::from);
    let loader = TextureLoader::new(root.join("data"), Some(root.join("sh2e")));

    let (w, h) = (640, 360);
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

    let (ap_map, ap_bgs) = upload_map_for_tier(&ctx, &loader, "bg/ap/ap104.map", "ap104", false);

    let bytes = std::fs::read(root.join("data/chr/jms/hhh_jms.mdl")).expect("read hhh_jms.mdl");
    let mut mdl = parse_mdl(&bytes).expect("parse hhh_jms.mdl");
    let mut jms_bgs: Vec<Arc<wgpu::BindGroup>> = Vec::new();
    let mut tid_map = std::collections::HashMap::new();
    let mut tids: Vec<u32> = mdl.textures.keys().copied().collect();
    tids.sort_unstable();
    for tid in tids {
        if let Some(tex) = mdl.textures.get(&tid) {
            if let Ok(rgba) = tex.to_rgba() {
                let slot = jms_bgs.len() as u16;
                jms_bgs.push(ctx.create_texture_bind_group(
                    tex.width as u32,
                    tex.height as u32,
                    &rgba,
                    Some("hhh_jms.mdl"),
                ));
                tid_map.insert(tid, slot);
            }
        }
    }
    for pr in &mut mdl.primitives {
        if let Some(&slot) = tid_map.get(&(pr.texture_index as u32)) {
            pr.texture_index = slot;
        }
    }
    let bone_count = mdl.bone_count;
    let jms_gpu: GpuSkeletalMesh = ctx.compile_skeletal_mesh_named(&mdl, "hhh_jms.mdl");

    // Exact playtest report `note_20261216_112356` pose in `ap104`:
    let player_pos = Vec3::new(46_615.8, 0.0, 11_202.358);
    let cam_eye = Vec3::new(45_784.734, -1_137.501_2, 11_375.245);
    let cam_target = player_pos + Vec3::new(0.0, -900.0, 0.0);
    let yaw_rad = 90.5_f32.to_radians();
    let jms_world = Mat4::from_translation(player_pos) * Mat4::from_rotation_y(yaw_rad);
    let jms_skins = vec![jms_world.transpose().to_cols_array_2d(); bone_count];
    let chars: [SkeletalDrawItem<'_>; 1] = [(&jms_gpu, &jms_skins, Some(&jms_bgs))];

    let view = Mat4::look_at_rh(cam_eye, cam_target, Vec3::NEG_Y);
    let proj = sh2_renderer::perspective_rh_reverse_z(
        52.0_f32.to_radians(),
        w as f32 / h as f32,
        25.0,
        120_000.0,
    );
    ctx.update_camera(proj * view, proj.inverse(), cam_eye);

    let fog = FogUniforms {
        fog_color: [0.0, 0.0, 0.0, 1.0],
        fog_near: 3000.0,
        fog_far: 8000.0,
        density: 1.0,
        ..Default::default()
    };
    ctx.update_fog(&fog);

    let ap104 = sh2_core::lighting::lookup_draw_env("AP", 104).expect("AP room 104 DrawEnvData");
    let build_dark_spot = |camera_fill_k: f32, dark_trim: f32, profile: LightingProfile| {
        let mut u = SpotlightUniforms {
            position: [player_pos.x, player_pos.y - 1200.0, player_pos.z, 1.0],
            direction_inner: [1.0, 0.0, 0.0, 0.90],
            color_outer: [0.0, 0.0, 0.0, 0.70],
            ambient_tint: [1.0, 1.0, 1.0, 0.15 * (0.5 + 0.25 * 0.3)],
            fill_and_range: [camera_fill_k, 6000.0, 0.3, 0.0],
            ..Default::default()
        };
        u.set_gun_and_dark_trim(0.0, dark_trim, true);
        u.set_draw_env_constants(ap104, 0.0, dark_trim, true, profile);
        u
    };

    let luma_sum = |rgba: &[u8]| -> f64 {
        rgba.as_chunks::<4>()
            .0
            .iter()
            .map(|px| {
                0.2126 * f64::from(px[0]) + 0.7152 * f64::from(px[1]) + 0.0722 * f64::from(px[2])
            })
            .sum()
    };

    // 1. Character-only render: varying `camera_fill_k` from 0.0 -> 0.075 must produce ZERO change
    // on James's pixels (proving `camera_fill` is strictly BG `.map` only).
    ctx.update_spotlight(&build_dark_spot(0.0, 0.3, LightingProfile::Ps2Authentic));
    ctx.render_scene(None, None, &chars);
    let char_no_fill = readback_ldr_rgba8(&ctx);
    assert!(
        luma_sum(&char_no_fill) > 0.0,
        "character-only render must produce visible James pixels so the max_diff == 0 check is non-vacuous"
    );

    ctx.update_spotlight(&build_dark_spot(0.075, 0.3, LightingProfile::Ps2Authentic));
    ctx.render_scene(None, None, &chars);
    let char_with_fill = readback_ldr_rgba8(&ctx);

    let max_diff = char_no_fill
        .iter()
        .zip(char_with_fill.iter())
        .map(|(&a, &b)| a.abs_diff(b))
        .max()
        .unwrap_or(0);
    assert_eq!(
        max_diff, 0,
        "camera_fill_k must NOT alter Model3 character shading in skinning.wgsl (max_diff={max_diff})"
    );

    // 2. Full scene (`ap104.map` + James): `Ps2Authentic` and `NativeEnhanced` both use the darker
    //    PS2 `SLUS_202.28` `0x00128e70` formula (`0.315`, no +0.3*dark_trim), matching identically
    //    and rendering darker than retail PC `EnhancedEdition` (`sh2pc.exe` `FUN_0050dd00` +0.09).
    ctx.update_spotlight(&build_dark_spot(0.0225, 0.3, LightingProfile::Ps2Authentic));
    ctx.render_scene(Some(&ap_map), Some(&ap_bgs), &chars);
    let scene_ps2 = readback_ldr_rgba8(&ctx);

    ctx.update_spotlight(&build_dark_spot(
        0.0225,
        0.3,
        LightingProfile::NativeEnhanced,
    ));
    ctx.render_scene(Some(&ap_map), Some(&ap_bgs), &chars);
    let scene_ne = readback_ldr_rgba8(&ctx);
    assert_eq!(
        scene_ps2, scene_ne,
        "NativeEnhanced must match Ps2Authentic (SLUS_202.28 0x00128e70) in dark ap104"
    );

    ctx.update_spotlight(&build_dark_spot(
        0.0225,
        0.3,
        LightingProfile::EnhancedEdition,
    ));
    ctx.render_scene(Some(&ap_map), Some(&ap_bgs), &chars);
    let scene_ee = readback_ldr_rgba8(&ctx);

    let ps2_luma = luma_sum(&scene_ps2);
    let ee_luma = luma_sum(&scene_ee);
    assert!(
        ps2_luma < ee_luma,
        "Ps2Authentic/NativeEnhanced (SLUS_202.28 0x00128e70) must render James darker than EnhancedEdition (sh2pc.exe 0x0050dd00): ps2={ps2_luma:.1}, ee={ee_luma:.1}"
    );

    if let Some(ref dir) = proof_dir {
        save_png_rgba(
            &dir.join("sh2_360_ap104_ps2_authentic.png"),
            w,
            h,
            &scene_ps2,
        );
        save_png_rgba(
            &dir.join("sh2_360_ap104_native_enhanced.png"),
            w,
            h,
            &scene_ne,
        );
        save_png_rgba(
            &dir.join("sh2_360_ap104_enhanced_edition.png"),
            w,
            h,
            &scene_ee,
        );
    }
}
