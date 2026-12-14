//! Persistent headless `wgpu` visual & flicker sweep harness (`SH2-290`).
//!
//! Creates a single [`RenderContext::new_headless`] (`640x352` = exact `40x22` grid of `16x16`
//! tiles) and reuses it across all ~214 retail rooms in both **Vanilla PS2** and **Enhanced**
//! modes, using a 2-slot double-buffered readback staging ring and multi-worker CPU prefetching
//! (`super::prefetch`).

use std::path::Path;
use std::sync::{mpsc, Arc};
use std::time::{Duration, Instant};

use glam::{Mat4, Vec3};
use sh2_assets::{parse_cld, AssetPathResolver, CldFile};
use sh2_core::collision::raycast::{clamp_camera_ray, RaycastFilter};
use sh2_core::config::{OutdoorStreamingMode, WorldTextureQuality};
use sh2_core::world::OutdoorTileStreamer;
use sh2_renderer::mirror::PlanarMirrorSpec;
use sh2_renderer::post::{PostUniforms, SmaaQuality};
use sh2_renderer::{GpuMap, GpuOutdoorTilePool, MapDrawItem, RenderContext, RendererConfig};

use super::catalog::{SweepRoomTarget, SweepTargetKind, SWEEP_EYE_HEIGHT_MM};
use super::metrics::{
    mat4_is_finite, SpatialInvariants, SweepThresholds, SWEEP_FRAME_COUNT, SWEEP_HEIGHT,
    SWEEP_WIDTH,
};
use super::oscillation::RotationReprojection;
use super::prefetch::{
    configure_room_environment, finalize_audit_entry, make_error_entry, spawn_indoor_prefetcher,
    PrefetchedIndoorRoom,
};
use super::report::{save_rgba_png, RoomVisualAuditEntry, VisualSweepMode};

/// Micro-walk forward step per frame in PS2 world millimeters (`SH2-290`).
const MICRO_WALK_MM_PER_TICK: f32 = 2.0;

/// Deterministic yaw pan per frame in degrees (`SH2-290`).
const MICRO_PAN_DEG_PER_TICK: f32 = 0.5;

/// Look-ahead distance for computing the camera target point along the current yaw.
const LOOK_AHEAD_MM: f32 = 2_000.0;

/// Vertical FOV in degrees used by the headless sweep camera.
const SWEEP_VFOV_DEG: f32 = 50.0;

/// Downward camera pitch offset (PS2 `+Y` is down) over `LOOK_AHEAD_MM` (~8.5° downward) so
/// ceiling-less PS2 indoor rooms frame walls & floor rather than empty sky above walls.
const LOOK_DOWN_OFFSET_MM: f32 = 300.0;

/// Default frame count re-exported for callers.
pub const DEFAULT_SWEEP_FRAMES: usize = SWEEP_FRAME_COUNT;

/// Persistent headless `wgpu` runner with a 2-slot double-buffered readback staging ring.
pub struct HeadlessRoomHarness {
    pub ctx: RenderContext,
    staging_ring: [wgpu::Buffer; 2],
    padded_bytes_per_row: u32,
    unpadded_bytes_per_row: u32,
    resolver: AssetPathResolver,
}

impl HeadlessRoomHarness {
    /// Creates a persistent headless `wgpu` context at `640x352` (`40x22` `16x16` tiles) and
    /// allocates the 2-slot readback staging ring. Returns `None` if no GPU adapter is available.
    #[must_use]
    pub fn new(resolver: AssetPathResolver) -> Option<Self> {
        let ctx = RenderContext::new_headless(RendererConfig {
            width: SWEEP_WIDTH,
            height: SWEEP_HEIGHT,
            enable_fog: true,
            enable_post: true,
            ..Default::default()
        })?;

        let unpadded_bytes_per_row = SWEEP_WIDTH * 4;
        let align = wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
        let padded_bytes_per_row = unpadded_bytes_per_row.div_ceil(align) * align;
        let buf_size = u64::from(padded_bytes_per_row) * u64::from(SWEEP_HEIGHT);

        let make_buf = |label| {
            ctx.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some(label),
                size: buf_size,
                usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
                mapped_at_creation: false,
            })
        };
        let staging_ring = [
            make_buf("Sweep Readback Ring Slot 0"),
            make_buf("Sweep Readback Ring Slot 1"),
        ];

        Some(Self {
            ctx,
            staging_ring,
            padded_bytes_per_row,
            unpadded_bytes_per_row,
            resolver,
        })
    }

    /// Runs the full pipelined sweep across `targets` for each requested `mode`, returning all
    /// audit entries and total frames rendered.
    pub fn sweep_targets(
        &mut self,
        targets: &[SweepRoomTarget],
        modes: &[VisualSweepMode],
        frame_count: usize,
        thresholds: &SweepThresholds,
        out_dir: Option<&Path>,
        sample_png_dir: Option<&Path>,
    ) -> (Vec<RoomVisualAuditEntry>, usize) {
        let frame_count = frame_count.max(3);
        let mut results = Vec::with_capacity(targets.len() * modes.len());
        let mut total_frames = 0usize;
        let mut saved_sample_count = 0usize;

        let indoor_jobs: Vec<(usize, VisualSweepMode)> = targets
            .iter()
            .enumerate()
            .filter(|(_, t)| matches!(t.kind, SweepTargetKind::IndoorRoom))
            .flat_map(|(idx, _)| modes.iter().copied().map(move |m| (idx, m)))
            .collect();

        if !indoor_jobs.is_empty() {
            let rx = spawn_indoor_prefetcher(
                targets.to_vec(),
                indoor_jobs,
                self.resolver.data_dir.clone(),
                self.resolver.sh2e_dir.clone(),
                self.ctx.supports_bc_compression(),
            );
            for prefetched in rx {
                let target = &targets[prefetched.target_idx];
                let (entry, frames_done, sample_frame) = self.audit_prefetched_indoor(
                    target,
                    prefetched,
                    frame_count,
                    thresholds,
                    out_dir,
                );
                if let (Some(dir), Some(rgba)) = (sample_png_dir, sample_frame) {
                    if saved_sample_count < 2 && entry.passed {
                        let fname =
                            format!("sh2_290_clean_{}_{}.png", entry.room_id, entry.mode.tag());
                        let _ = save_rgba_png(&dir.join(fname), SWEEP_WIDTH, SWEEP_HEIGHT, &rgba);
                        saved_sample_count += 1;
                    }
                }
                total_frames += frames_done;
                results.push(entry);
            }
        }

        for target in targets
            .iter()
            .filter(|t| matches!(t.kind, SweepTargetKind::OutdoorStage { .. }))
        {
            for &mode in modes {
                let (entry, frames_done) =
                    self.audit_outdoor_anchor(target, mode, frame_count, thresholds, out_dir);
                total_frames += frames_done;
                results.push(entry);
            }
        }

        (results, total_frames)
    }

    fn configure_mode(&self, mode: VisualSweepMode) {
        match mode {
            VisualSweepMode::VanillaPs2 => {
                self.ctx.set_smaa_quality(SmaaQuality::Off);
                self.ctx.set_contact_gtao_enabled(false);
            }
            VisualSweepMode::Enhanced => {
                self.ctx.set_smaa_quality(SmaaQuality::High);
                self.ctx.set_contact_gtao_enabled(true);
            }
        }
        // Deterministic zero-baseline-noise suppression: grain=0, motion_blur=0, frozen time=0.
        self.ctx.update_post(&PostUniforms {
            grain_intensity: 0.0,
            motion_blur_strength: 0.0,
            time: 0.0,
            frame_count: 0,
            flags: 0,
            ..Default::default()
        });
        self.ctx.update_fog_particles(&[]);
    }

    fn audit_prefetched_indoor(
        &self,
        target: &SweepRoomTarget,
        prefetched: PrefetchedIndoorRoom,
        frame_count: usize,
        thresholds: &SweepThresholds,
        out_dir: Option<&Path>,
    ) -> (RoomVisualAuditEntry, usize, Option<Vec<u8>>) {
        let t0 = Instant::now();
        let mode = prefetched.mode;
        let map = match prefetched.map {
            Ok(m) => m,
            Err(err) => {
                return (
                    make_error_entry(target, mode, err, t0.elapsed().as_secs_f64() * 1000.0),
                    0,
                    None,
                );
            }
        };

        let gpu_map = GpuMap::from_map(&self.ctx.device, &map);
        let mut tex_bgs = Vec::with_capacity(map.materials.len());
        for (idx, prep_opt) in prefetched.prepared_materials.into_iter().enumerate() {
            let bg = match prep_opt {
                Some((prepared, norm_prep, wrap_u, wrap_v)) => {
                    self.ctx.upload_prepared_texture_bind_group_with_normal(
                        &prepared,
                        norm_prep.as_ref(),
                        wrap_u,
                        wrap_v,
                        Some(&format!("{}_mat_{idx}", target.room_id)),
                    )
                }
                None => Arc::clone(&self.ctx.default_texture_bind_group),
            };
            tex_bgs.push(bg);
        }

        let mirror_spec =
            PlanarMirrorSpec::for_room_and_gpu_map(u32::from(target.room_name_id), &gpu_map);
        self.ctx.set_planar_mirror(mirror_spec);
        self.configure_mode(mode);

        let draw_items = [MapDrawItem::new(&gpu_map, Some(&tex_bgs))];
        let (frames, spatial, clear_rgb, reproj) = self.render_pipelined_sequence(
            target,
            mode,
            &draw_items,
            prefetched.cld.as_ref(),
            frame_count,
        );
        self.ctx.set_planar_mirror(None);

        let sample_frame = frames.first().cloned();
        let entry = finalize_audit_entry(
            target,
            mode,
            &frames,
            clear_rgb,
            reproj,
            spatial,
            thresholds,
            out_dir,
            t0.elapsed().as_secs_f64() * 1000.0,
        );
        (entry, frames.len(), sample_frame)
    }

    fn audit_outdoor_anchor(
        &self,
        target: &SweepRoomTarget,
        mode: VisualSweepMode,
        frame_count: usize,
        thresholds: &SweepThresholds,
        out_dir: Option<&Path>,
    ) -> (RoomVisualAuditEntry, usize) {
        let t0 = Instant::now();
        let SweepTargetKind::OutdoorStage { .. } = target.kind else {
            return (
                make_error_entry(target, mode, "Not an outdoor target".into(), 0.0),
                0,
            );
        };
        let quality = if mode == VisualSweepMode::Enhanced {
            WorldTextureQuality::Ai4kMaster
        } else {
            WorldTextureQuality::OriginalPs2
        };
        let mut streamer = OutdoorTileStreamer::new(OutdoorStreamingMode::ClassicPs2LoadBg2x2);
        let mut pool = GpuOutdoorTilePool::with_roots(
            self.resolver.data_dir.clone(),
            self.resolver.sh2e_dir.clone(),
            quality,
            self.ctx.supports_bc_compression(),
        );
        let plan = streamer.plan(
            target.stage_id,
            target.spawn_pos_mm[0],
            target.spawn_pos_mm[2],
        );
        let expected = plan.desired_blocks.clone();
        pool.apply_plan(&plan);

        let deadline = Instant::now() + Duration::from_secs(10);
        while Instant::now() < deadline {
            for b in pool.poll_uploads(&self.ctx, 8) {
                streamer.mark_resident(b);
            }
            if expected.iter().all(|&b| pool.get(b).is_some()) {
                break;
            }
            std::thread::sleep(Duration::from_millis(2));
        }

        self.ctx.set_planar_mirror(None);
        self.configure_mode(mode);
        let mut draw_items = Vec::new();
        pool.collect_draw_items(&mut draw_items);
        if draw_items.is_empty() {
            return (
                make_error_entry(
                    target,
                    mode,
                    format!("No resident outdoor tiles for {}", target.target_id),
                    t0.elapsed().as_secs_f64() * 1000.0,
                ),
                0,
            );
        }

        let cld_opt = target
            .cld_rel_path
            .as_ref()
            .and_then(|rel| std::fs::read(self.resolver.data_dir.join(rel)).ok())
            .and_then(|bytes| parse_cld(&bytes).ok());

        let (frames, spatial, clear_rgb, reproj) = self.render_pipelined_sequence(
            target,
            mode,
            &draw_items,
            cld_opt.as_ref(),
            frame_count,
        );
        let entry = finalize_audit_entry(
            target,
            mode,
            &frames,
            clear_rgb,
            reproj,
            spatial,
            thresholds,
            out_dir,
            t0.elapsed().as_secs_f64() * 1000.0,
        );
        (entry, frames.len())
    }

    /// Renders `frame_count` frames with the deterministic micro-walk (`+2 mm/tick`) + yaw pan
    /// (`+0.5°/tick`) stimulus using the 2-slot double-buffered readback staging ring.
    fn render_pipelined_sequence(
        &self,
        target: &SweepRoomTarget,
        mode: VisualSweepMode,
        draw_items: &[MapDrawItem<'_>],
        cld: Option<&CldFile>,
        frame_count: usize,
    ) -> (
        Vec<Vec<u8>>,
        SpatialInvariants,
        [u8; 3],
        Option<RotationReprojection>,
    ) {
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
            self.ctx
                .perspective_projection(SWEEP_VFOV_DEG.to_radians(), 25.0, 120_000.0);
        let mut clear_rgb = [0u8; 3];
        let mut first_views = [Mat4::IDENTITY; 3];

        for t in 0..frame_count {
            let yaw = target.initial_yaw_rad + (t as f32) * MICRO_PAN_DEG_PER_TICK.to_radians();
            let walk_mm = (t as f32) * MICRO_WALK_MM_PER_TICK;
            let base_fwd = Vec3::new(
                target.initial_yaw_rad.sin(),
                0.0,
                target.initial_yaw_rad.cos(),
            );
            let fwd = Vec3::new(yaw.sin(), 0.0, yaw.cos());

            let eye = Vec3::new(
                target.spawn_pos_mm[0] + base_fwd.x * walk_mm,
                target.spawn_pos_mm[1] - SWEEP_EYE_HEIGHT_MM,
                target.spawn_pos_mm[2] + base_fwd.z * walk_mm,
            );
            let look_target = eye + fwd * LOOK_AHEAD_MM + Vec3::new(0.0, LOOK_DOWN_OFFSET_MM, 0.0);

            if let Some(c) = cld {
                let near_probe = eye + fwd * 250.0;
                let clamped = clamp_camera_ray(eye, near_probe, c.walls.iter(), &ray_filter);
                if (clamped - eye).length() < 150.0 {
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
            self.ctx.update_camera(vp, inv_proj, eye);
            clear_rgb = configure_room_environment(&self.ctx, target, mode, eye, fwd);

            let slot = t % 2;
            let mut enc = self
                .ctx
                .device
                .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                    label: Some("Sweep Pipelined Frame Encoder"),
                });
            self.ctx.encode_scene_multi_map(&mut enc, draw_items, &[]);
            enc.copy_texture_to_buffer(
                wgpu::ImageCopyTexture {
                    texture: &self.ctx.ldr_output_texture,
                    mip_level: 0,
                    origin: wgpu::Origin3d::ZERO,
                    aspect: wgpu::TextureAspect::All,
                },
                wgpu::ImageCopyBuffer {
                    buffer: &self.staging_ring[slot],
                    layout: wgpu::ImageDataLayout {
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
            self.ctx.queue.submit(std::iter::once(enc.finish()));

            if t > 0 {
                frames.push(self.read_staging_slot((t - 1) % 2));
            }
        }

        if frame_count > 0 {
            frames.push(self.read_staging_slot((frame_count - 1) % 2));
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
        (frames, spatial, clear_rgb, reproj)
    }

    fn read_staging_slot(&self, slot: usize) -> Vec<u8> {
        let buf = &self.staging_ring[slot];
        let slice = buf.slice(..);
        let (tx, rx) = mpsc::channel();
        slice.map_async(wgpu::MapMode::Read, move |res| {
            let _ = tx.send(res);
        });
        self.ctx.device.poll(wgpu::Maintain::Wait);
        rx.recv().expect("readback channel").expect("map_async ok");

        let mapped = slice.get_mapped_range();
        let mut out = Vec::with_capacity((SWEEP_WIDTH * SWEEP_HEIGHT * 4) as usize);
        let unpadded = self.unpadded_bytes_per_row as usize;
        let padded = self.padded_bytes_per_row as usize;
        for row in 0..SWEEP_HEIGHT as usize {
            let start = row * padded;
            out.extend_from_slice(&mapped[start..start + unpadded]);
        }
        drop(mapped);
        buf.unmap();
        out
    }
}
