//! `SH2-415` retail `hhh_jms.mdl` hair seam (Vanilla & Enhanced) and `cc74..cc77` abyss floor
//! verification and visual proof renders.

use std::sync::Arc;

use glam::Vec3;
use sh2_assets::formats::anm::{
    compute_bind_locals, compute_skin_matrices_with_inv_into, evaluate_pose_into,
    interpolate_frames_into, parse_anm,
};
use sh2_assets::formats::cls::parse_cls;
use sh2_assets::formats::demo::parse_demo_dds;
use sh2_assets::formats::map::{parse_map, BatchGroup};
use sh2_assets::formats::mdls::parse_mdl;
use sh2_assets::AssetPathResolver;
use sh2_core::config::WorldTextureQuality;
use sh2_renderer::fog::FogUniforms;
use sh2_renderer::gpu_map::{
    cc_pier_abyss_tile_xz_bounds, CC_PIER_ABYSS_FLOOR_Y_MM, MAP_SHADER_FLAG_FOG_MATCHED_ABYSS,
};
use sh2_renderer::light::SpotlightUniforms;
use sh2_renderer::skeletal::{
    compute_welded_opaque_normals, SEAM_WELD_MAX_POS_DIST_SQ_MM2, SEAM_WELD_MAX_UV_DIST_SQ,
    SEAM_WELD_MIN_NORMAL_DOT,
};
use sh2_renderer::{
    GpuMap, GpuSkeletalMesh, MapDrawItem, RenderContext, RendererConfig, SkeletalDrawItem,
    SkeletalVertex,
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

    // 1. Every transparent `tprim` vertex must remain bit-exact unchanged.
    for (pi, pr) in jms.primitives.iter().enumerate() {
        if !pr.is_transparent {
            continue;
        }
        for tri in jms.primitive_triangles(pi) {
            for vi in tri {
                let idx = vi as usize;
                assert_eq!(
                    welded[idx], jms.vertices.normals[idx],
                    "transparent tprim#{pi} vertex {idx} normal must not be welded"
                );
            }
        }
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
                || d2_sq(jms.vertices.uvs[i], jms.vertices.uvs[j]) > SEAM_WELD_MAX_UV_DIST_SQ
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

    // 3. `red.mdl` Pyramid Head sharp helmet creases (>= 49.8 deg, dot < cos(45 deg)) must remain
    // sharply creased (never averaged across the sharp edge). Individual vertices that have NO
    // co-located `< 45 deg` neighbor remain bit-exact unchanged.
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
                || d2_sq(red.vertices.uvs[i], red.vertices.uvs[j]) > SEAM_WELD_MAX_UV_DIST_SQ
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
                || d2_sq(red.vertices.uvs[i], red.vertices.uvs[j]) > SEAM_WELD_MAX_UV_DIST_SQ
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
    let dds = parse_demo_dds(&std::fs::read(&dds_path).expect("read dds")).expect("parse dds");
    let bind_locals = compute_bind_locals(&model.parents, &model.initial_matrices);
    let target_frame = 532.6_f32;
    let (f0, f1, frac) = anm.sample_span_at(target_frame);
    let mut frame_a = sh2_assets::formats::anm::AnimationFrame { bones: Vec::new() };
    interpolate_frames_into(&anm.frames[f0], &anm.frames[f1], frac, &mut frame_a);
    let mut pose = Vec::new();
    evaluate_pose_into(&model.parents, &bind_locals, &frame_a, &mut pose);
    let mut skin = Vec::new();
    compute_skin_matrices_with_inv_into(&pose, &model.inv_initial_matrices, &mut skin);

    // Apply `.cls` morphs at frame 532.6 so we verify welded normals survive `update_morphed_positions`.
    let mut weights = Vec::new();
    cls.evaluate_global_frame_into(target_frame, false, &mut weights);
    let mut morphed = model.vertices.positions.clone();
    model.apply_cluster_weights_into(&weights, &mut morphed);
    let mut vtx_scratch = Vec::new();

    // Frame the back of James's head from the `red_taiketsu` pose (bone 15 = head).
    let head = pose[15];
    let head_pos = Vec3::new(head[0][3], head[1][3] - 40.0, head[2][3]);
    let eye = head_pos + Vec3::new(0.0, -35.0, -480.0);
    let view = glam::Mat4::look_at_rh(eye, head_pos, Vec3::NEG_Y);
    let (proj, inv_proj) = ctx.perspective_projection(32.0_f32.to_radians(), 10.0, 20_000.0);
    ctx.update_camera_with_mode(proj * view, inv_proj, eye, 0.0);
    let spot = SpotlightUniforms {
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
    };
    ctx.update_spotlight(&spot);
    let _ = dds;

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

#[test]
fn sh2_415_cc74_to_cc77_abyss_floor_visual_proof() {
    let resolver = AssetPathResolver::resolve();
    if !resolver.data_dir.join("bg/cc/cc77.map").exists() {
        return;
    }
    let Some(ctx) = RenderContext::new_headless(RendererConfig {
        width: 960,
        height: 540,
        enable_hdr: true,
        enable_fog: true,
        enable_post: true,
    }) else {
        return;
    };

    let mut maps = Vec::new();
    let mut bgs_all = Vec::new();
    for stem in ["cc74", "cc75", "cc76", "cc77"] {
        let rel = format!("bg/cc/{stem}.map");
        let bytes = std::fs::read(resolver.data_dir.join(&rel)).expect("read cc map");
        let map = parse_map(&bytes, &rel).expect("parse cc map");
        let gpu_map = GpuMap::from_map(&ctx.device, &map);
        let (x0, x1, z0, z1) = cc_pier_abyss_tile_xz_bounds(&rel).expect("bounds");
        let abyss_batches: Vec<_> = gpu_map
            .batches_for_group(BatchGroup::Opaque)
            .iter()
            .filter(|b| {
                b.num_indices == 6
                    && b.bounds_min[1] == CC_PIER_ABYSS_FLOOR_Y_MM
                    && b.bounds_max[1] == CC_PIER_ABYSS_FLOOR_Y_MM
                    && b.bounds_min[0] <= x0
                    && b.bounds_max[0] >= x1
                    && b.bounds_min[2] <= z0
                    && b.bounds_max[2] >= z1
            })
            .collect();
        assert_eq!(
            abyss_batches.len(),
            1,
            "{stem} must inject exactly one opaque abyss floor cap at Y=+2750 mm"
        );
        let bgs: Vec<Arc<wgpu::BindGroup>> = map
            .materials
            .iter()
            .map(|m| {
                if let Some(tex) = map.textures.get(&u32::from(m.texture_id)) {
                    if let Ok(rgba) = tex.to_rgba() {
                        return ctx.create_mipmapped_texture_bind_group_with_wrap(
                            tex.width as u32,
                            tex.height as u32,
                            &rgba,
                            true,
                            true,
                            None,
                        );
                    }
                }
                Arc::clone(&ctx.default_texture_bind_group)
            })
            .collect();
        assert!(gpu_map.all_batches_within_material_table(bgs.len()));
        const { assert!(MAP_SHADER_FLAG_FOG_MATCHED_ABYSS == 0x200) };
        maps.push(gpu_map);
        bgs_all.push(bgs);
    }

    let draw_items: Vec<MapDrawItem<'_>> = maps
        .iter()
        .zip(bgs_all.iter())
        .map(|(m, b)| MapDrawItem::new(m, Some(b.as_slice())))
        .collect();
    let out_dir = proof_out_dir();

    // Report `#18`: `cc77` FPS straight downward at metal grating pier edge.
    let fps_eye = Vec3::new(68_464.49, -815.72046, -59_866.297);
    let fps_target = Vec3::new(68_464.49, 2750.0, -59_825.0);
    let rail_eye = Vec3::new(66_000.0, -1800.0, -57_000.0);
    let rail_target = Vec3::new(68_428.34, 0.0, -59_825.06);

    let spot = SpotlightUniforms {
        ambient_tint: [1.0, 1.0, 1.0, 1.0],
        map_ambient_c19: [0.45, 0.45, 0.45, 1.0],
        color_outer: [0.0, 0.0, 0.0, -1.0],
        direction_inner: [0.0, 1.0, 0.0, -1.0],
        ..Default::default()
    };
    ctx.update_spotlight(&spot);

    let mut abyss_means = Vec::new();
    for (tag, eye, target, fog_rgb, amb_rgb) in [
        (
            "cc77_fps_down_day",
            fps_eye,
            fps_target,
            [0.58, 0.60, 0.60],
            [0.45, 0.45, 0.45],
        ),
        (
            "cc77_fps_down_sunset",
            fps_eye,
            fps_target,
            [0.62, 0.36, 0.24],
            [0.42, 0.26, 0.20],
        ),
        (
            "cc77_fps_down_night",
            fps_eye,
            fps_target,
            [0.03, 0.035, 0.045],
            [0.04, 0.045, 0.06],
        ),
        (
            "cc77_rail_day",
            rail_eye,
            rail_target,
            [0.58, 0.60, 0.60],
            [0.45, 0.45, 0.45],
        ),
    ] {
        let spot_tag = SpotlightUniforms {
            map_ambient_c19: [amb_rgb[0], amb_rgb[1], amb_rgb[2], 1.0],
            ..spot
        };
        ctx.update_spotlight(&spot_tag);
        let fog_u = FogUniforms {
            fog_color: [fog_rgb[0], fog_rgb[1], fog_rgb[2], 1.0],
            fog_near: 477.8213,
            fog_far: 4327.8213,
            density: 1.0,
            step_count: 1,
            ambient_fog_coupling: 0.0,
            ..Default::default()
        };
        ctx.update_fog(&fog_u);
        let view = glam::Mat4::look_at_rh(eye, target, Vec3::NEG_Y);
        let (proj, inv_proj) = ctx.perspective_projection(55.0_f32.to_radians(), 10.0, 30_000.0);
        ctx.update_camera_with_mode(proj * view, inv_proj, eye, 0.0);
        ctx.render_scene_multi_map(&draw_items, &[]);
        let rgba = readback_ldr_rgba(&ctx);
        // Sample lower band (`y = 400..520`) looking straight into the fog-matched abyss floor.
        let (w, h) = (ctx.config.width as usize, ctx.config.height as usize);
        let mut r_sum = 0.0f32;
        let mut b_sum = 0.0f32;
        let mut cnt = 0usize;
        for y in 400..h.min(520) {
            for x in 100..w.min(860) {
                let i = (y * w + x) * 4;
                r_sum += f32::from(rgba[i]);
                b_sum += f32::from(rgba[i + 2]);
                cnt += 1;
            }
        }
        let mean_r = r_sum / cnt.max(1) as f32;
        let mean_b = b_sum / cnt.max(1) as f32;
        abyss_means.push((tag, mean_r, mean_b));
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
    // Sunset must be warmer (higher R - B) than Day, and Night must be much darker than Day.
    assert!(
        abyss_means[1].1 - abyss_means[1].2 > abyss_means[0].1 - abyss_means[0].2 + 20.0,
        "sunset abyss must be warmer than day: {abyss_means:?}"
    );
    assert!(
        abyss_means[2].1 < abyss_means[0].1 * 0.35,
        "night abyss must be much darker than day: {abyss_means:?}"
    );
    println!("[SH2-415] cc77 fog-matched abyss floor lower-band mean (R,B): {abyss_means:?}");
}
