//! Thin `sh2-app` Stage 38 Toluca Lake rowboat integration (`boat.mdl` + `boat.anm` +
//! `jms_boat.anm` loading, `RowboatInput` forwarding, oar splash SFX dispatch, and skinning).
//!
//! Zero rowing physics live here (`AGENTS.md` §1); all simulation delegates to
//! `sh2_core::boat::RowboatController::tick_full`.

use std::time::Duration;

use crate::assets::load_character_asset;
use crate::state::AppState;
use sh2_assets::formats::anm::{
    compute_skin_matrices_with_inv_into, evaluate_pose_into, interpolate_frames_into,
};
use sh2_core::boat::{RowboatControlMode, RowboatInput};
use sh2_core::campaign::{
    boat_anim_frame_range, CampaignBoatPhase, BOAT_ANM_REL_PATH, BOAT_MDL_REL_PATH,
    JAMES_BOAT_ANM_REL_PATH,
};

/// Lazily loads `data/chr/boat/boat.mdl` + `boat.anm` and `data/chr/jms/jms_boat.anm` when
/// entering Stage 38 (`cd01`). Returns `true` if a synchronous disk load occurred.
pub(crate) fn ensure_campaign_boat_assets_loaded(state: &mut AppState) -> bool {
    let mut loaded = false;
    if state.campaign_boat_asset.is_none() {
        let quality = state.target_texture_quality();
        state.campaign_boat_asset = load_character_asset(
            &state.render_ctx,
            "Toluca Lake Rowboat",
            &[BOAT_MDL_REL_PATH],
            &[BOAT_ANM_REL_PATH],
            quality,
        );
        loaded = true;
    }
    if state
        .ensure_james_anm_path(JAMES_BOAT_ANM_REL_PATH)
        .is_some()
    {
        // Cached in `state.james_anm_cache`.
    }
    loaded
}

/// Builds a [`RowboatInput`] from host keyboard + cached `gilrs` gamepad snapshot + Options config.
fn build_rowboat_input(state: &AppState) -> RowboatInput {
    let ctrl_cfg = &state.menu_ctrl.options_menu.draft_config.controls;
    let control_mode = if ctrl_cfg.tank_controls {
        RowboatControlMode::DualStick3D
    } else {
        RowboatControlMode::SingleStick2D
    };

    let mut lx = 0.0f32;
    let mut ly = 0.0f32;
    let mut rx = 0.0f32;
    let mut ry = 0.0f32;
    if state.key_forward {
        ly += 1.0;
        ry += 1.0;
    }
    if state.key_backward {
        ly -= 1.0;
        ry -= 1.0;
    }
    if state.key_left {
        lx -= 1.0;
        rx += 1.0;
    }
    if state.key_right {
        lx += 1.0;
        rx -= 1.0;
    }

    let mut left_trigger = 0.0f32;
    let mut right_trigger = 0.0f32;
    if let Some(ref gp) = state.frame_gamepad_snapshot {
        if gp.raw_left_stick_x.abs() + gp.raw_left_stick_y.abs() > 0.05 {
            lx = gp.raw_left_stick_x;
            ly = gp.raw_left_stick_y;
        }
        if gp.raw_right_stick_x.abs() + gp.raw_right_stick_y.abs() > 0.05 {
            rx = gp.raw_right_stick_x;
            ry = gp.raw_right_stick_y;
        }
        if gp.strafe_left {
            left_trigger = 1.0;
        }
        right_trigger = gp.r2_analog_pressure;
    }

    RowboatInput {
        left_stick_x: lx.clamp(-1.0, 1.0),
        left_stick_y: ly.clamp(-1.0, 1.0),
        right_stick_x: rx.clamp(-1.0, 1.0),
        right_stick_y: ry.clamp(-1.0, 1.0),
        left_trigger,
        right_trigger,
        trigger_reverse: state.key_backward,
        control_mode,
        enable_analog_trigger_rowing: ctrl_cfg.enable_analog_trigger_rowing,
        full_power_mode: true,
        current_boat_anim_id: 0x20,
    }
}

/// Steps `SimulationCore::rowboat` at 60 Hz during Stage 38 rowing (`flag(379)/flag(654) && !flag(381)`),
/// syncing James's seated pose and dispatching `SFX_BOAT_OAR_LEFT` (`0x3cf1`) / `SFX_BOAT_OAR_RIGHT` (`0x3cf2`).
pub(crate) fn step_campaign_boat(state: &mut AppState, dt: Duration, is_in_game: bool) {
    const FIXED_DT: f32 = 1.0 / 60.0;
    state.campaign_boat_accum_secs = (state.campaign_boat_accum_secs + dt.as_secs_f32()).min(0.1);
    let input = build_rowboat_input(state);
    let enable_sh2ee_anim_fix = state
        .menu_ctrl
        .options_menu
        .draft_config
        .game
        .enable_sh2ee_world_fixes;

    while state.campaign_boat_accum_secs >= FIXED_DT {
        state.campaign_boat_accum_secs -= FIXED_DT;
        let tick_out = state.sim_core.rowboat.tick_full(
            &input,
            Some(&mut state.sim_core.scenario.playing_info),
            enable_sh2ee_anim_fix,
        );
        // Sync James seated world pose to the rowboat (`m3_boat_jms.c` `BoatPlayerCheckControl`).
        state
            .sim_core
            .snap_player_transform(tick_out.james_sync.position, tick_out.james_sync.yaw);

        // Dispatch oar splash SFX (`0x3cf1` left / `0x3cf2` right) via resident audio bank.
        if is_in_game {
            if let (Some(bank), Some(engine)) =
                (state.audio_bank.as_ref(), state.audio_engine.as_mut())
            {
                for ev in &tick_out.oar_events {
                    let _ = bank.play_se_id(engine, ev.sfx_id, ev.intensity.clamp(0.25, 1.0));
                }
            }
        }
    }
}

/// Evaluates `boat.mdl` skeletal skinning matrices for both parked (`450..=473`) and rowing
/// (`0..=149`, `150..=299`, `300..=449`) Stage 38 phases (`SLUS_202.28` `boat_anim` `0x0039a610`).
pub(crate) fn evaluate_campaign_boat_skinning(
    state: &mut AppState,
    alpha: f32,
    dt_sec: f32,
    is_paused: bool,
) {
    let Some(boat_render) = state.campaign_boat_render else {
        return;
    };
    let Some(ref mut boat_asset) = state.campaign_boat_asset else {
        return;
    };
    let frame_count = boat_asset.anm.frames.len();
    if frame_count == 0 {
        return;
    }

    let (pos, yaw, pitch, roll, anim_frame) = match boat_render.phase {
        CampaignBoatPhase::Inactive => {
            boat_asset.skin_scratch.clear();
            return;
        }
        CampaignBoatPhase::Rowing => {
            let (p, y, oar) = state.sim_core.rowboat.interpolated_pose(alpha);
            let (start, end) = boat_anim_frame_range(Some(state.sim_core.rowboat.row_mode));
            let span = (end - start + 1) as f32;
            let frame = start as f32 + oar.rem_euclid(span);
            (
                p,
                y,
                state.sim_core.rowboat.pitch,
                state.sim_core.rowboat.roll,
                frame,
            )
        }
        CampaignBoatPhase::ParkedAtPier | CampaignBoatPhase::ParkedAtHotelDock => {
            if !is_paused {
                // `boat_anim[4]` (`0x0039a640`, `id = 54`): speed `32` (`32/2048 * 30 = 0.46875 fps`).
                state.campaign_boat_parked_clock += dt_sec * (30.0 * 32.0 / 2048.0);
            }
            let (start, end) = boat_anim_frame_range(None);
            let span = (end - start + 1) as f32;
            let frame = start as f32 + state.campaign_boat_parked_clock.rem_euclid(span);
            (
                glam::Vec3::from_array(boat_render.position_mm),
                boat_render.yaw_rad,
                0.0,
                0.0,
                frame,
            )
        }
    };

    let f0 = (anim_frame.floor() as usize) % frame_count;
    let f1 = (f0 + 1) % frame_count;
    let frac = anim_frame.fract();
    interpolate_frames_into(
        &boat_asset.anm.frames[f0],
        &boat_asset.anm.frames[f1],
        frac,
        &mut boat_asset.frame_scratch_a,
    );
    evaluate_pose_into(
        &boat_asset.model.parents,
        &boat_asset.bind_locals,
        &boat_asset.frame_scratch_a,
        &mut boat_asset.pose_scratch,
    );
    compute_skin_matrices_with_inv_into(
        &boat_asset.pose_scratch,
        &boat_asset.model.inv_initial_matrices,
        &mut boat_asset.skin_scratch,
    );

    let rot = glam::Mat3::from_euler(glam::EulerRot::YXZ, yaw, pitch, roll);
    let cols = rot.to_cols_array_2d();
    let world_mat = [
        [cols[0][0], cols[1][0], cols[2][0], pos.x],
        [cols[0][1], cols[1][1], cols[2][1], pos.y],
        [cols[0][2], cols[1][2], cols[2][2], pos.z],
        [0.0, 0.0, 0.0, 1.0],
    ];
    for m_skin in &mut boat_asset.skin_scratch {
        let orig = *m_skin;
        for r in 0..4 {
            for col in 0..4 {
                m_skin[r][col] = world_mat[r][0] * orig[0][col]
                    + world_mat[r][1] * orig[1][col]
                    + world_mat[r][2] * orig[2][col]
                    + world_mat[r][3] * orig[3][col];
            }
        }
    }
}
