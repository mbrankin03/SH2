//! Deterministic unit tests for `RigidRoomTransform`, `lerp_fog_uniforms`, and lazy zero-VRAM
//! doorway portal allocation (`SH2-515`).

use std::f32::consts::{FRAC_PI_2, PI};

use glam::{Mat4, Vec3};

use crate::fog::{lerp_fog_uniforms, FogUniforms};
use crate::light::SpotlightUniforms;
use crate::pipeline::CameraUniforms;
use crate::{RenderContext, RendererConfig, RigidRoomTransform};

#[test]
fn rigid_room_transform_aligns_anchors_rotates_yaw_and_preserves_pure_translation() {
    // 1. Backwards-compatible pure translation matches legacy subtraction bit-for-bit.
    let offset = [125.0, -45_600.0, -320.5];
    let pure = RigidRoomTransform::from_translation(offset);
    assert!(pure.is_pure_translation());
    assert!(!pure.is_identity());
    assert_eq!(
        pure.matrix,
        Mat4::from_translation(Vec3::from_array(offset))
    );

    let cam = CameraUniforms {
        view_proj: Mat4::from_translation(Vec3::new(1.0, 2.0, 3.0)).to_cols_array_2d(),
        inv_proj: Mat4::IDENTITY.to_cols_array_2d(),
        cam_pos: [1000.0, -500.0, 2000.0, 1.0],
        inv_view_proj: Mat4::IDENTITY.to_cols_array_2d(),
        clip_plane: [0.0; 4],
    };
    let shifted_cam = pure.apply_to_camera(&cam);
    assert_eq!(shifted_cam.cam_pos[0], cam.cam_pos[0] - offset[0]);
    assert_eq!(shifted_cam.cam_pos[1], cam.cam_pos[1] - offset[1]);
    assert_eq!(shifted_cam.cam_pos[2], cam.cam_pos[2] - offset[2]);
    assert_eq!(shifted_cam.cam_pos[3], cam.cam_pos[3]);
    assert_eq!(
        shifted_cam.view_proj,
        (Mat4::from_cols_array_2d(&cam.view_proj)
            * Mat4::from_translation(Vec3::from_array(offset)))
        .to_cols_array_2d()
    );

    let spot = SpotlightUniforms {
        position: [1500.0, -600.0, 2500.0, 1.0],
        direction_inner: [0.0, 0.0, 1.0, 0.95],
        ..Default::default()
    };
    let shifted_spot = pure.apply_to_spotlight(&spot);
    assert_eq!(shifted_spot.position[0], spot.position[0] - offset[0]);
    assert_eq!(shifted_spot.position[1], spot.position[1] - offset[1]);
    assert_eq!(shifted_spot.position[2], spot.position[2] - offset[2]);
    assert_eq!(shifted_spot.direction_inner, spot.direction_inner);

    // 2. General rigid portal transform maps source anchor -> target anchor and rotates forward.
    let src_anchor = [41_200.0, -100.0, -8_500.0];
    let dst_anchor = [1_000.0, -100.0, 2_000.0];
    let rigid = RigidRoomTransform::align_portal_anchors(src_anchor, dst_anchor, FRAC_PI_2);
    assert!(!rigid.is_pure_translation());
    let mapped_anchor = rigid.transform_point(src_anchor);
    for i in 0..3 {
        assert!(
            (mapped_anchor[i] - dst_anchor[i]).abs() < 1e-2,
            "anchor mismatch on axis {i}: {mapped_anchor:?} vs {dst_anchor:?}"
        );
    }

    // SH2 yaw convention: fwd(0) = [0, 0, 1], fwd(+PI/2) = [1, 0, 0].
    let fwd_rot = rigid.transform_vector([0.0, 0.0, 1.0]);
    assert!((fwd_rot[0] - 1.0).abs() < 1e-5);
    assert!(fwd_rot[1].abs() < 1e-5);
    assert!(fwd_rot[2].abs() < 1e-5);

    // Inverse transforms cam_pos and spotlight direction consistently.
    let local_spot = rigid.apply_to_spotlight(&SpotlightUniforms {
        position: [dst_anchor[0] + 100.0, dst_anchor[1], dst_anchor[2], 1.0],
        direction_inner: [1.0, 0.0, 0.0, 0.95],
        ..Default::default()
    });
    assert!((local_spot.position[0] - src_anchor[0]).abs() < 1e-2);
    assert!((local_spot.position[2] - (src_anchor[2] + 100.0)).abs() < 1e-2);
    assert!(local_spot.direction_inner[0].abs() < 1e-4);
    assert!((local_spot.direction_inner[2] - 1.0).abs() < 1e-4);
    assert_eq!(local_spot.direction_inner[3], 0.95);

    // 180-degree doorway turn maps +Z -> -Z.
    let rigid_pi = RigidRoomTransform::align_portal_anchors(src_anchor, dst_anchor, PI);
    let fwd_pi = rigid_pi.transform_vector([0.0, 0.0, 1.0]);
    assert!(fwd_pi[0].abs() < 1e-5);
    assert!((fwd_pi[2] - (-1.0)).abs() < 1e-5);
}

#[test]
fn lerp_fog_uniforms_endpoints_and_midpoint_recompute_depth_coeffs() {
    let mut a = FogUniforms {
        fog_color: [0.0, 0.0, 0.0, 1.0],
        density: 1.0,
        ..Default::default()
    };
    a.set_depth_fog_bounds(3000.0, 7500.0, 0.0, 1.0);

    let mut b = FogUniforms {
        fog_color: [0.5, 0.6, 0.7, 1.0],
        density: 0.0,
        time: 42.0,
        ..Default::default()
    };
    b.set_depth_fog_bounds(19_000.0, 33_000.0, 0.1, 0.8);

    assert_eq!(
        bytemuck::bytes_of(&lerp_fog_uniforms(&a, &b, 0.0)),
        bytemuck::bytes_of(&a)
    );
    assert_eq!(
        bytemuck::bytes_of(&lerp_fog_uniforms(&a, &b, 1.0)),
        bytemuck::bytes_of(&b)
    );

    let mid = lerp_fog_uniforms(&a, &b, 0.5);
    assert!((mid.fog_color[0] - 0.25).abs() < 1e-5);
    assert!((mid.fog_near - 11_000.0).abs() < 1e-3);
    assert!((mid.fog_far - 20_250.0).abs() < 1e-3);
    assert!((mid.density - 0.5).abs() < 1e-5);
    assert_eq!(mid.time, 42.0);
    let expected =
        crate::fog::DepthFogCoeffs::from_ps2_params(20_250.0, 11_000.0, 0.9, 0.05).to_gpu_vec4();
    for i in 0..4 {
        assert!((mid.depth_fog_params[i] - expected[i]).abs() < 1e-5);
    }
}

#[test]
fn door_portal_allocates_zero_gpu_resources_when_disabled_and_releases_on_clear() {
    let Some(ctx) = RenderContext::new_headless(RendererConfig {
        width: 64,
        height: 64,
        enable_hdr: true,
        enable_fog: false,
        enable_post: false,
    }) else {
        return;
    };
    assert!(!ctx.is_door_portal_allocated());
    assert!(!ctx.is_door_portal_stencil_depth_allocated());
    ctx.set_door_portal(None);
    assert!(!ctx.is_door_portal_allocated());
    ctx.clear_door_portal_targets();
    assert!(!ctx.is_door_portal_allocated());
}

fn read_hdr_color_rgba16f(ctx: &RenderContext) -> Vec<[f32; 4]> {
    let w = ctx.config.width;
    let h = ctx.config.height;
    let unpadded = w * 8;
    let align = wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
    let padded = unpadded.div_ceil(align) * align;

    let readback = ctx.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("SH2-515 Door Portal HDR Readback"),
        size: u64::from(padded) * u64::from(h),
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut encoder = ctx
        .device
        .create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("SH2-515 Door Portal Readback Encoder"),
        });
    encoder.copy_texture_to_buffer(
        wgpu::TexelCopyTextureInfo {
            texture: &ctx.hdr_color_texture,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        wgpu::TexelCopyBufferInfo {
            buffer: &readback,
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
    ctx.queue.submit(std::iter::once(encoder.finish()));

    let slice = readback.slice(..);
    let (tx, rx) = std::sync::mpsc::channel();
    slice.map_async(wgpu::MapMode::Read, move |res| {
        let _ = tx.send(res);
    });
    let _ = ctx.device.poll(wgpu::PollType::wait_indefinitely());
    rx.recv().expect("map channel").expect("map ok");

    let mapped = slice.get_mapped_range().expect("mapped range");
    let mut out = Vec::with_capacity((w * h) as usize);
    for y in 0..h {
        let row = &mapped[(y * padded) as usize..(y * padded + unpadded) as usize];
        for px in row.as_chunks::<8>().0 {
            out.push([
                crate::post::f16::f16_bits_to_f32(u16::from_le_bytes([px[0], px[1]])),
                crate::post::f16::f16_bits_to_f32(u16::from_le_bytes([px[2], px[3]])),
                crate::post::f16::f16_bits_to_f32(u16::from_le_bytes([px[4], px[5]])),
                crate::post::f16::f16_bits_to_f32(u16::from_le_bytes([px[6], px[7]])),
            ]);
        }
    }
    drop(mapped);
    readback.unmap();
    out
}

#[test]
fn door_portal_pass_renders_rigid_quad_and_releases_vram_on_clear() {
    use std::sync::Arc;

    use super::DoorPortalDrawSpec;
    use crate::gpu_map::GpuMap;
    use sh2_assets::formats::map::{BatchGroup, MapBatch, MapFile, MapMaterial};
    use sh2_core::events::stageparts::MapPartVisibilityFilter;

    let Some(ctx) = RenderContext::new_headless(RendererConfig {
        width: 64,
        height: 64,
        enable_hdr: true,
        enable_fog: false,
        enable_post: false,
    }) else {
        return;
    };

    // Synthetic destination room `ap02` at virtual slot X = 40,000 mm covering the whole view.
    // Batch 0 (`geo_id = 1`, red) is visible; batch 1 (`geo_id = 2`, green, closer in Z) is masked
    // out by `vis_filter` so the pixel readback verifies BOTH stencil clipping AND vis_filter.
    let map = MapFile {
        name: "ap02".to_string(),
        materials: vec![MapMaterial {
            mode: 1,
            texture_id: 0,
            color: 0xffff_ffff,
            overlay: 0,
            specularity: 0.0,
        }],
        batches: vec![
            MapBatch {
                group: BatchGroup::Opaque,
                material_index: 0,
                geo_id: 1,
                bounds_min: [38_000.0, -3_000.0, 2_500.0],
                bounds_max: [42_000.0, 1_000.0, 2_500.0],
                positions: vec![
                    [38_000.0, 1_000.0, 2_500.0],
                    [42_000.0, 1_000.0, 2_500.0],
                    [42_000.0, -3_000.0, 2_500.0],
                    [38_000.0, -3_000.0, 2_500.0],
                ],
                normals: vec![[0.0, 0.0, -1.0]; 4],
                uvs: vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]],
                colors: vec![[255, 25, 25, 255]; 4],
                indices: vec![0, 1, 2, 0, 2, 3],
            },
            MapBatch {
                group: BatchGroup::Opaque,
                material_index: 0,
                geo_id: 2,
                bounds_min: [38_000.0, -3_000.0, 2_400.0],
                bounds_max: [42_000.0, 1_000.0, 2_400.0],
                positions: vec![
                    [38_000.0, 1_000.0, 2_400.0],
                    [42_000.0, 1_000.0, 2_400.0],
                    [42_000.0, -3_000.0, 2_400.0],
                    [38_000.0, -3_000.0, 2_400.0],
                ],
                normals: vec![[0.0, 0.0, -1.0]; 4],
                uvs: vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]],
                colors: vec![[25, 255, 25, 255]; 4],
                indices: vec![0, 1, 2, 0, 2, 3],
            },
        ],
        textures: Default::default(),
    };
    let dest_map = Arc::new(GpuMap::from_map(&ctx.device, &map));
    let (proj, inv_proj) = ctx.perspective_projection(std::f32::consts::FRAC_PI_4, 50.0, 20_000.0);
    let view = Mat4::look_at_rh(
        Vec3::new(0.0, -1000.0, 0.0),
        Vec3::new(0.0, -1000.0, 2000.0),
        Vec3::new(0.0, -1.0, 0.0),
    );
    ctx.update_camera(proj * view, inv_proj, Vec3::new(0.0, -1000.0, 0.0));
    if let Ok(mut spot) = ctx.last_spotlight_uniforms.lock() {
        *spot = SpotlightUniforms {
            map_ambient_c19: [0.5, 0.5, 0.5, 1.0],
            ambient_tint: [1.0, 1.0, 1.0, 1.0],
            ..Default::default()
        };
    }

    let mut vis_filter = MapPartVisibilityFilter::new();
    // Show `geo_id = 1` (bit 0, red) and hide `geo_id = 2` (bit 1, closer green) on room `ap02`.
    vis_filter.set_room_mask(2, 0b01);

    // Sub-viewport doorway quad centered at `(0, -1000, 2000)` spanning ~x∈[18,45], y∈[16,48].
    ctx.set_door_portal(Some(DoorPortalDrawSpec {
        quad_vertices: [
            [-350.0, -600.0, 2000.0],
            [350.0, -600.0, 2000.0],
            [350.0, -1400.0, 2000.0],
            [-350.0, -1400.0, 2000.0],
        ],
        dest_to_source: RigidRoomTransform::align_portal_anchors(
            [40_000.0, 0.0, 2000.0],
            [0.0, 0.0, 2000.0],
            0.0,
        ),
        dest_map,
        dest_texture_bind_groups: Vec::new(),
        vis_filter: Some(vis_filter),
        dest_fog: FogUniforms::default(),
    }));
    assert!(ctx.is_door_portal_allocated());
    // Stencil-depth texture is allocated lazily only during pass encoding.
    assert!(!ctx.is_door_portal_stencil_depth_allocated());

    ctx.render_scene(None, None, &[]);
    assert!(ctx.is_door_portal_stencil_depth_allocated());

    // Pixel readback: center inside portal quad must show red `geo_id=1` (NOT green `geo_id=2`);
    // corner outside the stencil quad must remain untouched at the room clear color.
    let pixels = read_hdr_color_rgba16f(&ctx);
    let clear = ctx.room_clear_color();
    let center = pixels[32 * 64 + 32];
    let corner = pixels[4 * 64 + 4];
    assert!(
        center[0] > 0.25 && center[0] > center[1] * 2.0 && center[0] > center[2] * 2.0,
        "expected red rigid-transformed portal pixels inside stencil quad, got {center:?}"
    );
    assert!(
        (corner[0] - clear.r as f32).abs() < 0.02
            && (corner[1] - clear.g as f32).abs() < 0.02
            && (corner[2] - clear.b as f32).abs() < 0.02,
        "expected untouched clear color {clear:?} outside stencil quad, got {corner:?}"
    );

    // Clearing releases pipelines, cached bind group, and lazy Depth24PlusStencil8 VRAM.
    ctx.set_door_portal(None);
    assert!(!ctx.is_door_portal_allocated());
    assert!(!ctx.is_door_portal_stencil_depth_allocated());
}
