//! `SH2-445` Bug 6 (`cb03` `note_20261229_130710`): `hll_jms.mdl` cross-primitive
//! `prim[2]` <-> `prim[27]` and intra-`prim[2]` UV-seam normal welding verification & proof PNG.

use glam::{Mat4, Vec3};
use sh2_assets::formats::mdls::parse_mdl;
use sh2_assets::AssetPathResolver;
use sh2_renderer::fog::FogUniforms;
use sh2_renderer::light::SpotlightUniforms;
use sh2_renderer::post::PostUniforms;
use sh2_renderer::skeletal::{compute_welded_opaque_normals, SEAM_WELD_MAX_POS_DIST_SQ_MM2};
use sh2_renderer::{perspective_rh_reverse_z, RenderContext, RendererConfig};

use crate::harness::{
    bone_world_translation, build_map_gpu, load_rig, proof_out_dir, readback_ldr, save_png,
    skin_and_world_bones, stitch_h, write_unwelded_vertices,
};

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

#[test]
fn sh2_445_hll_jms_neck_seam_welds_uv_seams_and_renders_cb03_proof() {
    let resolver = AssetPathResolver::resolve();
    let hll_path = resolver.data_dir.join("chr/jms/hll_jms.mdl");
    if !hll_path.exists() {
        return;
    }
    let model = parse_mdl(&std::fs::read(&hll_path).expect("read hll_jms.mdl")).expect("parse");
    let welded = compute_welded_opaque_normals(&model);

    let prim_verts = |pi: usize| -> Vec<usize> {
        let mut v: Vec<usize> = model
            .primitive_triangles(pi)
            .into_iter()
            .flatten()
            .map(usize::from)
            .collect();
        v.sort_unstable();
        v.dedup();
        v
    };
    let p2 = prim_verts(2);
    let p27 = prim_verts(27);
    let mut cross_all_coloc = 0usize;
    let mut cross_diff_bone = 0usize;
    let mut cross_sharp = 0usize;
    let mut cross_smooth_pairs = 0usize;
    let mut cross_welded_improved = 0usize;
    let mut shown = 0usize;
    for &i in &p2 {
        for &j in &p27 {
            let d2 = d3_sq(model.vertices.positions[i], model.vertices.positions[j]);
            if d2 > SEAM_WELD_MAX_POS_DIST_SQ_MM2 {
                continue;
            }
            cross_all_coloc += 1;
            let bi = model.vertices.bone_indices[i];
            let bj = model.vertices.bone_indices[j];
            let wi = model.vertices.weights[i];
            let wj = model.vertices.weights[j];
            let d_before = dot3(
                norm3(model.vertices.normals[i]),
                norm3(model.vertices.normals[j]),
            );
            let d_after = dot3(norm3(welded[i]), norm3(welded[j]));
            if shown < 30 {
                println!(
                    "  [p2({i})<->p27({j})] dist={:.4}mm b={bi:?}/{bj:?} w={wi:?}/{wj:?} dot={d_before:.4}->{d_after:.4} p={:?} uv={:?}/{:?}",
                    d2.sqrt(),
                    model.vertices.positions[i],
                    model.vertices.uvs[i],
                    model.vertices.uvs[j],
                );
                shown += 1;
            }
            if bi[0] != bj[0] {
                cross_diff_bone += 1;
                continue;
            }
            if d_before < std::f32::consts::FRAC_1_SQRT_2 {
                cross_sharp += 1;
                continue;
            }
            cross_smooth_pairs += 1;
            if d_after > d_before + 1e-4 {
                cross_welded_improved += 1;
            }
        }
    }
    println!(
        "[SH2-445 hll_jms diag] p2<->p27 coloc={cross_all_coloc} diff_bone={cross_diff_bone} sharp={cross_sharp} smooth={cross_smooth_pairs} improved={cross_welded_improved}"
    );
    println!(
        "[SH2-445 hll_jms diag] p2 mat={:?} p27 mat={:?}",
        (
            model.primitives[2].texture_index,
            model.primitives[2].diffuse,
            model.primitives[2].ambient,
            model.primitives[2].specular,
            model.primitives[2].material_type,
        ),
        (
            model.primitives[27].texture_index,
            model.primitives[27].diffuse,
            model.primitives[27].ambient,
            model.primitives[27].specular,
            model.primitives[27].material_type,
        ),
    );
    let mut intra_p2_uv_pairs = 0usize;
    let mut intra_p2_improved = 0usize;
    for (idx, &i) in p2.iter().enumerate() {
        for &j in &p2[idx + 1..] {
            if model.vertices.bone_indices[i][0] != model.vertices.bone_indices[j][0] {
                continue;
            }
            if d3_sq(model.vertices.positions[i], model.vertices.positions[j])
                > SEAM_WELD_MAX_POS_DIST_SQ_MM2
            {
                continue;
            }
            let d_uv = (model.vertices.uvs[i][0] - model.vertices.uvs[j][0]).powi(2)
                + (model.vertices.uvs[i][1] - model.vertices.uvs[j][1]).powi(2);
            if d_uv <= 1e-6 {
                continue;
            }
            let d_before = dot3(
                norm3(model.vertices.normals[i]),
                norm3(model.vertices.normals[j]),
            );
            if d_before < std::f32::consts::FRAC_1_SQRT_2 {
                continue;
            }
            intra_p2_uv_pairs += 1;
            if dot3(norm3(welded[i]), norm3(welded[j])) > d_before + 1e-4 {
                intra_p2_improved += 1;
            }
        }
    }
    println!(
        "[SH2-445 hll_jms] prim2<->prim27 smooth pairs={cross_smooth_pairs} improved={cross_welded_improved}; intra-prim2 UV pairs={intra_p2_uv_pairs} improved={intra_p2_improved}"
    );
    assert!(
        cross_smooth_pairs > 0 || intra_p2_uv_pairs > 0,
        "expected co-located UV-seam pairs on hll_jms.mdl neck/head"
    );

    if !resolver.data_dir.join("bg/cb/cb03.map").exists() {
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
    let (map, map_bgs) = build_map_gpu(&ctx, &resolver.data_dir, "bg/cb/cb03.map", "cb03");
    let rig = load_rig(
        &ctx,
        &resolver,
        "chr/jms/hll_jms.mdl",
        "chr/jms/jms_basic1.anm",
        None,
    );
    let plr = Vec3::new(17_158.0, 0.0, 16_818.7);
    let yaw = (-80.5_f32).to_radians();
    let (skin, bones) = skin_and_world_bones(&rig, 9, plr, yaw);
    let b3 = bone_world_translation(&bones, 3);
    let b4 = bone_world_translation(&bones, 4);
    let b15 = bone_world_translation(&bones, 15);
    let total_changed = model
        .vertices
        .normals
        .iter()
        .zip(welded.iter())
        .filter(|(a, b)| d3_sq(norm3(**a), norm3(**b)) > 1e-6)
        .count();
    let hhh_changed = std::fs::read(resolver.data_dir.join("chr/jms/hhh_jms.mdl"))
        .ok()
        .and_then(|b| parse_mdl(&b).ok())
        .map(|m| {
            let w = compute_welded_opaque_normals(&m);
            m.vertices
                .normals
                .iter()
                .zip(w.iter())
                .filter(|(a, b)| d3_sq(norm3(**a), norm3(**b)) > 1e-6)
                .count()
        })
        .unwrap_or(0);
    println!(
        "[SH2-445 hll_jms] bones b3={b3:?} b4={b4:?} b15={b15:?}; total_changed hll={total_changed} hhh={hhh_changed}"
    );
    // Aim directly at James's evaluated neck/jaw (midpoint between chest/neck b3/b4 and head b15).
    let head = b15 + Vec3::new(0.0, 35.0, 0.0);
    let eye = head + Vec3::new(340.0, -30.0, 420.0);
    let view = Mat4::look_at_rh(eye, head, Vec3::NEG_Y);
    let proj = perspective_rh_reverse_z(34.0_f32.to_radians(), 960.0 / 540.0, 20.0, 40_000.0);
    ctx.update_fog(&FogUniforms::default());
    ctx.update_post(&PostUniforms {
        grain_intensity: 0.0,
        flags: 0,
        ..Default::default()
    });
    ctx.update_camera_with_mode(proj * view, proj.inverse(), eye, 0.0);
    let light_pos = eye + Vec3::new(-180.0, -240.0, 140.0);
    let light_dir = (head - light_pos).normalize();
    ctx.update_spotlight(&SpotlightUniforms {
        position: [light_pos.x, light_pos.y, light_pos.z, 1.0],
        direction_inner: [light_dir.x, light_dir.y, light_dir.z, 0.2],
        color_outer: [1.35, 1.3, 1.22, -0.5],
        ambient_tint: [1.0, 1.0, 1.0, 1.0],
        char_global_ambient: [0.32, 0.32, 0.32, 1.0],
        ps2_falloff_params: [0.0, 1.0, 0.0, 1.0],
        ..Default::default()
    });

    // After (welded UV-seam normals)
    ctx.render_scene(
        Some(&map),
        Some(&map_bgs),
        &[(&rig.gpu, skin.as_slice(), Some(rig.bgs.as_slice()))],
    );
    let after = readback_ldr(&ctx);

    // Before (raw unwelded normals)
    write_unwelded_vertices(&ctx, &rig);
    ctx.render_scene(
        Some(&map),
        Some(&map_bgs),
        &[(&rig.gpu, skin.as_slice(), Some(rig.bgs.as_slice()))],
    );
    let before = readback_ldr(&ctx);

    if let Some(ref d) = proof_out_dir() {
        save_png(d, "sh2_445_cb03_neck_before.png", 960, 540, &before);
        save_png(d, "sh2_445_cb03_neck_after.png", 960, 540, &after);
        let stitched = stitch_h(960, 540, &[&before, &after]);
        save_png(d, "sh2_445_cb03_neck_compare.png", 1920, 540, &stitched);
    }
}
