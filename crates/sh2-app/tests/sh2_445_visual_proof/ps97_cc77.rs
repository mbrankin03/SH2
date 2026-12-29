//! `SH2-445` visual proofs for:
//! - `ps97` (`note_20261229_131147`): Abstract Daddy (`chr/pap/pap.mdl`/`pap.kg1`) behind James's
//!   flashlight plane, comparing strict `Ps2Authentic` (`flag == 999` bypass) vs `NativeEnhanced`
//!   behind-hemisphere culling.
//! - `ps97` (`note_20261229_131228`): 4-frame flashlight toggle opacity fade-in strip (`t = 0.00,
//!   0.25, 0.50, 1.00 s`) driven by `sh2pc.exe` `FUN_004456d0` `shadow_scale_factor`.
//! - `cc77` (`note_20261229_132103`): Drop shadow orthogonal `t >= 0` clamp, `16 mm` PC bias
//!   (`sh2pc.exe` `FUN_005a7560:2193`), and `EnhancedEditionSoft` softening
//!   (`DEFAULT_DROP_ENV.blur_or_mode != 0`), preserving `D3DRS_FOGENABLE = 0` shadow-after-fog
//!   parity (`sh2pc.exe` `FUN_00445380` `0x00445380`, `sh2pc_00440000.c:2441`, `SLUS_202.28`
//!   `0x001a0500`, `SH2-442`).

use glam::{Mat4, Vec3};
use sh2_assets::AssetPathResolver;
use sh2_core::config::ShadowQualityMode;
use sh2_renderer::fog::FogUniforms;
use sh2_renderer::post::PostUniforms;
use sh2_renderer::shadow::{
    build_character_shadow_volumes_with_options, sh2shd_drop_shadow_light_dir,
    CharacterShadowBuildInput, DropShadowBuildOptions, ShadowCompositeMode, ShadowOffWork,
    ShadowVolumeScratch, DEFAULT_DROP_ENV, DROP_SHADOW_FLOOR_BIAS_MM, PC_DROP_SHADOW_FLOOR_BIAS_MM,
};
use sh2_renderer::{perspective_rh_reverse_z, RenderContext, RendererConfig};

use crate::harness::{
    build_map_gpu, load_rig, proof_out_dir, readback_ldr, room_fill_spotlight, save_png,
    skin_and_world_bones, stitch_h,
};

fn setup_cam(ctx: &RenderContext, eye: Vec3, target: Vec3, w: u32, h: u32, fov_deg: f32) {
    let view = Mat4::look_at_rh(eye, target, Vec3::NEG_Y);
    let proj = perspective_rh_reverse_z(fov_deg.to_radians(), w as f32 / h as f32, 20.0, 40_000.0);
    ctx.update_camera_with_mode(proj * view, proj.inverse(), eye, 0.0);
    ctx.update_post(&PostUniforms {
        grain_intensity: 0.0,
        motion_blur_strength: 0.0,
        flags: 0,
        ..Default::default()
    });
}

#[test]
fn sh2_445_ps97_abstract_daddy_and_cc77_grounded_drop_shadow_proof() {
    let resolver = AssetPathResolver::resolve();
    if !resolver.data_dir.join("bg/ps/ps97.map").exists()
        || !resolver.data_dir.join("bg/cc/cc77.map").exists()
    {
        return;
    }
    let (w, h) = (960u32, 540u32);
    let Some(ctx) = RenderContext::new_headless(RendererConfig {
        width: w,
        height: h,
        enable_hdr: true,
        enable_fog: true,
        enable_post: true,
    }) else {
        return;
    };
    ctx.set_shadow_composite_mode(ShadowCompositeMode::Multiplicative);
    ctx.set_soft_shadow_blur_enabled(true);

    // === PS97 (`note_20261229_131147`): Abstract Daddy behind James's flashlight plane ===
    let (ps97_map, ps97_bgs) = build_map_gpu(&ctx, &resolver.data_dir, "bg/ps/ps97.map", "ps97");
    let jms = load_rig(
        &ctx,
        &resolver,
        "chr/jms/hll_jms.mdl",
        "chr/jms/jms_basic1.anm",
        Some("chr/jms/hhh_jms.kg1"),
    );
    let pap = load_rig(
        &ctx,
        &resolver,
        "chr/pap/pap.mdl",
        "chr/pap/pap.anm",
        Some("chr/pap/pap.kg1"),
    );
    let plr = Vec3::new(19_676.5, -5.0, 61_139.1);
    let yaw = (-22.9_f32).to_radians();
    // Place Abstract Daddy behind James's -22.9 deg forward (+sin, +cos) ray.
    let pap_pos = Vec3::new(19_120.0, 0.0, 59_850.0);
    let eye = Vec3::new(20_702.4, -1584.0, 61_294.3);
    let light_dir = Vec3::new(yaw.sin(), 0.25, yaw.cos()).normalize();
    let light_pos = plr + Vec3::new(0.0, -1000.0, 0.0);
    let (j_skin, _) = skin_and_world_bones(&jms, 5, plr, yaw);
    let (p_skin, p_bones) = skin_and_world_bones(&pap, 0, pap_pos, 0.5);
    ctx.set_room_clear_color(true, Some([0, 0, 0, 0x7c]));
    ctx.update_fog(&FogUniforms::default());
    setup_cam(&ctx, eye, Vec3::new(19_450.0, -500.0, 60_500.0), w, h, 48.0);
    ctx.update_spotlight(&room_fill_spotlight(
        light_pos,
        light_dir,
        [1.2, 1.1, 0.95, 0.6],
        [0.85, 0.72, 0.62],
        0.52,
    ));

    let mut shadow_off = ShadowOffWork::default();
    let mut scratch = ShadowVolumeScratch::default();
    let mut pap_ps2 = Vec::new();
    let mut pap_enh = Vec::new();
    let mut dummy = Vec::new();
    let _ = build_character_shadow_volumes_with_options(
        &CharacterShadowBuildInput {
            kg: pap.kg1.as_ref().expect("pap.kg1"),
            bone_matrices: &p_bones,
            chara_id: 0x208,
            sub_id: 0,
            stage_id: 0xb,
            room_id: 0x61,
            caller_shadow_type: 0,
            drama_demo_number: 0,
            event_progress: 0,
            jms_spot_on: true,
            chara_pos_mm: pap_pos,
            ground_y_mm: 0.0,
            view_pos_mm: eye,
            light_pos_mm: light_pos,
            parallel_light_dir: None,
            drop_light_dir: sh2shd_drop_shadow_light_dir(0),
            drop_floor_bias_mm: DROP_SHADOW_FLOOR_BIAS_MM,
        },
        None,
        DropShadowBuildOptions {
            spot_light_dir: light_dir,
            cull_behind_hemisphere_when_forced: false,
            ..Default::default()
        },
        &mut shadow_off,
        &mut scratch,
        &mut pap_ps2,
        &mut dummy,
    );
    dummy.clear();
    let _ = build_character_shadow_volumes_with_options(
        &CharacterShadowBuildInput {
            kg: pap.kg1.as_ref().expect("pap.kg1"),
            bone_matrices: &p_bones,
            chara_id: 0x208,
            sub_id: 0,
            stage_id: 0xb,
            room_id: 0x61,
            caller_shadow_type: 0,
            drama_demo_number: 0,
            event_progress: 0,
            jms_spot_on: true,
            chara_pos_mm: pap_pos,
            ground_y_mm: 0.0,
            view_pos_mm: eye,
            light_pos_mm: light_pos,
            parallel_light_dir: None,
            drop_light_dir: sh2shd_drop_shadow_light_dir(0),
            drop_floor_bias_mm: PC_DROP_SHADOW_FLOOR_BIAS_MM,
        },
        None,
        DropShadowBuildOptions {
            spot_light_dir: light_dir,
            cull_behind_hemisphere_when_forced: true,
            ..Default::default()
        },
        &mut shadow_off,
        &mut scratch,
        &mut pap_enh,
        &mut dummy,
    );
    println!(
        "[SH2-445 ps97] pap stencil verts: Ps2Authentic={} vs NativeEnhanced={}",
        pap_ps2.len(),
        pap_enh.len()
    );
    assert!(
        pap_enh.len() < pap_ps2.len(),
        "NativeEnhanced must cull Abstract Daddy behind James's flashlight plane"
    );

    let ps97_draws = [
        (&jms.gpu, j_skin.as_slice(), Some(jms.bgs.as_slice())),
        (&pap.gpu, p_skin.as_slice(), Some(pap.bgs.as_slice())),
    ];
    ctx.update_shadow_config(ShadowQualityMode::ClassicPs2Stencil, 0.78, 1.0);
    ctx.set_shadow_blur_opacity(0.78);
    ctx.update_shadow_volumes(&pap_ps2, &[], 0.78);
    ctx.render_scene(Some(&ps97_map), Some(&ps97_bgs), &ps97_draws);
    let p97_ps2 = readback_ldr(&ctx);

    ctx.update_shadow_config(ShadowQualityMode::EnhancedEditionSoft, 0.78, 0.5);
    ctx.set_shadow_blur_opacity(0.78);
    ctx.update_shadow_volumes(&pap_enh, &[], 0.78);
    ctx.render_scene(Some(&ps97_map), Some(&ps97_bgs), &ps97_draws);
    let p97_enh = readback_ldr(&ctx);

    // 4-frame flashlight toggle opacity fade-in strip (`note_20261229_131228`, `FUN_004456d0`)
    let mut fade_panels = Vec::new();
    for scale in [0.0_f32, 0.25, 0.5, 1.0] {
        let op = 0.78 * scale;
        ctx.update_shadow_config(ShadowQualityMode::EnhancedEditionSoft, op, 0.5);
        ctx.set_shadow_blur_opacity(op);
        ctx.update_shadow_volumes(&pap_ps2, &[], op);
        ctx.render_scene(Some(&ps97_map), Some(&ps97_bgs), &ps97_draws);
        fade_panels.push(readback_ldr(&ctx));
    }

    if let Some(ref d) = proof_out_dir() {
        save_png(d, "sh2_445_ps97_vanilla_ps2.png", w, h, &p97_ps2);
        save_png(d, "sh2_445_ps97_native_enhanced.png", w, h, &p97_enh);
        save_png(
            d,
            "sh2_445_ps97_compare.png",
            w * 2,
            h,
            &stitch_h(w, h, &[&p97_ps2, &p97_enh]),
        );
        let refs: Vec<&[u8]> = fade_panels.iter().map(Vec::as_slice).collect();
        save_png(
            d,
            "sh2_445_ps97_fade_strip.png",
            w * 4,
            h,
            &stitch_h(w, h, &refs),
        );
    }

    // === CC77 (`note_20261229_132103`): grounded drop shadow (`D3DRS_FOGENABLE = 0` parity) ===
    let (cc77_map, cc77_bgs) = build_map_gpu(&ctx, &resolver.data_dir, "bg/cc/cc77.map", "cc77");
    let c_plr = Vec3::new(79_077.6, 0.0, -59_547.2);
    let c_yaw = (-78.3_f32).to_radians();
    // Move inside the tunnel mouth so the right concrete archway wall does not clip the frame.
    let c_eye = Vec3::new(77_420.0, -1420.0, -59_520.0);
    let (c_skin, c_bones) = skin_and_world_bones(&jms, 4, c_plr, c_yaw);
    ctx.set_room_clear_color(false, Some([0x7d, 0x7d, 0x7d, 0x40]));
    ctx.set_shadow_composite_mode(ShadowCompositeMode::Subtractive);
    ctx.set_drop_shadow_blur_enabled(DEFAULT_DROP_ENV.blur_or_mode != 0);
    ctx.update_fog(&FogUniforms {
        fog_color: [0.49, 0.49, 0.49, 1.0],
        fog_near: 1675.0,
        fog_far: 5525.0,
        density: 1.0,
        curve_type: 0,
        depth_fog_params: [0.0, 0.0, 0.08, 0.92],
        ..Default::default()
    });
    setup_cam(&ctx, c_eye, c_plr + Vec3::new(0.0, -580.0, 0.0), w, h, 48.0);
    ctx.update_spotlight(&room_fill_spotlight(
        c_eye,
        Vec3::new(1.0, 0.2, 0.0).normalize(),
        [0.9, 0.9, 0.9, -1.0],
        [0.6, 0.6, 0.6],
        0.65,
    ));

    let mut drop_ps2 = Vec::new();
    let mut drop_enh = Vec::new();
    let mut st_dummy = Vec::new();
    let _ = build_character_shadow_volumes_with_options(
        &CharacterShadowBuildInput {
            kg: jms.kg1.as_ref().expect("hhh_jms.kg1"),
            bone_matrices: &c_bones,
            chara_id: 0x100,
            sub_id: 0,
            stage_id: 3,
            room_id: 77,
            caller_shadow_type: 9,
            drama_demo_number: 0,
            event_progress: 0,
            jms_spot_on: false,
            chara_pos_mm: c_plr,
            ground_y_mm: 0.0,
            view_pos_mm: c_eye,
            light_pos_mm: Vec3::ZERO,
            parallel_light_dir: None,
            drop_light_dir: sh2shd_drop_shadow_light_dir(0),
            drop_floor_bias_mm: DROP_SHADOW_FLOOR_BIAS_MM,
        },
        None,
        DropShadowBuildOptions {
            drop_env: Some(DEFAULT_DROP_ENV),
            is_dark_room: false,
            ..Default::default()
        },
        &mut shadow_off,
        &mut scratch,
        &mut st_dummy,
        &mut drop_ps2,
    );
    st_dummy.clear();
    let _ = build_character_shadow_volumes_with_options(
        &CharacterShadowBuildInput {
            kg: jms.kg1.as_ref().expect("hhh_jms.kg1"),
            bone_matrices: &c_bones,
            chara_id: 0x100,
            sub_id: 0,
            stage_id: 3,
            room_id: 77,
            caller_shadow_type: 9,
            drama_demo_number: 0,
            event_progress: 0,
            jms_spot_on: false,
            chara_pos_mm: c_plr,
            ground_y_mm: 0.0,
            view_pos_mm: c_eye,
            light_pos_mm: Vec3::ZERO,
            parallel_light_dir: None,
            drop_light_dir: sh2shd_drop_shadow_light_dir(0),
            drop_floor_bias_mm: PC_DROP_SHADOW_FLOOR_BIAS_MM,
        },
        None,
        DropShadowBuildOptions {
            drop_env: Some(DEFAULT_DROP_ENV),
            is_dark_room: false,
            ..Default::default()
        },
        &mut shadow_off,
        &mut scratch,
        &mut st_dummy,
        &mut drop_enh,
    );
    let c_draws = [(&jms.gpu, c_skin.as_slice(), Some(jms.bgs.as_slice()))];
    ctx.update_shadow_config(ShadowQualityMode::ClassicPs2Stencil, 1.0, 1.0);
    ctx.update_shadow_volumes(&[], &drop_ps2, 1.0);
    ctx.render_scene(Some(&cc77_map), Some(&cc77_bgs), &c_draws);
    let cc_ps2 = readback_ldr(&ctx);
    ctx.update_shadow_config(ShadowQualityMode::EnhancedEditionSoft, 1.0, 0.5);
    ctx.update_shadow_volumes(&[], &drop_enh, 1.0);
    ctx.render_scene(Some(&cc77_map), Some(&cc77_bgs), &c_draws);
    let cc_enh = readback_ldr(&ctx);
    let cc_diff_px: usize = cc_ps2
        .as_chunks::<4>()
        .0
        .iter()
        .zip(cc_enh.as_chunks::<4>().0.iter())
        .filter(|(a, b)| {
            a[0].abs_diff(b[0]) > 2 || a[1].abs_diff(b[1]) > 2 || a[2].abs_diff(b[2]) > 2
        })
        .count();
    println!(
        "[SH2-445 cc77] drop verts ps2={} enh={}, diff_px={cc_diff_px}",
        drop_ps2.len(),
        drop_enh.len()
    );
    if let Some(ref d) = proof_out_dir() {
        save_png(d, "sh2_445_cc77_vanilla_ps2.png", w, h, &cc_ps2);
        save_png(d, "sh2_445_cc77_enhanced_soft.png", w, h, &cc_enh);
        save_png(
            d,
            "sh2_445_cc77_compare.png",
            w * 2,
            h,
            &stitch_h(w, h, &[&cc_ps2, &cc_enh]),
        );
    }

    // Verify drop-shadow opacity parity between `ClassicPs2Stencil` (`drop_composite.wgsl`) and
    // `EnhancedEditionSoft` (`fs_composite_bilateral_drop`) when `darken.color_opacity.a < 1.0`
    // while stencil `u_blur.params.z` is intentionally set to a different value (`1.0`).
    // Measure the solid catwalk floor directly beneath James (away from `depth == 0` clear void).
    let floor_patch_luma = |rgba: &[u8]| -> f32 {
        let mut sum = 0.0_f64;
        let mut n = 0_u64;
        for y in (h * 68 / 100)..(h * 78 / 100) {
            for x in (w * 42 / 100)..(w * 56 / 100) {
                let idx = ((y * w + x) * 4) as usize;
                sum += 0.2126 * f64::from(rgba[idx])
                    + 0.7152 * f64::from(rgba[idx + 1])
                    + 0.0722 * f64::from(rgba[idx + 2]);
                n += 1;
            }
        }
        (sum / n.max(1) as f64) as f32
    };
    let floor_y = 0.0_f32;
    let half = 2_400.0_f32;
    let make_v = |x: f32, z: f32| sh2_renderer::shadow::ShadowVolumeVertex {
        position: [c_plr.x + x, floor_y - 40.0, c_plr.z + z],
        alpha: 1.0,
    };
    let quad = [
        make_v(-half, -half),
        make_v(half, -half),
        make_v(half, half),
        make_v(-half, -half),
        make_v(half, half),
        make_v(-half, half),
        make_v(-half, -half),
        make_v(half, half),
        make_v(half, -half),
        make_v(-half, -half),
        make_v(-half, half),
        make_v(half, half),
    ];
    ctx.set_shadow_blur_opacity(1.0);
    ctx.update_shadow_config(ShadowQualityMode::ClassicPs2Stencil, 0.35, 1.0);
    ctx.update_shadow_volumes(&[], &quad, 0.35);
    ctx.render_scene(Some(&cc77_map), Some(&cc77_bgs), &[]);
    let ps2_035 = floor_patch_luma(&readback_ldr(&ctx));
    ctx.update_shadow_volumes(&[], &quad, 1.0);
    ctx.render_scene(Some(&cc77_map), Some(&cc77_bgs), &[]);
    let ps2_100 = floor_patch_luma(&readback_ldr(&ctx));
    ctx.update_shadow_config(ShadowQualityMode::EnhancedEditionSoft, 0.35, 0.5);
    ctx.set_shadow_blur_opacity(1.0);
    ctx.update_shadow_volumes(&[], &quad, 0.35);
    ctx.render_scene(Some(&cc77_map), Some(&cc77_bgs), &[]);
    let enh_035 = floor_patch_luma(&readback_ldr(&ctx));
    ctx.update_shadow_volumes(&[], &quad, 1.0);
    ctx.render_scene(Some(&cc77_map), Some(&cc77_bgs), &[]);
    let enh_100 = floor_patch_luma(&readback_ldr(&ctx));
    println!(
        "[SH2-445 drop opacity floor] ps2@0.35={ps2_035:.2} ps2@1.00={ps2_100:.2} enh@0.35={enh_035:.2} enh@1.00={enh_100:.2}"
    );
    assert!(
        (ps2_035 - enh_035).abs() < 2.5 && enh_035 > enh_100 + 8.0 && ps2_035 > ps2_100 + 8.0,
        "EnhancedEditionSoft drop shadow must honor darken.color_opacity.a < 1.0 identically to ClassicPs2Stencil (ps2@0.35={ps2_035:.2}, ps2@1.00={ps2_100:.2}, enh@0.35={enh_035:.2}, enh@1.00={enh_100:.2})"
    );
}
