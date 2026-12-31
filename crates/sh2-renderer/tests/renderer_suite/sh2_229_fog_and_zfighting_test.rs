//! Regression & Layer-4 visual parity tests for `SH2-229`:
//! 1. `#7`: `fog_view_screen_fog` (`SLUS_202.28` `0x0016c1c0` / `sh2pc.exe` `FUN_00487210`)
//!    sign, projection divisor (`fogSetProjection` `0x0016c530`), alpha modulation, and
//!    3D fog particle near-plane fade (`FUN_00488a00` `sh2pc_00480000.c:5682,5715-5717`).
//! 2. `#2`, `#5`: Background fog cutoffs in Forest Trail Well (`ca12`) & Town East
//!    Underpass Exit (`cb64`) with full retail `.fcl` particle volumes and live far-clip.
//! 3. `#4`: Underpass wall corner, ceiling, and yellow right-wall poster shimmering /
//!    Z-fighting in `ca23` (`ca25..ca28.map`) under FPS camera (`near = 8.0 mm`).

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use sh2_assets::formats::fcl::parse_fcl;
use sh2_assets::formats::map::MapFile;
use sh2_assets::AssetPathResolver;
use sh2_core::config::{FogQuality, LightingProfile, OutdoorStreamingMode, WorldTextureQuality};
use sh2_core::fog::{
    evaluate_ps2_particle_floor_alpha, evaluate_room_fog_with_fixes, FogEnvParams,
    FogParticleVolume, RoomFogContext, R_FOREST_CEMETERY_ID, R_TOWN_EAST_ID,
};
use sh2_core::lighting::{apply_draw_env_fixes, lookup_draw_env, resolve_room_far_clip_mm};
use sh2_core::world::OutdoorTileStreamer;
use sh2_renderer::fog::{
    FogUniforms, GpuFogParticle, ScreenFogState, ScreenFogStepInput, PS2_DEFAULT_FOG_WIND_VEC,
    PS2_FOG_DEFAULT_COLOR_ALPHA_U8, PS2_FOG_DEFAULT_PROJECTION,
};
use sh2_renderer::light::{build_cutscene_light_uniforms, CharacterLightPool, CutsceneLightInput};
use sh2_renderer::{GpuOutdoorTilePool, RenderContext, RendererConfig};

fn readback_ldr_rgba8(ctx: &RenderContext) -> Vec<u8> {
    let w = ctx.config.width;
    let h = ctx.config.height;
    let unpadded = w * 4;
    let align = wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
    let padded = unpadded.div_ceil(align) * align;

    let staging = ctx.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("SH2-229 Readback Buffer"),
        size: u64::from(padded) * u64::from(h),
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });

    let mut enc = ctx
        .device
        .create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("SH2-229 Readback Encoder"),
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

fn upload_retail_fog_tex(ctx: &mut RenderContext, resolver: &AssetPathResolver) {
    let loader =
        sh2_assets::TextureLoader::new(resolver.data_dir.clone(), resolver.sh2e_dir.clone());
    if let Ok(tex) = loader.load_texture_for_quality("pic/effect/fog.tex", false, false) {
        ctx.upload_fog_noise_texture(&tex.rgba, tex.width as u32, tex.height as u32);
    }
}

fn build_fcl_particles(
    fcl_path: &Path,
    player_pos: glam::Vec3,
    cam_eye: glam::Vec3,
    particle_rgb: [f32; 3],
) -> (Vec<GpuFogParticle>, u8, f32) {
    let bytes = std::fs::read(fcl_path).expect("read retail .fcl");
    let fcl = parse_fcl(&bytes).expect("parse retail .fcl");
    let (_, fcl_env) = fcl
        .evaluate_area_env(player_pos.x, player_pos.z)
        .expect("evaluate_area_env");
    let env_params = FogEnvParams {
        part_num: usize::try_from(fcl_env.part_num.max(0)).unwrap_or(0),
        range_x_mm: f32::from(fcl_env.area.max(1)),
        range_z_mm: f32::from(fcl_env.area.max(1)),
        size_mm: f32::from(fcl_env.size.max(1)),
        soft_thickness_mm: f32::from(fcl_env.p3.max(1)),
        y_fix_mm: f32::from(fcl_env.y_fix),
        alt_fade_y_mm: f32::from(fcl_env.p5),
        alt_fade_span_mm: f32::from(fcl_env.p6),
        alpha_boost_y_mm: f32::from(fcl_env.p7),
        wind_type: fcl_env.wind_type,
        flags: fcl_env.flags,
        subdiv: fcl_env.subdiv,
        alpha_u8: fcl_env.alpha,
        grid_repulsion: fcl_env.grid_repulsion_f14,
    };

    let mut vol = FogParticleVolume::new(
        env_params.part_num,
        env_params.range_x_mm,
        env_params.range_z_mm,
    );
    vol.set_environment(env_params, false);
    let floor_follow = (env_params.flags & 0x08) != 0;
    let fixed_y_mm = if env_params.subdiv != 0 && !floor_follow {
        Some(env_params.y_fix_mm)
    } else {
        None
    };
    let cam_to_player = player_pos - cam_eye;
    let cam_dist = cam_to_player.length();
    let anchor = if cam_dist > sh2_core::fog::PS2_DEFAULT_FOG_VOLUME_HALF_EXTENT_MM {
        let p = cam_eye
            + (cam_to_player / cam_dist) * sh2_core::fog::PS2_DEFAULT_FOG_VOLUME_HALF_EXTENT_MM;
        [p.x, fixed_y_mm.unwrap_or(p.y), p.z]
    } else {
        [
            player_pos.x,
            fixed_y_mm.unwrap_or(player_pos.y),
            player_pos.z,
        ]
    };
    for _ in 0..90 {
        vol.step_ps2(
            1.0 / 60.0,
            None,
            anchor,
            [player_pos.x, player_pos.y, player_pos.z],
            200.0,
        );
    }
    let floor_y = if floor_follow {
        Some(player_pos.y)
    } else {
        fixed_y_mm
    };
    let out = vol
        .particles()
        .iter()
        .map(|p| {
            let wy = anchor[1] + p.local_pos[1];
            let alpha = evaluate_ps2_particle_floor_alpha(
                wy,
                p.alpha,
                env_params.alpha_u8,
                floor_y,
                env_params.size_mm,
            );
            GpuFogParticle {
                world_pos_radius: [
                    anchor[0] + p.local_pos[0],
                    wy,
                    anchor[2] + p.local_pos[2],
                    p.radius_mm,
                ],
                color_alpha: [particle_rgb[0], particle_rgb[1], particle_rgb[2], alpha],
            }
        })
        .collect();
    (out, env_params.alpha_u8, env_params.range_z_mm)
}

#[test]
fn sh2_229_repro_ca12_and_cb64_fog_cutoffs() {
    let resolver = AssetPathResolver::resolve();
    if !resolver.data_dir.join("bg/ca/ca12.map").exists()
        || !resolver.data_dir.join("bg/cb/cb64.map").exists()
    {
        return;
    }
    let Some(mut ctx) = RenderContext::new_headless(RendererConfig {
        width: 640,
        height: 360,
        enable_fog: true,
        enable_post: true,
        ..RendererConfig::default()
    }) else {
        return;
    };
    upload_retail_fog_tex(&mut ctx, &resolver);

    let out_dir = std::env::var("SH2_PREVIEW_OUT").ok().map(PathBuf::from);
    if let Some(ref d) = out_dir {
        let _ = std::fs::create_dir_all(d);
    }

    struct Scene<'a> {
        name: &'a str,
        stage_id: u16,
        stage_code: &'a str,
        room_num: u16,
        room_id: u32,
        fcl_rel: &'a str,
        plr: glam::Vec3,
        cam: glam::Vec3,
    }
    let scenes = [
        Scene {
            name: "ca12_well",
            stage_id: 4,
            stage_code: "CA",
            room_num: 12,
            room_id: R_FOREST_CEMETERY_ID,
            fcl_rel: "bg/ca/caGB.fcl",
            plr: glam::Vec3::new(15_463.4, 1_316.0, -25_801.0),
            cam: glam::Vec3::new(12_500.0, 246.0, -26_800.0),
        },
        Scene {
            name: "cb64_fence",
            stage_id: 5,
            stage_code: "CB",
            room_num: 64,
            room_id: R_TOWN_EAST_ID,
            fcl_rel: "bg/cb/cbGB.fcl",
            plr: glam::Vec3::new(105_966.9, 0.0, 32_606.7),
            cam: glam::Vec3::new(105_703.1, -1_807.5, 31_407.5),
        },
    ];

    for sc in &scenes {
        let mut streamer = OutdoorTileStreamer::new(OutdoorStreamingMode::ClassicPs2LoadBg2x2);
        let mut pool = GpuOutdoorTilePool::with_roots(
            resolver.data_dir.clone(),
            resolver.sh2e_dir.clone(),
            WorldTextureQuality::OriginalPs2,
            ctx.supports_bc_compression(),
        );
        let plan = streamer.plan(sc.stage_id, sc.plr.x, sc.plr.z);
        eprintln!(
            "[SH2-229] {} desired_blocks={:?}",
            sc.name, plan.desired_blocks
        );
        pool.apply_plan(&plan);
        wait_until_resident(&mut pool, &mut streamer, &ctx, &plan.desired_blocks, 20);

        let mut draw_items = Vec::new();
        pool.collect_draw_items(&mut draw_items);

        let raw_env = lookup_draw_env(sc.stage_code, sc.room_num).expect("DrawEnvData");
        let env = apply_draw_env_fixes(raw_env, sc.name, LightingProfile::Ps2Authentic);
        let far_clip = resolve_room_far_clip_mm(Some(raw_env), None, false, 45_000.0);
        let env_lum = env.ambient[0].max(env.ambient[1]).max(env.ambient[2]);
        let is_dark_room = env_lum < 0.45;
        ctx.set_room_clear_color(is_dark_room, None);

        let target = sc.plr + glam::Vec3::new(0.0, -900.0, 0.0);
        let view = glam::Mat4::look_at_rh(sc.cam, target, glam::Vec3::NEG_Y);
        let (proj, inv_proj) = ctx.perspective_projection(45.0_f32.to_radians(), 100.0, far_clip);
        ctx.update_camera(proj * view, inv_proj, sc.cam);

        let mut light_pool = CharacterLightPool::new();
        let light = build_cutscene_light_uniforms(
            &mut light_pool,
            &CutsceneLightInput {
                draw_env: Some(&env),
                demo_lights: &[],
                ambient_tint: [1.0, 1.0, 1.0, 1.0],
                base_amb_scale: (env_lum * 2.2).clamp(0.25, 2.2),
                is_dark_room,
                cam_eye: sc.cam,
                actor_pos: sc.plr,
                flashlight_suppressed: true,
                dark_trim: 0.0,
            },
        );
        ctx.update_spotlight(&light);

        let fog_eval = evaluate_room_fog_with_fixes(
            &RoomFogContext {
                room_id: sc.room_id,
                james_pos_y_mm: sc.plr.y,
                camera_pos_y_mm: sc.cam.y,
                ..Default::default()
            },
            false,
        );
        let (particles, alpha_u8, _area_mm) = build_fcl_particles(
            &resolver.data_dir.join(sc.fcl_rel),
            sc.plr,
            sc.cam,
            fog_eval.particle_color_rgb,
        );
        assert!(
            particles.len() >= 400,
            "{} must render full retail .fcl particle volume (got {})",
            sc.name,
            particles.len()
        );
        ctx.update_fog_particles(&particles);

        let mut vanilla_rgba = Vec::new();
        let mut volumetric_rgba = Vec::new();
        for (qname, quality) in [
            ("vanilla", FogQuality::ClassicPs2),
            ("volumetric", FogQuality::ModernVolumetric),
        ] {
            let mut screen_state = ScreenFogState::default();
            let screen_eval = screen_state.step(&ScreenFogStepInput {
                cam_delta: glam::Vec3::ZERO,
                area_size: PS2_FOG_DEFAULT_PROJECTION,
                wind_vec: PS2_DEFAULT_FOG_WIND_VEC,
                dt_scale: 1.0,
                world_view_rot: glam::Mat3::from_mat4(view),
                fog_color_a: PS2_FOG_DEFAULT_COLOR_ALPHA_U8,
                fog_alpha_param: alpha_u8,
            });
            let mut fog_u = FogUniforms::from_room_evaluation(&fog_eval, quality, false);
            fog_u.screen_fog_uv = screen_state.to_gpu_vec4(&screen_eval);
            ctx.update_fog(&fog_u);
            ctx.render_scene_multi_map(&draw_items, &[]);
            let rgba = readback_ldr_rgba8(&ctx);
            if let Some(ref d) = out_dir {
                write_ppm_rgb(
                    &d.join(format!("sh2_229_{}_{}.ppm", sc.name, qname)),
                    640,
                    360,
                    &rgba,
                );
            }
            if qname == "vanilla" {
                vanilla_rgba = rgba;
            } else {
                volumetric_rgba = rgba;
            }
        }

        // Verify upper horizon band stays smooth between Vanilla PS2 and ModernVolumetric
        let horizon_px = (640 * 120) as usize;
        let mut sum_diff = 0u64;
        for i in 0..horizon_px {
            let b = i * 4;
            let vl = (u16::from(vanilla_rgba[b])
                + u16::from(vanilla_rgba[b + 1])
                + u16::from(vanilla_rgba[b + 2]))
                / 3;
            let ml = (u16::from(volumetric_rgba[b])
                + u16::from(volumetric_rgba[b + 1])
                + u16::from(volumetric_rgba[b + 2]))
                / 3;
            sum_diff += u64::from(vl.abs_diff(ml));
        }
        let mean_diff = sum_diff as f64 / horizon_px as f64;
        assert!(
            mean_diff < 12.0,
            "SH2-229 {} horizon Vanilla vs ModernVolumetric mean_diff={mean_diff:.2} must be < 12.0",
            sc.name
        );

        if sc.name == "cb64_fence" {
            // Post-depth-fog Decal/Transparent regression guard:
            // Semi-transparent chain-link fence wires (cb64.map BatchGroup::Decal, tex=2501)
            // must blend over already-fogged distant wall/grass identically to open sky,
            // preventing the sharp L-shaped dark-wire cutoff along the background silhouette.
            let sample_region = |rgba: &[u8], x0: usize, x1: usize, y0: usize, y1: usize| {
                let mut lumas = Vec::with_capacity((x1 - x0) * (y1 - y0));
                for y in y0..y1 {
                    for x in x0..x1 {
                        let b = (y * 640 + x) * 4;
                        let luma = 0.299 * f32::from(rgba[b])
                            + 0.587 * f32::from(rgba[b + 1])
                            + 0.114 * f32::from(rgba[b + 2]);
                        lumas.push(luma);
                    }
                }
                lumas.sort_by(f32::total_cmp);
                let p5 = lumas[lumas.len() * 5 / 100];
                let mean = lumas.iter().sum::<f32>() / lumas.len() as f32;
                (p5, mean)
            };
            for (label, rgba) in [("vanilla", &vanilla_rgba), ("volumetric", &volumetric_rgba)] {
                let (lower_p5, lower_mean) = sample_region(rgba, 200, 260, 120, 165);
                let (_upper_p5, upper_mean) = sample_region(rgba, 240, 300, 50, 95);
                assert!(
                    lower_p5 >= 10.0,
                    "SH2-229 cb64_fence [{label}] wire luma over distant wall/grass p5={lower_p5:.1} dropped below 10.0 (pre-fog Decal alpha-blend cutoff regression)"
                );
                assert!(
                    (upper_mean - lower_mean).abs() < 6.0,
                    "SH2-229 cb64_fence [{label}] sky-vs-wall fence mean gap too large: upper={upper_mean:.1}, lower={lower_mean:.1}"
                );
            }
        }
    }
}

#[test]
fn sh2_229_repro_ca23_wall_ceiling_poster_shimmering() {
    let resolver = AssetPathResolver::resolve();
    if !resolver.data_dir.join("bg/ca/ca25.map").exists() {
        return;
    }
    let Some(mut ctx) = RenderContext::new_headless(RendererConfig {
        width: 640,
        height: 360,
        enable_fog: true,
        enable_post: true,
        ..RendererConfig::default()
    }) else {
        return;
    };
    upload_retail_fog_tex(&mut ctx, &resolver);

    let out_dir = std::env::var("SH2_PREVIEW_OUT").ok().map(PathBuf::from);
    if let Some(ref d) = out_dir {
        let _ = std::fs::create_dir_all(d);
    }

    // Verify ca25.map parses cleanly and contains the expected underpass batches
    let ca25_bytes = std::fs::read(resolver.data_dir.join("bg/ca/ca25.map")).expect("ca25.map");
    let ca25_map = MapFile::parse(&ca25_bytes).expect("parse ca25.map");
    assert!(
        ca25_map.batches.len() >= 10,
        "ca25.map must contain opaque, transparent, and decal underpass batches"
    );

    let mut streamer = OutdoorTileStreamer::new(OutdoorStreamingMode::ClassicPs2LoadBg2x2);
    let mut pool = GpuOutdoorTilePool::with_roots(
        resolver.data_dir.clone(),
        resolver.sh2e_dir.clone(),
        WorldTextureQuality::OriginalPs2,
        ctx.supports_bc_compression(),
    );
    let cam1 = glam::Vec3::new(-144_565.4, -840.1, -17_504.5);
    let cam2 = glam::Vec3::new(-144_698.4, -839.8, -17_357.6);
    let plan = streamer.plan(4, -144_535.1, -17_549.3);
    pool.apply_plan(&plan);
    wait_until_resident(&mut pool, &mut streamer, &ctx, &plan.desired_blocks, 20);

    let mut draw_items = Vec::new();
    pool.collect_draw_items(&mut draw_items);

    let raw_env = lookup_draw_env("CA", 25).expect("CA DrawEnvData");
    let env = apply_draw_env_fixes(raw_env, "ca25", LightingProfile::Ps2Authentic);
    let far_clip = resolve_room_far_clip_mm(Some(raw_env), None, false, 45_000.0);
    let env_lum = env.ambient[0].max(env.ambient[1]).max(env.ambient[2]);
    let is_dark_room = env_lum < 0.45;
    ctx.set_room_clear_color(is_dark_room, None);

    let fog_eval = evaluate_room_fog_with_fixes(
        &RoomFogContext {
            room_id: R_FOREST_CEMETERY_ID,
            ..Default::default()
        },
        false,
    );
    let fog_u = FogUniforms::from_room_evaluation(&fog_eval, FogQuality::ClassicPs2, false);
    ctx.update_fog(&fog_u);

    let (proj_fps, inv_proj) = ctx.perspective_projection(60.0_f32.to_radians(), 8.0, far_clip);
    for (vname, eye, yaw_deg) in [
        ("view1_wall_corner", cam1, -143.0_f32),
        ("view2_ceiling", cam2, -116.2_f32),
    ] {
        let yaw = yaw_deg.to_radians();
        let fwd = glam::Vec3::new(yaw.sin(), 0.0, yaw.cos());
        let mut light_pool = CharacterLightPool::new();
        let light = build_cutscene_light_uniforms(
            &mut light_pool,
            &CutsceneLightInput {
                draw_env: Some(&env),
                demo_lights: &[],
                ambient_tint: [1.0, 1.0, 1.0, 1.0],
                base_amb_scale: (env_lum * 2.2).clamp(0.25, 2.2),
                is_dark_room,
                cam_eye: eye,
                actor_pos: eye + fwd * 1000.0,
                flashlight_suppressed: true,
                dark_trim: 0.0,
            },
        );
        ctx.update_spotlight(&light);

        let view0 = glam::Mat4::look_at_rh(eye, eye + fwd * 1000.0, glam::Vec3::NEG_Y);
        ctx.update_camera(proj_fps * view0, inv_proj, eye);
        ctx.render_scene_multi_map(&draw_items, &[]);
        let frame0 = readback_ldr_rgba8(&ctx);
        if let Some(ref d) = out_dir {
            write_ppm_rgb(
                &d.join(format!("sh2_229_ca23_{}.ppm", vname)),
                640,
                360,
                &frame0,
            );
        }

        // Measure 1 mm jitter flips
        let eye1 = eye + glam::Vec3::new(1.0, 0.0, -1.0);
        let view1 = glam::Mat4::look_at_rh(eye1, eye1 + fwd * 1000.0, glam::Vec3::NEG_Y);
        ctx.update_camera(proj_fps * view1, inv_proj, eye1);
        ctx.render_scene_multi_map(&draw_items, &[]);
        let frame1 = readback_ldr_rgba8(&ctx);

        let mut flips = 0usize;
        for i in 0..(640 * 360) {
            let b = i * 4;
            let d = (i16::from(frame0[b]) - i16::from(frame1[b]))
                .abs()
                .max((i16::from(frame0[b + 1]) - i16::from(frame1[b + 1])).abs())
                .max((i16::from(frame0[b + 2]) - i16::from(frame1[b + 2])).abs());
            if d >= 25 {
                flips += 1;
            }
        }
        let flip_pct = flips as f64 * 100.0 / (640.0 * 360.0);
        assert!(
            flip_pct < 1.5,
            "SH2-229 ca23 {vname} 1mm-jitter flips(>=25) = {flips} ({flip_pct:.2}%) exceeded 1.5%"
        );
    }
}
