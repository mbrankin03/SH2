//! Stage geometry loading (both single-room indoor `.map` and `2x2` outdoor tile streaming)
//! plus authentic `DrawEnvData` lighting & fog setup for `--headless-gameplay`.

use std::sync::Arc;
use std::time::{Duration, Instant};

use glam::Vec3;
use sh2_assets::{AssetPathResolver, TextureLoader};
use sh2_core::campaign::replay::TickStateSnapshot;
use sh2_core::campaign::resolve_stage_manifest;
use sh2_core::config::{FogQuality, LightingProfile, OutdoorStreamingMode, WorldTextureQuality};
use sh2_core::fog::{
    evaluate_stage_fog_with_fixes, is_fog_room_stage_code, room_id_from_stage_code, RoomFogContext,
};
use sh2_core::lighting::resolve_room_night_or_day;
use sh2_core::world::OutdoorTileStreamer;
use sh2_renderer::fog::FogUniforms;
use sh2_renderer::light::{SpotlightUniforms, PS2_DEFAULT_FLASHLIGHT_FAR_MM};
use sh2_renderer::skeletal::GpuSkeletalMesh;
use sh2_renderer::{GpuMap, GpuOutdoorTilePool, RenderContext};

use crate::stage_sweep::prefetch::{
    prepare_materials_cpu, QA_SWEEP_FLASHLIGHT_CAMERA_FILL_K, QA_SWEEP_FLASHLIGHT_COLOR_RGB,
    QA_SWEEP_FLASHLIGHT_INNER_COS, QA_SWEEP_FLASHLIGHT_LEVEL, QA_SWEEP_FLASHLIGHT_OUTER_COS,
};

/// Maximum synchronous wait time when priming outdoor `2x2` tiles for headless frame capture.
const OUTDOOR_TILE_PRIME_TIMEOUT: Duration = Duration::from_secs(10);

/// Skeletal draw call tuple forwarded to `RenderContext`.
pub(super) type SkeletalDrawCall<'a> = (
    &'a GpuSkeletalMesh,
    &'a [[[f32; 4]; 4]],
    Option<&'a [Arc<wgpu::BindGroup>]>,
);

/// Loaded stage geometry backing the current `(stage_id, room_id)` of a headless replay capture.
pub(super) enum ActiveStageScene {
    /// Single indoor `.map` room and its GPU texture bind groups.
    Indoor {
        gpu_map: GpuMap,
        tex_bgs: Vec<Arc<wgpu::BindGroup>>,
    },
    /// Outdoor `2x2` streamed `.map` tile pool (`ob01_observation_deck`, `ca_forest_trail`, etc.).
    Outdoor {
        stage_id: u16,
        streamer: OutdoorTileStreamer,
        pool: Box<GpuOutdoorTilePool>,
    },
}

impl ActiveStageScene {
    /// Loads either an indoor `.map` or an outdoor `2x2` [`GpuOutdoorTilePool`] for `snap`.
    pub(super) fn load_for_tick(
        ctx: &RenderContext,
        resolver: &AssetPathResolver,
        snap: &TickStateSnapshot,
    ) -> Result<Self, String> {
        let manifest = resolve_stage_manifest(snap.stage_id, Some(&snap.room_id), false, false);
        if manifest.is_outdoor {
            let mut streamer = OutdoorTileStreamer::new(OutdoorStreamingMode::ClassicPs2LoadBg2x2);
            let mut pool = GpuOutdoorTilePool::with_roots(
                resolver.data_dir.clone(),
                resolver.sh2e_dir.clone(),
                WorldTextureQuality::OriginalPs2,
                ctx.supports_bc_compression(),
            );
            sync_outdoor_tiles(
                ctx,
                &mut streamer,
                &mut pool,
                snap.stage_id,
                snap.player_pos_mm,
            );
            return Ok(Self::Outdoor {
                stage_id: snap.stage_id,
                streamer,
                pool: Box::new(pool),
            });
        }

        let loader = TextureLoader::new(resolver.data_dir.clone(), resolver.sh2e_dir.clone());
        let map = loader
            .load_map_for_enhancement(&manifest.map_rel_path, &snap.room_id, false, false)
            .map_err(|e| format!("load_map({}) failed: {e}", manifest.map_rel_path))?;
        let gpu_map = GpuMap::from_map(&ctx.device, &map);
        let prepared_mats =
            prepare_materials_cpu(&map, &loader, false, ctx.supports_bc_compression());
        let mut tex_bgs: Vec<Arc<wgpu::BindGroup>> = Vec::with_capacity(map.materials.len());
        for (idx, prep_opt) in prepared_mats.into_iter().enumerate() {
            let bg = match prep_opt {
                Some((prepared, norm_prep, wrap_u, wrap_v)) => ctx
                    .upload_prepared_texture_bind_group_with_normal(
                        &prepared,
                        norm_prep.as_ref(),
                        wrap_u,
                        wrap_v,
                        Some(&format!("{}_mat_{idx}", snap.room_id)),
                    ),
                None => Arc::clone(&ctx.default_texture_bind_group),
            };
            tex_bgs.push(bg);
        }
        Ok(Self::Indoor { gpu_map, tex_bgs })
    }

    /// Updates streamed outdoor tiles around `player_pos_mm` (no-op for indoor rooms) and renders
    /// both map geometry and skeletal characters onto `ctx`.
    pub(super) fn render(
        &mut self,
        ctx: &RenderContext,
        player_pos_mm: [f32; 3],
        draws: &[SkeletalDrawCall<'_>],
    ) {
        match self {
            Self::Indoor { gpu_map, tex_bgs } => {
                ctx.render_scene(Some(gpu_map), Some(tex_bgs), draws);
            }
            Self::Outdoor {
                stage_id,
                streamer,
                pool,
            } => {
                sync_outdoor_tiles(ctx, streamer, pool, *stage_id, player_pos_mm);
                let mut draw_items = Vec::new();
                pool.collect_draw_items(&mut draw_items);
                ctx.render_scene_multi_map(&draw_items, draws);
            }
        }
    }
}

fn sync_outdoor_tiles(
    ctx: &RenderContext,
    streamer: &mut OutdoorTileStreamer,
    pool: &mut GpuOutdoorTilePool,
    stage_id: u16,
    player_pos_mm: [f32; 3],
) {
    let plan = streamer.plan(stage_id, player_pos_mm[0], player_pos_mm[2]);
    let expected = plan.desired_blocks.clone();
    pool.apply_plan(&plan);

    let deadline = Instant::now() + OUTDOOR_TILE_PRIME_TIMEOUT;
    while Instant::now() < deadline {
        for block in pool.poll_uploads(ctx, 8) {
            streamer.mark_resident(block);
        }
        if expected.iter().all(|&b| pool.get(b).is_some()) {
            break;
        }
        std::thread::sleep(Duration::from_millis(2));
    }
}

/// Uploads authentic `DrawEnvData` lighting, room fog, clear color, and canonical QA-probe
/// night/flashlight fill (`prefetch::QA_SWEEP_FLASHLIGHT_*`) for the current replay tick.
pub(super) fn apply_replay_room_environment(
    ctx: &RenderContext,
    snap: &TickStateSnapshot,
    p_pos: Vec3,
    eye: Vec3,
    target: Vec3,
) {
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
        spot.direction_inner = [
            cam_fwd.x,
            cam_fwd.y,
            cam_fwd.z,
            QA_SWEEP_FLASHLIGHT_INNER_COS,
        ];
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
}
