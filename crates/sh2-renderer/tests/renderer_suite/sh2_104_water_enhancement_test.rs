//! Layer 3 & Layer 4 verification tests for `SH2-104`:
//! - WGSL validation via `naga` for `forest_pond.wgsl`, `water/shader.wgsl`, and `indoor_water.wgsl`
//! - Embedded 128×128 SH2:EE DuDv & Caustics PNG asset verification
//! - Retail `.tbn2` (`water02.tbn2`, `water01.tbn2`) and `.map` (`er05.map`, `ru.map`, `ob01.map`) loading
//! - Headless offscreen PNG visual verification comparing `ClassicPs2` vs `EnhancedEdition` vs
//!   `NativeEnhanced` across Graveyard Pond, Flooded Lakeview Hotel Basement, and Toluca Lake.

use std::path::{Path, PathBuf};

use glam::{Mat4, Vec3};
use sh2_assets::formats::map::{BatchGroup, MapBatch, MapFile, MapMaterial};
use sh2_assets::formats::texture::decode_texture_bytes;
use sh2_assets::formats::TextureLoader;
use sh2_core::boat::WaterGridSim;
use sh2_core::config::WaterQualityMode;
use sh2_core::effects::{
    water_base_uv_offset, water_dudv_uv_addition, water_room_profile, ForestPondWaterSim,
    FOREST_WATER_ORIGIN_MM, ROOM_FOREST_CEMETERY, ROOM_TOWN_LAKE, WATER_11_HOTEL_BAR,
    WATER_15_HOTEL_HALL_BF, WATER_SHORELINE_DEPTH_EXTERIOR_MM, WATER_WORLD_SCALE,
};
use sh2_renderer::water::{
    generate_procedural_caustics_128_rgba8, generate_procedural_dudv_128_rgba8,
    ForestWaterUniforms, GpuOarRipple, IndoorWaterUniforms, WaterRippleBuffer, WaterUniforms,
};
use sh2_renderer::{GpuMap, RenderContext, RendererConfig};

fn find_retail_root() -> Option<PathBuf> {
    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let mut candidates = vec![
        manifest_dir.join("../../Silent-Hill-2-Restless-Dreams_Win_EN_Full-Rip/Silent Hill 2")
    ];
    if let Some(dir) = std::env::var_os("SH2_RETAIL_DATA_DIR") {
        let base = PathBuf::from(dir);
        candidates.push(base.join("Silent Hill 2"));
        candidates.push(base);
    }
    candidates
        .into_iter()
        .find(|p| p.join("data/pic/effect/water02.tbn2").is_file())
}

#[test]
fn sh2_104_wgsl_shaders_validate_with_naga() {
    let shaders = [
        (
            "forest_pond.wgsl",
            include_str!("../../src/water/forest_pond.wgsl"),
        ),
        (
            "water/shader.wgsl",
            include_str!("../../src/water/shader.wgsl"),
        ),
        (
            "indoor_water.wgsl",
            include_str!("../../src/water/indoor_water.wgsl"),
        ),
    ];
    for (name, src) in shaders {
        let module = naga::front::wgsl::parse_str(src)
            .unwrap_or_else(|e| panic!("WGSL parse failed for {name}: {e}"));
        let mut validator = naga::valid::Validator::new(
            naga::valid::ValidationFlags::all(),
            naga::valid::Capabilities::all(),
        );
        validator
            .validate(&module)
            .unwrap_or_else(|e| panic!("WGSL validation failed for {name}: {e}"));
    }
}

#[test]
fn sh2_104_procedural_dudv_and_caustics_generate_128x128() {
    let (dw, dh, drgba) = generate_procedural_dudv_128_rgba8();
    assert_eq!((dw, dh), (128, 128));
    assert_eq!(drgba.len(), 128 * 128 * 4);
    assert!(
        drgba
            .as_chunks::<4>()
            .0
            .iter()
            .any(|px| px[0] != drgba[0] || px[1] != drgba[1]),
        "DuDv texture must contain non-uniform distortion vectors"
    );

    let (cw, ch, crgba) = generate_procedural_caustics_128_rgba8();
    assert_eq!((cw, ch), (128, 128));
    assert_eq!(crgba.len(), 128 * 128 * 4);
    assert!(
        crgba.as_chunks::<4>().0.iter().any(|px| px[0] > 180),
        "Caustics texture must contain bright caustic highlights"
    );
}

#[test]
fn sh2_104_retail_water_tbn2_and_maps_load_cleanly() {
    let Some(root) = find_retail_root() else {
        eprintln!("Skipping SH2-104 retail asset test: retail rip not present");
        return;
    };

    for fname in ["water01.tbn2", "water02.tbn2"] {
        let path = root.join("data/pic/effect").join(fname);
        let bytes = std::fs::read(&path).expect("read retail water .tbn2");
        let tex = decode_texture_bytes(&bytes, &path).expect("decode retail water .tbn2");
        assert_eq!((tex.width, tex.height), (512, 512), "{fname}");
        assert_eq!(tex.rgba.len(), 512 * 512 * 4);
    }

    let mgr = TextureLoader::new(root.join("data"), Some(root.join("sh2e")));
    let er05 = mgr
        .load_vanilla_map("bg/er/er05.map", "er05")
        .expect("parse data/bg/er/er05.map");
    assert!(!er05.batches.is_empty(), "er05.map must have batches");

    let ru = mgr
        .load_vanilla_map("bg/ru/ru65.map", "ru65")
        .expect("parse data/bg/ru/ru65.map");
    assert!(!ru.batches.is_empty(), "ru65.map must have batches");

    let ob01 = mgr
        .load_vanilla_map("bg/ob/ob01.map", "ob01")
        .expect("parse data/bg/ob/ob01.map");
    assert!(!ob01.batches.is_empty(), "ob01.map must have batches");
}

#[test]
fn sh2_104_headless_visual_verification_graveyard_hotel_and_lake() {
    let Some(mut ctx) = RenderContext::new_headless(RendererConfig {
        width: 480,
        height: 360,
        enable_hdr: true,
        enable_fog: false,
        enable_post: true,
    }) else {
        eprintln!("Skipping SH2-104 headless GPU visual test: no wgpu adapter available");
        return;
    };

    let out_dir = std::env::var("SH2_PREVIEW_OUT").ok().map(PathBuf::from);
    if let Some(ref dir) = out_dir {
        let _ = std::fs::create_dir_all(dir);
    }

    let retail_root = find_retail_root();

    // Upload retail `water02.tbn2` if available on disk.
    if let Some(ref root) = retail_root {
        let path = root.join("data/pic/effect/water02.tbn2");
        if let Ok(bytes) = std::fs::read(&path) {
            if let Ok(tex) = decode_texture_bytes(&bytes, &path) {
                ctx.upload_indoor_water_base_texture(
                    tex.width as u32,
                    tex.height as u32,
                    &tex.rgba,
                );
            }
        }
    }

    // -------------------------------------------------------------------------
    // 1. Graveyard Pond (`er05.map` / `R_FOREST_CEMETERY` `0x03`)
    // -------------------------------------------------------------------------
    let pond_bed = make_sloped_bed_map(
        FOREST_WATER_ORIGIN_MM[0],
        FOREST_WATER_ORIGIN_MM[2],
        15_300.0,
        9_900.0,
        FOREST_WATER_ORIGIN_MM[1] - 350.0, // shallow shore above water (PS2 Y-down: smaller Y = higher)
        FOREST_WATER_ORIGIN_MM[1] + 900.0, // deep bed below water
        0xff44_5848,
    );
    let pond_bed_gpu = GpuMap::from_map(&ctx.device, &pond_bed);
    let mut forest_sim = ForestPondWaterSim::new();
    for _ in 0..45 {
        forest_sim.step(1.0 / 30.0);
    }

    let pond_eye = Vec3::new(-9_150.0, 1_100.0, 1_200.0);
    let pond_target = Vec3::new(-9_150.0, 3_500.0, 7_050.0);
    let pond_view = Mat4::look_at_rh(pond_eye, pond_target, Vec3::NEG_Y);
    let pond_proj = sh2_renderer::perspective_rh_reverse_z(
        48.0f32.to_radians(),
        480.0 / 360.0,
        100.0,
        80_000.0,
    );
    ctx.update_camera(pond_proj * pond_view, pond_proj.inverse(), pond_eye);
    ctx.lake_water_enabled
        .store(false, std::sync::atomic::Ordering::Relaxed);
    ctx.disable_indoor_water();

    let cem_profile = water_room_profile(ROOM_FOREST_CEMETERY, 0).unwrap();
    let timer_ms = 12_500i64;
    let base_off = water_base_uv_offset(ROOM_FOREST_CEMETERY, 0, timer_ms, [0.0, 0.0]);

    let mut pond_frames = Vec::new();
    for (mode, suffix) in [
        (WaterQualityMode::ClassicPs2, "classic_ps2"),
        (WaterQualityMode::EnhancedEdition, "enhanced"),
        (WaterQualityMode::NativeEnhanced, "native"),
    ] {
        let uniforms = ForestWaterUniforms {
            fog_color: [0.22, 0.25, 0.26, 0.35],
            params: [8_000.0, 28_000.0, 0.0, 0.75],
            enhance_params: [
                mode.shader_mode(),
                water_dudv_uv_addition(timer_ms),
                cem_profile.dudv_scale,
                cem_profile.dudv_spec_scale,
            ],
            caustics_and_shore: [
                cem_profile.spec_mult,
                cem_profile.spec_uv_mult,
                cem_profile.shoreline_depth_mm,
                0.0,
            ],
            base_uv_offset: [base_off[0], base_off[1], WATER_WORLD_SCALE, 0.0],
            ..ForestWaterUniforms::default()
        };
        ctx.update_forest_water(uniforms, forest_sim.heights_mm(), false);
        ctx.render_scene(Some(&pond_bed_gpu), None, &[]);
        let rgba = readback_ldr_rgba(&ctx, 480, 360);
        if let Some(ref dir) = out_dir {
            write_png(
                &dir.join(format!("sh2_104_graveyard_{suffix}.png")),
                &rgba,
                480,
                360,
            );
        }
        pond_frames.push(rgba);
    }
    assert_ne!(
        pond_frames[0], pond_frames[1],
        "Graveyard Pond EnhancedEdition must differ from ClassicPs2"
    );
    assert_ne!(
        pond_frames[1], pond_frames[2],
        "Graveyard Pond NativeEnhanced shoreline must differ from EnhancedEdition"
    );
    ctx.disable_forest_water();

    // -------------------------------------------------------------------------
    // 2. Flooded Lakeview Hotel Basement (`ru` Bar `0xB6` + Employee Hall `0xB9`)
    // -------------------------------------------------------------------------
    let bar_spec = &WATER_11_HOTEL_BAR;
    let bar_area = bar_spec.areas[0];
    ctx.set_indoor_water_room_mesh(bar_spec, 1.0);
    let hotel_bed = make_sloped_bed_map(
        bar_area.origin_mm[0],
        bar_area.origin_mm[2],
        bar_area.size_xz_mm[0],
        bar_area.size_xz_mm[1],
        bar_area.origin_mm[1] - 120.0, // raised step/wall edge protruding above water
        bar_area.origin_mm[1] + 400.0, // submerged basement floor
        0xff3c_3630,
    );
    let hotel_bed_gpu = GpuMap::from_map(&ctx.device, &hotel_bed);

    let bar_cx = bar_area.origin_mm[0] + bar_area.size_xz_mm[0] * 0.5;
    let bar_cz = bar_area.origin_mm[2] + bar_area.size_xz_mm[1] * 0.5;
    let hotel_eye = Vec3::new(
        bar_cx,
        bar_area.origin_mm[1] - 1_400.0,
        bar_area.origin_mm[2] - 400.0,
    );
    let hotel_target = Vec3::new(bar_cx, bar_area.origin_mm[1], bar_cz + 500.0);
    let hotel_view = Mat4::look_at_rh(hotel_eye, hotel_target, Vec3::NEG_Y);
    let hotel_proj =
        sh2_renderer::perspective_rh_reverse_z(50.0f32.to_radians(), 480.0 / 360.0, 50.0, 30_000.0);
    ctx.update_camera(hotel_proj * hotel_view, hotel_proj.inverse(), hotel_eye);

    let mut hotel_frames = Vec::new();
    for (mode, suffix) in [
        (WaterQualityMode::ClassicPs2, "classic_ps2"),
        (WaterQualityMode::EnhancedEdition, "enhanced"),
        (WaterQualityMode::NativeEnhanced, "native"),
    ] {
        // Test flashlight-off visibility so `HotelWater.cpp` (`100` vs PS2 `19`) + DuDv + caustics + shoreline shine.
        let uniforms =
            IndoorWaterUniforms::for_room(bar_spec, mode, timer_ms, false, [1.0; 3], [1.0; 3]);
        ctx.update_indoor_water(uniforms);
        ctx.render_scene(Some(&hotel_bed_gpu), None, &[]);
        let rgba = readback_ldr_rgba(&ctx, 480, 360);
        if let Some(ref dir) = out_dir {
            write_png(
                &dir.join(format!("sh2_104_hotel_{suffix}.png")),
                &rgba,
                480,
                360,
            );
        }
        hotel_frames.push(rgba);
    }
    assert_ne!(
        hotel_frames[0], hotel_frames[1],
        "Hotel Basement EnhancedEdition must differ from ClassicPs2"
    );
    assert_ne!(
        hotel_frames[1], hotel_frames[2],
        "Hotel Basement NativeEnhanced shoreline must differ from EnhancedEdition"
    );
    // Verify 4-rect Employee Hallway BF (`0xB9`) also builds cleanly.
    ctx.set_indoor_water_room_mesh(&WATER_15_HOTEL_HALL_BF, 1.0);
    assert!(ctx.indoor_water_pipeline.index_count > 0);
    ctx.disable_indoor_water();

    // -------------------------------------------------------------------------
    // 3. Toluca Lake (`ob01.map` / `R_TOWN_LAKE` `0x0E`)
    // -------------------------------------------------------------------------
    let lake_bed = make_sloped_bed_map(
        -10_000.0,
        -10_000.0,
        20_000.0,
        20_000.0,
        3_690.0 - 300.0, // shore above lake in PS2 Y-down (`-Y` = up)
        3_690.0 + 900.0, // deep lakebed below lake
        0xff48_5054,
    );
    let lake_bed_gpu = GpuMap::from_map(&ctx.device, &lake_bed);

    let lake_eye = Vec3::new(0.0, 2_280.0, -7_000.0);
    let lake_target = Vec3::new(0.0, 3_690.0, 0.0);
    let lake_view = Mat4::look_at_rh(lake_eye, lake_target, Vec3::NEG_Y);
    let lake_proj = sh2_renderer::perspective_rh_reverse_z(
        45.0f32.to_radians(),
        480.0 / 360.0,
        100.0,
        200_000.0,
    );
    let lake_vp = lake_proj * lake_view;
    ctx.update_camera(lake_vp, lake_proj.inverse(), lake_eye);
    ctx.lake_water_enabled
        .store(true, std::sync::atomic::Ordering::Relaxed);
    ctx.water_reflection_pass_enabled
        .store(false, std::sync::atomic::Ordering::Relaxed);

    let mut grid = WaterGridSim::default();
    grid.add_impulse(24, 24, 18.0);
    grid.step();
    ctx.water_pipeline.update_grid(&ctx.queue, grid.heights());

    let lake_profile = water_room_profile(ROOM_TOWN_LAKE, 0).unwrap();
    let lake_uv_off = water_base_uv_offset(ROOM_TOWN_LAKE, 0, timer_ms, [0.0, 0.0]);
    let mut ripples = WaterRippleBuffer::default();
    ripples.ripples[0] = GpuOarRipple {
        pos_age: [0.0, 3_690.0, -1_500.0, 0.4],
        params: [900.0, 0.35, 600.0, 3.0],
    };

    let mut lake_frames = Vec::new();
    for (mode, suffix) in [
        (WaterQualityMode::ClassicPs2, "classic_ps2"),
        (WaterQualityMode::EnhancedEdition, "enhanced"),
        (WaterQualityMode::NativeEnhanced, "native"),
    ] {
        let uniforms = WaterUniforms {
            view_proj: lake_vp.to_cols_array_2d(),
            inv_proj: lake_proj.inverse().to_cols_array_2d(),
            cam_pos: [lake_eye.x, lake_eye.y, lake_eye.z, 1.0],
            water_tint: [0.05, 0.11, 0.14, 0.72],
            params: [
                3_690.0,
                0.0,
                0.0,
                if mode == WaterQualityMode::NativeEnhanced {
                    1.0
                } else {
                    0.0
                },
            ],
            enhance_params: [
                mode.shader_mode(),
                water_dudv_uv_addition(timer_ms),
                lake_profile.dudv_scale,
                lake_profile.dudv_spec_scale,
            ],
            caustics_and_shore: [
                lake_profile.spec_mult,
                lake_profile.spec_uv_mult,
                WATER_SHORELINE_DEPTH_EXTERIOR_MM,
                0.0,
            ],
            base_uv_offset: [lake_uv_off[0], lake_uv_off[1], WATER_WORLD_SCALE, 0.0],
            ..WaterUniforms::default()
        };
        ctx.water_pipeline.update(&ctx.queue, &uniforms, &ripples);
        ctx.render_scene(Some(&lake_bed_gpu), None, &[]);
        let rgba = readback_ldr_rgba(&ctx, 480, 360);
        if let Some(ref dir) = out_dir {
            write_png(
                &dir.join(format!("sh2_104_lake_{suffix}.png")),
                &rgba,
                480,
                360,
            );
        }
        lake_frames.push(rgba);
    }
    assert_ne!(
        lake_frames[0], lake_frames[1],
        "Toluca Lake EnhancedEdition must differ from ClassicPs2"
    );
    assert_ne!(
        lake_frames[1], lake_frames[2],
        "Toluca Lake NativeEnhanced shoreline must differ from EnhancedEdition"
    );
}

fn make_sloped_bed_map(
    origin_x: f32,
    origin_z: f32,
    size_x: f32,
    size_z: f32,
    y_near: f32,
    y_far: f32,
    color_abgr: u32,
) -> MapFile {
    let x0 = origin_x;
    let x1 = origin_x + size_x;
    let z0 = origin_z;
    let z1 = origin_z + size_z;
    let mut map = MapFile {
        name: "sloped_water_bed".to_string(),
        ..Default::default()
    };
    map.materials.push(MapMaterial {
        mode: 1,
        texture_id: 0,
        color: color_abgr,
        overlay: 0xff00_0000,
        specularity: 0.0,
    });
    map.batches.push(MapBatch {
        group: BatchGroup::Opaque,
        material_index: 0,
        geo_id: 0,
        bounds_min: [0.0; 3],
        bounds_max: [0.0; 3],
        positions: vec![
            [x0, y_near, z0],
            [x1, y_near, z0],
            [x0, y_far, z1],
            [x1, y_far, z1],
        ],
        uvs: vec![[0.0, 0.0], [4.0, 0.0], [0.0, 4.0], [4.0, 4.0]],
        colors: vec![[255, 255, 255, 255]; 4],
        normals: vec![[0.0, -1.0, 0.0]; 4],
        indices: vec![0, 1, 2, 1, 3, 2, 0, 2, 1, 1, 2, 3],
    });
    map
}

fn write_png(path: &Path, rgba: &[u8], width: u32, height: u32) {
    let img =
        image::RgbaImage::from_raw(width, height, rgba.to_vec()).expect("valid RGBA image buffer");
    img.save(path).expect("save PNG snapshot");
}

fn readback_ldr_rgba(ctx: &RenderContext, width: u32, height: u32) -> Vec<u8> {
    let bytes_per_row = (width * 4).div_ceil(256) * 256;
    let size = (bytes_per_row * height) as u64;
    let readback = ctx.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("SH2-104 Water Test Readback"),
        size,
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut encoder = ctx
        .device
        .create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("SH2-104 Readback Encoder"),
        });
    encoder.copy_texture_to_buffer(
        wgpu::TexelCopyTextureInfo {
            texture: &ctx.ldr_output_texture,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        wgpu::TexelCopyBufferInfo {
            buffer: &readback,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(bytes_per_row),
                rows_per_image: Some(height),
            },
        },
        wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
    );
    ctx.queue.submit(std::iter::once(encoder.finish()));

    let slice = readback.slice(..);
    let (tx, rx) = std::sync::mpsc::channel();
    slice.map_async(wgpu::MapMode::Read, move |res| {
        let _ = tx.send(res);
    });
    let _ = ctx.device.poll(wgpu::PollType::wait_indefinitely());
    rx.recv().unwrap().unwrap();

    let mapped = slice.get_mapped_range().expect("mapped range");
    let mut out = Vec::with_capacity((width * height * 4) as usize);
    for row in 0..height as usize {
        let start = row * bytes_per_row as usize;
        out.extend_from_slice(&mapped[start..start + (width * 4) as usize]);
    }
    drop(mapped);
    readback.unmap();
    out
}
