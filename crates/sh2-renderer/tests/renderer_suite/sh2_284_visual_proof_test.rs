//! Layer 4 offscreen GPU visual proof tests for **SH2-284**:
//! - Tinted `screen_fog` (`ob01.map`, cool vs warm `fog_color.rgb` under `D3DTOP_MODULATE2X`).
//! - James-only `sh2gfw_Get_JmsGunLight` (`0x0028e240`, `+0.075` floor) & Maria eye `SpecularFix`
//!   (`hhh_jms.mdl` + `hhh_mar.mdl`, Vanilla PS2 vs SH2:EE Enhanced).
//! - SH2:EE `HalogenLightFix` (`ap26.map` mode-3 fixtures, Vanilla PS2 vs Enhanced).

use std::path::PathBuf;
use std::sync::Arc;

use glam::{Mat4, Vec3};
use sh2_assets::formats::mdls::parse_mdl;
use sh2_assets::formats::texture::TextureLoader;
use sh2_core::config::{LightingProfile, ShadowQualityMode};
use sh2_renderer::fog::FogUniforms;
use sh2_renderer::light::{
    JmsSpotManager, SpotlightUniforms, GUN_LIGHT_JMS_BASE_OFFSET,
    GUN_LIGHT_NORMALIZED_AMBIENT_MULTIPLIER,
};
use sh2_renderer::post::PostUniforms;
use sh2_renderer::{GpuSkeletalMesh, RenderContext, RendererConfig, SkeletalDrawItem};

use super::harness::{readback_ldr_rgba8, save_png_rgba, upload_map_for_tier};

fn game_root() -> Option<PathBuf> {
    let p = PathBuf::from("../../Silent-Hill-2-Restless-Dreams_Win_EN_Full-Rip/Silent Hill 2");
    p.exists().then_some(p)
}

#[test]
fn sh2_284_offscreen_visual_proof_screen_fog_tint_halogen_and_jms_gun_light() {
    let Some(root) = game_root() else {
        return;
    };
    let proof_dir = std::env::var_os("SH2_284_PROOF_DIR").map(PathBuf::from);
    let loader = TextureLoader::new(root.join("data"), Some(root.join("sh2e")));

    let (w, h) = (640, 360);
    let Some(mut ctx) = RenderContext::new_headless(RendererConfig {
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

    let set_cam = |ctx: &RenderContext, eye: Vec3, target: Vec3, fov_deg: f32| {
        let view = Mat4::look_at_rh(eye, target, Vec3::NEG_Y);
        let proj = sh2_renderer::perspective_rh_reverse_z(
            fov_deg.to_radians(),
            w as f32 / h as f32,
            25.0,
            120_000.0,
        );
        ctx.update_camera(proj * view, proj.inverse(), eye);
    };

    // 1. Tinted screen_fog on retail `ob01.map` (Observation Deck):
    // Compare neutral cool-grey fog vs warm amber fog_color.rgb — warm fog must yield higher R-B delta.
    let (ob_map, ob_bgs) = upload_map_for_tier(&ctx, &loader, "bg/ob/ob01.map", "ob01", false);
    let ob_eye = Vec3::new(17_500.0, -1_500.0, -5_200.0);
    let ob_target = Vec3::new(18_100.0, -1_100.0, -1_800.0);
    set_cam(&ctx, ob_eye, ob_target, 58.0);
    let mut ob_spot = SpotlightUniforms::default();
    if let Some(env) = sh2_core::lighting::lookup_draw_env("OB", 1) {
        ob_spot.set_draw_env_constants(env, 0.0, 0.0, false, LightingProfile::Ps2Authentic);
    }
    ctx.update_spotlight(&ob_spot);

    let mut fog_cool = FogUniforms {
        fog_color: [0.55, 0.62, 0.72, 1.0],
        fog_near: 4000.0,
        fog_far: 24000.0,
        density: 1.0,
        screen_fog_uv: [0.5, 0.5, 0.125, 0.40],
        ..Default::default()
    };
    ctx.update_fog(&fog_cool);
    ctx.render_scene(Some(&ob_map), Some(&ob_bgs), &[]);
    let cool_rgba = readback_ldr_rgba8(&ctx);

    fog_cool.fog_color = [0.85, 0.45, 0.25, 1.0];
    ctx.update_fog(&fog_cool);
    ctx.render_scene(Some(&ob_map), Some(&ob_bgs), &[]);
    let warm_rgba = readback_ldr_rgba8(&ctx);

    let channel_means = |rgba: &[u8]| -> [f32; 3] {
        let mut s = [0.0f64; 3];
        let n = (rgba.len() / 4).max(1) as f64;
        for px in rgba.as_chunks::<4>().0 {
            s[0] += f64::from(px[0]);
            s[1] += f64::from(px[1]);
            s[2] += f64::from(px[2]);
        }
        [(s[0] / n) as f32, (s[1] / n) as f32, (s[2] / n) as f32]
    };
    let cool_rgb = channel_means(&cool_rgba);
    let warm_rgb = channel_means(&warm_rgba);
    assert!(
        (warm_rgb[0] - warm_rgb[2]) > (cool_rgb[0] - cool_rgb[2]) + 10.0,
        "Warm screen_fog tint must increase R-B channel delta: cool={cool_rgb:?}, warm={warm_rgb:?}"
    );
    if let Some(ref dir) = proof_dir {
        save_png_rgba(
            &dir.join("sh2_284_ob01_screen_fog_cool.png"),
            w,
            h,
            &cool_rgba,
        );
        save_png_rgba(
            &dir.join("sh2_284_ob01_screen_fog_warm.png"),
            w,
            h,
            &warm_rgba,
        );
    }

    // 2. James `jms_gun_light` (+0.075 floor) vs Vanilla zero gun_light & Maria eye specular preservation
    type LoadedChar = (
        GpuSkeletalMesh,
        Vec<Arc<wgpu::BindGroup>>,
        Vec<[[f32; 4]; 4]>,
    );
    let load_char = |rel: &str| -> LoadedChar {
        let bytes = std::fs::read(root.join(rel)).expect("read mdl");
        let mut mdl = parse_mdl(&bytes).expect("parse mdl");
        let mut bgs = Vec::new();
        let mut tid_map = std::collections::HashMap::new();
        let mut tids: Vec<u32> = mdl.textures.keys().copied().collect();
        tids.sort_unstable();
        for tid in tids {
            if let Some(tex) = mdl.textures.get(&tid) {
                if let Ok(rgba) = tex.to_rgba() {
                    let slot = bgs.len() as u16;
                    bgs.push(ctx.create_texture_bind_group(
                        tex.width as u32,
                        tex.height as u32,
                        &rgba,
                        Some(rel),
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
        let gpu = ctx.compile_skeletal_mesh_named(&mdl, rel);
        (
            gpu,
            bgs,
            vec![Mat4::IDENTITY.to_cols_array_2d(); bone_count],
        )
    };
    let (jms_gpu, jms_bgs, mut jms_skins) = load_char("data/chr/jms/hhh_jms.mdl");
    let (mar_gpu, mar_bgs, mut mar_skins) = load_char("data/chr/mar/hhh_mar.mdl");
    assert!(jms_gpu.is_james);
    assert!(!mar_gpu.is_james);

    for m in &mut jms_skins {
        m[0][3] = 280.0;
    }
    for m in &mut mar_skins {
        m[0][3] = -280.0;
    }
    let chars: [SkeletalDrawItem<'_>; 2] = [
        (&jms_gpu, &jms_skins, Some(&jms_bgs)),
        (&mar_gpu, &mar_skins, Some(&mar_bgs)),
    ];

    ctx.config.enable_fog = false;
    set_cam(
        &ctx,
        Vec3::new(0.0, -650.0, 1250.0),
        Vec3::new(0.0, -650.0, 0.0),
        45.0,
    );
    let mut dark_spot = SpotlightUniforms {
        position: [0.0, -650.0, 1200.0, 1.0],
        direction_inner: [0.0, 0.0, -1.0, 0.90],
        color_outer: [0.9, 0.85, 0.78, 0.75],
        ambient_tint: [1.0, 1.0, 1.0, 0.35],
        ..Default::default()
    };
    dark_spot.set_gun_and_dark_trim(0.0, 0.0, true);
    ctx.update_spotlight(&dark_spot);

    // Vanilla PS2: specular_scale = 1.0, no jms_gun_light floor override
    ctx.update_shadow_config(ShadowQualityMode::ClassicPs2Stencil, 170.0 / 255.0, 1.0);
    ctx.update_jms_gun_light(0.0);
    ctx.render_scene(None, None, &chars);
    let chars_vanilla = readback_ldr_rgba8(&ctx);

    // Enhanced + idle James `jms_gun_light()` (`sh2gfw_Get_JmsGunLight` = 0.075 idle).
    // Both `SLUS_202.28` (`0x00130050:646`, `0x001303b0:756`, `0x00130710:822`) and `sh2pc.exe`
    // (`0x00508410:5522-5565`, `0x005087a0`, `0x00508a40`) subtract `0.075` before applying gun
    // flash, so idle `0.075` must NOT lift James's ambient relative to `0.0` (`SH2-424`).
    let mut jms_spot = JmsSpotManager::new();
    assert!((jms_spot.jms_gun_light() - GUN_LIGHT_JMS_BASE_OFFSET).abs() < 1e-6);
    assert!((GUN_LIGHT_NORMALIZED_AMBIENT_MULTIPLIER - 0.5).abs() < 1e-6);
    ctx.update_shadow_config(
        ShadowQualityMode::EnhancedEditionSoft,
        170.0 / 255.0,
        sh2_core::lighting::specular_intensity_scale(
            "hhh_jms",
            0,
            LightingProfile::EnhancedEdition,
        ),
    );
    ctx.update_jms_gun_light(jms_spot.jms_gun_light());
    ctx.render_scene(None, None, &chars);
    let chars_enhanced = readback_ldr_rgba8(&ctx);

    let left_luma = |rgba: &[u8]| -> f32 {
        let mut s = 0.0f64;
        let mut c = 0u64;
        for y in 0..h {
            for x in 0..(w / 2) {
                let idx = ((y * w + x) * 4) as usize;
                s += 0.299 * f64::from(rgba[idx])
                    + 0.587 * f64::from(rgba[idx + 1])
                    + 0.114 * f64::from(rgba[idx + 2]);
                c += 1;
            }
        }
        (s / c.max(1) as f64) as f32
    };
    let idle_diff = (left_luma(&chars_enhanced) - left_luma(&chars_vanilla)).abs();
    assert!(
        idle_diff < 1.5,
        "Idle jms_gun_light (0.075) must not add a phantom ambient floor to James (`SH2-424`): vanilla={}, enhanced={}",
        left_luma(&chars_vanilla),
        left_luma(&chars_enhanced)
    );

    // Firing a gunshot (`gun_light = 0.75` after trigger tick) must brighten James cleanly.
    jms_spot.trigger_gun_light();
    jms_spot.propagate_gun_light();
    assert!(jms_spot.jms_gun_light() > GUN_LIGHT_JMS_BASE_OFFSET + 0.5);
    ctx.update_jms_gun_light(jms_spot.jms_gun_light());
    ctx.render_scene(None, None, &chars);
    let chars_firing = readback_ldr_rgba8(&ctx);
    assert!(
        left_luma(&chars_firing) > left_luma(&chars_enhanced) + 1.0,
        "Active gunshot jms_gun_light must lift James luminance: idle={}, firing={}",
        left_luma(&chars_enhanced),
        left_luma(&chars_firing)
    );
    if let Some(ref dir) = proof_dir {
        save_png_rgba(
            &dir.join("sh2_284_chars_vanilla_ps2.png"),
            w,
            h,
            &chars_vanilla,
        );
        save_png_rgba(
            &dir.join("sh2_284_chars_enhanced_sh2ee.png"),
            w,
            h,
            &chars_enhanced,
        );
    }

    // 3. `HalogenLightFix` on `ap26.map` (mode-3 halogen fixtures): Vanilla PS2 vs Enhanced
    let ap_raw = loader
        .load_vanilla_map("bg/ap/ap26.map", "ap26")
        .expect("load ap26.map");
    let (mut min_v, mut max_v) = (Vec3::splat(f32::MAX), Vec3::splat(f32::MIN));
    for b in &ap_raw.batches {
        for &pos in &b.positions {
            let p = Vec3::from_array(pos);
            min_v = min_v.min(p);
            max_v = max_v.max(p);
        }
    }
    let ap_center = (min_v + max_v) * 0.5;
    let (ap_map, ap_bgs) = upload_map_for_tier(&ctx, &loader, "bg/ap/ap26.map", "ap26", false);
    let ap_eye = Vec3::new(ap_center.x, ap_center.y - 200.0, ap_center.z + 1800.0);
    set_cam(&ctx, ap_eye, ap_center, 60.0);
    let mut ap_spot = SpotlightUniforms {
        position: [ap_eye.x, ap_eye.y, ap_eye.z, 1.0],
        direction_inner: [0.0, 0.0, -1.0, 0.85],
        color_outer: [1.1, 1.05, 0.95, 0.65],
        ambient_tint: [1.0, 1.0, 1.0, 0.5],
        ..Default::default()
    };
    if let Some(env) = sh2_core::lighting::lookup_draw_env("AP", 26) {
        ap_spot.set_draw_env_constants(env, 0.0, 0.0, true, LightingProfile::Ps2Authentic);
    }
    ap_spot.set_halogen_fullbright_mode3(false);
    ctx.update_spotlight(&ap_spot);
    ctx.render_scene(Some(&ap_map), Some(&ap_bgs), &[]);
    let ap_vanilla = readback_ldr_rgba8(&ctx);

    ap_spot.set_halogen_fullbright_mode3(sh2_core::lighting::is_halogen_fullbright_room("ap26"));
    ctx.update_spotlight(&ap_spot);
    ctx.render_scene(Some(&ap_map), Some(&ap_bgs), &[]);
    let ap_enhanced = readback_ldr_rgba8(&ctx);

    if let Some(ref dir) = proof_dir {
        save_png_rgba(
            &dir.join("sh2_284_ap26_halogen_vanilla.png"),
            w,
            h,
            &ap_vanilla,
        );
        save_png_rgba(
            &dir.join("sh2_284_ap26_halogen_enhanced.png"),
            w,
            h,
            &ap_enhanced,
        );
    }
}
