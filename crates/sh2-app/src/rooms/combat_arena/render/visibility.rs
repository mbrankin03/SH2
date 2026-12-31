//! Per-frame `.map` `geo_id` display-control visibility filter synchronization (`stageparts.c`
//! `EvDispControlModelExec` `0x001ad5e0` / `sh2pc.exe` `0x004a2f60` / `SetDispOnOffMask`
//! `0x005b4760`).
//!
//! Extracted from `combat_arena/render/scene.rs` to keep `scene.rs` below the 600 LOC ceiling
//! (`AGENTS.md` §2). In live campaign mode, consumes `CampaignEffects::map_visibility_filter`
//! directly (unified `stageparts` + Act 1 `door_overrides` + `horror_triggers` `model_states`).
//! Falls back to Act 1 evaluation only in standalone non-campaign test rooms.

use crate::state::AppState;
use sh2_core::events::stages_act1::{
    act1_eval_alltime_and_room, Act1StageId, Act1VanillaFixesConfig,
};
use sh2_ui::menu::TestRoomKind;

/// Fast FNV-1a 64-bit hash over the 2048-byte `EventFlags` bitset (`SH2-182`).
#[inline]
fn event_flags_fingerprint(flags: &sh2_core::EventFlags) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    let (chunks, _) = flags.as_bytes().as_chunks::<8>();
    for chunk in chunks {
        h ^= u64::from_le_bytes(*chunk);
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    h
}

/// Returns `true` when an active `DramaDemo` cutscene owns rendering with loaded actor assets.
#[inline]
pub(super) fn is_render_cutscene_active(state: &AppState) -> bool {
    let campaign_in_demo = matches!(
        state.campaign_orchestrator.as_ref().map(|o| &o.phase),
        Some(sh2_core::campaign::CampaignPhase::DramaDemo { .. })
    );
    state.drama_demo_session.as_ref().is_some_and(|s| {
        (s.player.locks_gameplay_input() || campaign_in_demo)
            && s.actor_assets.iter().any(|a| a.is_some())
    })
}

/// Syncs `.map` sub-mesh visibility overrides to [`sh2_renderer::RenderContext`].
///
/// - In live campaign mode (`state.campaign_orchestrator.is_some()`): forwards the unified
///   [`sh2_core::events::stageparts::MapPartVisibilityFilter`] emitted by `sh2-core::campaign`
///   (`stageparts_tick` + Act 1 `door_overrides` + `horror_triggers` `model_states`), including
///   during `DramaDemo` cutscenes (`sh2pc.exe` `stg_apart_e2f` `EvAllTime` `0x0059bc42..0x0059bd05`
///   -> `EvDispControlModelExec` `0x004a2f60` -> `SetDispOnOffMask` `0x005b4760`, `SH2-362`).
/// - In standalone test rooms (no `CampaignOrchestrator`): clears overrides during cutscenes,
///   otherwise evaluates Act 1 `door_overrides` guarded by `(cutscene_active, stage, room_id, flags_hash)`.
pub(super) fn sync_map_geo_visibility_overrides(
    state: &mut AppState,
    is_ob01: bool,
    room_id: u8,
    cutscene_active: bool,
    player_pos: glam::Vec3,
) {
    if state.campaign_orchestrator.is_some() {
        // Unified campaign visibility filter is synced directly from `CampaignEffects` in
        // `campaign_room/effects.rs` (persisting across `DramaDemo` cutscenes per `sh2pc.exe`
        // `SetDispOnOffMask` `0x005b4760` so mutually-exclusive coplanar `geo_id` variants like
        // `ap42` TV-off/TV-on walls never Z-fight during `kao.dds`, `SH2-362`); clear the
        // standalone dirty key so any future test room re-evaluates cleanly.
        state.last_map_geo_vis_key = None;
        return;
    }

    if cutscene_active {
        if state.last_map_geo_vis_key != Some((true, None, 0, 0)) {
            state.last_map_geo_vis_key = Some((true, None, 0, 0));
            state.active_map_visibility_filter = None;
            state.render_ctx.set_map_visibility_filter(None);
        }
        return;
    }

    let act1_stage = if state.active_test_room == TestRoomKind::ObservationDeck || is_ob01 {
        Some(Act1StageId::Observation)
    } else {
        Act1StageId::from_raw(state.sim_core.scenario.current_stage as u8)
    };
    let flags_hash = if act1_stage.is_some() {
        event_flags_fingerprint(&state.sim_core.scenario.flags)
    } else {
        0
    };
    let key = (false, act1_stage.map(|s| s as u8), room_id, flags_hash);
    if state.last_map_geo_vis_key == Some(key) {
        return;
    }
    state.last_map_geo_vis_key = Some(key);

    let Some(stage) = act1_stage else {
        state.active_map_visibility_filter = None;
        state.render_ctx.set_map_visibility_filter(None);
        return;
    };

    // Clone flags so render-phase lifecycle evaluation never mutates gameplay progression state.
    let mut flags_snapshot = state.sim_core.scenario.flags.clone();
    let snap = act1_eval_alltime_and_room(
        stage,
        room_id,
        [player_pos.x, player_pos.y, player_pos.z],
        0,
        state.sim_core.scenario.flashlight_on,
        state.sim_core.scenario.has_flashlight(),
        Act1VanillaFixesConfig::default(),
        &mut flags_snapshot,
        &state.sim_core.scenario.puzzle_state,
    );
    let mut list = sh2_core::events::stageparts::DisplayControlList::new();
    for &(group_id, variant_state) in &snap.door_overrides {
        list.entry(stage as u16, u16::from(group_id), i32::from(variant_state));
    }
    let filter = list.exec();
    state.active_map_visibility_filter = (!filter.masks().is_empty()).then_some(filter);
    state
        .render_ctx
        .set_map_geo_overrides(stage as u16, &snap.door_overrides);
}
