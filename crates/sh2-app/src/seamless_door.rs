//! Thin `sh2-app` runtime wiring for opt-in seamless indoor doorway streaming (`SH2-515`):
//! - Phase 1: zero-black-screen warm-cache swap reusing `SH2-456` `preloaded_rooms` + smooth
//!   `FogUniforms` and `DrawEnvData` cross-fading (works for `ap`/`hp`/`ru` where `.fcl` is absent).
//! - Phase 3 foundation: lazy stencil doorway portal preview driven by `VERIFIED_DOOR_PORTALS`
//!   (currently empty `&[]` under the Zero-Guessing mandate, so gameplay uses warm cross-fade only).
//!
//! Strictly bypassed (`0` extra VRAM, `0` behavior diff) whenever
//! `VideoOptions::seamless_door_streaming == false` or `handheld_low_ram_mode == true`.

use std::sync::Arc;

use sh2_core::campaign::{
    adjacent_door_rooms, classify_seamless_door, classify_seamless_warm_transition,
    lookup_verified_door_portal, CampaignEffects, CampaignPhase, SeamlessDoorCrossFadeState,
    SeamlessDoorEligibility, SeamlessDoorQuery, SeamlessWarmTransitionQuery,
    SEAMLESS_CROSSFADE_DURATION_SECS,
};
use sh2_core::events::engine::{EventExecMode, PendingSeamlessDoorSe};
use sh2_core::fog::{evaluate_stage_fog_with_fixes, room_id_from_stage_code, RoomFogContext};
use sh2_core::lighting::DrawEnvData;
use sh2_core::types::EventResultKind;
use sh2_renderer::fog::{lerp_fog_uniforms, FogUniforms};
use sh2_renderer::scene::door_portal::DoorPortalDrawSpec;
use sh2_renderer::{GpuMap, RenderContext, RigidRoomTransform};

use crate::state::{ActiveMapSource, AppState};

struct CachedPortalPreview {
    key: (u16, String),
    gpu_map: Arc<GpuMap>,
    tex_bgs: Vec<Arc<wgpu::BindGroup>>,
}

/// Per-session seamless doorway cross-fade and lazy portal preview state owned by [`AppState`].
#[derive(Default)]
pub(crate) struct SeamlessDoorRuntime {
    pub crossfade: SeamlessDoorCrossFadeState,
    from_fog: Option<FogUniforms>,
    from_draw_env: Option<DrawEnvData>,
    active_blend_t: f32,
    pub last_effective_fog: Option<FogUniforms>,
    pub last_effective_draw_env: Option<DrawEnvData>,
    pending_door_se: Option<PendingSeamlessDoorSe>,
    portal_cache: Option<CachedPortalPreview>,
}

impl SeamlessDoorRuntime {
    /// Clears any active cross-fade, pending door SE, cached portal preview geometry, and lazy
    /// GPU portal targets (called on room exit and non-seamless room loads).
    pub(crate) fn clear(&mut self, render_ctx: &RenderContext) {
        self.crossfade.clear();
        self.from_fog = None;
        self.from_draw_env = None;
        self.active_blend_t = 1.0;
        self.last_effective_fog = None;
        self.last_effective_draw_env = None;
        self.pending_door_se = None;
        self.portal_cache = None;
        render_ctx.clear_door_portal_targets();
    }

    /// Starts a lighting/fog cross-fade from the outgoing room's evaluated uniforms and latches
    /// `pending_door_se` so `door_se.open` is stopped and `door_se.close` plays on completion.
    pub(crate) fn start_crossfade(
        &mut self,
        prev_fog: FogUniforms,
        prev_draw_env: Option<DrawEnvData>,
        pending_door_se: PendingSeamlessDoorSe,
    ) {
        self.from_fog = Some(prev_fog);
        self.from_draw_env = prev_draw_env;
        self.active_blend_t = 0.0;
        self.pending_door_se = (pending_door_se.open_se != 0 || pending_door_se.close_se != 0)
            .then_some(pending_door_se);
        self.portal_cache = None;
        self.crossfade.start(SEAMLESS_CROSSFADE_DURATION_SECS);
    }

    /// Advances the active cross-fade timer by `dt_secs`, clearing endpoints and returning any
    /// deferred door open-stop / close-play cue once the cross-fade completes.
    pub(crate) fn advance_crossfade(&mut self, dt_secs: f32) -> Option<PendingSeamlessDoorSe> {
        match self.crossfade.tick(dt_secs) {
            Some(t) if t < 1.0 => {
                self.active_blend_t = t;
                None
            }
            Some(_) => {
                self.active_blend_t = 1.0;
                self.from_fog = None;
                self.from_draw_env = None;
                self.pending_door_se.take()
            }
            None => {
                self.active_blend_t = 1.0;
                None
            }
        }
    }

    /// Blends `target` [`DrawEnvData`] from the outgoing room's lighting during an active cross-fade.
    #[inline]
    pub(crate) fn blend_draw_env(&self, target: &DrawEnvData) -> DrawEnvData {
        if self.crossfade.is_active() {
            if let Some(ref from) = self.from_draw_env {
                return sh2_core::campaign::lerp_draw_env_data(from, target, self.active_blend_t);
            }
        }
        *target
    }

    /// Blends `target` [`FogUniforms`] from the outgoing room's fog during an active cross-fade.
    #[inline]
    pub(crate) fn blend_fog_uniforms(&self, target: &FogUniforms) -> FogUniforms {
        if self.crossfade.is_active() {
            if let Some(ref from) = self.from_fog {
                return lerp_fog_uniforms(from, target, self.active_blend_t);
            }
        }
        *target
    }
}

/// Intercepts an eligible, warm-preloaded intra-stage `EventExecMove` transition before the
/// PS2 fade-to-black starts (`SH2-515` Phase 1), mutating `effects` in place so Frame-N
/// `door_se.open` is preserved alongside the destination room's full resident asset slices.
///
/// Checks `orch.try_complete_seamless_door_transition(...)` **before** consuming `take_if_ready`
/// from `room_preloader`, and returns `false` immediately when disabled, in low-RAM mode, or
/// whenever any mandatory fallback condition triggers (leaving the authentic PS2 `DoorTransition`
/// fade-to-black and `room_preloader` untouched).
pub(crate) fn try_intercept_seamless_door_transition(
    state: &mut AppState,
    effects: &mut CampaignEffects,
    prefer_sh2ee: bool,
    enable_sh2ee_world_fixes: bool,
) -> bool {
    let video = &state.menu_ctrl.options_menu.original_config.video;
    if !video.seamless_door_streaming || video.handheld_low_ram_mode {
        return false;
    }

    let Some((command, resolved_room, result_kind, has_room_translation)) = (|| {
        let orch = state.campaign_orchestrator.as_ref()?;
        let CampaignPhase::DoorTransition {
            command,
            resolved_room,
            fade_out_complete: false,
            ..
        } = &orch.phase
        else {
            return None;
        };
        let result_kind = match orch.event_engine.step_state.ev_m_step {
            EventExecMode::Move => EventResultKind::Move,
            EventExecMode::MoveThenProgram => EventResultKind::MovePlusProgram,
            _ => return None,
        };
        let src_room_num = sh2_renderer::GpuMap::parse_base_room_id_from_map_name(
            &state.sim_core.scenario.current_room,
        );
        let dst_room_num = sh2_renderer::GpuMap::parse_base_room_id_from_map_name(resolved_room);
        let has_tf = state
            .render_ctx
            .room_rigid_transform_for(src_room_num)
            .is_some()
            || state
                .render_ctx
                .room_rigid_transform_for(dst_room_num)
                .is_some();
        Some((*command, resolved_room.clone(), result_kind, has_tf))
    })() else {
        return false;
    };

    let source_stage = state.sim_core.scenario.current_stage;
    let source_room = state.sim_core.scenario.current_room.clone();
    let dest_stage = if command.dest_stage != 0 {
        u16::from(command.dest_stage)
    } else {
        source_stage
    };
    let active_quality = state.target_texture_quality();
    let dest_preloaded = state.async_loader.room_preloader.has_ready(
        dest_stage,
        &resolved_room,
        active_quality,
        enable_sh2ee_world_fixes,
    );

    if let Err(reason) = classify_seamless_warm_transition(&SeamlessWarmTransitionQuery {
        toggle_enabled: true,
        low_ram_mode: false,
        source_stage_id: source_stage,
        source_room_id: &source_room,
        dest_stage_id: dest_stage,
        dest_room_id: &resolved_room,
        result_kind,
        has_active_room_translation: has_room_translation,
        dest_preloaded,
    }) {
        tracing::debug!(
            "[SeamlessDoor] Fallback fade {} -> {} (reason={:?})",
            source_room,
            resolved_room,
            reason
        );
        return false;
    }

    let prev_fog = state
        .seamless_door
        .last_effective_fog
        .unwrap_or(state.fog_uniforms);
    let prev_draw_env = state.seamless_door.last_effective_draw_env;

    // Validate and commit the campaign transition **before** consuming `room_preloader` so a
    // fallback (e.g., auto FMV/demo or non-Move state) never drops a ready preloaded room.
    let Some(pending_se) = state.campaign_orchestrator.as_mut().and_then(|orch| {
        orch.try_complete_seamless_door_transition(
            &mut state.sim_core,
            &command,
            &resolved_room,
            prefer_sh2ee,
            enable_sh2ee_world_fixes,
            effects,
        )
    }) else {
        return false;
    };

    let Some(preloaded) = state.async_loader.room_preloader.take_if_ready(
        dest_stage,
        &resolved_room,
        active_quality,
        enable_sh2ee_world_fixes,
    ) else {
        return true;
    };
    let _ = crate::async_loader::apply_prepared_room_load(state, preloaded);

    let entered_gameplay = state
        .campaign_orchestrator
        .as_ref()
        .is_some_and(|o| matches!(o.phase, CampaignPhase::ActiveGameplay));
    if entered_gameplay {
        // Call `start_crossfade` AFTER `apply_prepared_room_load` (which clears stale cross-fades
        // for non-seamless room loads).
        state
            .seamless_door
            .start_crossfade(prev_fog, prev_draw_env, pending_se);
    }
    tracing::info!(
        "[SeamlessDoor] Warm seamless transition {} -> {} (crossfade={:.2}s, entered_gameplay={})",
        source_room,
        resolved_room,
        SEAMLESS_CROSSFADE_DURATION_SECS,
        entered_gameplay
    );
    true
}

/// Synchronizes Phase 3 stenciled doorway portal rendering against `VERIFIED_DOOR_PORTALS`
/// (`SH2-515`). Immediately clears and releases GPU portal resources when disabled or ineligible.
pub(crate) fn sync_door_portal_preview(state: &mut AppState, cutscene_active: bool) {
    let video = &state.menu_ctrl.options_menu.original_config.video;
    if !video.seamless_door_streaming
        || video.handheld_low_ram_mode
        || cutscene_active
        || state.active_map_source != ActiveMapSource::Campaign
    {
        if state.seamless_door.portal_cache.is_some() || state.render_ctx.is_door_portal_allocated()
        {
            state.seamless_door.portal_cache = None;
            state.render_ctx.set_door_portal(None);
        }
        return;
    }

    let Some((ref cur_manifest, _)) = state.campaign_loaded_room else {
        state.render_ctx.set_door_portal(None);
        return;
    };
    if cur_manifest.is_outdoor {
        state.render_ctx.set_door_portal(None);
        return;
    }
    let stage_id = cur_manifest.stage_id;
    let source_room = cur_manifest.room_id.clone();
    let player_pos = state.sim_core.scenario.player_position.to_array();
    let nearest = adjacent_door_rooms(stage_id, &source_room, player_pos)
        .into_iter()
        .find_map(|adj| {
            let desc = lookup_verified_door_portal(stage_id, &source_room, &adj.room_id)?;
            Some((adj, desc))
        });
    let Some((adj, desc)) = nearest else {
        state.seamless_door.portal_cache = None;
        state.render_ctx.set_door_portal(None);
        return;
    };
    let src_num = sh2_renderer::GpuMap::parse_base_room_id_from_map_name(&source_room);
    let dst_num = sh2_renderer::GpuMap::parse_base_room_id_from_map_name(&adj.room_id);
    let has_tf = state.render_ctx.room_rigid_transform_for(src_num).is_some()
        || state.render_ctx.room_rigid_transform_for(dst_num).is_some();

    let query = SeamlessDoorQuery {
        toggle_enabled: true,
        low_ram_mode: false,
        source_stage_id: stage_id,
        source_room_id: &source_room,
        dest_stage_id: adj.dest_stage_id,
        dest_room_id: &adj.room_id,
        result_kind: EventResultKind::Move,
        has_active_room_translation: has_tf,
        portal_descriptor: Some(&desc),
    };
    let SeamlessDoorEligibility::Eligible(portal) = classify_seamless_door(&query) else {
        state.seamless_door.portal_cache = None;
        state.render_ctx.set_door_portal(None);
        return;
    };

    let Some(ref cached) = state.seamless_door.portal_cache else {
        state.render_ctx.set_door_portal(None);
        return;
    };
    if cached.key.0 != portal.dest_stage_id
        || !cached.key.1.eq_ignore_ascii_case(&portal.dest_room_id)
    {
        state.render_ctx.set_door_portal(None);
        return;
    }

    let (src_anchor, dst_anchor, yaw_delta) = portal.dest_to_source_alignment();
    let dest_to_source =
        RigidRoomTransform::align_portal_anchors(src_anchor, dst_anchor, yaw_delta);
    let ps2_room = room_id_from_stage_code(&portal.dest_room_id);
    let eval = evaluate_stage_fog_with_fixes(
        &portal.dest_room_id,
        &RoomFogContext {
            room_id: ps2_room,
            flashlight_on: state.sim_core.scenario.is_flashlight_active(),
            is_night_time_of_day: state.sim_core.scenario.has_flag(251),
            ..Default::default()
        },
        state.configured_sh2ee_world_fixes(),
    );
    let dest_fog =
        FogUniforms::from_room_evaluation(&eval, video.fog_quality, video.volumetric_light);

    state.render_ctx.set_door_portal(Some(DoorPortalDrawSpec {
        quad_vertices: portal.portal_quad_mm,
        dest_to_source,
        dest_map: Arc::clone(&cached.gpu_map),
        dest_texture_bind_groups: cached.tex_bgs.clone(),
        vis_filter: None,
        dest_fog,
    }));
}

#[cfg(test)]
#[path = "seamless_door_tests.rs"]
mod tests;
