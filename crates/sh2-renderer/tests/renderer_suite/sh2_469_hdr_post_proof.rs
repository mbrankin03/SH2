//! Retail-asset visual proof & HDR-vs-SDR parity tests for `SH2-469` (`post/hdr_output.wgsl`):
//! 1. `er01` opening bathroom cutscene (`first_toilet.dds` frame 1) `Toilet_Dof_Filter`
//!    (`sh2pc.exe` `0x005a1f30`, `SLUS_202.28` `0x001785e0`): dual-plane rack focus in scRGB HDR.
//! 2. `rr91` Hotel Room 312 `Swap_GlowSoft` (`0x00178d60`, `RR91_GLOW_SOFT_PARAMS` `0x00578f80`):
//!    pre-EOTF additive bloom expanding into calibrated HDR headroom.
//! 3. `POST_FLAG_FILTER_RETAIN` (`0x00179b10`) pause-freeze & linear black fade in HDR vs SDR.

use std::path::{Path, PathBuf};

use glam::{Mat4, Vec3};
use sh2_assets::formats::anm::{
    compute_bind_locals, compute_skin_matrices_with_inv_into, evaluate_pose_into,
    interpolate_frames_into, parse_anm,
};
use sh2_assets::formats::cls::parse_cls;
use sh2_assets::formats::demo::parse_demo_dds;
use sh2_assets::formats::mdls::parse_mdl;
use sh2_assets::TextureLoader;
use sh2_core::{find_drama_demo_by_id, DramaDemoPlayer};
use sh2_renderer::light::{
    build_cutscene_light_uniforms, CharacterLightPool, CutsceneLightInput, SpotlightUniforms,
};
use sh2_renderer::post::{
    scrgb_to_nits, HdrOutputUniforms, PostUniforms, POST_FLAG_FILTER_RETAIN,
    POST_FLAG_PS2_LCG_NOISE, RR91_GLOW_SOFT_PARAMS,
};
use sh2_renderer::{GpuSkeletalMesh, RenderContext, RendererConfig};

use super::harness::{readback_ldr_rgba8, save_png_rgba, upload_map_for_tier};

fn find_retail_data_dir() -> Option<PathBuf> {
    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let candidates = [
        manifest_dir.join("../../Silent-Hill-2-Restless-Dreams_Win_EN_Full-Rip/Silent Hill 2/data"),
        manifest_dir.join("../../Silent-Hill-2-Restless-Dreams_Win_EN_Full-Rip/data"),
    ];
    candidates
        .into_iter()
        .find(|p| p.join("bg/rr/rr91.map").is_file() && p.join("bg/er/er01.map").is_file())
}

fn proof_dir() -> Option<PathBuf> {
    std::env::var("SH2_469_PROOF_DIR").ok().map(PathBuf::from)
}

fn f16_bits_to_f32(bits: u16) -> f32 {
    let sign = ((bits & 0x8000) as u32) << 16;
    let exp = ((bits >> 10) & 0x1f) as i32;
    let mant = (bits & 0x03ff) as u32;
    if exp == 0 {
        if mant == 0 {
            return f32::from_bits(sign);
        }
        let val = (mant as f32) * 2.0f32.powi(-24);
        return if sign != 0 { -val } else { val };
    }
    if exp == 31 {
        return f32::from_bits(sign | 0x7f80_0000 | (mant << 13));
    }
    let f_exp = ((exp - 15 + 127) as u32) << 23;
    f32::from_bits(sign | f_exp | (mant << 13))
}

fn readback_hdr_scrgb(ctx: &RenderContext) -> Vec<[f32; 4]> {
    let w = ctx.config.width;
    let h = ctx.config.height;
    let unpadded = w * 8;
    let align = wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
    let padded = unpadded.div_ceil(align) * align;

    let readback = ctx.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("SH2-469 Proof HDR Readback"),
        size: u64::from(padded) * u64::from(h),
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut enc = ctx
        .device
        .create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("SH2-469 Proof HDR Readback Encoder"),
        });
    ctx.with_hdr_output_resources(|hdr| {
        enc.copy_texture_to_buffer(
            wgpu::ImageCopyTexture {
                texture: &hdr.output_texture,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::ImageCopyBuffer {
                buffer: &readback,
                layout: wgpu::ImageDataLayout {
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
    })
    .expect("HDR output resources allocated");
    ctx.queue.submit(std::iter::once(enc.finish()));

    let slice = readback.slice(..);
    let (tx, rx) = std::sync::mpsc::channel();
    slice.map_async(wgpu::MapMode::Read, move |res| {
        let _ = tx.send(res);
    });
    ctx.device.poll(wgpu::Maintain::Wait);
    rx.recv().expect("map channel").expect("map ok");

    let mapped = slice.get_mapped_range();
    let mut out = Vec::with_capacity((w * h) as usize);
    for y in 0..h {
        let row = &mapped[(y * padded) as usize..(y * padded + unpadded) as usize];
        for px in row.as_chunks::<8>().0 {
            out.push([
                f16_bits_to_f32(u16::from_le_bytes([px[0], px[1]])),
                f16_bits_to_f32(u16::from_le_bytes([px[2], px[3]])),
                f16_bits_to_f32(u16::from_le_bytes([px[4], px[5]])),
                f16_bits_to_f32(u16::from_le_bytes([px[6], px[7]])),
            ]);
        }
    }
    drop(mapped);
    readback.unmap();
    out
}

/// Simple Reinhard-to-sRGB preview tone-mapper relative to `paper_white_nits` (`200` nits = `2.5`
/// scRGB) so saved PNG proof images visibly convey both shadow accuracy and HDR peak headroom.
fn tonemap_scrgb_to_rgba8(scrgb: &[[f32; 4]], paper_white_nits: f32) -> Vec<u8> {
    let pw = paper_white_nits / 80.0;
    let mut rgba = Vec::with_capacity(scrgb.len() * 4);
    for px in scrgb {
        for &c in &px[..3] {
            let lin = (c / pw).max(0.0);
            let mapped = lin.clamp(0.0, 1.0);
            let srgb = mapped.powf(1.0 / 2.2);
            rgba.push((srgb * 255.0).round().clamp(0.0, 255.0) as u8);
        }
        rgba.push(255);
    }
    rgba
}

fn save_side_by_side(path: &Path, w: u32, h: u32, left: &[u8], right: &[u8]) {
    let out_w = w * 2 + 4;
    let mut buf = vec![0u8; (out_w * h * 4) as usize];
    for y in 0..h {
        let l_src = (y * w * 4) as usize;
        let l_dst = (y * out_w * 4) as usize;
        buf[l_dst..l_dst + (w * 4) as usize]
            .copy_from_slice(&left[l_src..l_src + (w * 4) as usize]);
        for sx in 0..4 {
            let div = ((y * out_w + w + sx) * 4) as usize;
            buf[div..div + 4].copy_from_slice(&[255, 180, 0, 255]);
        }
        let r_dst = (y * out_w * 4 + (w + 4) * 4) as usize;
        buf[r_dst..r_dst + (w * 4) as usize]
            .copy_from_slice(&right[l_src..l_src + (w * 4) as usize]);
    }
    save_png_rgba(path, out_w, h, &buf);
}

fn roi_mean_abs_diff_f32(
    a: &[[f32; 4]],
    b: &[[f32; 4]],
    w: u32,
    x0: u32,
    y0: u32,
    x1: u32,
    y1: u32,
) -> f32 {
    let mut sum = 0.0f64;
    let mut count = 0u64;
    for y in y0..y1 {
        for x in x0..x1 {
            let i = (y * w + x) as usize;
            for c in 0..3 {
                sum += f64::from((a[i][c] - b[i][c]).abs());
                count += 1;
            }
        }
    }
    (sum / count.max(1) as f64) as f32
}

#[test]
fn sh2_469_er01_toilet_dof_hdr_visual_proof() {
    let Some(data_dir) = find_retail_data_dir() else {
        return;
    };
    let (w, h) = (640u32, 360u32);
    let Some(ctx) = RenderContext::new_headless(RendererConfig {
        width: w,
        height: h,
        enable_hdr: true,
        enable_fog: false,
        enable_post: true,
    }) else {
        return;
    };
    ctx.set_hdr_output_enabled(true);
    ctx.update_hdr_output(&HdrOutputUniforms::new(1000.0, 200.0));

    let loader = TextureLoader::new(&data_dir, None::<&Path>);
    let (gpu_map, map_tex_bgs) =
        upload_map_for_tier(&ctx, &loader, "bg/er/er01.map", "er01", false);
    let dds = parse_demo_dds(
        &std::fs::read(data_dir.join("demo/first_toilet/first_toilet.dds")).expect("read dds"),
    )
    .expect("parse dds");
    let info = find_drama_demo_by_id("first_toilet").expect("first_toilet");
    let mut player = DramaDemoPlayer::new(*info, dds, false);
    player.set_viewport_dimensions(w as f32, h as f32, player.widescreen_mode);
    player.seek_to_frame(1.0, false);

    let mut model = parse_mdl(&std::fs::read(data_dir.join("chr/jms/hhh_jms.mdl")).expect("mdl"))
        .expect("parse mdl");
    let anm = parse_anm(
        &std::fs::read(data_dir.join("demo/first_toilet/hhh_jms.anm")).expect("anm"),
        model.bone_count,
        &model.parents,
    )
    .expect("parse anm");
    let cls =
        parse_cls(&std::fs::read(data_dir.join("demo/first_toilet/hhh_jms.cls")).expect("cls"))
            .expect("parse cls");
    let mut chr_bgs = Vec::new();
    let mut tid_map = std::collections::HashMap::new();
    let mut tids: Vec<u32> = model.textures.keys().copied().collect();
    tids.sort_unstable();
    for tid in tids {
        let tex = &model.textures[&tid];
        let slot = chr_bgs.len() as u16;
        chr_bgs.push(ctx.create_texture_bind_group(
            tex.width as u32,
            tex.height as u32,
            &tex.to_rgba().expect("rgba"),
            Some(&format!("sh2_469_jms_{tid}")),
        ));
        tid_map.insert(tid, slot);
    }
    for pr in &mut model.primitives {
        if let Some(&slot) = tid_map.get(&(pr.texture_index as u32)) {
            pr.texture_index = slot;
        }
    }
    let mut gpu_mesh = GpuSkeletalMesh::from_model(
        &ctx.device,
        &ctx.skeletal_pipeline.bone_bind_group_layout,
        &ctx.skeletal_pipeline.material_bind_group_layout,
        &model,
    );
    gpu_mesh.set_pose_visible(0x15, false);

    let actor = &player.actors[0];
    let mut weights = Vec::new();
    let mut morphed = Vec::new();
    let mut vtx_scratch = Vec::new();
    let mut pose = Vec::new();
    let mut skin = Vec::new();
    cls.evaluate_global_frame_into(actor.global_cls_frame(1.0), false, &mut weights);
    model.apply_cluster_weights_into(&weights, &mut morphed);
    gpu_mesh.update_morphed_positions(&ctx.queue, &model, &morphed, &mut vtx_scratch);
    let bind_locals = compute_bind_locals(&model.parents, &model.initial_matrices);
    let (f0, f1, frac) = anm.sample_span_at(actor.global_anm_frame(1.0));
    let mut frame_a = anm.frames[0].clone();
    interpolate_frames_into(&anm.frames[f0], &anm.frames[f1], frac, &mut frame_a);
    evaluate_pose_into(&model.parents, &bind_locals, &frame_a, &mut pose);
    compute_skin_matrices_with_inv_into(&pose, &model.inv_initial_matrices, &mut skin);
    let wm = actor.world_matrix_row_major();
    for m_skin in &mut skin {
        let orig = *m_skin;
        for r in 0..4 {
            for col in 0..4 {
                m_skin[r][col] = wm[r][0] * orig[0][col]
                    + wm[r][1] * orig[1][col]
                    + wm[r][2] * orig[2][col]
                    + wm[r][3] * orig[3][col];
            }
        }
    }
    let proj = sh2_renderer::perspective_rh_reverse_z(
        player.camera.fov_y_radians,
        w as f32 / h as f32,
        25.0,
        50_000.0,
    );
    ctx.update_camera(
        proj * player.camera.view_matrix(),
        proj.inverse(),
        player.camera.eye,
    );
    let mut pool = CharacterLightPool::new();
    let spot = build_cutscene_light_uniforms(
        &mut pool,
        &CutsceneLightInput {
            draw_env: sh2_core::lighting::lookup_draw_env("er", 1),
            demo_lights: &[],
            ambient_tint: player.atmosphere.ambient_tint_rgba,
            base_amb_scale: 1.1,
            is_dark_room: false,
            cam_eye: player.camera.eye,
            actor_pos: actor.position,
            flashlight_suppressed: false,
            dark_trim: 0.0,
        },
    );
    ctx.update_spotlight(&spot);
    let draw = [(&gpu_mesh, skin.as_slice(), Some(chr_bgs.as_slice()))];
    let fx = player.special_fx;

    ctx.update_post(&PostUniforms {
        grain_intensity: 0.0,
        flags: POST_FLAG_PS2_LCG_NOISE,
        dof_tap_offset_px: fx.dof_tap_offset_px,
        dof_strength: fx.dof_strength,
        dof_focus_params: [
            fx.dof_focus_dist_mm,
            fx.dof_near_strength,
            fx.dof_far_strength,
            fx.dof_step_ps2_px,
        ],
        ..Default::default()
    });
    ctx.render_scene(Some(&gpu_map), Some(&map_tex_bgs), &draw);
    let sdr_dof = readback_ldr_rgba8(&ctx);
    let hdr_dof = readback_hdr_scrgb(&ctx);

    ctx.update_post(&PostUniforms {
        grain_intensity: 0.0,
        flags: POST_FLAG_PS2_LCG_NOISE,
        ..Default::default()
    });
    ctx.render_scene(Some(&gpu_map), Some(&map_tex_bgs), &draw);
    let hdr_nodof = readback_hdr_scrgb(&ctx);

    let fg_diff = roi_mean_abs_diff_f32(&hdr_dof, &hdr_nodof, w, 40, 80, 210, 280);
    let bg_diff = roi_mean_abs_diff_f32(&hdr_dof, &hdr_nodof, w, 380, 80, 590, 280);
    assert!(
        bg_diff > fg_diff * 5.0 && bg_diff > 0.01,
        "HDR Toilet_Dof_Filter frame 1 must blur far background vs sharp near urinal (fg={fg_diff:.4}, bg={bg_diff:.4})"
    );
    eprintln!("SH2-469 er01 DoF HDR: fg_diff={fg_diff:.5}, bg_diff={bg_diff:.5}");

    if let Some(dir) = proof_dir() {
        let hdr_dof_png = tonemap_scrgb_to_rgba8(&hdr_dof, 200.0);
        let hdr_nodof_png = tonemap_scrgb_to_rgba8(&hdr_nodof, 200.0);
        save_side_by_side(
            &dir.join("SH2-469_er01_dof_hdr_vs_sdr.png"),
            w,
            h,
            &sdr_dof,
            &hdr_dof_png,
        );
        save_side_by_side(
            &dir.join("SH2-469_er01_dof_on_vs_off_hdr.png"),
            w,
            h,
            &hdr_nodof_png,
            &hdr_dof_png,
        );
    }
}

#[test]
fn sh2_469_rr91_glow_soft_and_pause_retain_hdr_visual_proof() {
    let Some(data_dir) = find_retail_data_dir() else {
        return;
    };
    let (w, h) = (480u32, 360u32);
    let Some(ctx) = RenderContext::new_headless(RendererConfig {
        width: w,
        height: h,
        enable_hdr: true,
        enable_fog: false,
        enable_post: true,
    }) else {
        return;
    };
    ctx.set_hdr_output_enabled(true);
    ctx.update_hdr_output(&HdrOutputUniforms::new(1000.0, 200.0));

    let loader = TextureLoader::new(&data_dir, None::<&Path>);
    let (gpu_map, tex_bgs) = upload_map_for_tier(&ctx, &loader, "bg/rr/rr91.map", "rr91", false);
    let cam_file = sh2_assets::formats::cam::parse_cam(
        &std::fs::read(data_dir.join("bg/rr/rr91.cam")).unwrap(),
    )
    .unwrap();
    let rec = &cam_file.records[0];
    let eye = Vec3::new(
        (rec.lim_rd.x0 + rec.lim_rd.x1) * 0.5,
        -1_500.0,
        (rec.lim_rd.z0 + rec.lim_rd.z1) * 0.5,
    );
    let target = Vec3::new(
        (rec.lim_sw.x0 + rec.lim_sw.x1) * 0.5,
        -1_100.0,
        (rec.lim_sw.z0 + rec.lim_sw.z1) * 0.5,
    );
    let dir_v = (target - eye).normalize();
    let view = Mat4::look_at_rh(eye, target, Vec3::NEG_Y);
    let (proj, inv_proj) = ctx.perspective_projection(55.0_f32.to_radians(), 50.0, 50_000.0);
    ctx.update_camera_with_mode(proj * view, inv_proj, eye, 0.0);
    ctx.update_spotlight(&SpotlightUniforms {
        ambient_tint: [1.35, 1.35, 1.30, 1.0],
        color_outer: [1.5, 1.48, 1.42, 0.25],
        position: [eye.x, eye.y, eye.z, 1.0],
        direction_inner: [dir_v.x, dir_v.y, dir_v.z, 0.72],
        fill_and_range: [0.85, 10_000.0, 0.0, 0.0],
        ..Default::default()
    });
    ctx.set_room_clear_color(false, Some([235, 240, 248, 255]));

    // 1. rr91 Swap_GlowSoft OFF vs ON (SDR & HDR)
    ctx.update_post(&PostUniforms {
        grain_intensity: 0.0,
        exposure: 1.55,
        flags: 0,
        ..Default::default()
    });
    ctx.render_scene(Some(&gpu_map), Some(&tex_bgs), &[]);
    let hdr_base = readback_hdr_scrgb(&ctx);

    let p = RR91_GLOW_SOFT_PARAMS;
    ctx.update_post(&PostUniforms {
        grain_intensity: 0.0,
        exposure: 1.55,
        flags: 0,
        glow_threshold: f32::from(p.aref) / 255.0,
        glow_strength: f32::from(p.blend_alpha) / 128.0,
        glow_step_px: p.step_param as f32 * 0.25,
        ..Default::default()
    });
    ctx.render_scene(Some(&gpu_map), Some(&tex_bgs), &[]);
    let sdr_glow = readback_ldr_rgba8(&ctx);
    let hdr_glow = readback_hdr_scrgb(&ctx);

    let max_nits = |buf: &[[f32; 4]]| {
        buf.iter()
            .map(|px| scrgb_to_nits(0.2126 * px[0] + 0.7152 * px[1] + 0.0722 * px[2]))
            .fold(0.0f32, f32::max)
    };
    let base_peak = max_nits(&hdr_base);
    let glow_peak = max_nits(&hdr_glow);
    eprintln!("SH2-469 rr91 peak nits: base={base_peak:.1}, glow={glow_peak:.1}");
    assert!(
        glow_peak > base_peak,
        "HDR Swap_GlowSoft must raise peak nits above baseline (base={base_peak:.1}, glow={glow_peak:.1})"
    );

    // 2. Pause-Retain freeze (`POST_FLAG_FILTER_RETAIN`) capture -> hold over cleared scene
    ctx.update_post(&PostUniforms {
        grain_intensity: 0.0,
        exposure: 1.55,
        frame_count: 1,
        flags: POST_FLAG_FILTER_RETAIN,
        glow_threshold: f32::from(p.aref) / 255.0,
        glow_strength: f32::from(p.blend_alpha) / 128.0,
        glow_step_px: p.step_param as f32 * 0.25,
        ..Default::default()
    });
    ctx.render_scene(Some(&gpu_map), Some(&tex_bgs), &[]);
    let sdr_cap = readback_ldr_rgba8(&ctx);
    let hdr_cap = readback_hdr_scrgb(&ctx);

    ctx.set_room_clear_color(true, Some([0, 0, 0, 255]));
    ctx.update_post(&PostUniforms {
        grain_intensity: 0.0,
        exposure: 1.55,
        frame_count: 2,
        flags: POST_FLAG_FILTER_RETAIN,
        ..Default::default()
    });
    ctx.render_scene(None, None, &[]);
    let sdr_frozen = readback_ldr_rgba8(&ctx);
    let hdr_frozen = readback_hdr_scrgb(&ctx);
    assert_eq!(sdr_frozen, sdr_cap);
    assert_eq!(hdr_frozen, hdr_cap);

    if let Some(dir) = proof_dir() {
        let hdr_base_png = tonemap_scrgb_to_rgba8(&hdr_base, 200.0);
        let hdr_glow_png = tonemap_scrgb_to_rgba8(&hdr_glow, 200.0);
        let hdr_frozen_png = tonemap_scrgb_to_rgba8(&hdr_frozen, 200.0);
        save_side_by_side(
            &dir.join("SH2-469_rr91_glow_hdr_vs_sdr.png"),
            w,
            h,
            &sdr_glow,
            &hdr_glow_png,
        );
        save_side_by_side(
            &dir.join("SH2-469_rr91_glow_on_vs_off_hdr.png"),
            w,
            h,
            &hdr_base_png,
            &hdr_glow_png,
        );
        save_side_by_side(
            &dir.join("SH2-469_retain_freeze_hdr_vs_sdr.png"),
            w,
            h,
            &sdr_frozen,
            &hdr_frozen_png,
        );
    }
}
