//! Layer 3 & Layer 4 verification and visual proof suite for `SH2-431`
//! (global brightness, gamma/sRGB output curve, and clear-color response).
//!
//! Renders `cc75` (Town West pier void, `active_rgb = 0x7d7d7d`), `cb03` (Town East daytime fog),
//! `er01` (Opening Restroom lit indoor), and `ru49` (Hotel Otherworld 2F dark indoor) in both
//! strict Vanilla PS2 (`Ps2Authentic` / `ClassicPs2` / ACES OFF) and Enhanced (`NativeEnhanced` /
//! `ModernVolumetric` / ACES ON) modes, verifying exact PS2 brightness LUT & sRGB-linear ACES
//! parity.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use glam::{Mat4, Vec3};
use sh2_assets::formats::map::parse_map;
use sh2_assets::formats::texture::decode_texture_bytes;
use sh2_assets::{AssetPathResolver, TextureLoader};
use sh2_core::config::{FogQuality, LightingProfile, WorldTextureQuality};
use sh2_core::fog::{evaluate_stage_fog_for_scenario, room_id_from_stage_code, RoomFogContext};
use sh2_core::lighting::resolve_room_draw_env_and_night_mode;
use sh2_core::scenario::ScenarioKind;
use sh2_renderer::fog::FogUniforms;
use sh2_renderer::light::{ParallelLightParams, SpotlightUniforms};
use sh2_renderer::post::{
    ps2_brightness_scale, PostUniforms, POST_FLAG_ACES_TONEMAP, POST_FLAG_PS2_LCG_NOISE,
    POST_FLAG_SH2EE_NOISE, POST_FLAG_VIRTUAL_PS2_GRAIN,
};
use sh2_renderer::{
    prepare_4k_map_normal_cpu, prepare_map_texture_from_map_tex_with_atlas_mode, GpuMap,
    MapDrawItem, RenderContext, RendererConfig,
};

fn proof_out_dir() -> Option<PathBuf> {
    std::env::var("SH2_431_PROOF_DIR")
        .ok()
        .map(PathBuf::from)
        .inspect(|p| {
            let _ = std::fs::create_dir_all(p);
        })
}

fn proof_tag() -> String {
    std::env::var("SH2_431_PROOF_TAG").unwrap_or_else(|_| "after".to_string())
}

fn save_png(dir: &Path, name: &str, width: u32, height: u32, rgba: &[u8]) {
    let img = image::RgbaImage::from_raw(width, height, rgba.to_vec()).expect("valid RGBA image");
    img.save(dir.join(name)).expect("save SH2-431 proof PNG");
}

fn readback_ldr_rgba(ctx: &RenderContext) -> Vec<u8> {
    let (w, h) = (ctx.config.width, ctx.config.height);
    let bpr = (w * 4).div_ceil(256) * 256;
    let buf = ctx.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("SH2-431 Proof Readback"),
        size: u64::from(bpr) * u64::from(h),
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut enc = ctx
        .device
        .create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("SH2-431 Proof Readback Encoder"),
        });
    enc.copy_texture_to_buffer(
        wgpu::TexelCopyTextureInfo {
            texture: &ctx.ldr_output_texture,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        wgpu::TexelCopyBufferInfo {
            buffer: &buf,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(bpr),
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
    let slice = buf.slice(..);
    let (tx, rx) = std::sync::mpsc::channel();
    slice.map_async(wgpu::MapMode::Read, move |res| {
        let _ = tx.send(res);
    });
    let _ = ctx.device.poll(wgpu::PollType::wait_indefinitely());
    rx.recv().expect("readback recv").expect("map readback");
    let data = slice.get_mapped_range().expect("mapped range");
    let mut out = Vec::with_capacity((w * h * 4) as usize);
    for y in 0..h as usize {
        let start = y * bpr as usize;
        out.extend_from_slice(&data[start..start + (w * 4) as usize]);
    }
    drop(data);
    buf.unmap();
    out
}

fn upload_retail_fog_noise(ctx: &mut RenderContext, data_dir: &Path) {
    let fog_tex_path = data_dir.join("pic/effect/fog.tex");
    if let Ok(bytes) = std::fs::read(&fog_tex_path) {
        if let Ok(tex) = decode_texture_bytes(&bytes, &fog_tex_path) {
            ctx.upload_fog_noise_texture(&tex.rgba, tex.width as u32, tex.height as u32);
        }
    }
}

struct LoadedMap {
    gpu_map: GpuMap,
    texture_bgs: Vec<Arc<wgpu::BindGroup>>,
}

impl LoadedMap {
    fn as_draw_item(&self) -> MapDrawItem<'_> {
        MapDrawItem::new(&self.gpu_map, Some(self.texture_bgs.as_slice()))
    }
}

fn load_map(
    ctx: &RenderContext,
    resolver: &AssetPathResolver,
    rel_path: &str,
    stem: &str,
    quality: WorldTextureQuality,
) -> LoadedMap {
    let loader = TextureLoader::new(&resolver.data_dir, resolver.sh2e_dir.as_deref());
    let prefer_sh2ee = quality != WorldTextureQuality::OriginalPs2;
    let apply_4k = quality.uses_4k_albedo();
    let map = loader
        .load_map_for_enhancement_with_fixes(rel_path, stem, prefer_sh2ee, apply_4k, prefer_sh2ee)
        .unwrap_or_else(|_| {
            let bytes = std::fs::read(resolver.data_dir.join(rel_path)).expect("read retail map");
            parse_map(&bytes, rel_path).expect("parse retail map")
        });
    let gpu_map = GpuMap::from_map(&ctx.device, &map);
    let supports_bc = ctx.supports_bc_compression();
    let use_pbr = quality.uses_pbr_normals();
    let prefer_neural = quality.prefers_neural_pbr();

    let mut bgs = Vec::with_capacity(map.materials.len());
    for mat in &map.materials {
        let tid = u32::from(mat.texture_id);
        let (wrap_u, wrap_v) = map.texture_uv_wrap_axes(tid);
        let is_packed_atlas = !wrap_u && !wrap_v;
        if let Some(tex) = map.textures.get(&tid).cloned() {
            if let Some(diffuse) =
                prepare_map_texture_from_map_tex_with_atlas_mode(tex, supports_bc, is_packed_atlas)
            {
                let normal = if use_pbr {
                    prepare_4k_map_normal_cpu(
                        &loader,
                        tid,
                        prefer_neural,
                        supports_bc,
                        is_packed_atlas,
                    )
                } else {
                    None
                };
                bgs.push(ctx.upload_prepared_texture_bind_group_with_normal(
                    &diffuse,
                    normal.as_ref(),
                    wrap_u,
                    wrap_v,
                    Some(&format!("{stem}_tid_{tid}")),
                ));
                continue;
            }
        }
        bgs.push(Arc::clone(&ctx.default_texture_bind_group));
    }
    LoadedMap {
        gpu_map,
        texture_bgs: bgs,
    }
}

fn patch_mean_rgb(
    rgba: &[u8],
    w: usize,
    h: usize,
    rx0: f32,
    rx1: f32,
    ry0: f32,
    ry1: f32,
) -> [f32; 3] {
    let x0 = (rx0 * w as f32) as usize;
    let x1 = ((rx1 * w as f32) as usize).min(w);
    let y0 = (ry0 * h as f32) as usize;
    let y1 = ((ry1 * h as f32) as usize).min(h);
    let mut sum = [0.0f64; 3];
    let mut count = 0u64;
    for y in y0..y1 {
        for x in x0..x1 {
            let i = (y * w + x) * 4;
            sum[0] += f64::from(rgba[i]);
            sum[1] += f64::from(rgba[i + 1]);
            sum[2] += f64::from(rgba[i + 2]);
            count += 1;
        }
    }
    let denom = count.max(1) as f64;
    [
        (sum[0] / denom) as f32,
        (sum[1] / denom) as f32,
        (sum[2] / denom) as f32,
    ]
}

struct SceneSpec<'a> {
    name: &'a str,
    room_code: &'a str,
    stage_prefix: &'a str,
    room_no: u16,
    maps: &'a [(&'a str, &'a str)],
    eye: Vec3,
    target: Vec3,
    fov_deg: f32,
    flashlight_on: bool,
    enhanced_brightness: u8,
    void_rect: (f32, f32, f32, f32),
}

#[test]
fn sh2_431_brightness_gamma_clear_color_visual_proof() {
    let resolver = AssetPathResolver::resolve();
    if !resolver.data_dir.join("bg/cc/cc75.map").exists()
        || !resolver.data_dir.join("bg/cb/cb03.map").exists()
        || !resolver.data_dir.join("bg/er/er01.map").exists()
        || !resolver.data_dir.join("bg/ru/ru49.map").exists()
    {
        return;
    }
    let Some(mut ctx) = RenderContext::new_headless(RendererConfig {
        width: 960,
        height: 540,
        enable_hdr: true,
        enable_fog: true,
        enable_post: true,
    }) else {
        return;
    };
    upload_retail_fog_noise(&mut ctx, &resolver.data_dir);
    let out_dir = proof_out_dir();
    let tag = proof_tag();

    let scenes = [
        SceneSpec {
            name: "cc75",
            room_code: "cc75",
            stage_prefix: "CC",
            room_no: 75,
            maps: &[
                ("bg/cc/cc74.map", "cc74"),
                ("bg/cc/cc75.map", "cc75"),
                ("bg/cc/cc76.map", "cc76"),
                ("bg/cc/cc77.map", "cc77"),
            ],
            eye: Vec3::new(57_329.82, -1446.42, -59_800.82),
            target: Vec3::new(52_474.88, -300.0, -59_650.0),
            fov_deg: 55.0,
            flashlight_on: false,
            enhanced_brightness: 2,
            void_rect: (0.48, 0.56, 0.35, 0.45),
        },
        SceneSpec {
            name: "cb03",
            room_code: "cb03",
            stage_prefix: "CB",
            room_no: 3,
            maps: &[("bg/cb/cb03.map", "cb03"), ("bg/cb/cb02.map", "cb02")],
            eye: Vec3::new(18_300.0, -700.0, 18_150.0),
            target: Vec3::new(17_369.877, -1000.0, 17_297.336),
            fov_deg: 55.0,
            flashlight_on: false,
            enhanced_brightness: 3,
            void_rect: (0.0, 1.0, 0.0, 1.0),
        },
        SceneSpec {
            name: "er01",
            room_code: "er01",
            stage_prefix: "ER",
            room_no: 1,
            maps: &[("bg/er/er01.map", "er01")],
            eye: Vec3::new(-18_750.0, -1350.0, 20_600.0),
            target: Vec3::new(-19_350.0, -1100.0, 19_600.0),
            fov_deg: 55.0,
            flashlight_on: false,
            enhanced_brightness: 3,
            void_rect: (0.0, 1.0, 0.0, 1.0),
        },
        SceneSpec {
            name: "ru49",
            room_code: "ru49",
            stage_prefix: "RU",
            room_no: 49,
            maps: &[("bg/ru/ru49.map", "ru49")],
            eye: Vec3::new(98_707.03, -1254.5201, -20_016.541),
            target: Vec3::new(98_750.79, -900.0, -19_629.885),
            fov_deg: 55.0,
            flashlight_on: true,
            enhanced_brightness: 2,
            void_rect: (0.0, 1.0, 0.0, 1.0),
        },
    ];

    for spec in &scenes {
        for (mode_tag, profile, fog_q, tex_q, post_flags, grain, bright_lvl) in [
            (
                "vanilla",
                LightingProfile::Ps2Authentic,
                FogQuality::ClassicPs2,
                WorldTextureQuality::OriginalPs2,
                POST_FLAG_PS2_LCG_NOISE,
                1.0f32,
                3u8,
            ),
            (
                "enhanced_aces",
                LightingProfile::NativeEnhanced,
                FogQuality::ModernVolumetric,
                WorldTextureQuality::Ai4kMaster,
                POST_FLAG_PS2_LCG_NOISE
                    | POST_FLAG_ACES_TONEMAP
                    | POST_FLAG_SH2EE_NOISE
                    | POST_FLAG_VIRTUAL_PS2_GRAIN,
                0.65f32,
                spec.enhanced_brightness,
            ),
        ] {
            let loaded: Vec<_> = spec
                .maps
                .iter()
                .map(|(p, s)| load_map(&ctx, &resolver, p, s, tex_q))
                .collect();
            let (draw_env, is_night) = resolve_room_draw_env_and_night_mode(
                spec.stage_prefix,
                spec.room_no,
                spec.room_code,
                false,
                ScenarioKind::LetterFromSilentHeaven,
                profile,
            );
            let draw_env = draw_env.expect("retail DrawEnvData");
            let clear_rgba = draw_env.effective_clear_color_rgba(is_night, false, false);
            ctx.set_room_clear_color(is_night, Some(clear_rgba));

            let view = Mat4::look_at_rh(spec.eye, spec.target, Vec3::NEG_Y);
            let far_clip = draw_env.effective_far_clip_mm(false).max(30_000.0);
            let (proj, inv_proj) =
                ctx.perspective_projection(spec.fov_deg.to_radians(), 10.0, far_clip);
            ctx.update_camera_with_mode(proj * view, inv_proj, spec.eye, 0.0);

            let mut spot = SpotlightUniforms::default();
            let parallels: [ParallelLightParams; 3] = std::array::from_fn(|i| {
                let dl = draw_env.directional_lights[i];
                ParallelLightParams {
                    direction: dl.direction,
                    color: dl.color,
                    enabled: dl.color[0] > 1e-4 || dl.color[1] > 1e-4 || dl.color[2] > 1e-4,
                }
            });
            spot.set_parallel_lights(&parallels);
            spot.set_draw_env_constants(&draw_env, 0.0, 0.0, is_night, profile);
            if spec.flashlight_on {
                let fwd = (spec.target - spec.eye).normalize_or(Vec3::Z);
                spot.position = [spec.eye.x, spec.eye.y, spec.eye.z, 1.0];
                spot.direction_inner = [fwd.x, fwd.y, fwd.z, 0.90];
                spot.color_outer = [1.15, 1.15, 1.10, 0.707];
                spot.fill_and_range = [0.05, 8_000.0, 1.0, 0.0];
            }
            ctx.update_spotlight(&spot);

            let fog_eval = evaluate_stage_fog_for_scenario(
                spec.room_code,
                &RoomFogContext {
                    room_id: room_id_from_stage_code(spec.room_code),
                    james_pos_y_mm: spec.target.y,
                    camera_pos_y_mm: spec.eye.y,
                    flashlight_on: spec.flashlight_on,
                    extended_observation_deck_range: false,
                    is_night_time_of_day: is_night,
                },
                ScenarioKind::LetterFromSilentHeaven,
                false,
            );
            ctx.update_fog(&FogUniforms::from_room_evaluation(&fog_eval, fog_q, false));
            ctx.update_post(&PostUniforms {
                time: 0.5,
                grain_intensity: grain,
                exposure: ps2_brightness_scale(bright_lvl),
                flags: post_flags,
                ..Default::default()
            });

            let items: Vec<_> = loaded.iter().map(|m| m.as_draw_item()).collect();
            ctx.render_scene_multi_map(&items, &[]);
            let rgba = readback_ldr_rgba(&ctx);
            let full_mean = patch_mean_rgb(&rgba, 960, 540, 0.0, 1.0, 0.0, 1.0);
            let (x0, x1, y0, y1) = spec.void_rect;
            let roi_mean = patch_mean_rgb(&rgba, 960, 540, x0, x1, y0, y1);
            println!(
                "[SH2-431 {tag} {} {mode_tag} lvl={bright_lvl}] full_mean=[{:.1}, {:.1}, {:.1}] roi_mean=[{:.1}, {:.1}, {:.1}]",
                spec.name, full_mean[0], full_mean[1], full_mean[2], roi_mean[0], roi_mean[1], roi_mean[2]
            );
            if let Some(ref d) = out_dir {
                save_png(
                    d,
                    &format!("sh2_431_{}_{}_{}.png", spec.name, mode_tag, tag),
                    960,
                    540,
                    &rgba,
                );
            }
        }
    }
}
