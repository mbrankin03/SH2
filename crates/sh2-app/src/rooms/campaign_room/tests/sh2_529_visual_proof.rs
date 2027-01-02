//! Layer 3 & Layer 4 visual proof and regression test for `SH2-529`:
//! Verifies that 4x/8x MSAA per-sample `ClassicPs2` depth-fog resolve (`msaa_fog_resolve.wgsl`)
//! eliminates the bright white/grey silhouette outline around James in dark fogged rooms
//! (`rr83` Lakeview Hotel 2F, exact `note_20270101_125120` pose) while remaining untouched
//! in `MsaaOff` (`sample_count == 1`).

use glam::{Mat4, Vec3};
use sh2_assets::formats::cam::parse_cam;
use sh2_assets::AssetPathResolver;
use sh2_core::config::{FogQuality, LightingProfile, WorldTextureQuality};
use sh2_core::fog::{evaluate_stage_fog_for_scenario, room_id_from_stage_code, RoomFogContext};
use sh2_core::lighting::resolve_room_draw_env_and_night_mode;
use sh2_core::scenario::ScenarioKind;
use sh2_renderer::fog::FogUniforms;
use sh2_renderer::light::SpotlightUniforms;
use sh2_renderer::post::{PostUniforms, POST_FLAG_PS2_LCG_NOISE};
use sh2_renderer::{MapDrawItem, RenderContext, RendererConfig};

use super::harness::{readback_ldr, save_preview_png_in_env_dir};
use super::sh2_424_lighting_visual_proof::skin_static_actor_at;
use super::sh2_446_visual_proof::helpers::load_chr_with_quality_and_neural_normals;
use crate::assets::{load_map_for_quality_from_roots_with_fixes, MapTierAssets};

#[test]
fn sh2_529_rr83_msaa8x_per_sample_fog_eliminates_silhouette_outline() {
    let resolver = AssetPathResolver::resolve();
    if !resolver.data_dir.join("bg/rr/rr83.map").exists()
        || !resolver.data_dir.join("bg/rr/rr83.cam").exists()
        || !resolver.data_dir.join("chr/jms/hhh_jms.mdl").exists()
    {
        return;
    }

    let (w, h) = (960u32, 540u32);
    let Some(ctx) = RenderContext::new_headless(RendererConfig {
        width: w,
        height: h,
        enable_hdr: true,
        enable_fog: true,
        enable_post: true,
    }) else {
        return;
    };

    let map_assets = MapTierAssets::from_map(
        &ctx,
        load_map_for_quality_from_roots_with_fixes(
            "bg/rr/rr83.map",
            "rr83",
            WorldTextureQuality::OriginalPs2,
            false,
        )
        .expect("load rr83.map"),
    );
    let Some((jms_gpu, jms_bgs, jms_mdl, jms_anm)) = load_chr_with_quality_and_neural_normals(
        &ctx,
        &resolver.game_root,
        "chr/jms/hhh_jms.mdl",
        Some("chr/jms/jms_basic1.anm"),
        "hhh_jms.mdl",
        WorldTextureQuality::OriginalPs2,
        false,
        false,
    ) else {
        return;
    };

    // Exact `note_20270101_125120_notice_light_outline` pose in `rr83` (.cam #1).
    let cam_file =
        parse_cam(&std::fs::read(resolver.data_dir.join("bg/rr/rr83.cam")).unwrap()).unwrap();
    let cam_eye = Vec3::new(17_550.0, -1_007.171_26, -98_550.0);
    let plr_pos = Vec3::new(19_215.021, -17.562_515, -98_644.99);
    let plr_yaw = 128.4_f32.to_radians();
    let target = Vec3::new(plr_pos.x, plr_pos.y - 1_100.0, plr_pos.z);
    let view = Mat4::look_at_rh(cam_eye, target, Vec3::NEG_Y);
    let proj_scr_z = cam_file
        .records
        .get(1)
        .map_or(448.0, |r| r.projection.max(100.0));
    let fov_y = sh2_core::camera::kinematics::fov_y_from_ps2_projection_unclamped(proj_scr_z);
    let (proj, inv_proj) = ctx.perspective_projection(fov_y, 100.0, 45_000.0);
    ctx.update_camera(proj * view, inv_proj, cam_eye);

    let (raw_env, is_dark) = resolve_room_draw_env_and_night_mode(
        "RR",
        83,
        "rr83",
        false,
        ScenarioKind::LetterFromSilentHeaven,
        LightingProfile::Ps2Authentic,
    );
    ctx.set_room_clear_color(
        is_dark,
        raw_env.map(|e| {
            [
                e.clear_color_rgb[0],
                e.clear_color_rgb[1],
                e.clear_color_rgb[2],
                255,
            ]
        }),
    );
    let mut spot = SpotlightUniforms {
        position: [plr_pos.x, plr_pos.y - 1_200.0, plr_pos.z, 0.0],
        direction_inner: [0.0, 0.0, 1.0, 0.9],
        color_outer: [0.0, 0.0, 0.0, 0.78],
        ambient_tint: [1.0, 1.0, 1.0, 0.25],
        ..Default::default()
    };
    if let Some(env) = raw_env {
        spot.set_draw_env_constants(&env, 0.0, 0.0, is_dark, LightingProfile::Ps2Authentic);
    }
    ctx.update_spotlight(&spot);

    let fog_eval = evaluate_stage_fog_for_scenario(
        "rr83",
        &RoomFogContext {
            room_id: room_id_from_stage_code("rr83"),
            james_pos_y_mm: plr_pos.y,
            camera_pos_y_mm: cam_eye.y,
            flashlight_on: false,
            ..Default::default()
        },
        ScenarioKind::LetterFromSilentHeaven,
        false,
    );
    let fog_u = FogUniforms::from_room_evaluation(&fog_eval, FogQuality::ClassicPs2, false);
    ctx.update_fog(&fog_u);
    ctx.update_post(&PostUniforms {
        flags: POST_FLAG_PS2_LCG_NOISE,
        grain_intensity: 0.0,
        ..PostUniforms::default()
    });

    let skin_mats = skin_static_actor_at(
        &jms_mdl,
        jms_anm.as_ref().expect("jms_basic1.anm"),
        3.25,
        plr_pos,
        plr_yaw,
    );
    let map_item = MapDrawItem::new(
        &map_assets.gpu_map,
        Some(map_assets.texture_bind_groups.as_slice()),
    );
    let skel_item = (&jms_gpu, skin_mats.as_slice(), Some(jms_bgs.as_slice()));

    let render_samples = |samples: u32| -> Vec<u8> {
        ctx.set_msaa_sample_count(samples);
        ctx.render_scene_multi_map(&[map_item], &[skel_item]);
        readback_ldr(&ctx, "sh2_529_rr83")
    };

    let off = render_samples(1);
    let msaa4 = render_samples(4);
    let msaa8 = if ctx.is_msaa8x_supported() {
        Some(render_samples(8))
    } else {
        None
    };

    save_preview_png_in_env_dir("SH2_PREVIEW_OUT", "sh2_529_rr83_msaa_off.png", &off, w, h);
    save_preview_png_in_env_dir("SH2_PREVIEW_OUT", "sh2_529_rr83_msaa_4x.png", &msaa4, w, h);
    if let Some(ref m8) = msaa8 {
        save_preview_png_in_env_dir("SH2_PREVIEW_OUT", "sh2_529_rr83_msaa_8x.png", m8, w, h);
    }

    // Measure max bright-spike positive delta (msaa - off) across James's dark-curtain silhouette
    // band (`x >= 46%`, excluding the bright left window gap where normal MSAA anti-aliasing
    // smooths the 0->200 vertical window edge): before SH2-529, deferred 1x `BatchGroup::Transparent`
    // curtains failed the nearest-depth test on James's silhouette edge, exposing +183 luma bright
    // window subsamples all around James's head, shoulders, and jacket.
    let mut max_positive_luma_spike = 0.0_f32;
    let mut max_xy = (0u32, 0u32);
    let cmp = msaa8.as_ref().unwrap_or(&msaa4);
    for y in (h / 4)..(3 * h / 4) {
        for x in (w * 46 / 100)..(2 * w / 3) {
            let idx = ((y * w + x) * 4) as usize;
            let l_off = 0.299 * f32::from(off[idx])
                + 0.587 * f32::from(off[idx + 1])
                + 0.114 * f32::from(off[idx + 2]);
            let l_msaa = 0.299 * f32::from(cmp[idx])
                + 0.587 * f32::from(cmp[idx + 1])
                + 0.114 * f32::from(cmp[idx + 2]);
            if l_msaa - l_off > max_positive_luma_spike {
                max_positive_luma_spike = l_msaa - l_off;
                max_xy = (x, y);
            }
        }
    }
    eprintln!(
        "[SH2-529 rr83] max_positive_luma_spike(msaa - off) = {max_positive_luma_spike:.2} at {:?}",
        max_xy
    );
    assert!(
        max_positive_luma_spike < 60.0,
        "MSAA pre-resolve decals/transparent + per-sample fog resolve must eliminate bright silhouette outline spikes (got {max_positive_luma_spike:.2})"
    );
}

#[test]
fn sh2_529_rr25_music_box_shadow_diagnostic() {
    use sh2_assets::formats::kg::parse_kg2;
    use sh2_renderer::shadow::{
        build_bg_kg2_shadow_volumes_with_flags, BgShadowBuildInput, ShadowCompositeMode,
        ShadowOffWork, ShadowVolumeScratch, ShadowVolumeVertex,
    };

    let resolver = AssetPathResolver::resolve();
    if !resolver.data_dir.join("bg/rr/rr25.map").exists()
        || !resolver.data_dir.join("bg/rr/rr25.kg2").exists()
        || !resolver.data_dir.join("chr/jms/hhh_jms.mdl").exists()
    {
        return;
    }

    let (w, h) = (960u32, 540u32);
    let Some(ctx) = RenderContext::new_headless(RendererConfig {
        width: w,
        height: h,
        enable_hdr: true,
        enable_fog: true,
        enable_post: true,
    }) else {
        return;
    };

    let map_assets = MapTierAssets::from_map(
        &ctx,
        load_map_for_quality_from_roots_with_fixes(
            "bg/rr/rr25.map",
            "rr25",
            WorldTextureQuality::OriginalPs2,
            false,
        )
        .expect("load rr25.map"),
    );
    let kg2 = parse_kg2(&std::fs::read(resolver.data_dir.join("bg/rr/rr25.kg2")).unwrap()).unwrap();
    let Some((jms_gpu, jms_bgs, jms_mdl, jms_anm)) = load_chr_with_quality_and_neural_normals(
        &ctx,
        &resolver.game_root,
        "chr/jms/hhh_jms.mdl",
        Some("chr/jms/jms_basic1.anm"),
        "hhh_jms.mdl",
        WorldTextureQuality::OriginalPs2,
        false,
        false,
    ) else {
        return;
    };

    // Exact `note_20270101_125103_also_shadow_is_messed_up` pose in `rr25` (.cam #0).
    let cam_file =
        parse_cam(&std::fs::read(resolver.data_dir.join("bg/rr/rr25.cam")).unwrap()).unwrap();
    let cam_eye = Vec3::new(-20_166.33, -1_321.044_3, 22_861.88);
    let plr_pos = Vec3::new(-20_000.0, 0.0, 23_557.03);
    let plr_yaw = 0.0_f32;
    let target = Vec3::new(plr_pos.x, plr_pos.y - 1_100.0, plr_pos.z);
    let view = Mat4::look_at_rh(cam_eye, target, Vec3::NEG_Y);
    let proj_scr_z = cam_file
        .records
        .first()
        .map_or(448.0, |r| r.projection.max(100.0));
    let fov_y = sh2_core::camera::kinematics::fov_y_from_ps2_projection_unclamped(proj_scr_z);
    let (proj, inv_proj) = ctx.perspective_projection(fov_y, 100.0, 45_000.0);
    ctx.update_camera(proj * view, inv_proj, cam_eye);

    let (raw_env, is_dark) = resolve_room_draw_env_and_night_mode(
        "RR",
        25,
        "rr25",
        false,
        ScenarioKind::LetterFromSilentHeaven,
        LightingProfile::Ps2Authentic,
    );
    ctx.set_room_clear_color(
        is_dark,
        raw_env.map(|e| {
            [
                e.clear_color_rgb[0],
                e.clear_color_rgb[1],
                e.clear_color_rgb[2],
                255,
            ]
        }),
    );
    let flash_pos = Vec3::new(plr_pos.x, plr_pos.y - 1_200.0, plr_pos.z + 80.0);
    let flash_dir = Vec3::new(0.0, 0.15, 1.0).normalize();
    let mut spot = SpotlightUniforms {
        position: [flash_pos.x, flash_pos.y, flash_pos.z, 1.0],
        direction_inner: [flash_dir.x, flash_dir.y, flash_dir.z, 0.90],
        color_outer: [0.85, 0.85, 0.85, 0.72],
        ..Default::default()
    };
    if let Some(env) = raw_env {
        spot.set_draw_env_constants(&env, 0.0, 0.0, is_dark, LightingProfile::Ps2Authentic);
    }
    ctx.update_spotlight(&spot);

    let fog_eval = evaluate_stage_fog_for_scenario(
        "rr25",
        &RoomFogContext {
            room_id: room_id_from_stage_code("rr25"),
            james_pos_y_mm: plr_pos.y,
            camera_pos_y_mm: cam_eye.y,
            flashlight_on: true,
            ..Default::default()
        },
        ScenarioKind::LetterFromSilentHeaven,
        false,
    );
    ctx.update_fog(&FogUniforms::from_room_evaluation(
        &fog_eval,
        FogQuality::ClassicPs2,
        false,
    ));
    ctx.update_post(&PostUniforms {
        flags: POST_FLAG_PS2_LCG_NOISE,
        grain_intensity: 0.0,
        ..PostUniforms::default()
    });

    let skin_mats = skin_static_actor_at(
        &jms_mdl,
        jms_anm.as_ref().expect("jms_basic1.anm"),
        5.25,
        plr_pos,
        plr_yaw,
    );
    let map_item = MapDrawItem::new(
        &map_assets.gpu_map,
        Some(map_assets.texture_bind_groups.as_slice()),
    );
    let skel_item = (&jms_gpu, skin_mats.as_slice(), Some(jms_bgs.as_slice()));

    let opacity = 0.5_f32;
    let mut shadow_off = ShadowOffWork::default();
    let mut scratch = ShadowVolumeScratch::default();
    let mut bg_verts: Vec<ShadowVolumeVertex> = Vec::new();
    let bg_res = build_bg_kg2_shadow_volumes_with_flags(
        &BgShadowBuildInput {
            kg2_maps: &[&kg2],
            stage_id: 0x0c,
            room_id: 0x19,
            drama_demo_number: 0,
            demo_frame: 0.0,
            event_progress: 0,
            jms_spot_on: true,
            is_spotlight: true,
            jms_x_mm: plr_pos.x,
            jms_z_mm: plr_pos.z,
            jms_yaw: plr_yaw,
            view_pos_mm: cam_eye,
            light_pos_mm: flash_pos,
            light_dir: flash_dir,
            spot_outer_cos: 0.72,
        },
        false,
        &shadow_off,
        &mut scratch,
        &mut bg_verts,
    );
    eprintln!(
        "[SH2-529 rr25 FL-ON] bg_env={:?} parts_extruded={} suppressed={} verts={} opacity={opacity:.3}",
        bg_res.bg_env, bg_res.parts_extruded, bg_res.parts_suppressed, bg_verts.len()
    );
    ctx.set_shadow_composite_mode(ShadowCompositeMode::Multiplicative);
    ctx.update_shadow_volumes(&bg_verts, &[], opacity);
    ctx.render_scene_multi_map(&[map_item], &[skel_item]);
    let fl_on = readback_ldr(&ctx, "sh2_529_rr25_fl_on");
    save_preview_png_in_env_dir(
        "SH2_PREVIEW_OUT",
        "sh2_529_rr25_fl_on_kg2.png",
        &fl_on,
        w,
        h,
    );

    // Also render FL-OFF with `FUN_005abed0` SpotOverride (`(-20000, -2000, 25500)`, dir `+Y`).
    bg_verts.clear();
    shadow_off.reset();
    let bg_res_off = build_bg_kg2_shadow_volumes_with_flags(
        &BgShadowBuildInput {
            kg2_maps: &[&kg2],
            stage_id: 0x0c,
            room_id: 0x19,
            drama_demo_number: 0,
            demo_frame: 0.0,
            event_progress: 0,
            jms_spot_on: false,
            is_spotlight: false,
            jms_x_mm: plr_pos.x,
            jms_z_mm: plr_pos.z,
            jms_yaw: plr_yaw,
            view_pos_mm: cam_eye,
            light_pos_mm: flash_pos,
            light_dir: flash_dir,
            spot_outer_cos: 0.72,
        },
        false,
        &shadow_off,
        &mut scratch,
        &mut bg_verts,
    );
    eprintln!(
        "[SH2-529 rr25 FL-OFF] bg_env={:?} parts_extruded={} suppressed={} verts={}",
        bg_res_off.bg_env,
        bg_res_off.parts_extruded,
        bg_res_off.parts_suppressed,
        bg_verts.len()
    );
    ctx.update_shadow_volumes(&bg_verts, &[], opacity);
    ctx.render_scene_multi_map(&[map_item], &[skel_item]);
    let fl_off = readback_ldr(&ctx, "sh2_529_rr25_fl_off");
    save_preview_png_in_env_dir(
        "SH2_PREVIEW_OUT",
        "sh2_529_rr25_fl_off_kg2.png",
        &fl_off,
        w,
        h,
    );

    // Also render FL-ON with BOTH `rr25.kg2` AND `hhh_jms.kg1` (James self-shadow) to verify
    // whether James's own shadow + flashlight position creates any distortion on `origin/main`.
    if let Ok(kg1_bytes) = std::fs::read(resolver.data_dir.join("chr/jms/hhh_jms.kg1")) {
        if let Ok(kg1) = sh2_assets::formats::kg::parse_kg(&kg1_bytes) {
            let mut full_verts = Vec::new();
            let _ = build_bg_kg2_shadow_volumes_with_flags(
                &BgShadowBuildInput {
                    kg2_maps: &[&kg2],
                    stage_id: 0x0c,
                    room_id: 0x19,
                    drama_demo_number: 0,
                    demo_frame: 0.0,
                    event_progress: 0,
                    jms_spot_on: true,
                    is_spotlight: true,
                    jms_x_mm: plr_pos.x,
                    jms_z_mm: plr_pos.z,
                    jms_yaw: plr_yaw,
                    view_pos_mm: cam_eye,
                    light_pos_mm: flash_pos,
                    light_dir: flash_dir,
                    spot_outer_cos: 0.72,
                },
                false,
                &ShadowOffWork::default(),
                &mut scratch,
                &mut full_verts,
            );
            let bg_cnt = full_verts.len();
            let jms_verts = sh2_renderer::shadow::extrude_kg1_stencil_volume(
                &kg1, &skin_mats, flash_pos, 8000.0,
            );
            eprintln!(
                "[SH2-529 rr25 FL-ON + jms.kg1] bg_verts={bg_cnt} jms_verts={}",
                jms_verts.len()
            );
            full_verts.extend_from_slice(&jms_verts);
            ctx.update_shadow_volumes(&full_verts, &[], opacity);
            ctx.render_scene_multi_map(&[map_item], &[skel_item]);
            let fl_on_full = readback_ldr(&ctx, "sh2_529_rr25_fl_on_full");
            save_preview_png_in_env_dir(
                "SH2_PREVIEW_OUT",
                "sh2_529_rr25_fl_on_full.png",
                &fl_on_full,
                w,
                h,
            );
        }
    }
}
