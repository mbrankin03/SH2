//! `SH2-434` Toluca Lake James-to-oar hand alignment headless `wgpu` visual & motion proof.
//!
//! Renders Before (`jms_boat.anm` unshifted) vs After (`jms_stg_lake.anm` `0x4e24` offset `+20`
//! with full 150-frame stroke loop & `YXZ` `SCRotZYXSwitch` rotation order) across all 4 stroke
//! phases (Catch `f=0`, Pull `f=45`, Finish `f=75`, Recovery `f=120`), plus 75 frames across the
//! full 150-frame rowing cycle when `SH2_434_DUMP_GIF_FRAMES=1` for 30 fps `ffmpeg` GIF proof.

use glam::{Mat3, Mat4, Vec3};
use sh2_assets::formats::anm::{
    compute_skin_matrices_with_inv_into, evaluate_pose_into, interpolate_frames_into, mat4_mul,
    AnimationFile,
};
use sh2_assets::formats::TextureLoader;
use sh2_core::boat::{sync_james_to_boat_pose, BoatRowMode, RowboatController, RowboatInput};
use sh2_core::campaign::{
    apply_post_cutscene_handoff, boat_anim_frame_range, james_boat_anim_frame_range,
    sample_clip_loop_frames, BOAT_ANM_REL_PATH, BOAT_MDL_REL_PATH, FLAG_LAKE_BOARDED_BOAT,
    JAMES_BOAT_ANM_REL_PATH, JAMES_BOAT_LEFT_HAND_POSE, JAMES_BOAT_RIGHT_HAND_POSE,
    LAKE_BOAT_ROW_START_POS_MM, LAKE_BOAT_ROW_START_YAW_RAD, STAGE_LAKE_ID,
};
use sh2_core::config::{FogQuality, WaterQualityMode};
use sh2_core::effects::{
    boatmask_world_matrix_from_row_major, water_base_uv_offset, water_dudv_uv_addition,
    water_room_profile, TolucaLakeWaterSim, FOREST_WATER_DEFAULT_SPOTLIGHT_RGB,
    LAKE_WATER_AMBIENT_RGBA, LAKE_WATER_GRID_SPACING_MM, LAKE_WATER_LIGHT_ALPHA,
    LAKE_WATER_LIGHT_BASE_RGB, LAKE_WATER_LIGHT_DIR, ROOM_TOWN_LAKE,
    WATER_SHORELINE_DEPTH_EXTERIOR_MM, WATER_WORLD_SCALE,
};
use sh2_core::event_camera::{EventCameraSystem, PostSequenceRestorePolicy};
use sh2_core::scenario::ScenarioKind;
use sh2_core::simulation::SimulationCore;
use sh2_renderer::fog::FogUniforms;
use sh2_renderer::water::ForestWaterUniforms;
use sh2_renderer::RenderContext;

use super::harness::{
    count_diff_pixels_gt, readback_ldr, save_preview_png_in_env_dir,
    setup_daytime_draw_env_lighting,
};
use crate::assets::{load_character_asset, CharacterAsset};

fn world_row_major_from_yxz(pos: Vec3, yaw: f32, pitch: f32, roll: f32) -> [[f32; 4]; 4] {
    // `SCRotZYXSwitch(_, 1)` -> `UpdateMatrix` (`SLUS_202.28` `0x0011d200`) +
    // `sceVu0RotMatrix` (`0x002089b0`): `R_y(yaw) * R_x(pitch) * R_z(roll)` (`EulerRot::YXZ`).
    let cols = Mat3::from_euler(glam::EulerRot::YXZ, yaw, pitch, roll).to_cols_array_2d();
    [
        [cols[0][0], cols[1][0], cols[2][0], pos.x],
        [cols[0][1], cols[1][1], cols[2][1], pos.y],
        [cols[0][2], cols[1][2], cols[2][2], pos.z],
        [0.0, 0.0, 0.0, 1.0],
    ]
}

fn skin_clip_loop(
    asset: &mut CharacterAsset,
    anm: &AnimationFile,
    start: u32,
    end: u32,
    local_frame: f32,
    world_mat: [[f32; 4]; 4],
) {
    let (f0, f1, frac) = sample_clip_loop_frames(start, end, local_frame, anm.frames.len());
    interpolate_frames_into(
        &anm.frames[f0],
        &anm.frames[f1],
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
    for m in &mut asset.skin_scratch {
        *m = mat4_mul(world_mat, *m);
    }
}

fn configure_lake_env(ctx: &RenderContext, lake_sim: &mut TolucaLakeWaterSim) {
    let fog = FogUniforms {
        fog_color: [70.0 / 255.0, 70.0 / 255.0, 70.0 / 255.0, 1.0],
        fog_near: 3_000.0,
        fog_far: 5_500.0,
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

    let origin = lake_sim.grid_origin_mm(false);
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
        params: [3_000.0, 5_500.0, 0.0, 0.75],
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
    ctx.update_toluca_water(u, lake_sim.heights_mm(), false);
}

#[test]
fn sh2_434_render_rowing_hand_alignment_visual_proof() {
    let resolver = sh2_assets::AssetPathResolver::resolve();
    if !resolver.data_dir.join("chr/jms/jms_stg_lake.anm").exists() {
        return;
    }
    let Some(mut ctx) = RenderContext::new_headless(sh2_renderer::RendererConfig {
        width: 1280,
        height: 720,
        ..Default::default()
    }) else {
        return;
    };

    let tex_loader = TextureLoader::new(&resolver.data_dir, resolver.sh2e_dir.as_deref());
    if let Ok(bm) = tex_loader.load_texture_for_quality("pic/effect/boatmask.tbn2", false, false) {
        ctx.upload_boatmask_texture(&bm.rgba, bm.width as u32, bm.height as u32);
    }

    let mut boat_asset = load_character_asset(
        &ctx,
        "Rowboat",
        &[BOAT_MDL_REL_PATH],
        &[BOAT_ANM_REL_PATH],
        sh2_core::config::WorldTextureQuality::OriginalPs2,
    )
    .expect("boat asset");
    // Stage 38 live gameplay uses 41-bone `lll_jms.mdl` (`CharaDataLoadStage` `0x00235fe0`,
    // `Event/chara_data_load.c:203-210`), matching `jms_stg_lake.anm`'s 41-bone skeleton and
    // carrying the `pose_index = 5` / `0x10` closed oar-grip fist submeshes (`PlayerCheckModelParts`
    // `SLUS_202.28` `0x001098d0` / `sh2pc.exe` `FUN_0052fa50`).
    let mut james_after = load_character_asset(
        &ctx,
        "James Lake",
        &["data/chr/jms/lll_jms.mdl"],
        &[JAMES_BOAT_ANM_REL_PATH],
        sh2_core::config::WorldTextureQuality::OriginalPs2,
    )
    .expect("james jms_stg_lake asset");
    james_after
        .gpu_mesh
        .set_right_hand_pose(JAMES_BOAT_RIGHT_HAND_POSE);
    james_after
        .gpu_mesh
        .set_left_hand_pose(JAMES_BOAT_LEFT_HAND_POSE);
    let mut james_before = load_character_asset(
        &ctx,
        "James Legacy Boat",
        &["data/chr/jms/lll_jms.mdl"],
        &["data/chr/jms/jms_boat.anm"],
        sh2_core::config::WorldTextureQuality::OriginalPs2,
    )
    .expect("james legacy jms_boat asset");
    james_before
        .gpu_mesh
        .set_right_hand_pose(sh2_core::JAMES_EMPTY_RIGHT_HAND_POSE);
    james_before
        .gpu_mesh
        .set_left_hand_pose(sh2_core::JAMES_EMPTY_LEFT_HAND_POSE);

    // Step live rowing simulation so camera tracks the boat identically to live Stage 38 gameplay.
    let mut sim = SimulationCore::new(ScenarioKind::LetterFromSilentHeaven);
    sim.scenario.current_stage = STAGE_LAKE_ID;
    sim.scenario.current_room = "cd01".to_string();
    sim.scenario.flags.set(FLAG_LAKE_BOARDED_BOAT, true);
    sim.camera.load_room_cam("cd01", false);
    sim.rowboat = RowboatController::new(
        Vec3::from_array(LAKE_BOAT_ROW_START_POS_MM),
        LAKE_BOAT_ROW_START_YAW_RAD,
    );
    let mut ev_cam = EventCameraSystem::new();
    apply_post_cutscene_handoff(
        &mut sim,
        &mut ev_cam,
        Some(LAKE_BOAT_ROW_START_POS_MM),
        Some(LAKE_BOAT_ROW_START_YAW_RAD),
        PostSequenceRestorePolicy::ReevaluateAtPlayerPose,
    );
    let mut lake_sim = TolucaLakeWaterSim::new();
    let mut row_in = RowboatInput {
        left_trigger: 1.0,
        right_trigger: 1.0,
        enable_analog_trigger_rowing: true,
        full_power_mode: true,
        current_boat_anim_id: 0x20,
        ..Default::default()
    };
    for _ in 0..180 {
        row_in.current_boat_anim_id = sim.rowboat.oar_anim_frame.floor() as i16;
        let out = sim
            .rowboat
            .tick_full(&row_in, Some(&mut sim.scenario.playing_info), true);
        sim.tick_boat_camera_and_clock(out.james_sync.position, out.james_sync.yaw);
        lake_sim.step(
            1.0 / 60.0,
            [out.james_sync.position.x, out.james_sync.position.z],
            false,
        );
    }

    let snap = sim.camera.curr_snapshot;
    let view = Mat4::look_at_rh(snap.eye, snap.target, Vec3::NEG_Y);
    let (proj, inv_proj) = ctx.perspective_projection(snap.fov_y, 50.0, 7_500.0);
    ctx.update_camera(proj * view, inv_proj, snap.eye);
    setup_daytime_draw_env_lighting(&ctx, "CD", 0, snap.eye, snap.target);
    configure_lake_env(&ctx, &mut lake_sim);
    ctx.disable_lighthouse_beacon();

    let boat_anm = boat_asset.anm.clone();
    let jms_after_anm = james_after.anm.clone();
    let jms_before_anm = james_before.anm.clone();
    let (b_start, b_end) = boat_anim_frame_range(Some(BoatRowMode::Both));
    let (j_start, j_end) = james_boat_anim_frame_range(BoatRowMode::Both);

    let render_pair = |boat: &mut CharacterAsset,
                       james: &mut CharacterAsset,
                       james_anm: &AnimationFile,
                       j_s: u32,
                       j_e: u32,
                       stroke_f: f32|
     -> Vec<u8> {
        let j_sync = sync_james_to_boat_pose(
            sim.rowboat.position,
            sim.rowboat.yaw,
            sim.rowboat.pitch,
            sim.rowboat.roll,
            stroke_f,
            sim.rowboat.anim_speed_q12,
        );
        let mat = world_row_major_from_yxz(j_sync.position, j_sync.yaw, j_sync.pitch, j_sync.roll);
        skin_clip_loop(boat, &boat_anm, b_start, b_end, stroke_f, mat);
        if let Some(b0) = boat.pose_scratch.first() {
            ctx.update_boatmask(boatmask_world_matrix_from_row_major(&mat, b0));
        }
        skin_clip_loop(james, james_anm, j_s, j_e, j_sync.anim_frame, mat);
        ctx.render_scene_multi_map(
            &[],
            &[
                (
                    &boat.gpu_mesh,
                    &boat.skin_scratch,
                    Some(&boat.texture_bind_groups),
                ),
                (
                    &james.gpu_mesh,
                    &james.skin_scratch,
                    Some(&james.texture_bind_groups),
                ),
            ],
        );
        readback_ldr(&ctx, "sh2_434_row")
    };

    // 4 key stroke phases across the full 150-frame rowing cycle (Catch, Pull, Finish, Recovery)
    for (label, frame) in [
        ("catch_f0", 0.0_f32),
        ("pull_f45", 45.0_f32),
        ("finish_f75", 75.0_f32),
        ("recovery_f120", 120.0_f32),
    ] {
        let before_img = render_pair(
            &mut boat_asset,
            &mut james_before,
            &jms_before_anm,
            0,
            149,
            frame,
        );
        save_preview_png_in_env_dir(
            "SH2_PREVIEW_OUT",
            &format!("sh2_434_before_{label}.png"),
            &before_img,
            1280,
            720,
        );

        let after_img = render_pair(
            &mut boat_asset,
            &mut james_after,
            &jms_after_anm,
            j_start,
            j_end,
            frame,
        );
        save_preview_png_in_env_dir(
            "SH2_PREVIEW_OUT",
            &format!("sh2_434_after_{label}.png"),
            &after_img,
            1280,
            720,
        );

        assert!(
            count_diff_pixels_gt(&before_img, &after_img, 4) > 500,
            "Phase {label}: jms_stg_lake.anm must visibly differ from drifted legacy jms_boat.anm"
        );
    }

    // Optional 75-frame full-stroke motion dump (2.5s @ 30 fps looping GIF)
    if std::env::var("SH2_434_DUMP_GIF_FRAMES").as_deref() == Ok("1") {
        for idx in 0..75u32 {
            let stroke_f = (idx as f32) * 2.0;
            let frame_img = render_pair(
                &mut boat_asset,
                &mut james_after,
                &jms_after_anm,
                j_start,
                j_end,
                stroke_f,
            );
            save_preview_png_in_env_dir(
                "SH2_PREVIEW_OUT",
                &format!("sh2_434_gif_frames/f_{idx:03}.png"),
                &frame_img,
                1280,
                720,
            );
        }
    }
}
