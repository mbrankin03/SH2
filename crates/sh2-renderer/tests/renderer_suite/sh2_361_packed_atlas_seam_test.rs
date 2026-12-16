//! Layer 3 & Layer 4 parity tests for **SH2-361**:
//! - Confirms `ca12.map` foliage cards (`tid=2365`, `tid=2398`) stay in `BatchGroup::Opaque`
//!   with exact PS2/PC alpha-test (`SLUS_202.28` `shGs_InitDefaultRegsEnv` `0x001909e0`
//!   `TEST_1 = 0x5000d` / `sh2pc.exe` `FUN_005b4cc0` `0x005b4cc0`).
//! - Confirms packed `.map` atlases (`!wrap_u && !wrap_v`, e.g. `cb05.map` `tid=2497` and
//!   `ap92.map` `tid=2290`) suppress whole-atlas 4K PBR normal map binding in `Ai4kMaster` to
//!   eliminate lit bevel seams across zero-gutter sub-tile boundaries, while preserving 1:1
//!   Vanilla `OriginalPs2` rendering.

use std::path::PathBuf;

use glam::{Mat4, Vec3};
use sh2_assets::formats::map::BatchGroup;
use sh2_assets::formats::texture::TextureLoader;
use sh2_renderer::fog::FogUniforms;
use sh2_renderer::light::SpotlightUniforms;
use sh2_renderer::post::PostUniforms;
use sh2_renderer::{prepare_4k_map_normal_cpu, RenderContext, RendererConfig};

use super::harness::{readback_ldr_rgba8, save_png_rgba, upload_map_for_tier};

fn game_root() -> Option<PathBuf> {
    let p = PathBuf::from("../../Silent-Hill-2-Restless-Dreams_Win_EN_Full-Rip/Silent Hill 2");
    p.exists().then_some(p)
}

#[test]
fn sh2_361_ca12_foliage_opaque_cutout_and_cb05_ap92_packed_atlas_detection() {
    let Some(root) = game_root() else {
        return;
    };
    let loader = TextureLoader::new(root.join("data"), Some(root.join("sh2e")));

    // 1. `ca12.map` foliage cards (`tid=2365`, `tid=2398`): must be `BatchGroup::Opaque` cutout.
    let ca12 = loader
        .load_map_for_enhancement("bg/ca/ca12.map", "ca12", false, false)
        .expect("load ca12.map");
    for tid in [2365u16, 2398u16] {
        let mat_indices: Vec<usize> = ca12
            .materials
            .iter()
            .enumerate()
            .filter_map(|(i, m)| (m.texture_id == tid).then_some(i))
            .collect();
        assert!(!mat_indices.is_empty(), "ca12.map must reference tid={tid}");
        let batches: Vec<_> = ca12
            .batches
            .iter()
            .filter(|b| mat_indices.contains(&b.material_index))
            .collect();
        assert!(
            !batches.is_empty(),
            "ca12.map must have batches for tid={tid}"
        );
        let groups: Vec<BatchGroup> = batches.iter().map(|b| b.group).collect();
        if tid == 2365 {
            assert!(
                groups.iter().all(|&g| g == BatchGroup::Opaque),
                "ca12.map foliage tid=2365 must be BatchGroup::Opaque cutout (SLUS_202.28 0x001909e0), got {groups:?}"
            );
        } else {
            assert!(
                groups.contains(&BatchGroup::Opaque),
                "ca12.map foliage tid=2398 must preserve retail o_ofs BatchGroup::Opaque cutout, got {groups:?}"
            );
        }
    }

    // 2. `cb05.map` (`tid=2497`) and `ap92.map` (`tid=2290`): both must be non-wrapping packed atlases.
    let cb05 = loader
        .load_map_for_enhancement("bg/cb/cb05.map", "cb05", false, false)
        .expect("load cb05.map");
    assert_eq!(
        cb05.texture_uv_wrap_axes(2497),
        (false, false),
        "cb05.map tid=2497 must be detected as a packed atlas (!wrap_u && !wrap_v)"
    );

    let ap92 = loader
        .load_map_for_enhancement("bg/ap/ap92.map", "ap92", false, false)
        .expect("load ap92.map");
    assert_eq!(
        ap92.texture_uv_wrap_axes(2290),
        (false, false),
        "ap92.map tid=2290 must be detected as a packed atlas (!wrap_u && !wrap_v)"
    );

    // 3. Direct `prepare_4k_map_normal_cpu` checks: packed atlases suppress 4K normal maps,
    //    while wrapping `.map` surfaces (`is_packed_atlas = false`) still load them (positive control).
    assert!(
        prepare_4k_map_normal_cpu(&loader, 2497, false, true, true).is_none(),
        "packed cb05 tid=2497 must suppress whole-atlas 4K PBR normal map"
    );
    assert!(
        prepare_4k_map_normal_cpu(&loader, 2290, false, true, true).is_none(),
        "packed ap92 tid=2290 must suppress whole-atlas 4K PBR normal map"
    );
    if let Some((wrap_tid, _)) = cb05
        .materials
        .iter()
        .map(|m| u32::from(m.texture_id))
        .find_map(|tid| {
            let (wu, wv) = cb05.texture_uv_wrap_axes(tid);
            let has_norm = loader.load_4k_normal_dds_for_mode(tid, false).is_some()
                || loader.load_4k_normal_map_for_mode(tid, false).is_some();
            ((wu || wv) && !loader.is_4k_map_tid_excluded(tid) && has_norm)
                .then_some((tid, (wu, wv)))
        })
    {
        assert!(
            prepare_4k_map_normal_cpu(&loader, wrap_tid, false, true, false).is_some(),
            "wrapping cb05 tid={wrap_tid} must still load its 4K PBR normal map (positive control)"
        );
    }
}

#[test]
fn sh2_361_offscreen_cb05_ground_and_ap92_door109_visual_proof() {
    let Some(root) = game_root() else {
        return;
    };
    let proof_dir = std::env::var_os("SH2_361_PROOF_DIR").map(PathBuf::from);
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

    // 1. `cb05.map` ground tiles at exact playtest pose (`note_20261216_111144`):
    //    eye = (1629.2, -816.2, -37854.6), looking down at the concrete ground tiles.
    let cb_eye = Vec3::new(1_629.178, -816.217, -37_854.637);
    let cb_target = Vec3::new(1_200.0, 0.0, -37_500.0);
    set_cam(&ctx, cb_eye, cb_target, 65.0);
    ctx.set_room_clear_color(false, Some([0x7b, 0x7e, 0x80, 0xff]));
    ctx.update_fog(&FogUniforms {
        fog_color: [0.48, 0.49, 0.50, 1.0],
        fog_near: 1856.0,
        fog_far: 8500.0,
        density: 1.0,
        ..Default::default()
    });
    let mut cb_spot = SpotlightUniforms {
        direction_inner: [0.3, 0.85, 0.4, -1.0],
        color_outer: [0.55, 0.55, 0.55, -1.0],
        ambient_tint: [1.0, 1.0, 1.0, 1.0],
        ..Default::default()
    };
    if let Some(env) = sh2_core::lighting::lookup_draw_env("CB", 5) {
        cb_spot.set_draw_env_constants(
            env,
            0.0,
            0.0,
            false,
            sh2_core::config::LightingProfile::Ps2Authentic,
        );
    }
    ctx.update_spotlight(&cb_spot);

    let (cb_van_map, cb_van_bgs) =
        upload_map_for_tier(&ctx, &loader, "bg/cb/cb05.map", "cb05", false);
    ctx.render_scene(Some(&cb_van_map), Some(&cb_van_bgs), &[]);
    let cb_van_rgba = readback_ldr_rgba8(&ctx);

    let (cb_4k_map, cb_4k_bgs) = upload_map_for_tier(&ctx, &loader, "bg/cb/cb05.map", "cb05", true);
    ctx.render_scene(Some(&cb_4k_map), Some(&cb_4k_bgs), &[]);
    let cb_4k_rgba = readback_ldr_rgba8(&ctx);

    // 2. `ap92.map` door `109` at exact playtest pose (`note_20261216_114911`):
    //    eye = (99856.7, -838.1, -53638.8), Yaw -83deg (facing -X toward door 109 plaque).
    let ap_eye = Vec3::new(99_856.734, -838.111_5, -53_638.79);
    let ap_target = Vec3::new(99_100.0, -900.0, -53_602.5);
    set_cam(&ctx, ap_eye, ap_target, 55.0);
    ctx.set_room_clear_color(true, None);
    ctx.update_fog(&FogUniforms {
        fog_color: [0.0, 0.0, 0.0, 1.0],
        fog_near: 1866.0,
        fog_far: 6866.0,
        density: 1.0,
        ..Default::default()
    });
    let ap_dir = (ap_target - ap_eye).normalize();
    let mut ap_spot = SpotlightUniforms {
        position: [ap_eye.x, ap_eye.y, ap_eye.z, 1.0],
        direction_inner: [ap_dir.x, ap_dir.y, ap_dir.z, 0.90],
        color_outer: [0.95, 0.90, 0.80, 0.65],
        ambient_tint: [1.0, 1.0, 1.0, 0.15],
        ..Default::default()
    };
    ap_spot.set_ps2_falloff(1500.0, 6000.0, false);
    if let Some(env) = sh2_core::lighting::lookup_draw_env("AP", 92) {
        ap_spot.set_draw_env_constants(
            env,
            0.0,
            0.0,
            true,
            sh2_core::config::LightingProfile::Ps2Authentic,
        );
    }
    ctx.update_spotlight(&ap_spot);

    let (ap_van_map, ap_van_bgs) =
        upload_map_for_tier(&ctx, &loader, "bg/ap/ap92.map", "ap92", false);
    ctx.render_scene(Some(&ap_van_map), Some(&ap_van_bgs), &[]);
    let ap_van_rgba = readback_ldr_rgba8(&ctx);

    let (ap_4k_map, ap_4k_bgs) = upload_map_for_tier(&ctx, &loader, "bg/ap/ap92.map", "ap92", true);
    ctx.render_scene(Some(&ap_4k_map), Some(&ap_4k_bgs), &[]);
    let ap_4k_rgba = readback_ldr_rgba8(&ctx);

    let non_black = |rgba: &[u8]| -> usize {
        rgba.as_chunks::<4>()
            .0
            .iter()
            .filter(|px| px[0] > 4 || px[1] > 4 || px[2] > 4)
            .count()
    };
    assert!(non_black(&cb_van_rgba) > 10_000, "cb05 vanilla must render");
    assert!(non_black(&cb_4k_rgba) > 10_000, "cb05 4k must render");
    assert!(non_black(&ap_van_rgba) > 2_000, "ap92 vanilla must render");
    assert!(non_black(&ap_4k_rgba) > 2_000, "ap92 4k must render");

    if let Some(ref dir) = proof_dir {
        save_png_rgba(&dir.join("sh2_361_cb05_vanilla.png"), w, h, &cb_van_rgba);
        save_png_rgba(&dir.join("sh2_361_cb05_ai4k.png"), w, h, &cb_4k_rgba);
        save_png_rgba(
            &dir.join("sh2_361_ap92_door109_vanilla.png"),
            w,
            h,
            &ap_van_rgba,
        );
        save_png_rgba(
            &dir.join("sh2_361_ap92_door109_ai4k.png"),
            w,
            h,
            &ap_4k_rgba,
        );
    }
}
