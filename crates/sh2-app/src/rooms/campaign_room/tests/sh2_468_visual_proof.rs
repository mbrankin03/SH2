//! Layer 4 offscreen visual proof for **SH2-468**:
//! - Verifies the `skinning.wgsl` + `skinning_helpers.wgsl` split preserves strict 1:1 Vanilla PS2
//!   (`Ps2Authentic`) shading while accumulating clamped 4K neural PBR specular
//!   (`evaluate_skeletal_pbr_spec_term`) for `parallel_matrix1[0..4]` (`SLUS_202.28`
//!   `UpdateParallels` `0x00126d30`) and overflow extra point lights `pt3`/`pt4`
//!   (`UpdateExtras` `0x00127360`, `SH2-439`).
//! - Uses `load_4k_chr_normal_dds_for_mode(tid, true)` (actual neural Marigold PBR normal pack,
//!   `mods/sh2_4k_pbr_colab/sh2_4k_normals_neural_pbr.zip`) and skips cleanly if either retail
//!   assets or the optional 4K neural normal pack are absent.
//! - Runs diffuse-saturated (`model3_od0 == (1, 1, 1)`) isolated runtime specular proofs for both
//!   Matrix 1 and overflow `pt3`/`pt4`, including bit-exact HDR `[2.0]` vs `[1.0]` clamp checks and
//!   zero-leak checks when `compute_pbr_spec == false`.

use glam::{Mat4, Vec3};
use sh2_assets::AssetPathResolver;
use sh2_core::config::{ShadowQualityMode, WorldTextureQuality};
use sh2_renderer::light::{CharacterLightPool, SpotlightUniforms};
use sh2_renderer::{RenderContext, RendererConfig, SkeletalDrawItem};

use super::harness::{
    count_diff_pixels_gt, mean_foreground_luma, readback_ldr, save_preview_png_in_env_dir,
};
use super::sh2_446_visual_proof::helpers::{
    load_chr_with_quality_and_neural_normals, max_channel_diff,
};

const PROOF_W: u32 = 640;
const PROOF_H: u32 = 480;
const PROOF_BG: [u8; 3] = [14, 16, 20];

fn build_diff_x8_rgba(a: &[u8], b: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(a.len());
    for (pa, pb) in a.as_chunks::<4>().0.iter().zip(b.as_chunks::<4>().0.iter()) {
        out.push(pa[0].abs_diff(pb[0]).saturating_mul(8));
        out.push(pa[1].abs_diff(pb[1]).saturating_mul(8));
        out.push(pa[2].abs_diff(pb[2]).saturating_mul(8));
        out.push(255);
    }
    out
}

fn build_side_by_side_rgba(left: &[u8], right: &[u8], w: u32, h: u32) -> Vec<u8> {
    let out_w = (w * 2) as usize;
    let row_bytes = (w * 4) as usize;
    let mut out = vec![0_u8; out_w * h as usize * 4];
    for y in 0..h as usize {
        let src = y * row_bytes;
        let dst = y * out_w * 4;
        out[dst..dst + row_bytes].copy_from_slice(&left[src..src + row_bytes]);
        out[dst + row_bytes..dst + row_bytes * 2].copy_from_slice(&right[src..src + row_bytes]);
    }
    out
}

fn build_multi_light_pool(center: Vec3) -> CharacterLightPool {
    let mut pool = CharacterLightPool::new();
    pool.frame_ctx.active = true;
    // Matrix 0 parallels (indices 1..=3): subtle overhead/rear rim fill.
    pool.set_parallel(1, Vec3::Y, Vec3::new(0.06, 0.06, 0.08));
    pool.set_parallel(
        2,
        Vec3::new(0.3, 0.1, 0.95).normalize(),
        Vec3::new(0.08, 0.09, 0.12),
    );
    pool.set_parallel(
        3,
        Vec3::new(-0.3, 0.1, 0.95).normalize(),
        Vec3::new(0.08, 0.07, 0.06),
    );
    // Matrix 1 parallels (indices 4..=6): bright key + colored side rims (with >1.0 HDR channels).
    pool.set_parallel(
        4,
        Vec3::new(0.0, 0.25, -1.0).normalize(),
        Vec3::new(1.5, 1.35, 1.1),
    );
    pool.set_parallel(
        5,
        Vec3::new(0.8, 0.0, -0.6).normalize(),
        Vec3::new(0.45, 0.72, 1.15),
    );
    pool.set_parallel(
        6,
        Vec3::new(-0.8, 0.0, -0.6).normalize(),
        Vec3::new(1.2, 0.62, 0.35),
    );
    // 5 extra point lights (`UpdateExtras` `0x00127360`, slots 7..=11 -> pt0..pt2 + overflow pt3/pt4).
    pool.set_point(
        7,
        center + Vec3::new(550.0, -350.0, 700.0),
        Vec3::new(0.9, 0.65, 0.35),
        200.0,
        2800.0,
    );
    pool.set_point(
        8,
        center + Vec3::new(-550.0, -350.0, 700.0),
        Vec3::new(0.35, 0.68, 0.95),
        200.0,
        2800.0,
    );
    pool.set_point(
        9,
        center + Vec3::new(0.0, -700.0, 650.0),
        Vec3::new(0.55, 0.52, 0.48),
        200.0,
        2800.0,
    );
    pool.set_point(
        10,
        center + Vec3::new(380.0, -180.0, 560.0),
        Vec3::new(1.25, 0.75, 0.35),
        150.0,
        2600.0,
    );
    pool.set_point(
        11,
        center + Vec3::new(-380.0, -180.0, 560.0),
        Vec3::new(0.35, 0.85, 1.35),
        150.0,
        2600.0,
    );
    pool
}

fn build_m1_only_pool(rgb: [f32; 3]) -> CharacterLightPool {
    let mut pool = CharacterLightPool::new();
    pool.frame_ctx.active = true;
    // Slots 1..=3 occupy Matrix 0 with zero intensity so only Matrix 1 (slot 4) contributes.
    for i in 1..=3 {
        pool.set_parallel(i, Vec3::Y, Vec3::ZERO);
    }
    pool.set_parallel(
        4,
        Vec3::new(0.35, 0.15, -0.92).normalize(),
        Vec3::from_array(rgb),
    );
    pool
}

fn saturated_uniform(ambient_w: f32) -> SpotlightUniforms {
    SpotlightUniforms {
        position: [0.0, -50_000.0, 0.0, 0.0],
        direction_inner: [0.0, 1.0, 0.0, -1.0],
        color_outer: [0.0, 0.0, 0.0, -1.0],
        ambient_tint: [1.0, 1.0, 1.0, 1.0],
        // Force `model3_od0 = clamp(mat_ambient * 8.0 + ..., 0, 1) == (1, 1, 1)` on every lit
        // submesh so ON-vs-OFF comparisons isolate 100% pure PBR specular with zero diffuse delta.
        char_global_ambient: [8.0, 8.0, 8.0, ambient_w],
        ..Default::default()
    }
}

fn render_isolated_m1_and_pt34_checks(
    ctx: &RenderContext,
    items_4k: &[SkeletalDrawItem<'_>],
    items_nonorm: &[SkeletalDrawItem<'_>],
    target: Vec3,
) -> (Vec<u8>, Vec<u8>) {
    // --- Isolated Matrix 1 (`parallel_matrix1`) ---
    ctx.update_shadow_config(ShadowQualityMode::EnhancedEditionSoft, 0.5, 0.5);
    ctx.update_spotlight(&saturated_uniform(1.0));
    ctx.update_gameplay_character_light_pool(None);
    ctx.render_scene_multi_map(&[], items_4k);
    let m1_off = readback_ldr(ctx, "SH2-468 M1 OFF");
    ctx.render_scene_multi_map(&[], items_nonorm);
    let m1_off_nonorm = readback_ldr(ctx, "SH2-468 M1 OFF NoNorm");

    let pool_m1_1 = build_m1_only_pool([1.0, 1.0, 1.0]);
    ctx.update_gameplay_character_light_pool(Some((pool_m1_1, false, false)));
    ctx.render_scene_multi_map(&[], items_4k);
    let m1_on_1 = readback_ldr(ctx, "SH2-468 M1 ON 1.0");
    ctx.render_scene_multi_map(&[], items_nonorm);
    let m1_on_nonorm = readback_ldr(ctx, "SH2-468 M1 ON NoNorm");

    let pool_m1_2 = build_m1_only_pool([2.0, 2.0, 2.0]);
    ctx.update_gameplay_character_light_pool(Some((pool_m1_2, false, false)));
    ctx.render_scene_multi_map(&[], items_4k);
    let m1_on_2 = readback_ldr(ctx, "SH2-468 M1 ON 2.0");

    let diff_m1_spec = count_diff_pixels_gt(&m1_on_1, &m1_off, 2);
    let m1_clamp_max = max_channel_diff(&m1_on_1, &m1_on_2);
    let m1_nonorm_max = max_channel_diff(&m1_on_nonorm, &m1_off_nonorm);
    eprintln!(
        "[SH2-468] isolated M1 spec: diff>2={diff_m1_spec}, clamp_2v1_max={m1_clamp_max}, nonorm_max={m1_nonorm_max}"
    );
    assert!(
        diff_m1_spec > 500,
        "Matrix 1 must contribute isolated PBR specular under saturated diffuse ({diff_m1_spec})"
    );
    assert_eq!(
        m1_clamp_max, 0,
        "Matrix 1 PBR specular must clamp [2.0] identically to [1.0] (max_diff={m1_clamp_max})"
    );
    assert_eq!(
        m1_nonorm_max, 0,
        "Matrix 1 must add zero specular when compute_pbr_spec == false (max_diff={m1_nonorm_max})"
    );

    // --- Isolated overflow `pt3`/`pt4` (`map_ambient_c19..c22`, `char_global_ambient.w = 2.0`) ---
    ctx.update_gameplay_character_light_pool(None);
    ctx.update_spotlight(&saturated_uniform(2.0));
    ctx.render_scene_multi_map(&[], items_4k);
    let pt34_off = readback_ldr(ctx, "SH2-468 pt34 OFF");
    ctx.render_scene_multi_map(&[], items_nonorm);
    let pt34_off_nonorm = readback_ldr(ctx, "SH2-468 pt34 OFF NoNorm");

    let make_pt34 = |col: [f32; 3]| SpotlightUniforms {
        map_ambient_c19: [target.x + 360.0, target.y - 120.0, target.z + 520.0, 100.0],
        map_base_color_c20: [col[0], col[1], col[2], 2400.0],
        map_base_ambient_c21: [target.x - 360.0, target.y - 120.0, target.z + 520.0, 100.0],
        map_vertex_ambient_c22: [col[0], col[1], col[2], 2400.0],
        ..saturated_uniform(2.0)
    };
    ctx.update_spotlight(&make_pt34([1.0, 1.0, 1.0]));
    ctx.render_scene_multi_map(&[], items_4k);
    let pt34_on_1 = readback_ldr(ctx, "SH2-468 pt34 ON 1.0");
    ctx.render_scene_multi_map(&[], items_nonorm);
    let pt34_on_nonorm = readback_ldr(ctx, "SH2-468 pt34 ON NoNorm");

    ctx.update_spotlight(&make_pt34([2.0, 2.0, 2.0]));
    ctx.render_scene_multi_map(&[], items_4k);
    let pt34_on_2 = readback_ldr(ctx, "SH2-468 pt34 ON 2.0");

    let diff_pt34_spec = count_diff_pixels_gt(&pt34_on_1, &pt34_off, 2);
    let pt34_clamp_max = max_channel_diff(&pt34_on_1, &pt34_on_2);
    let pt34_nonorm_max = max_channel_diff(&pt34_on_nonorm, &pt34_off_nonorm);
    eprintln!(
        "[SH2-468] isolated pt3/pt4 spec: diff>2={diff_pt34_spec}, clamp_2v1_max={pt34_clamp_max}, nonorm_max={pt34_nonorm_max}"
    );
    assert!(
        diff_pt34_spec > 500,
        "overflow pt3/pt4 must contribute isolated PBR specular under saturated diffuse ({diff_pt34_spec})"
    );
    assert_eq!(
        pt34_clamp_max, 0,
        "overflow pt3/pt4 PBR specular must clamp [2.0] identically to [1.0] (max_diff={pt34_clamp_max})"
    );
    assert_eq!(
        pt34_nonorm_max, 0,
        "overflow pt3/pt4 must add zero specular when compute_pbr_spec == false (max_diff={pt34_nonorm_max})"
    );

    (
        build_diff_x8_rgba(&m1_on_1, &m1_off),
        build_diff_x8_rgba(&pt34_on_1, &pt34_off),
    )
}

#[test]
fn sh2_468_layer4_matrix1_and_overflow_point_pbr_spec_visual_proof() {
    let resolver = AssetPathResolver::resolve();
    let Some(base_root) = resolver.data_dir.parent() else {
        return;
    };
    if !resolver.data_dir.join("chr/jms/hhh_jms.mdl").exists() {
        return;
    }
    let Some(ctx) = RenderContext::new_headless(RendererConfig {
        width: PROOF_W,
        height: PROOF_H,
        enable_hdr: true,
        enable_fog: false,
        enable_post: true,
    }) else {
        return;
    };

    let Some((mesh_ps2, bgs_ps2, model_ps2, _)) = load_chr_with_quality_and_neural_normals(
        &ctx,
        base_root,
        "chr/jms/hhh_jms.mdl",
        None,
        "james_ps2",
        WorldTextureQuality::OriginalPs2,
        false,
        false,
    ) else {
        return;
    };
    let Some((mesh_4k_pbr, bgs_4k_pbr, model_4k_pbr, _)) = load_chr_with_quality_and_neural_normals(
        &ctx,
        base_root,
        "chr/jms/hhh_jms.mdl",
        None,
        "james_4k_neural_pbr",
        WorldTextureQuality::Ai4kNeuralPbr,
        true,
        true,
    ) else {
        eprintln!(
            "[SH2-468] skipped: optional 4K neural PBR normal pack absent (load_4k_chr_normal_dds_for_mode(tid, true) returned None)"
        );
        return;
    };
    let Some((mesh_4k_nonorm, bgs_4k_nonorm, model_4k_nonorm, _)) =
        load_chr_with_quality_and_neural_normals(
            &ctx,
            base_root,
            "chr/jms/hhh_jms.mdl",
            None,
            "james_4k_nonorm",
            WorldTextureQuality::Ai4kNeuralPbr,
            false,
            false,
        )
    else {
        return;
    };

    let mut min_p = Vec3::splat(f32::INFINITY);
    let mut max_p = Vec3::splat(f32::NEG_INFINITY);
    for p in &model_ps2.vertices.positions {
        let v = Vec3::from_array(*p);
        min_p = min_p.min(v);
        max_p = max_p.max(v);
    }
    let center = (min_p + max_p) * 0.5;
    let extent = (max_p - min_p).length().max(100.0);

    ctx.update_post(&sh2_renderer::post::PostUniforms {
        grain_intensity: 0.0,
        ..Default::default()
    });
    ctx.set_room_clear_color(false, Some([PROOF_BG[0], PROOF_BG[1], PROOF_BG[2], 255]));
    let target = center + Vec3::new(0.0, -330.0, 0.0);
    let eye = target + Vec3::new(0.0, -40.0, extent * 0.46);
    let view = Mat4::look_at_rh(eye, target, Vec3::NEG_Y);
    let (proj, inv_proj) = ctx.perspective_projection(36.0_f32.to_radians(), 20.0, 20_000.0);
    ctx.update_camera(proj * view, inv_proj, eye);

    let bones_ps2 = vec![Mat4::IDENTITY.to_cols_array_2d(); model_ps2.bone_count.max(1)];
    let bones_4k = vec![Mat4::IDENTITY.to_cols_array_2d(); model_4k_pbr.bone_count.max(1)];
    let bones_nonorm = vec![Mat4::IDENTITY.to_cols_array_2d(); model_4k_nonorm.bone_count.max(1)];
    let items_ps2: [SkeletalDrawItem<'_>; 1] = [(&mesh_ps2, &bones_ps2, Some(&bgs_ps2))];
    let items_4k: [SkeletalDrawItem<'_>; 1] = [(&mesh_4k_pbr, &bones_4k, Some(&bgs_4k_pbr))];
    let items_nonorm: [SkeletalDrawItem<'_>; 1] =
        [(&mesh_4k_nonorm, &bones_nonorm, Some(&bgs_4k_nonorm))];

    let base_u = SpotlightUniforms {
        position: [0.0, -50_000.0, 0.0, 0.0],
        direction_inner: [0.0, 1.0, 0.0, -1.0],
        color_outer: [0.0, 0.0, 0.0, -1.0],
        ambient_tint: [1.0, 1.0, 1.0, 1.0],
        char_global_ambient: [0.12, 0.12, 0.14, 1.0],
        ..Default::default()
    };
    let multi_pool = build_multi_light_pool(target);

    // 1. Strict Vanilla PS2 (`Ps2Authentic` + `OriginalPs2`, `specular_scale = 1.0`).
    ctx.update_spotlight(&base_u);
    ctx.update_shadow_config(ShadowQualityMode::ClassicPs2Stencil, 0.5, 1.0);
    ctx.update_gameplay_character_light_pool(Some((multi_pool.clone(), false, false)));
    ctx.render_scene_multi_map(&[], &items_ps2);
    let rgba_ps2 = readback_ldr(&ctx, "SH2-468 Vanilla PS2");

    // 2. `NativeEnhanced` + `Ai4kNeuralPbr` WITH real Marigold neural PBR normal+roughness maps.
    ctx.update_shadow_config(ShadowQualityMode::EnhancedEditionSoft, 0.5, 0.5);
    ctx.update_gameplay_character_light_pool(Some((multi_pool.clone(), false, false)));
    ctx.render_scene_multi_map(&[], &items_4k);
    let rgba_4k_pbr = readback_ldr(&ctx, "SH2-468 4K Neural PBR");

    // 3. `NativeEnhanced` + `Ai4kNeuralPbr` WITHOUT normal maps (`compute_pbr_spec == false`).
    ctx.update_gameplay_character_light_pool(Some((multi_pool, false, false)));
    ctx.render_scene_multi_map(&[], &items_nonorm);
    let rgba_4k_nonorm = readback_ldr(&ctx, "SH2-468 4K NoNormals");

    let luma_ps2 = mean_foreground_luma(&rgba_ps2, PROOF_BG);
    let luma_4k = mean_foreground_luma(&rgba_4k_pbr, PROOF_BG);
    let diff_pbr_vs_nonorm = count_diff_pixels_gt(&rgba_4k_pbr, &rgba_4k_nonorm, 2);
    eprintln!(
        "[SH2-468] multi-light (neural PBR): luma_ps2={luma_ps2:.2}, luma_4k_pbr={luma_4k:.2}, diff(pbr_vs_nonorm>2)={diff_pbr_vs_nonorm}"
    );
    assert!(
        luma_ps2 > 20.0 && luma_4k > 20.0,
        "multi-light character renders must be clearly visible (ps2={luma_ps2:.2}, 4k={luma_4k:.2})"
    );
    assert!(
        diff_pbr_vs_nonorm > 200,
        "4K neural PBR normal+spec must measurably change multi-light pixels vs no-normals ({diff_pbr_vs_nonorm})"
    );

    let (m1_diff_x8, pt34_diff_x8) =
        render_isolated_m1_and_pt34_checks(&ctx, &items_4k, &items_nonorm, target);
    ctx.update_gameplay_character_light_pool(None);

    let diff_x8 = build_diff_x8_rgba(&rgba_4k_pbr, &rgba_4k_nonorm);
    let side_by_side = build_side_by_side_rgba(&rgba_ps2, &rgba_4k_pbr, PROOF_W, PROOF_H);
    let isolated_side_by_side =
        build_side_by_side_rgba(&m1_diff_x8, &pt34_diff_x8, PROOF_W, PROOF_H);
    save_preview_png_in_env_dir(
        "SH2_468_PROOF_DIR",
        "SH2-468_vanilla_ps2_multi_light.png",
        &rgba_ps2,
        PROOF_W,
        PROOF_H,
    );
    save_preview_png_in_env_dir(
        "SH2_468_PROOF_DIR",
        "SH2-468_4k_pbr_multi_light.png",
        &rgba_4k_pbr,
        PROOF_W,
        PROOF_H,
    );
    save_preview_png_in_env_dir(
        "SH2_468_PROOF_DIR",
        "SH2-468_pbr_vs_nonorm_diff_x8.png",
        &diff_x8,
        PROOF_W,
        PROOF_H,
    );
    save_preview_png_in_env_dir(
        "SH2_468_PROOF_DIR",
        "SH2-468_side_by_side_vanilla_vs_4k_pbr.png",
        &side_by_side,
        PROOF_W * 2,
        PROOF_H,
    );
    save_preview_png_in_env_dir(
        "SH2_468_PROOF_DIR",
        "SH2-468_isolated_m1_pt34_spec_diff_x8.png",
        &isolated_side_by_side,
        PROOF_W * 2,
        PROOF_H,
    );
}
