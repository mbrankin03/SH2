//! Layer 3/4 diagnostic & visual proof for `cb03` (`note_20261229_130710`) James (`hll_jms.mdl`)
//! neck seam under `Ai4kMaster + NativeEnhanced` vs `OriginalPs2 + Ps2Authentic` (`SH2-446`).

use std::path::Path;

use glam::{Mat4, Vec3};
use sh2_assets::formats::mdls::parse_mdl;
use sh2_assets::AssetPathResolver;
use sh2_core::config::LightingProfile;
use sh2_core::lighting::lookup_draw_env;
use sh2_renderer::light::character_pool::populate_common_character_lights;
use sh2_renderer::light::{CharacterLightPool, ParallelLightParams, SpotlightUniforms};
use sh2_renderer::{RenderContext, RendererConfig};

use super::super::harness::{readback_ldr, save_preview_png_in_env_dir};
use super::super::sh2_424_lighting_visual_proof::{
    configure_proof_mode, upload_room_fog, PROOF_H, PROOF_W,
};
use super::helpers::{load_chr_with_quality_and_normals, mode_profile_quality};
use crate::assets::{load_map_for_quality_from_roots_with_fixes, MapTierAssets};

fn dump_hll_jms_neck_seam(data_dir: &Path) {
    let bytes = std::fs::read(data_dir.join("chr/jms/hll_jms.mdl")).expect("hll_jms.mdl");
    let mdl = parse_mdl(&bytes).expect("parse hll_jms.mdl");
    for (i, pr) in mdl.primitives.iter().enumerate() {
        if pr.texture_index == 1239 || pr.texture_index == 1241 {
            eprintln!(
                "[SH2-446] hll_jms prim[{i}] tid={} mtype={} trans={} cull={} start={} len={} bones={:?}",
                pr.texture_index, pr.material_type, pr.is_transparent, pr.backface_culling, pr.start, pr.length, pr.bone_indices
            );
        }
    }
    let collect_verts = |tid: u16| -> Vec<usize> {
        let mut out = Vec::new();
        for (i, pr) in mdl.primitives.iter().enumerate() {
            if pr.texture_index != tid || pr.is_transparent {
                continue;
            }
            for tri in mdl.primitive_triangles(i) {
                for &vi in &tri {
                    out.push(vi as usize);
                }
            }
        }
        out.sort_unstable();
        out.dedup();
        out
    };
    let v1239 = collect_verts(1239);
    let v1241 = collect_verts(1241);
    let mut pairs = Vec::new();
    for &i in &v1239 {
        let pi = mdl.vertices.positions[i];
        let ni = mdl.vertices.normals[i];
        let uvi = mdl.vertices.uvs[i];
        let bi = mdl.vertices.bone_indices[i];
        let wi = mdl.vertices.weights[i];
        for &j in &v1241 {
            let pj = mdl.vertices.positions[j];
            let dx = pi[0] - pj[0];
            let dy = pi[1] - pj[1];
            let dz = pi[2] - pj[2];
            let d = (dx * dx + dy * dy + dz * dz).sqrt();
            if d < 12.0 {
                let nj = mdl.vertices.normals[j];
                let dot = ni[0] * nj[0] + ni[1] * nj[1] + ni[2] * nj[2];
                pairs.push((
                    d,
                    dot,
                    i,
                    j,
                    pi,
                    ni,
                    nj,
                    uvi,
                    mdl.vertices.uvs[j],
                    bi,
                    wi,
                    mdl.vertices.bone_indices[j],
                    mdl.vertices.weights[j],
                ));
            }
        }
    }
    pairs.sort_by(|a, b| a.0.total_cmp(&b.0));
    eprintln!(
        "[SH2-446] hll_jms 1239<->1241 seam pairs (d<12mm): {}",
        pairs.len()
    );
    for (d, dot, i, j, pi, ni, nj, uvi, uvj, bi, wi, bj, wj) in pairs.iter().take(24) {
        eprintln!(
            "[SH2-446]   d={d:.3} dot={dot:.3} v{i}<->v{j} pos=({:.1},{:.1},{:.1}) n1=({:.2},{:.2},{:.2}) n2=({:.2},{:.2},{:.2}) uv1=({:.3},{:.3}) uv2=({:.3},{:.3}) b1={bi:?}/{wi:.2?} b2={bj:?}/{wj:.2?}",
            pi[0], pi[1], pi[2], ni[0], ni[1], ni[2], nj[0], nj[1], nj[2], uvi[0], uvi[1], uvj[0], uvj[1]
        );
    }
}

fn setup_cb03_day_lighting(
    ctx: &RenderContext,
    env: &sh2_core::lighting::DrawEnvData,
    profile: LightingProfile,
    cam_eye: Vec3,
    jms_pos: Vec3,
    enhanced: bool,
    gtao: bool,
) {
    configure_proof_mode(ctx, enhanced);
    ctx.set_contact_gtao_enabled(gtao);
    let mut pool = CharacterLightPool::new();
    populate_common_character_lights(&mut pool, Some(env), false, Vec3::Z, &[], &[]);
    let mut u = SpotlightUniforms {
        ambient_tint: [1.0, 1.0, 1.0, 1.0],
        ..Default::default()
    };
    let mut pars = [ParallelLightParams::default(); 3];
    for (i, dl) in env.directional_lights.iter().take(3).enumerate() {
        pars[i] = ParallelLightParams {
            direction: dl.direction,
            color: dl.color,
            enabled: dl.color[0] + dl.color[1] + dl.color[2] > 1e-4,
        };
    }
    u.set_parallel_lights(&pars);
    u.set_draw_env_constants(env, 0.0, 0.0, false, profile);
    ctx.update_spotlight(&u);
    ctx.update_gameplay_character_light_pool(Some((pool, false, false)));
    ctx.set_room_clear_color(
        false,
        Some(env.effective_clear_color_rgba(false, false, false)),
    );
    ctx.update_clustered_lights(&[]);
    upload_room_fog(ctx, "cb03", cam_eye.y, jms_pos.y, enhanced);
}

#[test]
fn test_sh2_446_cb03_neck_seam_proof() {
    let resolver = AssetPathResolver::resolve();
    let Some(base_root) = resolver.data_dir.parent() else {
        return;
    };
    if !resolver.data_dir.join("bg/cb/cb03.map").exists() {
        return;
    }
    dump_hll_jms_neck_seam(&resolver.data_dir);

    let Some(ctx) = RenderContext::new_headless(RendererConfig {
        width: PROOF_W,
        height: PROOF_H,
        ..Default::default()
    }) else {
        return;
    };
    let cb_env = lookup_draw_env("CB", 3).expect("CB 3");
    eprintln!(
        "[SH2-446] CB3 dirs={:?} amb={:?} clear={:?}",
        cb_env
            .directional_lights
            .iter()
            .map(|d| (d.direction, d.color))
            .collect::<Vec<_>>(),
        cb_env.ambient,
        cb_env.effective_clear_color_rgba(false, false, false)
    );
    let jms_pos = Vec3::new(17_158.035, 0.0, 16_818.682);
    let yaw = (-80.49556_f32).to_radians();
    let fwd = Vec3::new(yaw.sin(), 0.0, yaw.cos());
    let side = Vec3::new(yaw.cos(), 0.0, -yaw.sin());
    let neck = jms_pos + Vec3::new(0.0, -760.0, 0.0);

    let cases: [(&str, bool, bool, f32, f32); 5] = [
        ("cb03_gtao_vanilla.png", false, false, 220.0, 0.05),
        ("cb03_gtao_off.png", true, false, 220.0, 0.05),
        ("cb03_gtao_default.png", true, true, 220.0, 0.05),
        ("cb03_gtao_bias15.png", true, true, 220.0, 0.15),
        ("cb03_gtao_r120_bias15.png", true, true, 120.0, 0.15),
    ];

    for (fname, enhanced, gtao, radius_mm, normal_bias) in cases {
        let (profile, quality, _) = mode_profile_quality(enhanced);
        let map_assets = MapTierAssets::from_map(
            &ctx,
            load_map_for_quality_from_roots_with_fixes("bg/cb/cb03.map", "cb03", quality, enhanced)
                .expect("cb03.map"),
        );
        let (jms_gpu, jms_bgs, jms_mdl, jms_anm) = load_chr_with_quality_and_normals(
            &ctx,
            base_root,
            "chr/jms/hll_jms.mdl",
            Some("chr/jms/jms_basic1.anm"),
            "hll_jms.mdl",
            quality,
            enhanced,
        )
        .expect("hll_jms.mdl");
        let shade_mode = 0.0;
        let anm = jms_anm.as_ref().expect("anm");
        let mut frame = anm.frames[anm.sample_span_at(9.562493).0].clone();
        let (f0, f1, frac) = anm.sample_span_at(9.562493);
        sh2_assets::formats::anm::interpolate_frames_into(
            &anm.frames[f0],
            &anm.frames[f1],
            frac,
            &mut frame,
        );
        let bind_locals = sh2_assets::formats::anm::compute_bind_locals(
            &jms_mdl.parents,
            &jms_mdl.initial_matrices,
        );
        let mut pose_world = vec![[[0.0_f32; 4]; 4]; jms_mdl.bone_count];
        sh2_assets::formats::anm::evaluate_pose_into(
            &jms_mdl.parents,
            &bind_locals,
            &frame,
            &mut pose_world,
        );
        // Apply ~25 deg downward head pitch matching `note_20261229_130710` looking at red note.
        let hl = sh2_core::HeadLookTracker {
            pitch_rad: -0.45,
            prev_pitch_rad: -0.45,
            yaw_rad: -0.15,
            prev_yaw_rad: -0.15,
        };
        hl.apply_to_pose(&mut pose_world, &jms_mdl.parents, 3, 15, 1.0);
        let mut jms_skin = vec![[[0.0_f32; 4]; 4]; jms_mdl.bone_count];
        sh2_assets::formats::anm::compute_skin_matrices_with_inv_into(
            &pose_world,
            &jms_mdl.inv_initial_matrices,
            &mut jms_skin,
        );
        let root_m = (Mat4::from_translation(jms_pos) * Mat4::from_rotation_y(yaw))
            .transpose()
            .to_cols_array_2d();
        for m in &mut jms_skin {
            let orig = *m;
            for r in 0..4 {
                for c in 0..4 {
                    m[r][c] = root_m[r][0] * orig[0][c]
                        + root_m[r][1] * orig[1][c]
                        + root_m[r][2] * orig[2][c]
                        + root_m[r][3] * orig[3][c];
                }
            }
        }
        let eye = neck + side * 320.0 + fwd * 60.0 + Vec3::new(0.0, -30.0, 0.0);
        let view = Mat4::look_at_rh(eye, neck, Vec3::NEG_Y);
        let (proj, inv_proj) = ctx.perspective_projection(38.0_f32.to_radians(), 25.0, 20_000.0);
        ctx.update_camera_with_mode(proj * view, inv_proj, eye, shade_mode);
        setup_cb03_day_lighting(&ctx, cb_env, profile, eye, jms_pos, enhanced, gtao);
        if gtao {
            ctx.update_contact_gtao(&sh2_renderer::post::ContactGtaoUniforms {
                params: [radius_mm, 0.42, 1.35, normal_bias],
                ..Default::default()
            });
        }
        ctx.render_scene(
            Some(&map_assets.gpu_map),
            Some(&map_assets.texture_bind_groups),
            &[(&jms_gpu, &jms_skin, Some(&jms_bgs))],
        );
        let rgba = readback_ldr(&ctx, fname);
        save_preview_png_in_env_dir("SH2_446_PROOF_DIR", fname, &rgba, PROOF_W, PROOF_H);
        ctx.update_gameplay_character_light_pool(None);
    }
}
