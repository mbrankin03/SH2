//! Shared headless GPU render & asset harness for `SH2-427` Layer 4 visual proof.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use glam::{Mat4, Vec3};
use sh2_assets::formats::anm::{
    compute_bind_locals, compute_skin_matrices_with_inv, evaluate_pose, parse_anm, AnimationFile,
};
use sh2_assets::formats::demo::parse_demo_dds;
use sh2_assets::formats::map::{parse_map, MapFile};
use sh2_assets::formats::mdls::{parse_mdl, ModelFile};
use sh2_core::cutscene::{
    find_drama_demo_by_id, should_cull_parked_offscreen_actor, DramaDemoPlayer,
};
use sh2_core::{authored_4x3_fov_radians, CutsceneWidescreenMode, STANDARD_16X9_ASPECT};
use sh2_renderer::fog::FogUniforms;
use sh2_renderer::light::SpotlightUniforms;
use sh2_renderer::post::PostUniforms;
use sh2_renderer::skeletal::{dilate_transparent_border_rgb, GpuSkeletalMesh};
use sh2_renderer::{
    perspective_rh_reverse_z, prepare_map_texture_cpu, GpuMap, RenderContext, SkeletalDrawItem,
};

pub(crate) const W: u32 = 640;
pub(crate) const H: u32 = 360;

pub(crate) fn proof_out_dir() -> Option<PathBuf> {
    std::env::var_os("SH2_427_PROOF_DIR").map(PathBuf::from)
}

pub(crate) fn retail_data_dir() -> Option<PathBuf> {
    [
        PathBuf::from("Silent-Hill-2-Restless-Dreams_Win_EN_Full-Rip/Silent Hill 2/data"),
        PathBuf::from("../../Silent-Hill-2-Restless-Dreams_Win_EN_Full-Rip/Silent Hill 2/data"),
    ]
    .into_iter()
    .find(|p| p.join("bg/ps/ps189.map").is_file() && p.join("bg/hp/hp170.map").is_file())
}

pub(crate) struct LoadedRig {
    pub(crate) mdl: ModelFile,
    pub(crate) anm: AnimationFile,
    pub(crate) bind: Vec<[[f32; 4]; 4]>,
    pub(crate) gpu: GpuSkeletalMesh,
    pub(crate) bgs: Vec<Arc<wgpu::BindGroup>>,
}

pub(crate) fn load_rig(
    ctx: &RenderContext,
    data: &Path,
    mdl_rel: &str,
    anm_rel: &str,
) -> LoadedRig {
    let mdl = parse_mdl(&std::fs::read(data.join(mdl_rel)).expect("read mdl")).expect("parse mdl");
    let anm = parse_anm(
        &std::fs::read(data.join(anm_rel)).expect("read anm"),
        mdl.bone_count,
        &mdl.parents,
    )
    .expect("parse anm");
    let bind = compute_bind_locals(&mdl.parents, &mdl.initial_matrices);
    let mut gpu = ctx.compile_skeletal_mesh(&mdl);
    let mut unique_tids: Vec<u16> = mdl.primitives.iter().map(|p| p.texture_index).collect();
    unique_tids.sort_unstable();
    unique_tids.dedup();
    let mut bgs = Vec::with_capacity(unique_tids.len());
    for &raw in &unique_tids {
        let tid = u32::from(raw);
        if let Some(tex) = mdl.textures.get(&tid) {
            if let Ok(mut rgba) = tex.to_rgba() {
                dilate_transparent_border_rgb(tex.width as u32, tex.height as u32, &mut rgba, 2);
                bgs.push(ctx.create_texture_bind_group(
                    tex.width as u32,
                    tex.height as u32,
                    &rgba,
                    None,
                ));
                continue;
            }
        }
        bgs.push(Arc::clone(&ctx.default_texture_bind_group));
    }
    for pr in &mut gpu.primitives {
        if let Ok(slot) = unique_tids.binary_search(&pr.texture_index) {
            pr.texture_index = slot as u16;
        }
    }
    LoadedRig {
        mdl,
        anm,
        bind,
        gpu,
        bgs,
    }
}

pub(crate) fn build_map_gpu(
    ctx: &RenderContext,
    data: &Path,
    map_rel: &str,
    name: &str,
) -> (GpuMap, Vec<Arc<wgpu::BindGroup>>) {
    let map: MapFile =
        parse_map(&std::fs::read(data.join(map_rel)).expect("read map"), name).expect("parse map");
    let gpu = GpuMap::from_map(&ctx.device, &map);
    let mut cache: HashMap<u32, Arc<wgpu::BindGroup>> = HashMap::new();
    for mat in &map.materials {
        let tid = u32::from(mat.texture_id);
        if tid != 0 && !cache.contains_key(&tid) {
            if let Some(tex) = map.textures.get(&tid) {
                if let Ok(rgba) = tex.to_rgba() {
                    let (wu, wv) = map.texture_uv_wrap_axes(tid);
                    let prep = prepare_map_texture_cpu(
                        tex.width as u32,
                        tex.height as u32,
                        &rgba,
                        ctx.supports_bc_compression(),
                    );
                    cache.insert(
                        tid,
                        ctx.upload_prepared_texture_bind_group_with_wrap(&prep, wu, wv, None),
                    );
                }
            }
        }
    }
    let bgs = map
        .materials
        .iter()
        .map(|m| {
            cache
                .get(&u32::from(m.texture_id))
                .cloned()
                .unwrap_or_else(|| Arc::clone(&ctx.default_texture_bind_group))
        })
        .collect();
    (gpu, bgs)
}

fn mul_row_major(a: &[[f32; 4]; 4], b: &[[f32; 4]; 4]) -> [[f32; 4]; 4] {
    let mut out = [[0.0f32; 4]; 4];
    for r in 0..4 {
        for c in 0..4 {
            out[r][c] =
                a[r][0] * b[0][c] + a[r][1] * b[1][c] + a[r][2] * b[2][c] + a[r][3] * b[3][c];
        }
    }
    out
}

pub(crate) fn skin_rig(
    rig: &LoadedRig,
    frame_idx: usize,
    world_rm: [[f32; 4]; 4],
) -> Vec<[[f32; 4]; 4]> {
    let fi = frame_idx.min(rig.anm.frames.len().saturating_sub(1));
    let pose = evaluate_pose(&rig.mdl.parents, &rig.bind, &rig.anm.frames[fi]);
    let mut skin = compute_skin_matrices_with_inv(&pose, &rig.mdl.inv_initial_matrices);
    for m in &mut skin {
        *m = mul_row_major(&world_rm, m);
    }
    skin
}

pub(crate) fn set_cam(ctx: &RenderContext, eye: Vec3, target: Vec3, fov_rad: f32) {
    let view = Mat4::look_at_rh(eye, target, Vec3::NEG_Y);
    let proj = perspective_rh_reverse_z(fov_rad, W as f32 / H as f32, 20.0, 40_000.0);
    ctx.update_fog(&FogUniforms {
        fog_color: [0.06, 0.07, 0.07, 1.0],
        ..Default::default()
    });
    ctx.update_post(&PostUniforms {
        grain_intensity: 0.0,
        motion_blur_strength: 0.0,
        flags: 0,
        ..Default::default()
    });
    ctx.update_camera_with_mode(proj * view, proj.inverse(), eye, 3.0);
    let dir = (target - eye).normalize_or_zero();
    ctx.update_spotlight(&SpotlightUniforms {
        position: [eye.x, eye.y - 400.0, eye.z, 1.0],
        direction_inner: [dir.x, dir.y, dir.z, 0.65],
        color_outer: [2.2, 2.1, 2.0, 0.25],
        ambient_tint: [1.35, 1.35, 1.35, 1.0],
        ..Default::default()
    });
}

fn apply_black_fade(rgba: &mut [u8], black_alpha: f32) {
    let keep = (1.0 - black_alpha.clamp(0.0, 1.0)).clamp(0.0, 1.0);
    for px in rgba.as_chunks_mut::<4>().0 {
        px[0] = (f32::from(px[0]) * keep).round() as u8;
        px[1] = (f32::from(px[1]) * keep).round() as u8;
        px[2] = (f32::from(px[2]) * keep).round() as u8;
    }
}

pub(crate) fn readback(ctx: &RenderContext) -> Vec<u8> {
    let unpadded = W * 4;
    let padded = unpadded.div_ceil(256) * 256;
    let buf = ctx.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("SH2-427 Readback"),
        size: u64::from(padded * H),
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut enc = ctx
        .device
        .create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("SH2-427 Enc"),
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
                bytes_per_row: Some(padded),
                rows_per_image: Some(H),
            },
        },
        wgpu::Extent3d {
            width: W,
            height: H,
            depth_or_array_layers: 1,
        },
    );
    ctx.queue.submit(Some(enc.finish()));
    let slice = buf.slice(..);
    let (tx, rx) = std::sync::mpsc::channel();
    slice.map_async(wgpu::MapMode::Read, move |r| {
        let _ = tx.send(r);
    });
    let _ = ctx.device.poll(wgpu::PollType::wait_indefinitely());
    rx.recv().unwrap().unwrap();
    let mapped = slice.get_mapped_range().expect("mapped range");
    let mut out = vec![0u8; (unpadded * H) as usize];
    for row in 0..H as usize {
        out[row * unpadded as usize..(row + 1) * unpadded as usize].copy_from_slice(
            &mapped[row * padded as usize..row * padded as usize + unpadded as usize],
        );
    }
    drop(mapped);
    buf.unmap();
    out
}

pub(crate) fn save_png(dir: &Path, name: &str, w: u32, h: u32, rgba: &[u8]) {
    std::fs::create_dir_all(dir).expect("create proof dir");
    image::RgbaImage::from_raw(w, h, rgba.to_vec())
        .expect("rgba image")
        .save(dir.join(name))
        .expect("save png");
}

pub(crate) fn stitch_h(panels: &[&[u8]]) -> Vec<u8> {
    let tw = W * panels.len() as u32;
    let mut out = vec![0u8; (tw * H * 4) as usize];
    let rb = (W * 4) as usize;
    for y in 0..H as usize {
        for (i, p) in panels.iter().enumerate() {
            let dst = y * (tw * 4) as usize + i * rb;
            out[dst..dst + rb].copy_from_slice(&p[y * rb..(y + 1) * rb]);
            if i > 0 {
                out[dst..dst + 8].copy_from_slice(&[235, 195, 70, 255, 235, 195, 70, 255]);
            }
        }
    }
    out
}

pub(crate) fn load_demo(data: &Path, id: &str) -> DramaDemoPlayer {
    let info = find_drama_demo_by_id(id).expect("demo in catalog");
    let dds = parse_demo_dds(
        &std::fs::read(data.parent().expect("game root").join(info.dds_path)).expect("read dds"),
    )
    .expect("parse dds");
    DramaDemoPlayer::new_with_widescreen(
        *info,
        dds,
        STANDARD_16X9_ASPECT,
        CutsceneWidescreenMode::UltrawideHorPlusSmartCull,
    )
}

pub(crate) fn render_demo(
    ctx: &RenderContext,
    map: (&GpuMap, &[Arc<wgpu::BindGroup>]),
    player: &mut DramaDemoPlayer,
    rigs: &HashMap<&str, LoadedRig>,
    scene_frame: f32,
    simulate_old_per_frame_cull: bool,
    black_fade_alpha: f32,
) -> Vec<u8> {
    player.seek_to_frame(scene_frame, false);
    let cam = &player.camera;
    set_cam(ctx, cam.eye, cam.interest, cam.fov_y_radians);
    let (fov_y_4x3, fov_x_4x3) =
        authored_4x3_fov_radians(player.current_state.camera_plane, player.info.fov_scale());
    let offset = Vec3::new(player.info.offset_x, 0.0, player.info.offset_z);

    let mut skins = Vec::new();
    let mut names = Vec::new();
    for actor in &player.actors {
        let nm = actor.actor_name.trim_matches('\0').trim();
        let Some(rig) = rigs.get(nm) else {
            continue;
        };
        let visible = if simulate_old_per_frame_cull {
            let idx = actor.slot_index;
            let last_pos = Vec3::from_array(player.evaluator.last.char_positions[idx]) + offset;
            let next_pos = Vec3::from_array(player.evaluator.next.char_positions[idx]) + offset;
            actor.script_visible
                && !should_cull_parked_offscreen_actor(
                    player.widescreen_mode,
                    player.viewport_aspect,
                    actor.script_visible,
                    cam.eye,
                    cam.interest,
                    cam.roll_radians,
                    fov_y_4x3,
                    fov_x_4x3,
                    actor.position,
                    last_pos,
                    next_pos,
                    actor.bounding_sphere,
                )
        } else {
            actor.visible
        };
        if !visible {
            continue;
        }
        let fi = actor.global_anm_frame(scene_frame).round().max(0.0) as usize;
        skins.push(skin_rig(rig, fi, actor.world_matrix_row_major()));
        names.push(nm.to_string());
    }
    let items: Vec<SkeletalDrawItem<'_>> = names
        .iter()
        .zip(skins.iter())
        .map(|(nm, skin)| {
            let rig = &rigs[nm.as_str()];
            (&rig.gpu, skin.as_slice(), Some(rig.bgs.as_slice()))
        })
        .collect();
    ctx.render_scene(Some(map.0), Some(map.1), &items);
    let mut rgba = readback(ctx);
    if black_fade_alpha > 0.0 {
        apply_black_fade(&mut rgba, black_fade_alpha);
    }
    rgba
}
