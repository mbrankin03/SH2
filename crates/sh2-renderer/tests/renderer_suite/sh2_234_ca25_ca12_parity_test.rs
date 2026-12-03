//! Layer-4 regression & visual parity tests for `SH2-234`:
//! 1. `ca25` tunnel ceiling/corner z-fighting eliminated across FPS (`fov = 75 deg`, `near = 8.0 mm`,
//!    `far = 11_000.0 mm`) and PS2 Rail (`near = 25.0 mm`, `far = 11_000.0 mm`) in both Vanilla PS2
//!    and Enhanced modes via full Reverse-Z (`Depth32Float`, `near=1.0 -> far=0.0`, `GreaterEqual`).

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use sh2_assets::AssetPathResolver;
use sh2_core::config::{FogQuality, LightingProfile, OutdoorStreamingMode, WorldTextureQuality};
use sh2_core::fog::{evaluate_room_fog_with_fixes, RoomFogContext, R_FOREST_CEMETERY_ID};
use sh2_core::lighting::{apply_draw_env_fixes, lookup_draw_env, resolve_room_far_clip_mm};
use sh2_core::world::OutdoorTileStreamer;
use sh2_renderer::fog::FogUniforms;
use sh2_renderer::light::{
    build_cutscene_light_uniforms, CharacterLightPool, CutsceneLightInput, SpotlightUniforms,
};
use sh2_renderer::{GpuOutdoorTilePool, RenderContext, RendererConfig};

fn readback_ldr_rgba8(ctx: &RenderContext) -> Vec<u8> {
    let w = ctx.config.width;
    let h = ctx.config.height;
    let unpadded = w * 4;
    let align = wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
    let padded = unpadded.div_ceil(align) * align;

    let staging = ctx.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("SH2-234 Readback Buffer"),
        size: u64::from(padded) * u64::from(h),
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });

    let mut enc = ctx
        .device
        .create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("SH2-234 Readback Encoder"),
        });
    enc.copy_texture_to_buffer(
        wgpu::ImageCopyTexture {
            texture: &ctx.ldr_output_texture,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        wgpu::ImageCopyBuffer {
            buffer: &staging,
            layout: wgpu::ImageDataLayout {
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
    ctx.device.poll(wgpu::Maintain::Wait);
    rx.recv().expect("map channel").expect("map ok");

    let data = slice.get_mapped_range();
    let mut out = Vec::with_capacity((w * h * 4) as usize);
    for row in 0..h {
        let start = (row * padded) as usize;
        out.extend_from_slice(&data[start..start + unpadded as usize]);
    }
    drop(data);
    staging.unmap();
    out
}

fn save_png_rgba(path: &Path, w: u32, h: u32, rgba: &[u8]) {
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    image::save_buffer(path, rgba, w, h, image::ColorType::Rgba8).expect("save png");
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
            return;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    panic!("Timed out waiting for ca tiles {expected_blocks:?}");
}

#[test]
fn sh2_234_ca25_report4_fps_and_rail_stability() {
    let resolver = AssetPathResolver::resolve();
    if !resolver.data_dir.join("bg/ca/ca25.map").exists() {
        return;
    }
    let out_dir = std::env::var("SH2_PREVIEW_OUT").ok().map(PathBuf::from);

    let Some(ctx) = RenderContext::new_headless(RendererConfig {
        width: 640,
        height: 360,
        enable_hdr: true,
        enable_fog: true,
        enable_post: true,
    }) else {
        return;
    };

    // Exact Report #4 (`note_20261203_175628_flickering_on_the_ceiling_and_corner`) telemetry:
    // ca25 tunnel (`ca25..ca28` loaded), eye `[-144365.94, -840.746, -17464.57]`,
    // yaw `-123.38062 deg`, `fov = 75 deg`, `near = 8.0 mm`, `far = 11000.0 mm`.
    let report4_eye = glam::Vec3::new(-144_365.94, -840.746, -17_464.57);
    let yaw = (-123.38062_f32).to_radians();
    let fwd = glam::Vec3::new(yaw.sin(), 0.0, yaw.cos());
    let target = report4_eye + fwd * 2_000.0 + glam::Vec3::new(0.0, -180.0, 0.0);

    let raw_env = lookup_draw_env("CA", 25).expect("CA DrawEnvData[25]");

    let tiers: [(&str, WorldTextureQuality, FogQuality, LightingProfile, bool); 2] = [
        (
            "vanilla",
            WorldTextureQuality::OriginalPs2,
            FogQuality::ClassicPs2,
            LightingProfile::Ps2Authentic,
            false,
        ),
        (
            "enhanced",
            if resolver.sh2e_dir.is_some() {
                WorldTextureQuality::Ai4kMaster
            } else {
                WorldTextureQuality::OriginalPs2
            },
            FogQuality::ModernVolumetric,
            LightingProfile::EnhancedEdition,
            true,
        ),
    ];

    for (tier_name, tex_q, fog_q, light_p, sh2ee_fixes) in tiers {
        let far_clip = resolve_room_far_clip_mm(Some(raw_env), None, sh2ee_fixes, 45_000.0);
        let expected_far = if sh2ee_fixes { 11_000.0 } else { 7_500.0 };
        assert!(
            (far_clip - expected_far).abs() < 1.0,
            "ca25 {tier_name} far clip must resolve to {expected_far} mm, got {far_clip}"
        );
        let mut streamer = OutdoorTileStreamer::new(OutdoorStreamingMode::ClassicPs2LoadBg2x2);
        let mut pool = GpuOutdoorTilePool::with_roots(
            resolver.data_dir.clone(),
            resolver.sh2e_dir.clone(),
            tex_q,
            ctx.supports_bc_compression(),
        );
        let plan = streamer.plan(4, -144_322.64, -17_436.11);
        pool.apply_plan(&plan);
        wait_until_resident(&mut pool, &mut streamer, &ctx, &plan.desired_blocks, 20);
        let mut draw_items = Vec::new();
        pool.collect_draw_items(&mut draw_items);

        let env = apply_draw_env_fixes(raw_env, "ca25", light_p);
        let env_lum = env.ambient[0].max(env.ambient[1]).max(env.ambient[2]);
        let is_dark_room = env_lum < 0.45;
        ctx.set_room_clear_color(is_dark_room, None);

        let fog_eval = evaluate_room_fog_with_fixes(
            &RoomFogContext {
                room_id: R_FOREST_CEMETERY_ID,
                ..Default::default()
            },
            sh2ee_fixes,
        );
        let fog_u = FogUniforms::from_room_evaluation(&fog_eval, fog_q, false);
        ctx.update_fog(&fog_u);

        let mut light_pool = CharacterLightPool::new();
        let light = build_cutscene_light_uniforms(
            &mut light_pool,
            &CutsceneLightInput {
                draw_env: Some(&env),
                demo_lights: &[],
                ambient_tint: [1.0, 1.0, 1.0, 1.0],
                base_amb_scale: (env_lum * 2.2).clamp(0.25, 2.2),
                is_dark_room,
                cam_eye: report4_eye,
                actor_pos: target,
                flashlight_suppressed: true,
            },
        );
        ctx.update_spotlight(&light);

        for (cam_label, fov_deg, near_mm) in [("fps75", 75.0_f32, 8.0_f32), ("rail", 45.0, 25.0)] {
            let (proj, inv_proj) =
                ctx.perspective_projection(fov_deg.to_radians(), near_mm, far_clip);
            let view0 = glam::Mat4::look_at_rh(report4_eye, target, glam::Vec3::NEG_Y);
            ctx.update_camera(proj * view0, inv_proj, report4_eye);
            ctx.render_scene_multi_map(&draw_items, &[]);
            let frame0 = readback_ldr_rgba8(&ctx);
            if let Some(ref d) = out_dir {
                save_png_rgba(
                    &d.join(format!("sh2_234_ca25_{tier_name}_{cam_label}.png")),
                    640,
                    360,
                    &frame0,
                );
            }

            let non_bg = frame0
                .as_chunks::<4>()
                .0
                .iter()
                .filter(|px| px[0] > 8 || px[1] > 8 || px[2] > 8)
                .count();
            assert!(
                non_bg > 50_000,
                "ca25 {tier_name}/{cam_label} must render visible tunnel geometry (non_bg={non_bg})"
            );

            // Sub-millimeter camera perturbation must not trigger coplanar ceiling/corner flips.
            let eye1 = report4_eye + glam::Vec3::new(0.5, 0.25, -0.5);
            let target1 = target + glam::Vec3::new(0.5, 0.25, -0.5);
            let view1 = glam::Mat4::look_at_rh(eye1, target1, glam::Vec3::NEG_Y);
            ctx.update_camera(proj * view1, inv_proj, eye1);
            ctx.render_scene_multi_map(&draw_items, &[]);
            let frame1 = readback_ldr_rgba8(&ctx);

            let mut flips = 0usize;
            for i in 0..(640 * 360) {
                let b = i * 4;
                let d = (i16::from(frame0[b]) - i16::from(frame1[b]))
                    .abs()
                    .max((i16::from(frame0[b + 1]) - i16::from(frame1[b + 1])).abs())
                    .max((i16::from(frame0[b + 2]) - i16::from(frame1[b + 2])).abs());
                if d >= 20 {
                    flips += 1;
                }
            }
            let flip_pct = flips as f64 * 100.0 / (640.0 * 360.0);
            assert!(
                flip_pct < 0.5,
                "SH2-234 ca25 {tier_name}/{cam_label} jitter flips(>=20)={flips} ({flip_pct:.3}%) must be <0.5%"
            );
        }

        // High-contrast bright-lit pass (`fov = 75`, `near = 8.0`) exposing ceiling & corner
        // seams at full contrast without dark ambient/fog compression (matching `sh2_208`).
        ctx.update_fog(&FogUniforms {
            density: 0.0,
            ..Default::default()
        });
        ctx.update_spotlight(&SpotlightUniforms {
            position: [report4_eye.x, report4_eye.y, report4_eye.z, 0.0],
            color_outer: [0.0, 0.0, 0.0, 0.0],
            ambient_tint: [1.0, 1.0, 1.0, 1.0],
            map_ambient_c19: [1.0, 1.0, 1.0, 1.0],
            map_base_color_c20: [1.4, 1.4, 1.4, 0.0],
            map_base_ambient_c21: [1.0, 1.0, 1.0, 0.0],
            map_vertex_ambient_c22: [1.0, 1.0, 1.0, 0.0],
            ..Default::default()
        });
        let (proj_fps, inv_proj_fps) =
            ctx.perspective_projection(75.0_f32.to_radians(), 8.0, far_clip);
        let view0 = glam::Mat4::look_at_rh(report4_eye, target, glam::Vec3::NEG_Y);
        ctx.update_camera(proj_fps * view0, inv_proj_fps, report4_eye);
        ctx.render_scene_multi_map(&draw_items, &[]);
        let lit0 = readback_ldr_rgba8(&ctx);
        if let Some(ref d) = out_dir {
            save_png_rgba(
                &d.join(format!("sh2_234_ca25_{tier_name}_fps75_lit.png")),
                640,
                360,
                &lit0,
            );
        }
        let eye1 = report4_eye + glam::Vec3::new(0.5, 0.25, -0.5);
        let target1 = target + glam::Vec3::new(0.5, 0.25, -0.5);
        let view1 = glam::Mat4::look_at_rh(eye1, target1, glam::Vec3::NEG_Y);
        ctx.update_camera(proj_fps * view1, inv_proj_fps, eye1);
        ctx.render_scene_multi_map(&draw_items, &[]);
        let lit1 = readback_ldr_rgba8(&ctx);
        let mut lit_flips = 0usize;
        for i in 0..(640 * 360) {
            let b = i * 4;
            let d = (i16::from(lit0[b]) - i16::from(lit1[b]))
                .abs()
                .max((i16::from(lit0[b + 1]) - i16::from(lit1[b + 1])).abs())
                .max((i16::from(lit0[b + 2]) - i16::from(lit1[b + 2])).abs());
            if d >= 25 {
                lit_flips += 1;
            }
        }
        let lit_flip_pct = lit_flips as f64 * 100.0 / (640.0 * 360.0);
        assert!(
            lit_flip_pct < 0.75,
            "SH2-234 ca25 {tier_name}/fps75_lit high-contrast ceiling/corner flips(>=25)={lit_flips} ({lit_flip_pct:.3}%) must be <0.75%"
        );
    }
}
