//! Shared headless `wgpu` rendering, skinning, fog, water, and boatmask helpers for `SH2-428`.

use glam::{Mat3, Vec3};
use sh2_assets::formats::anm::{
    compute_skin_matrices_with_inv_into, evaluate_pose_into, interpolate_frames_into, mat4_mul,
    AnimationFile,
};
use sh2_core::config::{FogQuality, WaterQualityMode};
use sh2_core::effects::{
    boatmask_world_matrix_from_row_major, water_base_uv_offset, water_dudv_uv_addition,
    water_room_profile, TolucaLakeWaterSim, FOREST_WATER_DEFAULT_SPOTLIGHT_RGB,
    LAKE_WATER_AMBIENT_RGBA, LAKE_WATER_GRID_SPACING_MM, LAKE_WATER_LIGHT_ALPHA,
    LAKE_WATER_LIGHT_BASE_RGB, LAKE_WATER_LIGHT_DIR, ROOM_TOWN_LAKE,
    WATER_SHORELINE_DEPTH_EXTERIOR_MM, WATER_WORLD_SCALE,
};
use sh2_renderer::fog::FogUniforms;
use sh2_renderer::water::ForestWaterUniforms;
use sh2_renderer::{MapDrawItem, RenderContext, SkeletalDrawItem};

use super::super::harness::{
    readback_ldr, save_preview_png_in_env_dir, setup_daytime_draw_env_lighting,
};
use crate::assets::{ActiveDramaDemoSession, CharacterAsset};

pub(super) fn skin_cutscene_actors(session: &mut ActiveDramaDemoSession) {
    let scene_frame = session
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
        let actor_frame = actor.global_anm_frame(scene_frame);
        let (f0, f1, frac) = asset.anm.sample_span_at(actor_frame);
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
            *m_skin = mat4_mul(world_mat, *m_skin);
        }
    }
}

pub(super) fn update_boatmask_from_asset(
    ctx: &RenderContext,
    asset: &CharacterAsset,
    world_mat: [[f32; 4]; 4],
) {
    if let Some(bone0) = asset.pose_scratch.first() {
        ctx.update_boatmask(boatmask_world_matrix_from_row_major(&world_mat, bone0));
    } else {
        ctx.disable_boatmask();
    }
}

pub(super) fn configure_cd01_fog(ctx: &RenderContext, near: f32, far: f32) {
    let fog = FogUniforms {
        fog_color: [70.0 / 255.0, 70.0 / 255.0, 70.0 / 255.0, 1.0],
        fog_near: near,
        fog_far: far,
        density: 1.0,
        ..FogUniforms::from_room_evaluation(
            &sh2_core::fog::evaluate_room_fog_with_fixes(
                &sh2_core::fog::RoomFogContext {
                    room_id: ROOM_TOWN_LAKE,
                    ..Default::default()
                },
                false,
            ),
            FogQuality::ClassicPs2,
            false,
        )
    };
    ctx.update_fog(&fog);
}

pub(super) fn upload_lake_water(
    ctx: &RenderContext,
    sim: &mut TolucaLakeWaterSim,
    in_demo: bool,
    near: f32,
    far: f32,
) {
    let origin = sim.grid_origin_mm(in_demo);
    let profile = water_room_profile(ROOM_TOWN_LAKE, 0);
    let (dudv_scale, dudv_spec_scale, spec_mult, spec_uv_mult, shore_mm) = match profile {
        Some(p) => (
            p.dudv_scale,
            p.dudv_spec_scale,
            p.spec_mult,
            p.spec_uv_mult,
            p.shoreline_depth_mm,
        ),
        None => (0.005, 0.04, 0.07, 1.0, WATER_SHORELINE_DEPTH_EXTERIOR_MM),
    };
    let base_uv_off = water_base_uv_offset(ROOM_TOWN_LAKE, 0, 1_500, [origin[0], origin[2]]);
    let u = ForestWaterUniforms {
        origin_spacing: [origin[0], origin[1], origin[2], LAKE_WATER_GRID_SPACING_MM],
        light_dir: [
            LAKE_WATER_LIGHT_DIR[0],
            LAKE_WATER_LIGHT_DIR[1],
            LAKE_WATER_LIGHT_DIR[2],
            0.0,
        ],
        light_rgba: [
            FOREST_WATER_DEFAULT_SPOTLIGHT_RGB[0] * LAKE_WATER_LIGHT_BASE_RGB[0],
            FOREST_WATER_DEFAULT_SPOTLIGHT_RGB[1] * LAKE_WATER_LIGHT_BASE_RGB[1],
            FOREST_WATER_DEFAULT_SPOTLIGHT_RGB[2] * LAKE_WATER_LIGHT_BASE_RGB[2],
            LAKE_WATER_LIGHT_ALPHA,
        ],
        ambient_rgba: LAKE_WATER_AMBIENT_RGBA,
        fog_color: [70.0 / 255.0, 70.0 / 255.0, 70.0 / 255.0, 1.0],
        params: [near, far, 0.0, 0.75],
        enhance_params: [
            WaterQualityMode::ClassicPs2.shader_mode(),
            water_dudv_uv_addition(1_500),
            dudv_scale,
            dudv_spec_scale,
        ],
        caustics_and_shore: [spec_mult, spec_uv_mult, shore_mm, 0.0],
        base_uv_offset: [base_uv_off[0], base_uv_off[1], WATER_WORLD_SCALE, 0.0],
        ..ForestWaterUniforms::default()
    };
    ctx.update_toluca_water(u, sim.heights_mm(), false);
}

pub(super) fn world_row_major_from_yxz(
    pos: Vec3,
    yaw: f32,
    pitch: f32,
    roll: f32,
) -> [[f32; 4]; 4] {
    let cols = Mat3::from_euler(glam::EulerRot::YXZ, yaw, pitch, roll).to_cols_array_2d();
    [
        [cols[0][0], cols[1][0], cols[2][0], pos.x],
        [cols[0][1], cols[1][1], cols[2][1], pos.y],
        [cols[0][2], cols[1][2], cols[2][2], pos.z],
        [0.0, 0.0, 0.0, 1.0],
    ]
}

pub(super) fn skin_asset_at_frame(
    asset: &mut CharacterAsset,
    anm: &AnimationFile,
    frame: f32,
    world_mat: [[f32; 4]; 4],
) {
    let n = anm.frames.len();
    let f0 = (frame.floor() as usize) % n;
    let f1 = (f0 + 1) % n;
    interpolate_frames_into(
        &anm.frames[f0],
        &anm.frames[f1],
        frame.fract(),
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
    for m in &mut asset.skin_scratch {
        *m = mat4_mul(world_mat, *m);
    }
}

pub(super) fn render_boat1_frame(
    ctx: &RenderContext,
    session: &mut ActiveDramaDemoSession,
    lake_sim: &mut TolucaLakeWaterSim,
    b_idx: usize,
    frame: f32,
    out_name: &str,
) {
    session.player.seek_to_frame(frame, false);
    skin_cutscene_actors(session);
    if let Some(ref b_asset) = session.actor_assets[b_idx] {
        update_boatmask_from_asset(
            ctx,
            b_asset,
            session.player.actors[b_idx].world_matrix_row_major(),
        );
    }
    let cam = &session.player.camera;
    let cv = cam.view_matrix();
    let (cp, cip) = ctx.perspective_projection(cam.fov_y_radians, 50.0, 7_500.0);
    ctx.update_camera(cp * cv, cip, cam.eye);
    setup_daytime_draw_env_lighting(ctx, "CD", 0, cam.eye, cam.interest);
    configure_cd01_fog(ctx, 3_000.0, 5_500.0);
    upload_lake_water(ctx, lake_sim, true, 3_000.0, 5_500.0);
    ctx.disable_lighthouse_beacon();
    let mut m_items = Vec::new();
    if let Some(ref gm) = session.stage_gpu_map {
        m_items.push(MapDrawItem::new(
            gm.as_ref(),
            session.stage_texture_bind_groups.as_deref(),
        ));
    }
    let actors: Vec<SkeletalDrawItem<'_>> = session
        .player
        .actors
        .iter()
        .zip(session.actor_assets.iter())
        .filter_map(|(a, opt)| {
            let asset = opt.as_ref().filter(|_| a.visible)?;
            (!asset.skin_scratch.is_empty()).then_some((
                &asset.gpu_mesh,
                asset.skin_scratch.as_slice(),
                Some(asset.texture_bind_groups.as_slice()),
            ))
        })
        .collect();
    ctx.render_scene_multi_map(&m_items, &actors);
    let img = readback_ldr(ctx, "sh2_428_boat1");
    save_preview_png_in_env_dir("SH2_PREVIEW_OUT", out_name, &img, 1280, 720);
}
