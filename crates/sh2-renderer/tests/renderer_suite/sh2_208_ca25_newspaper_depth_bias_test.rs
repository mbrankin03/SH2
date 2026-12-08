//! Regression & headless visual parity tests for `SH2-208`:
//! Stage 4 tunnel floor newspaper (`ca25.map`) depth-bias & Z-fighting parity.
//!
//! Ground-truth references (`sh2pc.exe`):
//! - `FUN_005b4cc0` (`0x005b4cc0`): sets `D3DRS_ZBIAS (0x2f) = 1` for both Opaque (`iVar2 == 0`)
//!   and Transparent (`iVar2 == 1`) `.map` passes.
//! - `LAB_005b1694` (`0x005b1694`, `sh2pc_005a0000.c:7567-7568`): sets
//!   `D3DRS_ZBIAS (0x2f) = *(u32*)(&DAT_006bce50 + DAT_00a333c4 * 0x10)` (`2` or `4` from the
//!   16-byte stride table at `0x006bce48`: row 0 `(1, 0, 2, 15)`, row 1 `(1, 0, 4, 15)`).
//!   D3D8 `D3DRS_ZBIAS` is a pure integer constant depth offset with zero slope-scale bias.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use sh2_assets::formats::map::{BatchGroup, MapFile};
use sh2_assets::AssetPathResolver;
use sh2_core::config::{FogQuality, LightingProfile, OutdoorStreamingMode, WorldTextureQuality};
use sh2_core::fog::{
    evaluate_room_fog_with_fixes, RoomFogContext, CA_FOG_ENV_ALPHA_U8, R_FOREST_CEMETERY_ID,
};
use sh2_core::lighting::{apply_draw_env_fixes, lookup_draw_env};
use sh2_core::world::OutdoorTileStreamer;
use sh2_renderer::fog::{
    FogUniforms, ScreenFogState, ScreenFogStepInput, PS2_DEFAULT_FOG_WIND_VEC,
    PS2_FOG_DEFAULT_COLOR_ALPHA_U8,
};
use sh2_renderer::light::{
    build_cutscene_light_uniforms, CharacterLightPool, CutsceneLightInput, SpotlightUniforms,
};
use sh2_renderer::pipeline::map_batch_render_state;
use sh2_renderer::{GpuOutdoorTilePool, RenderContext, RendererConfig};

/// Stage 4 tunnel entrance camera from `SH2-208` (PS2 world mm, Y-down).
const CA25_TUNNEL_CAM_EYE: glam::Vec3 = glam::Vec3::new(-143_370.1, -1_387.5, -16_069.0);
/// Stage 4 tunnel floor newspaper cluster target in `ca25.map` (PS2 world mm, Y-down).
/// Verified in retail `data/bg/ca/ca25.map`: `tex=2475` (`Opaque`) sits at `Y = -20..-15 mm`
/// directly above `tex=2388` (`Decal` drop-shadow) at `Y = -15..-10 mm` (`5 mm` vertical offset).
const CA25_NEWSPAPER_TARGET: glam::Vec3 = glam::Vec3::new(-146_500.0, -20.0, -18_950.0);

fn readback_ldr_rgba8(ctx: &RenderContext) -> Vec<u8> {
    let w = ctx.config.width;
    let h = ctx.config.height;
    let unpadded = w * 4;
    let align = wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
    let padded = unpadded.div_ceil(align) * align;

    let staging = ctx.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("SH2-208 Readback Buffer"),
        size: u64::from(padded) * u64::from(h),
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });

    let mut enc = ctx
        .device
        .create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("SH2-208 Readback Encoder"),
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

fn write_ppm_rgb(path: &Path, w: u32, h: u32, rgba: &[u8]) {
    let mut buf = Vec::with_capacity((w * h * 3) as usize + 32);
    buf.extend_from_slice(format!("P6\n{w} {h}\n255\n").as_bytes());
    for px in rgba.as_chunks::<4>().0 {
        buf.extend_from_slice(&px[..3]);
    }
    std::fs::write(path, buf).expect("write ppm");
}

/// Projects all triangles of `ca25.map` batches matching `target_tex_id`, `target_group`, and
/// vertex Y-elevation range (`y_min..=y_max`, PS2 Y-down mm) into `width x height` pixel
/// coordinates using `vp`, returning the deduplicated list of covered `(x, y)` pixels.
fn project_map_texture_pixels(
    map: &MapFile,
    target_tex_id: u16,
    target_group: BatchGroup,
    y_range: std::ops::RangeInclusive<f32>,
    vp: glam::Mat4,
    width: u32,
    height: u32,
) -> Vec<(usize, usize)> {
    let mut covered = vec![false; (width * height) as usize];
    let wf = width as f32;
    let hf = height as f32;

    let to_screen = |p: [f32; 3]| -> Option<glam::Vec2> {
        let clip = vp * glam::Vec4::new(p[0], p[1], p[2], 1.0);
        if clip.w <= 1e-4 {
            return None;
        }
        let ndc = clip.truncate() / clip.w;
        if !(0.0..=1.0).contains(&ndc.z) {
            return None;
        }
        Some(glam::Vec2::new(
            (ndc.x * 0.5 + 0.5) * wf,
            (0.5 - ndc.y * 0.5) * hf,
        ))
    };

    let edge = |a: glam::Vec2, b: glam::Vec2, p: glam::Vec2| -> f32 {
        (p.x - a.x) * (b.y - a.y) - (p.y - a.y) * (b.x - a.x)
    };

    for batch in &map.batches {
        if batch.group != target_group {
            continue;
        }
        let Some(mat) = map.materials.get(batch.material_index) else {
            continue;
        };
        if mat.texture_id != target_tex_id {
            continue;
        }
        for tri in batch.indices.as_chunks::<3>().0 {
            let p0 = batch.positions[tri[0] as usize];
            let p1 = batch.positions[tri[1] as usize];
            let p2 = batch.positions[tri[2] as usize];
            if !y_range.contains(&p0[1]) || !y_range.contains(&p1[1]) || !y_range.contains(&p2[1]) {
                continue;
            }
            let Some(a) = to_screen(p0) else {
                continue;
            };
            let Some(b) = to_screen(p1) else {
                continue;
            };
            let Some(c) = to_screen(p2) else {
                continue;
            };
            let area = edge(a, b, c);
            if area.abs() < 1e-4 {
                continue;
            }
            let min_x = a.x.min(b.x).min(c.x).floor().max(0.0) as usize;
            let max_x = a.x.max(b.x).max(c.x).ceil().min(wf - 1.0) as usize;
            let min_y = a.y.min(b.y).min(c.y).floor().max(0.0) as usize;
            let max_y = a.y.max(b.y).max(c.y).ceil().min(hf - 1.0) as usize;
            for y in min_y..=max_y {
                for x in min_x..=max_x {
                    let p = glam::Vec2::new(x as f32 + 0.5, y as f32 + 0.5);
                    let w0 = edge(b, c, p);
                    let w1 = edge(c, a, p);
                    let w2 = edge(a, b, p);
                    let inside = if area > 0.0 {
                        w0 >= 0.0 && w1 >= 0.0 && w2 >= 0.0
                    } else {
                        w0 <= 0.0 && w1 <= 0.0 && w2 <= 0.0
                    };
                    if inside {
                        covered[y * width as usize + x] = true;
                    }
                }
            }
        }
    }

    let mut out = Vec::new();
    for y in 0..height as usize {
        for x in 0..width as usize {
            if covered[y * width as usize + x] {
                out.push((x, y));
            }
        }
    }
    out
}

fn pixel_luma(rgba: &[u8], width: usize, x: usize, y: usize) -> u16 {
    let i = (y * width + x) * 4;
    (u16::from(rgba[i]) + u16::from(rgba[i + 1]) + u16::from(rgba[i + 2])) / 3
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
        for block_no in pool.poll_uploads(ctx, 4) {
            streamer.mark_resident(block_no);
        }
        if expected_blocks.iter().all(|&b| pool.get(b).is_some()) {
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// Deterministic golden-vector verification of `sh2pc.exe` `D3DRS_ZBIAS` depth-bias parity
/// across all three `.map` [`BatchGroup`] pipelines.
#[test]
fn sh2_208_depth_bias_matches_sh2pc_d3drs_zbias() {
    let opaque = map_batch_render_state(BatchGroup::Opaque);
    let decal = map_batch_render_state(BatchGroup::Decal);
    let transparent = map_batch_render_state(BatchGroup::Transparent);

    // `sh2pc.exe` `FUN_005b4cc0` (`0x005b4cc0`): `D3DRS_ZBIAS (0x2f) = 1` (baseline).
    assert_eq!(opaque.depth_bias.constant, 0);
    assert_eq!(opaque.depth_bias.slope_scale, 0.0);
    assert_eq!(opaque.depth_bias.clamp, 0.0);

    // `sh2pc.exe` `LAB_005b1694` (`0x005b1694`): `D3DRS_ZBIAS (0x2f) = (&DAT_006bce50)[idx * 4]`
    // (`2` or `4`, table `0x006bce48`), pure constant integer offset with zero slope scale,
    // calibrated under Reverse-Z `Depth32Float` (`+32` ULPs) so coplanar `ca23`/`ca25` decals never
    // Z-fight in FPS (`near=8 mm`) while staying >20x smaller than the `5 mm` `ca25` newspaper gap (`SH2-223`, `SH2-234`).
    assert_eq!(decal.depth_bias.constant, 32);
    assert_eq!(decal.depth_bias.slope_scale, 0.0);
    assert_eq!(decal.depth_bias.clamp, 0.0);

    // Pure constant half-step (`+16` Reverse-Z `Depth32Float` ULPs, zero slope scale) keeps coplanar
    // `BatchGroup::Transparent` wall overlays ahead of `Opaque` while preserving `Decal` priority (`SH2-223`, `SH2-234`).
    assert_eq!(transparent.depth_bias.constant, 16);
    assert_eq!(transparent.depth_bias.slope_scale, 0.0);
    assert_eq!(transparent.depth_bias.clamp, 0.0);
}

/// Deterministic golden-vector depth-separation check at the exact `ca25.map` grazing camera angle:
/// verifies that with `slope_scale == 0.0` (1:1 `sh2pc.exe` `D3DRS_ZBIAS`), the recessed
/// drop-shadow decal quad (`tex=2388` at `Y = -15 mm`) stays strictly behind the raised opaque
/// newspaper quad (`tex=2475` at `Y = -20 mm`) in `Depth32Float` NDC space, whereas the legacy
/// `slope_scale = -2.0` pulled the shadow in front of the newspaper and caused two-tone bleed.
#[test]
fn sh2_208_grazing_angle_depth_separation_golden_vector() {
    let view = glam::Mat4::look_at_rh(
        CA25_TUNNEL_CAM_EYE,
        CA25_NEWSPAPER_TARGET,
        glam::Vec3::NEG_Y,
    );
    let proj = sh2_renderer::perspective_rh_reverse_z(
        45.0_f32.to_radians(),
        640.0 / 360.0,
        100.0,
        45_000.0,
    );
    let vp = proj * view;

    let project_ndc_z = |p: glam::Vec3| -> f32 {
        let clip = vp * p.extend(1.0);
        clip.z / clip.w
    };

    // Retail `ca25.map` geometry: `tex=2475` newspaper (`Opaque`) at `Y = -20 mm` vs
    // `tex=2388` drop-shadow (`Decal`) `5 mm` below at `Y = -15 mm` (PS2 Y-down).
    // Under Reverse-Z (`GreaterEqual`), closer fragments have larger NDC depth.
    let z_paper = project_ndc_z(CA25_NEWSPAPER_TARGET);
    let z_shadow = project_ndc_z(CA25_NEWSPAPER_TARGET + glam::Vec3::new(0.0, 5.0, 0.0));
    assert!(
        z_paper > z_shadow,
        "paper must be closer (larger Reverse-Z) than recessed shadow plane: z_paper={z_paper}, z_shadow={z_shadow}"
    );

    // Minimum representable `Depth32Float` ULP step at `z_shadow` (wgpu `constant` bias unit).
    let r = f32::from_bits(z_shadow.to_bits() + 1) - z_shadow;

    // Screen-space depth derivative per vertical pixel along the horizontal floor at grazing angle.
    let clip_near = vp * (CA25_NEWSPAPER_TARGET + glam::Vec3::new(0.0, 0.0, 100.0)).extend(1.0);
    let clip_far = vp * (CA25_NEWSPAPER_TARGET + glam::Vec3::new(0.0, 0.0, -100.0)).extend(1.0);
    let dy_px = ((clip_near.y / clip_near.w) - (clip_far.y / clip_far.w)).abs() * (360.0 * 0.5);
    let dz_per_px =
        ((clip_near.z / clip_near.w) - (clip_far.z / clip_far.w)).abs() / dy_px.max(1.0);

    let decal_bias = map_batch_render_state(BatchGroup::Decal).depth_bias;
    let biased_shadow_z =
        z_shadow + (decal_bias.constant as f32) * r + decal_bias.slope_scale * dz_per_px;
    assert!(
        z_paper > biased_shadow_z,
        "with sh2pc.exe zero slope_scale, decal shadow must remain strictly behind newspaper \
         (z_paper={z_paper:.8}, biased_shadow_z={biased_shadow_z:.8}, dz_per_px={dz_per_px:.8})"
    );

    // Confirm a non-zero slope scale (`+2.0` under Reverse-Z) would invert depth (`buggy_biased_z > z_paper`)
    // at this grazing angle, pulling the recessed drop-shadow decal in front of the newspaper surface.
    let buggy_biased_z = z_shadow + 2.0 * r + 2.0 * dz_per_px;
    assert!(
        buggy_biased_z > z_paper,
        "non-zero slope_scale=2.0 inverts depth at ca25 grazing angle \
         (buggy_biased_z={buggy_biased_z:.8} vs z_paper={z_paper:.8})"
    );
}

/// Headless render & visual parity test for `SH2-208`:
/// Renders `ca25.map` (with `ca.map` shared textures + `.fcl #1` fog `Near: 3000, Far: 5500 mm`)
/// from the Stage 4 tunnel entrance camera `CAM: (-143370.1, -1387.5, -16069.0)` looking at the
/// floor newspaper (`(-146500, -20, -18950)`) across small camera offsets in both Vanilla PS2 and
/// Enhanced 4K modes.
#[test]
fn sh2_208_ca25_tunnel_newspaper_no_shimmer_or_two_tone_bleed() {
    let resolver = AssetPathResolver::resolve();
    if !resolver.data_dir.join("bg/ca/ca25.map").exists()
        || !resolver.data_dir.join("bg/ca/ca.map").exists()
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

    let ca25_bytes =
        std::fs::read(resolver.data_dir.join("bg/ca/ca25.map")).expect("read ca25.map");
    let ca25_map = MapFile::parse(&ca25_bytes).expect("parse ca25.map");

    let out_dir = std::env::var("SH2_PREVIEW_OUT").ok().map(PathBuf::from);
    if let Some(ref d) = out_dir {
        let _ = std::fs::create_dir_all(d);
    }

    let modes = [
        (
            "vanilla",
            WorldTextureQuality::OriginalPs2,
            FogQuality::ClassicPs2,
            LightingProfile::Ps2Authentic,
            false,
        ),
        (
            "enhanced_4k",
            WorldTextureQuality::Ai4kMaster,
            FogQuality::ModernVolumetric,
            LightingProfile::EnhancedEdition,
            true,
        ),
    ];

    let mut light_pool = CharacterLightPool::new();
    let (proj, inv_proj) = ctx.perspective_projection(45.0_f32.to_radians(), 100.0, 45_000.0);

    for (mode_name, tex_quality, fog_quality, lighting_profile, sh2ee_fog_fixes) in modes {
        let mut streamer = OutdoorTileStreamer::new(OutdoorStreamingMode::ClassicPs2LoadBg2x2);
        let mut pool = GpuOutdoorTilePool::with_roots(
            resolver.data_dir.clone(),
            resolver.sh2e_dir.clone(),
            tex_quality,
            ctx.supports_bc_compression(),
        );

        let plan = streamer.plan(4, CA25_NEWSPAPER_TARGET.x, CA25_NEWSPAPER_TARGET.z);
        assert!(
            plan.desired_blocks.contains(&25),
            "Stage 4 tunnel newspaper position must stream ca25.map: {:?}",
            plan.desired_blocks
        );
        pool.apply_plan(&plan);
        wait_until_resident(&mut pool, &mut streamer, &ctx, &[25], 20);
        wait_until_resident(&mut pool, &mut streamer, &ctx, &plan.desired_blocks, 20);

        let mut draw_items = Vec::new();
        pool.collect_draw_items(&mut draw_items);
        assert!(!draw_items.is_empty(), "ca25 draw items must be non-empty");

        let raw_env = lookup_draw_env("CA", 25).expect("CA DrawEnvData for ca25");
        let env = apply_draw_env_fixes(raw_env, "ca25", lighting_profile);
        let env_lum = env.ambient[0].max(env.ambient[1]).max(env.ambient[2]);
        let is_dark_room = env_lum < 0.45;
        ctx.set_room_clear_color(is_dark_room, None);

        // Pass `draw_env: None` to isolate the dark ambient-only `.fcl #1` fog stability pass
        // (`SH2-259` fixed `flashlight_suppressed: true` to preserve `DrawEnvData` room lights).
        let light = build_cutscene_light_uniforms(
            &mut light_pool,
            &CutsceneLightInput {
                draw_env: None,
                demo_lights: &[],
                ambient_tint: [1.0, 1.0, 1.0, 1.0],
                base_amb_scale: (env_lum * 2.2).clamp(0.25, 2.2),
                is_dark_room,
                cam_eye: CA25_TUNNEL_CAM_EYE,
                actor_pos: CA25_NEWSPAPER_TARGET,
                flashlight_suppressed: true,
            },
        );
        ctx.update_spotlight(&light);

        let base_view = glam::Mat4::look_at_rh(
            CA25_TUNNEL_CAM_EYE,
            CA25_NEWSPAPER_TARGET,
            glam::Vec3::NEG_Y,
        );
        let mut screen_state = ScreenFogState::default();
        let screen_eval = screen_state.step(&ScreenFogStepInput {
            cam_delta: glam::Vec3::ZERO,
            area_size: sh2_core::fog::PS2_DEFAULT_FOG_VOLUME_HALF_EXTENT_MM,
            wind_vec: PS2_DEFAULT_FOG_WIND_VEC,
            dt_scale: 1.0,
            world_view_rot: glam::Mat3::from_mat4(base_view),
            fog_color_a: PS2_FOG_DEFAULT_COLOR_ALPHA_U8,
            fog_alpha_param: CA_FOG_ENV_ALPHA_U8,
        });

        let fog_eval = evaluate_room_fog_with_fixes(
            &RoomFogContext {
                room_id: R_FOREST_CEMETERY_ID,
                ..Default::default()
            },
            sh2ee_fog_fixes,
        );
        // Verify `.fcl #1` Stage 4 daytime fog parameters (`Near: 3000, Far: 5500 mm`).
        assert!((fog_eval.fog_near_mm - 3000.0).abs() < 1e-3);
        assert!((fog_eval.fog_far_mm - 5500.0).abs() < 1e-3);

        let mut fog_u = FogUniforms::from_room_evaluation(&fog_eval, fog_quality, false);
        fog_u.screen_fog_uv = screen_state.to_gpu_vec4(&screen_eval);
        ctx.update_fog(&fog_u);
        ctx.config.enable_fog = true;

        // Project exact `ca25.map` `tex=2475` (`Opaque` newspaper at `Y = -20..-15 mm`) pixels
        // for the baseline grazing view.
        let paper_pixels = project_map_texture_pixels(
            &ca25_map,
            2475,
            BatchGroup::Opaque,
            -25.0..=-12.0,
            proj * base_view,
            640,
            360,
        );
        assert!(
            !paper_pixels.is_empty(),
            "SH2-208 ({mode_name}): ca25.map tex=2475 newspaper must project onto 640x360"
        );

        // Render baseline camera shot + two small camera offsets to detect Z-fighting shimmer.
        let offsets = [
            glam::Vec3::ZERO,
            glam::Vec3::new(0.0, -5.0, 0.0),
            glam::Vec3::new(15.0, -2.5, 10.0),
        ];

        let mut frames: Vec<Vec<u8>> = Vec::with_capacity(offsets.len());
        for (idx, offset) in offsets.iter().enumerate() {
            let eye = CA25_TUNNEL_CAM_EYE + *offset;
            let view = glam::Mat4::look_at_rh(eye, CA25_NEWSPAPER_TARGET, glam::Vec3::NEG_Y);
            ctx.update_camera(proj * view, inv_proj, eye);
            ctx.render_scene_multi_map(&draw_items, &[]);
            let rgba = readback_ldr_rgba8(&ctx);
            if idx == 0 {
                if let Some(ref d) = out_dir {
                    write_ppm_rgb(
                        &d.join(format!("sh2_208_ca25_after_{mode_name}.ppm")),
                        640,
                        360,
                        &rgba,
                    );
                }
            }
            frames.push(rgba);
        }

        // 1. Tight `.fcl #1` fogged stability check across small camera offsets in both the
        //    tunnel-floor/newspaper ROI (`x=250..400, y=145..215`) and the exact projected
        //    `tex=2475` (`Y = -20..-15 mm`) newspaper pixels. Under dark `.fcl #1` fog at
        //    4,468 mm (mean luma ~45–46), max per-pixel delta is 1; assert `<= 3`.
        let base = &frames[0];
        let mut fog_roi_max_diff = 0u16;
        let mut fog_paper_max_diff = 0u16;
        for other in &frames[1..] {
            for y in 145usize..215usize {
                for x in 250usize..400usize {
                    let d = pixel_luma(base, 640, x, y).abs_diff(pixel_luma(other, 640, x, y));
                    fog_roi_max_diff = fog_roi_max_diff.max(d);
                }
            }
            for &(x, y) in &paper_pixels {
                let d = pixel_luma(base, 640, x, y).abs_diff(pixel_luma(other, 640, x, y));
                fog_paper_max_diff = fog_paper_max_diff.max(d);
            }
        }
        assert!(
            fog_roi_max_diff <= 3,
            "SH2-208 ({mode_name}): fogged tunnel-floor/newspaper ROI must remain stable across \
             small camera offsets (max per-pixel luma diff={fog_roi_max_diff}, limit=3)"
        );
        assert!(
            fog_paper_max_diff <= 3,
            "SH2-208 ({mode_name}): fogged tex=2475 newspaper pixels must remain stable across \
             small camera offsets (max per-pixel luma diff={fog_paper_max_diff}, limit=3)"
        );

        // 2. Direct un-fogged, bright-lit pass from the exact same grazing camera
        //    `CA25_TUNNEL_CAM_EYE` so that any `tex=2388` drop-shadow decal bleed (`Y = -15..-10 mm`)
        //    over the opaque `tex=2475` newspaper (`Y = -20..-15 mm`) is exposed at full contrast
        //    instead of being compressed by dark `.fcl #1` fog.
        //    Empirically measured on retail `ca25.map` (`paper_px = 3,427`):
        //    - Fixed (`slope_scale: 0.0`):  mean=69.6/69.8, p50=71, dark(<40)=2.6–2.8%, bright(>=80)=23.3–23.6%
        //    - Buggy (`slope_scale: -2.0`): mean=47.4/47.6, p50=46, dark(<40)=23.5–25.1%, bright(>=80)=3.6%
        ctx.config.enable_fog = false;
        let bright_light = SpotlightUniforms {
            position: [
                CA25_TUNNEL_CAM_EYE.x,
                CA25_TUNNEL_CAM_EYE.y,
                CA25_TUNNEL_CAM_EYE.z,
                0.0,
            ],
            color_outer: [0.0, 0.0, 0.0, 0.0],
            ambient_tint: [1.0, 1.0, 1.0, 1.0],
            map_ambient_c19: [1.0, 1.0, 1.0, 1.0],
            map_base_color_c20: [1.4, 1.4, 1.4, 0.0],
            map_base_ambient_c21: [1.0, 1.0, 1.0, 0.0],
            map_vertex_ambient_c22: [1.0, 1.0, 1.0, 0.0],
            ..Default::default()
        };
        ctx.update_spotlight(&bright_light);
        ctx.update_camera(proj * base_view, inv_proj, CA25_TUNNEL_CAM_EYE);
        ctx.render_scene_multi_map(&draw_items, &[]);
        let unfogged = readback_ldr_rgba8(&ctx);
        if let Some(ref d) = out_dir {
            write_ppm_rgb(
                &d.join(format!("sh2_208_ca25_unfogged_{mode_name}.ppm")),
                640,
                360,
                &unfogged,
            );
        }

        let mut unfogged_lumas: Vec<u16> = paper_pixels
            .iter()
            .map(|&(x, y)| pixel_luma(&unfogged, 640, x, y))
            .collect();
        unfogged_lumas.sort_unstable();
        let count = unfogged_lumas.len();
        let unfogged_mean =
            unfogged_lumas.iter().map(|&v| f64::from(v)).sum::<f64>() / count as f64;
        let unfogged_p50 = unfogged_lumas[count / 2];
        let unfogged_dark_lt40 = unfogged_lumas.iter().filter(|&&v| v < 40).count();
        let unfogged_bright_ge80 = unfogged_lumas.iter().filter(|&&v| v >= 80).count();
        let dark_pct = (unfogged_dark_lt40 * 100) / count;
        let bright_pct = (unfogged_bright_ge80 * 100) / count;

        assert!(
            unfogged_mean >= 62.0,
            "SH2-208 ({mode_name}): un-fogged tex=2475 newspaper mean luma must stay bright \
             without tex=2388 drop-shadow bleed (got {unfogged_mean:.2}, expected >= 62.0)"
        );
        assert!(
            unfogged_p50 >= 64,
            "SH2-208 ({mode_name}): un-fogged tex=2475 newspaper median luma must stay bright \
             without tex=2388 drop-shadow bleed (got {unfogged_p50}, expected >= 64)"
        );
        assert!(
            dark_pct < 8,
            "SH2-208 ({mode_name}): un-fogged tex=2475 newspaper must not be darkened by \
             recessed tex=2388 drop-shadow bleed (dark<40: {unfogged_dark_lt40}/{count} = {dark_pct}%, expected < 8%)"
        );
        assert!(
            bright_pct >= 18,
            "SH2-208 ({mode_name}): un-fogged tex=2475 newspaper must retain bright paper \
             highlights (bright>=80: {unfogged_bright_ge80}/{count} = {bright_pct}%, expected >= 18%)"
        );
    }
}
