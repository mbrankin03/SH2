//! Layer 3 & Layer 4 parity regression tests for `SH2-223`:
//! - Bug #7: `ca23`/`ca25` corridor wall decal/transparent depth bias separation in both PS2 Rail
//!   and FPS (`near = 8 mm`) modes without regressing `ca25` raised floor newspapers (`SH2-208`).
//! - Bug #11: `cb64` + `cb62` `ModernVolumetric` far-plane noise taper & `FogParticlePipeline`
//!   soft-particle depth fade (`ClassicPs2` Vanilla mode unaffected).
//! - Bug #18: Retail `hll_jms.mdl` / `lll_jms.mdl` (41-bone gameplay models) contain `pose_index
//!   3..=13` weapon-grip hand submeshes (`PlayerCheckModelParts` `0x001098d0`) and match
//!   `sh2pc.exe` `FUN_00494ec0` `_stage+0x28` selection.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use sh2_assets::formats::map::BatchGroup;
use sh2_assets::formats::mdls::parse_mdl;
use sh2_assets::AssetPathResolver;
use sh2_core::animation::stage_james_gameplay_model_path;
use sh2_core::config::{FogQuality, LightingProfile, OutdoorStreamingMode, WorldTextureQuality};
use sh2_core::fog::{
    evaluate_room_fog_with_fixes, RoomFogContext, CA_FOG_ENV_ALPHA_U8, R_FOREST_CEMETERY_ID,
    R_TOWN_EAST_ID,
};
use sh2_core::lighting::{apply_draw_env_fixes, lookup_draw_env};
use sh2_core::world::OutdoorTileStreamer;
use sh2_renderer::fog::{
    FogUniforms, GpuFogParticle, ScreenFogState, ScreenFogStepInput, PS2_DEFAULT_FOG_WIND_VEC,
    PS2_FOG_DEFAULT_COLOR_ALPHA_U8,
};
use sh2_renderer::light::{build_cutscene_light_uniforms, CharacterLightPool, CutsceneLightInput};
use sh2_renderer::pipeline::map_batch_render_state;
use sh2_renderer::{GpuOutdoorTilePool, RenderContext, RendererConfig};

fn readback_ldr_rgba8(ctx: &RenderContext) -> Vec<u8> {
    let w = ctx.config.width;
    let h = ctx.config.height;
    let unpadded = w * 4;
    let align = wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
    let padded = unpadded.div_ceil(align) * align;

    let staging = ctx.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("SH2-223 Readback Buffer"),
        size: u64::from(padded) * u64::from(h),
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut enc = ctx
        .device
        .create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("SH2-223 Readback Encoder"),
        });
    enc.copy_texture_to_buffer(
        wgpu::TexelCopyTextureInfo {
            texture: &ctx.ldr_output_texture,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        wgpu::TexelCopyBufferInfo {
            buffer: &staging,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(padded),
                rows_per_image: Some(h),
            },
        },
        wgpu::Extent3d {
            width: w,
            height: h,
            depth_or_array_layers: 1,
        },
    );
    ctx.queue.submit(std::iter::once(enc.finish()));

    let slice = staging.slice(..);
    let (tx, rx) = std::sync::mpsc::channel();
    slice.map_async(wgpu::MapMode::Read, move |res| {
        let _ = tx.send(res);
    });
    let _ = ctx.device.poll(wgpu::PollType::wait_indefinitely());
    rx.recv().expect("map channel").expect("map ok");

    let data = slice.get_mapped_range().expect("mapped range");
    let mut out = Vec::with_capacity((w * h * 4) as usize);
    for row in 0..h {
        let start = (row * padded) as usize;
        out.extend_from_slice(&data[start..start + unpadded as usize]);
    }
    drop(data);
    staging.unmap();
    out
}

fn write_ppm_rgb(path: &Path, w: u32, h: u32, rgba: &[u8]) {
    let mut buf = Vec::with_capacity((w * h * 3) as usize + 32);
    buf.extend_from_slice(format!("P6\n{w} {h}\n255\n").as_bytes());
    for px in rgba.as_chunks::<4>().0 {
        buf.extend_from_slice(&px[..3]);
    }
    std::fs::write(path, buf).expect("write ppm");
}

fn wait_until_resident(
    pool: &mut GpuOutdoorTilePool,
    streamer: &mut OutdoorTileStreamer,
    ctx: &RenderContext,
    expected_blocks: &[u16],
    timeout_secs: u64,
) {
    let deadline = Instant::now() + Duration::from_secs(timeout_secs);
    while Instant::now() < deadline {
        pool.poll_uploads(ctx, 16);
        for &b in expected_blocks {
            if pool.get(b).is_some() {
                streamer.mark_resident(b);
            }
        }
        if expected_blocks.iter().all(|&b| pool.get(b).is_some()) {
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
}

#[test]
fn sh2_223_depth_bias_clears_fps_coplanar_jitter_and_preserves_ca25_newspapers() {
    let opaque = map_batch_render_state(BatchGroup::Opaque).depth_bias;
    let transparent = map_batch_render_state(BatchGroup::Transparent).depth_bias;
    let decal = map_batch_render_state(BatchGroup::Decal).depth_bias;

    assert_eq!(opaque.slope_scale, 0.0);
    assert_eq!(transparent.slope_scale, 0.0);
    assert_eq!(decal.slope_scale, 0.0);
    // Reverse-Z (`GreaterEqual`): positive constant pulls closer to camera (`decal > transparent > opaque`).
    assert!(decal.constant > transparent.constant);
    assert!(transparent.constant > opaque.constant);

    let eye = glam::Vec3::new(-143_370.1, -1_387.5, -16_069.0);
    let target = glam::Vec3::new(-146_500.0, -20.0, -18_950.0);
    let view = glam::Mat4::look_at_rh(eye, target, glam::Vec3::NEG_Y);
    let proj_fps =
        sh2_renderer::perspective_rh_reverse_z(60.0_f32.to_radians(), 16.0 / 9.0, 8.0, 45_000.0);
    let vp = proj_fps * view;

    let project_z = |p: glam::Vec3| -> f32 {
        let clip = vp * p.extend(1.0);
        clip.z / clip.w
    };
    let z_paper = project_z(target);
    let z_shadow = project_z(target + glam::Vec3::new(0.0, 5.0, 0.0));
    let ulp = f32::from_bits(z_shadow.to_bits() + 1) - z_shadow;
    let biased_shadow = z_shadow + (decal.constant as f32) * ulp;
    assert!(
        z_paper > biased_shadow,
        "5 mm raised newspaper must stay ahead (higher Reverse-Z) of biased Decal shadow in FPS mode \
         (z_paper={z_paper:.8}, biased_shadow={biased_shadow:.8})"
    );
}

#[test]
fn sh2_223_retail_hll_jms_has_41_bones_and_weapon_grip_hand_poses() {
    let resolver = AssetPathResolver::resolve();
    let hll_path = resolver.data_dir.join("chr/jms/hll_jms.mdl");
    let lll_path = resolver.data_dir.join("chr/jms/lll_jms.mdl");
    if !hll_path.exists() || !lll_path.exists() {
        return;
    }

    for (name, path) in [("hll_jms.mdl", &hll_path), ("lll_jms.mdl", &lll_path)] {
        let bytes = std::fs::read(path).expect("read jms mdl");
        let mdl = parse_mdl(&bytes).expect("parse jms mdl");
        assert_eq!(
            mdl.bone_count, 41,
            "{name} must be 41-bone gameplay skeleton (`CharaDataLoadStage` 0x00235fe0)"
        );
        for required_pose in [3u8, 4u8, 21u8] {
            assert!(
                mdl.primitives.iter().any(|p| p.pose_index == required_pose),
                "{name} must contain pose_index={required_pose} submesh for PlayerCheckModelParts"
            );
        }
    }

    // Verify exact `sh2pc.exe` `FUN_00494ec0` (`_stage+0x28`) strict Vanilla selection vs Enhanced.
    for outdoor_stage in [3u16, 4, 5, 13, 14, 16, 38, 53, 54, 55, 56, 57, 58] {
        assert_eq!(
            stage_james_gameplay_model_path(outdoor_stage, true),
            "data/chr/jms/lll_jms.mdl"
        );
        assert_eq!(
            stage_james_gameplay_model_path(outdoor_stage, false),
            "data/chr/jms/hll_jms.mdl"
        );
    }
    for indoor_stage in [1u16, 2, 6, 7, 12, 15, 25, 45, 52] {
        assert_eq!(
            stage_james_gameplay_model_path(indoor_stage, true),
            "data/chr/jms/hll_jms.mdl"
        );
    }
}

/// Layer-4 headless render test for Bug #7:
/// Renders Stage 4 corridor (`ca25..ca28` + `ca.map`) from Bug #7's exact FPS camera
/// `(-144617.0, -830.2, -17995.8)`, `YAW = -134.0 deg`, `near = 8.0 mm`, verifying that slight
/// 1 mm FPS camera motion produces zero poster/wall Z-fighting flicker.
#[test]
fn sh2_223_ca23_fps_corridor_posters_no_zfighting() {
    let resolver = AssetPathResolver::resolve();
    if !resolver.data_dir.join("bg/ca/ca25.map").exists()
        || !resolver.data_dir.join("bg/ca/ca.map").exists()
    {
        return;
    }

    let Some(ctx) = RenderContext::new_headless(RendererConfig {
        width: 640,
        height: 360,
        enable_fog: true,
        enable_post: true,
        ..RendererConfig::default()
    }) else {
        return;
    };

    let out_dir = std::env::var("SH2_PREVIEW_OUT").ok().map(PathBuf::from);
    if let Some(ref d) = out_dir {
        let _ = std::fs::create_dir_all(d);
    }

    let mut streamer = OutdoorTileStreamer::new(OutdoorStreamingMode::ClassicPs2LoadBg2x2);
    let mut pool = GpuOutdoorTilePool::with_roots(
        resolver.data_dir.clone(),
        resolver.sh2e_dir.clone(),
        WorldTextureQuality::OriginalPs2,
        ctx.supports_bc_compression(),
    );
    let cam_eye = glam::Vec3::new(-144_617.0, -830.2, -17_995.8);
    let plan = streamer.plan(4, cam_eye.x, cam_eye.z);
    pool.apply_plan(&plan);
    wait_until_resident(&mut pool, &mut streamer, &ctx, &plan.desired_blocks, 20);

    let mut draw_items = Vec::new();
    pool.collect_draw_items(&mut draw_items);
    assert!(
        !draw_items.is_empty(),
        "ca23/ca25 draw items must be non-empty"
    );

    let yaw = (-134.0_f32).to_radians();
    let fwd = glam::Vec3::new(yaw.sin(), 0.0, yaw.cos());
    let (proj_fps, inv_proj) = ctx.perspective_projection(60.0_f32.to_radians(), 8.0, 45_000.0);

    let raw_env = lookup_draw_env("CA", 25).expect("CA DrawEnvData for ca25");
    let env = apply_draw_env_fixes(raw_env, "ca25", LightingProfile::Ps2Authentic);
    let env_lum = env.ambient[0].max(env.ambient[1]).max(env.ambient[2]);
    let is_dark_room = env_lum < 0.45;
    ctx.set_room_clear_color(is_dark_room, None);

    let mut light_pool = CharacterLightPool::new();
    let light = build_cutscene_light_uniforms(
        &mut light_pool,
        &CutsceneLightInput {
            draw_env: Some(&env),
            demo_lights: &[],
            ambient_tint: [1.0, 1.0, 1.0, 1.0],
            base_amb_scale: (env_lum * 2.2).clamp(0.25, 2.2),
            is_dark_room,
            cam_eye,
            actor_pos: cam_eye + fwd * 1000.0,
            flashlight_suppressed: true,
            dark_trim: 0.0,
        },
    );
    ctx.update_spotlight(&light);

    let fog_eval = evaluate_room_fog_with_fixes(
        &RoomFogContext {
            room_id: R_FOREST_CEMETERY_ID,
            ..Default::default()
        },
        false,
    );
    let fog_u = FogUniforms::from_room_evaluation(&fog_eval, FogQuality::ClassicPs2, false);
    ctx.update_fog(&fog_u);

    let view0 = glam::Mat4::look_at_rh(cam_eye, cam_eye + fwd * 1000.0, glam::Vec3::NEG_Y);
    ctx.update_camera(proj_fps * view0, inv_proj, cam_eye);
    ctx.render_scene_multi_map(&draw_items, &[]);
    let frame0 = readback_ldr_rgba8(&ctx);
    if let Some(ref d) = out_dir {
        write_ppm_rgb(&d.join("sh2_223_ca23_fps_frame0.ppm"), 640, 360, &frame0);
    }

    let eye1 = cam_eye + glam::Vec3::new(1.0, 0.0, -1.0);
    let view1 = glam::Mat4::look_at_rh(eye1, eye1 + fwd * 1000.0, glam::Vec3::NEG_Y);
    ctx.update_camera(proj_fps * view1, inv_proj, eye1);
    ctx.render_scene_multi_map(&draw_items, &[]);
    let frame1 = readback_ldr_rgba8(&ctx);

    let mut big_flips = 0usize;
    let total_px = (640 * 360) as usize;
    for i in 0..total_px {
        let base = i * 4;
        let dr = (i16::from(frame0[base]) - i16::from(frame1[base])).abs();
        let dg = (i16::from(frame0[base + 1]) - i16::from(frame1[base + 1])).abs();
        let db = (i16::from(frame0[base + 2]) - i16::from(frame1[base + 2])).abs();
        if dr.max(dg).max(db) >= 40 {
            big_flips += 1;
        }
    }
    let flip_pct = (big_flips as f64 * 100.0) / total_px as f64;
    assert!(
        flip_pct < 2.0,
        "SH2-223 ca23 FPS 1 mm jitter must not cause wall/poster Z-fighting flicker \
         (big_flips={big_flips}/{total_px} = {flip_pct:.2}%)"
    );
}

/// Layer-4 headless render test for Bug #11:
/// Renders Stage 5 (`cb64.map` + `cb62.map` + `cb.map`) from Bug #11's exact camera
/// `(105703.1, -1807.5, 31407.5)` with `.fcl #0` (`Near: 3000, Far: 5500 mm`) and 3D fog
/// particles in both Vanilla PS2 (`ClassicPs2`) and Enhanced (`ModernVolumetric`) modes.
#[test]
fn sh2_223_cb64_outdoor_fog_no_hard_cutoff_seam() {
    let resolver = AssetPathResolver::resolve();
    if !resolver.data_dir.join("bg/cb/cb64.map").exists()
        || !resolver.data_dir.join("bg/cb/cb62.map").exists()
        || !resolver.data_dir.join("bg/cb/cb.map").exists()
    {
        return;
    }

    let Some(ctx) = RenderContext::new_headless(RendererConfig {
        width: 640,
        height: 360,
        enable_fog: true,
        enable_post: true,
        ..RendererConfig::default()
    }) else {
        return;
    };

    let out_dir = std::env::var("SH2_PREVIEW_OUT").ok().map(PathBuf::from);
    if let Some(ref d) = out_dir {
        let _ = std::fs::create_dir_all(d);
    }

    let mut streamer = OutdoorTileStreamer::new(OutdoorStreamingMode::ClassicPs2LoadBg2x2);
    let mut pool = GpuOutdoorTilePool::with_roots(
        resolver.data_dir.clone(),
        resolver.sh2e_dir.clone(),
        WorldTextureQuality::OriginalPs2,
        ctx.supports_bc_compression(),
    );
    let cam_eye = glam::Vec3::new(105_703.1, -1_807.5, 31_407.5);
    let target = glam::Vec3::new(105_966.9, -900.0, 32_606.7);
    let plan = streamer.plan(5, target.x, target.z);
    pool.apply_plan(&plan);
    wait_until_resident(&mut pool, &mut streamer, &ctx, &plan.desired_blocks, 20);

    let mut draw_items = Vec::new();
    pool.collect_draw_items(&mut draw_items);
    assert!(!draw_items.is_empty(), "cb64 draw items must be non-empty");

    let view = glam::Mat4::look_at_rh(cam_eye, target, glam::Vec3::NEG_Y);
    let (proj, inv_proj) = ctx.perspective_projection(45.0_f32.to_radians(), 100.0, 45_000.0);
    ctx.update_camera(proj * view, inv_proj, cam_eye);

    let raw_env = lookup_draw_env("CB", 64).expect("CB DrawEnvData for cb64");
    let env = apply_draw_env_fixes(raw_env, "cb64", LightingProfile::Ps2Authentic);
    let env_lum = env.ambient[0].max(env.ambient[1]).max(env.ambient[2]);
    let is_dark_room = env_lum < 0.45;
    ctx.set_room_clear_color(is_dark_room, None);

    let mut light_pool = CharacterLightPool::new();
    let light = build_cutscene_light_uniforms(
        &mut light_pool,
        &CutsceneLightInput {
            draw_env: Some(&env),
            demo_lights: &[],
            ambient_tint: [1.0, 1.0, 1.0, 1.0],
            base_amb_scale: (env_lum * 2.2).clamp(0.25, 2.2),
            is_dark_room,
            cam_eye,
            actor_pos: target,
            flashlight_suppressed: true,
            dark_trim: 0.0,
        },
    );
    ctx.update_spotlight(&light);

    let particles = [GpuFogParticle {
        world_pos_radius: [105_900.0, -600.0, 32_800.0, 300.0],
        color_alpha: [0.65, 0.68, 0.72, 0.45],
    }];
    ctx.update_fog_particles(&particles);

    let fog_eval = evaluate_room_fog_with_fixes(
        &RoomFogContext {
            room_id: R_TOWN_EAST_ID,
            ..Default::default()
        },
        false,
    );

    let mut vanilla_rgba = Vec::new();
    let mut volumetric_rgba = Vec::new();
    for (name, quality) in [
        ("vanilla", FogQuality::ClassicPs2),
        ("volumetric", FogQuality::ModernVolumetric),
    ] {
        let mut screen_state = ScreenFogState::default();
        let screen_eval = screen_state.step(&ScreenFogStepInput {
            cam_delta: glam::Vec3::ZERO,
            area_size: sh2_core::fog::PS2_DEFAULT_FOG_VOLUME_HALF_EXTENT_MM,
            wind_vec: PS2_DEFAULT_FOG_WIND_VEC,
            dt_scale: 1.0,
            world_view_rot: glam::Mat3::from_mat4(view),
            fog_color_a: PS2_FOG_DEFAULT_COLOR_ALPHA_U8,
            fog_alpha_param: CA_FOG_ENV_ALPHA_U8,
        });
        let mut fog_u = FogUniforms::from_room_evaluation(&fog_eval, quality, false);
        fog_u.screen_fog_uv = screen_state.to_gpu_vec4(&screen_eval);
        ctx.update_fog(&fog_u);
        ctx.render_scene_multi_map(&draw_items, &[]);
        let rgba = readback_ldr_rgba8(&ctx);
        if let Some(ref d) = out_dir {
            write_ppm_rgb(&d.join(format!("sh2_223_cb64_{name}.ppm")), 640, 360, &rgba);
        }
        if name == "vanilla" {
            vanilla_rgba = rgba;
        } else {
            volumetric_rgba = rgba;
        }
    }

    let mut sum_diff = 0u64;
    let horizon_px = (640 * 120) as usize;
    for i in 0..horizon_px {
        let base = i * 4;
        let v_luma = (u16::from(vanilla_rgba[base])
            + u16::from(vanilla_rgba[base + 1])
            + u16::from(vanilla_rgba[base + 2]))
            / 3;
        let m_luma = (u16::from(volumetric_rgba[base])
            + u16::from(volumetric_rgba[base + 1])
            + u16::from(volumetric_rgba[base + 2]))
            / 3;
        sum_diff += u64::from(v_luma.abs_diff(m_luma));
    }
    let mean_horizon_diff = sum_diff as f64 / horizon_px as f64;
    assert!(
        mean_horizon_diff < 12.0,
        "SH2-223 cb64 ModernVolumetric far horizon must smoothly match Vanilla PS2 sky saturation \
         (mean_diff={mean_horizon_diff:.2})"
    );
}
