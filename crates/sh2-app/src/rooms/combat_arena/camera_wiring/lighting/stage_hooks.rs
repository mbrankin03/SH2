//! Runtime evaluation bridge between `AppState` and `sh2_core::lighting::stage_draw_hooks`
//! (`Exec_PreDraw_OVfunc` / `Exec_PostDraw_OVfunc`, `SH2-393`).

use crate::state::AppState;
use sh2_core::lighting::stage_draw_hooks::{
    evaluate_stage_predraw_hooks, StagePreDrawInput, StagePreDrawOutput, FLAG_AP42_TV_LIGHT_ON,
    FLAG_AP88_PH_SIREN_DONE, FLAG_AP88_PH_SIREN_START, FLAG_RU73_LIGHTING_SUPPRESSED,
    FLAG_TOWN_WEST_ROSEWATER_DONE, FLAG_TOWN_WEST_SUNSET_COMPLETE, FLAG_TOWN_WEST_SUNSET_START,
};

/// Evaluates retail `sh2pc.exe` per-stage `PreDraw` / `PostDraw` hooks for the current frame,
/// stepping 30 Hz stateful oscillators (`ru21`, Labyrinth, `ap88`) from `sim_core.tick_counter / 2`.
#[allow(clippy::too_many_arguments)]
pub(super) fn evaluate_runtime_stage_predraw(
    state: &mut AppState,
    alpha: f32,
    effective_room_code: &str,
    packed_map_id: Option<u32>,
    is_night: bool,
    demo_id: u32,
    demo_frame: f32,
    cam_eye: glam::Vec3,
) -> StagePreDrawOutput {
    let map_id = packed_map_id
        .or_else(|| sh2_core::fog::packed_map_id_from_stage_code(effective_room_code))
        .unwrap_or(0);
    let ps2_tick_30hz = state.sim_core.tick_counter / 2;
    let ticks_30hz = ps2_tick_30hz
        .saturating_sub(state.stage_draw_hooks.last_tick_30hz)
        .min(6) as u32;
    state.stage_draw_hooks.last_tick_30hz = ps2_tick_30hz;

    let player_pos = state.sim_core.scenario.player_position;
    let view_mat = state
        .drama_demo_session
        .as_ref()
        .filter(|s| s.player.locks_gameplay_input())
        .map(|s| s.player.camera.view_matrix())
        .unwrap_or_else(|| state.sim_core.active_view_matrix(alpha));
    // View-space forward direction in world space (`-row2` of view matrix in RH, or normalized `target - eye`).
    let cam_forward = {
        let f = glam::Vec3::new(-view_mat.x_axis.z, -view_mat.y_axis.z, -view_mat.z_axis.z);
        if f.length_squared() > 1e-6 {
            f.normalize()
        } else {
            (player_pos - cam_eye).normalize_or(glam::Vec3::Z)
        }
    };
    let player_view = view_mat.transform_point3(player_pos);
    let player_view_z_mm = player_view.z.abs();

    let room_id =
        i16::try_from(sh2_core::fog::room_id_from_stage_code(effective_room_code)).unwrap_or(0);
    let event_progress = super::shadow_volumes::resolve_live_event_progress(
        state,
        effective_room_code,
        room_id,
        player_pos,
    );
    let play_time_secs = state.campaign_orchestrator.as_ref().map_or_else(
        || state.sim_core.deterministic_fog_time(alpha),
        |o| o.play_time_secs as f32,
    );

    let input = StagePreDrawInput {
        packed_map_id: map_id,
        scenario: state.sim_core.scenario.scenario,
        is_night,
        demo_id,
        demo_frame,
        event_progress,
        player_pos_mm: player_pos.to_array(),
        cam_pos_mm: cam_eye.to_array(),
        cam_forward: cam_forward.to_array(),
        player_view_z_mm,
        play_time_secs,
        flag_ap42_tv_on: state.sim_core.scenario.has_flag(FLAG_AP42_TV_LIGHT_ON),
        flag_town_west_rosewater_done: state
            .sim_core
            .scenario
            .has_flag(FLAG_TOWN_WEST_ROSEWATER_DONE),
        flag_town_west_sunset_started: state
            .sim_core
            .scenario
            .has_flag(FLAG_TOWN_WEST_SUNSET_START),
        flag_town_west_sunset_complete: state
            .sim_core
            .scenario
            .has_flag(FLAG_TOWN_WEST_SUNSET_COMPLETE),
        flag_ru73_lighting_suppressed: state
            .sim_core
            .scenario
            .has_flag(FLAG_RU73_LIGHTING_SUPPRESSED),
        flag_ap88_ph_siren_active: state.sim_core.scenario.has_flag(FLAG_AP88_PH_SIREN_START)
            && !state.sim_core.scenario.has_flag(FLAG_AP88_PH_SIREN_DONE),
        ticks_30hz,
    };

    let out = evaluate_stage_predraw_hooks(&mut state.stage_draw_hooks, &input);
    state.last_stage_predraw = out;
    out
}
