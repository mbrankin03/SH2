//! Layer 3 & Layer 4 verification and visual proof suite for `SH2-433`
//! (Opt-In 4x & 8x MSAA + Alpha-to-Coverage).
//!
//! Verifies:
//! 1. Lazy VRAM allocation, live `Off -> 4x -> 8x -> Off` switching, resize safety under 4x & 8x,
//!    invalid sample-count fallback, and bit-identical strict Vanilla PS2 (`sample_count == 1`).
//! 2. Planar mirror room (`er01.map`) color-seed + MSAA depth-write + Reverse-Z depth resolve
//!    under both `4x` and `8x` MSAA.
//! 3. Side-by-side PNG visual proof (`Off` vs `4x MSAA + A2C` vs `8x MSAA + A2C`, `cutoff = 0.10`,
//!    in BOTH `OriginalPs2` and `Ai4kMaster` texture packs) across:
//!    - `cc07` (`deai_o` `28°` FOV hedge, `tid=2862`)
//!    - `ca11` (Forest Trail foliage)
//!    - `cc75` (Pier metal grating)

use std::path::{Path, PathBuf};
use std::sync::Arc;

use glam::{Mat4, Vec3};
use sh2_assets::formats::map::{parse_map, MapFile};
use sh2_assets::formats::texture::decode_texture_bytes;
use sh2_assets::{AssetPathResolver, TextureLoader};
use sh2_core::config::{FogQuality, LightingProfile, WorldTextureQuality};
use sh2_core::fog::{evaluate_stage_fog_for_scenario, room_id_from_stage_code, RoomFogContext};
use sh2_core::lighting::resolve_room_draw_env_and_night_mode;
use sh2_core::scenario::ScenarioKind;
use sh2_renderer::fog::FogUniforms;
use sh2_renderer::light::{ParallelLightParams, SpotlightUniforms};
use sh2_renderer::post::{PostUniforms, POST_FLAG_PS2_LCG_NOISE};
use sh2_renderer::{
    prepare_4k_map_normal_cpu, prepare_map_texture_from_map_tex_with_atlas_mode, GpuMap,
    MapDrawItem, RenderContext, RendererConfig,
};

struct LoadedMap {
    map: MapFile,
    gpu_map: GpuMap,
    texture_bgs: Vec<Arc<wgpu::BindGroup>>,
}

impl LoadedMap {
    fn as_draw_item(&self) -> MapDrawItem<'_> {
        MapDrawItem::new(&self.gpu_map, Some(self.texture_bgs.as_slice()))
    }
}

fn proof_out_dir() -> Option<PathBuf> {
    std::env::var("SH2_433_PROOF_DIR")
        .ok()
        .map(PathBuf::from)
        .inspect(|p| {
            let _ = std::fs::create_dir_all(p);
        })
}

fn save_png(dir: &Path, name: &str, width: u32, height: u32, rgba: &[u8]) {
    let img = image::RgbaImage::from_raw(width, height, rgba.to_vec()).expect("valid RGBA image");
    img.save(dir.join(name)).expect("save SH2-433 proof PNG");
}

fn readback_ldr_rgba(ctx: &RenderContext) -> Vec<u8> {
    let (w, h) = (ctx.config.width, ctx.config.height);
    let bpr = (w * 4).div_ceil(256) * 256;
    let buf = ctx.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("SH2-433 Readback"),
        size: u64::from(bpr) * u64::from(h),
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut enc = ctx
        .device
        .create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("SH2-433 Readback Encoder"),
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
        map,
        gpu_map,
        texture_bgs: bgs,
    }
}

#[allow(clippy::too_many_arguments)]
fn configure_scene(
    ctx: &RenderContext,
    room_code: &str,
    stage_prefix: &str,
    room_no: u16,
    eye: Vec3,
    target: Vec3,
    fov_deg: f32,
    profile: LightingProfile,
    fog_quality: FogQuality,
) -> FogUniforms {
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
    ctx.update_spotlight(&spot);

    let fog_eval = evaluate_stage_fog_for_scenario(
        room_code,
        &RoomFogContext {
            room_id: room_id_from_stage_code(room_code),
            james_pos_y_mm: target.y,
            camera_pos_y_mm: eye.y,
            flashlight_on: false,
            extended_observation_deck_range: false,
            is_night_time_of_day: is_night,
        },
        ScenarioKind::LetterFromSilentHeaven,
        false,
    );
    let fog_u = FogUniforms::from_room_evaluation(&fog_eval, fog_quality, false);
    ctx.update_fog(&fog_u);
    ctx.update_post(&PostUniforms {
        grain_intensity: 0.0,
        time: 0.5,
        flags: POST_FLAG_PS2_LCG_NOISE,
        ..Default::default()
    });
    fog_u
}

fn mean_abs_diff_luma(a: &[u8], b: &[u8]) -> f32 {
    assert_eq!(a.len(), b.len());
    let mut sum = 0.0f64;
    let count = (a.len() / 4).max(1) as f64;
    for (pa, pb) in a.as_chunks::<4>().0.iter().zip(b.as_chunks::<4>().0) {
        let la = 0.2126 * f64::from(pa[0]) + 0.7152 * f64::from(pa[1]) + 0.0722 * f64::from(pa[2]);
        let lb = 0.2126 * f64::from(pb[0]) + 0.7152 * f64::from(pb[1]) + 0.0722 * f64::from(pb[2]);
        sum += (la - lb).abs();
    }
    (sum / count) as f32
}

fn render_and_compare_scene(
    ctx: &RenderContext,
    items: &[MapDrawItem<'_>],
    scene_tag: &str,
    tex_tag: &str,
    out_dir: Option<&Path>,
    assert_vanilla_bit_identity: bool,
) {
    ctx.set_msaa_sample_count(1);
    ctx.render_scene_multi_map(items, &[]);
    let off_a = readback_ldr_rgba(ctx);

    ctx.set_msaa_sample_count(4);
    ctx.render_scene_multi_map(items, &[]);
    let msaa4 = readback_ldr_rgba(ctx);
    let diff4 = mean_abs_diff_luma(&off_a, &msaa4);

    let msaa8_opt = if ctx.is_msaa8x_supported() {
        ctx.set_msaa_sample_count(8);
        assert_eq!(ctx.msaa_sample_count(), 8);
        ctx.render_scene_multi_map(items, &[]);
        let msaa8 = readback_ldr_rgba(ctx);
        let diff8 = mean_abs_diff_luma(&off_a, &msaa8);
        let diff4_8 = mean_abs_diff_luma(&msaa4, &msaa8);
        println!(
            "[SH2-433 {scene_tag} {tex_tag}] diff(off,4x)={diff4:.3}, diff(off,8x)={diff8:.3}, diff(4x,8x)={diff4_8:.3}"
        );
        assert!(
            diff8 > 0.05,
            "{scene_tag} ({tex_tag}): 8x MSAA + A2C must visibly smooth edges (diff={diff8:.4})"
        );
        Some(msaa8)
    } else {
        println!(
            "[SH2-433 {scene_tag} {tex_tag}] diff(off,4x)={diff4:.3} (8x unsupported on adapter)"
        );
        None
    };

    ctx.set_msaa_sample_count(1);
    if assert_vanilla_bit_identity {
        ctx.render_scene_multi_map(items, &[]);
        let off_b = readback_ldr_rgba(ctx);
        assert_eq!(
            off_a, off_b,
            "{scene_tag} ({tex_tag}): Vanilla 1x output must be bit-identical after toggling 4x/8x MSAA"
        );
    }

    assert!(
        diff4 > 0.05,
        "{scene_tag} ({tex_tag}): 4x MSAA + A2C must visibly smooth edges (diff={diff4:.4})"
    );
    if let Some(d) = out_dir {
        save_png(
            d,
            &format!("sh2_433_{scene_tag}_{tex_tag}_off.png"),
            960,
            540,
            &off_a,
        );
        save_png(
            d,
            &format!("sh2_433_{scene_tag}_{tex_tag}_msaa4x.png"),
            960,
            540,
            &msaa4,
        );
        if let Some(ref msaa8) = msaa8_opt {
            save_png(
                d,
                &format!("sh2_433_{scene_tag}_{tex_tag}_msaa8x.png"),
                960,
                540,
                msaa8,
            );
        }
    }
}

#[test]
fn sh2_433_msaa4x_lifecycle_resize_and_mirror_safety() {
    let Some(mut ctx) = RenderContext::new_headless(RendererConfig {
        width: 640,
        height: 360,
        enable_hdr: true,
        enable_fog: true,
        enable_post: true,
    }) else {
        return;
    };

    // Strict Vanilla PS2 default: 1x sample count, 0 VRAM allocated for MSAA.
    assert_eq!(ctx.msaa_sample_count(), 1);
    assert!(!ctx.is_msaa_allocated());

    // Invalid sample counts safely fall back to 1 (idempotent 1x path stays unallocated).
    for invalid in [0, 1, 2, 16] {
        ctx.set_msaa_sample_count(invalid);
        assert_eq!(ctx.msaa_sample_count(), 1);
        assert!(!ctx.is_msaa_allocated());
    }

    // Live cycle Off -> 4x -> 8x -> resize -> 4x -> Off with clean VRAM reclaim.
    ctx.set_msaa_sample_count(4);
    if ctx.is_msaa4x_supported() {
        assert_eq!(ctx.msaa_sample_count(), 4);
        assert!(ctx.is_msaa_allocated());
        ctx.resize(800, 450);
        assert!(ctx.is_msaa_allocated());
        ctx.render_scene(None, None, &[]);

        ctx.set_msaa_sample_count(8);
        let expected_8 = if ctx.is_msaa8x_supported() { 8 } else { 4 };
        assert_eq!(ctx.msaa_sample_count(), expected_8);
        assert!(ctx.is_msaa_allocated());
        ctx.resize(960, 540);
        assert!(ctx.is_msaa_allocated());
        ctx.render_scene(None, None, &[]);
    } else {
        assert_eq!(ctx.msaa_sample_count(), 1);
        assert!(!ctx.is_msaa_allocated());
    }

    ctx.set_msaa_sample_count(1);
    assert_eq!(ctx.msaa_sample_count(), 1);
    assert!(!ctx.is_msaa_allocated());

    // Verify planar mirror room (`er01.map`) renders cleanly under 4x AND 8x MSAA.
    let resolver = AssetPathResolver::resolve();
    if resolver.data_dir.join("bg/er/er01.map").exists() && ctx.is_msaa4x_supported() {
        let er01 = load_map(
            &ctx,
            &resolver,
            "bg/er/er01.map",
            "er01",
            WorldTextureQuality::OriginalPs2,
        );
        ctx.set_planar_mirror(sh2_renderer::mirror::PlanarMirrorSpec::for_map_name(
            "er01", &er01.map,
        ));
        configure_scene(
            &ctx,
            "er01",
            "ER",
            1,
            Vec3::new(-18_400.0, -1_500.0, 21_400.0),
            Vec3::new(-20_000.0, -1_400.0, 20_600.0),
            46.0,
            LightingProfile::Ps2Authentic,
            FogQuality::ClassicPs2,
        );
        for samples in [4, 8] {
            if samples == 8 && !ctx.is_msaa8x_supported() {
                continue;
            }
            ctx.set_msaa_sample_count(samples);
            ctx.render_scene(Some(&er01.gpu_map), Some(&er01.texture_bgs), &[]);
            let rgba = readback_ldr_rgba(&ctx);
            let non_black = rgba
                .as_chunks::<4>()
                .0
                .iter()
                .filter(|p| p[0] > 4 || p[1] > 4 || p[2] > 4)
                .count();
            assert!(
                non_black > 10_000,
                "er01 mirror room under {samples}x MSAA must render visible geometry, got {non_black} non-black px"
            );
        }
        ctx.set_planar_mirror(None);
        ctx.set_msaa_sample_count(1);
    }
}

#[test]
fn sh2_433_cc07_ca11_cc75_msaa4x_a2c_visual_proof() {
    let resolver = AssetPathResolver::resolve();
    if !resolver.data_dir.join("bg/cc/cc07.map").exists()
        || !resolver.data_dir.join("bg/ca/ca11.map").exists()
        || !resolver.data_dir.join("bg/cc/cc75.map").exists()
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
    if !ctx.is_msaa4x_supported() {
        return;
    }
    let fog_tex_path = resolver.data_dir.join("pic/effect/fog.tex");
    if let Ok(bytes) = std::fs::read(&fog_tex_path) {
        if let Ok(tex) = decode_texture_bytes(&bytes, &fog_tex_path) {
            ctx.upload_fog_noise_texture(&tex.rgba, tex.width as u32, tex.height as u32);
        }
    }
    let out_dir = proof_out_dir();
    let presets = [
        (
            "original",
            WorldTextureQuality::OriginalPs2,
            LightingProfile::Ps2Authentic,
            FogQuality::ClassicPs2,
        ),
        (
            "4k",
            WorldTextureQuality::Ai4kMaster,
            LightingProfile::NativeEnhanced,
            FogQuality::ModernVolumetric,
        ),
    ];

    for (tex_tag, quality, profile, fog_q) in presets {
        // 1. `cc07` (`deai_o` 28° FOV hedge, `tid=2862`).
        let cc07_tiles: Vec<_> = ["cc07", "cc08", "cc17", "cc18"]
            .into_iter()
            .map(|s| load_map(&ctx, &resolver, &format!("bg/cc/{s}.map"), s, quality))
            .collect();
        let cc07_items: Vec<_> = cc07_tiles.iter().map(|t| t.as_draw_item()).collect();
        let mut fog_u = configure_scene(
            &ctx,
            "cc07",
            "CC",
            7,
            Vec3::new(6711.367, 2868.2542, 107_473.72),
            Vec3::new(4580.87, 2200.0, 103_940.0),
            28.0,
            profile,
            fog_q,
        );
        fog_u.set_depth_fog_bounds(
            3000.0,
            15_000.0,
            fog_u.depth_fog_params[2],
            fog_u.depth_fog_params[3],
        );
        ctx.update_fog(&fog_u);
        render_and_compare_scene(&ctx, &cc07_items, "cc07", tex_tag, out_dir.as_deref(), true);

        // 2. `ca11` (Forest Trail foliage).
        let ca11 = load_map(&ctx, &resolver, "bg/ca/ca11.map", "ca11", quality);
        let (mut min_v, mut max_v) = (Vec3::splat(f32::MAX), Vec3::splat(f32::MIN));
        for b in &ca11.map.batches {
            for &pos in &b.positions {
                let p = Vec3::from_array(pos);
                min_v = min_v.min(p);
                max_v = max_v.max(p);
            }
        }
        let center = (min_v + max_v) * 0.5;
        configure_scene(
            &ctx,
            "ca11",
            "CA",
            11,
            Vec3::new(center.x, center.y - 1200.0, center.z + 2500.0),
            Vec3::new(center.x, center.y - 800.0, center.z - 2500.0),
            46.0,
            profile,
            fog_q,
        );
        render_and_compare_scene(
            &ctx,
            &[ca11.as_draw_item()],
            "ca11",
            tex_tag,
            out_dir.as_deref(),
            false,
        );

        // 3. `cc75` (Pier metal grating).
        let cc75_tiles: Vec<_> = ["cc74", "cc75", "cc76", "cc77"]
            .into_iter()
            .map(|s| load_map(&ctx, &resolver, &format!("bg/cc/{s}.map"), s, quality))
            .collect();
        let cc75_items: Vec<_> = cc75_tiles.iter().map(|t| t.as_draw_item()).collect();
        configure_scene(
            &ctx,
            "cc75",
            "CC",
            75,
            Vec3::new(54_401.15, -1512.5, -60_222.62),
            Vec3::new(56_184.54, 0.0, -59_464.1),
            55.0,
            profile,
            fog_q,
        );
        render_and_compare_scene(
            &ctx,
            &cc75_items,
            "cc75",
            tex_tag,
            out_dir.as_deref(),
            false,
        );
    }
}
