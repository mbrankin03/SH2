//! Layer 4 offscreen visual proof test for **SH2-436**:
//! - `ru49` (`bg/ru/ru49.map`, `0x000d0031`) FL-OFF (`Ps2Authentic` vs `EnhancedEdition` vs
//!   `NativeEnhanced`) and FL-ON (`EnhancedEdition`), verifying retail PC `sh2pc.exe`
//!   `FUN_0050ab80` (`0x0050b054..0x0050b0c0`: `s_flash_level = 8.0`, `camera_fill_k = 0.00075`,
//!   `c19 = 0.375`, `c21 = 0.0478125`) vs strict PS2 `SLUS_202.28` `Programed_Light_Set`
//!   (`0x0028eaf0`: `s_flash_level = 1.0`, `camera_fill_k = 0.075`, `c19 = 0.1125`).
//! - `ru25` (`bg/ru/ru25.map`, `red_taiketsu` cutscene at frames `538.0` and `675.0`) across
//!   `Ps2Authentic`, `EnhancedEdition`, and `NativeEnhanced`, verifying `sh2pc.exe` `FUN_0050dd00`
//!   (`0x0050dd00:8928-8935`, `DAT_008a0074 = 0.3f`, `char_global_ambient = 0.750` in
//!   `EnhancedEdition`) vs `SLUS_202.28` `Model3UpdateGlobalAmbient` (`0x00128e70`,
//!   `char_global_ambient = 0.525` in `Ps2Authentic` and `NativeEnhanced`).

use glam::{Mat4, Vec3};
use sh2_assets::formats::anm::{
    compute_skin_matrices_with_inv_into, evaluate_pose_into, interpolate_frames_into,
};
use sh2_assets::formats::demo::{CutsceneBorderMode, CutsceneWidescreenMode};
use sh2_core::config::{FogQuality, GameLanguage, LightingProfile, WorldTextureQuality};
use sh2_core::cutscene::drama_demo_catalog_position_by_id;
use sh2_core::fog::{evaluate_stage_fog_with_fixes, room_id_from_stage_code, RoomFogContext};
use sh2_core::lighting::{
    darkness_room_id_from_code, evaluate_ps2_flashlight_rgb, evaluate_room_darkness,
    lookup_draw_env, packed_map_id_from_draw_env, RoomDarknessInput, ShadowChapter,
    PS2_FLASHLIGHT_INNER_COS,
};
use sh2_renderer::fog::FogUniforms;
use sh2_renderer::light::{
    build_cutscene_light_uniforms_with_profile, CharacterLightPool, CutsceneLightInput,
    SpotlightUniforms, PS2_DEFAULT_FLASHLIGHT_NEAR_MM,
};
use sh2_renderer::{RenderContext, RendererConfig, SkeletalDrawItem};

use super::harness::{readback_ldr, save_preview_png_in_env_dir};
use crate::assets::{
    load_map_for_quality_from_roots_with_fixes, open_drama_demo_session, ActiveDramaDemoSession,
    MapTierAssets,
};

fn mean_luma(rgba: &[u8]) -> f32 {
    let sum: f64 = rgba
        .as_chunks::<4>()
        .0
        .iter()
        .map(|px| 0.299 * f64::from(px[0]) + 0.587 * f64::from(px[1]) + 0.114 * f64::from(px[2]))
        .sum();
    (sum / (rgba.len() / 4).max(1) as f64) as f32
}

fn configure_post(ctx: &RenderContext, enhanced: bool) {
    ctx.set_contact_gtao_enabled(false);
    ctx.set_clustered_lighting_enabled(enhanced);
    ctx.update_post(&sh2_renderer::post::PostUniforms {
        grain_intensity: 0.0,
        exposure: 1.0,
        flags: sh2_renderer::post::POST_FLAG_PS2_LCG_NOISE,
        ..Default::default()
    });
}

fn upload_fog(ctx: &RenderContext, room: &str, cam_y: f32, ply_y: f32, enhanced: bool) {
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

fn skin_demo_actors(session: &mut ActiveDramaDemoSession) {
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

fn render_ru49_case(
    ctx: &RenderContext,
    profile: LightingProfile,
    flashlight_on: bool,
    out_file: &str,
) -> f32 {
    let enhanced = profile == LightingProfile::NativeEnhanced;
    let quality = if enhanced {
        WorldTextureQuality::Ai4kMaster
    } else {
        WorldTextureQuality::OriginalPs2
    };
    let map =
        load_map_for_quality_from_roots_with_fixes("bg/ru/ru49.map", "ru49", quality, enhanced)
            .expect("load ru49.map");
    let map_assets = MapTierAssets::from_map(ctx, map);

    let spawn = Vec3::new(100_983.336, 0.0, -19_250.0);
    let cam_eye = spawn + Vec3::new(1_800.0, -1_550.0, 2_200.0);
    let cam_target = spawn + Vec3::new(-1_200.0, -900.0, -400.0);
    let view = Mat4::look_at_rh(cam_eye, cam_target, Vec3::NEG_Y);
    let (proj, inv_proj) = ctx.perspective_projection(48.0_f32.to_radians(), 25.0, 20_000.0);
    ctx.update_camera(proj * view, inv_proj, cam_eye);

    let env = lookup_draw_env("RU", 49).expect("RU 49 DrawEnvData");
    let darkness = evaluate_room_darkness(&RoomDarknessInput {
        packed_map_id: packed_map_id_from_draw_env(env),
        room_id: darkness_room_id_from_code("ru49"),
        chapter: ShadowChapter::MainScenario,
        is_dark_room: true,
        has_flashlight: true,
        flashlight_on,
        flag_625_set: true,
        world_color_rgb: Some(env.effective_fog_color_rgb(true)),
        lighting_profile: profile,
    });

    let spot_pos = spawn + Vec3::new(0.0, -1_250.0, 0.0);
    let light_dir = (cam_target - spot_pos).normalize_or(Vec3::NEG_X);
    let outer_cos = env.flashlight_outer_rad.cos();
    let fl_rgb = if flashlight_on {
        evaluate_ps2_flashlight_rgb(Some(env), 1.0, profile)
    } else {
        [0.0, 0.0, 0.0]
    };

    let mut spot = SpotlightUniforms {
        position: [spot_pos.x, spot_pos.y, spot_pos.z, 1.0],
        direction_inner: [
            light_dir.x,
            light_dir.y,
            light_dir.z,
            PS2_FLASHLIGHT_INNER_COS,
        ],
        color_outer: [fl_rgb[0], fl_rgb[1], fl_rgb[2], outer_cos],
        ambient_tint: [1.0, 1.0, 1.0, darkness.ambient_scale],
        fill_and_range: [
            darkness.camera_fill_k,
            darkness.flashlight_reach_mm,
            darkness.flash_level,
            0.0,
        ],
        ..Default::default()
    };
    if flashlight_on {
        spot.set_ps2_falloff(
            PS2_DEFAULT_FLASHLIGHT_NEAR_MM,
            darkness.flashlight_reach_mm,
            false,
        );
        spot.set_primary_spot_prescaled_2x(true);
    }
    spot.set_gun_and_dark_trim(0.0, darkness.flash_level, true);
    spot.set_draw_env_constants(env, 0.0, darkness.flash_level, true, profile);

    ctx.update_spotlight(&spot);
    ctx.set_room_clear_color(
        true,
        Some(env.effective_clear_color_rgba(true, false, false)),
    );
    configure_post(ctx, enhanced);
    ctx.update_clustered_lights(&[]);
    upload_fog(ctx, "ru49", cam_eye.y, spawn.y, enhanced);

    ctx.render_scene(
        Some(&map_assets.gpu_map),
        Some(&map_assets.texture_bind_groups),
        &[],
    );
    let rgba = readback_ldr(ctx, out_file);
    let luma = mean_luma(&rgba);
    save_preview_png_in_env_dir(
        "SH2_PREVIEW_OUT",
        out_file,
        &rgba,
        ctx.config.width,
        ctx.config.height,
    );
    luma
}

fn render_ru25_cutscene_case(
    ctx: &RenderContext,
    target_frame: f32,
    profile: LightingProfile,
    out_file: &str,
) -> f32 {
    let enhanced = profile == LightingProfile::NativeEnhanced;
    let quality = if enhanced {
        WorldTextureQuality::Ai4kMaster
    } else {
        WorldTextureQuality::OriginalPs2
    };
    let map =
        load_map_for_quality_from_roots_with_fixes("bg/ru/ru25.map", "ru25", quality, enhanced)
            .expect("load ru25.map");
    let map_assets = MapTierAssets::from_map(ctx, map);
    let idx = drama_demo_catalog_position_by_id("red_taiketsu").expect("red_taiketsu");
    let mut session = open_drama_demo_session(
        ctx,
        idx,
        ctx.config.width as f32 / ctx.config.height as f32,
        CutsceneWidescreenMode::UltrawideHorPlusSmartCull,
        CutsceneBorderMode::default(),
        quality,
        enhanced,
        sh2_core::AudioPackSource::Ps2Original,
        GameLanguage::English,
    )
    .expect("open red_taiketsu");
    session.player.seek_to_frame(target_frame, false);
    skin_demo_actors(&mut session);

    let cam = &session.player.camera;
    let view = cam.view_matrix();
    let (proj, inv_proj) = ctx.perspective_projection(cam.fov_y_radians, 25.0, 20_000.0);
    ctx.update_camera(proj * view, inv_proj, cam.eye);

    let env = lookup_draw_env("RU", 25).expect("RU 25 DrawEnvData");
    let darkness = evaluate_room_darkness(&RoomDarknessInput {
        packed_map_id: packed_map_id_from_draw_env(env),
        room_id: darkness_room_id_from_code("ru25"),
        chapter: ShadowChapter::MainScenario,
        is_dark_room: true,
        has_flashlight: true,
        flashlight_on: false,
        flag_625_set: true,
        world_color_rgb: Some(env.effective_fog_color_rgb(true)),
        lighting_profile: profile,
    });
    let env_lum = env.ambient[0].max(env.ambient[1]).max(env.ambient[2]);
    let base_amb = (env_lum * 2.2).clamp(0.25, 2.2) * darkness.ambient_scale;
    let mut pool = CharacterLightPool::new();
    let demo_lights = session.player.dds_lights().to_vec();
    let actor_pos = session
        .player
        .player_handoff_transform()
        .map(|(p, _)| p)
        .unwrap_or(cam.interest);
    let mut spot = build_cutscene_light_uniforms_with_profile(
        &mut pool,
        &CutsceneLightInput {
            draw_env: Some(env),
            demo_lights: &demo_lights,
            ambient_tint: session.player.atmosphere.ambient_tint_rgba,
            base_amb_scale: base_amb,
            is_dark_room: true,
            cam_eye: cam.eye,
            actor_pos,
            flashlight_suppressed: false,
            dark_trim: darkness.flash_level,
        },
        None,
        0.0,
        profile,
    );
    spot.fill_and_range[0] = darkness.camera_fill_k;
    spot.fill_and_range[2] = darkness.flash_level;
    ctx.update_gameplay_character_light_pool(Some((pool, true, true)));
    ctx.update_spotlight(&spot);
    ctx.set_room_clear_color(
        true,
        Some(env.effective_clear_color_rgba(true, false, false)),
    );
    configure_post(ctx, enhanced);
    ctx.update_clustered_lights(&[]);
    upload_fog(ctx, "ru25", cam.eye.y, actor_pos.y, enhanced);

    let skel_items: Vec<SkeletalDrawItem<'_>> = session
        .player
        .actors
        .iter()
        .zip(session.actor_assets.iter())
        .filter_map(|(actor, asset_opt)| match (actor.visible, asset_opt) {
            (true, Some(asset)) => Some((
                &asset.gpu_mesh,
                asset.skin_scratch.as_slice(),
                Some(asset.texture_bind_groups.as_slice()),
            )),
            _ => None,
        })
        .collect();
    ctx.render_scene(
        Some(&map_assets.gpu_map),
        Some(&map_assets.texture_bind_groups),
        &skel_items,
    );
    let rgba = readback_ldr(ctx, out_file);
    let luma = mean_luma(&rgba);
    save_preview_png_in_env_dir(
        "SH2_PREVIEW_OUT",
        out_file,
        &rgba,
        ctx.config.width,
        ctx.config.height,
    );
    luma
}

#[test]
fn sh2_436_ru49_fl_off_and_ru25_trim_add_visual_proof() {
    let resolver = sh2_assets::AssetPathResolver::resolve();
    if !resolver.data_dir.join("bg/ru/ru49.map").exists()
        || !resolver.data_dir.join("bg/ru/ru25.map").exists()
    {
        return;
    }
    let Some(ctx) = RenderContext::new_headless(RendererConfig {
        width: 640,
        height: 360,
        enable_fog: true,
        enable_post: true,
        ..Default::default()
    }) else {
        return;
    };

    // 1. `ru49` (`0x000d0031`) FL-OFF vs FL-ON across all 3 profiles
    let ru49_ps2 = render_ru49_case(
        &ctx,
        LightingProfile::Ps2Authentic,
        false,
        "ru49_fl_off_ps2.png",
    );
    let ru49_ee = render_ru49_case(
        &ctx,
        LightingProfile::EnhancedEdition,
        false,
        "ru49_fl_off_ee.png",
    );
    let ru49_ne = render_ru49_case(
        &ctx,
        LightingProfile::NativeEnhanced,
        false,
        "ru49_fl_off_ne.png",
    );
    let ru49_on = render_ru49_case(
        &ctx,
        LightingProfile::EnhancedEdition,
        true,
        "ru49_fl_on_ee.png",
    );
    // After `SH2-441` fixed `geometry.wgsl` camera-fill double-halving and `* c20` placement,
    // `Ps2Authentic` and `NativeEnhanced` (SH2-442 PS2 baseline: camera fill `0.075 * c20` =
    // `0.105` on camera-facing mode 4/5/7 walls) stay matched while `EnhancedEdition`
    // (`c19 = 0.375`, `c21 = 0.0478125 * c20` with `0.01x` suppressed camera fill) differs.
    assert!(
        ru49_ps2 > 1.5 && ru49_ee > 1.5 && ru49_ne > 1.5,
        "ru49 FL-OFF must render visible geometry across all profiles: ps2={ru49_ps2:.2}, ee={ru49_ee:.2}, ne={ru49_ne:.2}"
    );
    assert!(
        (ru49_ee - ru49_ps2).abs() > 0.1,
        "ru49 FL-OFF EnhancedEdition must differ from Ps2Authentic: ee={ru49_ee:.2}, ps2={ru49_ps2:.2}"
    );
    assert!(
        (ru49_ne - ru49_ps2).abs() < 0.5,
        "ru49 FL-OFF NativeEnhanced (SH2-442 PS2 baseline) must stay matched to Ps2Authentic instead of mixing retail PC 8x c19 boost: ne={ru49_ne:.2}, ps2={ru49_ps2:.2}, ee={ru49_ee:.2}"
    );
    assert!(
        ru49_on > 1.0,
        "ru49 FL-ON must render visible spotlight pixels: {ru49_on:.2}"
    );

    // 2. `ru25` (`red_taiketsu` f=538 and f=675) across all 3 profiles
    for (frame, tag) in [(538.0_f32, "f538"), (675.0_f32, "f675")] {
        let l_ps2 = render_ru25_cutscene_case(
            &ctx,
            frame,
            LightingProfile::Ps2Authentic,
            &format!("ru25_{tag}_ps2.png"),
        );
        let l_ee = render_ru25_cutscene_case(
            &ctx,
            frame,
            LightingProfile::EnhancedEdition,
            &format!("ru25_{tag}_ee.png"),
        );
        let l_ne = render_ru25_cutscene_case(
            &ctx,
            frame,
            LightingProfile::NativeEnhanced,
            &format!("ru25_{tag}_ne.png"),
        );
        assert!(
            l_ee > l_ps2,
            "ru25 {tag} EnhancedEdition (trim_add=+0.225 -> 0.750) must render brighter than Ps2Authentic (0.525): ee={l_ee:.2}, ps2={l_ps2:.2}"
        );
        assert!(
            l_ne > 1.0,
            "ru25 {tag} NativeEnhanced must render visible scene: {l_ne:.2}"
        );
    }
}
