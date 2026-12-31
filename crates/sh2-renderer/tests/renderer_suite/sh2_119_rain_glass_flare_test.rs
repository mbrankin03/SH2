//! Integration & Layer 4 headless visual verification tests for `SH2-119`:
//! - PS2 rain streaks (`ef_rain.c`) vs SH2:EE 4-triangle tapered teardrops (`RainParticles.cpp`)
//! - Shattering street-car/window glass (`ef_broken_glass.c` + `hh_class_glass_piece_00.c` + `glas03.tbn2`)
//! - Full 4-layer PS2 lens flare (`lens_flare.c` + `kari_lf_draw.c` + `lens_flare.tbn2`)

use std::path::{Path, PathBuf};

use glam::{Mat4, Vec3};
use sh2_assets::formats::texture::decode_texture_bytes;
use sh2_core::config::{AppConfig, EnhancedPreset};
use sh2_core::effects::{
    compute_ps2_rain_alpha, FxRng, GlassBreakSystem, RainDropSystem, RainSegment,
};
use sh2_core::lighting::{
    evaluate_ps2_lens_flare_4layer, Ps2DirectionalLensFlareInput, LENS_FLARE_4LAYER_QUAD_COUNT,
};
use sh2_renderer::effects::{
    FxTextureSlot, GpuFxQuad, GpuLensFlareQuad, GpuRainSegment, LensFlarePipeline,
    RainParticlePipeline, RainUniforms,
};
use sh2_renderer::post::PostUniforms;
use sh2_renderer::{RenderContext, RendererConfig};

fn retail_effect_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../Silent-Hill-2-Restless-Dreams_Win_EN_Full-Rip/Silent Hill 2/data/pic/effect")
}

fn readback_ldr_rgba(ctx: &RenderContext, width: u32, height: u32) -> Vec<u8> {
    let bytes_per_row = (width * 4).div_ceil(256) * 256;
    let readback = ctx.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("SH2-119 Readback Buffer"),
        size: (bytes_per_row * height) as u64,
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut encoder = ctx
        .device
        .create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("SH2-119 Readback Encoder"),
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
    ctx.queue.submit(Some(encoder.finish()));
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

fn write_png_rgba(path: &Path, width: u32, height: u32, rgba: &[u8]) {
    fn crc32(data: &[u8]) -> u32 {
        let mut crc = 0xffff_ffffu32;
        for &b in data {
            crc ^= u32::from(b);
            for _ in 0..8 {
                crc = if (crc & 1) != 0 {
                    (crc >> 1) ^ 0xedb8_8320
                } else {
                    crc >> 1
                };
            }
        }
        !crc
    }
    fn push_chunk(out: &mut Vec<u8>, tag: &[u8; 4], payload: &[u8]) {
        out.extend_from_slice(&(payload.len() as u32).to_be_bytes());
        let start = out.len();
        out.extend_from_slice(tag);
        out.extend_from_slice(payload);
        let crc = crc32(&out[start..]);
        out.extend_from_slice(&crc.to_be_bytes());
    }
    let mut raw = Vec::with_capacity(((width * 4 + 1) * height) as usize);
    let stride = (width * 4) as usize;
    for y in 0..height as usize {
        raw.push(0); // Filter type 0 (None)
        raw.extend_from_slice(&rgba[y * stride..(y + 1) * stride]);
    }
    // Minimal RFC 1950 zlib stream using uncompressed stored deflate blocks (max 65535 bytes each)
    let mut zlib = Vec::with_capacity(raw.len() + 64);
    zlib.extend_from_slice(&[0x78, 0x01]);
    let mut pos = 0usize;
    while pos < raw.len() {
        let len = (raw.len() - pos).min(65_535);
        let is_last = if pos + len == raw.len() { 1u8 } else { 0u8 };
        zlib.push(is_last);
        zlib.extend_from_slice(&(len as u16).to_le_bytes());
        zlib.extend_from_slice(&(!(len as u16)).to_le_bytes());
        zlib.extend_from_slice(&raw[pos..pos + len]);
        pos += len;
    }
    let (mut s1, mut s2) = (1u32, 0u32);
    for &b in &raw {
        s1 = (s1 + u32::from(b)) % 65_521;
        s2 = (s2 + s1) % 65_521;
    }
    zlib.extend_from_slice(&((s2 << 16) | s1).to_be_bytes());

    let mut png = Vec::with_capacity(zlib.len() + 64);
    png.extend_from_slice(&[137, 80, 78, 71, 13, 10, 26, 10]);
    let mut ihdr = Vec::with_capacity(13);
    ihdr.extend_from_slice(&width.to_be_bytes());
    ihdr.extend_from_slice(&height.to_be_bytes());
    ihdr.extend_from_slice(&[8, 6, 0, 0, 0]); // 8-bit RGBA
    push_chunk(&mut png, b"IHDR", &ihdr);
    push_chunk(&mut png, b"IDAT", &zlib);
    push_chunk(&mut png, b"IEND", &[]);
    std::fs::write(path, png).expect("write PNG file");
}

fn maybe_save_png(name: &str, width: u32, height: u32, rgba: &[u8]) {
    if let Ok(dir) = std::env::var("SH2_119_OUT_DIR") {
        let out_dir = Path::new(&dir);
        let _ = std::fs::create_dir_all(out_dir);
        write_png_rgba(&out_dir.join(name), width, height, rgba);
    }
}

fn count_lit_pixels(rgba: &[u8], threshold: u8) -> usize {
    rgba.as_chunks::<4>()
        .0
        .iter()
        .filter(|px| px[0] > threshold || px[1] > threshold || px[2] > threshold)
        .count()
}

#[test]
fn sh2_119_presets_gate_enhanced_rain_and_validate_shaders() {
    let mut cfg = AppConfig::default();
    cfg.apply_enhanced_preset(EnhancedPreset::Ps2Authentic);
    assert!(!cfg.video.enable_enhanced_rain);
    assert_eq!(cfg.detect_enhanced_preset(), EnhancedPreset::Ps2Authentic);

    cfg.apply_enhanced_preset(EnhancedPreset::Sh2ee);
    assert!(cfg.video.enable_enhanced_rain);
    assert_eq!(cfg.detect_enhanced_preset(), EnhancedPreset::Sh2ee);

    cfg.apply_enhanced_preset(EnhancedPreset::NativeEnhanced);
    assert!(cfg.video.enable_enhanced_rain);
    assert_eq!(cfg.detect_enhanced_preset(), EnhancedPreset::NativeEnhanced);

    // Validate RainParticlePipeline WGSL via naga
    let rain_mod =
        naga::front::wgsl::parse_str(RainParticlePipeline::WGSL_SHADER).expect("parse rain WGSL");
    let mut validator = naga::valid::Validator::new(
        naga::valid::ValidationFlags::all(),
        naga::valid::Capabilities::all(),
    );
    validator.validate(&rain_mod).expect("validate rain WGSL");
}

#[test]
fn sh2_119_headless_visual_verification_rain_glass_and_4layer_lens_flare() {
    let width = 512u32;
    let height = 384u32;
    let Some(mut ctx) = RenderContext::new_headless(RendererConfig {
        width,
        height,
        enable_hdr: true,
        enable_fog: false,
        enable_post: true,
    }) else {
        return;
    };

    // Load real retail `glas03.tbn2` (512x512) and `lens_flare.tbn2` (128x128)
    let dir = retail_effect_dir();
    if dir.exists() {
        let glas_path = dir.join("glas03.tbn2");
        let glas_bytes = std::fs::read(&glas_path).expect("read glas03.tbn2");
        let glas_tex = decode_texture_bytes(&glas_bytes, &glas_path).expect("decode glas03.tbn2");
        assert_eq!((glas_tex.width, glas_tex.height), (512, 512));
        ctx.upload_billboard_fx_texture(
            FxTextureSlot::Glass,
            &glas_tex.rgba,
            glas_tex.width as u32,
            glas_tex.height as u32,
        );

        let flare_path = dir.join("lens_flare.tbn2");
        let flare_bytes = std::fs::read(&flare_path).expect("read lens_flare.tbn2");
        let flare_tex =
            decode_texture_bytes(&flare_bytes, &flare_path).expect("decode lens_flare.tbn2");
        assert_eq!((flare_tex.width, flare_tex.height), (128, 128));
        ctx.upload_lens_flare_texture(
            &flare_tex.rgba,
            flare_tex.width as u32,
            flare_tex.height as u32,
        );
    }

    let aspect = (width as f32) / (height as f32);
    // PS2 Y-down camera looking along +Z
    let cam_pos = Vec3::new(0.0, -900.0, -1400.0);
    let view = Mat4::look_at_rh(cam_pos, Vec3::new(0.0, -700.0, 400.0), Vec3::NEG_Y);
    let proj = sh2_renderer::perspective_rh_reverse_z(55f32.to_radians(), aspect, 50.0, 20_000.0);
    let view_proj = proj * view;
    ctx.update_camera(view_proj, proj.inverse(), cam_pos);
    ctx.clear_color_rgba.store(
        u32::from_le_bytes([12, 16, 24, 255]),
        std::sync::atomic::Ordering::Relaxed,
    );
    ctx.update_post(&PostUniforms {
        grain_intensity: 0.0,
        exposure: 1.0,
        ..PostUniforms::default()
    });

    let render_once = |ctx: &RenderContext| -> Vec<u8> {
        ctx.render_scene(None, None, &[]);
        readback_ldr_rgba(ctx, width, height)
    };

    // -----------------------------------------------------------------------
    // 1. Rain: Vanilla PS2 gradient streaks vs Enhanced SH2:EE teardrops
    // -----------------------------------------------------------------------
    let mut rng = FxRng::new(119);
    let mut rain = RainDropSystem::default();
    rain.spawn_around_yaw(cam_pos, 0.0, 180, &mut rng);
    for _ in 0..8 {
        rain.step_with_yaw(cam_pos, 0.0, 0.0, 1.0 / 30.0, &mut rng);
    }
    let mut segs: Vec<RainSegment> = Vec::new();
    rain.collect_segments_into(&mut segs);
    let alpha = compute_ps2_rain_alpha(true, 0.75, 1.0, 48.0);
    let gpu_rain: Vec<GpuRainSegment> = segs
        .iter()
        .map(|s| GpuRainSegment::from_segment(s, alpha))
        .collect();

    // 1a. Vanilla PS2 mode (`enable_enhanced_rain = false`, exact 1-pixel GS LINE width)
    let vanilla_rain_u =
        RainUniforms::new_with_viewport(cam_pos, Vec3::Z, true, false, width as f32, height as f32);
    ctx.update_rain_particles(&vanilla_rain_u, &gpu_rain);
    let px_rain_vanilla = render_once(&ctx);
    maybe_save_png(
        "sh2_119_rain_vanilla_ps2.png",
        width,
        height,
        &px_rain_vanilla,
    );
    let lit_vanilla = count_lit_pixels(&px_rain_vanilla, 30);
    assert!(
        lit_vanilla > 150,
        "Vanilla PS2 rain must render visible streaks (got {lit_vanilla} lit pixels)"
    );

    // 1b. Enhanced SH2:EE mode (`enable_enhanced_rain = true`, 45-deg flashlight cone)
    let sh2ee_rain_u =
        RainUniforms::new_with_viewport(cam_pos, Vec3::Z, true, true, width as f32, height as f32);
    ctx.update_rain_particles(&sh2ee_rain_u, &gpu_rain);
    let px_rain_sh2ee = render_once(&ctx);
    maybe_save_png(
        "sh2_119_rain_sh2ee_teardrops.png",
        width,
        height,
        &px_rain_sh2ee,
    );
    let lit_sh2ee = count_lit_pixels(&px_rain_sh2ee, 30);
    assert!(
        lit_sh2ee > 150,
        "Enhanced SH2:EE teardrop rain must render visible droplets (got {lit_sh2ee} lit pixels)"
    );
    assert_ne!(
        px_rain_vanilla, px_rain_sh2ee,
        "Vanilla PS2 rain streaks and Enhanced SH2:EE teardrops must produce distinct frames"
    );

    // Clear rain for glass capture
    ctx.update_rain_particles(&RainUniforms::default(), &[]);

    // -----------------------------------------------------------------------
    // 2. Shattering Glass (`glas03.tbn2`): BrokenGlassBurst + GlassBreakSystem
    // -----------------------------------------------------------------------
    let mut glass = GlassBreakSystem::default();
    glass.trigger_window_burst(
        Vec3::new(0.0, -750.0, -500.0),
        Vec3::new(0.0, 0.0, -1.0),
        &mut rng,
    );
    glass.trigger_break(
        Vec3::new(0.0, -700.0, -450.0),
        Vec3::new(0.0, -250.0, -300.0),
    );
    for _ in 0..8 {
        glass.step(1.0 / 30.0, 0.0, &mut rng);
    }
    let mut glass_quads = Vec::new();
    for s in &glass.shards {
        glass_quads.push(GpuFxQuad::from_glass_shard_lit(
            s,
            Vec3::new(0.2, -0.9, 0.3),
            Vec3::new(0.0, 0.0, -1.0),
        ));
    }
    for wb in &glass.window_bursts {
        for p in &wb.particles {
            glass_quads.push(GpuFxQuad::from_broken_glass_particle(p, wb.dir_angle));
        }
    }
    assert!(glass_quads.len() > 300);
    ctx.update_billboard_fx_batches(&[], &[(FxTextureSlot::Glass, &glass_quads)]);
    let px_glass = render_once(&ctx);
    maybe_save_png("sh2_119_broken_glass.png", width, height, &px_glass);
    let lit_glass = count_lit_pixels(&px_glass, 30);
    assert!(
        lit_glass > 500,
        "Shattering glas03.tbn2 shards must render visibly (got {lit_glass} lit pixels)"
    );

    // Clear glass for lens flare capture
    ctx.update_billboard_fx_batches(&[], &[]);

    // -----------------------------------------------------------------------
    // 3. Full 4-Layer PS2 Lens Flare (`lens_flare.tbn2`, 27 quads)
    // -----------------------------------------------------------------------
    let flare_input = Ps2DirectionalLensFlareInput {
        light_pos_world: Vec3::new(140.0, -820.0, -200.0),
        light_dir_world: Vec3::new(-0.1, 0.05, -1.0).normalize(),
        color: Vec3::new(1.0, 0.96, 0.90),
        brightness_norm: 1.0,
    };
    let flare_quads = evaluate_ps2_lens_flare_4layer(&flare_input, view, proj, aspect, 1.35);
    assert_eq!(flare_quads.len(), LENS_FLARE_4LAYER_QUAD_COUNT);
    let gpu_flares: Vec<GpuLensFlareQuad> = flare_quads.into_iter().map(Into::into).collect();
    ctx.update_lens_flares(&gpu_flares);
    let px_flare = render_once(&ctx);
    maybe_save_png("sh2_119_lens_flare_4layer.png", width, height, &px_flare);
    let lit_flare = count_lit_pixels(&px_flare, 35);
    assert!(
        lit_flare > 1000,
        "4-layer PS2 lens_flare.tbn2 must render core + 16 starburst rays + 6 ghosts + 2 overlays (got {lit_flare} lit pixels)"
    );
    // Keep LensFlarePipeline referenced for visibility
    let _ = std::mem::size_of::<LensFlarePipeline>();
}
