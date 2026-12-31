//! Layer 3 & Layer 4 verification and visual proof suite for `SH2-432` (Note 8 `ap92` puddles).
//!
//! Audits both:
//! 1. Static `ap92.map` floor puddle geometry/textures (`OriginalPs2` vs `Ai4kMaster` + `NativeEnhanced`)
//! 2. Animated walking splashes (`HH_Class_Water_Pool_00` `0x00282ec0..0x00283660` / `sh2pc.exe`
//!    class `0x2c` `0x004d0a60..0x004d0e20` and `HH_Class_Water_20` `0x00266400..0x00266b20` /
//!    `sh2pc.exe` class `0x13` `0x004d5de0..0x004d6965`, class table base `0x00890bb0`).

use std::path::{Path, PathBuf};
use std::sync::Arc;

use glam::{Mat4, Vec3};
use sh2_assets::formats::map::{parse_map, MapFile};
use sh2_assets::formats::texture::decode_texture_bytes;
use sh2_assets::{AssetPathResolver, TextureLoader};
use sh2_core::config::{FogQuality, LightingProfile, WorldTextureQuality};
use sh2_core::effects::{
    FxRng, WaterPoolSystem, WaterSplashSystem, WATER_FOOTSTEP_SPLASH_VEL_MM_S,
};
use sh2_core::fog::{evaluate_stage_fog_for_scenario, room_id_from_stage_code, RoomFogContext};
use sh2_core::lighting::{resolve_room_draw_env_and_night_mode, DustSpotlightParams};
use sh2_core::scenario::ScenarioKind;
use sh2_renderer::effects::{
    append_water_pool_quads, append_water_splash_quads, FxTextureSlot, WATER_POOL_FX_ATLAS_PATH,
    WATER_SPLASH_FX_ATLAS_PATH,
};
use sh2_renderer::fog::FogUniforms;
use sh2_renderer::light::{ParallelLightParams, SpotlightUniforms};
use sh2_renderer::post::{PostUniforms, POST_FLAG_PS2_LCG_NOISE};
use sh2_renderer::{
    prepare_4k_map_normal_cpu, prepare_map_texture_from_map_tex_with_atlas_mode, GpuMap,
    MapDrawItem, RenderContext, RendererConfig,
};

fn proof_out_dir() -> Option<PathBuf> {
    std::env::var("SH2_432_PROOF_DIR")
        .ok()
        .map(PathBuf::from)
        .inspect(|p| {
            let _ = std::fs::create_dir_all(p);
        })
}

fn save_png(dir: &Path, name: &str, width: u32, height: u32, rgba: &[u8]) {
    let img = image::RgbaImage::from_raw(width, height, rgba.to_vec()).expect("valid RGBA image");
    img.save(dir.join(name)).expect("save SH2-432 proof PNG");
}

fn readback_ldr_rgba(ctx: &RenderContext) -> Vec<u8> {
    let (w, h) = (ctx.config.width, ctx.config.height);
    let bpr = (w * 4).div_ceil(256) * 256;
    let buf = ctx.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("SH2-432 Proof Readback"),
        size: u64::from(bpr) * u64::from(h),
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut enc = ctx
        .device
        .create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("SH2-432 Proof Readback Encoder"),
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

struct LoadedMap {
    gpu_map: GpuMap,
    texture_bgs: Vec<Arc<wgpu::BindGroup>>,
}

impl LoadedMap {
    fn as_draw_item(&self) -> MapDrawItem<'_> {
        MapDrawItem::new(&self.gpu_map, Some(self.texture_bgs.as_slice()))
    }
}

fn load_ap92(
    ctx: &RenderContext,
    resolver: &AssetPathResolver,
    quality: WorldTextureQuality,
) -> (MapFile, LoadedMap) {
    let loader = TextureLoader::new(&resolver.data_dir, resolver.sh2e_dir.as_deref());
    let prefer_sh2ee = quality != WorldTextureQuality::OriginalPs2;
    let apply_4k = quality.uses_4k_albedo();
    let map = loader
        .load_map_for_enhancement_with_fixes(
            "bg/ap/ap92.map",
            "ap92",
            prefer_sh2ee,
            apply_4k,
            prefer_sh2ee,
        )
        .unwrap_or_else(|_| {
            let bytes =
                std::fs::read(resolver.data_dir.join("bg/ap/ap92.map")).expect("read ap92.map");
            parse_map(&bytes, "bg/ap/ap92.map").expect("parse ap92.map")
        });
    let gpu_map = GpuMap::from_map(&ctx.device, &map);
    let supports_bc = ctx.supports_bc_compression();
    let use_pbr = quality.uses_pbr_normals();
    let mut bgs = Vec::with_capacity(map.materials.len());
    for mat in &map.materials {
        let tid = u32::from(mat.texture_id);
        let (wu, wv) = map.texture_uv_wrap_axes(tid);
        let is_packed = !wu && !wv;
        if let Some(tex) = map.textures.get(&tid).cloned() {
            if let Some(diffuse) =
                prepare_map_texture_from_map_tex_with_atlas_mode(tex, supports_bc, is_packed)
            {
                let normal = if use_pbr {
                    prepare_4k_map_normal_cpu(&loader, tid, false, supports_bc, is_packed)
                } else {
                    None
                };
                bgs.push(ctx.upload_prepared_texture_bind_group_with_normal(
                    &diffuse,
                    normal.as_ref(),
                    wu,
                    wv,
                    Some(&format!("ap92_tid_{tid}")),
                ));
                continue;
            }
        }
        bgs.push(ctx.create_texture_bind_group(1, 1, &[128, 128, 128, 255], Some("fallback")));
    }
    (
        map,
        LoadedMap {
            gpu_map,
            texture_bgs: bgs,
        },
    )
}

fn upload_water_fx_sheets(ctx: &mut RenderContext, resolver: &AssetPathResolver, apply_4k: bool) {
    let loader = TextureLoader::new(&resolver.data_dir, resolver.sh2e_dir.as_deref());
    for (slot, rel) in [
        (FxTextureSlot::Water, WATER_POOL_FX_ATLAS_PATH),
        (FxTextureSlot::Splash, WATER_SPLASH_FX_ATLAS_PATH),
    ] {
        let tex = loader
            .load_texture_for_quality(rel, apply_4k, apply_4k)
            .or_else(|_| {
                let p = resolver.data_dir.join(rel);
                let b = std::fs::read(&p)?;
                decode_texture_bytes(&b, &p)
            })
            .expect("decode water FX sheet");
        let px_n = (tex.width * tex.height).max(1) as f64;
        let mut r_sum = 0u64;
        let mut a_sum = 0u64;
        let mut a_max = 0u8;
        for px in tex.rgba.as_chunks::<4>().0 {
            r_sum += u64::from(px[0]);
            a_sum += u64::from(px[3]);
            a_max = a_max.max(px[3]);
        }
        println!(
            "[SH2-432 fx sheet] {rel} (4k={apply_4k}): {}x{} mean_r={:.1} mean_a={:.1} max_a={a_max}",
            tex.width,
            tex.height,
            r_sum as f64 / px_n,
            a_sum as f64 / px_n
        );
        ctx.upload_billboard_fx_texture(slot, &tex.rgba, tex.width as u32, tex.height as u32);
    }
}

fn configure_ap92(
    ctx: &RenderContext,
    eye: Vec3,
    target: Vec3,
    profile: LightingProfile,
    fog_q: FogQuality,
    flashlight_on: bool,
) -> DustSpotlightParams {
    let (draw_env, is_night) = resolve_room_draw_env_and_night_mode(
        "AP",
        92,
        "ap92",
        false,
        ScenarioKind::LetterFromSilentHeaven,
        profile,
    );
    let draw_env = draw_env.expect("AP 92 DrawEnvData");
    let clear_rgba = draw_env.effective_clear_color_rgba(is_night, false, false);
    ctx.set_room_clear_color(is_night, Some(clear_rgba));

    let view = Mat4::look_at_rh(eye, target, Vec3::NEG_Y);
    let far_clip = draw_env.effective_far_clip_mm(false).max(15_000.0);
    let (proj, inv_proj) = ctx.perspective_projection(45.0_f32.to_radians(), 100.0, far_clip);
    ctx.update_camera(proj * view, inv_proj, eye);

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
    let fwd = (target - eye).normalize_or(Vec3::NEG_Z);
    if flashlight_on {
        spot.position = [eye.x, eye.y, eye.z, 1.0];
        spot.direction_inner = [fwd.x, fwd.y, fwd.z, 0.90];
        spot.color_outer = [1.15, 1.15, 1.10, 0.707];
        spot.fill_and_range = [0.05, 8_000.0, 1.0, 0.0];
    }
    ctx.update_spotlight(&spot);

    let fog_eval = evaluate_stage_fog_for_scenario(
        "ap92",
        &RoomFogContext {
            room_id: room_id_from_stage_code("ap92"),
            james_pos_y_mm: target.y,
            camera_pos_y_mm: eye.y,
            flashlight_on,
            extended_observation_deck_range: false,
            is_night_time_of_day: is_night,
        },
        ScenarioKind::LetterFromSilentHeaven,
        false,
    );
    ctx.update_fog(&FogUniforms::from_room_evaluation(&fog_eval, fog_q, false));
    ctx.update_fog_particles(&[]);
    ctx.update_post(&PostUniforms {
        time: 0.12,
        flags: POST_FLAG_PS2_LCG_NOISE,
        ..Default::default()
    });
    DustSpotlightParams {
        enabled: flashlight_on,
        position_mm: eye,
        direction: fwd,
        outer_cos: 0.707,
        range_mm: 8_000.0,
    }
}

fn luma_stats(rgba: &[u8]) -> (f32, f32) {
    let mut sum = 0.0f32;
    let mut max = 0.0f32;
    let n = (rgba.len() / 4).max(1) as f32;
    for px in rgba.as_chunks::<4>().0 {
        let l = 0.299 * f32::from(px[0]) + 0.587 * f32::from(px[1]) + 0.114 * f32::from(px[2]);
        sum += l;
        max = max.max(l);
    }
    (sum / n, max)
}

#[test]
fn sh2_432_ap92_puddles_and_splashes_audit() {
    let resolver = AssetPathResolver::resolve();
    if !resolver.data_dir.join("bg/ap/ap92.map").exists() {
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

    let (map_ps2, ap92_ps2) = load_ap92(&ctx, &resolver, WorldTextureQuality::OriginalPs2);
    let (map_4k, ap92_4k) = load_ap92(&ctx, &resolver, WorldTextureQuality::Ai4kMaster);

    // 1. Inspect `ap92.map` floor meshes & transparent overlay batches near Note 8 coordinates.
    let note8_pos = Vec3::new(100_243.26, -10.0, -58_899.31);
    for (idx, batch) in map_ps2.batches.iter().enumerate() {
        let [x0, y0, z0] = batch.bounds_min;
        let [x1, y1, z1] = batch.bounds_max;
        if x1 >= note8_pos.x - 2500.0
            && x0 <= note8_pos.x + 2500.0
            && z1 >= note8_pos.z - 2500.0
            && z0 <= note8_pos.z + 2500.0
            && y0 <= 200.0
            && y1 >= -200.0
        {
            let mat = &map_ps2.materials[batch.material_index];
            println!(
                "[SH2-432 ap92 floor batch #{idx}] group={:?} y=[{y0:.1}..{y1:.1}] \
                 tid={} mode={:#x} overlay={} spec={:.2} color={:?}",
                batch.group, mat.texture_id, mat.mode, mat.overlay, mat.specularity, mat.color
            );
        }
    }

    // 2. Render standing still & mid-walk splash in Vanilla and Enhanced.
    let eye = Vec3::new(100_231.17, -1147.5, -57_870.37);
    let target = Vec3::new(100_243.26, -200.0, -58_899.31);
    let prefix = std::env::var("SH2_432_TAG").unwrap_or_else(|_| "after".to_string());
    let out_dir = proof_out_dir();

    for (tag, profile, fog_q, apply_4k, map) in [
        (
            "vanilla",
            LightingProfile::Ps2Authentic,
            FogQuality::ClassicPs2,
            false,
            &ap92_ps2,
        ),
        (
            "enhanced",
            LightingProfile::NativeEnhanced,
            FogQuality::ModernVolumetric,
            true,
            &ap92_4k,
        ),
    ] {
        upload_water_fx_sheets(&mut ctx, &resolver, apply_4k);
        let spot = configure_ap92(&ctx, eye, target, profile, fog_q, true);

        // Standing still (no ripples/splashes)
        ctx.update_billboard_fx_batches(&[], &[]);
        ctx.render_scene_multi_map(&[map.as_draw_item()], &[]);
        let rgba_stand = readback_ldr_rgba(&ctx);
        let (m, mx) = luma_stats(&rgba_stand);
        println!("[SH2-432 {prefix}_{tag}_standing] mean={m:.2} max={mx:.2}");
        if let Some(ref d) = out_dir {
            save_png(
                d,
                &format!("sh2_432_{prefix}_{tag}_standing.png"),
                ctx.config.width,
                ctx.config.height,
                &rgba_stand,
            );
        }

        // Mid-walk footstep splash (`t = 0.08 s`)
        let mut rng = FxRng::new(16);
        let mut pools = WaterPoolSystem::default();
        let mut splashes = WaterSplashSystem::default();
        let splash_origin = note8_pos + Vec3::new(0.0, -50.0, 0.0);
        for _ in 0..4 {
            pools.spawn_ripple(note8_pos, &mut rng);
        }
        splashes.spawn_footstep_splash(
            splash_origin,
            Vec3::from_array(WATER_FOOTSTEP_SPLASH_VEL_MM_S),
            &mut rng,
        );
        pools.step(0.08);
        splashes.step(0.08);
        let (mut pq, mut sq) = (Vec::new(), Vec::new());
        append_water_pool_quads(&pools, &spot, &mut pq);
        append_water_splash_quads(&splashes, &spot, &mut sq);
        ctx.update_billboard_fx_batches(
            &[(FxTextureSlot::Splash, &sq)],
            &[(FxTextureSlot::Water, &pq)],
        );
        ctx.render_scene_multi_map(&[map.as_draw_item()], &[]);
        let rgba_walk = readback_ldr_rgba(&ctx);
        let (mw, mxw) = luma_stats(&rgba_walk);
        println!("[SH2-432 {prefix}_{tag}_splash] mean={mw:.2} max={mxw:.2}");
        if let Some(ref d) = out_dir {
            save_png(
                d,
                &format!("sh2_432_{prefix}_{tag}_splash.png"),
                ctx.config.width,
                ctx.config.height,
                &rgba_walk,
            );
        }
        assert!(
            mw > m,
            "ap92 {tag} walking splash must still render visibly above standing baseline ({mw:.3} > {m:.3})"
        );
        // Retail PC `sh2pc.exe` class `0x13` `Water_20` (`SH2-454`: 10 droplets,
        // `alpha_start = [102, 162, 192]`, `add_a_86 = 20.0`) produces crisp white droplet beads
        // in `sprash.tbn2` peaking around `143/255` without saturating/blowing out the floor.
        assert!(
            mxw <= 200.0 && mw <= m + 2.0,
            "ap92 {tag} walking splash must not blow out the floor (mean {mw:.2} vs {m:.2}, max {mxw:.2} vs {mx:.2})"
        );
    }
    let _ = map_4k;
}
