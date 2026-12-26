//! Stage room ID resolution, `.fcl` file caching, and per-frame room fog evaluation helpers
//! extracted from `atmosphere.rs` for modularity and file-size headroom (`SH2-238`, `SH2-288`).

use sh2_core::config::VideoOptions;
use sh2_core::fog::{
    evaluate_stage_fog_for_scenario, room_id_from_stage_code, RoomFogContext, RoomFogEvaluation,
    R_OBSV_DECK_ID,
};
use sh2_renderer::fog::FogUniforms;
use sh2_ui::menu::TestRoomKind;

/// Resolves the active room code for atmosphere fog, `.fcl` zone lookup, and stage post-FX:
/// whenever an active `DramaDemo` cutscene locks gameplay input (e.g. `knife_agl` playing on
/// `"ap84"` while `ScenarioState::current_room` is `"ap92"`), uses the cutscene's `stage_name`
/// instead of `current_room` (`SH2-407`).
#[must_use]
pub(crate) fn resolve_active_atmosphere_room_code<'a>(
    current_room: &'a str,
    active_cutscene_stage_name: Option<&'a str>,
) -> &'a str {
    active_cutscene_stage_name
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(current_room)
}

/// Resolves the canonical PS2/PC `room_id` from `ScenarioState::current_room`, falling back to
/// `R_OBSV_DECK_ID` **only** when `current_room` is empty (standalone test-room mode) so live
/// campaign indoor rooms (e.g. `ap22`, `ap50`, `hp*`, `ps*`, `rr*`) never inherit Observation
/// Deck outdoor fog (`SH2-238`).
pub(crate) fn resolve_ps2_room_id(current_room: &str, active_test_room: TestRoomKind) -> u32 {
    let trimmed = current_room.trim();
    if !trimmed.is_empty() {
        return room_id_from_stage_code(trimmed);
    }
    if matches!(
        active_test_room,
        TestRoomKind::ObservationDeck | TestRoomKind::SyntheticFogRunway
    ) {
        R_OBSV_DECK_ID
    } else {
        0
    }
}

/// Evaluates per-frame game-wide room fog (`evaluate_stage_fog_with_fixes`) and applies it to
/// `base_fog` whenever a live stage/room code or mapped `ps2_room_id` is active, followed by
/// `VideoOptions` (`fog_quality`, `volumetric_light`) (`SH2-238`).
#[allow(clippy::too_many_arguments)]
pub(crate) fn evaluate_effective_room_fog(
    base_fog: &FogUniforms,
    current_room: &str,
    ps2_room_id: u32,
    player_pos_y_mm: f32,
    camera_pos_y_mm: f32,
    flashlight_on: bool,
    is_night_time_of_day: bool,
    scenario: sh2_core::scenario::ScenarioKind,
    video: &VideoOptions,
    enable_sh2ee_world_fixes: bool,
) -> (FogUniforms, RoomFogEvaluation) {
    let room_eval = evaluate_stage_fog_for_scenario(
        current_room,
        &RoomFogContext {
            room_id: ps2_room_id,
            james_pos_y_mm: player_pos_y_mm,
            camera_pos_y_mm,
            flashlight_on,
            extended_observation_deck_range: enable_sh2ee_world_fixes,
            is_night_time_of_day,
        },
        scenario,
        enable_sh2ee_world_fixes,
    );
    let mut effective_fog = *base_fog;
    if ps2_room_id != 0 || !current_room.trim().is_empty() {
        effective_fog.apply_room_evaluation(&room_eval);
    }
    effective_fog.apply_video_options(video.fog_quality, video.volumetric_light);
    (effective_fog, room_eval)
}

/// Loads and caches the active stage's `.fcl` file (`fogSetCollision` `0x0016c8a0`) keyed by its
/// relative path under `data/bg/`.
///
/// Falls back to `data/bg/ob/obGB.fcl` **only** when `current_room` is empty (standalone
/// `ObservationDeck` / `SyntheticFogRunway` test room), never for live campaign indoor stages
/// like `ap22` or `ap50` (`SH2-238`).
pub(super) fn load_or_get_stage_fcl<'a>(
    cache: &'a mut Option<(String, Option<sh2_assets::FclFile>)>,
    current_room: &str,
    player_pos_mm: [f32; 3],
    active_test_room: TestRoomKind,
) -> Option<&'a sh2_assets::FclFile> {
    let trimmed = current_room.trim();
    let prev_rel = cache.as_ref().map(|(rel, _)| rel.as_str());
    let fcl_rel = if trimmed.is_empty() {
        if matches!(
            active_test_room,
            TestRoomKind::ObservationDeck | TestRoomKind::SyntheticFogRunway
        ) {
            Some("data/bg/ob/obGB.fcl")
        } else {
            None
        }
    } else {
        sh2_assets::fcl_rel_path_for_stage_pos(trimmed, player_pos_mm, prev_rel)
    }?;

    let needs_load = match cache.as_ref() {
        Some((cached_rel, _)) => cached_rel != fcl_rel,
        None => true,
    };
    if needs_load {
        let resolver = sh2_assets::AssetPathResolver::resolve();
        let full_path = resolver.game_root.join(fcl_rel);
        let parsed = std::fs::read(&full_path)
            .ok()
            .and_then(|bytes| sh2_assets::parse_fcl(&bytes).ok());
        *cache = Some((fcl_rel.to_string(), parsed));
    }

    cache.as_ref().and_then(|(_, fcl)| fcl.as_ref())
}

/// Converts a parsed retail `.fcl` `FclFogEnv` into runtime [`sh2_core::fog::FogEnvParams`],
/// preserving SH2:EE ultrawide Observation Deck expansion when enabled.
pub(super) fn fcl_env_to_runtime_params(
    env: &sh2_assets::FclFogEnv,
    ps2_room_id: u32,
    room_eval: &RoomFogEvaluation,
    enable_sh2ee_world_fixes: bool,
) -> sh2_core::fog::FogEnvParams {
    let base_count = usize::try_from(env.part_num.max(0)).unwrap_or(0);
    let base_area = f32::from(env.area.max(1));
    let (part_num, range_x_mm, range_z_mm) =
        if ps2_room_id == R_OBSV_DECK_ID && enable_sh2ee_world_fixes {
            (
                room_eval.particle_count,
                room_eval.particle_range_x_mm,
                base_area,
            )
        } else {
            (base_count, base_area, base_area)
        };
    sh2_core::fog::FogEnvParams {
        part_num,
        range_x_mm,
        range_z_mm,
        size_mm: f32::from(env.size.max(1)),
        soft_thickness_mm: f32::from(env.p3.max(1)),
        y_fix_mm: f32::from(env.y_fix),
        alt_fade_y_mm: f32::from(env.p5),
        alt_fade_span_mm: f32::from(env.p6),
        alpha_boost_y_mm: f32::from(env.p7),
        wind_type: env.wind_type,
        flags: env.flags,
        subdiv: env.subdiv,
        alpha_u8: env.alpha,
        grid_repulsion: env.grid_repulsion_f14,
    }
}
