//! Standalone Layer 3 & Layer 4 verification and visual proof suite for `SH2-429`.
//!
//! Renders affected playtest scenes from `reports/2026-12-28/` in both strict Vanilla PS2
//! (`OriginalPs2` / `ClassicPs2` / `Ps2Authentic`) and Enhanced/4K
//! (`Ai4kMaster` / `ModernVolumetric` / `NativeEnhanced`) modes:
//! - Notes 1–3 (`cb03`): cam #22, cam #23, and FPS camera fog parity.
//! - Note 8 (`ap92`): Blue Creek 1F wet floor puddles (`pbr_spec` scaled by `primary_bg_scale`).
//! - Note 9 (`cc76`): Stage 14 outdoor 2×2 neighbor preload (`cc76` + `cc77`) on frame 0.
//! - Note 10 (`cc75`): Pier metal grating sub-grating void (1:1 retail, no synthetic abyss quad).
//! - Note 34 (`cc07`): Rosewater Park `deai_o` distant foliage cutout mip filtering.

mod ap92_puddles;
mod cb03_fog;
mod cc_pier_and_foliage;

use std::path::{Path, PathBuf};
use std::sync::Arc;

use glam::{Mat4, Vec3};
use sh2_assets::formats::map::{parse_map, MapFile};
use sh2_assets::formats::texture::decode_texture_bytes;
use sh2_assets::{AssetPathResolver, TextureLoader};
use sh2_core::config::{FogQuality, LightingProfile, WorldTextureQuality};
use sh2_core::fog::{
    evaluate_stage_fog_for_scenario, room_id_from_stage_code, RoomFogContext, RoomFogEvaluation,
};
use sh2_core::lighting::resolve_room_draw_env_and_night_mode;
use sh2_core::scenario::ScenarioKind;
use sh2_renderer::fog::FogUniforms;
use sh2_renderer::light::{ParallelLightParams, SpotlightUniforms};
use sh2_renderer::post::{PostUniforms, POST_FLAG_PS2_LCG_NOISE};
use sh2_renderer::{
    prepare_4k_map_normal_cpu, prepare_map_texture_from_map_tex_with_atlas_mode, GpuMap,
    MapDrawItem, RenderContext,
};

pub(crate) fn proof_out_dir() -> Option<PathBuf> {
    std::env::var("SH2_429_PROOF_DIR")
        .ok()
        .map(PathBuf::from)
        .inspect(|p| {
            let _ = std::fs::create_dir_all(p);
        })
}

pub(crate) fn save_png(dir: &Path, name: &str, width: u32, height: u32, rgba: &[u8]) {
    let img = image::RgbaImage::from_raw(width, height, rgba.to_vec()).expect("valid RGBA image");
    img.save(dir.join(name)).expect("save SH2-429 proof PNG");
}

pub(crate) fn readback_ldr_rgba(ctx: &RenderContext) -> Vec<u8> {
    let (w, h) = (ctx.config.width, ctx.config.height);
    let bpr = (w * 4).div_ceil(256) * 256;
    let buf = ctx.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("SH2-429 Proof Readback"),
        size: u64::from(bpr) * u64::from(h),
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut enc = ctx
        .device
        .create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("SH2-429 Proof Readback Encoder"),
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

pub(crate) fn upload_retail_fog_noise(ctx: &mut RenderContext, data_dir: &Path) {
    let fog_tex_path = data_dir.join("pic/effect/fog.tex");
    if let Ok(bytes) = std::fs::read(&fog_tex_path) {
        if let Ok(tex) = decode_texture_bytes(&bytes, &fog_tex_path) {
            ctx.upload_fog_noise_texture(&tex.rgba, tex.width as u32, tex.height as u32);
        }
    }
}

pub(crate) struct LoadedProofMap {
    pub gpu_map: GpuMap,
    pub texture_bgs: Vec<Arc<wgpu::BindGroup>>,
}

impl LoadedProofMap {
    pub fn as_draw_item(&self) -> MapDrawItem<'_> {
        MapDrawItem::new(&self.gpu_map, Some(self.texture_bgs.as_slice()))
    }
}

pub(crate) fn load_map_for_proof(
    ctx: &RenderContext,
    resolver: &AssetPathResolver,
    rel_path: &str,
    stem: &str,
    quality: WorldTextureQuality,
) -> (MapFile, LoadedProofMap) {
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
    (
        map,
        LoadedProofMap {
            gpu_map,
            texture_bgs: bgs,
        },
    )
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn configure_stage_scene(
    ctx: &RenderContext,
    room_code: &str,
    stage_prefix: &str,
    room_no: u16,
    eye: Vec3,
    target: Vec3,
    fov_deg: f32,
    profile: LightingProfile,
    fog_quality: FogQuality,
    flashlight_on: bool,
) -> (FogUniforms, RoomFogEvaluation) {
    let (draw_env, is_night) = resolve_room_draw_env_and_night_mode(
        stage_prefix,
        room_no,
        room_code,
        false,
        ScenarioKind::LetterFromSilentHeaven,
        profile,
    );
    let draw_env = draw_env.expect("retail DrawEnvData");
    let clear_rgba = draw_env.effective_clear_color_rgba(is_night, false, false);
    ctx.set_room_clear_color(is_night, Some(clear_rgba));

    let view = Mat4::look_at_rh(eye, target, Vec3::NEG_Y);
    let far_clip = draw_env.effective_far_clip_mm(false).max(30_000.0);
    let (proj, inv_proj) = ctx.perspective_projection(fov_deg.to_radians(), 10.0, far_clip);
    ctx.update_camera_with_mode(proj * view, inv_proj, eye, 0.0);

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
    if flashlight_on {
        let fwd = (target - eye).normalize_or(Vec3::Z);
        spot.position = [eye.x, eye.y, eye.z, 1.0];
        spot.direction_inner = [fwd.x, fwd.y, fwd.z, 0.90];
        spot.color_outer = [1.15, 1.15, 1.10, 0.707];
        spot.fill_and_range = [0.05, 8_000.0, 1.0, 0.0];
    }
    ctx.update_spotlight(&spot);

    let fog_eval = evaluate_stage_fog_for_scenario(
        room_code,
        &RoomFogContext {
            room_id: room_id_from_stage_code(room_code),
            james_pos_y_mm: target.y,
            camera_pos_y_mm: eye.y,
            flashlight_on,
            extended_observation_deck_range: false,
            is_night_time_of_day: is_night,
        },
        ScenarioKind::LetterFromSilentHeaven,
        false,
    );
    let fog_u = FogUniforms::from_room_evaluation(&fog_eval, fog_quality, false);
    ctx.update_fog(&fog_u);
    ctx.update_post(&PostUniforms {
        time: 0.5,
        flags: POST_FLAG_PS2_LCG_NOISE,
        ..Default::default()
    });
    (fog_u, fog_eval)
}
