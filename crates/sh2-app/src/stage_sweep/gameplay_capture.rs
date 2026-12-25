//! Headless 60 Hz gameplay runner + 30 fps 3D `wgpu` frame recorder (`--headless-gameplay`).
//!
//! Runs any built-in deterministic `.replay` route (`er01_restroom_explore`,
//! `ob01_observation_deck`, `ca_forest_trail`, `ap_woodside_apartments`, `hp_brookhaven_combat`)
//! through [`CampaignReplayRunner::run_with_state_dump`] (real `.cld` collision, `.cam` rails,
//! `CampaignOrchestrator`, `AiSubsystem`, `CombatArena`) and renders every 2nd tick (30 fps)
//! using [`RenderContext::new_headless`] with the actual retail `.map`, James (`hhh_jms.mdl`),
//! and active enemies (`nse.mdl`, `scu.mdl`).

use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;

use glam::{Mat4, Vec3};
use sh2_assets::formats::anm::{
    compute_bind_locals, compute_skin_matrices_with_inv, evaluate_pose, parse_anm, AnimationFile,
};
use sh2_assets::formats::mdls::{parse_mdl, ModelFile};
use sh2_assets::{AssetPathResolver, TextureLoader};
use sh2_core::campaign::replay::{
    find_built_in_route, CampaignReplayRunner, ReplayRunConfig, TickStateSnapshot,
};
use sh2_core::campaign::resolve_stage_manifest;
use sh2_core::config::{FogQuality, LightingProfile};
use sh2_core::fog::{
    evaluate_stage_fog_with_fixes, is_fog_room_stage_code, room_id_from_stage_code, RoomFogContext,
};
use sh2_core::lighting::resolve_room_night_or_day;
use sh2_renderer::fog::FogUniforms;
use sh2_renderer::light::{SpotlightUniforms, PS2_DEFAULT_FLASHLIGHT_FAR_MM};
use sh2_renderer::post::PostUniforms;
use sh2_renderer::skeletal::GpuSkeletalMesh;
use sh2_renderer::{GpuMap, RenderContext, RendererConfig};

use crate::stage_sweep::enemy_sweep::render::{
    compile_enemy_gpu_mesh, create_readback_staging, readback_ldr_rgba,
};
use crate::stage_sweep::prefetch::prepare_materials_cpu;
use crate::stage_sweep::report::save_rgba_png;

const CAPTURE_WIDTH: u32 = 640;
const CAPTURE_HEIGHT: u32 = 360;

struct LoadedRig {
    model: ModelFile,
    anm: AnimationFile,
    bind: Vec<[[f32; 4]; 4]>,
    gpu: GpuSkeletalMesh,
    tex: Vec<Arc<wgpu::BindGroup>>,
}

impl LoadedRig {
    fn load(
        ctx: &RenderContext,
        data_dir: &Path,
        mdl_rel: &str,
        anm_rel: &str,
    ) -> Result<Self, String> {
        let model = parse_mdl(
            &std::fs::read(data_dir.join(mdl_rel))
                .map_err(|e| format!("Failed to read {mdl_rel}: {e}"))?,
        )
        .map_err(|e| format!("parse_mdl({mdl_rel}) failed: {e}"))?;
        let anm = parse_anm(
            &std::fs::read(data_dir.join(anm_rel))
                .map_err(|e| format!("Failed to read {anm_rel}: {e}"))?,
            model.bone_count,
            &model.parents,
        )
        .map_err(|e| format!("parse_anm({anm_rel}) failed: {e}"))?;
        let bind = compute_bind_locals(&model.parents, &model.initial_matrices);
        let (gpu, tex) = compile_enemy_gpu_mesh(ctx, &model);
        Ok(Self {
            model,
            anm,
            bind,
            gpu,
            tex,
        })
    }

    fn skin_at(&self, frame_idx: usize, pos: Vec3, yaw: f32) -> Vec<[[f32; 4]; 4]> {
        let fi = frame_idx % self.anm.frames.len().max(1);
        let pose = evaluate_pose(&self.model.parents, &self.bind, &self.anm.frames[fi]);
        let mut skin = compute_skin_matrices_with_inv(&pose, &self.model.inv_initial_matrices);
        let (s, c) = yaw.sin_cos();
        let w = [
            [c, 0.0, s, pos.x],
            [0.0, 1.0, 0.0, pos.y],
            [-s, 0.0, c, pos.z],
            [0.0, 0.0, 0.0, 1.0],
        ];
        for m in &mut skin {
            let orig = *m;
            for r in 0..4 {
                for col in 0..4 {
                    m[r][col] = w[r][0] * orig[0][col]
                        + w[r][1] * orig[1][col]
                        + w[r][2] * orig[2][col]
                        + w[r][3] * orig[3][col];
                }
            }
        }
        skin
    }
}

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
        format!(
            "Unknown replay route '{route_id}'. Available: er01_restroom_explore, ob01_observation_deck, ca_forest_trail, ap_woodside_apartments, hp_brookhaven_combat"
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

    // 2. Initialize headless wgpu renderer and load room .map + James + any enemy rigs
    let ctx = RenderContext::new_headless(RendererConfig {
        width: CAPTURE_WIDTH,
        height: CAPTURE_HEIGHT,
        enable_hdr: true,
        enable_fog: true,
        enable_post: true,
    })
    .ok_or_else(|| "No headless wgpu GPU adapter available for --headless-gameplay".to_string())?;
    let staging = create_readback_staging(&ctx);

    let manifest = resolve_stage_manifest(first.stage_id, Some(&first.room_id), false, false);
    let loader = TextureLoader::new(resolver.data_dir.clone(), resolver.sh2e_dir.clone());
    let map = loader
        .load_map_for_enhancement(&manifest.map_rel_path, &first.room_id, false, false)
        .map_err(|e| format!("load_map({}) failed: {e}", manifest.map_rel_path))?;
    let gpu_map = GpuMap::from_map(&ctx.device, &map);
    let prepared_mats = prepare_materials_cpu(&map, &loader, false, ctx.supports_bc_compression());
    let mut map_tex_bgs: Vec<Arc<wgpu::BindGroup>> = Vec::with_capacity(map.materials.len());
    for (idx, prep_opt) in prepared_mats.into_iter().enumerate() {
        let bg = match prep_opt {
            Some((prepared, norm_prep, wrap_u, wrap_v)) => ctx
                .upload_prepared_texture_bind_group_with_normal(
                    &prepared,
                    norm_prep.as_ref(),
                    wrap_u,
                    wrap_v,
                    Some(&format!("{}_mat_{idx}", first.room_id)),
                ),
            None => Arc::clone(&ctx.default_texture_bind_group),
        };
        map_tex_bgs.push(bg);
    }

    let jms_rig = LoadedRig::load(
        &ctx,
        &resolver.data_dir,
        "chr/jms/hhh_jms.mdl",
        "chr/jms/jms_basic1.anm",
    )?;
    let mut enemy_rigs: HashMap<String, LoadedRig> = HashMap::new();
    for e in &first.enemies {
        if enemy_rigs.contains_key(&e.species) {
            continue;
        }
        let paths = match e.species.as_str() {
            "Nurse" => Some(("chr/nse/nse.mdl", "chr/nse/nse.anm")),
            "LyingFigure" => Some(("chr/scu/scu.mdl", "chr/scu/scu.anm")),
            "Mannequin" => Some(("chr/mkn/mkn.mdl", "chr/mkn/mkn.anm")),
            _ => None,
        };
        if let Some((m, a)) = paths {
            if let Ok(rig) = LoadedRig::load(&ctx, &resolver.data_dir, m, a) {
                enemy_rigs.insert(e.species.clone(), rig);
            }
        }
    }

    let aspect = (CAPTURE_WIDTH as f32) / (CAPTURE_HEIGHT as f32);
    let proj =
        sh2_renderer::perspective_rh_reverse_z(48.0_f32.to_radians(), aspect, 25.0, 120_000.0);
    ctx.update_post(&PostUniforms {
        grain_intensity: 0.0,
        motion_blur_strength: 0.0,
        time: 0.0,
        frame_count: 0,
        flags: 0,
        ..Default::default()
    });

    // 3. Render every 2nd tick (30 fps) using the live replay camera, player & enemy poses
    let mut frames_rendered = 0usize;
    let mut prev_pos = Vec3::from_array(first.player_pos_mm);

    for (idx, snap) in snaps.iter().enumerate() {
        if idx % 2 != 0 {
            continue;
        }
        render_replay_tick(
            &ctx,
            &staging,
            &gpu_map,
            &map_tex_bgs,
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

#[allow(clippy::too_many_arguments)]
fn render_replay_tick(
    ctx: &RenderContext,
    staging: &wgpu::Buffer,
    gpu_map: &GpuMap,
    map_tex_bgs: &[Arc<wgpu::BindGroup>],
    jms_rig: &LoadedRig,
    enemy_rigs: &HashMap<String, LoadedRig>,
    snap: &TickStateSnapshot,
    prev_pos: &mut Vec3,
    frame_num: usize,
    proj: Mat4,
    out_dir: &Path,
) -> Result<(), String> {
    let p_pos = Vec3::from_array(snap.player_pos_mm);
    let moved = p_pos.distance(*prev_pos);
    *prev_pos = p_pos;

    let mut eye = Vec3::from_array(snap.camera_eye_mm);
    let mut target = Vec3::from_array(snap.camera_target_mm);
    if !eye.is_finite() || !target.is_finite() || eye.distance_squared(target) < 100.0 {
        let (s, c) = snap.player_yaw_rad.sin_cos();
        eye = p_pos + Vec3::new(-s * 1_900.0, -1_650.0, -c * 1_900.0);
        target = p_pos + Vec3::new(s * 600.0, -1_200.0, c * 600.0);
    }

    let view = Mat4::look_at_rh(eye, target, Vec3::new(0.0, -1.0, 0.0));
    ctx.update_camera_with_mode(proj * view, proj.inverse(), eye, 0.0);

    // Apply authentic room DrawEnvData lighting + room fog (matching `prefetch::configure_room_environment`),
    // plus camera-aligned fill light in night/dark rooms so James and enemies remain clearly visible.
    let (draw_env, is_night) = resolve_room_night_or_day(snap.stage_id, &snap.room_id, false);
    let is_bfw = snap
        .room_id
        .get(..2)
        .is_some_and(|p| p.eq_ignore_ascii_case("ma"));
    let is_fog_room = is_fog_room_stage_code(&snap.room_id);
    let clear_rgba = draw_env.map(|e| e.effective_clear_color_rgba(is_night, is_bfw, is_fog_room));
    ctx.set_room_clear_color(is_night, clear_rgba);

    let flashlight_on = snap.flashlight_on || is_night || draw_env.is_none();
    let mut spot = SpotlightUniforms::default();
    if let Some(env) = draw_env {
        spot.set_draw_env_constants(env, 0.0, 0.0, is_night, LightingProfile::Ps2Authentic);
    }
    if flashlight_on {
        let cam_fwd = (target - eye).normalize_or_zero();
        spot.position = [eye.x, eye.y, eye.z, 1.0];
        spot.direction_inner = [cam_fwd.x, cam_fwd.y, cam_fwd.z, 0.90];
        spot.color_outer = [1.5, 1.45, 1.35, 0.65];
        spot.fill_and_range = [0.075, PS2_DEFAULT_FLASHLIGHT_FAR_MM, 1.0, 0.0];
    }
    ctx.update_spotlight(&spot);

    let ps2_room_id = room_id_from_stage_code(&snap.room_id);
    let fog_eval = evaluate_stage_fog_with_fixes(
        &snap.room_id,
        &RoomFogContext {
            room_id: ps2_room_id,
            james_pos_y_mm: p_pos.y,
            camera_pos_y_mm: eye.y,
            flashlight_on,
            extended_observation_deck_range: false,
            is_night_time_of_day: is_night,
        },
        false,
    );
    let mut fog_u = FogUniforms::from_room_evaluation(&fog_eval, FogQuality::ClassicPs2, false);
    fog_u.time = 0.0;
    ctx.update_fog(&fog_u);

    // Pick James walk cycle when moving vs idle breathing when stationary
    let j_frame = if moved > 2.5 {
        30 + (frame_num % 28)
    } else {
        frame_num % 28
    };
    let j_skin = jms_rig.skin_at(j_frame, p_pos, snap.player_yaw_rad);

    let mut enemy_skins: Vec<(&LoadedRig, Vec<[[f32; 4]; 4]>)> = Vec::new();
    for e in &snap.enemies {
        if let Some(rig) = enemy_rigs.get(&e.species) {
            let ef = if e.is_dead {
                rig.anm.frames.len().saturating_sub(1)
            } else {
                frame_num % rig.anm.frames.len().clamp(1, 40)
            };
            let skin = rig.skin_at(ef, Vec3::from_array(e.pos_mm), e.yaw_rad);
            enemy_skins.push((rig, skin));
        }
    }

    type SkeletalDrawCall<'a> = (
        &'a GpuSkeletalMesh,
        &'a [[[f32; 4]; 4]],
        Option<&'a [Arc<wgpu::BindGroup>]>,
    );
    let mut draws: Vec<SkeletalDrawCall<'_>> = Vec::with_capacity(1 + enemy_skins.len());
    draws.push((&jms_rig.gpu, j_skin.as_slice(), Some(&jms_rig.tex)));
    for (rig, skin) in &enemy_skins {
        draws.push((&rig.gpu, skin.as_slice(), Some(&rig.tex)));
    }

    ctx.render_scene(Some(gpu_map), Some(map_tex_bgs), &draws);
    let rgba = readback_ldr_rgba(ctx, staging)?;
    save_rgba_png(
        &out_dir.join(format!("frame_{frame_num:03}.png")),
        CAPTURE_WIDTH,
        CAPTURE_HEIGHT,
        &rgba,
    )
}
