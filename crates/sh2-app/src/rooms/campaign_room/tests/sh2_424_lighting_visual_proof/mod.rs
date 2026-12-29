//! Layer 4 offscreen visual proof & diagnostic suite for `SH2-424`:
//! Covers all 10 playtest bundles across `ru25` (`red_taiketsu`), `ru21` (gameplay + `fire_agl`),
//! `bw01` (`bp_edi_1`), `ru49` (PS2 Rail + OTS), `ps09` (bookshelf shadow), and `hp137`
//! (James vs Maria lighting consistency) in both strict Vanilla PS2 (`Ps2Authentic`,
//! `ClassicPs2`, `OriginalPs2`) and Enhanced (`NativeEnhanced`, `EnhancedEditionSoft`,
//! `ModernVolumetric`, `Ai4kMaster`, `contact_gtao = true`, `aces_tonemapping = true`,
//! `clustered_lighting = true`, `brightness_level = 2`).

mod cutscenes;
mod gameplay;

use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;

use sh2_assets::formats::anm::{
    compute_skin_matrices_with_inv_into, evaluate_pose_into, interpolate_frames_into, parse_anm,
    AnimationFile,
};
use sh2_assets::formats::mdls::{parse_mdl, ModelFile};
use sh2_core::config::{FogQuality, LightingProfile, ShadowQualityMode, WorldTextureQuality};
use sh2_core::fog::{evaluate_stage_fog_with_fixes, room_id_from_stage_code, RoomFogContext};
use sh2_core::lighting::{
    darkness_room_id_from_code, evaluate_room_darkness, lookup_draw_env,
    packed_map_id_from_draw_env, RoomDarknessInput, ShadowChapter,
};
use sh2_renderer::fog::FogUniforms;
use sh2_renderer::post::{
    ps2_brightness_scale, PostUniforms, POST_FLAG_ACES_TONEMAP, POST_FLAG_PS2_LCG_NOISE,
};
use sh2_renderer::shadow::{ShadowCompositeMode, ShadowVolumeScratch, ShadowVolumeVertex};
use sh2_renderer::{GpuSkeletalMesh, RenderContext};

use crate::assets::ActiveDramaDemoSession;

pub(super) const PROOF_W: u32 = 640;
pub(super) const PROOF_H: u32 = 360;

pub(super) fn configure_proof_mode(ctx: &RenderContext, enhanced: bool) {
    let shadow_mode = if enhanced {
        ShadowQualityMode::EnhancedEditionSoft
    } else {
        ShadowQualityMode::ClassicPs2Stencil
    };
    ctx.set_contact_gtao_enabled(enhanced);
    ctx.set_clustered_lighting_enabled(enhanced);
    ctx.update_shadow_config(shadow_mode, 0.5, 1.0);
    ctx.set_soft_shadow_blur_enabled(true);
    ctx.set_shadow_composite_mode(ShadowCompositeMode::Multiplicative);
    ctx.set_shadow_blur_opacity(0.5);
    let mut flags = POST_FLAG_PS2_LCG_NOISE;
    if enhanced {
        flags |= POST_FLAG_ACES_TONEMAP;
    }
    ctx.update_post(&PostUniforms {
        grain_intensity: 0.0,
        exposure: ps2_brightness_scale(2),
        flags,
        ..Default::default()
    });
}

pub(super) fn upload_room_fog(
    ctx: &RenderContext,
    room: &str,
    cam_y: f32,
    ply_y: f32,
    enhanced: bool,
) {
    let fog_eval = evaluate_stage_fog_with_fixes(
        room,
        &RoomFogContext {
            room_id: room_id_from_stage_code(room),
            camera_pos_y_mm: cam_y,
            james_pos_y_mm: ply_y,
            ..Default::default()
        },
        enhanced,
    );
    let q = if enhanced {
        FogQuality::ModernVolumetric
    } else {
        FogQuality::ClassicPs2
    };
    let mut fog_u = FogUniforms::from_room_evaluation(&fog_eval, q, enhanced);
    fog_u.time = 0.0;
    ctx.update_fog(&fog_u);
}

pub(super) fn mean_luma(rgba: &[u8]) -> f32 {
    let sum: f64 = rgba
        .as_chunks::<4>()
        .0
        .iter()
        .map(|px| 0.299 * f64::from(px[0]) + 0.587 * f64::from(px[1]) + 0.114 * f64::from(px[2]))
        .sum();
    (sum / (rgba.len() / 4).max(1) as f64) as f32
}

pub(super) fn mean_luma_rect(rgba: &[u8], w: u32, rect: [u32; 4]) -> f32 {
    let [x0, y0, x1, y1] = rect;
    let mut sum = 0.0f64;
    let mut cnt = 0usize;
    for y in y0..y1 {
        for x in x0..x1 {
            let i = ((y * w + x) * 4) as usize;
            sum += 0.299 * f64::from(rgba[i])
                + 0.587 * f64::from(rgba[i + 1])
                + 0.114 * f64::from(rgba[i + 2]);
            cnt += 1;
        }
    }
    (sum / cnt.max(1) as f64) as f32
}

pub(super) fn skin_demo_actors(session: &mut ActiveDramaDemoSession) {
    let f = session
        .player
        .scene_frame
        .clamp(0.0, session.player.max_scene_frame());
    for (actor, asset_opt) in session
        .player
        .actors
        .iter()
        .zip(session.actor_assets.iter_mut())
    {
        let (true, Some(asset)) = (actor.visible, asset_opt) else {
            continue;
        };
        if asset.anm.frames.is_empty() {
            continue;
        }
        let (f0, f1, frac) = asset.anm.sample_span_at(actor.global_anm_frame(f));
        interpolate_frames_into(
            &asset.anm.frames[f0],
            &asset.anm.frames[f1],
            frac,
            &mut asset.frame_scratch_a,
        );
        evaluate_pose_into(
            &asset.model.parents,
            &asset.bind_locals,
            &asset.frame_scratch_a,
            &mut asset.pose_scratch,
        );
        compute_skin_matrices_with_inv_into(
            &asset.pose_scratch,
            &asset.model.inv_initial_matrices,
            &mut asset.skin_scratch,
        );
        let world_mat = actor.world_matrix_row_major();
        for m_skin in &mut asset.skin_scratch {
            let orig = *m_skin;
            for r in 0..4 {
                for col in 0..4 {
                    m_skin[r][col] = world_mat[r][0] * orig[0][col]
                        + world_mat[r][1] * orig[1][col]
                        + world_mat[r][2] * orig[2][col]
                        + world_mat[r][3] * orig[3][col];
                }
            }
        }
    }
}

pub(super) fn load_chr_asset(
    ctx: &RenderContext,
    data_dir: &Path,
    mdl_rel: &str,
    anm_rel: &str,
) -> Option<(
    GpuSkeletalMesh,
    Vec<Arc<wgpu::BindGroup>>,
    ModelFile,
    AnimationFile,
)> {
    let mdl_bytes = std::fs::read(data_dir.join(mdl_rel)).ok()?;
    let anm_bytes = std::fs::read(data_dir.join(anm_rel)).ok()?;
    let mut model = parse_mdl(&mdl_bytes).ok()?;
    let anm = parse_anm(&anm_bytes, model.bone_count, &model.parents).ok()?;
    let mut tids: Vec<u32> = model.textures.keys().copied().collect();
    tids.sort_unstable();
    let mut tid_to_slot = HashMap::new();
    let mut bgs = Vec::new();
    for tid in tids {
        let tex = &model.textures[&tid];
        if let Ok(rgba) = tex.to_rgba() {
            let slot = bgs.len() as u16;
            bgs.push(ctx.create_texture_bind_group(
                tex.width as u32,
                tex.height as u32,
                &rgba,
                Some(mdl_rel),
            ));
            tid_to_slot.insert(tid, slot);
        }
    }
    for pr in &mut model.primitives {
        if let Some(&slot) = tid_to_slot.get(&u32::from(pr.texture_index)) {
            pr.texture_index = slot;
        }
    }
    let name = Path::new(mdl_rel)
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or(mdl_rel);
    let gpu = GpuSkeletalMesh::from_model_named(
        &ctx.device,
        &ctx.skeletal_pipeline.bone_bind_group_layout,
        &ctx.skeletal_pipeline.material_bind_group_layout,
        &model,
        name,
    );
    Some((gpu, bgs, model, anm))
}

pub(super) fn skin_static_actor_at(
    model: &ModelFile,
    anm: &AnimationFile,
    frame: f32,
    pos: glam::Vec3,
    yaw_rad: f32,
) -> Vec<[[f32; 4]; 4]> {
    let bind_locals =
        sh2_assets::formats::anm::compute_bind_locals(&model.parents, &model.initial_matrices);
    let (f0, f1, frac) = anm.sample_span_at(frame);
    let mut frame_buf = anm.frames[f0].clone();
    let mut pose_buf = Vec::new();
    let mut skin_buf = Vec::new();
    interpolate_frames_into(&anm.frames[f0], &anm.frames[f1], frac, &mut frame_buf);
    evaluate_pose_into(&model.parents, &bind_locals, &frame_buf, &mut pose_buf);
    compute_skin_matrices_with_inv_into(&pose_buf, &model.inv_initial_matrices, &mut skin_buf);
    let world = glam::Mat4::from_translation(pos) * glam::Mat4::from_rotation_y(yaw_rad);
    let wm = world.transpose().to_cols_array_2d();
    for m_skin in &mut skin_buf {
        let orig = *m_skin;
        for r in 0..4 {
            for col in 0..4 {
                m_skin[r][col] = wm[r][0] * orig[0][col]
                    + wm[r][1] * orig[1][col]
                    + wm[r][2] * orig[2][col]
                    + wm[r][3] * orig[3][col];
            }
        }
    }
    skin_buf
}

#[allow(clippy::too_many_arguments)]
pub(super) fn upload_room_kg2_shadow_volume(
    ctx: &RenderContext,
    data_dir: &Path,
    room_code: &str,
    stage_id: i16,
    room_id: i16,
    is_spotlight: bool,
    light_dir: [f32; 3],
    spot_pos: [f32; 3],
    spot_outer_cos: f32,
    view_pos: [f32; 3],
    player_z_mm: f32,
    opacity: f32,
) -> usize {
    let prefix = &room_code[..2];
    let path = data_dir.join(format!("bg/{prefix}/{room_code}.kg2"));
    let Ok(bytes) = std::fs::read(&path) else {
        ctx.update_shadow_volumes(&[], &[], opacity);
        return 0;
    };
    let Ok(kg2) = sh2_assets::formats::kg::parse_kg(&bytes) else {
        ctx.update_shadow_volumes(&[], &[], opacity);
        return 0;
    };
    let mut verts: Vec<ShadowVolumeVertex> = Vec::new();
    let mut scratch = ShadowVolumeScratch::default();
    let shadow_off = sh2_renderer::shadow::ShadowOffWork::default();
    let l = glam::Vec3::from_array(light_dir).normalize_or(glam::Vec3::Y);
    let res = sh2_renderer::shadow::build_bg_kg2_shadow_volumes(
        &sh2_renderer::shadow::BgShadowBuildInput {
            kg2_maps: &[&kg2],
            stage_id,
            room_id,
            drama_demo_number: 0,
            demo_frame: 0.0,
            event_progress: 0,
            jms_spot_on: is_spotlight,
            is_spotlight,
            jms_x_mm: 0.0,
            jms_z_mm: player_z_mm,
            jms_yaw: 0.0,
            view_pos_mm: glam::Vec3::from_array(view_pos),
            light_pos_mm: glam::Vec3::from_array(spot_pos),
            light_dir: l,
            spot_outer_cos,
        },
        &shadow_off,
        &mut scratch,
        &mut verts,
    );
    let cnt = verts.len();
    ctx.update_shadow_volumes(&verts, &[], opacity);
    eprintln!(
        "[SH2-424] kg2 {room_code}: parts_extruded={} suppressed={} verts={cnt}",
        res.parts_extruded, res.parts_suppressed
    );
    cnt
}

pub(super) fn dark_env_and_profile(
    room_code: &str,
    area_prefix: &str,
    room_no: u16,
    flashlight_on: bool,
    enhanced: bool,
) -> (
    &'static sh2_core::lighting::DrawEnvData,
    sh2_core::lighting::RoomDarknessModulation,
    LightingProfile,
    WorldTextureQuality,
) {
    let profile = if enhanced {
        LightingProfile::NativeEnhanced
    } else {
        LightingProfile::Ps2Authentic
    };
    let quality = if enhanced {
        WorldTextureQuality::Ai4kMaster
    } else {
        WorldTextureQuality::OriginalPs2
    };
    let env = lookup_draw_env(area_prefix, room_no).expect("DrawEnvData");
    let darkness = evaluate_room_darkness(&RoomDarknessInput {
        packed_map_id: packed_map_id_from_draw_env(env),
        room_id: darkness_room_id_from_code(room_code),
        chapter: ShadowChapter::MainScenario,
        is_dark_room: true,
        has_flashlight: true,
        flashlight_on,
        flag_625_set: false,
        world_color_rgb: Some(env.effective_fog_color_rgb(true)),
        lighting_profile: profile,
    });
    (env, darkness, profile, quality)
}
