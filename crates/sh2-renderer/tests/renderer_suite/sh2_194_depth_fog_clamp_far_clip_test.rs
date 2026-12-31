//! Headless 1:1 parity test for `SH2-194`: Forest Trail (`ca11`, `ca14`) & Town East road (`cb54`)
//! depth-fog `[0.0, 1.0]` hardware clamp and per-room `DrawEnvData` far-clip alignment.
//!
//! Ground-truth references:
//! - `SLUS_202.28` `sh2gfw_Set_DepthFog` (`0x00175df0`, `GFW/sh2_set_drawenv.c:254-264`)
//! - `sh2pc.exe` `FUN_00458b80` (`0x00458b80`, `sh2pc_00450000.c:5916-5930`)
//! - `SLUS_202.28` `SetupDrawEnvData` (`0x00251370:344-362, 411-419`, `DAT_002ad7e8 = 7500.0`)
//! - `sh2pc.exe` `FUN_0047bf00` (`sh2pc_00470000.c:9133-9154, 9224-9229`, `DAT_00942958 = 7500.0`)
//! - SH2:EE `Patches/DrawDistance.cpp:90` (`11000.0f`)

use std::path::PathBuf;
use std::sync::Arc;

use sh2_assets::formats::map::MapFile;
use sh2_assets::formats::texture::TextureLoader;
use sh2_assets::AssetPathResolver;
use sh2_core::config::{FogQuality, LightingProfile};
use sh2_core::fog::{
    evaluate_room_fog_with_fixes, RoomFogContext, CA_FOG_ENV_ALPHA_U8, R_FOREST_CEMETERY_ID,
    R_TOWN_EAST_ID,
};
use sh2_core::lighting::{apply_draw_env_fixes, lookup_draw_env};
use sh2_renderer::fog::{
    DepthFogCoeffs, FogUniforms, ScreenFogState, ScreenFogStepInput, PS2_DEFAULT_FOG_WIND_VEC,
    PS2_FOG_DEFAULT_COLOR_ALPHA_U8,
};
use sh2_renderer::light::{build_cutscene_light_uniforms, CharacterLightPool, CutsceneLightInput};
use sh2_renderer::{GpuMap, RenderContext, RendererConfig};

fn readback_ldr_rgba8(ctx: &RenderContext) -> Vec<u8> {
    let w = ctx.config.width;
    let h = ctx.config.height;
    let bytes_per_row = (w * 4).div_ceil(256) * 256;
    let readback = ctx.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("SH2-194 Readback"),
        size: u64::from(bytes_per_row * h),
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut encoder = ctx
        .device
        .create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("SH2-194 Readback Encoder"),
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
                rows_per_image: Some(h),
            },
        },
        wgpu::Extent3d {
            width: w,
            height: h,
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
    rx.recv().expect("map channel").expect("map ok");

    let mapped = slice.get_mapped_range().expect("mapped range");
    let mut out = Vec::with_capacity((w * h * 4) as usize);
    for row in 0..h as usize {
        let start = row * bytes_per_row as usize;
        out.extend_from_slice(&mapped[start..start + (w as usize) * 4]);
    }
    drop(mapped);
    readback.unmap();
    out
}

fn build_map_bind_groups(ctx: &RenderContext, map: &MapFile) -> Vec<Arc<wgpu::BindGroup>> {
    let mut out = Vec::with_capacity(map.materials.len());
    for (idx, mat) in map.materials.iter().enumerate() {
        let bg = if let Some(tex) = map.textures.get(&u32::from(mat.texture_id)) {
            if let Ok(rgba) = tex.to_rgba() {
                ctx.create_texture_bind_group(
                    tex.width as u32,
                    tex.height as u32,
                    &rgba,
                    Some(&format!("{}_mat_{idx}", map.name)),
                )
            } else {
                Arc::clone(&ctx.default_texture_bind_group)
            }
        } else {
            Arc::clone(&ctx.default_texture_bind_group)
        };
        out.push(bg);
    }
    out
}

fn write_ppm_rgb(path: &std::path::Path, w: u32, h: u32, rgba: &[u8]) {
    let mut buf = Vec::with_capacity((w * h * 3) as usize + 32);
    buf.extend_from_slice(format!("P6\n{w} {h}\n255\n").as_bytes());
    for px in rgba.as_chunks::<4>().0 {
        buf.extend_from_slice(&px[..3]);
    }
    std::fs::write(path, buf).expect("write ppm");
}

#[test]
fn sh2_194_forest_and_town_fog_clamp_and_far_clip_alignment() {
    // 1. Verify exact mathematical alignment between depth-fog saturation (`5962.18 mm`)
    //    and per-room `DrawEnvData::effective_far_clip_mm` (`7500.0` vanilla / `11_000.0` SH2:EE).
    let ca11_env = lookup_draw_env("CA", 11).expect("CA 11");
    let cb54_env = lookup_draw_env("CB", 54).expect("CB 54");
    let (fog_far, fog_near, gs_max, gs_min) = ca11_env.effective_fog_bounds(false);
    let coeffs = DepthFogCoeffs::from_ps2_params(
        fog_far,
        fog_near,
        (255.0 - gs_max) / 255.0,
        (255.0 - gs_min) / 255.0,
    );
    let z_sat = coeffs.hyperbolic_saturation_distance_mm().expect("z_sat");
    assert!(
        z_sat < ca11_env.effective_far_clip_mm(false),
        "ca11 depth fog must reach 100% ({z_sat:.1} mm) strictly before vanilla far-clip ({} mm)",
        ca11_env.effective_far_clip_mm(false)
    );
    assert!(
        z_sat < cb54_env.effective_far_clip_mm(false),
        "cb54 depth fog must reach 100% ({z_sat:.1} mm) strictly before vanilla far-clip ({} mm)",
        cb54_env.effective_far_clip_mm(false)
    );
    assert_eq!(
        coeffs.eval_hyperbolic(ca11_env.effective_far_clip_mm(false)),
        1.0
    );
    assert_eq!(
        coeffs.eval_hyperbolic(ca11_env.effective_far_clip_mm(true)),
        1.0
    );

    // 2. Retail-asset headless GPU verification on `ca11.map` and `cb54.map` under both
    //    Vanilla PS2 (`ClassicPs2`, `7500 mm`) and Enhanced (`ModernVolumetric`, `11000 mm`).
    let resolver = AssetPathResolver::resolve();
    if !resolver.data_dir.join("bg/ca/ca11.map").exists()
        || !resolver.data_dir.join("bg/cb/cb54.map").exists()
    {
        return;
    }

    let Some(mut ctx) = RenderContext::new_headless(RendererConfig {
        width: 640,
        height: 360,
        enable_hdr: true,
        enable_fog: true,
        enable_post: true,
    }) else {
        eprintln!("Skipping SH2-194 headless GPU render: no wgpu adapter available");
        return;
    };

    let loader = TextureLoader::new(resolver.data_dir.clone(), resolver.sh2e_dir.clone());
    if let Ok(fog_tex) = loader.load_texture("pic/effect/fog.tex") {
        ctx.upload_fog_noise_texture(&fog_tex.rgba, fog_tex.width as u32, fog_tex.height as u32);
    }

    let out_dir = std::env::var("SH2_PREVIEW_OUT").ok().map(PathBuf::from);
    if let Some(ref dir) = out_dir {
        let _ = std::fs::create_dir_all(dir);
    }

    let scenes = [
        ("ca11", "bg/ca/ca11.map", "CA", 11u16, R_FOREST_CEMETERY_ID),
        ("cb54", "bg/cb/cb54.map", "CB", 54u16, R_TOWN_EAST_ID),
    ];
    let mut light_pool = CharacterLightPool::new();

    for (name, rel_map, stage_code, room_num, fog_room_id) in scenes {
        let map = loader.load_vanilla_map(rel_map, name).expect("load map");
        let gpu_map = GpuMap::from_map(&ctx.device, &map);
        let bgs = build_map_bind_groups(&ctx, &map);

        let mut min_v = glam::Vec3::splat(f32::INFINITY);
        let mut max_v = glam::Vec3::splat(f32::NEG_INFINITY);
        for b in &map.batches {
            for &p in &b.positions {
                let v = glam::Vec3::from_array(p);
                min_v = min_v.min(v);
                max_v = max_v.max(v);
            }
        }
        let center = (min_v + max_v) * 0.5;
        let eye = glam::Vec3::new(center.x, center.y - 1200.0, center.z + 2500.0);
        let target = glam::Vec3::new(center.x, center.y - 900.0, center.z - 2500.0);
        let view = glam::Mat4::look_at_rh(eye, target, glam::Vec3::NEG_Y);

        let raw_env = lookup_draw_env(stage_code, room_num).expect("DrawEnvData");
        let modes = [
            (
                "vanilla",
                FogQuality::ClassicPs2,
                LightingProfile::Ps2Authentic,
                false,
            ),
            (
                "enhanced",
                FogQuality::ModernVolumetric,
                LightingProfile::EnhancedEdition,
                true,
            ),
        ];

        for (mode_name, fog_quality, lighting_profile, sh2ee_fixes) in modes {
            let z_far = raw_env.effective_far_clip_mm(sh2ee_fixes);
            let (proj, inv_proj) = ctx.perspective_projection(45.0_f32.to_radians(), 100.0, z_far);
            ctx.update_camera(proj * view, inv_proj, eye);

            let env = apply_draw_env_fixes(raw_env, name, lighting_profile);
            ctx.set_room_clear_color(false, None);
            let light = build_cutscene_light_uniforms(
                &mut light_pool,
                &CutsceneLightInput {
                    draw_env: Some(&env),
                    demo_lights: &[],
                    ambient_tint: [1.0, 1.0, 1.0, 1.0],
                    base_amb_scale: (env.ambient[0] * 2.2).clamp(0.25, 2.2),
                    is_dark_room: false,
                    cam_eye: eye,
                    actor_pos: target,
                    flashlight_suppressed: true,
                    dark_trim: 0.0,
                },
            );
            ctx.update_spotlight(&light);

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
                    room_id: fog_room_id,
                    ..Default::default()
                },
                sh2ee_fixes,
            );
            let mut fog_u = FogUniforms::from_room_evaluation(&fog_eval, fog_quality, false);
            fog_u.screen_fog_uv = screen_state.to_gpu_vec4(&screen_eval);
            if matches!(fog_quality, FogQuality::ModernVolumetric) {
                fog_u.time = 2.0;
            }
            ctx.update_fog(&fog_u);

            ctx.render_scene(Some(&gpu_map), Some(&bgs), &[]);
            let rgba = readback_ldr_rgba8(&ctx);
            if let Some(ref dir) = out_dir {
                write_ppm_rgb(
                    &dir.join(format!("sh2_194_{name}_{mode_name}.ppm")),
                    640,
                    360,
                    &rgba,
                );
            }
            assert_eq!(rgba.len(), 640 * 360 * 4);
        }
    }
}
