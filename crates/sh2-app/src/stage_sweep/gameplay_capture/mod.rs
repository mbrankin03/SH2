//! Headless 60 Hz gameplay runner + 30 fps 3D `wgpu` frame recorder (`--headless-gameplay`).
//!
//! Runs any built-in deterministic `.replay` route (`er01_restroom_explore`,
//! `ob01_observation_deck`, `ca_forest_trail`, `ap_woodside_apartments`, `hp_brookhaven_combat`)
//! through [`CampaignReplayRunner::run_with_state_dump`] (real `.cld` collision, `.cam` rails,
//! `CampaignOrchestrator`, `AiSubsystem`, `CombatArena`) and renders every 2nd tick (30 fps)
//! using [`RenderContext::new_headless`] with the actual retail `.map` (or `2x2` outdoor streamed
//! tiles), James (`hhh_jms.mdl`), and active enemies (`nse.mdl`, `scu.mdl`, `mkn.mdl`).

mod rig;
mod scene;

use std::collections::{HashMap, HashSet};
use std::path::Path;

use glam::{Mat4, Vec3};
use sh2_assets::AssetPathResolver;
use sh2_core::campaign::replay::{
    built_in_replay_routes, find_built_in_route, CampaignReplayRunner, ReplayRunConfig,
    TickStateSnapshot,
};
use sh2_renderer::post::PostUniforms;
use sh2_renderer::{RenderContext, RendererConfig};

use crate::stage_sweep::enemy_sweep::render::{create_readback_staging, readback_ldr_rgba};
use crate::stage_sweep::report::save_rgba_png;

use rig::{enemy_asset_paths, select_enemy_clip, select_james_clip, LoadedRig};
use scene::{apply_replay_room_environment, ActiveStageScene, SkeletalDrawCall};

/// Offline QA capture horizontal resolution in pixels (`16:9` preview output).
const CAPTURE_WIDTH: u32 = 640;

/// Offline QA capture vertical resolution in pixels (`16:9` preview output).
const CAPTURE_HEIGHT: u32 = 360;

/// Offline QA capture vertical FOV in degrees for headless replay framing.
const CAPTURE_VFOV_DEG: f32 = 48.0;

/// Offline QA capture reverse-Z near clip plane in PS2 world millimeters.
const CAPTURE_NEAR_MM: f32 = 25.0;

/// Offline QA capture reverse-Z far clip plane in PS2 world millimeters.
const CAPTURE_FAR_MM: f32 = 120_000.0;

/// Minimum squared eye-to-target distance (PS2 mm^2) before substituting the offline chase camera.
const FALLBACK_CAM_MIN_DIST_SQ: f32 = 100.0;

/// Offline fallback chase camera backward offset behind James in PS2 world mm.
const FALLBACK_CAM_BACK_MM: f32 = 1_900.0;

/// Offline fallback chase camera elevation above James's feet in PS2 world mm (`-Y` is up).
const FALLBACK_CAM_UP_MM: f32 = 1_650.0;

/// Offline fallback chase camera forward look-ahead distance in PS2 world mm.
const FALLBACK_CAM_LOOK_AHEAD_MM: f32 = 600.0;

/// Offline fallback chase camera target height above James's feet in PS2 world mm (`-Y` is up).
const FALLBACK_CAM_LOOK_UP_MM: f32 = 1_200.0;

/// Summary returned by [`run_headless_gameplay_capture`].
#[derive(Debug, Clone)]
pub struct HeadlessGameplaySummary {
    /// Route ID executed.
    pub route_id: String,
    /// Total 60 Hz gameplay ticks simulated.
    pub total_ticks: usize,
    /// Total 30 fps 3D frames rendered to PNG.
    pub frames_rendered: usize,
    /// Final room ID reached.
    pub final_room: String,
    /// Final player position in PS2 mm.
    pub final_pos_mm: [f32; 3],
    /// Output directory containing `frame_NNN.png` and `trace.json`.
    pub out_dir: String,
}

/// Runs a built-in `.replay` gameplay route headlessly through `CampaignReplayRunner` and renders
/// 30 fps 3D `wgpu` PNG frames into `out_dir`.
pub fn run_headless_gameplay_capture(
    route_id: &str,
    out_dir: &Path,
) -> Result<HeadlessGameplaySummary, String> {
    let route = find_built_in_route(route_id).ok_or_else(|| {
        let available: Vec<&str> = built_in_replay_routes().iter().map(|r| r.id).collect();
        format!(
            "Unknown replay route '{route_id}'. Available: {}",
            available.join(", ")
        )
    })?;

    let resolver = AssetPathResolver::resolve();
    if !resolver.data_dir.is_dir() {
        return Err(format!(
            "Retail Silent Hill 2 data/ directory not found at {}",
            resolver.data_dir.display()
        ));
    }
    std::fs::create_dir_all(out_dir)
        .map_err(|e| format!("Failed to create {}: {e}", out_dir.display()))?;

    // 1. Run full deterministic 60 Hz headless gameplay via CampaignReplayRunner
    let exec = CampaignReplayRunner::run_with_state_dump(
        &route.recording,
        &resolver,
        &ReplayRunConfig::default(),
    )
    .map_err(|e| format!("CampaignReplayRunner failed: {e}"))?;

    let trace_json = serde_json::to_string_pretty(&exec.dump)
        .map_err(|e| format!("Failed to serialize ReplayStateDump: {e}"))?;
    std::fs::write(out_dir.join("trace.json"), trace_json)
        .map_err(|e| format!("Failed to write trace.json: {e}"))?;

    let snaps = &exec.dump.ticks;
    let first = snaps
        .first()
        .ok_or_else(|| "ReplayStateDump produced 0 ticks".to_string())?;

    // 2. Initialize headless wgpu renderer, active stage geometry, James, and all enemy species
    // appearing at any tick in the replay.
    let ctx = RenderContext::new_headless(RendererConfig {
        width: CAPTURE_WIDTH,
        height: CAPTURE_HEIGHT,
        enable_hdr: true,
        enable_fog: true,
        enable_post: true,
    })
    .ok_or_else(|| "No headless wgpu GPU adapter available for --headless-gameplay".to_string())?;
    let staging = create_readback_staging(&ctx);

    let mut active_key = (first.stage_id, first.room_id.clone());
    let mut active_scene = ActiveStageScene::load_for_tick(&ctx, &resolver, first)?;

    let jms_rig = LoadedRig::load(
        &ctx,
        &resolver.data_dir,
        "chr/jms/hhh_jms.mdl",
        "chr/jms/jms_basic1.anm",
    )?;
    let enemy_rigs = preload_replay_enemy_rigs(&ctx, &resolver, snaps);

    let aspect = (CAPTURE_WIDTH as f32) / (CAPTURE_HEIGHT as f32);
    let proj = sh2_renderer::perspective_rh_reverse_z(
        CAPTURE_VFOV_DEG.to_radians(),
        aspect,
        CAPTURE_NEAR_MM,
        CAPTURE_FAR_MM,
    );
    ctx.update_post(&PostUniforms {
        grain_intensity: 0.0,
        motion_blur_strength: 0.0,
        time: 0.0,
        frame_count: 0,
        flags: 0,
        ..Default::default()
    });

    // 3. Render every 2nd tick (30 fps), reloading map geometry on stage/room transitions.
    let mut frames_rendered = 0usize;
    let mut prev_pos = Vec3::from_array(first.player_pos_mm);

    for (idx, snap) in snaps.iter().enumerate() {
        if idx % 2 != 0 {
            continue;
        }
        if active_key.0 != snap.stage_id || active_key.1 != snap.room_id {
            active_scene = ActiveStageScene::load_for_tick(&ctx, &resolver, snap)?;
            active_key = (snap.stage_id, snap.room_id.clone());
        }
        render_replay_tick(
            &ctx,
            &staging,
            &mut active_scene,
            &jms_rig,
            &enemy_rigs,
            snap,
            &mut prev_pos,
            frames_rendered,
            proj,
            out_dir,
        )?;
        frames_rendered += 1;
    }

    let last = snaps.last().unwrap_or(first);
    Ok(HeadlessGameplaySummary {
        route_id: route.id.to_string(),
        total_ticks: snaps.len(),
        frames_rendered,
        final_room: last.room_id.clone(),
        final_pos_mm: last.player_pos_mm,
        out_dir: out_dir.display().to_string(),
    })
}

fn preload_replay_enemy_rigs(
    ctx: &RenderContext,
    resolver: &AssetPathResolver,
    snaps: &[TickStateSnapshot],
) -> HashMap<String, LoadedRig> {
    let mut seen_species: HashSet<&str> = HashSet::new();
    let mut rigs: HashMap<String, LoadedRig> = HashMap::new();
    for snap in snaps {
        for e in &snap.enemies {
            if !seen_species.insert(e.species.as_str()) {
                continue;
            }
            if let Some((mdl, anm)) = enemy_asset_paths(&e.species) {
                match LoadedRig::load(ctx, &resolver.data_dir, mdl, anm) {
                    Ok(rig) => {
                        rigs.insert(e.species.clone(), rig);
                    }
                    Err(err) => {
                        tracing::warn!(
                            species = %e.species,
                            mdl,
                            anm,
                            "Skipping headless gameplay enemy rig that failed to load: {err}"
                        );
                    }
                }
            }
        }
    }
    rigs
}

/// Resolves the camera `(eye, target)` in PS2 world mm for a replay tick, falling back to an
/// offline chase camera behind James if the recorded camera is non-finite or degenerate.
fn resolve_tick_camera(
    recorded_eye: [f32; 3],
    recorded_target: [f32; 3],
    player_pos: Vec3,
    player_yaw_rad: f32,
) -> (Vec3, Vec3) {
    let eye = Vec3::from_array(recorded_eye);
    let target = Vec3::from_array(recorded_target);
    if eye.is_finite()
        && target.is_finite()
        && eye.distance_squared(target) >= FALLBACK_CAM_MIN_DIST_SQ
    {
        return (eye, target);
    }
    let (s, c) = player_yaw_rad.sin_cos();
    let fallback_eye = player_pos
        + Vec3::new(
            -s * FALLBACK_CAM_BACK_MM,
            -FALLBACK_CAM_UP_MM,
            -c * FALLBACK_CAM_BACK_MM,
        );
    let fallback_target = player_pos
        + Vec3::new(
            s * FALLBACK_CAM_LOOK_AHEAD_MM,
            -FALLBACK_CAM_LOOK_UP_MM,
            c * FALLBACK_CAM_LOOK_AHEAD_MM,
        );
    (fallback_eye, fallback_target)
}

#[allow(clippy::too_many_arguments)]
fn render_replay_tick(
    ctx: &RenderContext,
    staging: &wgpu::Buffer,
    active_scene: &mut ActiveStageScene,
    jms_rig: &LoadedRig,
    enemy_rigs: &HashMap<String, LoadedRig>,
    snap: &TickStateSnapshot,
    prev_pos: &mut Vec3,
    frame_num: usize,
    proj: Mat4,
    out_dir: &Path,
) -> Result<(), String> {
    let p_pos = Vec3::from_array(snap.player_pos_mm);
    let step_mm = p_pos.distance(*prev_pos);
    *prev_pos = p_pos;

    let (eye, target) = resolve_tick_camera(
        snap.camera_eye_mm,
        snap.camera_target_mm,
        p_pos,
        snap.player_yaw_rad,
    );
    let view = Mat4::look_at_rh(eye, target, Vec3::NEG_Y);
    ctx.update_camera_with_mode(proj * view, proj.inverse(), eye, 0.0);
    apply_replay_room_environment(ctx, snap, p_pos, eye, target);

    let j_clip = select_james_clip(step_mm);
    let j_skin = jms_rig.skin_for_clip(j_clip, frame_num, p_pos, snap.player_yaw_rad);

    let mut enemy_skins: Vec<(&LoadedRig, Vec<[[f32; 4]; 4]>)> = Vec::new();
    for e in &snap.enemies {
        if let Some(rig) = enemy_rigs.get(&e.species) {
            let clip = select_enemy_clip(e);
            let skin = rig.skin_for_clip(clip, frame_num, Vec3::from_array(e.pos_mm), e.yaw_rad);
            enemy_skins.push((rig, skin));
        }
    }

    let mut draws: Vec<SkeletalDrawCall<'_>> = Vec::with_capacity(1 + enemy_skins.len());
    draws.push((&jms_rig.gpu, j_skin.as_slice(), Some(&jms_rig.tex)));
    for (rig, skin) in &enemy_skins {
        draws.push((&rig.gpu, skin.as_slice(), Some(&rig.tex)));
    }

    active_scene.render(ctx, snap.player_pos_mm, &draws);
    let rgba = readback_ldr_rgba(ctx, staging)?;
    save_rgba_png(
        &out_dir.join(format!("frame_{frame_num:03}.png")),
        CAPTURE_WIDTH,
        CAPTURE_HEIGHT,
        &rgba,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use rig::sample_clip_frame;
    use sh2_core::animation::JamesBasicClips;

    #[test]
    fn unknown_route_error_lists_all_built_in_routes() {
        let err = run_headless_gameplay_capture("nonexistent_route", Path::new("reports/tmp"))
            .expect_err("unknown route should return Err");
        assert!(err.contains("Unknown replay route 'nonexistent_route'"));
        for route in built_in_replay_routes() {
            assert!(
                err.contains(route.id),
                "error should list built-in route '{}': {err}",
                route.id
            );
        }
    }

    #[test]
    fn resolve_tick_camera_falls_back_on_degenerate_or_nan_input() {
        let p = Vec3::new(1000.0, 0.0, 2000.0);
        let (eye, tgt) = resolve_tick_camera([f32::NAN; 3], [0.0; 3], p, 0.0);
        assert!(eye.is_finite() && tgt.is_finite());
        assert!(eye.distance(tgt) > 1_000.0);

        let (eye2, tgt2) = resolve_tick_camera([100.0, 0.0, 100.0], [100.0, 0.0, 100.0], p, 0.0);
        assert!(eye2.distance(tgt2) > 1_000.0);

        let (valid_eye, valid_tgt) =
            resolve_tick_camera([0.0, -1000.0, 0.0], [500.0, -1000.0, 500.0], p, 0.0);
        assert_eq!(valid_eye, Vec3::new(0.0, -1000.0, 0.0));
        assert_eq!(valid_tgt, Vec3::new(500.0, -1000.0, 500.0));
    }

    #[test]
    fn sample_clip_frame_stays_within_verified_clip_and_total_frames() {
        assert_eq!(sample_clip_frame(JamesBasicClips::IDLE, 0, 0), 0);
        for f in 0..120 {
            let idx = sample_clip_frame(JamesBasicClips::WALK, f, 700);
            assert!((JamesBasicClips::WALK.start_frame as usize
                ..=JamesBasicClips::WALK.end_frame as usize)
                .contains(&idx));
        }
        // Clamps safely when total_frames is smaller than clip.end_frame
        assert_eq!(sample_clip_frame(JamesBasicClips::WALK, 10, 5), 4);
    }
}
