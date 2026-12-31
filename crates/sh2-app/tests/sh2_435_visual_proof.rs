//! Layer 3 & Layer 4 verification and visual proof suite for `SH2-435`
//! (eliminating `SH2-431` linear-light ACES toe crush in `NativeEnhanced` SDR mode).
//!
//! Renders `ps09` (FL on, Toluca Prison dark indoor), `ru25` (Hotel Otherworld dark indoor),
//! `hp137` (FL off, Brookhaven Hospital Otherworld dark indoor), and `ob01` (Observation Deck
//! daytime fog) in both strict Vanilla PS2 (`Ps2Authentic` / `ClassicPs2` / tonemap OFF) and
//! Enhanced (`NativeEnhanced` / `ModernVolumetric` / tonemap ON) modes, verifying that shadows
//! and midtones match Vanilla without 4x-14x ACES toe darkening while preserving smooth HDR
//! highlight roll-off.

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
    std::env::var("SH2_435_PROOF_DIR")
        .ok()
        .map(PathBuf::from)
        .inspect(|p| {
            let _ = std::fs::create_dir_all(p);
        })
}

fn proof_tag() -> String {
    std::env::var("SH2_435_PROOF_TAG").unwrap_or_else(|_| "after".to_string())
}

fn save_png(dir: &Path, name: &str, width: u32, height: u32, rgba: &[u8]) {
    let img = image::RgbaImage::from_raw(width, height, rgba.to_vec()).expect("valid RGBA image");
    img.save(dir.join(name)).expect("save SH2-435 proof PNG");
}

fn readback_ldr_rgba(ctx: &RenderContext) -> Vec<u8> {
    let (w, h) = (ctx.config.width, ctx.config.height);
    let bpr = (w * 4).div_ceil(256) * 256;
    let buf = ctx.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("SH2-435 Proof Readback"),
        size: u64::from(bpr) * u64::from(h),
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut enc = ctx
        .device
        .create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("SH2-435 Proof Readback Encoder"),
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

fn luma_stats(rgba: &[u8]) -> (f32, f32) {
    let mut sum = 0.0f64;
    let mut hist = [0u64; 256];
    let n = rgba.len() / 4;
    for px in rgba.as_chunks::<4>().0 {
        let luma =
            0.2126 * f64::from(px[0]) + 0.7152 * f64::from(px[1]) + 0.0722 * f64::from(px[2]);
        sum += luma;
        let idx = (luma.round() as usize).min(255);
        hist[idx] += 1;
    }
    let mean = (sum / n.max(1) as f64) as f32;
    let target_95 = (n as f64 * 0.95) as u64;
    let mut acc = 0u64;
    let mut p95 = 0.0f32;
    for (i, &c) in hist.iter().enumerate() {
        acc += c;
        if acc >= target_95 {
            p95 = i as f32;
            break;
        }
    }
    (mean, p95)
}

struct RoomSpec<'a> {
    name: &'a str,
    room_code: &'a str,
    stage_prefix: &'a str,
    room_no: u16,
    map_rel: &'a str,
    eye: Vec3,
    target: Vec3,
    fov_deg: f32,
    flashlight_on: bool,
    is_ob01_clear: bool,
}

#[test]
fn sh2_435_tonemap_no_toe_crush_visual_proof() {
    let resolver = AssetPathResolver::resolve();
    if !resolver.data_dir.join("bg/ps/ps09.map").exists()
        || !resolver.data_dir.join("bg/ru/ru25.map").exists()
        || !resolver.data_dir.join("bg/hp/hp137.map").exists()
        || !resolver.data_dir.join("bg/ob/ob01.map").exists()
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
    let allow_before = std::env::var("SH2_435_ALLOW_BEFORE").is_ok();

    let rooms = [
        RoomSpec {
            name: "ps09",
            room_code: "ps09",
            stage_prefix: "PS",
            room_no: 9,
            map_rel: "bg/ps/ps09.map",
            eye: Vec3::new(-11_666.667, -1_350.0, 117_233.336),
            target: Vec3::new(-11_666.667, -1_100.0, 119_500.0),
            fov_deg: 55.0,
            flashlight_on: true,
            is_ob01_clear: false,
        },
        RoomSpec {
            name: "ru25",
            room_code: "ru25",
            stage_prefix: "RU",
            room_no: 25,
            map_rel: "bg/ru/ru25.map",
            eye: Vec3::new(-19_466.666, -1_350.0, 22_666.666),
            target: Vec3::new(-17_000.0, -1_050.0, 22_666.666),
            fov_deg: 55.0,
            flashlight_on: false,
            is_ob01_clear: false,
        },
        RoomSpec {
            name: "hp137",
            room_code: "hp137",
            stage_prefix: "HP",
            room_no: 137,
            map_rel: "bg/hp/hp137.map",
            eye: Vec3::new(17_400.0, -1_350.0, -25_600.0),
            target: Vec3::new(15_800.0, -1_100.0, -24_000.0),
            fov_deg: 55.0,
            flashlight_on: false,
            is_ob01_clear: false,
        },
        RoomSpec {
            name: "ob01",
            room_code: "ob01",
            stage_prefix: "OB",
            room_no: 1,
            map_rel: "bg/ob/ob01.map",
            eye: Vec3::new(19_350.25, -4_570.0, -16_552.0),
            target: Vec3::new(19_350.25, -70.0, -525.0),
            fov_deg: 45.0,
            flashlight_on: false,
            is_ob01_clear: true,
        },
    ];

    for spec in &rooms {
        let mut means = [0.0f32; 2];
        for (idx, (mode_tag, profile, fog_q, tex_q, post_flags, grain)) in [
            (
                "vanilla",
                LightingProfile::Ps2Authentic,
                FogQuality::ClassicPs2,
                WorldTextureQuality::OriginalPs2,
                POST_FLAG_PS2_LCG_NOISE,
                1.0f32,
            ),
            (
                "enhanced",
                LightingProfile::NativeEnhanced,
                FogQuality::ModernVolumetric,
                WorldTextureQuality::Ai4kMaster,
                POST_FLAG_PS2_LCG_NOISE
                    | POST_FLAG_ACES_TONEMAP
                    | POST_FLAG_SH2EE_NOISE
                    | POST_FLAG_VIRTUAL_PS2_GRAIN,
                0.65f32,
            ),
        ]
        .into_iter()
        .enumerate()
        {
            let loaded = load_map(&ctx, &resolver, spec.map_rel, spec.room_code, tex_q);
            let (draw_env, is_night) = resolve_room_draw_env_and_night_mode(
                spec.stage_prefix,
                spec.room_no,
                spec.room_code,
                false,
                ScenarioKind::LetterFromSilentHeaven,
                profile,
            );
            let draw_env = draw_env.expect("retail DrawEnvData");
            let clear_rgba =
                draw_env.effective_clear_color_rgba(is_night, false, spec.is_ob01_clear);
            ctx.set_room_clear_color(is_night, Some(clear_rgba));

            let view = Mat4::look_at_rh(spec.eye, spec.target, Vec3::NEG_Y);
            let far_clip = draw_env.effective_far_clip_mm(false).max(45_000.0);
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
                exposure: ps2_brightness_scale(3),
                flags: post_flags,
                ..Default::default()
            });

            ctx.render_scene_multi_map(&[loaded.as_draw_item()], &[]);
            let rgba = readback_ldr_rgba(&ctx);
            let (mean, p95) = luma_stats(&rgba);
            means[idx] = mean;
            println!(
                "[SH2-435 {tag} {:5} {:8}] mean_luma={mean:6.2} p95={p95:5.1}",
                spec.name, mode_tag
            );
            if let Some(ref d) = out_dir {
                save_png(
                    d,
                    &format!("sh2_435_{}_{}_{}.png", spec.name, mode_tag, tag),
                    960,
                    540,
                    &rgba,
                );
            }
        }
        let ratio = if means[0] > 0.01 {
            means[1] / means[0]
        } else {
            1.0
        };
        println!(
            "[SH2-435 {tag} {:5} RATIO   ] Enhanced/Vanilla = {ratio:.3} ({:.2} vs {:.2})",
            spec.name, means[1], means[0]
        );
        if !allow_before && means[0] > 0.5 {
            assert!(
                (0.75..=1.25).contains(&ratio),
                "SH2-435 {}: Enhanced/Vanilla luma ratio {ratio:.3} out of [0.75, 1.25] ({:.2} vs {:.2})",
                spec.name,
                means[1],
                means[0]
            );
        }
    }
}
