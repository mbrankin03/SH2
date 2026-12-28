//! Thin `sh2-app` Stage 38 Toluca Lake rowboat integration (`boat.mdl` + `boat.anm` +
//! `jms_stg_lake.anm` loading, `RowboatInput` forwarding, oar splash SFX dispatch, and skinning).
//!
//! Zero rowing physics live here (`AGENTS.md` §1); all simulation delegates to
//! `sh2_core::boat::RowboatController::tick_full`.

use std::time::Duration;

use crate::assets::load_character_asset;
use crate::state::AppState;
use sh2_assets::formats::anm::{
    compute_skin_matrices_with_inv_into, evaluate_pose_into, interpolate_frames_into,
};
use sh2_core::boat::{sync_james_to_boat_pose, RowboatControlMode, RowboatInput};
use sh2_core::campaign::{
    boat_anim_frame_range, james_boat_anim_frame_range, sample_clip_loop_frames, CampaignBoatPhase,
    BOAT_ANM_REL_PATH, BOAT_MDL_REL_PATH, JAMES_BOAT_ANM_REL_PATH,
};

/// Lazily loads `data/chr/boat/boat.mdl` + `boat.anm` and `data/chr/jms/jms_stg_lake.anm` when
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
    let _ = state.ensure_james_anm_path(JAMES_BOAT_ANM_REL_PATH);
    loaded
}

/// Builds a [`RowboatInput`] from host keyboard + cached `gilrs` gamepad snapshot + Options config.
fn build_rowboat_input(state: &AppState) -> RowboatInput {
    let ctrl_cfg = &state.menu_ctrl.options_menu.original_config.controls;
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
        let dz = state
            .menu_ctrl
            .committed_config()
            .controls
            .stick_deadzone
            .clamp(0.0, 0.5);
        let (glx, gly) =
            sh2_core::input::filter_radial_deadzone(gp.raw_left_stick_x, gp.raw_left_stick_y, dz);
        if (glx, gly) != (0.0, 0.0) {
            lx = glx;
            ly = gly;
        }
        let (grx, gry) =
            sh2_core::input::filter_radial_deadzone(gp.raw_right_stick_x, gp.raw_right_stick_y, dz);
        if (grx, gry) != (0.0, 0.0) {
            rx = grx;
            ry = gry;
        }
        left_trigger = gp.l2_analog_pressure.clamp(0.0, 1.0);
        if gp.strafe_left {
            left_trigger = left_trigger.max(1.0);
        }
        right_trigger = gp.r2_analog_pressure.clamp(0.0, 1.0);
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
        // `sh2pc.exe` `0x0053f8de` (`shCharacterAnimeFrameGet(_sh2bot)` `0x005398c0`):
        // feeds the live integer oar frame index into `0x0053eb10` (`0x11..=0x4f` thrust window)
        // and `0x0053f770` (`0x28..=0x2a` neutral idle oar stop exclusion).
        current_boat_anim_id: state.sim_core.rowboat.oar_anim_frame.floor() as i16,
    }
}

/// Steps `SimulationCore::rowboat` and advances `SimulationCore::clock` / camera (`on_boat = true`)
/// at 60 Hz during Stage 38 rowing (`flag(379)/flag(654) && !flag(381)`), syncing James's seated
/// pose and dispatching `SFX_BOAT_OAR_LEFT` (`0x3cf1`) / `SFX_BOAT_OAR_RIGHT` (`0x3cf2`).
pub(crate) fn step_campaign_boat(state: &mut AppState, dt: Duration, is_in_game: bool) {
    let input = build_rowboat_input(state);
    // Keep Search View (`L2` + right stick) live while rowing without consuming
    // `frame_gamepad_snapshot` before `build_rowboat_input` reads it (`SH2-428`).
    if let Some(ref gp) = state.frame_gamepad_snapshot {
        let dz = state
            .menu_ctrl
            .committed_config()
            .controls
            .stick_deadzone
            .clamp(0.0, 0.5);
        let (rx, ry) =
            sh2_core::input::filter_radial_deadzone(gp.raw_right_stick_x, gp.raw_right_stick_y, dz);
        state.sim_core.input.state.search_view_active = gp.search_view_pressed;
        state.sim_core.input.state.right_stick_x = rx;
        state.sim_core.input.state.right_stick_y = ry;
    } else {
        state.sim_core.input.state.search_view_active = false;
        state.sim_core.input.state.right_stick_x =
            (state.key_look_right as i8 - state.key_look_left as i8) as f32;
        state.sim_core.input.state.right_stick_y =
            (state.key_look_up as i8 - state.key_look_down as i8) as f32;
    }

    let enable_sh2ee_anim_fix = state
        .menu_ctrl
        .options_menu
        .original_config
        .game
        .enable_sh2ee_world_fixes;

    state.sim_core.clock.advance(dt);
    while state.sim_core.clock.step() {
        let tick_out = state.sim_core.rowboat.tick_full(
            &input,
            Some(&mut state.sim_core.scenario.playing_info),
            enable_sh2ee_anim_fix,
        );
        // Advance `tick_counter`, seated James pose (`m3_boat_jms.c` `BoatPlayerCheckControl`),
        // PS2 `.cam` rail camera (`camera.on_boat = true`), and modern camera rig in lockstep.
        state
            .sim_core
            .tick_boat_camera_and_clock(tick_out.james_sync.position, tick_out.james_sync.yaw);

        // Dispatch oar splash SFX (`0x3cf1` left / `0x3cf2` right) and water ripple/splash VFX (`SH2-283`).
        // Exact oar blade bone indices & splash velocity verified from `Chacter/m3_boat.c`
        // `BoatCheckOarStatus` (`0x0026def0` lines 832–846: bone `3` = `_oar_pos_left`,
        // bone `4` = `_oar_pos_right`) and `BoatCheckEffect` (`0x0026e040`) ->
        // `HH_Effect_Object_WaterSplash_Impact_Post` (`0x0025adc0`: `y - 50.0`, `0x0036ed30`).
        if is_in_game {
            // `SCRotZYXSwitch(_sh2bot, 1)` -> `UpdateMatrix` (`SLUS_202.28` `0x0011d200`):
            // `sceVu0RotMatrix` (`0x002089b0`) left-multiplies `Z` (`0x002087b8`) -> `Y` (`0x00208908`)
            // -> `X` (`0x00208860`) = `R_x(pitch) * R_z(roll)` for `rot.y == 0`, then `sceVu0RotMatrixY(yaw)`
            // yields `R_y(yaw) * R_x(pitch) * R_z(roll)` (`glam::EulerRot::YXZ`).
            let boat_rot = glam::Mat3::from_euler(
                glam::EulerRot::YXZ,
                state.sim_core.rowboat.yaw,
                state.sim_core.rowboat.pitch,
                state.sim_core.rowboat.roll,
            );
            let boat_pos = state.sim_core.rowboat.position;
            let splash_vel = glam::Vec3::from_array(
                crate::rooms::combat_arena::render::vfx::WATER_SPLASH_IMPACT_VEL_MM_S,
            );
            let y_off = crate::rooms::combat_arena::render::vfx::WATER_SPLASH_IMPACT_Y_OFFSET_MM;
            for ev in &tick_out.oar_events {
                if let (Some(bank), Some(engine)) =
                    (state.audio_bank.as_ref(), state.audio_engine.as_mut())
                {
                    let _ = bank.play_se_id(engine, ev.sfx_id, ev.intensity.clamp(0.0, 1.0));
                }
                let bone_idx = if ev.sfx_id == sh2_core::boat::SFX_BOAT_OAR_LEFT {
                    3usize
                } else {
                    4usize
                };
                if let Some(bone_pose) = state
                    .campaign_boat_asset
                    .as_ref()
                    .and_then(|asset| asset.pose_scratch.get(bone_idx))
                {
                    let local_blade =
                        glam::Vec3::new(bone_pose[0][3], bone_pose[1][3], bone_pose[2][3]);
                    let oar_pos =
                        boat_pos + boat_rot * local_blade + glam::Vec3::new(0.0, y_off, 0.0);
                    crate::rooms::combat_arena::render::vfx::emit_water_step_or_oar_fx(
                        &mut state.vfx,
                        oar_pos,
                        splash_vel,
                        &mut state.fx_rng,
                    );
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
        state.render_ctx.disable_boatmask();
        return;
    };
    let Some(ref mut boat_asset) = state.campaign_boat_asset else {
        state.render_ctx.disable_boatmask();
        return;
    };
    let frame_count = boat_asset.anm.frames.len();
    if frame_count == 0 {
        return;
    }

    let (pos, yaw, pitch, roll, (f0, f1, frac)) = match boat_render.phase {
        CampaignBoatPhase::Inactive => {
            boat_asset.skin_scratch.clear();
            state.render_ctx.disable_boatmask();
            return;
        }
        CampaignBoatPhase::Rowing => {
            let (p, y, oar) = state.sim_core.rowboat.interpolated_pose(alpha);
            let (start, end) = boat_anim_frame_range(Some(state.sim_core.rowboat.row_mode));
            (
                p,
                y,
                state.sim_core.rowboat.pitch,
                state.sim_core.rowboat.roll,
                sample_clip_loop_frames(start, end, oar, frame_count),
            )
        }
        CampaignBoatPhase::ParkedAtPier | CampaignBoatPhase::ParkedAtHotelDock => {
            if !is_paused {
                // Retail PC `boat_anim[4]` (`sh2pc.exe` `0x006e20d4`, `id = 54`): speed `1024`
                // (`1024 / 2048 * 30 = 15.0 fps`; `SLUS_202.28` `0x0039a640` had `32`).
                state.campaign_boat_parked_clock +=
                    dt_sec * (30.0 * sh2_core::campaign::BOAT_ANIM_IDLE_SPEED_PC / 2048.0);
            }
            let (start, end) = boat_anim_frame_range(None);
            (
                glam::Vec3::from_array(boat_render.position_mm),
                boat_render.yaw_rad,
                0.0,
                0.0,
                sample_clip_loop_frames(start, end, state.campaign_boat_parked_clock, frame_count),
            )
        }
    };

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

    // `SCRotZYXSwitch(_sh2bot, 1)` -> `UpdateMatrix` (`SLUS_202.28` `0x0011d200`) +
    // `sceVu0RotMatrix` (`0x002089b0`): `R_y(yaw) * R_x(pitch) * R_z(roll)` (`EulerRot::YXZ`).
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

    // Update Toluca Lake boat interior water occlusion mask (`hh_class_boatmask.c` `0x002981c0`,
    // `shCharacterGetPartsMatrixForShadow(0x10b)` `0x0011f7c0`, `SH2-283`).
    if let Some(bone0_pose) = boat_asset.pose_scratch.first() {
        let mask_mat =
            sh2_core::effects::boatmask_world_matrix_from_row_major(&world_mat, bone0_pose);
        state.render_ctx.update_boatmask(mask_mat);
    } else {
        state.render_ctx.disable_boatmask();
    }
}

/// Evaluates seated rowing James skeletal skinning (`data/chr/jms/jms_stg_lake.anm`, 470 frames =
/// 20 base stage frames `0x4e21` + 3 × 150 rowing frames `0x4e24`/`0x4e25`/`0x4e26` matching
/// `BoatPlayerCheckAnime` `SLUS_202.28` `0x0010ec40` & `sh2pc.exe` `0x008cc708..0x008cc738`)
/// synchronized to `sim_core.rowboat` (`BoatPlayerCheckControl` `0x0026be30` +
/// `shUpdateBoatJamesPosAfterAnime` `0x0026ee10`), applying `(position, yaw, pitch, roll)` from
/// [`sh2_core::boat::BoatJamesSyncPose`].
///
/// Returns `true` when Stage 38 rowing owns James's skinning so standard standing locomotion
/// skinning is bypassed.
pub(crate) fn evaluate_seated_james_boat_skinning(state: &mut AppState, alpha: f32) -> bool {
    if state.active_maria
        || !state
            .campaign_boat_render
            .is_some_and(|b| b.phase == CampaignBoatPhase::Rowing)
    {
        return false;
    }
    let _ = state.ensure_james_anm_path(JAMES_BOAT_ANM_REL_PATH);
    let Some(jms_boat_anm) = state
        .james_anm_cache
        .get(JAMES_BOAT_ANM_REL_PATH)
        .and_then(|opt| opt.as_ref())
    else {
        return false;
    };
    let frame_count = jms_boat_anm.frames.len();
    if frame_count == 0 {
        return false;
    }
    let Some(ref mut c) = state.character else {
        return false;
    };

    let (boat_pos, boat_yaw, oar_frame) = state.sim_core.rowboat.interpolated_pose(alpha);
    let james_sync = sync_james_to_boat_pose(
        boat_pos,
        boat_yaw,
        state.sim_core.rowboat.pitch,
        state.sim_core.rowboat.roll,
        oar_frame,
        state.sim_core.rowboat.anim_speed_q12,
    );
    let (start, end) = james_boat_anim_frame_range(state.sim_core.rowboat.row_mode);
    let (f0, f1, frac) = sample_clip_loop_frames(start, end, james_sync.anim_frame, frame_count);

    interpolate_frames_into(
        &jms_boat_anm.frames[f0],
        &jms_boat_anm.frames[f1],
        frac,
        &mut c.frame_scratch_a,
    );
    evaluate_pose_into(
        &c.model.parents,
        &c.bind_locals,
        &c.frame_scratch_a,
        &mut c.pose_scratch,
    );
    compute_skin_matrices_with_inv_into(
        &c.pose_scratch,
        &c.model.inv_initial_matrices,
        &mut c.skin_scratch,
    );

    // `BoatPlayerCheckControl` (`SLUS_202.28` `0x0026be30`) + `SCRotZYXSwitch(_sh2jms, 1)`
    // (`UpdateMatrix` `0x0011d200`, `sceVu0RotMatrix` `0x002089b0`): `R_y(yaw) * R_x(pitch) * R_z(roll)`
    // (`EulerRot::YXZ`), identical to `_sh2bot`.
    let rot = glam::Mat3::from_euler(
        glam::EulerRot::YXZ,
        james_sync.yaw,
        james_sync.pitch,
        james_sync.roll,
    );
    let cols = rot.to_cols_array_2d();
    let world_mat = [
        [cols[0][0], cols[1][0], cols[2][0], james_sync.position.x],
        [cols[0][1], cols[1][1], cols[2][1], james_sync.position.y],
        [cols[0][2], cols[1][2], cols[2][2], james_sync.position.z],
        [0.0, 0.0, 0.0, 1.0],
    ];
    state.skin_matrices_scratch.clear();
    state.skin_matrices_scratch.reserve(c.skin_scratch.len());
    for orig in &c.skin_scratch {
        let mut out = [[0.0f32; 4]; 4];
        for r in 0..4 {
            for col in 0..4 {
                out[r][col] = world_mat[r][0] * orig[0][col]
                    + world_mat[r][1] * orig[1][col]
                    + world_mat[r][2] * orig[2][col]
                    + world_mat[r][3] * orig[3][col];
            }
        }
        state.skin_matrices_scratch.push(out);
    }
    true
}
