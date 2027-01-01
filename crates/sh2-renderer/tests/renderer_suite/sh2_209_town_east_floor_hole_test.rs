//! Regression & headless visual verification tests for SH2-209:
//! Stage 3 Town East (`cb57`, `cb52`) flat-gray floor holes / missing curb & seam strips.
//!
//! Verified 1:1 against:
//! - `SLUS_202.28` `shGs_InitDefaultRegsEnv` (`0x001909e0`, `shGs/sh2gfw_GsInit.c:656-663`):
//!   `ZBUF_1 = 0x3a0001c0` (`ZMSK = 0`, depth writes enabled) + `TEST_1 = 0x5000d`
//!   (`ATE = 1, ATST = GREATER, AREF = 0`, alpha-0 pixels discarded without writing depth).
//! - `sh2pc.exe` `FUN_005b4cc0` (`0x005b4cc0`, `sh2pc_005b0000.c:2325-2391`):
//!   `D3DRS_ZWRITEENABLE (0x0e) = 1` remains enabled across BOTH `iVar2 == 0` (`Opaque`) and
//!   `iVar2 == 1` (`Transparent`) `.map` passes.
//! - `SLUS_202.28` `loadBgAll_PrepareAround` (`0x002715d0`) & `BlockNumber` (`0x001b09f0`,
//!   `CB_OUTDOOR_BLOCKS` `0x002b9e50`): `cb57` `(2, -1)` streams `[57, 59, 61]` (cell `(3, -2)`
//!   has no retail tile) and `cb52` `(1, -2)` streams `[52, 51, 5, 4]`.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use sh2_assets::formats::map::{BatchGroup, MapBatch, MapFile, MapMaterial};
use sh2_assets::formats::texture::TextureLoader;
use sh2_assets::AssetPathResolver;
use sh2_core::config::{FogQuality, OutdoorStreamingMode, WorldTextureQuality};
use sh2_core::fog::{
    evaluate_room_fog_with_fixes, RoomFogContext, CA_FOG_ENV_ALPHA_U8, R_TOWN_EAST_ID,
};
use sh2_core::world::{OutdoorArea, OutdoorTileStreamer};
use sh2_renderer::fog::{
    FogUniforms, ScreenFogState, ScreenFogStepInput, PS2_DEFAULT_FOG_WIND_VEC,
    PS2_FOG_DEFAULT_COLOR_ALPHA_U8,
};
use sh2_renderer::light::SpotlightUniforms;
use sh2_renderer::pipeline::{map_batch_render_state, MAP_ALPHA_TEST_THRESHOLD};
use sh2_renderer::{GpuMap, GpuOutdoorTilePool, RenderContext, RendererConfig};

fn readback_ldr_rgba8(ctx: &RenderContext) -> Vec<u8> {
    let w = ctx.config.width;
    let h = ctx.config.height;
    let unpadded = w * 4;
    let align = wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
    let padded = unpadded.div_ceil(align) * align;

    let staging = ctx.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("SH2-209 Readback Buffer"),
        size: u64::from(padded) * u64::from(h),
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });

    let mut enc = ctx
        .device
        .create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("SH2-209 Readback Encoder"),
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
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let mut buf = Vec::with_capacity((w * h * 3) as usize + 32);
    buf.extend_from_slice(format!("P6\n{w} {h}\n255\n").as_bytes());
    for px in rgba.as_chunks::<4>().0 {
        buf.extend_from_slice(&px[..3]);
    }
    std::fs::write(path, buf).expect("write ppm");
}

fn mean_luma_roi(rgba: &[u8], w: u32, x0: u32, y0: u32, x1: u32, y1: u32) -> f32 {
    let mut sum = 0.0f64;
    let mut count = 0u64;
    for y in y0..y1 {
        for x in x0..x1 {
            let idx = ((y * w + x) * 4) as usize;
            sum += 0.2126 * f64::from(rgba[idx])
                + 0.7152 * f64::from(rgba[idx + 1])
                + 0.0722 * f64::from(rgba[idx + 2]);
            count += 1;
        }
    }
    (sum / count.max(1) as f64) as f32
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
        if expected_blocks.iter().all(|&b| pool.get_tile(b).is_some()) {
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
}

fn pt_in_tri_xz(px: f32, pz: f32, a: [f32; 3], b: [f32; 3], c: [f32; 3]) -> bool {
    let d1 = (px - b[0]) * (a[2] - b[2]) - (a[0] - b[0]) * (pz - b[2]);
    let d2 = (px - c[0]) * (b[2] - c[2]) - (b[0] - c[0]) * (pz - c[2]);
    let d3 = (px - a[0]) * (c[2] - a[2]) - (c[0] - a[0]) * (pz - a[2]);
    let has_neg = d1 < 0.0 || d2 < 0.0 || d3 < 0.0;
    let has_pos = d1 > 0.0 || d2 > 0.0 || d3 > 0.0;
    !(has_neg && has_pos)
}

#[test]
fn sh2_209_transparent_map_batch_writes_depth_matching_sh2pc_and_slus() {
    // 1. Contract check against `sh2pc.exe` `FUN_005b4cc0` (`0x005b4cc0`, `sh2pc_005b0000.c:2327`)
    //    and `SLUS_202.28` `shGs_InitDefaultRegsEnv` (`0x001909e0`, `ZBUF_1 = 0x3a0001c0`).
    let state = map_batch_render_state(BatchGroup::Transparent);
    assert!(
        state.depth_write_enabled,
        "BatchGroup::Transparent must write depth (D3DRS_ZWRITEENABLE=1 / ZBUF_1.ZMSK=0)"
    );
    assert!(state.alpha_blending);
    assert_eq!(state.cull_mode, Some(wgpu::Face::Back));
    assert_eq!(state.front_face, wgpu::FrontFace::Ccw);
    assert!((state.alpha_test_threshold - MAP_ALPHA_TEST_THRESHOLD).abs() < 1e-7);

    // 2. Deterministic GPU test: a dark foreground `BatchGroup::Transparent` quad with NO opaque
    //    geometry behind it must write its true foreground depth so post-geometry fog evaluates
    //    near distance (~500 mm) rather than far-plane `depth == 1.0` flat gray.
    let Some(ctx) = RenderContext::new_headless(RendererConfig {
        width: 128,
        height: 128,
        enable_hdr: true,
        enable_fog: true,
        enable_post: true,
    }) else {
        println!("Skipping SH2-209 synthetic GPU test: no suitable adapter");
        return;
    };

    let eye = glam::Vec3::new(0.0, 0.0, 500.0);
    let target = glam::Vec3::new(0.0, 0.0, 0.0);
    let view = glam::Mat4::look_at_rh(eye, target, glam::Vec3::NEG_Y);
    let (proj, inv_proj) = ctx.perspective_projection(45.0_f32.to_radians(), 10.0, 50_000.0);
    ctx.update_camera(proj * view, inv_proj, eye);
    ctx.set_room_clear_color(false, None);
    ctx.update_spotlight(&SpotlightUniforms {
        position: [eye.x, eye.y, eye.z, 1.0],
        direction_inner: [0.0, 0.0, -1.0, -1.0],
        color_outer: [0.3, 0.3, 0.3, -1.0],
        ambient_tint: [1.0, 1.0, 1.0, 0.5],
        ..Default::default()
    });
    let fog_eval = evaluate_room_fog_with_fixes(
        &RoomFogContext {
            room_id: R_TOWN_EAST_ID,
            ..Default::default()
        },
        false,
    );
    let fog_u = FogUniforms::from_room_evaluation(&fog_eval, FogQuality::ClassicPs2, false);
    ctx.update_fog(&fog_u);

    let make_quad = |group: BatchGroup| MapFile {
        name: "synthetic_floor_seam".to_string(),
        materials: vec![MapMaterial {
            mode: 1,
            texture_id: 0,
            color: 0xff282828,
            overlay: 0xff000000,
            specularity: 0.0,
        }],
        textures: Default::default(),
        batches: vec![MapBatch {
            group,
            material_index: 0,
            geo_id: 0,
            bounds_min: [0.0; 3],
            bounds_max: [0.0; 3],
            positions: vec![
                [150.0, 150.0, 0.0],
                [-150.0, 150.0, 0.0],
                [-150.0, -150.0, 0.0],
                [150.0, -150.0, 0.0],
            ],
            normals: vec![[0.0, 0.0, 1.0]; 4],
            uvs: vec![[0.0, 1.0], [1.0, 1.0], [1.0, 0.0], [0.0, 0.0]],
            colors: vec![[40, 40, 40, 255]; 4],
            indices: vec![0, 1, 2, 0, 2, 3],
        }],
    };

    let opaque_gpu = GpuMap::from_map(&ctx.device, &make_quad(BatchGroup::Opaque));
    ctx.render_gpu_map(&opaque_gpu);
    let rgba_opaque = readback_ldr_rgba8(&ctx);
    let luma_opaque = mean_luma_roi(&rgba_opaque, 128, 48, 48, 80, 80);

    let transparent_gpu = GpuMap::from_map(&ctx.device, &make_quad(BatchGroup::Transparent));
    ctx.render_gpu_map(&transparent_gpu);
    let rgba_transparent = readback_ldr_rgba8(&ctx);
    let luma_transparent = mean_luma_roi(&rgba_transparent, 128, 48, 48, 80, 80);

    assert!(
        (luma_transparent - luma_opaque).abs() < 2.0,
        "Foreground BatchGroup::Transparent quad must match Opaque fog depth (opaque={luma_opaque:.2}, transparent={luma_transparent:.2})"
    );
}

#[test]
fn sh2_209_stage3_town_east_cb57_and_cb52_transparent_floor_fog_parity() {
    let resolver = AssetPathResolver::resolve();
    if !resolver.data_dir.join("bg/cb/cb57.map").exists()
        || !resolver.data_dir.join("bg/cb/cb52.map").exists()
    {
        println!("Skipping SH2-209 retail test: cb57.map / cb52.map not found");
        return;
    }

    // 1. Verify Stage 5 (Town East) PS2 2x2 streaming plans for both repro coordinates.
    let mut streamer = OutdoorTileStreamer::new(OutdoorStreamingMode::ClassicPs2LoadBg2x2);
    let plan_57 = streamer.plan(5, 55977.8, -17014.0);
    assert_eq!(plan_57.area, Some(OutdoorArea::Cb));
    assert_eq!(
        plan_57.desired_blocks,
        vec![57, 59, 61],
        "cb57 (2,-1) 2x2 quadrant has 3 retail tiles (cell (3,-2) does not exist)"
    );
    let plan_52 = streamer.plan(5, 25613.6, -20622.1);
    assert_eq!(plan_52.area, Some(OutdoorArea::Cb));
    assert_eq!(plan_52.desired_blocks, vec![52, 51, 5, 4]);

    // 2. Verify retail `cb57.map` covers the barricade-corner floor point `(55599.7, -17586.0)`
    //    via `BatchGroup::Transparent` (`mat[2]`, `tid=2792`) with no `BatchGroup::Opaque` triangle
    //    underneath it, and `cb52.map` contains `BatchGroup::Transparent` (`mat[5]`, `tid=2768`).
    let cb57_bytes = std::fs::read(resolver.data_dir.join("bg/cb/cb57.map")).expect("read cb57");
    let cb57_map = MapFile::parse(&cb57_bytes).expect("parse cb57");
    let cb57_has_transparent_corner = cb57_map.batches.iter().any(|b| {
        b.group == BatchGroup::Transparent
            && b.indices.as_chunks::<3>().0.iter().any(|tri| {
                pt_in_tri_xz(
                    55599.7,
                    -17586.0,
                    b.positions[tri[0] as usize],
                    b.positions[tri[1] as usize],
                    b.positions[tri[2] as usize],
                )
            })
    });
    assert!(
        cb57_has_transparent_corner,
        "cb57.map must contain BatchGroup::Transparent floor geometry covering (55599.7, -17586.0)"
    );

    let cb52_bytes = std::fs::read(resolver.data_dir.join("bg/cb/cb52.map")).expect("read cb52");
    let cb52_map = MapFile::parse(&cb52_bytes).expect("parse cb52");
    assert!(
        cb52_map.batches.iter().any(|b| {
            b.group == BatchGroup::Transparent
                && cb52_map
                    .materials
                    .get(b.material_index)
                    .is_some_and(|m| m.texture_id == 2768)
        }),
        "cb52.map must contain BatchGroup::Transparent road-edge seam batch (tid=2768)"
    );

    let Some(mut ctx) = RenderContext::new_headless(RendererConfig {
        width: 1280,
        height: 720,
        enable_hdr: true,
        enable_fog: true,
        enable_post: true,
    }) else {
        println!("Skipping SH2-209 retail GPU render: no suitable adapter");
        return;
    };

    let tex_loader = TextureLoader::new(resolver.data_dir.clone(), resolver.sh2e_dir.clone());
    if let Ok(fog_tex) = tex_loader.load_texture("pic/effect/fog.tex") {
        ctx.upload_fog_noise_texture(&fog_tex.rgba, fog_tex.width as u32, fog_tex.height as u32);
    }

    let out_dir = std::env::var_os("SH2_209_OUT_DIR").map(PathBuf::from);
    let (proj, inv_proj) = ctx.perspective_projection(45.0_f32.to_radians(), 25.0, 80_000.0);

    let modes = [
        (
            "vanilla",
            WorldTextureQuality::OriginalPs2,
            FogQuality::ClassicPs2,
            false,
        ),
        (
            "enhanced_4k",
            WorldTextureQuality::Ai4kMaster,
            FogQuality::ModernVolumetric,
            true,
        ),
    ];

    let scenarios = [
        (
            "cb57",
            glam::Vec3::new(55977.8, 0.0, -17014.0),
            glam::Vec3::new(56454.5, -1387.5, -19401.4),
            glam::Vec3::new(55650.0, -150.0, -17300.0),
        ),
        (
            "cb52",
            glam::Vec3::new(25613.6, 0.0, -20622.1),
            glam::Vec3::new(25826.3, -1387.5, -19309.2),
            glam::Vec3::new(26400.0, -400.0, -26000.0),
        ),
    ];

    for (mode_name, tex_quality, fog_quality, sh2ee_fog_fixes) in modes {
        for (sname, plr, cam, target) in &scenarios {
            let mut s = OutdoorTileStreamer::new(OutdoorStreamingMode::ClassicPs2LoadBg2x2);
            let p = s.plan(5, plr.x, plr.z);
            let mut pool = GpuOutdoorTilePool::with_roots(
                resolver.data_dir.clone(),
                resolver.sh2e_dir.clone(),
                tex_quality,
                ctx.supports_bc_compression(),
            );
            pool.apply_plan(&p);
            wait_until_resident(&mut pool, &mut s, &ctx, &p.desired_blocks, 30);
            let mut draw_items = Vec::new();
            pool.collect_draw_items(&mut draw_items);

            let view = glam::Mat4::look_at_rh(*cam, *target, glam::Vec3::NEG_Y);
            ctx.update_camera(proj * view, inv_proj, *cam);
            ctx.set_room_clear_color(false, None);
            ctx.update_spotlight(&SpotlightUniforms {
                position: [cam.x, cam.y, cam.z, 1.0],
                direction_inner: [0.0, 1.0, 0.0, -1.0],
                color_outer: [1.35, 1.35, 1.35, -1.0],
                ambient_tint: [1.0, 1.0, 1.0, 2.0],
                ..Default::default()
            });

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
            let fog_eval = evaluate_room_fog_with_fixes(
                &RoomFogContext {
                    room_id: R_TOWN_EAST_ID,
                    ..Default::default()
                },
                sh2ee_fog_fixes,
            );
            let mut fog_u = FogUniforms::from_room_evaluation(&fog_eval, fog_quality, false);
            fog_u.screen_fog_uv = screen_state.to_gpu_vec4(&screen_eval);
            if matches!(fog_quality, FogQuality::ModernVolumetric) {
                fog_u.time = 2.0;
            }
            ctx.update_fog(&fog_u);

            ctx.render_scene_multi_map(&draw_items, &[]);
            let rgba = readback_ldr_rgba8(&ctx);

            if *sname == "cb57" {
                // Compare the barricade-corner `BatchGroup::Transparent` floor triangle ROI
                // (`x in 615..710, y in 425..460`) against the adjacent opaque asphalt floor
                // (`x in 615..710, y in 360..400`). Without `depth_write_enabled: true`,
                // far-plane fog brightens the triangle by >35 luma into a sharp flat-gray hole.
                let corner_luma = mean_luma_roi(&rgba, 1280, 615, 425, 710, 460);
                let road_luma = mean_luma_roi(&rgba, 1280, 615, 360, 710, 400);
                println!(
                    "SH2-209 cb57 [{mode_name}]: corner_luma={corner_luma:.2} road_luma={road_luma:.2} diff={:.2}",
                    (corner_luma - road_luma).abs()
                );
                assert!(
                    (corner_luma - road_luma).abs() < 15.0,
                    "cb57 [{mode_name}] barricade-corner floor triangle must not be overwritten by flat-gray far-plane fog (corner={corner_luma:.2}, road={road_luma:.2})"
                );
            }

            if let Some(ref dir) = out_dir {
                write_ppm_rgb(
                    &dir.join(format!("sh2_209_{sname}_after_{mode_name}.ppm")),
                    1280,
                    720,
                    &rgba,
                );
            }
        }
    }
}
