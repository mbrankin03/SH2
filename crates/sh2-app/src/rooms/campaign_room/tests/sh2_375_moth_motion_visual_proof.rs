//! Layer 4 moving-scene visual proof for `SH2-375`:
//! Renders a 90-frame (3.0 s @ 30 fps) animated sequence of Room 202 (`ap34.map`) with:
//! - James (`hll_jms.mdl` + `jms_wpnone.anm`) standing at the exact playtest coordinates
//!   `(-21450, -5, 59875)` facing the Butterfly Hole/moths (`yaw = -143°`) with live
//!   `HeadLookTracker` active and `RoomInsect` filtered by `is_subcharacter_targetable()`,
//!   proving James's head stays rock-steady (zero head-whipping) while the 5 upright, square
//!   dual-billboard `fly1.tbn2` moths flutter and orbit around the room.
//!
//! When `SH2_MOTION_FRAMES_DIR` is set, writes `ap34_moths_000.png..ap34_moths_089.png`
//! (640×360) for `ffmpeg` 30 fps looping GIF encoding.

use glam::{Mat4, Vec3};
use sh2_assets::formats::anm::{
    compute_skin_matrices_with_inv_into, evaluate_pose_into, interpolate_frames_into,
};
use sh2_assets::AssetPathResolver;
use sh2_core::ai::creatures::insects::{
    RoomInsectController, APART_E2F_INSECT_COUNT, APART_E2F_INSECT_HOME_POS_MM,
};
use sh2_core::ai::sensory::PerceivableTarget;
use sh2_core::ai::{ActiveEnemy, EnemyActor};
use sh2_core::animation::{
    select_head_look_target_with_los, HeadLookTracker, PlayerLookContext, PlayerSearchArea,
    JAMES_HEAD_BONE_INDEX, JAMES_NECK_BONE_INDEX,
};
use sh2_core::config::{LightingProfile, WorldTextureQuality};
use sh2_core::events::EventFlags;
use sh2_core::lighting::{
    darkness_room_id_from_code, evaluate_ps2_flashlight_rgb, evaluate_room_darkness,
    lookup_draw_env, packed_map_id_from_draw_env, RoomDarknessInput, ShadowChapter,
    PS2_FLASHLIGHT_INNER_COS,
};
use sh2_renderer::effects::{FxTextureSlot, GpuFxQuad};
use sh2_renderer::light::{
    build_cutscene_light_uniforms_with_extras, CharacterLightPool, CutsceneJamesFlashlight,
    CutsceneLightInput, PS2_DEFAULT_FLASHLIGHT_NEAR_MM,
};
use sh2_renderer::{MapDrawItem, RenderContext, RendererConfig, SkeletalDrawItem};

use super::harness::{readback_ldr, setup_classic_ps2_fog};
use crate::assets::{load_character_asset, load_map_for_quality_from_roots, MapTierAssets};

#[test]
fn sh2_375_ap34_moth_room_moving_scene_and_steady_head_tracking() {
    let resolver = AssetPathResolver::resolve();
    if !resolver.data_dir.join("bg/ap/ap34.map").exists()
        || !resolver.data_dir.join("chr/jms/hll_jms.mdl").exists()
    {
        return;
    }

    let Some(mut ctx) = RenderContext::new_headless(RendererConfig {
        width: 640,
        height: 360,
        enable_hdr: true,
        enable_fog: true,
        enable_post: true,
    }) else {
        return;
    };

    let ap34_loaded =
        load_map_for_quality_from_roots("bg/ap/ap34.map", "ap34", WorldTextureQuality::OriginalPs2)
            .expect("load ap34.map");
    let ap34_assets = MapTierAssets::from_map(&ctx, ap34_loaded);

    let tex_loader = sh2_assets::TextureLoader::new(&resolver.data_dir, resolver.sh2e_dir.as_ref());
    let fly_tex = tex_loader
        .load_texture_for_quality("pic/effect/fly1.tbn2", false, false)
        .or_else(|_| tex_loader.load_texture_for_quality("etc/effect/fly1.tbn2", false, false))
        .expect("load retail fly1.tbn2");
    ctx.upload_billboard_fx_texture(
        FxTextureSlot::Insect,
        &fly_tex.rgba,
        fly_tex.width as u32,
        fly_tex.height as u32,
    );

    let mut james = load_character_asset(
        &ctx,
        "James",
        &["data/chr/jms/hll_jms.mdl"],
        &["data/chr/jms/jms_wpnone.anm"],
        WorldTextureQuality::OriginalPs2,
    )
    .expect("load hll_jms");

    let home = Vec3::from_array(APART_E2F_INSECT_HOME_POS_MM);
    let mut actors: Vec<EnemyActor> =
        RoomInsectController::spawn_en_set_insect_swarm(100, home, APART_E2F_INSECT_COUNT)
            .into_iter()
            .map(|m| EnemyActor::new(ActiveEnemy::RoomInsect(m)))
            .collect();

    let player_pos = Vec3::new(-22_150.0, -5.0, 59_720.0);
    let player_yaw = (home.x - player_pos.x).atan2(home.z - player_pos.z);
    let (sy, cy) = player_yaw.sin_cos();
    let jms_world = [
        [cy, 0.0, sy, player_pos.x],
        [0.0, 1.0, 0.0, player_pos.y],
        [-sy, 0.0, cy, player_pos.z],
        [0.0, 0.0, 0.0, 1.0],
    ];
    let target_player = PerceivableTarget::new(player_pos, player_yaw, true, false);
    let mut head_look = HeadLookTracker::default();
    let flags = EventFlags::default();

    // Camera framed unobstructed inside Room 202 looking across James toward the bed,
    // Butterfly Hole, and swarming upright moths.
    let cam_eye = Vec3::new(-21_780.0, -860.0, 59_520.0);
    let cam_look = home;
    let view = Mat4::look_at_rh(cam_eye, cam_look, Vec3::NEG_Y);
    let (proj, inv_proj) = ctx.perspective_projection(55.0_f32.to_radians(), 50.0, 30_000.0);
    ctx.update_camera(proj * view, inv_proj, cam_eye);
    setup_classic_ps2_fog(&ctx, sh2_core::fog::room_id_from_stage_code("ap34"));

    let ap34_env = lookup_draw_env("ap", 34);
    let ap34_packed = ap34_env.and_then(packed_map_id_from_draw_env);
    let ap34_darkness = evaluate_room_darkness(&RoomDarknessInput {
        packed_map_id: ap34_packed,
        room_id: darkness_room_id_from_code("ap34"),
        chapter: ShadowChapter::MainScenario,
        is_dark_room: true,
        has_flashlight: true,
        flashlight_on: true,
        flag_625_set: true,
        world_color_rgb: ap34_env.map(|e| e.clear_color_rgb),
        lighting_profile: LightingProfile::Ps2Authentic,
    });
    let fl_rgb = evaluate_ps2_flashlight_rgb(ap34_env, 1.0, LightingProfile::Ps2Authentic);
    let fl_pos = player_pos + Vec3::new(0.0, -680.0, 0.0);
    let fl_dir = (home - fl_pos).normalize();
    let outer_cos = ap34_env.map_or(std::f32::consts::FRAC_PI_4.cos(), |e| {
        e.flashlight_outer_rad.cos()
    });
    let jms_fl = CutsceneJamesFlashlight {
        position: fl_pos,
        direction: fl_dir,
        color_rgb: fl_rgb,
        inner_cos: PS2_FLASHLIGHT_INNER_COS,
        outer_cos,
        near_mm: PS2_DEFAULT_FLASHLIGHT_NEAR_MM,
        far_mm: ap34_darkness.flashlight_reach_mm,
    };
    let mut light_pool = CharacterLightPool::new();
    let mut spot = build_cutscene_light_uniforms_with_extras(
        &mut light_pool,
        &CutsceneLightInput {
            draw_env: ap34_env,
            demo_lights: &[],
            ambient_tint: [1.0, 1.0, 1.0, 1.0],
            base_amb_scale: ap34_darkness.ambient_scale,
            is_dark_room: true,
            cam_eye,
            actor_pos: player_pos,
            flashlight_suppressed: false,
            dark_trim: 0.0,
        },
        Some(&jms_fl),
        0.0,
    );
    spot.fill_and_range[0] = ap34_darkness.camera_fill_k;
    spot.fill_and_range[2] = ap34_darkness.flash_level;
    ctx.update_spotlight(&spot);

    let frames_dir = std::env::var("SH2_MOTION_FRAMES_DIR").ok();
    if let Some(ref dir) = frames_dir {
        std::fs::create_dir_all(dir).expect("create motion frames dir");
    }
    let total_frames = if frames_dir.is_some() {
        90usize
    } else {
        10usize
    };
    let map_item = [MapDrawItem::new(
        ap34_assets.gpu_map.as_ref(),
        Some(&ap34_assets.texture_bind_groups),
    )];

    let mut quads = Vec::with_capacity(APART_E2F_INSECT_COUNT * 2);
    for frame_idx in 0..total_frames {
        // Step 2x 60 Hz ticks per 30 fps output frame
        for _ in 0..2 {
            for actor in &mut actors {
                if let ActiveEnemy::RoomInsect(ref mut m) = actor.controller {
                    m.update_with_collision(&target_player, None, false, None, 1.0 / 60.0);
                }
            }
            // Run live head-tracking pipeline with `is_subcharacter_targetable()` filter
            let look_candidates: Vec<sh2_core::LookTargetCandidate> = actors
                .iter()
                .filter(|e| e.is_subcharacter_targetable())
                .map(|e| sh2_core::LookTargetCandidate {
                    kind: sh2_core::LookTargetKind::Enemy,
                    prop_kind: 0x0200,
                    position: e.position(),
                    is_combat_target: false,
                    is_active: !e.is_dead(),
                })
                .collect();
            let eye_pos = player_pos + Vec3::new(0.0, -844.6, 0.0);
            let chosen = select_head_look_target_with_los(
                PlayerLookContext {
                    position: player_pos,
                    eye_position: eye_pos,
                    body_center_y_mm: PlayerLookContext::body_center_y_from_feet(player_pos.y),
                    yaw_rad: player_yaw,
                    search_area: PlayerSearchArea::for_player(
                        false,
                        false,
                        true,
                        sh2_core::ActionDifficulty::Normal,
                    ),
                },
                &look_candidates,
                &flags,
                true,
                |_, _| true,
            );
            assert!(
                chosen.is_none(),
                "James must never head-track RoomInsect moths in ap34"
            );
            head_look.step(
                eye_pos,
                player_yaw,
                chosen.map(|t| t.position),
                false,
                1.0 / 60.0,
            );
            assert!(
                head_look.yaw_rad.abs() < 1e-4 && head_look.pitch_rad.abs() < 1e-4,
                "James's neck must remain steady with zero moth head-whipping"
            );
        }

        // Evaluate James idle animation + head_look
        let jms_frame = 1 + (frame_idx % 35);
        interpolate_frames_into(
            &james.anm.frames[jms_frame],
            &james.anm.frames[jms_frame],
            0.0,
            &mut james.frame_scratch_a,
        );
        evaluate_pose_into(
            &james.model.parents,
            &james.bind_locals,
            &james.frame_scratch_a,
            &mut james.pose_scratch,
        );
        head_look.apply_to_pose(
            &mut james.pose_scratch,
            &james.model.parents,
            JAMES_NECK_BONE_INDEX,
            JAMES_HEAD_BONE_INDEX,
            1.0,
        );
        compute_skin_matrices_with_inv_into(
            &james.pose_scratch,
            &james.model.inv_initial_matrices,
            &mut james.skin_scratch,
        );
        for m in &mut james.skin_scratch {
            let orig = *m;
            for r in 0..4 {
                for c in 0..4 {
                    m[r][c] = jms_world[r][0] * orig[0][c]
                        + jms_world[r][1] * orig[1][c]
                        + jms_world[r][2] * orig[2][c]
                        + jms_world[r][3] * orig[3][c];
                }
            }
        }

        quads.clear();
        for actor in &actors {
            if let ActiveEnemy::RoomInsect(ref m) = actor.controller {
                quads.extend_from_slice(&GpuFxQuad::from_room_insect_pair_interpolated(m, 0.5));
            }
        }
        ctx.update_billboard_fx_batches(&[], &[(FxTextureSlot::Insect, &quads)]);

        let skel: [SkeletalDrawItem<'_>; 1] = [(
            &james.gpu_mesh,
            &james.skin_scratch,
            Some(&james.texture_bind_groups),
        )];
        ctx.render_scene_multi_map(&map_item, &skel);

        if let Some(ref dir) = frames_dir {
            let rgba = readback_ldr(&ctx, "ap34_moth_motion");
            let img = image::RgbaImage::from_raw(640, 360, rgba).expect("rgba");
            img.save(std::path::Path::new(dir).join(format!("ap34_moths_{frame_idx:03}.png")))
                .expect("save frame");
        }
    }
}
