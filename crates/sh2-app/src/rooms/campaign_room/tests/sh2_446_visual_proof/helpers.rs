//! Shared helpers for the `SH2-446` visual proof suite (4K PBR character loading, FPS flashlight
//! rig, and `FUN_00511520` lens-flare occlusion comparison).

use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;

use glam::{Mat4, Vec3};
use sh2_assets::formats::anm::parse_anm;
use sh2_assets::formats::mdls::{parse_mdl, ModelFile};
use sh2_assets::formats::TextureLoader;
use sh2_core::campaign::build_prop_world_matrix;
use sh2_core::config::{LightingProfile, WorldTextureQuality};
use sh2_core::lighting::{
    darkness_room_id_from_code, evaluate_ps2_flashlight_rgb, evaluate_ps2_lens_flare_4layer_into,
    evaluate_room_darkness, packed_map_id_from_draw_env, DrawEnvData, Ps2DirectionalLensFlareInput,
    RoomDarknessInput, ShadowChapter, PS2_FLASHLIGHT_INNER_COS,
};
use sh2_renderer::effects::{project_lens_flare_prism_uvz, GpuLensFlareQuad};
use sh2_renderer::light::character_pool::{
    populate_common_character_lights, CharacterLightFrameContext, CharacterSpotSnapshot,
};
use sh2_renderer::light::{
    CharacterLightPool, SpotlightUniforms, PS2_DEFAULT_FLASHLIGHT_FAR_MM,
    PS2_DEFAULT_FLASHLIGHT_NEAR_MM,
};
use sh2_renderer::skeletal::GpuSkeletalMesh;
use sh2_renderer::{RenderContext, SkeletalDrawItem};

use super::super::harness::readback_ldr;
use super::super::sh2_424_lighting_visual_proof::{upload_room_fog, PROOF_H, PROOF_W};
use crate::assets::MapTierAssets;

pub(super) type LoadedChr = (
    GpuSkeletalMesh,
    Vec<Arc<wgpu::BindGroup>>,
    ModelFile,
    Option<sh2_assets::formats::anm::AnimationFile>,
);

pub(super) fn load_chr_with_quality(
    ctx: &RenderContext,
    base_root: &Path,
    mdl_rel: &str,
    anm_rel: Option<&str>,
    name: &'static str,
    quality: WorldTextureQuality,
) -> Option<LoadedChr> {
    load_chr_with_quality_and_normals(ctx, base_root, mdl_rel, anm_rel, name, quality, true)
}

pub(super) fn load_chr_with_quality_and_normals(
    ctx: &RenderContext,
    base_root: &Path,
    mdl_rel: &str,
    anm_rel: Option<&str>,
    name: &'static str,
    quality: WorldTextureQuality,
    bind_normals: bool,
) -> Option<LoadedChr> {
    load_chr_inner(
        ctx,
        base_root,
        mdl_rel,
        anm_rel,
        name,
        quality,
        bind_normals,
        false,
        false,
    )
}

#[allow(clippy::too_many_arguments)]
pub(in crate::rooms::campaign_room::tests) fn load_chr_with_quality_and_neural_normals(
    ctx: &RenderContext,
    base_root: &Path,
    mdl_rel: &str,
    anm_rel: Option<&str>,
    name: &'static str,
    quality: WorldTextureQuality,
    bind_normals: bool,
    require_normals: bool,
) -> Option<LoadedChr> {
    load_chr_inner(
        ctx,
        base_root,
        mdl_rel,
        anm_rel,
        name,
        quality,
        bind_normals,
        true,
        require_normals,
    )
}

#[allow(clippy::too_many_arguments)]
fn load_chr_inner(
    ctx: &RenderContext,
    base_root: &Path,
    mdl_rel: &str,
    anm_rel: Option<&str>,
    name: &'static str,
    quality: WorldTextureQuality,
    bind_normals: bool,
    use_chr_neural_normals: bool,
    require_normals: bool,
) -> Option<LoadedChr> {
    let data_dir = base_root.join("data");
    let mut model = parse_mdl(&std::fs::read(data_dir.join(mdl_rel)).ok()?).ok()?;
    let anm = anm_rel.and_then(|rel| {
        let bytes = std::fs::read(data_dir.join(rel)).ok()?;
        parse_anm(&bytes, model.bone_count, &model.parents).ok()
    });
    let mut unique_tids: Vec<u16> = model.primitives.iter().map(|p| p.texture_index).collect();
    unique_tids.sort_unstable();
    unique_tids.dedup();
    let supports_bc = ctx.supports_bc_compression();
    let tex_loader = quality
        .uses_4k_albedo()
        .then(|| TextureLoader::new(data_dir, Some(base_root.join("sh2e"))));
    let mut bgs = Vec::with_capacity(unique_tids.len());
    let mut bound_normals = 0_usize;
    for &raw_tid in &unique_tids {
        let tid = u32::from(raw_tid);
        let Some(tex) = model.textures.get(&tid) else {
            bgs.push(Arc::clone(&ctx.default_texture_bind_group));
            continue;
        };
        if let Some(ref tl) = tex_loader {
            if let Some(dec) = tl.load_4k_chr_texture_override(tid) {
                let normal_prep = bind_normals
                    .then(|| {
                        if use_chr_neural_normals {
                            tl.load_4k_chr_normal_dds_for_mode(tid, true)
                        } else {
                            tl.load_4k_normal_dds_for_mode(tid, false)
                        }
                    })
                    .flatten()
                    .and_then(|dds| {
                        sh2_renderer::prepare_precompressed_dds_cpu(dds, true, supports_bc)
                    });
                if normal_prep.is_some() {
                    bound_normals += 1;
                }
                let diff_prep = sh2_renderer::prepare_mipmapped_texture_cpu_owned(
                    dec.width as u32,
                    dec.height as u32,
                    dec.rgba,
                    false,
                );
                eprintln!(
                    "[SH2-446] {name} tid={tid}: 4K {}x{} normal={} neural={use_chr_neural_normals}",
                    dec.width,
                    dec.height,
                    normal_prep.is_some()
                );
                bgs.push(ctx.upload_prepared_texture_bind_group_with_normal(
                    &diff_prep,
                    normal_prep.as_ref(),
                    false,
                    false,
                    Some(name),
                ));
                continue;
            }
        }
        if let Ok(rgba) = tex.to_rgba() {
            bgs.push(ctx.create_mipmapped_texture_bind_group_with_wrap(
                tex.width as u32,
                tex.height as u32,
                &rgba,
                false,
                false,
                Some(name),
            ));
        } else {
            bgs.push(Arc::clone(&ctx.default_texture_bind_group));
        }
    }
    if require_normals && bound_normals == 0 {
        return None;
    }
    let tid_to_slot: HashMap<u16, u16> = unique_tids
        .iter()
        .enumerate()
        .map(|(i, &tid)| (tid, i as u16))
        .collect();
    for pr in &mut model.primitives {
        if let Some(&slot) = tid_to_slot.get(&pr.texture_index) {
            pr.texture_index = slot;
        }
    }
    let gpu = GpuSkeletalMesh::from_model_named(
        &ctx.device,
        &ctx.skeletal_pipeline.bone_bind_group_layout,
        &ctx.skeletal_pipeline.material_bind_group_layout,
        &model,
        name,
    );
    Some((gpu, bgs, model, anm))
}

pub(super) fn static_prop_skin(
    kind: u16,
    pos: [f32; 3],
    rot_xyz: [f32; 3],
    bone_count: usize,
) -> Vec<[[f32; 4]; 4]> {
    vec![build_prop_world_matrix(kind, pos, rot_xyz); bone_count.max(1)]
}

pub(in crate::rooms::campaign_room::tests) fn max_channel_diff(a: &[u8], b: &[u8]) -> u8 {
    a.iter()
        .zip(b.iter())
        .map(|(x, y)| x.abs_diff(*y))
        .max()
        .unwrap_or(0)
}

pub(super) fn mode_profile_quality(
    enhanced: bool,
) -> (LightingProfile, WorldTextureQuality, &'static str) {
    if enhanced {
        (
            LightingProfile::EnhancedEdition,
            WorldTextureQuality::Ai4kMaster,
            "enhanced",
        )
    } else {
        (
            LightingProfile::Ps2Authentic,
            WorldTextureQuality::OriginalPs2,
            "vanilla",
        )
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn setup_fps_flashlight(
    ctx: &RenderContext,
    env: &DrawEnvData,
    room_code: &str,
    cam_eye: Vec3,
    cam_tgt: Vec3,
    actor_pos: Vec3,
    outer_cos: f32,
    profile: LightingProfile,
    enhanced: bool,
) {
    let fl_dir = (cam_tgt - cam_eye).normalize();
    let view = Mat4::look_at_rh(cam_eye, cam_tgt, Vec3::NEG_Y);
    let (proj, inv_proj) = ctx.perspective_projection(55.0_f32.to_radians(), 25.0, 20_000.0);
    ctx.update_camera(proj * view, inv_proj, cam_eye);
    let darkness = evaluate_room_darkness(&RoomDarknessInput {
        packed_map_id: packed_map_id_from_draw_env(env),
        room_id: darkness_room_id_from_code(room_code),
        chapter: ShadowChapter::MainScenario,
        is_dark_room: true,
        has_flashlight: true,
        flashlight_on: true,
        flag_625_set: false,
        world_color_rgb: Some(env.effective_fog_color_rgb(true)),
        lighting_profile: profile,
    });
    let fl_bg = evaluate_ps2_flashlight_rgb(Some(env), 1.0, profile);
    let mut pool = CharacterLightPool::new();
    populate_common_character_lights(&mut pool, Some(env), true, Vec3::Z, &[], &[]);
    pool.frame_ctx = CharacterLightFrameContext {
        active: true,
        james_flashlight: Some(CharacterSpotSnapshot {
            position: cam_eye,
            direction: fl_dir,
            color: Vec3::from_array(env.flashlight_color),
            inner_cos: PS2_FLASHLIGHT_INNER_COS,
            outer_cos,
            near_mm: PS2_DEFAULT_FLASHLIGHT_NEAR_MM,
            far_mm: PS2_DEFAULT_FLASHLIGHT_FAR_MM,
        }),
        has_flashlight: true,
        is_day_outdoor: false,
        ..Default::default()
    };
    pool.update_reflections((cam_eye - actor_pos).normalize_or(Vec3::Z), Vec3::NEG_Y);
    let mut u = SpotlightUniforms {
        position: [cam_eye.x, cam_eye.y, cam_eye.z, 1.0],
        direction_inner: [fl_dir.x, fl_dir.y, fl_dir.z, PS2_FLASHLIGHT_INNER_COS],
        color_outer: [fl_bg[0], fl_bg[1], fl_bg[2], outer_cos],
        ambient_tint: [1.0, 1.0, 1.0, darkness.ambient_scale],
        fill_and_range: [
            0.0,
            PS2_DEFAULT_FLASHLIGHT_FAR_MM,
            darkness.flash_level,
            0.0,
        ],
        ..Default::default()
    };
    u.set_ps2_falloff(
        PS2_DEFAULT_FLASHLIGHT_NEAR_MM,
        PS2_DEFAULT_FLASHLIGHT_FAR_MM,
        false,
    );
    u.set_primary_spot_prescaled_2x(true);
    u.set_draw_env_constants(env, 0.0, darkness.flash_level, true, profile);
    ctx.update_spotlight(&u);
    ctx.update_gameplay_character_light_pool(Some((pool, true, false)));
    ctx.set_room_clear_color(true, Some([0, 0, 0, 0x7c]));
    ctx.update_clustered_lights(&[]);
    upload_room_fog(ctx, room_code, cam_eye.y, actor_pos.y, enhanced);
}

pub(super) fn print_x_jlight_ray_hits(
    label: &str,
    jl_raw: &ModelFile,
    jl_mat: Mat4,
    ray_orig: Vec3,
    ray_target: Vec3,
) {
    let dir = (ray_target - ray_orig).normalize();
    let target_t = (ray_target - ray_orig).length();
    let mut nearest_t = f32::INFINITY;
    let mut nearest_prim = 0usize;
    let mut hit_count = 0usize;
    let mut tris = Vec::new();
    for (pi, pr) in jl_raw.primitives.iter().enumerate() {
        let start = pr.start;
        let len = pr.length;
        if start + len > jl_raw.strip_indices.len() || len < 3 {
            continue;
        }
        tris.clear();
        for i in 0..(len - 2) {
            let i0 = jl_raw.strip_indices[start + i] as usize;
            let i1 = jl_raw.strip_indices[start + i + 1] as usize;
            let i2 = jl_raw.strip_indices[start + i + 2] as usize;
            if i0 == i1 || i1 == i2 || i0 == i2 {
                continue;
            }
            if i % 2 == 0 {
                tris.push((i0, i1, i2));
            } else {
                tris.push((i1, i0, i2));
            }
        }
        for &(i0, i1, i2) in &tris {
            let v0 = jl_mat.transform_point3(Vec3::from_array(jl_raw.vertices.positions[i0]));
            let v1 = jl_mat.transform_point3(Vec3::from_array(jl_raw.vertices.positions[i1]));
            let v2 = jl_mat.transform_point3(Vec3::from_array(jl_raw.vertices.positions[i2]));
            let e1 = v1 - v0;
            let e2 = v2 - v0;
            let h = dir.cross(e2);
            let a = e1.dot(h);
            if a.abs() < 1e-6 {
                continue;
            }
            let f = 1.0 / a;
            let s = ray_orig - v0;
            let u = f * s.dot(h);
            if !(0.0..=1.0).contains(&u) {
                continue;
            }
            let q = s.cross(e1);
            let v = f * dir.dot(q);
            if v < 0.0 || u + v > 1.0 {
                continue;
            }
            let t = f * e2.dot(q);
            if t > 0.0 {
                hit_count += 1;
                if t < nearest_t {
                    nearest_t = t;
                    nearest_prim = pi;
                }
            }
        }
    }
    let delta_mm = target_t - nearest_t;
    eprintln!(
        "[SH2-446] ray {label}: hits={hit_count}, target_t={target_t:.3}mm, nearest_x_jlight_t={nearest_t:.3}mm (prim={nearest_prim}), occludes_by={delta_mm:.3}mm"
    );
}

#[allow(clippy::too_many_arguments)]
pub(super) fn render_ap30_flare_comparison(
    ctx: &RenderContext,
    map_assets: &MapTierAssets,
    skel: &[SkeletalDrawItem<'_>],
    proj: Mat4,
    view: Mat4,
    flash_pos: Vec3,
    flash_dir: Vec3,
    label: &str,
) -> (Vec<u8>, Vec<u8>, u8, u8) {
    let vp = proj * view;
    let clip = vp * flash_pos.extend(1.0);
    let ndc = clip.truncate() / clip.w;
    let center_uv = [ndc.x * 0.5 + 0.5, 0.5 - ndc.y * 0.5];
    let prism_uvz = project_lens_flare_prism_uvz(flash_pos, vp);
    let mut quads = Vec::new();
    evaluate_ps2_lens_flare_4layer_into(
        &Ps2DirectionalLensFlareInput {
            light_pos_world: flash_pos,
            light_dir_world: flash_dir,
            color: Vec3::ONE,
            brightness_norm: 1.0,
        },
        view,
        proj,
        PROOF_W as f32 / PROOF_H as f32,
        1.0,
        &mut quads,
    );
    let gpu_center: Vec<GpuLensFlareQuad> = quads
        .iter()
        .map(|&q| GpuLensFlareQuad::from(q).with_center_depth(center_uv, ndc.z))
        .collect();
    let gpu_prism: Vec<GpuLensFlareQuad> = quads
        .iter()
        .map(|&q| GpuLensFlareQuad::from(q).with_prism_depth(center_uv, ndc.z, prism_uvz))
        .collect();
    ctx.update_lens_flares(&[]);
    ctx.render_scene(
        Some(&map_assets.gpu_map),
        Some(&map_assets.texture_bind_groups),
        skel,
    );
    let base_img = readback_ldr(ctx, &format!("{label}_base"));
    ctx.update_lens_flares(&gpu_center);
    ctx.render_scene(
        Some(&map_assets.gpu_map),
        Some(&map_assets.texture_bind_groups),
        skel,
    );
    let center_img = readback_ldr(ctx, &format!("{label}_center"));
    ctx.update_lens_flares(&gpu_prism);
    ctx.render_scene(
        Some(&map_assets.gpu_map),
        Some(&map_assets.texture_bind_groups),
        skel,
    );
    let prism_img = readback_ldr(ctx, &format!("{label}_prism"));

    // Negative control: push all 5 samples far behind geometry (`z = 0.001`) -> must discard 100%.
    let blocked_prism = [[0.5, 0.5, 0.001, 1.0]; 4];
    let gpu_blocked: Vec<GpuLensFlareQuad> = quads
        .iter()
        .map(|&q| GpuLensFlareQuad::from(q).with_prism_depth([0.5, 0.5], 0.001, blocked_prism))
        .collect();
    ctx.update_lens_flares(&gpu_blocked);
    ctx.render_scene(
        Some(&map_assets.gpu_map),
        Some(&map_assets.texture_bind_groups),
        skel,
    );
    let blocked_img = readback_ldr(ctx, &format!("{label}_blocked"));
    ctx.update_lens_flares(&[]);

    let c_diff = max_channel_diff(&base_img, &center_img);
    let p_diff = max_channel_diff(&base_img, &prism_img);
    let b_diff = max_channel_diff(&base_img, &blocked_img);
    eprintln!(
        "[SH2-446] {label}: quads={}, center_diff={c_diff}, prism_diff={p_diff}, blocked_diff={b_diff}",
        quads.len()
    );
    assert_eq!(b_diff, 0, "{label}: fully occluded prism must discard 100%");
    (center_img, prism_img, c_diff, p_diff)
}
