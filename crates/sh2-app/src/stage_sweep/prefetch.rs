//! Parallel background CPU `.map` + texture prefetcher and audit finalization helpers for
//! [`super::harness::HeadlessRoomHarness`] (`SH2-290`).

use std::path::{Path, PathBuf};
use std::sync::{mpsc, Arc};

use sh2_assets::formats::map::MapFile;
use sh2_assets::{parse_cld, CldFile, TextureLoader};
use sh2_core::config::FogQuality;
use sh2_core::fog::{evaluate_stage_fog_with_fixes, room_id_from_stage_code, RoomFogContext};
use sh2_core::lighting::resolve_room_night_or_day;
use sh2_renderer::fog::FogUniforms;
use sh2_renderer::light::{SpotlightUniforms, PS2_DEFAULT_FLASHLIGHT_FAR_MM};
use sh2_renderer::post::PS2_DEFAULT_DAY_CLEAR_RGBA;
use sh2_renderer::{
    classify_map_texture_uv_layout, prepare_4k_map_normal_cpu_for_layout,
    prepare_map_texture_from_map_tex_with_policy, MapCutoutMipPolicy, PreparedGpuTexture,
    RenderContext,
};

use super::allowlist::filter_allowlisted_anomalies_for_mode;
use super::catalog::{SweepRoomTarget, SweepTargetKind};
use super::metrics::{
    compute_luminance_and_void, evaluate_anomalies, rgba_to_luma_bt601, AnomalyFlag,
    LuminanceStats, SpatialInvariants, SweepThresholds, SWEEP_HEIGHT, SWEEP_WIDTH,
};
use super::oscillation::{compute_tile_oscillation_with_reprojection, RotationReprojection};
use super::report::{
    build_four_frame_contact_strip, render_amplified_magenta_heatmap, save_rgba_png,
    RoomVisualAuditEntry, VisualSweepMode,
};

/// Pre-decoded albedo + optional normal/roughness GPU texture upload tuple with UV wrap flags.
pub(super) type PreparedMaterialEntry =
    (PreparedGpuTexture, Option<PreparedGpuTexture>, bool, bool);

/// Pre-decoded CPU payload for one indoor room + mode, produced by the background prefetcher.
pub(super) struct PrefetchedIndoorRoom {
    pub target_idx: usize,
    pub mode: VisualSweepMode,
    pub map: Result<MapFile, String>,
    pub cld: Option<CldFile>,
    pub prepared_materials: Vec<Option<PreparedMaterialEntry>>,
}

/// Spawns a bounded multi-worker CPU prefetcher pool (`2..=8` threads) that parses `.map` +
/// `.cld` and prepares textures ahead of the GPU render loop.
pub(super) fn spawn_indoor_prefetcher(
    targets: Vec<SweepRoomTarget>,
    jobs: Vec<(usize, VisualSweepMode)>,
    data_dir: PathBuf,
    sh2e_dir: Option<PathBuf>,
    supports_bc: bool,
) -> mpsc::Receiver<PrefetchedIndoorRoom> {
    let workers = std::thread::available_parallelism()
        .map(|n| n.get().clamp(2, 8))
        .unwrap_or(4);
    let (tx, rx) = mpsc::sync_channel::<PrefetchedIndoorRoom>(workers * 2);
    let job_queue = Arc::new(std::sync::Mutex::new(jobs.into_iter()));
    let shared_targets = Arc::new(targets);

    for _ in 0..workers {
        let tx = tx.clone();
        let queue = Arc::clone(&job_queue);
        let targets = Arc::clone(&shared_targets);
        let data_dir = data_dir.clone();
        let sh2e_dir = sh2e_dir.clone();
        std::thread::spawn(move || {
            let loader = TextureLoader::new(&data_dir, sh2e_dir.as_deref());
            loop {
                let next_job = {
                    let Ok(mut guard) = queue.lock() else {
                        break;
                    };
                    guard.next()
                };
                let Some((target_idx, mode)) = next_job else {
                    break;
                };
                let target = &targets[target_idx];
                let enhanced = mode == VisualSweepMode::Enhanced;
                let map_res = loader
                    .load_map_for_enhancement(
                        &target.map_rel_path,
                        &target.room_id,
                        enhanced,
                        enhanced,
                    )
                    .map_err(|e| format!("MAP load {}: {e}", target.map_rel_path));
                let cld = target
                    .cld_rel_path
                    .as_ref()
                    .and_then(|rel| std::fs::read(data_dir.join(rel)).ok())
                    .and_then(|bytes| parse_cld(&bytes).ok());

                let prepared_materials = match &map_res {
                    Ok(map) => prepare_materials_cpu(map, &loader, enhanced, supports_bc),
                    Err(_) => Vec::new(),
                };

                if tx
                    .send(PrefetchedIndoorRoom {
                        target_idx,
                        mode,
                        map: map_res,
                        cld,
                        prepared_materials,
                    })
                    .is_err()
                {
                    break;
                }
            }
        });
    }
    rx
}

pub(crate) fn prepare_materials_cpu(
    map: &MapFile,
    loader: &TextureLoader,
    enhanced_4k: bool,
    supports_bc: bool,
) -> Vec<Option<PreparedMaterialEntry>> {
    let mut out = Vec::with_capacity(map.materials.len());
    let cutout_policy = MapCutoutMipPolicy::for_4k_albedo(enhanced_4k);
    for mat in &map.materials {
        let tid = u32::from(mat.texture_id);
        let uv_analysis = classify_map_texture_uv_layout(map, tid);
        let (wrap_u, wrap_v) = (uv_analysis.wrap_u, uv_analysis.wrap_v);
        let is_packed_atlas = !wrap_u && !wrap_v;
        let item = map.textures.get(&tid).and_then(|tex| {
            let prepared = prepare_map_texture_from_map_tex_with_policy(
                tex.clone(),
                supports_bc,
                is_packed_atlas,
                cutout_policy,
            )?;
            let norm_prep = if enhanced_4k {
                prepare_4k_map_normal_cpu_for_layout(
                    loader,
                    tid,
                    false,
                    supports_bc,
                    uv_analysis.layout,
                )
            } else {
                None
            };
            Some((prepared, norm_prep, wrap_u, wrap_v))
        });
        out.push(item);
    }
    out
}

#[allow(clippy::too_many_arguments)]
pub(super) fn finalize_audit_entry(
    target: &SweepRoomTarget,
    mode: VisualSweepMode,
    frames: &[Vec<u8>],
    clear_rgb: [u8; 3],
    reproj: Option<RotationReprojection>,
    spatial: SpatialInvariants,
    thresholds: &SweepThresholds,
    out_dir: Option<&Path>,
    save_all_frames: bool,
    elapsed_ms: f64,
) -> RoomVisualAuditEntry {
    let luma_frames: Vec<Vec<f32>> = frames.iter().map(|f| rgba_to_luma_bt601(f)).collect();
    let osc = compute_tile_oscillation_with_reprojection(
        &luma_frames,
        SWEEP_WIDTH,
        SWEEP_HEIGHT,
        reproj,
        None,
        thresholds,
    );
    let luma = frames
        .first()
        .map(|f| compute_luminance_and_void(f, clear_rgb, thresholds.clear_color_tolerance))
        .unwrap_or_default();

    let raw_flags = evaluate_anomalies(&luma, &osc, &spatial, thresholds);
    let (anomalies, allowlisted_anomalies) =
        filter_allowlisted_anomalies_for_mode(&target.room_id, mode, &raw_flags);
    let passed = anomalies.is_empty();

    let (strip_png, heatmap_png) = if !passed {
        if let Some(dir) = out_dir {
            let strip_name = format!("anomalies/{}_{}_strip.png", target.target_id, mode.tag());
            let heat_name = format!("anomalies/{}_{}_heatmap.png", target.target_id, mode.tag());
            let (sw, sh, strip_rgba) =
                build_four_frame_contact_strip(frames, SWEEP_WIDTH, SWEEP_HEIGHT);
            let _ = save_rgba_png(&dir.join(&strip_name), sw, sh, &strip_rgba);
            if let Some(base) = frames.get(osc.worst_frame_idx).or_else(|| frames.first()) {
                let heat_rgba = render_amplified_magenta_heatmap(
                    base,
                    &osc.per_pixel_osc_map,
                    SWEEP_WIDTH,
                    SWEEP_HEIGHT,
                    osc.max_tile_coords,
                );
                let _ = save_rgba_png(&dir.join(&heat_name), SWEEP_WIDTH, SWEEP_HEIGHT, &heat_rgba);
            }
            (Some(strip_name), Some(heat_name))
        } else {
            (None, None)
        }
    } else {
        (None, None)
    };

    if save_all_frames {
        if let (Some(dir), Some(first_frame)) = (out_dir, frames.first()) {
            let frame_name = format!("{}_{}.png", target.target_id, mode.tag());
            let _ = save_rgba_png(
                &dir.join(&frame_name),
                SWEEP_WIDTH,
                SWEEP_HEIGHT,
                first_frame,
            );
        }
    }

    RoomVisualAuditEntry {
        target_id: target.target_id.clone(),
        room_id: target.room_id.clone(),
        stage_id: target.stage_id,
        room_name_id: target.room_name_id,
        is_outdoor: matches!(target.kind, SweepTargetKind::OutdoorStage { .. }),
        spawn_pos_mm: target.spawn_pos_mm,
        initial_yaw_rad: target.initial_yaw_rad,
        mode,
        passed,
        max_tile_oscillation: osc.max_tile_score,
        max_tile_coords: osc.max_tile_coords,
        flagged_tile_count: osc.flagged_tile_count,
        worst_frame_idx: osc.worst_frame_idx,
        luminance: luma,
        spatial,
        anomalies,
        allowlisted_anomalies,
        strip_png,
        heatmap_png,
        elapsed_ms,
        note: None,
    }
}

pub(super) fn make_error_entry(
    target: &SweepRoomTarget,
    mode: VisualSweepMode,
    err: String,
    elapsed_ms: f64,
) -> RoomVisualAuditEntry {
    RoomVisualAuditEntry {
        target_id: target.target_id.clone(),
        room_id: target.room_id.clone(),
        stage_id: target.stage_id,
        room_name_id: target.room_name_id,
        is_outdoor: matches!(target.kind, SweepTargetKind::OutdoorStage { .. }),
        spawn_pos_mm: target.spawn_pos_mm,
        initial_yaw_rad: target.initial_yaw_rad,
        mode,
        passed: false,
        max_tile_oscillation: 0.0,
        max_tile_coords: (0, 0),
        flagged_tile_count: 0,
        worst_frame_idx: 0,
        luminance: LuminanceStats::default(),
        spatial: SpatialInvariants::default(),
        anomalies: vec![AnomalyFlag::AssetLoadError],
        allowlisted_anomalies: Vec::new(),
        strip_png: None,
        heatmap_png: None,
        elapsed_ms,
        note: Some(err),
    }
}

/// Synthetic QA-probe flashlight inner cone cosine for illuminating dark rooms during the
/// headless sweep (intentionally distinct from PS2 runtime `JmsSpotManager` / `0x0017ddd0`).
pub(super) const QA_SWEEP_FLASHLIGHT_INNER_COS: f32 = 0.90;

/// Synthetic QA-probe flashlight outer cone cosine for the headless sweep rig.
pub(super) const QA_SWEEP_FLASHLIGHT_OUTER_COS: f32 = 0.65;

/// Synthetic QA-probe neutral-warm flashlight RGB intensity for the headless sweep rig.
pub(super) const QA_SWEEP_FLASHLIGHT_COLOR_RGB: [f32; 3] = [1.5, 1.45, 1.35];

/// Synthetic QA-probe camera view-space fill coefficient (`0.3 * 1.0 * 0.25 = 0.075`).
pub(super) const QA_SWEEP_FLASHLIGHT_CAMERA_FILL_K: f32 = 0.075;

/// Synthetic QA-probe full-strength flashlight level (`1.0`).
pub(super) const QA_SWEEP_FLASHLIGHT_LEVEL: f32 = 1.0;

/// Uploads deterministic room lighting (`DrawEnvData` + synthetic QA-probe flashlight for
/// night/unmapped rooms) and frozen-time room fog (`evaluate_stage_fog_with_fixes`) onto `ctx`,
/// returning the expected clear-color RGB for void-ratio checks.
pub(super) fn configure_room_environment(
    ctx: &RenderContext,
    target: &SweepRoomTarget,
    mode: VisualSweepMode,
    eye: glam::Vec3,
    fwd: glam::Vec3,
) -> [u8; 3] {
    let enhanced = mode == VisualSweepMode::Enhanced;
    let (raw_draw_env, is_night) =
        resolve_room_night_or_day(target.stage_id, &target.room_id, false);
    let mut draw_env = raw_draw_env.copied();
    let packed_map_id = draw_env
        .as_ref()
        .and_then(sh2_core::lighting::packed_map_id_from_draw_env);
    if let Some(ref mut env) = draw_env {
        let mut hook_state = sh2_core::lighting::stage_draw_hooks::StageDrawHookState::default();
        let predraw = sh2_core::lighting::stage_draw_hooks::evaluate_stage_predraw_hooks(
            &mut hook_state,
            &sh2_core::lighting::stage_draw_hooks::StagePreDrawInput {
                packed_map_id: packed_map_id.unwrap_or(0),
                is_night,
                player_pos_mm: target.spawn_pos_mm,
                cam_pos_mm: [eye.x, eye.y, eye.z],
                cam_forward: [fwd.x, fwd.y, fwd.z],
                ..Default::default()
            },
        );
        predraw.apply_to_draw_env(env);
    }
    let is_bfw = target
        .room_id
        .get(..2)
        .is_some_and(|p| p.eq_ignore_ascii_case("ma"));
    let is_fog_room = sh2_core::fog::is_fog_room_stage_code(&target.room_id);
    let base_clear_rgba =
        draw_env.map(|e| e.effective_clear_color_rgba(is_night, is_bfw, is_fog_room));
    let clear_rgba = sh2_core::fog::resolve_final_boss_clear_color_rgba(
        base_clear_rgba,
        packed_map_id,
        eye.y,
        enhanced,
    );
    ctx.set_room_clear_color(is_night, clear_rgba);

    let flashlight_on = is_night || draw_env.is_none();
    let mut spot = SpotlightUniforms::default();
    if let Some(ref env) = draw_env {
        let profile = if enhanced {
            sh2_core::config::LightingProfile::NativeEnhanced
        } else {
            sh2_core::config::LightingProfile::Ps2Authentic
        };
        spot.set_draw_env_constants(env, 0.0, 0.0, is_night, profile);
    }
    if flashlight_on {
        spot.position = [eye.x, eye.y, eye.z, 1.0];
        spot.direction_inner = [fwd.x, fwd.y, fwd.z, QA_SWEEP_FLASHLIGHT_INNER_COS];
        spot.color_outer = [
            QA_SWEEP_FLASHLIGHT_COLOR_RGB[0],
            QA_SWEEP_FLASHLIGHT_COLOR_RGB[1],
            QA_SWEEP_FLASHLIGHT_COLOR_RGB[2],
            QA_SWEEP_FLASHLIGHT_OUTER_COS,
        ];
        spot.fill_and_range = [
            QA_SWEEP_FLASHLIGHT_CAMERA_FILL_K,
            PS2_DEFAULT_FLASHLIGHT_FAR_MM,
            QA_SWEEP_FLASHLIGHT_LEVEL,
            0.0,
        ];
    }
    ctx.update_spotlight(&spot);

    let ps2_room_id = room_id_from_stage_code(&target.room_id);
    let fog_eval = evaluate_stage_fog_with_fixes(
        &target.room_id,
        &RoomFogContext {
            room_id: ps2_room_id,
            james_pos_y_mm: target.spawn_pos_mm[1],
            camera_pos_y_mm: eye.y,
            flashlight_on,
            extended_observation_deck_range: enhanced,
            is_night_time_of_day: is_night,
        },
        enhanced,
    );
    let fog_quality = if enhanced {
        FogQuality::ModernVolumetric
    } else {
        FogQuality::ClassicPs2
    };
    let mut fog_u = FogUniforms::from_room_evaluation(&fog_eval, fog_quality, enhanced);
    fog_u.time = 0.0;
    ctx.update_fog(&fog_u);

    if let Some(c) = clear_rgba {
        [c[0], c[1], c[2]]
    } else if is_night {
        [0, 0, 0]
    } else if fog_eval.density <= 0.0 {
        // Matches `kari_sh2setGS_clearcolor` (`0x00175930`, `PS2_DEFAULT_DAY_CLEAR_RGBA`).
        [
            PS2_DEFAULT_DAY_CLEAR_RGBA[0],
            PS2_DEFAULT_DAY_CLEAR_RGBA[1],
            PS2_DEFAULT_DAY_CLEAR_RGBA[2],
        ]
    } else {
        [
            (fog_u.fog_color[0].clamp(0.0, 1.0) * 255.0) as u8,
            (fog_u.fog_color[1].clamp(0.0, 1.0) * 255.0) as u8,
            (fog_u.fog_color[2].clamp(0.0, 1.0) * 255.0) as u8,
        ]
    }
}
