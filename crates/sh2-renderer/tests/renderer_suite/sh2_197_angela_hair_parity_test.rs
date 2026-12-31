//! Layer 3 & Layer 4 parity regression tests for SH2-197:
//! Angela's hair (`agl.mdl`) front-bangs screen-fog continuity and mid/far graveyard fog parity
//! in `haka_agl.dds` (`ca11.map`).
//!
//! Ground-truth citations:
//! - `SLUS_202.28` `sh2gfw_Set_DepthFog` (`0x00175df0`), `sh2_Model_MakeMatrixParams`
//!   (`0x001281d0`), `SortEnvPrim` (`0x00128550`, `envpacketdata$970` `0x002a9580`),
//!   `Model3DrawVu0Parts` (`0x0012bd50`), `fog_view_screen_fog` (`0x0016c1c0`, `Fog/fog.c:2635-2711`).
//! - `sh2pc.exe` `FUN_00458b80` (`0x00458b80`), `FUN_00487210` (`0x00487210`,
//!   `sh2pc_00480000.c:4354-4366, 5817-5819`), `FUN_00503800` (`0x00503800`, `D3DRS_FOGENABLE = 1`).

use std::path::PathBuf;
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
use sh2_renderer::fog::{FogUniforms, ScreenFogPipeline};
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
        label: Some("SH2-197 Readback"),
        size: u64::from(bytes_per_row * h),
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut encoder = ctx
        .device
        .create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("SH2-197 Readback Encoder"),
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

fn write_ppm(path: &std::path::Path, w: u32, h: u32, rgba: &[u8]) {
    let mut buf = Vec::with_capacity((w * h * 3) as usize + 32);
    buf.extend_from_slice(format!("P6\n{w} {h}\n255\n").as_bytes());
    for px in rgba.as_chunks::<4>().0 {
        buf.extend_from_slice(&px[..3]);
    }
    std::fs::write(path, buf).expect("write ppm");
}

fn build_chr_texture_bgs(
    ctx: &RenderContext,
    model: &ModelFile,
    tex_loader: Option<&TextureLoader>,
) -> (
    Vec<Arc<wgpu::BindGroup>>,
    std::collections::HashMap<u32, u16>,
) {
    let mut bgs: Vec<Arc<wgpu::BindGroup>> = Vec::new();
    let mut tid_to_slot = std::collections::HashMap::new();
    let mut tids: Vec<u32> = model.textures.keys().copied().collect();
    tids.sort_unstable();
    for tid in tids {
        let tex = &model.textures[&tid];
        let mut van_rgba = tex.to_rgba().expect("decode vanilla chr texture");
        let van_min_alpha = van_rgba
            .as_chunks::<4>()
            .0
            .iter()
            .map(|p| p[3])
            .min()
            .unwrap_or(255);
        let bg = if let Some(mut dec) =
            tex_loader.and_then(|tl| tl.load_4k_chr_texture_override(tid))
        {
            if van_min_alpha > 0 {
                for px in dec.rgba.as_chunks_mut::<4>().0 {
                    px[3] = px[3].max(van_min_alpha);
                }
            }
            if van_min_alpha == 0 {
                refine_4k_chr_texture_from_sources(
                    tex.width as u32,
                    tex.height as u32,
                    &van_rgba,
                    None,
                    dec.width as u32,
                    dec.height as u32,
                    &mut dec.rgba,
                );
            }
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

fn pixel_luma(rgba: &[u8], w: u32, x: u32, y: u32) -> f32 {
    let idx = ((y * w + x) * 4) as usize;
    0.299 * f32::from(rgba[idx])
        + 0.587 * f32::from(rgba[idx + 1])
        + 0.114 * f32::from(rgba[idx + 2])
}

fn count_dark_pixels_in_rect(
    rgba: &[u8],
    w: u32,
    x0: u32,
    y0: u32,
    x1: u32,
    y1: u32,
    max_luma: f32,
) -> usize {
    let mut count = 0usize;
    for y in y0..y1 {
        for x in x0..x1 {
            if pixel_luma(rgba, w, x, y) <= max_luma {
                count += 1;
            }
        }
    }
    count
}

#[test]
fn sh2_197_skeletal_depth_fog_uses_ps2_0_to_1_hardware_clamp() {
    let src = SkeletalPipeline::WGSL_SKINNING_SHADER;
    assert!(
        src.contains("let shifted_z = view_z + max(0.0, fog.modern_fog_params.x);")
            && src.contains(
                "base_curve = clamp(persp_fa / max(shifted_z, 1e-4) + persp_fb, 0.0, 1.0);"
            ),
        "apply_skeletal_depth_fog must clamp hyperbolic depth fog to [0.0, 1.0] matching sh2gfw_Set_DepthFog (0x00175df0) / FUN_00458b80 (0x00458b80)"
    );
    assert!(
        !src.contains("clamp(persp_fa / max(shifted_z, 1e-4) + persp_fb, fog_min, fog_max)"),
        "apply_skeletal_depth_fog must not cap far fog at fog_max or floor close fog at fog_min"
    );
}

#[test]
fn sh2_197_screen_fog_pipeline_decoupled_from_depth_fog_compute() {
    let screen_src = ScreenFogPipeline::WGSL_SHADER;
    assert!(
        screen_src.contains("fog.screen_fog_uv.xy + (in.uv - vec2<f32>(0.5)) * (half_span * 2.0)"),
        "ScreenFogPipeline must evaluate fog_view_screen_fog (0x0016c1c0)"
    );
    assert!(
        screen_src.contains("return vec4<f32>(screen_fog_rgb, screen_blend);"),
        "ScreenFogPipeline must output alpha-blended screen fog"
    );
}

#[test]
fn sh2_197_angela_bangs_closeup_and_midfar_fog_parity_vanilla_and_enhanced() {
    let Some(root) = game_root() else {
        return;
    };
    let out_dir = std::env::var("SH2_PREVIEW_OUT").ok().map(PathBuf::from);
    if let Some(ref d) = out_dir {
        let _ = std::fs::create_dir_all(d);
    }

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

    // Pose Angela at frame 1400 (front-facing graveyard conversation shot)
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

    // Compute world-space center of prim[17] (front bangs)
    let mut sum = glam::Vec3::ZERO;
    let mut cnt = 0.0f32;
    for &[a, b, c] in &model.primitive_triangles(17) {
        for vi in [a as usize, b as usize, c as usize] {
            let p = morphed[vi];
            let bi = model.vertices.bone_indices[vi][0] as usize;
            let m = skin[bi];
            let wx = m[0][0] * p[0] + m[0][1] * p[1] + m[0][2] * p[2] + m[0][3];
            let wy = m[1][0] * p[0] + m[1][1] * p[1] + m[1][2] * p[2] + m[1][3];
            let wz = m[2][0] * p[0] + m[2][1] * p[1] + m[2][2] * p[2] + m[2][3];
            sum += glam::Vec3::new(wx, wy, wz);
            cnt += 1.0;
        }
    }
    let bangs_center = sum / cnt.max(1.0);
    let base_dir = player.camera.eye - bangs_center;
    let base_xz = glam::Vec3::new(base_dir.x, 0.0, base_dir.z).normalize();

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

    let render_shot = |tag: &str, dist_mm: f32, angle_deg: f32, enhanced: bool| -> Vec<u8> {
        let rad = angle_deg.to_radians();
        let dir = glam::Vec3::new(
            base_xz.x * rad.cos() - base_xz.z * rad.sin(),
            0.0,
            base_xz.x * rad.sin() + base_xz.z * rad.cos(),
        );
        let eye = bangs_center + dir * dist_mm;
        let view = glam::Mat4::look_at_rh(eye, bangs_center, glam::Vec3::new(0.0, -1.0, 0.0));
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
                dark_trim: 0.0,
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
        // Active `fog_view_screen_fog` (`SLUS_202.28` `0x0016c1c0`: `(128 * 128) >> 9 = 32 / 128`)
        fog_u.screen_fog_uv = [0.5, 0.5, 0.125, 32.0 / 128.0];
        ctx.update_fog(&fog_u);

        let draw = [(&gpu_mesh, skin.as_slice(), Some(bgs))];
        ctx.render_scene(Some(&gpu_map), Some(&map_tex_bgs), &draw);
        let rgba = readback_ldr_rgba8(&ctx);
        if let Some(ref d) = out_dir {
            write_ppm(&d.join(format!("{tag}.ppm")), 640, 360, &rgba);
        }
        rgba
    };

    // 1. Close-up front bangs (480 mm) in Vanilla PS2 & Enhanced 4K:
    //    Before SH2-197, `Opaque`/`TransparentCore` hair received `screen_fog` (luma ~60-75)
    //    while `TransparentFringeFogged` hair received ZERO `screen_fog` (luma ~5-15), creating a
    //    bright gray patch and pitch-black fringe discontinuity across her bangs.
    //    After SH2-197, `ScreenFogPipeline` composites uniformly over both, so no pitch-black
    //    (`luma <= 18.0`) unfogged fringe pixels cut through the screen-fogged hair!
    let closeup_front_van = render_shot("sh2_197_closeup_front_van", 480.0, 0.0, false);
    let closeup_right30_van = render_shot("sh2_197_closeup_right30_van", 480.0, -30.0, false);
    let closeup_front_enh = render_shot("sh2_197_closeup_front_enh", 480.0, 0.0, true);
    let _ = closeup_right30_van;

    // With `D3DTOP_MODULATE2X` RGB tint (`fog.fog_color.rgb * 2.0`, `SH2-284`), `ca11`'s
    // `fog_color` (`~100/255 * 2.0 ≈ 0.78`) tints screen-fogged bangs slightly darker than
    // untinted greyscale (`1.0`), so verify 0 pitch-black unfogged fringe holes (`luma <= 10.0`).
    let unfogged_black_bangs_van =
        count_dark_pixels_in_rect(&closeup_front_van, 640, 250, 130, 390, 240, 10.0);
    assert_eq!(
        unfogged_black_bangs_van, 0,
        "Close-up Vanilla PS2 bangs under active screen fog must have 0 pitch-black unfogged fringe pixels (got {unfogged_black_bangs_van})"
    );
    // In Enhanced mode (`ModernVolumetric`), `screen_blend = screen_fog_alpha` (`SH2-429`,
    // matching `SLUS_202.28` `fog_view_screen_fog` `0x0016c1c0` vertex alpha), so we verify zero
    // near-black (`luma <= 8.0`) unfogged cutout holes in her bangs.
    let unfogged_black_bangs_enh =
        count_dark_pixels_in_rect(&closeup_front_enh, 640, 250, 130, 390, 240, 8.0);
    assert_eq!(
        unfogged_black_bangs_enh, 0,
        "Close-up Enhanced 4K bangs under active screen fog must have 0 unfogged near-black fringe pixels (got {unfogged_black_bangs_enh})"
    );

    // 2. Mid-range (4200 mm) front & behind shots for visual inspection
    let _mid_front_van = render_shot("sh2_197_mid_4200_front_van", 4200.0, 0.0, false);
    let _mid_behind_van = render_shot("sh2_197_mid_4200_behind_van", 4200.0, 180.0, false);

    // 3. Far-range (5500 mm) front & behind shots in Vanilla PS2 & Enhanced:
    //    Before SH2-197, `TransparentFringeFogged` capped at `fog_max` and skipped `screen_fog`,
    //    leaving a dark floating horseshoe of hair cutting through the graveyard fog.
    //    After SH2-197, Angela's hair fades cleanly into the fog with 0 dark silhouette pixels!
    let far_front_van = render_shot("sh2_197_far_5500_front_van", 5500.0, 0.0, false);
    let far_behind_van = render_shot("sh2_197_far_5500_behind_van", 5500.0, 180.0, false);
    let far_front_enh = render_shot("sh2_197_far_5500_front_enh", 5500.0, 0.0, true);

    let bg_luma_front = pixel_luma(&far_front_van, 640, 100, 100);
    let far_front_dark = count_dark_pixels_in_rect(
        &far_front_van,
        640,
        280,
        140,
        360,
        220,
        bg_luma_front - 18.0,
    );
    assert_eq!(
        far_front_dark, 0,
        "Far-range front Angela hair at 5500 mm must fade into graveyard fog without dark silhouette (bg_luma={bg_luma_front:.1}, dark_px={far_front_dark})"
    );

    let bg_luma_behind = pixel_luma(&far_behind_van, 640, 100, 100);
    let far_behind_dark = count_dark_pixels_in_rect(
        &far_behind_van,
        640,
        280,
        140,
        360,
        220,
        bg_luma_behind - 18.0,
    );
    assert_eq!(
        far_behind_dark, 0,
        "Far-range behind Angela hair at 5500 mm must fade into graveyard fog without dark silhouette (bg_luma={bg_luma_behind:.1}, dark_px={far_behind_dark})"
    );

    let bg_luma_enh = pixel_luma(&far_front_enh, 640, 100, 100);
    let far_enh_dark =
        count_dark_pixels_in_rect(&far_front_enh, 640, 280, 140, 360, 220, bg_luma_enh - 18.0);
    assert_eq!(
        far_enh_dark, 0,
        "Far-range Enhanced Angela hair at 5500 mm must fade into graveyard fog without dark silhouette (bg_luma={bg_luma_enh:.1}, dark_px={far_enh_dark})"
    );
}
