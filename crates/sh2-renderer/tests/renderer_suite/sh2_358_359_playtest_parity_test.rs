//! Layer 4 visual proof tests for `SH2-358` (smooth outdoor `.fcl` zone transitions across
//! `ca21`/`ca24`/`ca26`) and `SH2-359` (OTS flashlight anchored to James's chest facing in `ap30`).

use std::path::PathBuf;

use sh2_assets::formats::fcl::{parse_fcl, FclFogEnv};
use sh2_assets::formats::texture::decode_texture_bytes;
use sh2_assets::TextureLoader;
use sh2_core::config::{FogQuality, LightingProfile};
use sh2_core::fog::{
    evaluate_ps2_particle_raw_floor_alpha, evaluate_room_fog_with_fixes, FogEnvParams,
    FogParticleVolume, RoomFogContext, R_FOREST_CEMETERY_ID,
};
use sh2_core::lighting::{
    apply_draw_env_fixes, flashlight_wall_brightness_multiplier, lookup_draw_env,
};
use sh2_core::modern_camera::GameplayCameraMode;
use sh2_core::scenario::ScenarioKind;
use sh2_core::simulation::SimulationCore;
use sh2_renderer::fog::{FogUniforms, GpuFogParticle};
use sh2_renderer::light::SpotlightUniforms;
use sh2_renderer::{perspective_rh_reverse_z, RenderContext, RendererConfig};

use super::harness::{mean_luma, readback_ldr_rgba8, save_png_rgba, upload_map_for_tier};

fn game_root() -> Option<PathBuf> {
    let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let root = manifest
        .join("../../Silent-Hill-2-Restless-Dreams_Win_EN_Full-Rip/Silent Hill 2")
        .canonicalize()
        .ok()?;
    root.join("data/bg/ca/ca21.map").exists().then_some(root)
}

fn proof_out_path(name: &str) -> Option<PathBuf> {
    let dir = std::env::var_os("SH2_PROOF_OUT")?;
    Some(PathBuf::from(dir).join(name))
}

fn build_ctx(w: u32, h: u32) -> Option<RenderContext> {
    RenderContext::new_headless(RendererConfig {
        width: w,
        height: h,
        enable_hdr: true,
        enable_fog: true,
        enable_post: true,
    })
}

fn fcl_env_to_params(env: &FclFogEnv) -> FogEnvParams {
    FogEnvParams {
        part_num: usize::from(env.part_num.max(0) as u16),
        range_x_mm: f32::from(env.area),
        range_z_mm: f32::from(env.area),
        size_mm: f32::from(env.size),
        soft_thickness_mm: f32::from(env.p3),
        y_fix_mm: f32::from(env.y_fix),
        alt_fade_y_mm: f32::from(env.p5),
        alt_fade_span_mm: f32::from(env.p6),
        alpha_boost_y_mm: f32::from(env.p7),
        wind_type: env.wind_type,
        flags: env.flags,
        subdiv: env.subdiv,
        alpha_u8: env.alpha,
        grid_repulsion: env.grid_repulsion_f14,
    }
}

#[test]
fn sh2_358_ca21_zone0_to_zone2_smooth_fog_transition_visual_proof() {
    let Some(root) = game_root() else {
        return;
    };
    let (w, h) = (960, 540);
    let Some(mut ctx) = build_ctx(w, h) else {
        return;
    };
    let loader = TextureLoader::new(root.join("data"), Some(root.join("sh2e")));
    let (gpu_map, map_bgs) = upload_map_for_tier(&ctx, &loader, "bg/ca/ca21.map", "ca21", false);

    // Load retail fog particle texture (`data/pic/effect/fog.tex`)
    let fog_tex_path = root.join("data/pic/effect/fog.tex");
    let fog_tex_bytes = std::fs::read(&fog_tex_path).expect("read fog.tex");
    let fog_tex = decode_texture_bytes(&fog_tex_bytes, &fog_tex_path).expect("decode fog.tex");
    ctx.upload_fog_noise_texture(&fog_tex.rgba, fog_tex.width as u32, fog_tex.height as u32);

    // Parse retail `caGB.fcl` and verify exact playtest zone assignments
    let fcl = parse_fcl(&std::fs::read(root.join("data/bg/ca/caGB.fcl")).expect("read caGB.fcl"))
        .expect("parse caGB.fcl");
    let (z0_idx, z0_fcl) = fcl
        .evaluate_area_env(-92_805.35, 405.805)
        .expect("ca21 zone 0");
    let (z2_idx, z2_fcl) = fcl
        .evaluate_area_env(-93_232.06, 768.3925)
        .expect("ca21 zone 2");
    assert_eq!(z0_idx, 0);
    assert_eq!(z2_idx, 2);
    let env0 = fcl_env_to_params(z0_fcl);
    let env2 = fcl_env_to_params(z2_fcl);

    let player_pos = glam::Vec3::new(-93_000.0, 0.0, 600.0);
    let cam_eye = glam::Vec3::new(-91_743.57, -1_387.499, -155.374);
    let cam_target = player_pos + glam::Vec3::new(-600.0, -400.0, 500.0);
    let view = glam::Mat4::look_at_rh(cam_eye, cam_target, glam::Vec3::NEG_Y);
    let proj = perspective_rh_reverse_z(45.0_f32.to_radians(), w as f32 / h as f32, 10.0, 8000.0);
    ctx.update_camera(proj * view, proj.inverse(), cam_eye);

    let mut spot = SpotlightUniforms {
        ambient_tint: [1.0, 1.0, 1.0, 1.0],
        ..Default::default()
    };
    if let Some(env) = lookup_draw_env("CA", 21)
        .map(|raw| apply_draw_env_fixes(raw, "ca21", LightingProfile::Ps2Authentic))
    {
        spot.set_draw_env_constants(&env, 0.0, 0.0, false, LightingProfile::Ps2Authentic);
    }
    ctx.update_spotlight(&spot);

    let fog_eval = evaluate_room_fog_with_fixes(
        &RoomFogContext {
            room_id: R_FOREST_CEMETERY_ID,
            james_pos_y_mm: player_pos.y,
            camera_pos_y_mm: cam_eye.y,
            ..Default::default()
        },
        false,
    );
    ctx.update_fog(&FogUniforms::from_room_evaluation(
        &fog_eval,
        FogQuality::ClassicPs2,
        false,
    ));

    let mut vol = FogParticleVolume::new(env0.part_num, env0.range_x_mm, env0.range_z_mm);
    vol.set_environment(env0, false);
    let anchor = [player_pos.x, player_pos.y, player_pos.z];
    for _ in 0..30 {
        vol.step_ps2(1.0 / 60.0, None, anchor, anchor, 200.0);
    }

    let render_particles = |ctx: &mut RenderContext, vol: &FogParticleVolume, size_mm: f32| {
        let gpu_parts: Vec<GpuFogParticle> = vol
            .particles()
            .iter()
            .map(|p| {
                let wy = anchor[1] + p.local_pos[1];
                let a = evaluate_ps2_particle_raw_floor_alpha(
                    wy,
                    p.clamped_alpha_raw,
                    Some(player_pos.y),
                    size_mm,
                );
                GpuFogParticle {
                    world_pos_radius: [
                        anchor[0] + p.local_pos[0],
                        wy,
                        anchor[2] + p.local_pos[2],
                        p.radius_mm,
                    ],
                    color_alpha: [
                        fog_eval.particle_color_rgb[0],
                        fog_eval.particle_color_rgb[1],
                        fog_eval.particle_color_rgb[2],
                        a,
                    ],
                }
            })
            .collect();
        ctx.update_fog_particles(&gpu_parts);
        ctx.render_scene(Some(&gpu_map), Some(&map_bgs), &[]);
        readback_ldr_rgba8(ctx)
    };

    let rgba_z0 = render_particles(&mut ctx, &vol, env0.size_mm);
    let luma_z0 = mean_luma(&rgba_z0);
    if let Some(out) = proof_out_path("sh2_358_ca21_zone0_vanilla.png") {
        save_png_rgba(&out, w, h, &rgba_z0);
    }

    // Cross into zone 2 (`alpha=8`) and advance 1 frame
    vol.set_environment(env2, false);
    vol.step_ps2(1.0 / 60.0, None, anchor, anchor, 200.0);
    let rgba_z2_f1 = render_particles(&mut ctx, &vol, env2.size_mm);
    let luma_z2_f1 = mean_luma(&rgba_z2_f1);
    if let Some(out) = proof_out_path("sh2_358_ca21_zone2_frame1_vanilla.png") {
        save_png_rgba(&out, w, h, &rgba_z2_f1);
    }

    assert!(
        (luma_z0 - luma_z2_f1).abs() < 2.5,
        "SH2-358: crossing zone 0 -> zone 2 must not pop in 1 frame (luma_z0={luma_z0:.2}, frame1={luma_z2_f1:.2})"
    );

    // Advance 90 frames so `fog_part_alp` smoothly settles to zone 2
    for _ in 0..90 {
        vol.step_ps2(1.0 / 60.0, None, anchor, anchor, 200.0);
    }
    let rgba_z2_settled = render_particles(&mut ctx, &vol, env2.size_mm);
    if let Some(out) = proof_out_path("sh2_358_ca21_zone2_settled_vanilla.png") {
        save_png_rgba(&out, w, h, &rgba_z2_settled);
    }
}

#[test]
fn sh2_359_ap30_ots_flashlight_faces_james_not_wall_behind_visual_proof() {
    let Some(root) = game_root() else {
        return;
    };
    let (w, h) = (960, 540);
    let Some(ctx) = build_ctx(w, h) else {
        return;
    };
    let loader = TextureLoader::new(root.join("data"), Some(root.join("sh2e")));
    let (gpu_map, map_bgs) = upload_map_for_tier(&ctx, &loader, "bg/ap/ap30.map", "ap30", false);

    // Exact playtest report `note_20261216_111642` pose in `ap30`
    let player_pos = glam::Vec3::new(-20_102.752, 0.0, 21_400.773);
    let james_yaw = 49.852_737_f32.to_radians();
    let cam_eye = glam::Vec3::new(-19_735.656, -770.6078, 21_942.79);
    let cam_target = player_pos + glam::Vec3::new(0.0, -720.0, 0.0);

    // Drive `SimulationCore` in OTS mode with camera opposite James
    let mut sim = SimulationCore::new(ScenarioKind::LetterFromSilentHeaven);
    sim.snap_player_transform(player_pos, james_yaw);
    sim.modern_camera.active_mode = GameplayCameraMode::OverTheShoulder;
    sim.modern_camera.reset_to_player(
        sim.scenario.character,
        player_pos,
        james_yaw + std::f32::consts::PI,
        &sim.camera.curr_snapshot,
    );
    for _ in 0..30 {
        sim.tick();
    }
    let (fl_origin, fl_dir) = sim.interpolated_flashlight_ray(1.0);
    let cam_fwd = (cam_target - cam_eye).normalize();
    assert!(
        fl_dir.dot(cam_fwd) < -0.5,
        "SH2-359: flashlight must shine toward camera (James's chest forward), not backward onto the wall behind him"
    );

    let view = glam::Mat4::look_at_rh(cam_eye, cam_target, glam::Vec3::NEG_Y);
    let proj = perspective_rh_reverse_z(45.0_f32.to_radians(), w as f32 / h as f32, 10.0, 8000.0);
    ctx.update_camera(proj * view, proj.inverse(), cam_eye);

    let env = lookup_draw_env("AP", 30)
        .map(|raw| apply_draw_env_fixes(raw, "ap30", LightingProfile::NativeEnhanced));
    let fl_mul = flashlight_wall_brightness_multiplier(LightingProfile::NativeEnhanced);
    let mut spot = SpotlightUniforms {
        position: [fl_origin.x, fl_origin.y, fl_origin.z, 1.0],
        direction_inner: [fl_dir.x, fl_dir.y, fl_dir.z, 0.80],
        color_outer: [1.18 * fl_mul, 1.12 * fl_mul, 0.96 * fl_mul, 0.55],
        ambient_tint: [1.0, 1.0, 1.0, 0.55],
        ..Default::default()
    };
    if let Some(ref e) = env {
        spot.set_draw_env_constants(e, 0.0, 1.0, true, LightingProfile::NativeEnhanced);
    }
    ctx.update_spotlight(&spot);

    let fog_eval = evaluate_room_fog_with_fixes(
        &RoomFogContext {
            room_id: 30,
            ..Default::default()
        },
        true,
    );
    ctx.update_fog(&FogUniforms::from_room_evaluation(
        &fog_eval,
        FogQuality::ModernVolumetric,
        true,
    ));

    ctx.render_scene(Some(&gpu_map), Some(&map_bgs), &[]);
    let rgba_fixed = readback_ldr_rgba8(&ctx);
    let luma_fixed = mean_luma(&rgba_fixed);
    if let Some(out) = proof_out_path("sh2_359_ap30_ots_flashlight_fixed.png") {
        save_png_rgba(&out, w, h, &rgba_fixed);
    }

    // Contrast against the old bug (flashlight pointing along `cam_fwd` onto the wall behind James)
    spot.direction_inner = [cam_fwd.x, cam_fwd.y, cam_fwd.z, 0.80];
    ctx.update_spotlight(&spot);
    ctx.render_scene(Some(&gpu_map), Some(&map_bgs), &[]);
    let rgba_bug = readback_ldr_rgba8(&ctx);
    let luma_bug = mean_luma(&rgba_bug);
    if let Some(out) = proof_out_path("sh2_359_ap30_ots_flashlight_old_bug.png") {
        save_png_rgba(&out, w, h, &rgba_bug);
    }
    assert!(
        luma_fixed < luma_bug - 3.0,
        "SH2-359: wall behind James must be dark when flashlight aims with James (fixed={luma_fixed:.2}, old_bug={luma_bug:.2})"
    );
}
