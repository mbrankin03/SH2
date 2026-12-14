//! Runtime wiring for optional SH2:EE `.glb` 3D replacement models (`SH2-106`):
//! - `sh2e/model/ty3.glb` (`Patches/CockroachesReplacement.cpp` in `R_BUG_RM = 0x65`)
//! - `sh2e/model/mon.glb` (`Patches/DogRoomEnhanced.cpp` in `R_END_DOG_RM = 0xBD`).

use glam::Mat4;
use sh2_assets::formats::parse_glb;
use sh2_assets::AssetPathResolver;
use sh2_core::{
    evaluate_roach_jiggle, DogRoomLeversRenderCmd, DogRoomLeversState,
    DOG_ROOM_PRELOAD_EVENT_INDEX, R_BUG_RM_ID, R_END_DOG_RM_ID,
};
use sh2_renderer::GlbGpuModel;

use crate::state::AppState;

fn load_glb_if_present(
    state: &AppState,
    resolver: &AssetPathResolver,
    stem_or_filename: &str,
    label: &str,
) -> Option<GlbGpuModel> {
    let path = resolver.resolve_sh2e_model_for_stem(stem_or_filename)?;
    let bytes = match std::fs::read(&path) {
        Ok(b) => b,
        Err(err) => {
            tracing::warn!(
                path = %path.display(),
                error = %err,
                "Failed to read SH2:EE .glb replacement model; falling back to vanilla retail mesh"
            );
            return None;
        }
    };
    let glb = match parse_glb(&bytes) {
        Ok(g) => g,
        Err(err) => {
            tracing::warn!(
                path = %path.display(),
                error = %err,
                "SH2:EE .glb replacement model is corrupt or unsupported; falling back to vanilla retail mesh"
            );
            return None;
        }
    };
    Some(GlbGpuModel::from_glb(&state.render_ctx, glb, label))
}

/// Preloads optional `sh2e/model/ty3.glb` or `sh2e/model/mon.glb` on room load when
/// `enable_sh2ee_world_fixes` is enabled (`DogRoomEnhanced.cpp:142-147`).
pub(crate) fn preload_room_glb_models(
    state: &mut AppState,
    resolver: &AssetPathResolver,
    room_id: u32,
    event_index: u32,
) {
    let enable_fixes = state
        .menu_ctrl
        .options_menu
        .original_config
        .game
        .enable_sh2ee_world_fixes;
    if !enable_fixes {
        state.sh2ee_ty3_glb = None;
        state.sh2ee_mon_glb = None;
        return;
    }

    if room_id == R_BUG_RM_ID {
        if state.sh2ee_ty3_glb.is_none() {
            state.sh2ee_ty3_glb = load_glb_if_present(state, resolver, "ty3.glb", "ty3_glb");
        }
    } else {
        state.sh2ee_ty3_glb = None;
    }

    let has_mon = resolver.has_sh2e_model("mon.glb");
    if DogRoomLeversState::should_preload(room_id, event_index, has_mon, enable_fixes) {
        if state.sh2ee_mon_glb.is_none() {
            state.sh2ee_mon_glb = load_glb_if_present(state, resolver, "mon.glb", "mon_glb");
        }
    } else {
        state.sh2ee_mon_glb = None;
    }
}

/// Updates and renders active SH2:EE `.glb` overlays for the current campaign room,
/// leaving strict 1:1 Vanilla PS2 mode (`enable_sh2ee_world_fixes == false`) untouched.
pub(crate) fn render_room_glb_replacements(state: &mut AppState, dt_sec: f32) {
    let enable_fixes = state
        .menu_ctrl
        .options_menu
        .original_config
        .game
        .enable_sh2ee_world_fixes;
    if !enable_fixes {
        state.sh2ee_ty3_glb = None;
        state.sh2ee_mon_glb = None;
        return;
    }

    let room_id = state
        .campaign_loaded_room
        .as_ref()
        .map(|(m, _)| sh2_core::fog::room_id_from_stage_code(&m.room_id))
        .unwrap_or(0);

    let _jiggle = evaluate_roach_jiggle(enable_fixes, state.sh2ee_ty3_glb.is_some());
    state.cockroach_swarm.begin_frame();
    let roach_action = state.cockroach_swarm.classify_indexed_draw(
        room_id,
        true,
        sh2_core::TY3_BODY_NUM_VERTICES,
        sh2_core::TY3_BODY_PRIM_COUNT,
        state.sh2ee_ty3_glb.is_some(),
        enable_fixes,
    );
    let ty3_active = match roach_action {
        sh2_core::CockroachDrawAction::ReplaceWithTy3Glb { timer_slot } => {
            let timer = state.cockroach_swarm.advance_timer(timer_slot, dt_sec);
            if let Some(ref ty3) = state.sh2ee_ty3_glb {
                ty3.update_skin_matrices(&state.render_ctx.queue, Mat4::IDENTITY, timer, true);
                true
            } else {
                false
            }
        }
        sh2_core::CockroachDrawAction::RenderVanilla
        | sh2_core::CockroachDrawAction::SuppressVanillaLimbOrShadow => false,
    };

    let cutscene_ticks = state
        .drama_demo_session
        .as_ref()
        .map(|s| s.player.scene_frame)
        .unwrap_or(0.0);
    let mon_cmd = state.dog_room_levers.evaluate_draw(
        room_id,
        room_id == R_END_DOG_RM_ID,
        cutscene_ticks,
        state.sh2ee_mon_glb.is_some(),
        enable_fixes,
    );
    let mon_active = match mon_cmd {
        DogRoomLeversRenderCmd::DrawLeversOverlay { anim_timer_sec, .. } => {
            if let Some(ref mon) = state.sh2ee_mon_glb {
                mon.update_skin_matrices(
                    &state.render_ctx.queue,
                    Mat4::IDENTITY,
                    anim_timer_sec,
                    true,
                );
                true
            } else {
                false
            }
        }
        DogRoomLeversRenderCmd::VanillaOnly => false,
    };

    let _preload_hint = DOG_ROOM_PRELOAD_EVENT_INDEX;
    let mut overlays: [Option<&GlbGpuModel>; 2] = [None, None];
    let mut overlay_len = 0usize;
    if ty3_active {
        if let Some(ref ty3) = state.sh2ee_ty3_glb {
            overlays[overlay_len] = Some(ty3);
            overlay_len += 1;
        }
    }
    if mon_active {
        if let Some(ref mon) = state.sh2ee_mon_glb {
            overlays[overlay_len] = Some(mon);
            overlay_len += 1;
        }
    }
    if overlay_len == 0 {
        return;
    }
    let slice_storage: [&GlbGpuModel; 2];
    let overlay_slice: &[&GlbGpuModel] = match overlays {
        [Some(a), Some(b)] => {
            slice_storage = [a, b];
            &slice_storage[..2]
        }
        [Some(a), None] => {
            slice_storage = [a, a];
            &slice_storage[..1]
        }
        _ => return,
    };
    let mut encoder = state.frame_encoder.take();
    if let Some(ref mut enc) = encoder {
        state.render_ctx.encode_glb_overlays(enc, overlay_slice);
    } else {
        state.render_ctx.render_glb_overlays(overlay_slice);
    }
    state.frame_encoder = encoder;
}
