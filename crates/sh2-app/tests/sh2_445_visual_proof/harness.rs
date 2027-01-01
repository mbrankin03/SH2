//! Shared headless GPU render & asset harness for `SH2-445` visual proofs.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use glam::{Mat4, Vec3};
use sh2_assets::formats::anm::{
    compute_bind_locals, compute_skin_matrices_with_inv, evaluate_pose, parse_anm, AnimationFile,
};
use sh2_assets::formats::kg::{companion_shadow_kg1_path, parse_kg1, KgFile};
use sh2_assets::formats::map::{parse_map, MapFile};
use sh2_assets::formats::mdls::{parse_mdl, ModelFile};
use sh2_assets::AssetPathResolver;
use sh2_renderer::skeletal::{dilate_transparent_border_rgb, GpuSkeletalMesh, SkeletalVertex};
use sh2_renderer::{prepare_map_texture_cpu, GpuMap, RenderContext};

pub(crate) fn proof_out_dir() -> Option<PathBuf> {
    std::env::var_os("SH2_445_PROOF_DIR")
        .map(PathBuf::from)
        .inspect(|p| {
            let _ = std::fs::create_dir_all(p);
        })
}

pub(crate) fn save_png(dir: &Path, name: &str, w: u32, h: u32, rgba: &[u8]) {
    std::fs::create_dir_all(dir).expect("create SH2-445 proof dir");
    image::RgbaImage::from_raw(w, h, rgba.to_vec())
        .expect("valid rgba")
        .save(dir.join(name))
        .expect("save png");
}

pub(crate) fn readback_ldr(ctx: &RenderContext) -> Vec<u8> {
    let (w, h) = (ctx.config.width, ctx.config.height);
    let unpadded = w * 4;
    let padded = unpadded.div_ceil(256) * 256;
    let buf = ctx.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("SH2-445 Readback"),
        size: u64::from(padded * h),
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut enc = ctx
        .device
        .create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("SH2-445 Readback Enc"),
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
                rows_per_image: Some(h),
            },
        },
        wgpu::Extent3d {
            width: w,
            height: h,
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
    rx.recv().expect("recv").expect("map");
    let mapped = slice.get_mapped_range().expect("mapped range");
    let mut out = vec![0u8; (unpadded * h) as usize];
    for row in 0..h as usize {
        out[row * unpadded as usize..(row + 1) * unpadded as usize].copy_from_slice(
            &mapped[row * padded as usize..row * padded as usize + unpadded as usize],
        );
    }
    drop(mapped);
    buf.unmap();
    out
}

pub(crate) fn stitch_h(w: u32, h: u32, panels: &[&[u8]]) -> Vec<u8> {
    let tw = w * panels.len() as u32;
    let mut out = vec![0u8; (tw * h * 4) as usize];
    let rb = (w * 4) as usize;
    for y in 0..h as usize {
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

pub(crate) struct LoadedRig {
    pub(crate) mdl: ModelFile,
    pub(crate) anm: AnimationFile,
    pub(crate) kg1: Option<KgFile>,
    pub(crate) bind: Vec<[[f32; 4]; 4]>,
    pub(crate) gpu: GpuSkeletalMesh,
    pub(crate) bgs: Vec<Arc<wgpu::BindGroup>>,
}

pub(crate) fn load_rig(
    ctx: &RenderContext,
    resolver: &AssetPathResolver,
    mdl_rel: &str,
    anm_rel: &str,
    kg_rel: Option<&str>,
) -> LoadedRig {
    let data = &resolver.data_dir;
    let mdl = parse_mdl(&std::fs::read(data.join(mdl_rel)).expect("read mdl")).expect("parse mdl");
    let anm = parse_anm(
        &std::fs::read(data.join(anm_rel)).expect("read anm"),
        mdl.bone_count,
        &mdl.parents,
    )
    .expect("parse anm");
    let kg1 = kg_rel
        .or_else(|| companion_shadow_kg1_path(&format!("data/{mdl_rel}")))
        .and_then(|rel| {
            let trimmed = rel.strip_prefix("data/").unwrap_or(rel);
            let p = data.join(trimmed);
            let bytes = std::fs::read(p).ok()?;
            if bytes.is_empty() {
                return None;
            }
            parse_kg1(&bytes).ok()
        });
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
        kg1,
        bind,
        gpu,
        bgs,
    }
}

pub(crate) fn write_unwelded_vertices(ctx: &RenderContext, rig: &LoadedRig) {
    let raw_verts: Vec<SkeletalVertex> = rig
        .mdl
        .vertices
        .positions
        .iter()
        .enumerate()
        .map(|(i, &pos)| {
            let b = rig.mdl.vertices.bone_indices[i];
            SkeletalVertex {
                position: pos,
                _pad0: 0.0,
                normal: rig.mdl.vertices.normals[i],
                _pad1: 0.0,
                uv: rig.mdl.vertices.uvs[i],
                bone_indices: [b[0] as u32, b[1] as u32, b[2] as u32, b[3] as u32],
                weights: rig.mdl.vertices.weights[i],
            }
        })
        .collect();
    ctx.queue
        .write_buffer(&rig.gpu.vertex_buffer, 0, bytemuck::cast_slice(&raw_verts));
}

pub(crate) fn world_row_major(pos: Vec3, yaw_rad: f32) -> [[f32; 4]; 4] {
    let (s, c) = yaw_rad.sin_cos();
    [
        [c, 0.0, s, pos.x],
        [0.0, 1.0, 0.0, pos.y],
        [-s, 0.0, c, pos.z],
        [0.0, 0.0, 0.0, 1.0],
    ]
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

pub(crate) type Mat4List = Vec<[[f32; 4]; 4]>;

pub(crate) fn skin_and_world_bones(
    rig: &LoadedRig,
    frame_idx: usize,
    pos: Vec3,
    yaw_rad: f32,
) -> (Mat4List, Mat4List) {
    let fi = frame_idx.min(rig.anm.frames.len().saturating_sub(1));
    let pose = evaluate_pose(&rig.mdl.parents, &rig.bind, &rig.anm.frames[fi]);
    let mut skin = compute_skin_matrices_with_inv(&pose, &rig.mdl.inv_initial_matrices);
    let world_rm = world_row_major(pos, yaw_rad);
    for m in &mut skin {
        *m = mul_row_major(&world_rm, m);
    }
    let world_col = Mat4::from_cols_array_2d(&world_rm).transpose();
    let bones_col = pose
        .iter()
        .map(|local_row| {
            let local_col = Mat4::from_cols_array_2d(local_row).transpose();
            (world_col * local_col).to_cols_array_2d()
        })
        .collect();
    (skin, bones_col)
}

pub(crate) fn bone_world_translation(bones_col: &[[[f32; 4]; 4]], idx: usize) -> Vec3 {
    let m = bones_col.get(idx).copied().unwrap_or(bones_col[0]);
    Vec3::new(m[3][0], m[3][1], m[3][2])
}

pub(crate) fn room_fill_spotlight(
    pos: Vec3,
    dir: Vec3,
    color_outer: [f32; 4],
    fill_rgb: [f32; 3],
    ambient: f32,
) -> sh2_renderer::light::SpotlightUniforms {
    sh2_renderer::light::SpotlightUniforms {
        position: [pos.x, pos.y, pos.z, 1.0],
        direction_inner: [dir.x, dir.y, dir.z, 0.85],
        color_outer,
        ambient_tint: [1.0, 1.0, 1.0, 1.0],
        char_global_ambient: [ambient, ambient, ambient, 1.0],
        ps2_falloff_params: [0.0, 1.0, 0.0, 1.0],
        parallel_dirs: [
            [-0.25, 0.88, -0.4, 1.0],
            [0.35, 0.72, 0.59, 1.0],
            [0.0, 0.0, 0.0, 0.0],
        ],
        parallel_colors: [
            [fill_rgb[0], fill_rgb[1], fill_rgb[2], 1.0],
            [
                fill_rgb[0] * 0.45,
                fill_rgb[1] * 0.45,
                fill_rgb[2] * 0.45,
                1.0,
            ],
            [0.0, 0.0, 0.0, 0.0],
        ],
        ..Default::default()
    }
}

pub(crate) fn build_weapon_matrices(
    hand_world_col: &[[f32; 4]; 4],
    wp_rig: &LoadedRig,
) -> (Mat4List, Mat4List) {
    let hand_mat = Mat4::from_cols_array_2d(hand_world_col);
    let mut wp_bones = Vec::with_capacity(wp_rig.mdl.bone_count);
    for (i, &p) in wp_rig.mdl.parents.iter().enumerate() {
        let local_col = Mat4::from_cols_array_2d(&wp_rig.bind[i]).transpose();
        let world_col = if p == 255 || usize::from(p) >= wp_bones.len() {
            hand_mat
        } else {
            Mat4::from_cols_array_2d(&wp_bones[usize::from(p)]) * local_col
        };
        wp_bones.push(world_col.to_cols_array_2d());
    }
    let skin = wp_bones
        .iter()
        .enumerate()
        .map(|(i, m_col)| {
            let m = Mat4::from_cols_array_2d(m_col);
            let inv = Mat4::from_cols_array_2d(&wp_rig.mdl.inv_initial_matrices[i]).transpose();
            (m * inv).transpose().to_cols_array_2d()
        })
        .collect();
    (skin, wp_bones)
}
