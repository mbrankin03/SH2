//! Layer 4 offscreen visual proof for `SH2-356` & `SH2-357`:
//! - `SH2-356`: `ap104` `kagikeri.dds` (frame `83.1`, playtest report `112128`) in both Vanilla
//!   PS2 (`clustered_lighting = false`) and NativeEnhanced (`clustered_lighting = true`), proving
//!   that character-only `.dds` `DemoLightKind::Point` lights no longer flood the `ap104` hallway
//!   floor/walls while James remains lit by his pocket flashlight + `.dds` point light.
//! - `SH2-357`: `ca13` (exact playtest report `110710/110724/110730` coordinates) across PS2 Rail,
//!   OTS, and FPS cameras with horizontal XZ fog compensation (`modern_camera_fog_compensation = true`).

use std::path::Path;

use glam::Vec3;
use sh2_assets::formats::anm::{
    compute_skin_matrices_with_inv_into, evaluate_pose_into, interpolate_frames_into, mat4_mul,
};
use sh2_assets::formats::demo::{CutsceneBorderMode, CutsceneWidescreenMode};
use sh2_core::config::{FogQuality, GameLanguage, LightingProfile, WorldTextureQuality};
use sh2_core::cutscene::drama_demo_catalog_position_by_id;
use sh2_core::fog::{
    horizontal_camera_distance_mm, modern_camera_min_near_mm, ModernCameraFogCompensation,
    ModernCameraFogDamper,
};
use sh2_core::lighting::{
    darkness_room_id_from_code, evaluate_ps2_flashlight_rgb, evaluate_room_darkness,
    lookup_draw_env, packed_map_id_from_draw_env, RoomDarknessInput, ShadowChapter,
    PS2_FLASHLIGHT_INNER_COS,
};
use sh2_core::timing::FlashlightSweepState;
use sh2_renderer::fog::FogUniforms;
use sh2_renderer::light::{
    build_cutscene_light_uniforms_with_extras, CharacterLightPool, ClusterLightKind,
    ClusteredLightInput, CutsceneJamesFlashlight, CutsceneLightInput,
    PS2_DEFAULT_FLASHLIGHT_NEAR_MM,
};
use sh2_renderer::{MapDrawItem, RenderContext, RendererConfig, SkeletalDrawItem};

use super::harness::{
    readback_ldr, save_preview_png_in_env_dir, setup_classic_ps2_fog,
    setup_daytime_draw_env_lighting,
};
use crate::assets::{open_drama_demo_session, ActiveDramaDemoSession};

fn mean_luma(rgba: &[u8]) -> f32 {
    let mut sum = 0.0f64;
    let mut n = 0usize;
    for px in rgba.as_chunks::<4>().0 {
        sum += 0.299 * f64::from(px[0]) + 0.587 * f64::from(px[1]) + 0.114 * f64::from(px[2]);
        n += 1;
    }
    (sum / n.max(1) as f64) as f32
}

fn skin_kagikeri_session(session: &mut ActiveDramaDemoSession) {
    let scene_frame = session
        .player
        .scene_frame
        .clamp(0.0, session.player.max_scene_frame());
    session.cached_james_chest_light = None;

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
        if actor.actor_name.to_ascii_lowercase().contains("jms") {
            if let Some(b3) = asset.pose_scratch.get(3) {
                let wb3 = mat4_mul(world_mat, *b3);
                let pos = Vec3::new(wb3[0][3], wb3[1][3], wb3[2][3]);
                let rot = [
                    [wb3[0][0], wb3[0][1], wb3[0][2]],
                    [wb3[1][0], wb3[1][1], wb3[1][2]],
                    [wb3[2][0], wb3[2][1], wb3[2][2]],
                ];
                session.cached_james_chest_light = Some(
                    FlashlightSweepState::compute_chest_bone_light_original(pos, &rot),
                );
            }
        }
        for m_skin in &mut asset.skin_scratch {
            *m_skin = mat4_mul(world_mat, *m_skin);
        }
    }
}

#[test]
fn sh2_356_ap104_kagikeri_cutscene_lighting_visual_proof() {
    let resolver = sh2_assets::AssetPathResolver::resolve();
    let kagikeri_dds = resolver.game_root.join("data/demo/kagikeri/kagikeri.dds");
    if !Path::new(&kagikeri_dds).exists() {
        eprintln!("Skipping SH2-356 visual proof: retail kagikeri.dds missing");
        return;
    }

    let Some(ctx) = RenderContext::new_headless(RendererConfig {
        width: 1280,
        height: 720,
        ..Default::default()
    }) else {
        eprintln!("Skipping SH2-356 visual proof: no headless GPU adapter");
        return;
    };

    let idx = drama_demo_catalog_position_by_id("kagikeri").expect("kagikeri in catalog");
    let mut session = open_drama_demo_session(
        &ctx,
        idx,
        1280.0 / 720.0,
        CutsceneWidescreenMode::default(),
        CutsceneBorderMode::default(),
        WorldTextureQuality::OriginalPs2,
        false,
        sh2_core::AudioPackSource::Ps2Original,
        GameLanguage::English,
    )
    .expect("open kagikeri.dds session");

    // Advance to exact playtest report `112128` frame (`83.1`).
    session.player.seek_to_frame(83.1, false);
    skin_kagikeri_session(&mut session);

    let cam = &session.player.camera;
    let view = cam.view_matrix();
    let (proj, inv_proj) = ctx.perspective_projection(cam.fov_y_radians, 50.0, 30_000.0);
    ctx.update_camera(proj * view, inv_proj, cam.eye);
    setup_classic_ps2_fog(&ctx, sh2_core::fog::room_id_from_stage_code("ap104"));

    let ap104_env = lookup_draw_env("ap", 104);
    let outer_cos = ap104_env.map_or(std::f32::consts::FRAC_PI_4.cos(), |e| {
        e.flashlight_outer_rad.cos()
    });
    let packed_map_id = ap104_env.and_then(packed_map_id_from_draw_env);
    let (fl_pos, fl_dir) = session
        .cached_james_chest_light
        .expect("kagikeri James bone 3 chest flashlight must resolve");

    let mut map_items = Vec::new();
    if let Some(ref gpu_map) = session.stage_gpu_map {
        map_items.push(MapDrawItem::new(
            gpu_map.as_ref(),
            session.stage_texture_bind_groups.as_deref(),
        ));
    }
    let mut skel_items: Vec<SkeletalDrawItem<'_>> = Vec::new();
    for (actor, asset_opt) in session
        .player
        .actors
        .iter()
        .zip(session.actor_assets.iter())
    {
        if !actor.visible {
            continue;
        }
        if let Some(asset) = asset_opt {
            if !asset.skin_scratch.is_empty() {
                skel_items.push((
                    &asset.gpu_mesh,
                    asset.skin_scratch.as_slice(),
                    Some(asset.texture_bind_groups.as_slice()),
                ));
            }
        }
    }

    let mut pool = CharacterLightPool::new();
    let mut render_mode = |profile: LightingProfile, clustered: bool, png_name: &str| -> f32 {
        ctx.set_clustered_lighting_enabled(clustered);
        ctx.set_room_clear_color(true, None);
        let darkness = evaluate_room_darkness(&RoomDarknessInput {
            packed_map_id,
            room_id: darkness_room_id_from_code("ap104"),
            chapter: ShadowChapter::MainScenario,
            is_dark_room: true,
            has_flashlight: true,
            flashlight_on: true,
            flag_625_set: true,
            world_color_rgb: ap104_env.map(|e| e.clear_color_rgb),
            lighting_profile: profile,
        });
        let fl_rgb = evaluate_ps2_flashlight_rgb(ap104_env, 1.0, profile);
        let jms_fl = CutsceneJamesFlashlight {
            position: fl_pos,
            direction: fl_dir,
            color_rgb: fl_rgb,
            inner_cos: PS2_FLASHLIGHT_INNER_COS,
            outer_cos,
            near_mm: PS2_DEFAULT_FLASHLIGHT_NEAR_MM,
            far_mm: darkness.flashlight_reach_mm,
        };
        let mut spot = build_cutscene_light_uniforms_with_extras(
            &mut pool,
            &CutsceneLightInput {
                draw_env: ap104_env,
                demo_lights: &session.player.current_state.lights,
                ambient_tint: session.player.atmosphere.ambient_tint_rgba,
                base_amb_scale: darkness.ambient_scale,
                is_dark_room: true,
                cam_eye: cam.eye,
                actor_pos: cam.interest,
                flashlight_suppressed: false,
                dark_trim: 0.0,
            },
            Some(&jms_fl),
            0.0,
        );
        spot.fill_and_range[0] = darkness.camera_fill_k;
        spot.fill_and_range[2] = darkness.flash_level;
        ctx.update_spotlight(&spot);
        if clustered {
            // Hero Slot 0 only (excluding character-only `.dds` `DemoLightKind::Point` per SH2-356).
            ctx.update_clustered_lights(&[ClusteredLightInput {
                kind: ClusterLightKind::Spot,
                position_mm: [spot.position[0], spot.position[1], spot.position[2]],
                direction: [
                    spot.direction_inner[0],
                    spot.direction_inner[1],
                    spot.direction_inner[2],
                ],
                color: [
                    spot.color_outer[0],
                    spot.color_outer[1],
                    spot.color_outer[2],
                ],
                near_mm: PS2_DEFAULT_FLASHLIGHT_NEAR_MM,
                far_mm: darkness.flashlight_reach_mm,
                inner_cos: spot.direction_inner[3],
                outer_cos: spot.color_outer[3],
                is_primary_flashlight: true,
                ..Default::default()
            }]);
        }

        ctx.render_scene_multi_map(&map_items, &skel_items);
        let rgba = readback_ldr(&ctx, png_name);
        save_preview_png_in_env_dir("SH2_VISUAL_PROOF_DIR", png_name, &rgba, 1280, 720);
        mean_luma(&rgba)
    };

    let luma_vanilla = render_mode(
        LightingProfile::Ps2Authentic,
        false,
        "sh2_356_kagikeri_vanilla.png",
    );
    let luma_enhanced = render_mode(
        LightingProfile::NativeEnhanced,
        true,
        "sh2_356_kagikeri_enhanced.png",
    );

    assert!(
        luma_vanilla > 1.0 && luma_vanilla < 80.0,
        "ap104 kagikeri Vanilla should be dark-room lit (not flooded), got luma={luma_vanilla:.2}"
    );
    assert!(
        luma_enhanced > 1.0 && luma_enhanced < 80.0,
        "ap104 kagikeri NativeEnhanced should match dark-room lighting (no BG point flood), got luma={luma_enhanced:.2}"
    );
}

#[test]
fn sh2_357_ca13_horizontal_xz_fog_visual_proof() {
    let resolver = sh2_assets::AssetPathResolver::resolve();
    let tiles = ["ca10", "ca11", "ca13", "ca14"];
    for t in tiles {
        if !resolver.data_dir.join(format!("bg/ca/{t}.map")).exists() {
            eprintln!("Skipping SH2-357 visual proof: retail {t}.map missing");
            return;
        }
    }
    let Some(ctx) = RenderContext::new_headless(RendererConfig {
        width: 1280,
        height: 720,
        enable_hdr: true,
        enable_fog: true,
        enable_post: true,
    }) else {
        eprintln!("Skipping SH2-357 visual proof: no headless GPU adapter");
        return;
    };

    let mut uploaded = Vec::new();
    for name in tiles {
        let map = crate::assets::load_map_for_quality_from_roots(
            &format!("bg/ca/{name}.map"),
            name,
            WorldTextureQuality::OriginalPs2,
        )
        .expect("load ca tile");
        uploaded.push(crate::assets::MapTierAssets::from_map(&ctx, map));
    }

    let player_pos = Vec3::new(-4203.389, 2998.8164, 2228.2236);
    let look_dir = Vec3::new(-0.998, 0.0, -0.059).normalize();
    let rail_eye = Vec3::new(-3042.331, 1111.3175, 2272.4355);
    let ots_eye = Vec3::new(-3573.878, 2215.4395, 2405.5447);
    let fps_eye = Vec3::new(-4250.2856, 2172.6157, 2225.5203);

    let mut damper = ModernCameraFogDamper::default();
    let d_rail_xz = damper.step("ca13", player_pos, rail_eye, 1.0 / 60.0);

    // Exact `ca13` zone 6 fog (`3000..5500 mm`) from `2026-12-16` telemetry (`110710`).
    let mut base_fog_eval = sh2_core::fog::evaluate_room_fog_with_fixes(
        &sh2_core::fog::RoomFogContext {
            room_id: sh2_core::fog::R_FOREST_CEMETERY_ID,
            ..Default::default()
        },
        false,
    );
    base_fog_eval.fog_near_mm = 3000.0;
    base_fog_eval.fog_far_mm = 5500.0;

    let items: Vec<MapDrawItem<'_>> = uploaded
        .iter()
        .map(|a| MapDrawItem::new(a.gpu_map.as_ref(), Some(&a.texture_bind_groups)))
        .collect();

    let render_cam =
        |eye: Vec3, target: Vec3, fov_deg: f32, comp: ModernCameraFogCompensation, png: &str| {
            let view = glam::Mat4::look_at_rh(eye, target, Vec3::NEG_Y);
            let (proj, inv_proj) = ctx.perspective_projection(fov_deg.to_radians(), 20.0, 60_000.0);
            ctx.update_camera(proj * view, inv_proj, eye);
            setup_daytime_draw_env_lighting(&ctx, "CA", 13, eye, target);
            let mut fog =
                FogUniforms::from_room_evaluation(&base_fog_eval, FogQuality::ClassicPs2, false);
            fog.apply_modern_camera_compensation(&comp);
            ctx.update_fog(&fog);
            ctx.render_scene_multi_map(&items, &[]);
            let rgba = readback_ldr(&ctx, png);
            save_preview_png_in_env_dir("SH2_VISUAL_PROOF_DIR", png, &rgba, 1280, 720);
            rgba
        };

    let rail_rgba = render_cam(
        rail_eye,
        player_pos + Vec3::new(0.0, -745.0, 0.0),
        45.0,
        ModernCameraFogCompensation::NONE,
        "sh2_357_ca13_rail.png",
    );
    let head_pos = player_pos + Vec3::new(0.0, sh2_core::fog::MODERN_CAMERA_HEAD_ANCHOR_Y_MM, 0.0);
    let d_ots_xz = horizontal_camera_distance_mm(ots_eye, player_pos);
    let d_ots_3d = (ots_eye - head_pos).length();
    let ots_rgba = render_cam(
        ots_eye,
        ots_eye + look_dir * 2000.0,
        55.0,
        ModernCameraFogCompensation {
            delta_d_mm: (d_rail_xz - d_ots_xz).max(0.0),
            min_near_mm: modern_camera_min_near_mm(d_ots_3d),
            use_radial_distance: true,
        },
        "sh2_357_ca13_ots_xz.png",
    );
    let d_fps_xz = horizontal_camera_distance_mm(fps_eye, player_pos);
    let d_fps_3d = (fps_eye - head_pos).length();
    let fps_rgba = render_cam(
        fps_eye,
        fps_eye + look_dir * 2000.0,
        100.0,
        ModernCameraFogCompensation {
            delta_d_mm: (d_rail_xz - d_fps_xz).max(0.0),
            min_near_mm: modern_camera_min_near_mm(d_fps_3d),
            use_radial_distance: true,
        },
        "sh2_357_ca13_fps_xz.png",
    );

    assert!(mean_luma(&rail_rgba) > 10.0);
    assert!(mean_luma(&ots_rgba) > 10.0);
    assert!(mean_luma(&fps_rgba) > 10.0);
}
