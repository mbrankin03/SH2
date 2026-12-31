//! Layer 4 headless GPU visual & 30 fps motion proof for `SH2-454` (`Water_20` retail PC parity).
//!
//! Compares prototype `SLUS_202.28` `Water_20` (`6` droplets, `102 -> 10`, `0.1 -> 3.5`,
//! `[[0,0,0],[0.05,0.5,0.9],[0.40,0.5,0.1]]`, `add_a_86 = 12.0`) against retail PC `sh2pc.exe`
//! Effect2 class `0x13` (`0x00890ce0` -> `0x004d5de0..0x004d6965`, `10` droplets from class `0x12`
//! `0x004e8df9`, `[102,162,192] -> [0,5,10]`, `0.1 -> [1.4,2.5,2.8]`, 3-segment `_motion_info`
//! `0x00893e94..0x00893ec0`, `add_a_86 = 20.0` ON / `14.0` OFF) in Blue Creek Apartments `ap92`.
//!
//! Set `SH2_454_PROOF_DIR=<dir>` to dump keyframe PNGs and 45 30-fps animation frames.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use glam::{Mat4, Vec3};
use sh2_assets::formats::anm::{
    compute_bind_locals, compute_skin_matrices_with_inv, evaluate_pose, parse_anm, AnimationFile,
};
use sh2_assets::formats::map::parse_map;
use sh2_assets::formats::mdls::{parse_mdl, ModelFile};
use sh2_assets::formats::texture::decode_texture_bytes;
use sh2_assets::{AssetPathResolver, TextureLoader};
use sh2_core::animation::JamesBasicClips;
use sh2_core::config::{FogQuality, LightingProfile};
use sh2_core::effects::{
    FxRng, WaterPoolSystem, WaterSplashDroplet, WaterSplashSystem, WATER_FOOTSTEP_SPLASH_VEL_MM_S,
    WATER_POOL_FOOTSTEP_COUNT,
};
use sh2_core::fog::{evaluate_stage_fog_for_scenario, room_id_from_stage_code, RoomFogContext};
use sh2_core::lighting::{
    resolve_room_draw_env_and_night_mode, spotlight_color_ratio, DustSpotlightParams,
};
use sh2_core::scenario::ScenarioKind;
use sh2_renderer::effects::{
    append_water_pool_quads, append_water_splash_quads, FxTextureSlot, GpuFxQuad,
    WATER_20_BASE_RGB, WATER_20_HALF_SIZE_MM, WATER_POOL_FX_ATLAS_PATH, WATER_SPLASH_FX_ATLAS_PATH,
};
use sh2_renderer::fog::FogUniforms;
use sh2_renderer::light::{ParallelLightParams, SpotlightUniforms};
use sh2_renderer::post::{PostUniforms, POST_FLAG_PS2_LCG_NOISE};
use sh2_renderer::{
    prepare_map_texture_from_map_tex_with_atlas_mode, GpuMap, GpuSkeletalMesh, MapDrawItem,
    RenderContext, RendererConfig, SkeletalDrawItem,
};

fn proof_out_dir() -> Option<PathBuf> {
    std::env::var("SH2_454_PROOF_DIR")
        .ok()
        .map(PathBuf::from)
        .inspect(|p| {
            let _ = std::fs::create_dir_all(p);
        })
}

fn save_png(dir: &Path, name: &str, w: u32, h: u32, rgba: &[u8]) {
    image::RgbaImage::from_raw(w, h, rgba.to_vec())
        .expect("valid RGBA buffer")
        .save(dir.join(name))
        .expect("save SH2-454 proof PNG");
}

fn readback_ldr_rgba(ctx: &RenderContext) -> Vec<u8> {
    let (w, h) = (ctx.config.width, ctx.config.height);
    let bpr = (w * 4).div_ceil(256) * 256;
    let buf = ctx.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("SH2-454 Proof Readback"),
        size: u64::from(bpr) * u64::from(h),
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut enc = ctx
        .device
        .create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("SH2-454 Proof Readback Encoder"),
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
        let s = y * bpr as usize;
        out.extend_from_slice(&data[s..s + (w * 4) as usize]);
    }
    drop(data);
    buf.unmap();
    out
}

fn load_ap92(
    ctx: &RenderContext,
    resolver: &AssetPathResolver,
) -> (GpuMap, Vec<Arc<wgpu::BindGroup>>) {
    let loader = TextureLoader::new(&resolver.data_dir, resolver.sh2e_dir.as_deref());
    let map = loader
        .load_map_for_enhancement_with_fixes("bg/ap/ap92.map", "ap92", false, false, false)
        .unwrap_or_else(|_| {
            let bytes =
                std::fs::read(resolver.data_dir.join("bg/ap/ap92.map")).expect("read ap92.map");
            parse_map(&bytes, "bg/ap/ap92.map").expect("parse ap92.map")
        });
    let gpu = GpuMap::from_map(&ctx.device, &map);
    let supports_bc = ctx.supports_bc_compression();
    let mut bgs = Vec::with_capacity(map.materials.len());
    for mat in &map.materials {
        let tid = u32::from(mat.texture_id);
        let (wu, wv) = map.texture_uv_wrap_axes(tid);
        if let Some(tex) = map.textures.get(&tid).cloned() {
            if let Some(d) =
                prepare_map_texture_from_map_tex_with_atlas_mode(tex, supports_bc, !wu && !wv)
            {
                bgs.push(ctx.upload_prepared_texture_bind_group_with_normal(
                    &d,
                    None,
                    wu,
                    wv,
                    Some(&format!("ap92_tid_{tid}")),
                ));
                continue;
            }
        }
        bgs.push(ctx.create_texture_bind_group(1, 1, &[128, 128, 128, 255], Some("fb")));
    }
    (gpu, bgs)
}

fn load_james(
    ctx: &RenderContext,
    data_dir: &Path,
) -> (
    GpuSkeletalMesh,
    Vec<Arc<wgpu::BindGroup>>,
    ModelFile,
    AnimationFile,
) {
    let mdl_bytes = std::fs::read(data_dir.join("chr/jms/hhh_jms.mdl")).expect("read hhh_jms.mdl");
    let anm_bytes =
        std::fs::read(data_dir.join("chr/jms/jms_basic1.anm")).expect("read jms_basic1.anm");
    let mut model = parse_mdl(&mdl_bytes).expect("parse hhh_jms.mdl");
    let anm = parse_anm(&anm_bytes, model.bone_count, &model.parents).expect("parse jms_basic1");
    let mut tids: Vec<u32> = model.textures.keys().copied().collect();
    tids.sort_unstable();
    let mut map = HashMap::new();
    let mut bgs = Vec::new();
    for tid in tids {
        let tex = &model.textures[&tid];
        if let Ok(rgba) = tex.to_rgba() {
            let slot = bgs.len() as u16;
            bgs.push(ctx.create_texture_bind_group(
                tex.width as u32,
                tex.height as u32,
                &rgba,
                Some("james_tex"),
            ));
            map.insert(tid, slot);
        }
    }
    for pr in &mut model.primitives {
        if let Some(&slot) = map.get(&u32::from(pr.texture_index)) {
            pr.texture_index = slot;
        }
    }
    (ctx.compile_skeletal_mesh(&model), bgs, model, anm)
}

fn upload_water_sheets(ctx: &mut RenderContext, data_dir: &Path, out_dir: Option<&Path>) {
    for (slot, rel) in [
        (FxTextureSlot::Water, WATER_POOL_FX_ATLAS_PATH),
        (FxTextureSlot::Splash, WATER_SPLASH_FX_ATLAS_PATH),
    ] {
        let p = data_dir.join(rel);
        let bytes = std::fs::read(&p).expect("read water sheet");
        let tex = decode_texture_bytes(&bytes, &p).expect("decode water sheet");
        if slot == FxTextureSlot::Splash {
            if let Some(d) = out_dir {
                save_png(
                    d,
                    "sprash_decoded.png",
                    tex.width as u32,
                    tex.height as u32,
                    &tex.rgba,
                );
            }
        }
        ctx.upload_billboard_fx_texture(slot, &tex.rgba, tex.width as u32, tex.height as u32);
    }
}

fn configure_ap92(
    ctx: &RenderContext,
    eye: Vec3,
    target: Vec3,
    flashlight_on: bool,
    time_s: f32,
) -> DustSpotlightParams {
    let (draw_env, is_night) = resolve_room_draw_env_and_night_mode(
        "AP",
        92,
        "ap92",
        false,
        ScenarioKind::LetterFromSilentHeaven,
        LightingProfile::Ps2Authentic,
    );
    let draw_env = draw_env.expect("AP 92 DrawEnvData");
    let clear = draw_env.effective_clear_color_rgba(is_night, false, false);
    ctx.set_room_clear_color(is_night, Some(clear));

    let view = Mat4::look_at_rh(eye, target, Vec3::NEG_Y);
    let (proj, inv_proj) = ctx.perspective_projection(
        45.0_f32.to_radians(),
        100.0,
        draw_env.effective_far_clip_mm(false).max(15_000.0),
    );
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
    spot.set_draw_env_constants(&draw_env, 0.0, 0.0, is_night, LightingProfile::Ps2Authentic);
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
    ctx.update_fog(&FogUniforms::from_room_evaluation(
        &fog_eval,
        FogQuality::ClassicPs2,
        false,
    ));
    ctx.update_fog_particles(&[]);
    ctx.update_post(&PostUniforms {
        time: time_s,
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

/// Evaluates the **pre-SH2-454** prototype `SLUS_202.28` `Water_20` curve for before/after proof.
fn proto_slus_droplet_to_quad(d: &WaterSplashDroplet, spot: &DustSpotlightParams) -> GpuFxQuad {
    let (scale_t, alpha_t) = if d.age <= 0.05 {
        let f = (d.age / 0.05).clamp(0.0, 1.0);
        (f * 0.5, f * 0.9)
    } else {
        let f = ((d.age - 0.05) / 0.40).clamp(0.0, 1.0);
        (0.5 + f * 0.5, 0.9 + f * 0.1)
    };
    let half = WATER_20_HALF_SIZE_MM * (0.1 * (1.0 - scale_t) + 3.5 * scale_t);
    let interp_a = 102.0 * (1.0 - alpha_t) + 10.0 * alpha_t;
    let r = if spot.enabled {
        spotlight_color_ratio(spot, d.pos).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let alpha_u8 = (interp_a * r + 12.0).clamp(0.0, 255.0);
    GpuFxQuad {
        pos_mode: [d.pos.x, d.pos.y, d.pos.z, 0.0],
        basis_x: [half, half, 0.0, 0.0],
        basis_y: [0.0; 4],
        uv_rect: [0.0, 0.0, 1.0, 1.0],
        color_alpha: [
            WATER_20_BASE_RGB[0] / 255.0,
            WATER_20_BASE_RGB[1] / 255.0,
            WATER_20_BASE_RGB[2] / 255.0,
            (alpha_u8 / 255.0).clamp(0.0, 1.0),
        ],
    }
}

fn mean_luma(rgba: &[u8]) -> f32 {
    let n = (rgba.len() / 4).max(1) as f32;
    rgba.as_chunks::<4>()
        .0
        .iter()
        .map(|p| 0.299 * f32::from(p[0]) + 0.587 * f32::from(p[1]) + 0.114 * f32::from(p[2]))
        .sum::<f32>()
        / n
}

fn james_skin_at(
    model: &ModelFile,
    anm: &AnimationFile,
    bind_locals: &[[[f32; 4]; 4]],
    pos: Vec3,
    yaw_rad: f32,
    frame_idx: usize,
) -> Vec<[[f32; 4]; 4]> {
    let pose = evaluate_pose(&model.parents, bind_locals, &anm.frames[frame_idx]);
    let mut skin = compute_skin_matrices_with_inv(&pose, &model.inv_initial_matrices);
    let world = Mat4::from_translation(pos) * Mat4::from_rotation_y(yaw_rad);
    for m in &mut skin {
        let local = Mat4::from_cols_array_2d(m).transpose();
        *m = (world * local).transpose().to_cols_array_2d();
    }
    skin
}

#[test]
fn sh2_454_ap92_water_splash_before_after_and_30fps_proof() {
    let resolver = AssetPathResolver::resolve();
    if !resolver.data_dir.join("bg/ap/ap92.map").exists()
        || !resolver.data_dir.join("chr/jms/hhh_jms.mdl").exists()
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
        return;
    };
    let out_dir = proof_out_dir();
    upload_water_sheets(&mut ctx, &resolver.data_dir, out_dir.as_deref());
    let (ap92_gpu, ap92_bgs) = load_ap92(&ctx, &resolver);
    let (j_gpu, j_bgs, j_model, j_anm) = load_james(&ctx, &resolver.data_dir);
    let bind_locals = compute_bind_locals(&j_model.parents, &j_model.initial_matrices);
    let map_item = [MapDrawItem::new(&ap92_gpu, Some(ap92_bgs.as_slice()))];

    // 1. Before/after keyframe comparison at `t = 0.05 s` and `t = 0.10 s` (flashlight ON & OFF).
    let pos = Vec3::new(100_243.0, -10.0, -59_600.0);
    let eye = Vec3::new(100_243.0, -820.0, -58_150.0);
    let target = Vec3::new(100_243.0, -280.0, -59_600.0);
    let skin = james_skin_at(
        &j_model,
        &j_anm,
        &bind_locals,
        pos,
        std::f32::consts::PI,
        156,
    );
    let j_item: [SkeletalDrawItem<'_>; 1] = [(&j_gpu, skin.as_slice(), Some(j_bgs.as_slice()))];

    for (label, age_s) in [("t005", 0.05f32), ("t010", 0.10f32)] {
        let mut rng = FxRng::new(2026);
        let mut pools = WaterPoolSystem::default();
        let mut splashes = WaterSplashSystem::default();
        for _ in 0..WATER_POOL_FOOTSTEP_COUNT {
            pools.spawn_ripple(pos, &mut rng);
        }
        splashes.spawn_footstep_splash(
            pos + Vec3::new(0.0, -50.0, 0.0),
            Vec3::from_array(WATER_FOOTSTEP_SPLASH_VEL_MM_S),
            &mut rng,
        );
        pools.step(age_s);
        splashes.step(age_s);

        let spot = configure_ap92(&ctx, eye, target, true, age_s);
        let mut pq = Vec::new();
        append_water_pool_quads(&pools, &spot, &mut pq);

        // Before: prototype SLUS_202.28 (6 droplets, old curve, add_a_86 = 12.0)
        let proto_sq: Vec<GpuFxQuad> = splashes
            .droplets
            .iter()
            .take(6)
            .map(|d| proto_slus_droplet_to_quad(d, &spot))
            .collect();
        ctx.update_billboard_fx_batches(
            &[(FxTextureSlot::Splash, &proto_sq)],
            &[(FxTextureSlot::Water, &pq)],
        );
        ctx.render_scene_multi_map(&map_item, &j_item);
        let before_px = readback_ldr_rgba(&ctx);
        let before_m = mean_luma(&before_px);

        // After: retail PC sh2pc.exe class 0x13 (10 droplets, 3 variants, add_a_86 = 20.0)
        let mut retail_sq = Vec::new();
        append_water_splash_quads(&splashes, &spot, &mut retail_sq);
        ctx.update_billboard_fx_batches(
            &[(FxTextureSlot::Splash, &retail_sq)],
            &[(FxTextureSlot::Water, &pq)],
        );
        ctx.render_scene_multi_map(&map_item, &j_item);
        let after_px = readback_ldr_rgba(&ctx);
        let after_m = mean_luma(&after_px);
        println!(
            "[SH2-454 {label}] before_mean={before_m:.3} after_mean={after_m:.3} delta={:+.3}",
            after_m - before_m
        );
        assert!(
            after_m > before_m,
            "retail sh2pc.exe class 0x13 splash at {label} must render brighter than prototype SLUS_202.28 ({after_m:.3} vs {before_m:.3})"
        );
        if let Some(ref d) = out_dir {
            save_png(d, &format!("before_{label}.png"), 640, 360, &before_px);
            save_png(d, &format!("after_{label}.png"), 640, 360, &after_px);
        }
    }

    // 2. Spotlight OFF keyframe (`add_a_86 = 14.0 / 255.0`, `0x004d65ca`).
    {
        let mut rng = FxRng::new(2026);
        let mut pools = WaterPoolSystem::default();
        let mut splashes = WaterSplashSystem::default();
        for _ in 0..WATER_POOL_FOOTSTEP_COUNT {
            pools.spawn_ripple(pos, &mut rng);
        }
        splashes.spawn_footstep_splash(
            pos + Vec3::new(0.0, -50.0, 0.0),
            Vec3::from_array(WATER_FOOTSTEP_SPLASH_VEL_MM_S),
            &mut rng,
        );
        pools.step(0.05);
        splashes.step(0.05);
        let spot_off = configure_ap92(&ctx, eye, target, false, 0.05);
        let (mut pq, mut sq) = (Vec::new(), Vec::new());
        append_water_pool_quads(&pools, &spot_off, &mut pq);
        append_water_splash_quads(&splashes, &spot_off, &mut sq);
        ctx.update_billboard_fx_batches(
            &[(FxTextureSlot::Splash, &sq)],
            &[(FxTextureSlot::Water, &pq)],
        );
        ctx.render_scene_multi_map(&map_item, &j_item);
        if let Some(ref d) = out_dir {
            save_png(
                d,
                "after_spot_off_t005.png",
                640,
                360,
                &readback_ldr_rgba(&ctx),
            );
        }
    }

    // 3. 45-frame 30 fps running-in-water animation sequence in `ap92` (when proof dir is set).
    if let Some(ref d) = out_dir {
        let mut rng = FxRng::new(454);
        let mut pools = WaterPoolSystem::default();
        let mut splashes = WaterSplashSystem::default();
        let mut run_pos = Vec3::new(100_243.0, -10.0, -59_200.0);
        let run_start = JamesBasicClips::RUN3.start_frame as usize;
        let run_len =
            (JamesBasicClips::RUN3.end_frame - JamesBasicClips::RUN3.start_frame + 1) as usize;
        for f in 0..45usize {
            let t = f as f32 / 30.0;
            run_pos.z -= 48.0;
            if f % 9 == 0 {
                for _ in 0..WATER_POOL_FOOTSTEP_COUNT {
                    pools.spawn_ripple(run_pos, &mut rng);
                }
                splashes.spawn_footstep_splash(
                    run_pos + Vec3::new(0.0, -50.0, 0.0),
                    Vec3::from_array(WATER_FOOTSTEP_SPLASH_VEL_MM_S),
                    &mut rng,
                );
            }
            pools.step(1.0 / 30.0);
            splashes.step(1.0 / 30.0);
            let f_eye = Vec3::new(run_pos.x + 280.0, -760.0, run_pos.z + 1_350.0);
            let f_tgt = Vec3::new(run_pos.x, -260.0, run_pos.z - 60.0);
            let spot = configure_ap92(&ctx, f_eye, f_tgt, true, t);
            let (mut pq, mut sq) = (Vec::new(), Vec::new());
            append_water_pool_quads(&pools, &spot, &mut pq);
            append_water_splash_quads(&splashes, &spot, &mut sq);
            ctx.update_billboard_fx_batches(
                &[(FxTextureSlot::Splash, &sq)],
                &[(FxTextureSlot::Water, &pq)],
            );
            let anm_idx = (run_start + (f * 2) % run_len).min(j_anm.frames.len() - 1);
            let f_skin = james_skin_at(
                &j_model,
                &j_anm,
                &bind_locals,
                run_pos,
                std::f32::consts::PI,
                anm_idx,
            );
            ctx.render_scene_multi_map(
                &map_item,
                &[(&j_gpu, f_skin.as_slice(), Some(j_bgs.as_slice()))],
            );
            save_png(
                d,
                &format!("frame_{f:03}.png"),
                640,
                360,
                &readback_ldr_rgba(&ctx),
            );
        }
    }
}
