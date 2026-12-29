//! Runtime wiring for optional SH2:EE `.glb` 3D replacement models (`SH2-106`, `SH2-293`):
//! - `sh2e/model/ty3.glb` (`Patches/CockroachesReplacement.cpp` in `R_BUG_RM = 0x65`)
//! - `sh2e/model/mon.glb` (`Patches/DogRoomEnhanced.cpp` in `R_END_DOG_RM = 0xBD`)
//! - `sh2e/model/dmr.glb` (`Patches/MariaCutsceneReplacement.cpp` in `R_HTL_ALT_RPT_BOSS_RM = 0xAC`)
//! - `sh2e/model/b_doo.glb` (`Patches/ClosetCutscene.cpp:258..290` in `R_APT_E_RM_307 = 0x13`
//!   during active `CS_APT_RPT_CLOSET = 14`; rendered in post-scene `encode_glb_overlays` without
//!   shadow/mirror integration, matching `dmr.glb`).

use glam::Mat4;
use sh2_assets::formats::parse_glb;
use sh2_assets::AssetPathResolver;
use sh2_core::{
    cutscene::evaluate_maria_cutscene_replacement, evaluate_roach_jiggle, DogRoomLeversRenderCmd,
    DogRoomLeversState, CS_APT_RPT_CLOSET_DEMO_NO, DOG_ROOM_PRELOAD_EVENT_INDEX, R_APT_E_RM_307_ID,
    R_BUG_RM_ID, R_END_DOG_RM_ID,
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
        state.sh2ee_dmr_glb = None;
        state.sh2ee_b_doo_glb = None;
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

    let has_dmr = resolver.has_sh2e_model("dmr.glb");
    let maria_state = evaluate_maria_cutscene_replacement(0, room_id, has_dmr, enable_fixes);
    if maria_state.preload_dmr_glb {
        if state.sh2ee_dmr_glb.is_none() {
            state.sh2ee_dmr_glb = load_glb_if_present(state, resolver, "dmr.glb", "dmr_glb");
        }
    } else {
        state.sh2ee_dmr_glb = None;
    }

    // `ClosetCutscene.cpp:234,290`: preload optional `sh2e/model/b_doo.glb` in Room 307.
    if room_id == R_APT_E_RM_307_ID {
        if state.sh2ee_b_doo_glb.is_none() {
            state.sh2ee_b_doo_glb = load_glb_if_present(state, resolver, "b_doo.glb", "b_doo_glb");
        }
    } else {
        state.sh2ee_b_doo_glb = None;
    }
}

/// Returns `true` only during active `CS_APT_RPT_CLOSET` (`demo_no == 14`) replacement windows
/// when `enable_sh2ee_world_fixes` is active and `sh2e/model/b_doo.glb` is resident
/// (`ClosetCutscene.cpp:269,299..337`; never renders frozen during non-cutscene Room 307 gameplay).
#[inline]
#[must_use]
pub(crate) const fn is_b_doo_glb_overlay_active(
    enable_sh2ee_world_fixes: bool,
    has_b_doo_glb: bool,
    active_demo_no: Option<u16>,
    render_replacement_door: bool,
) -> bool {
    enable_sh2ee_world_fixes
        && has_b_doo_glb
        && matches!(active_demo_no, Some(CS_APT_RPT_CLOSET_DEMO_NO))
        && render_replacement_door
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
        state.sh2ee_dmr_glb = None;
        state.sh2ee_b_doo_glb = None;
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

    let active_demo_no = state
        .drama_demo_session
        .as_ref()
        .map(|s| s.player.info.demo_no)
        .unwrap_or(0);
    let maria_cmd = evaluate_maria_cutscene_replacement(
        active_demo_no,
        room_id,
        state.sh2ee_dmr_glb.is_some(),
        enable_fixes,
    );
    let dmr_active = if maria_cmd.use_dmr_glb_replacement {
        if let Some(ref dmr) = state.sh2ee_dmr_glb {
            let model_mat = state
                .drama_demo_session
                .as_ref()
                .and_then(|s| {
                    s.player
                        .actors
                        .iter()
                        .find(|a| a.anim_info.is_some_and(|i| i.mdl_path.ends_with("dmr.mdl")))
                        .map(|a| {
                            Mat4::from_translation(a.position)
                                * Mat4::from_rotation_y(a.yaw_radians)
                        })
                })
                .unwrap_or(Mat4::IDENTITY);
            dmr.update_skin_matrices(
                &state.render_ctx.queue,
                model_mat,
                cutscene_ticks / sh2_core::CUTSCENE_NATIVE_FPS,
                false,
            );
            true
        } else {
            false
        }
    } else {
        false
    };

    let b_doo_active = if let Some(ref session) = state.drama_demo_session {
        let door_state = session.player.closet_door;
        if is_b_doo_glb_overlay_active(
            enable_fixes,
            state.sh2ee_b_doo_glb.is_some(),
            Some(session.player.info.demo_no),
            door_state.render_replacement_door,
        ) {
            if let Some(ref b_doo) = state.sh2ee_b_doo_glb {
                // `CLOSET_DOOR_WORLD_MATRIX` stores `ClosetCutscene.cpp:258..261` `D3DXMATRIX` rows,
                // which map directly to `glam::Mat4` columns for column-vector multiplication.
                // Note: renders in post-scene `encode_glb_overlays` without shadow/mirror integration
                // (same as `dmr.glb`).
                let closet_xform = Mat4::from_cols_array_2d(&door_state.world_matrix);
                b_doo.update_skin_matrices(
                    &state.render_ctx.queue,
                    closet_xform,
                    cutscene_ticks / sh2_core::CUTSCENE_NATIVE_FPS,
                    false,
                );
                true
            } else {
                false
            }
        } else {
            false
        }
    } else {
        false
    };

    let _preload_hint = DOG_ROOM_PRELOAD_EVENT_INDEX;
    let mut overlays: Vec<&GlbGpuModel> = Vec::with_capacity(4);
    if ty3_active {
        if let Some(ref ty3) = state.sh2ee_ty3_glb {
            overlays.push(ty3);
        }
    }
    if mon_active {
        if let Some(ref mon) = state.sh2ee_mon_glb {
            overlays.push(mon);
        }
    }
    if dmr_active {
        if let Some(ref dmr) = state.sh2ee_dmr_glb {
            overlays.push(dmr);
        }
    }
    if b_doo_active {
        if let Some(ref b_doo) = state.sh2ee_b_doo_glb {
            overlays.push(b_doo);
        }
    }
    if overlays.is_empty() {
        return;
    }
    let mut encoder = state.frame_encoder.take();
    if let Some(ref mut enc) = encoder {
        state.render_ctx.encode_glb_overlays(enc, &overlays);
    } else {
        state.render_ctx.render_glb_overlays(&overlays);
    }
    state.frame_encoder = encoder;
}
