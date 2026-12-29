//! `SH2-415` retail `hhh_jms.mdl` hair seam (Vanilla & Enhanced) and cross-character
//! `normal_weld.rs` verification + visual proof renders (`ru25` `#39`).

use glam::Vec3;
use sh2_assets::formats::anm::{
    compute_bind_locals, compute_skin_matrices_with_inv_into, evaluate_pose_into,
    interpolate_frames_into, parse_anm,
};
use sh2_assets::formats::cls::parse_cls;
use sh2_assets::formats::demo::parse_demo_dds;
use sh2_assets::formats::mdls::parse_mdl;
use sh2_assets::AssetPathResolver;
use sh2_core::config::WorldTextureQuality;
use sh2_renderer::light::SpotlightUniforms;
use sh2_renderer::skeletal::{
    compute_welded_opaque_normals, SEAM_WELD_MAX_POS_DIST_SQ_MM2, SEAM_WELD_MIN_NORMAL_DOT,
};

/// Local same-UV epsilon (`(0.001)^2`) for `SH2-415` regression assertions on non-UV-split pairs.
const TEST_SAME_UV_EPS_SQ: f32 = 1e-6;
use sh2_renderer::{
    GpuSkeletalMesh, RenderContext, RendererConfig, SkeletalDrawItem, SkeletalVertex,
};

use super::{build_model_texture_bgs, proof_out_dir, readback_ldr_rgba, save_png};

fn dot3(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn norm3(v: [f32; 3]) -> [f32; 3] {
    let l = dot3(v, v).sqrt();
    if l > 1e-6 {
        [v[0] / l, v[1] / l, v[2] / l]
    } else {
        v
    }
}

fn d3_sq(a: [f32; 3], b: [f32; 3]) -> f32 {
    (a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)
}

fn d2_sq(a: [f32; 2], b: [f32; 2]) -> f32 {
    (a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2)
}

fn count_welded_pairs(
    model: &sh2_assets::formats::mdls::ModelFile,
    welded: &[[f32; 3]],
) -> (usize, usize) {
    let mut is_opaque = vec![false; model.vertices.positions.len()];
    for (pi, pr) in model.primitives.iter().enumerate() {
        if pr.is_transparent {
            continue;
        }
        for tri in model.primitive_triangles(pi) {
            for vi in tri {
                if let Some(slot) = is_opaque.get_mut(vi as usize) {
                    *slot = true;
                }
            }
        }
    }
    let mut pairs = 0usize;
    for i in 0..model.vertices.positions.len() {
        if !is_opaque[i] {
            continue;
        }
        for j in (i + 1)..model.vertices.positions.len() {
            if !is_opaque[j]
                || model.vertices.bone_indices[i][0] != model.vertices.bone_indices[j][0]
            {
                continue;
            }
            if d3_sq(model.vertices.positions[i], model.vertices.positions[j])
                <= SEAM_WELD_MAX_POS_DIST_SQ_MM2
                && d2_sq(model.vertices.uvs[i], model.vertices.uvs[j]) <= TEST_SAME_UV_EPS_SQ
                && dot3(
                    norm3(model.vertices.normals[i]),
                    norm3(model.vertices.normals[j]),
                ) >= SEAM_WELD_MIN_NORMAL_DOT
            {
                pairs += 1;
            }
        }
    }
    let changed_verts = model
        .vertices
        .normals
        .iter()
        .zip(welded.iter())
        .filter(|(a, b)| d3_sq(**a, **b) > 1e-10)
        .count();
    (pairs, changed_verts)
}

#[test]
fn sh2_415_retail_normal_weld_welds_hhh_jms_and_preserves_red_helmet_and_tprim() {
    let resolver = AssetPathResolver::resolve();
    let jms_path = resolver.data_dir.join("chr/jms/hhh_jms.mdl");
    let red_path = resolver.data_dir.join("chr/red/red.mdl");
    if !jms_path.exists() || !red_path.exists() {
        return;
    }

    let jms = parse_mdl(&std::fs::read(&jms_path).expect("read hhh_jms.mdl")).expect("parse");
    let welded = compute_welded_opaque_normals(&jms);

    // 1. Every transparent `tprim` vertex must remain bit-exact unchanged across hero models.
    for (label, rel) in [
        ("hhh_jms.mdl", "chr/jms/hhh_jms.mdl"),
        ("hll_jms.mdl", "chr/jms/hll_jms.mdl"),
        ("lll_mar.mdl", "chr/mar/lll_mar.mdl"),
        ("hhh_mar.mdl", "chr/mar/hhh_mar.mdl"),
    ] {
        let p = resolver.data_dir.join(rel);
        if !p.exists() {
            continue;
        }
        let m = parse_mdl(&std::fs::read(&p).expect("read mdl")).expect("parse");
        let w = compute_welded_opaque_normals(&m);
        for (pi, pr) in m.primitives.iter().enumerate() {
            if !pr.is_transparent {
                continue;
            }
            for tri in m.primitive_triangles(pi) {
                for vi in tri {
                    let idx = vi as usize;
                    assert_eq!(
                        w[idx], m.vertices.normals[idx],
                        "{label} transparent tprim#{pi} vertex {idx} normal must not be welded"
                    );
                }
            }
        }
        let (pairs, changed) = count_welded_pairs(&m, &w);
        println!("[SH2-415] {label}: opaque_weld_pairs={pairs}, changed_verts={changed}");
    }

    // 2. `hhh_jms.mdl` `prim#8` co-located seam pairs must be significantly smoothed.
    let mut prim8_verts: Vec<usize> = jms
        .primitive_triangles(8)
        .into_iter()
        .flatten()
        .map(usize::from)
        .collect();
    prim8_verts.sort_unstable();
    prim8_verts.dedup();
    let mut welded_seam_pairs = 0usize;
    let mut min_dot_after = 1.0f32;
    let mut min_dot_before = 1.0f32;
    for (ai, &i) in prim8_verts.iter().enumerate() {
        for &j in &prim8_verts[ai + 1..] {
            if jms.vertices.bone_indices[i][0] != jms.vertices.bone_indices[j][0] {
                continue;
            }
            if d3_sq(jms.vertices.positions[i], jms.vertices.positions[j])
                > SEAM_WELD_MAX_POS_DIST_SQ_MM2
                || d2_sq(jms.vertices.uvs[i], jms.vertices.uvs[j]) > TEST_SAME_UV_EPS_SQ
            {
                continue;
            }
            let d_before = dot3(
                norm3(jms.vertices.normals[i]),
                norm3(jms.vertices.normals[j]),
            );
            if d_before < SEAM_WELD_MIN_NORMAL_DOT {
                continue;
            }
            let d_after = dot3(norm3(welded[i]), norm3(welded[j]));
            min_dot_before = min_dot_before.min(d_before);
            min_dot_after = min_dot_after.min(d_after);
            welded_seam_pairs += 1;
        }
    }
    assert!(
        welded_seam_pairs > 0 && min_dot_after > min_dot_before + 1e-4,
        "hhh_jms prim#8 seam pairs must weld (pairs={welded_seam_pairs}, before={min_dot_before:.4}, after={min_dot_after:.4})"
    );
    println!(
        "[SH2-415] hhh_jms.mdl prim#8 seam weld: pairs={welded_seam_pairs}, min_dot {min_dot_before:.5} -> {min_dot_after:.5}"
    );

    // 3. `red.mdl` Pyramid Head sharp helmet creases (>= 49.8 deg, dot < cos(45 deg)):
    // endpoints without a `< 45 deg` partner remain bit-exact unchanged.
    let red = parse_mdl(&std::fs::read(&red_path).expect("read red.mdl")).expect("parse");
    let red_welded = compute_welded_opaque_normals(&red);
    let mut has_smooth_partner = vec![false; red.vertices.positions.len()];
    for i in 0..red.vertices.positions.len() {
        for j in (i + 1)..red.vertices.positions.len() {
            if red.vertices.bone_indices[i][0] != red.vertices.bone_indices[j][0] {
                continue;
            }
            if d3_sq(red.vertices.positions[i], red.vertices.positions[j])
                > SEAM_WELD_MAX_POS_DIST_SQ_MM2
            {
                continue;
            }
            if dot3(
                norm3(red.vertices.normals[i]),
                norm3(red.vertices.normals[j]),
            ) >= SEAM_WELD_MIN_NORMAL_DOT
            {
                has_smooth_partner[i] = true;
                has_smooth_partner[j] = true;
            }
        }
    }
    let mut sharp_pairs = 0usize;
    let mut sharp_isolated_exact = 0usize;
    let mut sharp_non_bridged_exact = 0usize;
    for i in 0..red.vertices.positions.len() {
        for j in (i + 1)..red.vertices.positions.len() {
            if red.vertices.bone_indices[i][0] != red.vertices.bone_indices[j][0] {
                continue;
            }
            if d3_sq(red.vertices.positions[i], red.vertices.positions[j])
                > SEAM_WELD_MAX_POS_DIST_SQ_MM2
                || d2_sq(red.vertices.uvs[i], red.vertices.uvs[j]) > TEST_SAME_UV_EPS_SQ
            {
                continue;
            }
            let d_before = dot3(
                norm3(red.vertices.normals[i]),
                norm3(red.vertices.normals[j]),
            );
            if d_before < SEAM_WELD_MIN_NORMAL_DOT {
                sharp_pairs += 1;
                if !has_smooth_partner[i] {
                    assert_eq!(red_welded[i], red.vertices.normals[i]);
                    sharp_non_bridged_exact += 1;
                }
                if !has_smooth_partner[j] {
                    assert_eq!(red_welded[j], red.vertices.normals[j]);
                    sharp_non_bridged_exact += 1;
                }
                if !has_smooth_partner[i] && !has_smooth_partner[j] {
                    sharp_isolated_exact += 1;
                }
            }
        }
    }
    assert!(sharp_pairs > 0 && sharp_isolated_exact > 0);
    println!(
        "[SH2-415] red.mdl sharp creases: total_pairs={sharp_pairs}, isolated_both_bit_exact={sharp_isolated_exact}, sharp_endpoints_bit_exact={sharp_non_bridged_exact}"
    );
}

#[test]
fn sh2_415_hhh_jms_hair_seam_vanilla_and_enhanced_visual_proof() {
    let resolver = AssetPathResolver::resolve();
    let jms_path = resolver.data_dir.join("chr/jms/hhh_jms.mdl");
    let anm_path = resolver.data_dir.join("demo/red_taiketsu/hhh_jms.anm");
    let cls_path = resolver.data_dir.join("demo/red_taiketsu/hhh_jms.cls");
    let dds_path = resolver.data_dir.join("demo/red_taiketsu/red_taiketsu.dds");
    if !jms_path.exists() || !anm_path.exists() || !cls_path.exists() || !dds_path.exists() {
        return;
    }
    let Some(ctx) = RenderContext::new_headless(RendererConfig {
        width: 960,
        height: 540,
        enable_hdr: true,
        enable_fog: false,
        enable_post: true,
    }) else {
        return;
    };

    let model = parse_mdl(&std::fs::read(&jms_path).expect("read hhh_jms")).expect("parse");
    let anm = parse_anm(
        &std::fs::read(&anm_path).expect("read anm"),
        model.bone_count,
        &model.parents,
    )
    .expect("parse anm");
    let cls = parse_cls(&std::fs::read(&cls_path).expect("read cls")).expect("parse cls");
    let _dds = parse_demo_dds(&std::fs::read(&dds_path).expect("read dds")).expect("parse dds");
    let bind_locals = compute_bind_locals(&model.parents, &model.initial_matrices);
    let target_frame = 532.6_f32;
    let (f0, f1, frac) = anm.sample_span_at(target_frame);
    let mut frame_a = sh2_assets::formats::anm::AnimationFrame { bones: Vec::new() };
    interpolate_frames_into(&anm.frames[f0], &anm.frames[f1], frac, &mut frame_a);
    let mut pose = Vec::new();
    evaluate_pose_into(&model.parents, &bind_locals, &frame_a, &mut pose);
    let mut skin = Vec::new();
    compute_skin_matrices_with_inv_into(&pose, &model.inv_initial_matrices, &mut skin);

    let mut weights = Vec::new();
    cls.evaluate_global_frame_into(target_frame, false, &mut weights);
    let mut morphed = model.vertices.positions.clone();
    model.apply_cluster_weights_into(&weights, &mut morphed);
    let mut vtx_scratch = Vec::new();

    let head = pose[15];
    let head_pos = Vec3::new(head[0][3], head[1][3] - 40.0, head[2][3]);
    let eye = head_pos + Vec3::new(0.0, -35.0, -480.0);
    let view = glam::Mat4::look_at_rh(eye, head_pos, Vec3::NEG_Y);
    let (proj, inv_proj) = ctx.perspective_projection(32.0_f32.to_radians(), 10.0, 20_000.0);
    ctx.update_camera_with_mode(proj * view, inv_proj, eye, 0.0);
    ctx.update_spotlight(&SpotlightUniforms {
        position: [
            head_pos.x + 120.0,
            head_pos.y - 250.0,
            head_pos.z - 550.0,
            1.0,
        ],
        direction_inner: [0.0, 0.35, 0.93, 0.2],
        color_outer: [1.15, 1.08, 0.98, -0.5],
        ambient_tint: [1.0, 1.0, 1.0, 1.0],
        char_global_ambient: [0.45, 0.45, 0.45, 1.0],
        ps2_falloff_params: [0.0, 1.0, 0.0, 1.0],
        ..Default::default()
    });

    let out_dir = proof_out_dir();
    for (tag, quality, wrap_uv, use_welded) in [
        (
            "hair_vanilla_before_repeat_unwelded",
            WorldTextureQuality::OriginalPs2,
            true,
            false,
        ),
        (
            "hair_vanilla_after_clamp_welded",
            WorldTextureQuality::OriginalPs2,
            false,
            true,
        ),
        (
            "hair_enhanced_after_clamp_welded",
            WorldTextureQuality::Ai4kMaster,
            false,
            true,
        ),
    ] {
        let mut mesh = GpuSkeletalMesh::from_model_named(
            &ctx.device,
            &ctx.skeletal_pipeline.bone_bind_group_layout,
            &ctx.skeletal_pipeline.material_bind_group_layout,
            &model,
            "data/chr/jms/hhh_jms.mdl",
        );
        let (bgs, slot_map) =
            build_model_texture_bgs(&ctx, &model, &resolver.data_dir, quality, wrap_uv);
        for p in &mut mesh.primitives {
            if let Some(&s) = slot_map.get(&p.texture_index) {
                p.texture_index = s;
            }
        }
        if use_welded {
            mesh.update_morphed_positions(&ctx.queue, &model, &morphed, &mut vtx_scratch);
            assert_eq!(mesh.welded_normals.len(), model.vertices.normals.len());
        } else {
            let raw_verts: Vec<SkeletalVertex> = morphed
                .iter()
                .enumerate()
                .map(|(i, &pos)| {
                    let b = model.vertices.bone_indices[i];
                    SkeletalVertex {
                        position: pos,
                        _pad0: 0.0,
                        normal: model.vertices.normals[i],
                        _pad1: 0.0,
                        uv: model.vertices.uvs[i],
                        bone_indices: [b[0] as u32, b[1] as u32, b[2] as u32, b[3] as u32],
                        weights: model.vertices.weights[i],
                    }
                })
                .collect();
            ctx.queue
                .write_buffer(&mesh.vertex_buffer, 0, bytemuck::cast_slice(&raw_verts));
        }
        let items: [SkeletalDrawItem<'_>; 1] = [(&mesh, &skin, Some(&bgs))];
        ctx.render_scene_multi_map(&[], &items);
        let rgba = readback_ldr_rgba(&ctx);
        if let Some(ref d) = out_dir {
            save_png(
                d,
                &format!("sh2_415_{tag}.png"),
                ctx.config.width,
                ctx.config.height,
                &rgba,
            );
        }
    }
}
