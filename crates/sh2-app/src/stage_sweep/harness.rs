//! Persistent headless `wgpu` visual & flicker sweep harness (`SH2-290`).
//!
//! Creates a single [`RenderContext::new_headless`] (`640x352` = exact `40x22` grid of `16x16`
//! tiles) and reuses it across all 212 retail rooms in both **Vanilla PS2** and **Enhanced**
//! modes, using a 2-slot double-buffered readback staging ring (`super::pipelined`) and
//! multi-worker CPU prefetching (`super::prefetch`).

use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

use glam::Vec3;
use sh2_assets::{parse_cld, AssetPathResolver};
use sh2_core::campaign::stage_runtime::evaluate_map_visibility_filter;
use sh2_core::config::{AntiAliasingMode, OutdoorStreamingMode, WorldTextureQuality};
use sh2_core::events::stageparts::{MapPartVisibilityFilter, StagePartsState};
use sh2_core::scenario::ScenarioKind;
use sh2_core::world::OutdoorTileStreamer;
use sh2_core::SimulationCore;
use sh2_renderer::mirror::PlanarMirrorSpec;
use sh2_renderer::post::{PostUniforms, SmaaQuality};
use sh2_renderer::{GpuMap, GpuOutdoorTilePool, MapDrawItem, RenderContext, RendererConfig};

use super::catalog::{SweepRoomTarget, SweepTargetKind};
use super::metrics::{SweepThresholds, SWEEP_FRAME_COUNT, SWEEP_HEIGHT, SWEEP_WIDTH};
use super::pipelined::ReadbackRing;
use super::prefetch::{
    finalize_audit_entry, make_error_entry, spawn_indoor_prefetcher, PrefetchedIndoorRoom,
};
use super::report::{save_rgba_png, RoomVisualAuditEntry, VisualSweepMode};

/// Default frame count re-exported for callers.
pub const DEFAULT_SWEEP_FRAMES: usize = SWEEP_FRAME_COUNT;

/// Persistent headless `wgpu` runner with a 2-slot double-buffered readback staging ring.
pub struct HeadlessRoomHarness {
    pub ctx: RenderContext,
    readback_ring: ReadbackRing,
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
        let readback_ring = ReadbackRing::new(&ctx.device);

        Some(Self {
            ctx,
            readback_ring,
            resolver,
        })
    }

    /// Runs the full pipelined sweep across `targets` for each requested `mode`, returning
    /// deterministically sorted audit entries and total frames rendered.
    #[allow(clippy::too_many_arguments)]
    pub fn sweep_targets(
        &mut self,
        targets: &[SweepRoomTarget],
        modes: &[VisualSweepMode],
        frame_count: usize,
        thresholds: &SweepThresholds,
        out_dir: Option<&Path>,
        sample_png_dir: Option<&Path>,
        save_all_frames: bool,
    ) -> (Vec<RoomVisualAuditEntry>, usize) {
        let frame_count = frame_count.max(3);
        let mut results = Vec::with_capacity(targets.len() * modes.len());
        let mut total_frames = 0usize;

        // Deterministically select the first 2 indoor rooms in catalog order for optional clean
        // sample proof PNGs so multi-worker completion order never changes output filenames.
        let sample_room_ids: Vec<&str> = targets
            .iter()
            .filter(|t| matches!(t.kind, SweepTargetKind::IndoorRoom))
            .take(2)
            .map(|t| t.room_id.as_str())
            .collect();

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
                    save_all_frames,
                );
                if let (Some(dir), Some(rgba)) = (sample_png_dir, sample_frame) {
                    if entry.passed
                        && entry.mode == VisualSweepMode::VanillaPs2
                        && sample_room_ids.contains(&entry.room_id.as_str())
                    {
                        let fname =
                            format!("sh2_290_clean_{}_{}.png", entry.room_id, entry.mode.tag());
                        let _ = save_rgba_png(&dir.join(fname), SWEEP_WIDTH, SWEEP_HEIGHT, &rgba);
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
                let (entry, frames_done) = self.audit_outdoor_anchor(
                    target,
                    mode,
                    frame_count,
                    thresholds,
                    out_dir,
                    save_all_frames,
                );
                total_frames += frames_done;
                results.push(entry);
            }
        }

        // Deterministic output ordering regardless of multi-worker prefetch completion order.
        results.sort_by(|a, b| {
            a.is_outdoor
                .cmp(&b.is_outdoor)
                .then_with(|| a.target_id.cmp(&b.target_id))
                .then_with(|| a.mode.tag().cmp(b.mode.tag()))
        });

        (results, total_frames)
    }

    fn configure_mode(&self, mode: VisualSweepMode) {
        match mode {
            VisualSweepMode::VanillaPs2 => {
                self.ctx.set_msaa_sample_count(1);
                self.ctx.set_smaa_quality(SmaaQuality::Off);
                self.ctx.set_contact_gtao_enabled(false);
            }
            VisualSweepMode::Enhanced => {
                let (smaa_quality, msaa_samples) =
                    crate::rooms::combat_arena::render::resolve_effective_aa(
                        AntiAliasingMode::Msaa4x,
                        self.ctx.is_msaa4x_supported(),
                    );
                self.ctx.set_msaa_sample_count(msaa_samples);
                self.ctx.set_smaa_quality(smaa_quality);
                // SH2-545: Contact GTAO is archived on origin/archive/native-enhanced-rendering.
                self.ctx.set_contact_gtao_enabled(false);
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
        save_all_frames: bool,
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
        self.ctx
            .set_map_visibility_filter(evaluate_sweep_visibility_filter(target, mode));
        self.configure_mode(mode);

        let draw_items = [MapDrawItem::new(&gpu_map, Some(&tex_bgs))];
        let seq = match self.readback_ring.render_pipelined_sequence(
            &self.ctx,
            target,
            mode,
            &draw_items,
            prefetched.cld.as_ref(),
            frame_count,
        ) {
            Ok(seq) => seq,
            Err(err) => {
                self.ctx.set_planar_mirror(None);
                self.ctx.set_map_visibility_filter(None);
                return (
                    make_error_entry(target, mode, err, t0.elapsed().as_secs_f64() * 1000.0),
                    0,
                    None,
                );
            }
        };
        self.ctx.set_planar_mirror(None);
        self.ctx.set_map_visibility_filter(None);

        let sample_frame = seq.frames.first().cloned();
        let frames_len = seq.frames.len();
        let entry = finalize_audit_entry(
            target,
            mode,
            &seq.frames,
            seq.clear_rgb,
            seq.reproj,
            seq.spatial,
            thresholds,
            out_dir,
            save_all_frames,
            t0.elapsed().as_secs_f64() * 1000.0,
        );
        (entry, frames_len, sample_frame)
    }

    fn audit_outdoor_anchor(
        &self,
        target: &SweepRoomTarget,
        mode: VisualSweepMode,
        frame_count: usize,
        thresholds: &SweepThresholds,
        out_dir: Option<&Path>,
        save_all_frames: bool,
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
        self.ctx
            .set_map_visibility_filter(evaluate_sweep_visibility_filter(target, mode));
        self.configure_mode(mode);
        let mut draw_items = Vec::new();
        pool.collect_draw_items(&mut draw_items);
        if draw_items.is_empty() {
            self.ctx.set_map_visibility_filter(None);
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

        let seq = match self.readback_ring.render_pipelined_sequence(
            &self.ctx,
            target,
            mode,
            &draw_items,
            cld_opt.as_ref(),
            frame_count,
        ) {
            Ok(seq) => seq,
            Err(err) => {
                self.ctx.set_map_visibility_filter(None);
                return (
                    make_error_entry(target, mode, err, t0.elapsed().as_secs_f64() * 1000.0),
                    0,
                );
            }
        };
        self.ctx.set_map_visibility_filter(None);
        let frames_len = seq.frames.len();
        let entry = finalize_audit_entry(
            target,
            mode,
            &seq.frames,
            seq.clear_rgb,
            seq.reproj,
            seq.spatial,
            thresholds,
            out_dir,
            save_all_frames,
            t0.elapsed().as_secs_f64() * 1000.0,
        );
        (entry, frames_len)
    }
}

/// Evaluates the 1:1 `SetDispOnOffMask` (`sh2pc.exe` `0x005b4760`) / `EvDispControlModelExec`
/// (`0x004a2f60`) visibility filter for a sweep target using a clean default campaign state so
/// mutually-exclusive coplanar `.map` `geo_id` variants (e.g. `ap42` TV-off/TV-on walls
/// `0x0104`/`0x0105` and floors `0x0001`/`0x0002`) are never rendered simultaneously.
fn evaluate_sweep_visibility_filter(
    target: &SweepRoomTarget,
    mode: VisualSweepMode,
) -> Option<MapPartVisibilityFilter> {
    let scenario = if target.stage_id >= 53 {
        ScenarioKind::BornFromAWish
    } else {
        ScenarioKind::LetterFromSilentHeaven
    };
    let mut sim = SimulationCore::new(scenario);
    sim.scenario.current_stage = target.stage_id;
    sim.scenario.player_position = Vec3::from_array(target.spawn_pos_mm);
    let mut stage_parts = StagePartsState::default();
    evaluate_map_visibility_filter(
        &sim,
        &mut stage_parts,
        target.stage_id,
        target.room_name_id,
        0,
        0.0,
        0.0,
        mode == VisualSweepMode::Enhanced,
        &[],
    )
}
