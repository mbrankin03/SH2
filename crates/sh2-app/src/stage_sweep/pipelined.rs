//! Pipelined 2-slot double-buffered GPU readback ring and pure yaw-pan frame sequence
//! executor for [`super::harness::HeadlessRoomHarness`] (`SH2-290`, `SH2-484`).

use std::sync::mpsc;

use glam::{Mat4, Vec3};
use sh2_assets::CldFile;
use sh2_core::collision::raycast::{clamp_camera_ray, RaycastFilter};
use sh2_renderer::{MapDrawItem, RenderContext};

use super::catalog::{SweepRoomTarget, SWEEP_EYE_HEIGHT_MM};
use super::metrics::{mat4_is_finite, SpatialInvariants, SWEEP_HEIGHT, SWEEP_WIDTH};
use super::oscillation::RotationReprojection;
use super::prefetch::configure_room_environment;
use super::report::VisualSweepMode;

/// Micro-walk forward step per frame in PS2 world millimeters (`SH2-290`, `SH2-484`).
///
/// Set to `0.0` (pure yaw pan) because [`RotationReprojection::from_views`] strips camera
/// translation (`m.w_axis = Vec4::W`), forming an exact 2D pure-rotation homography. Non-zero
/// forward translation (`2.0 mm/tick`) violated that assumption on near-field geometry, creating
/// false-positive parallax oscillation on static grazing walls and foreground grates (`ma13`
/// Enhanced `50.03 -> 11.81`, `ps109` Vanilla/Enhanced `41.30/51.19 -> 16.45/16.74`, `rr41`
/// Vanilla `32.67 -> 26.89`, `rr25` Vanilla `31.59 -> 27.52`, `ps113` Enhanced `33.05 -> 23.24`,
/// `rr49` Enhanced `31.45 -> 25.22`), while pure `+0.5°/tick` yaw rotation still shifts clip
/// depth and subpixel sampling every frame to catch Z-fighting, dropouts, and alpha-test flicker.
pub const MICRO_WALK_MM_PER_TICK: f32 = 0.0;

/// Deterministic yaw pan per frame in degrees (`SH2-290`).
pub const MICRO_PAN_DEG_PER_TICK: f32 = 0.5;

/// Forward eye-ray probe distance in PS2 world millimeters for `CameraInsideWall` detection (`SH2-290`).
pub const SWEEP_NEAR_WALL_PROBE_MM: f32 = 250.0;

/// Minimum allowed forward eye-ray clearance in PS2 world millimeters before flagging `CameraInsideWall`.
pub const SWEEP_MIN_WALL_CLEARANCE_MM: f32 = 150.0;

/// Look-ahead distance for computing the camera target point along the current yaw.
const LOOK_AHEAD_MM: f32 = 2_000.0;

/// Vertical FOV in degrees used by the headless sweep camera.
const SWEEP_VFOV_DEG: f32 = 50.0;

/// Downward camera pitch offset (PS2 `+Y` is down) over `LOOK_AHEAD_MM` (~8.5° downward) so
/// ceiling-less PS2 indoor rooms frame walls & floor rather than empty sky above walls.
const LOOK_DOWN_OFFSET_MM: f32 = 300.0;

/// Output of one pipelined pure yaw-pan render sequence.
pub(super) struct SequenceReadback {
    pub frames: Vec<Vec<u8>>,
    pub spatial: SpatialInvariants,
    pub clear_rgb: [u8; 3],
    pub reproj: Option<RotationReprojection>,
}

/// 2-slot double-buffered GPU readback staging ring for `640x352` RGBA8 frames.
pub(super) struct ReadbackRing {
    slots: [wgpu::Buffer; 2],
    padded_bytes_per_row: u32,
    unpadded_bytes_per_row: u32,
}

impl ReadbackRing {
    pub(super) fn new(device: &wgpu::Device) -> Self {
        let unpadded_bytes_per_row = SWEEP_WIDTH * 4;
        let align = wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
        let padded_bytes_per_row = unpadded_bytes_per_row.div_ceil(align) * align;
        let buf_size = u64::from(padded_bytes_per_row) * u64::from(SWEEP_HEIGHT);

        let make_buf = |label| {
            device.create_buffer(&wgpu::BufferDescriptor {
                label: Some(label),
                size: buf_size,
                usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
                mapped_at_creation: false,
            })
        };
        Self {
            slots: [
                make_buf("Sweep Readback Ring Slot 0"),
                make_buf("Sweep Readback Ring Slot 1"),
            ],
            padded_bytes_per_row,
            unpadded_bytes_per_row,
        }
    }

    /// Renders `frame_count` frames with the deterministic pure yaw pan (`+0.5°/tick`,
    /// `MICRO_WALK_MM_PER_TICK = 0.0`) stimulus, overlapping GPU execution with CPU readback
    /// across the 2 slots.
    pub(super) fn render_pipelined_sequence(
        &self,
        ctx: &RenderContext,
        target: &SweepRoomTarget,
        mode: VisualSweepMode,
        draw_items: &[MapDrawItem<'_>],
        cld: Option<&CldFile>,
        frame_count: usize,
    ) -> Result<SequenceReadback, String> {
        let mut frames = Vec::with_capacity(frame_count);
        let mut matrices_finite = true;
        let mut camera_wall_occluded = false;
        let ray_filter = RaycastFilter::default();

        let player_floor_delta_mm = cld.and_then(|c| {
            let [px, py, pz] = target.spawn_pos_mm;
            c.floors
                .iter()
                .filter_map(|tri| tri.sample_height(px, pz))
                .map(|fy| (py - fy).abs())
                .min_by(f32::total_cmp)
        });

        let (proj, inv_proj) =
            ctx.perspective_projection(SWEEP_VFOV_DEG.to_radians(), 25.0, 120_000.0);
        let mut clear_rgb = [0u8; 3];
        let mut first_views = [Mat4::IDENTITY; 3];

        for t in 0..frame_count {
            let yaw = target.initial_yaw_rad + (t as f32) * MICRO_PAN_DEG_PER_TICK.to_radians();
            let fwd = Vec3::new(yaw.sin(), 0.0, yaw.cos());

            let (dx, dz) = if MICRO_WALK_MM_PER_TICK != 0.0 {
                let walk_mm = (t as f32) * MICRO_WALK_MM_PER_TICK;
                (
                    target.initial_yaw_rad.sin() * walk_mm,
                    target.initial_yaw_rad.cos() * walk_mm,
                )
            } else {
                (0.0, 0.0)
            };
            let eye = Vec3::new(
                target.spawn_pos_mm[0] + dx,
                target.spawn_pos_mm[1] - SWEEP_EYE_HEIGHT_MM,
                target.spawn_pos_mm[2] + dz,
            );
            let look_target = eye + fwd * LOOK_AHEAD_MM + Vec3::new(0.0, LOOK_DOWN_OFFSET_MM, 0.0);

            if let Some(c) = cld {
                let near_probe = eye + fwd * SWEEP_NEAR_WALL_PROBE_MM;
                let clamped = clamp_camera_ray(eye, near_probe, c.walls.iter(), &ray_filter);
                if (clamped - eye).length() < SWEEP_MIN_WALL_CLEARANCE_MM {
                    camera_wall_occluded = true;
                }
            }

            let view = Mat4::look_at_rh(eye, look_target, Vec3::NEG_Y);
            if let Some(view_slot) = first_views.get_mut(t) {
                *view_slot = view;
            }
            let vp = proj * view;
            if !mat4_is_finite(&vp) || !mat4_is_finite(&inv_proj) {
                matrices_finite = false;
            }
            ctx.update_camera(vp, inv_proj, eye);
            clear_rgb = configure_room_environment(ctx, target, mode, eye, fwd);

            let slot = t % 2;
            let mut enc = ctx
                .device
                .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                    label: Some("Sweep Pipelined Frame Encoder"),
                });
            ctx.encode_scene_multi_map(&mut enc, draw_items, &[]);
            enc.copy_texture_to_buffer(
                wgpu::TexelCopyTextureInfo {
                    texture: &ctx.ldr_output_texture,
                    mip_level: 0,
                    origin: wgpu::Origin3d::ZERO,
                    aspect: wgpu::TextureAspect::All,
                },
                wgpu::TexelCopyBufferInfo {
                    buffer: &self.slots[slot],
                    layout: wgpu::TexelCopyBufferLayout {
                        offset: 0,
                        bytes_per_row: Some(self.padded_bytes_per_row),
                        rows_per_image: Some(SWEEP_HEIGHT),
                    },
                },
                wgpu::Extent3d {
                    width: SWEEP_WIDTH,
                    height: SWEEP_HEIGHT,
                    depth_or_array_layers: 1,
                },
            );
            ctx.queue.submit(std::iter::once(enc.finish()));

            if t > 0 {
                frames.push(self.read_staging_slot(ctx, (t - 1) % 2)?);
            }
        }

        if frame_count > 0 {
            frames.push(self.read_staging_slot(ctx, (frame_count - 1) % 2)?);
        }

        let spatial = SpatialInvariants {
            player_floor_delta_mm,
            camera_wall_occluded,
            matrices_finite,
        };
        let reproj = (frame_count >= 3).then(|| {
            RotationReprojection::from_views(
                proj,
                inv_proj,
                first_views[0],
                first_views[1],
                first_views[2],
            )
        });
        Ok(SequenceReadback {
            frames,
            spatial,
            clear_rgb,
            reproj,
        })
    }

    fn read_staging_slot(&self, ctx: &RenderContext, slot: usize) -> Result<Vec<u8>, String> {
        let buf = &self.slots[slot];
        let slice = buf.slice(..);
        let (tx, rx) = mpsc::channel();
        slice.map_async(wgpu::MapMode::Read, move |res| {
            let _ = tx.send(res);
        });
        ctx.device
            .poll(wgpu::PollType::wait_indefinitely())
            .map_err(|e| format!("GPU poll failed during sweep readback: {e}"))?;
        rx.recv()
            .map_err(|e| format!("GPU readback channel closed: {e}"))?
            .map_err(|e| format!("GPU readback map_async failed: {e}"))?;

        let mapped = slice.get_mapped_range().map_err(|e| {
            buf.unmap();
            format!("GPU readback get_mapped_range failed: {e}")
        })?;
        let mut out = Vec::with_capacity((SWEEP_WIDTH * SWEEP_HEIGHT * 4) as usize);
        let unpadded = self.unpadded_bytes_per_row as usize;
        let padded = self.padded_bytes_per_row as usize;
        for row in 0..SWEEP_HEIGHT as usize {
            let start = row * padded;
            out.extend_from_slice(&mapped[start..start + unpadded]);
        }
        drop(mapped);
        buf.unmap();
        Ok(out)
    }
}
