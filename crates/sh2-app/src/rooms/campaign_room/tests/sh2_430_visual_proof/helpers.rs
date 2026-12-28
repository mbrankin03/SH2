//! Shared skeletal bundle loading and `DrawEnvData` lighting/camera setup helpers for
//! `SH2-430` Layer 4 visual proof tests.

use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;

use glam::{Mat4, Vec3};
use sh2_assets::formats::anm::{
    compute_bind_locals, compute_skin_matrices_with_inv, evaluate_pose, mat4_mul, parse_anm,
    AnimationFile,
};
use sh2_assets::formats::cld::parse_cld;
use sh2_assets::formats::mdls::{parse_mdl, ModelFile};
use sh2_core::collision::CollisionWorld;
use sh2_core::config::{FogQuality, LightingProfile};
use sh2_core::fog::{
    evaluate_stage_fog_for_scenario, is_fog_room_stage_code, room_id_from_stage_code,
    RoomFogContext,
};
use sh2_core::lighting::resolve_room_draw_env_and_night_mode;
use sh2_core::scenario::ScenarioKind;
use sh2_renderer::fog::FogUniforms;
use sh2_renderer::light::{ParallelLightParams, SpotlightUniforms};
use sh2_renderer::{GpuSkeletalMesh, RenderContext};

use super::super::harness::setup_classic_ps2_fog;

pub(super) struct SkeletalBundle {
    pub(super) gpu: GpuSkeletalMesh,
    pub(super) bgs: Vec<Arc<wgpu::BindGroup>>,
    model: ModelFile,
    pub(super) anm: AnimationFile,
    bind_locals: Vec<[[f32; 4]; 4]>,
}

impl SkeletalBundle {
    pub(super) fn load(
        ctx: &RenderContext,
        data_dir: &Path,
        mdl_rel: &str,
        anm_rel: &str,
    ) -> Option<Self> {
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
        let bind_locals = compute_bind_locals(&model.parents, &model.initial_matrices);
        let gpu = ctx.compile_skeletal_mesh(&model);
        Some(Self {
            gpu,
            bgs,
            model,
            anm,
            bind_locals,
        })
    }

    pub(super) fn skin_at(&self, frame: usize, pos: Vec3, yaw: f32) -> Vec<[[f32; 4]; 4]> {
        let f = frame.min(self.anm.frames.len().saturating_sub(1));
        let pose = evaluate_pose(&self.model.parents, &self.bind_locals, &self.anm.frames[f]);
        let mut skin = compute_skin_matrices_with_inv(&pose, &self.model.inv_initial_matrices);
        let (sy, cy) = yaw.sin_cos();
        // Row-major world transform `T(pos) * Ry(yaw)` mapping local `+Z` to `(sin(yaw), 0, cos(yaw))`.
        let world = [
            [cy, 0.0, sy, pos.x],
            [0.0, 1.0, 0.0, pos.y],
            [-sy, 0.0, cy, pos.z],
            [0.0, 0.0, 0.0, 1.0],
        ];
        for m in &mut skin {
            *m = mat4_mul(world, *m);
        }
        skin
    }
}

pub(super) fn load_cld(data_dir: &Path, rel: &str) -> CollisionWorld {
    let bytes = std::fs::read(data_dir.join(rel)).expect("read cld");
    CollisionWorld::from_cld(&parse_cld(&bytes).expect("parse cld"))
}

pub(super) fn set_cam_and_spot(ctx: &RenderContext, eye: Vec3, tgt: Vec3, room_id: u32) {
    let view = Mat4::look_at_rh(eye, tgt, Vec3::NEG_Y);
    let (proj, inv_proj) = ctx.perspective_projection(48.0_f32.to_radians(), 100.0, 20_000.0);
    ctx.update_camera(proj * view, inv_proj, eye);
    let fwd = (tgt - eye).normalize_or(Vec3::Z);
    ctx.update_spotlight(&SpotlightUniforms {
        position: [eye.x, eye.y, eye.z, 1.0],
        direction_inner: [fwd.x, fwd.y, fwd.z, 0.85],
        color_outer: [2.0, 1.95, 1.85, 0.45],
        fill_and_range: [0.38, 12_000.0, 1.0, 0.0],
        ambient_tint: [0.9, 0.88, 0.85, 1.0],
        ..Default::default()
    });
    setup_classic_ps2_fog(ctx, room_id);
}

pub(super) fn set_proof_lit_cam(
    ctx: &RenderContext,
    eye: Vec3,
    tgt: Vec3,
    stage_prefix: &str,
    room_no: u16,
    room_code: &str,
) {
    let (draw_env, is_night) = resolve_room_draw_env_and_night_mode(
        stage_prefix,
        room_no,
        room_code,
        false,
        ScenarioKind::LetterFromSilentHeaven,
        LightingProfile::Ps2Authentic,
    );
    let view = Mat4::look_at_rh(eye, tgt, Vec3::NEG_Y);
    let far_clip = draw_env
        .map(|e| e.effective_far_clip_mm(false).max(15_000.0))
        .unwrap_or(20_000.0);
    let (proj, inv_proj) = ctx.perspective_projection(50.0_f32.to_radians(), 100.0, far_clip);
    ctx.update_camera(proj * view, inv_proj, eye);
    let fwd = (tgt - eye).normalize_or(Vec3::Z);
    let mut spot = SpotlightUniforms::default();
    if let Some(env) = draw_env {
        let clear =
            env.effective_clear_color_rgba(is_night, false, is_fog_room_stage_code(room_code));
        ctx.set_room_clear_color(is_night, Some(clear));
        let parallels: [ParallelLightParams; 3] = std::array::from_fn(|i| {
            let dl = env.directional_lights[i];
            ParallelLightParams {
                direction: dl.direction,
                color: dl.color,
                enabled: dl.color[0] > 1e-4 || dl.color[1] > 1e-4 || dl.color[2] > 1e-4,
            }
        });
        spot.set_parallel_lights(&parallels);
        spot.set_draw_env_constants(&env, 0.0, 0.0, is_night, LightingProfile::Ps2Authentic);
    } else {
        ctx.set_room_clear_color(false, Some([8, 8, 10, 255]));
    }
    spot.position = [eye.x, eye.y, eye.z, 1.0];
    spot.direction_inner = [fwd.x, fwd.y, fwd.z, 0.80];
    spot.color_outer = [1.8, 1.75, 1.70, 0.45];
    spot.fill_and_range = [0.40, 12_000.0, 1.0, 0.0];
    ctx.update_spotlight(&spot);
    let fog_eval = evaluate_stage_fog_for_scenario(
        room_code,
        &RoomFogContext {
            room_id: room_id_from_stage_code(room_code),
            james_pos_y_mm: tgt.y,
            camera_pos_y_mm: eye.y,
            flashlight_on: true,
            extended_observation_deck_range: false,
            is_night_time_of_day: is_night,
        },
        ScenarioKind::LetterFromSilentHeaven,
        false,
    );
    let fog_u = FogUniforms::from_room_evaluation(&fog_eval, FogQuality::ClassicPs2, false);
    ctx.update_fog(&fog_u);
}
