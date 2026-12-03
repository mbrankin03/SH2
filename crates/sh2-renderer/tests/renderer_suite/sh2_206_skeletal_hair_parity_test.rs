//! Layer 3 & Layer 4 parity regression tests for SH2-206:
//! All skeletal hair (`agl.mdl`, `hhh_jms.mdl`, `hhh_mar.mdl`) unified 4096-bucket back-to-front
//! sorted rendering with `depth_write_enabled: true`, `alpha_u8 >= 1`, and zero 3D fog-particle
//! bleed-through in both Vanilla PS2 (`ClassicPs2`) and Enhanced 4K (`ModernVolumetric`) modes.
//!
//! Ground-truth citations:
//! - `SLUS_202.28` `Model3DrawVu0Parts` (`0x0012bd50`), `SortTriangleNormal` (`0x0012a790`,
//!   4096-bucket `CharacterOT`), `SortEnvPrim` (`0x00128550` / `envpacketdata$970` `0x002a9580`:
//!   `ZBUF_1.ZMSK = 0`, `ALPHA_1 = 0x44`, `TEST_1 = 0x50003`), `CharacterOt_ExecPre` (`0x0012e170`).
//! - `sh2pc.exe` `FUN_00503800` (`0x00503800`: `D3DRS_ZWRITEENABLE = 1`, `D3DRS_ALPHATESTENABLE = 1`,
//!   `D3DRS_ALPHAFUNC = D3DCMP_GREATER (5)`, `D3DRS_ALPHAREF = 0`, `D3DRS_FOGENABLE = 1`),
//!   `FUN_005041c0` (`0x005041c0`), `FUN_00504310` (`0x00504310`), `FUN_00504e00` (`0x00504e00`).

use std::path::{Path, PathBuf};
use std::sync::Arc;

use sh2_assets::formats::anm::{
    compute_bind_locals, compute_skin_matrices_with_inv_into, evaluate_pose_into,
    interpolate_frames_into, parse_anm,
};
use sh2_assets::formats::cls::parse_cls;
use sh2_assets::formats::demo::parse_demo_dds;
use sh2_assets::formats::mdls::{parse_mdl, ModelFile};
use sh2_assets::formats::texture::TextureLoader;
use sh2_core::config::FogQuality;
use sh2_core::fog::{evaluate_room_fog_with_fixes, RoomFogContext, R_FOREST_CEMETERY_ID};
use sh2_core::{find_drama_demo_by_id, DramaDemoPlayer};
use sh2_renderer::fog::{FogUniforms, GpuFogParticle};
use sh2_renderer::light::{build_cutscene_light_uniforms, CharacterLightPool, CutsceneLightInput};
use sh2_renderer::{
    dilate_transparent_border_rgb, refine_4k_chr_texture_from_sources,
    scaled_border_dilation_passes, GpuMap, GpuSkeletalMesh, RenderContext, RendererConfig,
    SkeletalPipeline,
};

fn game_root() -> Option<PathBuf> {
    let p = PathBuf::from("../../Silent-Hill-2-Restless-Dreams_Win_EN_Full-Rip/Silent Hill 2");
    p.exists().then_some(p)
}

fn readback_ldr_rgba8(ctx: &RenderContext) -> Vec<u8> {
    let w = ctx.config.width;
    let h = ctx.config.height;
    let bytes_per_row = (w * 4).div_ceil(256) * 256;
    let readback = ctx.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("SH2-206 Readback"),
        size: u64::from(bytes_per_row * h),
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut encoder = ctx
        .device
        .create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("SH2-206 Readback Encoder"),
        });
    encoder.copy_texture_to_buffer(
        wgpu::ImageCopyTexture {
            texture: &ctx.ldr_output_texture,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        wgpu::ImageCopyBuffer {
            buffer: &readback,
            layout: wgpu::ImageDataLayout {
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
    ctx.device.poll(wgpu::Maintain::Wait);
    rx.recv().expect("map channel").expect("map ok");

    let mapped = slice.get_mapped_range();
    let mut out = Vec::with_capacity((w * h * 4) as usize);
    for row in 0..h as usize {
        let start = row * bytes_per_row as usize;
        out.extend_from_slice(&mapped[start..start + (w as usize) * 4]);
    }
    drop(mapped);
    readback.unmap();
    out
}

fn save_ppm_if_requested(dir: Option<&Path>, name: &str, w: u32, h: u32, rgba: &[u8]) {
    let Some(d) = dir else {
        return;
    };
    let _ = std::fs::create_dir_all(d);
    let path = d.join(format!("{name}.ppm"));
    let mut out = format!("P6\n{w} {h}\n255\n").into_bytes();
    out.reserve((w * h * 3) as usize);
    for px in rgba.as_chunks::<4>().0 {
        out.extend_from_slice(&px[0..3]);
    }
    std::fs::write(&path, out).expect("save SH2-206 PPM");
}

fn build_chr_texture_bgs(
    ctx: &RenderContext,
    model: &ModelFile,
    loader_4k: Option<&TextureLoader>,
) -> (
    Vec<Arc<wgpu::BindGroup>>,
    std::collections::HashMap<u32, u16>,
) {
    let mut tids: Vec<u32> = model.textures.keys().copied().collect();
    tids.sort_unstable();
    let mut bgs = Vec::with_capacity(tids.len());
    let mut tid_to_slot = std::collections::HashMap::with_capacity(tids.len());
    for tid in tids {
        let tex = &model.textures[&tid];
        let mut van_rgba = tex.to_rgba().expect("decode vanilla chr texture");
        let bg = if let Some(mut dec) =
            loader_4k.and_then(|tl| tl.load_4k_chr_texture_override(tid))
        {
            refine_4k_chr_texture_from_sources(
                tex.width as u32,
                tex.height as u32,
                &van_rgba,
                None,
                dec.width as u32,
                dec.height as u32,
                &mut dec.rgba,
            );
            let passes = scaled_border_dilation_passes(
                tex.width as u32,
                tex.height as u32,
                dec.width as u32,
                dec.height as u32,
                2,
            );
            dilate_transparent_border_rgb(
                dec.width as u32,
                dec.height as u32,
                &mut dec.rgba,
                passes,
            );
            ctx.create_texture_bind_group(dec.width as u32, dec.height as u32, &dec.rgba, None)
        } else {
            dilate_transparent_border_rgb(tex.width as u32, tex.height as u32, &mut van_rgba, 2);
            ctx.create_texture_bind_group(tex.width as u32, tex.height as u32, &van_rgba, None)
        };
        let slot = bgs.len() as u16;
        bgs.push(bg);
        tid_to_slot.insert(tid, slot);
    }
    (bgs, tid_to_slot)
}

fn mean_luma_in_rect(rgba: &[u8], w: u32, x0: u32, y0: u32, x1: u32, y1: u32) -> f32 {
    let mut sum = 0.0f64;
    let mut count = 0usize;
    for y in y0..y1 {
        for x in x0..x1 {
            let idx = ((y * w + x) * 4) as usize;
            let luma = 0.299 * f64::from(rgba[idx])
                + 0.587 * f64::from(rgba[idx + 1])
                + 0.114 * f64::from(rgba[idx + 2]);
            sum += luma;
            count += 1;
        }
    }
    (sum / (count.max(1) as f64)) as f32
}

/// Counts pixels in `rect` whose RGB luma increased by more than `delta_thresh` when a bright 3D
/// fog billboard was placed behind the character (`SH2-206` fog-particle bleed-through detector).
fn count_fog_bleed_pixels(
    base_rgba: &[u8],
    with_fog_rgba: &[u8],
    w: u32,
    rect: [u32; 4],
    base_max_luma: f32,
    delta_thresh: f32,
) -> (usize, usize) {
    let [x0, y0, x1, y1] = rect;
    let mut hair_px = 0usize;
    let mut bled_px = 0usize;
    for y in y0..y1 {
        for x in x0..x1 {
            let idx = ((y * w + x) * 4) as usize;
            let l0 = 0.299 * f32::from(base_rgba[idx])
                + 0.587 * f32::from(base_rgba[idx + 1])
                + 0.114 * f32::from(base_rgba[idx + 2]);
            if l0 <= base_max_luma {
                hair_px += 1;
                let l1 = 0.299 * f32::from(with_fog_rgba[idx])
                    + 0.587 * f32::from(with_fog_rgba[idx + 1])
                    + 0.114 * f32::from(with_fog_rgba[idx + 2]);
                if l1 - l0 > delta_thresh {
                    bled_px += 1;
                }
            }
        }
    }
    (hair_px, bled_px)
}

#[test]
fn sh2_206_wgsl_shader_uses_single_sorted_alpha_gt_zero_pass_without_254_split() {
    let src = SkeletalPipeline::WGSL_SKINNING_SHADER;
    assert!(
        src.contains("fn fs_transparent_sorted(")
            && src.contains("fn fs_transparent_sorted_fogged("),
        "Skeletal WGSL shader must expose unified sorted transparent entry points"
    );
    assert!(
        !src.contains("PS2_ALPHA_OPAQUE_THRESHOLD"),
        "Skeletal WGSL shader must not split transparent hair at 254.5/255.0 (`SH2-206`)"
    );
}

#[test]
fn sh2_206_haka_agl_cam2_shots_occlude_3d_fog_particles_and_solidify_hair_vanilla_and_4k() {
    let Some(root) = game_root() else {
        return;
    };
    let png_dir = std::env::var("SH2_206_PNG_DIR").ok().map(PathBuf::from);

    let dds_bytes =
        std::fs::read(root.join("data/demo/haka_agl/haka_agl.dds")).expect("read haka_agl.dds");
    let dds = parse_demo_dds(&dds_bytes).expect("parse haka_agl.dds");
    let info = find_drama_demo_by_id("haka_agl").expect("haka_agl in catalog");
    let mut player = DramaDemoPlayer::new(*info, dds, false);
    player.set_viewport_dimensions(640.0, 360.0, player.widescreen_mode);
    player.seek_to_frame(1400.0, false);

    let agl_idx = player
        .actors
        .iter()
        .position(|a| a.actor_name.contains("agl"))
        .expect("agl actor in haka_agl");
    let actor = &player.actors[agl_idx];

    let mdl_bytes = std::fs::read(root.join("data/chr/agl/agl.mdl")).expect("read agl.mdl");
    let model = parse_mdl(&mdl_bytes).expect("parse agl.mdl");
    let anm_bytes = std::fs::read(root.join("data/demo/haka_agl/agl.anm")).expect("read agl.anm");
    let anm = parse_anm(&anm_bytes, model.bone_count, &model.parents).expect("parse agl.anm");
    let cls_bytes = std::fs::read(root.join("data/demo/haka_agl/agl.cls")).expect("read agl.cls");
    let cls = parse_cls(&cls_bytes).expect("parse agl.cls");

    let loader = TextureLoader::new(root.join("data"), Some(root.join("sh2e")));
    let map = loader
        .load_vanilla_map("bg/ca/ca11.map", "ca11")
        .expect("load ca11.map");

    let Some(ctx) = RenderContext::new_headless(RendererConfig {
        width: 640,
        height: 360,
        enable_fog: true,
        enable_post: true,
        ..Default::default()
    }) else {
        return;
    };

    let gpu_map = GpuMap::from_map(&ctx.device, &map);
    let mut map_tex_bgs: Vec<Arc<wgpu::BindGroup>> = Vec::with_capacity(map.materials.len());
    for mat in &map.materials {
        let bg = if let Some(tex) = map.textures.get(&u32::from(mat.texture_id)) {
            if let Ok(rgba) = tex.to_rgba() {
                ctx.create_texture_bind_group(tex.width as u32, tex.height as u32, &rgba, None)
            } else {
                Arc::clone(&ctx.default_texture_bind_group)
            }
        } else {
            Arc::clone(&ctx.default_texture_bind_group)
        };
        map_tex_bgs.push(bg);
    }

    let (van_bgs, tid_to_slot) = build_chr_texture_bgs(&ctx, &model, None);
    let (k4_bgs, _) = build_chr_texture_bgs(&ctx, &model, Some(&loader));
    let mut gpu_mesh = GpuSkeletalMesh::from_model(
        &ctx.device,
        &ctx.skeletal_pipeline.bone_bind_group_layout,
        &ctx.skeletal_pipeline.material_bind_group_layout,
        &model,
    );
    for pr in &mut gpu_mesh.primitives {
        if let Some(&slot) = tid_to_slot.get(&(pr.texture_index as u32)) {
            pr.texture_index = slot;
        }
    }

    // Pose Angela at frame 1400
    let mut weights = Vec::new();
    cls.evaluate_global_frame_into(actor.global_cls_frame(1400.0), false, &mut weights);
    let mut morphed = Vec::new();
    model.apply_cluster_weights_into(&weights, &mut morphed);
    let mut vtx_scratch = Vec::new();
    gpu_mesh.update_morphed_positions(&ctx.queue, &model, &morphed, &mut vtx_scratch);

    let bind_locals = compute_bind_locals(&model.parents, &model.initial_matrices);
    let (f0, f1, frac) = anm.sample_span_at(actor.global_anm_frame(1400.0));
    let mut frame_a = anm.frames[0].clone();
    interpolate_frames_into(&anm.frames[f0], &anm.frames[f1], frac, &mut frame_a);
    let mut pose = Vec::new();
    evaluate_pose_into(&model.parents, &bind_locals, &frame_a, &mut pose);
    let mut skin = Vec::new();
    compute_skin_matrices_with_inv_into(&pose, &model.inv_initial_matrices, &mut skin);
    let world_mat = actor.world_matrix_row_major();
    for m_skin in &mut skin {
        let orig = *m_skin;
        for r in 0..4 {
            for col in 0..4 {
                m_skin[r][col] = world_mat[r][0] * orig[0][col]
                    + world_mat[r][1] * orig[1][col]
                    + world_mat[r][2] * orig[2][col]
                    + world_mat[r][3] * orig[3][col];
            }
        }
    }

    // Compute world-space center of Angela's head/hair (`tprim[2]` + `tprim[3]`)
    let mut hair_sum = glam::Vec3::ZERO;
    let mut hair_cnt = 0.0f32;
    for prim_i in 14..model.primitives.len() {
        for &[a, b, c] in &model.primitive_triangles(prim_i) {
            for vi in [a as usize, b as usize, c as usize] {
                let p = morphed[vi];
                let bi = model.vertices.bone_indices[vi][0] as usize;
                let m = skin[bi];
                let wx = m[0][0] * p[0] + m[0][1] * p[1] + m[0][2] * p[2] + m[0][3];
                let wy = m[1][0] * p[0] + m[1][1] * p[1] + m[1][2] * p[2] + m[1][3];
                let wz = m[2][0] * p[0] + m[2][1] * p[1] + m[2][2] * p[2] + m[2][3];
                hair_sum += glam::Vec3::new(wx, wy, wz);
                hair_cnt += 1.0;
            }
        }
    }
    let hair_center = hair_sum / hair_cnt.max(1.0);
    let ca11_env = sh2_core::lighting::lookup_draw_env("CA", 11).expect("CA draw env");
    let ca_eval_van = evaluate_room_fog_with_fixes(
        &RoomFogContext {
            room_id: R_FOREST_CEMETERY_ID,
            ..Default::default()
        },
        false,
    );
    let ca_eval_enh = evaluate_room_fog_with_fixes(
        &RoomFogContext {
            room_id: R_FOREST_CEMETERY_ID,
            ..Default::default()
        },
        true,
    );

    // Exact `haka_agl` cam #2 camera positions reported in SH2-206:
    // - Shot A ("Is it dangerous?" side-bangs angle): CAM (1544.7, 2224.9, 675.6) -> offset around Angela
    // - Shot B ("I'm looking for... someone." back/hem hair over sweater angle): CAM (1201.7, 1799.2, 912.7)
    let base_dir = (player.camera.eye - hair_center).normalize();
    let shots = [
        (
            "angela_side_bangs",
            hair_center
                + glam::Vec3::new(
                    base_dir.x * 0.866 - base_dir.z * 0.5,
                    -0.05,
                    base_dir.x * 0.5 + base_dir.z * 0.866,
                )
                .normalize()
                    * 520.0,
            hair_center,
        ),
        (
            "angela_back_hem",
            hair_center + glam::Vec3::new(-base_dir.x, 0.08, -base_dir.z).normalize() * 580.0,
            hair_center + glam::Vec3::new(0.0, 90.0, 0.0),
        ),
    ];

    for (shot_name, eye, target) in shots {
        let view_dir = (target - eye).normalize();
        // Place a bright 3D proximity fog billboard directly behind Angela (`+450 mm` past her head).
        let behind_pos = target + view_dir * 450.0;
        let fog_billboards = [GpuFogParticle {
            world_pos_radius: [behind_pos.x, behind_pos.y, behind_pos.z, 650.0],
            color_alpha: [0.95, 0.96, 0.98, 0.95],
        }];

        for (mode_tag, enhanced) in [("vanilla", false), ("4k", true)] {
            let view = glam::Mat4::look_at_rh(eye, target, glam::Vec3::new(0.0, -1.0, 0.0));
            let proj = sh2_renderer::perspective_rh_reverse_z(
                30.0f32.to_radians(),
                640.0 / 360.0,
                20.0,
                50_000.0,
            );
            ctx.update_camera(proj * view, proj.inverse(), eye);

            let mut pool = CharacterLightPool::new();
            let spot = build_cutscene_light_uniforms(
                &mut pool,
                &CutsceneLightInput {
                    draw_env: Some(ca11_env),
                    demo_lights: &player.current_state.lights,
                    ambient_tint: player.atmosphere.ambient_tint_rgba,
                    base_amb_scale: 1.0,
                    is_dark_room: false,
                    cam_eye: eye,
                    actor_pos: actor.position,
                    flashlight_suppressed: false,
                },
            );
            ctx.update_spotlight(&spot);

            let (eval, quality, bgs) = if enhanced {
                (
                    &ca_eval_enh,
                    FogQuality::ModernVolumetric,
                    k4_bgs.as_slice(),
                )
            } else {
                (&ca_eval_van, FogQuality::ClassicPs2, van_bgs.as_slice())
            };
            let mut fog_u = FogUniforms::from_room_evaluation(eval, quality, false);
            fog_u.screen_fog_uv = [0.5, 0.5, 0.125, 32.0 / 128.0];
            ctx.update_fog(&fog_u);

            let draw = [(&gpu_mesh, skin.as_slice(), Some(bgs))];
            // Render without 3D fog particles
            ctx.update_fog_particles(&[]);
            ctx.render_scene(Some(&gpu_map), Some(&map_tex_bgs), &draw);
            let base_rgba = readback_ldr_rgba8(&ctx);

            // Render with bright 3D fog billboard directly behind Angela
            ctx.update_fog_particles(&fog_billboards);
            ctx.render_scene(Some(&gpu_map), Some(&map_tex_bgs), &draw);
            let fog_rgba = readback_ldr_rgba8(&ctx);

            save_ppm_if_requested(
                png_dir.as_deref(),
                &format!("sh2_206_{shot_name}_{mode_tag}"),
                640,
                360,
                &fog_rgba,
            );

            // Hair pixels in center ROI must NOT let the behind-Angela 3D fog billboard bleed through!
            let (hair_px, bled_px) =
                count_fog_bleed_pixels(&base_rgba, &fog_rgba, 640, [220, 80, 420, 280], 95.0, 8.0);
            assert!(
                hair_px > 400,
                "{shot_name}/{mode_tag}: expected substantial hair pixels in center ROI, got {hair_px}"
            );
            assert_eq!(
                bled_px, 0,
                "{shot_name}/{mode_tag}: 3D fog billboard behind Angela bled through {bled_px}/{hair_px} hair pixels (Z-write occlusion broken!)"
            );
        }
    }
}

#[test]
fn sh2_206_james_and_maria_hair_occlude_3d_fog_particles_vanilla_and_4k() {
    let Some(root) = game_root() else {
        return;
    };
    let png_dir = std::env::var("SH2_206_PNG_DIR").ok().map(PathBuf::from);
    let loader = TextureLoader::new(root.join("data"), Some(root.join("sh2e")));

    let Some(ctx) = RenderContext::new_headless(RendererConfig {
        width: 512,
        height: 512,
        enable_fog: true,
        enable_post: true,
        ..Default::default()
    }) else {
        return;
    };

    let ca11_env = sh2_core::lighting::lookup_draw_env("CA", 11).expect("CA draw env");
    let ca_eval_van = evaluate_room_fog_with_fixes(
        &RoomFogContext {
            room_id: R_FOREST_CEMETERY_ID,
            ..Default::default()
        },
        false,
    );
    let ca_eval_enh = evaluate_room_fog_with_fixes(
        &RoomFogContext {
            room_id: R_FOREST_CEMETERY_ID,
            ..Default::default()
        },
        true,
    );

    for (tag, rel_mdl) in [
        ("james", "data/chr/jms/hhh_jms.mdl"),
        ("maria", "data/chr/mar/hhh_mar.mdl"),
    ] {
        let mdl_bytes = std::fs::read(root.join(rel_mdl)).expect("read character mdl");
        let model = parse_mdl(&mdl_bytes).expect("parse character mdl");
        let (van_bgs, tid_to_slot) = build_chr_texture_bgs(&ctx, &model, None);
        let (k4_bgs, _) = build_chr_texture_bgs(&ctx, &model, Some(&loader));

        let mut gpu_mesh = GpuSkeletalMesh::from_model(
            &ctx.device,
            &ctx.skeletal_pipeline.bone_bind_group_layout,
            &ctx.skeletal_pipeline.material_bind_group_layout,
            &model,
        );
        for pr in &mut gpu_mesh.primitives {
            if let Some(&slot) = tid_to_slot.get(&(pr.texture_index as u32)) {
                pr.texture_index = slot;
            }
        }

        // Compute transparent hair bounding center in bind pose
        let mut sum = glam::Vec3::ZERO;
        let mut cnt = 0.0f32;
        for (pi, pr) in model.primitives.iter().enumerate() {
            if !pr.is_transparent {
                continue;
            }
            for &[a, b, c] in &model.primitive_triangles(pi) {
                for vi in [a as usize, b as usize, c as usize] {
                    let p = model.vertices.positions[vi];
                    sum += glam::Vec3::new(p[0], p[1], p[2]);
                    cnt += 1.0;
                }
            }
        }
        let hair_center = sum / cnt.max(1.0);
        let eye = hair_center + glam::Vec3::new(160.0, -20.0, -520.0);
        let view_dir = (hair_center - eye).normalize();
        let behind_pos = hair_center + view_dir * 400.0;
        let fog_billboards = [GpuFogParticle {
            world_pos_radius: [behind_pos.x, behind_pos.y, behind_pos.z, 600.0],
            color_alpha: [0.95, 0.96, 0.98, 0.95],
        }];

        let identity = [
            [1.0, 0.0, 0.0, 0.0],
            [0.0, 1.0, 0.0, 0.0],
            [0.0, 0.0, 1.0, 0.0],
            [0.0, 0.0, 0.0, 1.0],
        ];
        let skin = vec![identity; model.bone_count.max(1)];

        for (mode_tag, enhanced) in [("vanilla", false), ("4k", true)] {
            let view = glam::Mat4::look_at_rh(eye, hair_center, glam::Vec3::new(0.0, -1.0, 0.0));
            let proj =
                sh2_renderer::perspective_rh_reverse_z(34.0f32.to_radians(), 1.0, 20.0, 50_000.0);
            ctx.update_camera(proj * view, proj.inverse(), eye);

            let mut pool = CharacterLightPool::new();
            let spot = build_cutscene_light_uniforms(
                &mut pool,
                &CutsceneLightInput {
                    draw_env: Some(ca11_env),
                    demo_lights: &[],
                    ambient_tint: [1.0, 1.0, 1.0, 1.0],
                    base_amb_scale: 1.0,
                    is_dark_room: false,
                    cam_eye: eye,
                    actor_pos: glam::Vec3::ZERO,
                    flashlight_suppressed: false,
                },
            );
            ctx.update_spotlight(&spot);

            let (eval, quality, bgs) = if enhanced {
                (
                    &ca_eval_enh,
                    FogQuality::ModernVolumetric,
                    k4_bgs.as_slice(),
                )
            } else {
                (&ca_eval_van, FogQuality::ClassicPs2, van_bgs.as_slice())
            };
            let mut fog_u = FogUniforms::from_room_evaluation(eval, quality, false);
            fog_u.screen_fog_uv = [0.5, 0.5, 0.125, 32.0 / 128.0];
            ctx.update_fog(&fog_u);

            let draw = [(&gpu_mesh, skin.as_slice(), Some(bgs))];
            ctx.update_fog_particles(&[]);
            ctx.render_scene(None, None, &draw);
            let base_rgba = readback_ldr_rgba8(&ctx);

            ctx.update_fog_particles(&fog_billboards);
            ctx.render_scene(None, None, &draw);
            let fog_rgba = readback_ldr_rgba8(&ctx);

            save_ppm_if_requested(
                png_dir.as_deref(),
                &format!("sh2_206_{tag}_hair_{mode_tag}"),
                512,
                512,
                &fog_rgba,
            );

            // Verify hair ROI is present and 3D fog billboard behind head does not bleed through
            // hair pixels (even on Maria `tid=1247` where 96.2% of texels have `alpha <= 254`).
            let mean_hair_luma = mean_luma_in_rect(&base_rgba, 512, 180, 160, 330, 310);
            let (hair_px, bled_px) = count_fog_bleed_pixels(
                &base_rgba,
                &fog_rgba,
                512,
                [160, 140, 350, 330],
                mean_hair_luma.min(130.0),
                8.0,
            );
            assert!(
                hair_px > 500,
                "{tag}/{mode_tag}: expected substantial hair pixels in center ROI, got {hair_px}"
            );
            assert_eq!(
                bled_px, 0,
                "{tag}/{mode_tag}: 3D fog billboard behind {tag} bled through {bled_px}/{hair_px} hair pixels"
            );
        }
    }
}
