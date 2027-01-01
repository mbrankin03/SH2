//! Shared headless GPU render & asset-loading harness for `SH2-416` visual proofs.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use glam::{Mat4, Vec3};
use sh2_assets::formats::anm::{
    compute_bind_locals, compute_skin_matrices_with_inv, evaluate_pose, mat4_mul, parse_anm,
    AnimationFile,
};
use sh2_assets::formats::mdls::{parse_mdl, ModelFile};
use sh2_assets::AssetPathResolver;
use sh2_renderer::fog::FogUniforms;
use sh2_renderer::light::SpotlightUniforms;
use sh2_renderer::post::PostUniforms;
use sh2_renderer::skeletal::{dilate_transparent_border_rgb, GpuSkeletalMesh};
use sh2_renderer::{perspective_rh_reverse_z, RenderContext};

pub(crate) const DT_60HZ: f32 = 1.0 / 60.0;

pub(crate) fn proof_out_dir() -> Option<PathBuf> {
    std::env::var_os("SH2_416_PROOF_DIR").map(PathBuf::from)
}

pub(crate) fn save_png(path: &Path, w: u32, h: u32, rgba: &[u8]) {
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let img = image::RgbaImage::from_raw(w, h, rgba.to_vec()).expect("valid rgba");
    img.save(path).expect("save png");
}

pub(crate) fn readback_rgba(ctx: &RenderContext) -> Vec<u8> {
    let (w, h) = (ctx.config.width, ctx.config.height);
    let unpadded = w * 4;
    let padded = unpadded.div_ceil(256) * 256;
    let staging = ctx.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("SH2-416 Proof Readback"),
        size: u64::from(padded * h),
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut enc = ctx
        .device
        .create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("SH2-416 Proof Enc"),
        });
    enc.copy_texture_to_buffer(
        wgpu::TexelCopyTextureInfo {
            texture: &ctx.ldr_output_texture,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        wgpu::TexelCopyBufferInfo {
            buffer: &staging,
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
    let slice = staging.slice(..);
    let (tx, rx) = std::sync::mpsc::channel();
    slice.map_async(wgpu::MapMode::Read, move |r| {
        let _ = tx.send(r);
    });
    let _ = ctx.device.poll(wgpu::PollType::wait_indefinitely());
    rx.recv().unwrap().unwrap();
    let mapped = slice.get_mapped_range().expect("mapped range");
    let mut out = vec![0u8; (unpadded * h) as usize];
    for row in 0..h as usize {
        out[row * unpadded as usize..(row + 1) * unpadded as usize].copy_from_slice(
            &mapped[row * padded as usize..row * padded as usize + unpadded as usize],
        );
    }
    drop(mapped);
    staging.unmap();
    out
}

pub(crate) struct CompiledChr {
    pub(crate) mdl: ModelFile,
    pub(crate) bind: Vec<[[f32; 4]; 4]>,
    pub(crate) gpu: GpuSkeletalMesh,
    pub(crate) bgs: Vec<Arc<wgpu::BindGroup>>,
    pub(crate) anm: AnimationFile,
}

pub(crate) fn load_chr(
    ctx: &RenderContext,
    resolver: &AssetPathResolver,
    mdl_rel: &str,
    anm_rel: &str,
) -> CompiledChr {
    let mdl = parse_mdl(&std::fs::read(resolver.game_root.join(mdl_rel)).unwrap()).unwrap();
    let anm = parse_anm(
        &std::fs::read(resolver.game_root.join(anm_rel)).unwrap(),
        mdl.bone_count,
        &mdl.parents,
    )
    .unwrap();
    let bind = compute_bind_locals(&mdl.parents, &mdl.initial_matrices);
    let mut gpu = ctx.compile_skeletal_mesh(&mdl);
    let mut tids: Vec<u16> = mdl.primitives.iter().map(|p| p.texture_index).collect();
    tids.sort_unstable();
    tids.dedup();
    let mut bgs = Vec::with_capacity(tids.len());
    for &raw in &tids {
        if let Some(tex) = mdl.textures.get(&u32::from(raw)) {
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
        if let Ok(slot) = tids.binary_search(&pr.texture_index) {
            pr.texture_index = slot as u16;
        }
    }
    CompiledChr {
        mdl,
        bind,
        gpu,
        bgs,
        anm,
    }
}

pub(crate) fn skin_chr(chr: &CompiledChr, frame: usize, pos: Vec3, yaw: f32) -> Vec<[[f32; 4]; 4]> {
    let clamped = frame.min(chr.anm.frames.len().saturating_sub(1));
    let pose = evaluate_pose(&chr.mdl.parents, &chr.bind, &chr.anm.frames[clamped]);
    let (s, c) = yaw.sin_cos();
    let wm = [
        [c, 0.0, s, pos.x],
        [0.0, 1.0, 0.0, pos.y],
        [-s, 0.0, c, pos.z],
        [0.0, 0.0, 0.0, 1.0],
    ];
    compute_skin_matrices_with_inv(&pose, &chr.mdl.inv_initial_matrices)
        .iter()
        .map(|m| mat4_mul(wm, *m))
        .collect()
}

pub(crate) fn setup_cam(ctx: &RenderContext, eye: Vec3, target: Vec3, fog_rgb: [f32; 3]) {
    let view = Mat4::look_at_rh(eye, target, Vec3::NEG_Y);
    let proj = perspective_rh_reverse_z(
        52.0_f32.to_radians(),
        ctx.config.width as f32 / ctx.config.height as f32,
        10.0,
        50_000.0,
    );
    ctx.update_fog(&FogUniforms {
        fog_color: [fog_rgb[0], fog_rgb[1], fog_rgb[2], 1.0],
        ..Default::default()
    });
    ctx.update_post(&PostUniforms {
        grain_intensity: 0.0,
        motion_blur_strength: 0.0,
        ..Default::default()
    });
    ctx.update_camera_with_mode(proj * view, proj.inverse(), eye, 3.0);
    let dir = (target - eye).normalize_or_zero();
    ctx.update_spotlight(&SpotlightUniforms {
        position: [eye.x, eye.y, eye.z, 1.0],
        direction_inner: [dir.x, dir.y, dir.z, 0.85],
        color_outer: [2.2, 2.1, 2.0, 0.45],
        ambient_tint: [1.15, 1.1, 1.05, 1.0],
        ..Default::default()
    });
}
