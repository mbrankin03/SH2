//! 60 Hz simulation step, skeletal skinning, cutscene camera/lighting overrides, and 3D scene rendering
//! for 3D Stage Exploration & Combat Arena (`SH2-13` / `SH2-57` / `SH2-63`).

mod atmosphere;

#[cfg(feature = "dev-tools")]
pub(crate) use atmosphere::resolve_effective_aa;
mod cutscene;
mod scene;
mod simulation;
pub(crate) mod skinning;
pub(crate) mod vfx;
pub(crate) mod vfx_spawners;
mod visibility;
pub(crate) mod weather_fx;

use std::time::Duration;

use crate::state::AppState;

pub(crate) use atmosphere::{
    update_atmosphere_fog_uniforms, update_post_process_uniforms, StageFclCache,
};
pub(crate) use simulation::{step_audio_managers, CombatSimScratch};
pub(crate) use vfx::RuntimeVfxState;

/// Returns `true` only when `CombatArenaRoomController` should poll host input, step 60 Hz
/// locomotion/combat simulation, and emit footstep audio (`SH2-277`).
#[inline]
pub(crate) const fn should_step_combat_arena_simulation(is_paused: bool, is_in_game: bool) -> bool {
    !is_paused && is_in_game
}

/// Returns `true` when First-Person locked event-animation head tracking (`SH2-312`) should
/// step with `dt_sec`: `ticks_processed == 0` (either high-refresh sub-tick frame or live
/// Campaign event lock where `allow_sim == false` sets `render_paused = true`) AND `dt_sec > 0.0`
/// (which is zeroed on user pause and sync loads).
#[inline]
pub(crate) const fn should_step_fps_event_head_follow(ticks_processed: u32, dt_sec: f32) -> bool {
    ticks_processed == 0 && dt_sec > 0.0
}

pub(super) fn tick_and_render_combat_arena_3d(
    state: &mut AppState,
    dt: Duration,
    dt_sec: f32,
    _aspect: f32,
    is_paused: bool,
    is_in_game: bool,
) {
    // 1. Sync PS2/PC `SCNowDemoEventSwitch` (`0x0011e730` / `FUN_00538990` `0x00538990`, bit `0x2000`)
    //    before stepping `sim_core` so active `DramaDemo` / `FmvPlayback` cutscenes bypass
    //    `PlayerFunction` (`0x0010ede0`), zero fatigue/idle timers, and never loop `0x2B09`
    //    (`SE_JAMES_TIRED_BREATH`).
    let demo_event_active = state
        .drama_demo_session
        .as_ref()
        .is_some_and(|s| s.player.locks_gameplay_input())
        || state.campaign_orchestrator.as_ref().is_some_and(|o| {
            matches!(
                o.phase,
                sh2_core::campaign::CampaignPhase::DramaDemo { .. }
                    | sh2_core::campaign::CampaignPhase::FmvPlayback { .. }
            )
        });
    state.sim_core.set_demo_event_active(demo_event_active);

    // 1b. Sync host keyboard/mouse axes + handoffs & advance 60 Hz simulation, combat, and audio
    let ticks_processed = if should_step_combat_arena_simulation(is_paused, is_in_game) {
        super::camera_wiring::sync_host_input_and_handoffs(state);
        super::camera_wiring::sync_player_pose_and_visibility(state);
        simulation::step_simulation_and_audio(state, dt, is_in_game)
    } else {
        simulation::sync_continuous_weapon_sfx(state, 0.0, false, false, true);
        if is_in_game {
            simulation::step_audio_managers(state, dt, true);
        }
        0
    };

    // 2. Advance active in-engine 3D cutscene (`DramaDemoPlayer`, `SH2-63` / `SH2-77`)
    let alpha = state.sim_core.interpolation_alpha();
    let cutscene_camera_override = cutscene::step_cutscene_player(state, dt, is_paused);

    // 3. Sample player, cutscene actor, & enemy skeletal animations at sub-frame alpha,
    //    then feed animated `.mdl` head-bone pose & submesh visibility into `sim_core` / `gpu_mesh`
    let (player_pos, player_yaw) = state.sim_core.interpolated_player_pose(alpha);
    if !crate::rooms::campaign_room::boat::evaluate_seated_james_boat_skinning(state, alpha) {
        skinning::evaluate_player_skinning(
            state,
            alpha,
            is_paused,
            ticks_processed,
            player_pos,
            player_yaw,
        );
    }
    super::camera_wiring::sync_player_pose_and_visibility(state);
    if should_step_fps_event_head_follow(ticks_processed, dt_sec) {
        state
            .sim_core
            .step_first_person_head_follow_while_locked(dt_sec);
    }
    skinning::evaluate_cutscene_actors_skinning(state);
    skinning::evaluate_companion_maria_skinning(state, alpha);
    crate::rooms::campaign_room::boat::evaluate_campaign_boat_skinning(
        state,
        alpha,
        dt.as_secs_f32(),
        is_paused,
    );
    let enemy_post_pose_dt = if !is_paused && ticks_processed > 0 {
        ((ticks_processed as f32) / 60.0).min(0.1)
    } else {
        0.0
    };
    let is_ob01 = state
        .sim_core
        .scenario
        .current_room
        .eq_ignore_ascii_case("ob01");
    let room_id = sh2_renderer::GpuMap::parse_base_room_id_from_map_name(
        &state.sim_core.scenario.current_room,
    ) as u8;
    let render_cutscene_active = visibility::is_render_cutscene_active(state);
    visibility::sync_map_geo_visibility_overrides(
        state,
        is_ob01,
        room_id,
        render_cutscene_active,
        player_pos,
    );
    skinning::evaluate_enemy_skinning_with_dt(state, alpha, enemy_post_pose_dt);
    state
        .campaign_npcs
        .evaluate_skinning(dt.as_secs_f32(), is_paused);
    let clock_bone_z = sh2_core::events::stages_act1::act1_clock_bone_z_angles_rad(
        &state.sim_core.scenario.puzzle_state,
    );
    state
        .campaign_stage_props
        .evaluate_transforms_with_clock(Some(clock_bone_z));
    state
        .campaign_stage_models
        .evaluate_transforms(dt.as_secs_f32(), is_paused);
    state.campaign_pickups.evaluate_transforms();

    // Upload active Lying Figure acid-spit & Hyper Spray mist billboards (`enEfctDrawPoisonFog`
    // `0x0014efa0` / `enEfctDrawSpray` `0x00150000`, `SH2-220`) using a zero-alloc stack buffer.
    let spray_particles = state.combat_arena.ai.spray_emitter.particles();
    let spray_count = spray_particles
        .len()
        .min(sh2_renderer::effects::MAX_GPU_SPRAY_PARTICLES);
    if spray_count == 0 {
        state.render_ctx.update_spray_particles(&[]);
    } else {
        let mut gpu_spray: [sh2_renderer::effects::GpuSprayParticle;
            sh2_renderer::effects::MAX_GPU_SPRAY_PARTICLES] =
            [bytemuck::Zeroable::zeroed(); sh2_renderer::effects::MAX_GPU_SPRAY_PARTICLES];
        for (dst, src) in gpu_spray[..spray_count]
            .iter_mut()
            .zip(&spray_particles[..spray_count])
        {
            *dst = sh2_renderer::effects::GpuSprayParticle::from(src);
        }
        state
            .render_ctx
            .update_spray_particles(&gpu_spray[..spray_count]);
    }

    #[cfg(feature = "dev-tools")]
    state.frame_phase_telemetry.mark_encode_3d_start();

    // 4. Upload look-coupled flashlight & stage `PreDraw` hooks BEFORE camera uniforms so
    //    `camera_wiring` reads Frame N's exact `StageFogOverride::clip_far_mm` (`SH2-393`),
    //    followed by fog and post-processing uniforms (`SH2-225`).
    super::camera_wiring::update_spotlight_uniforms(state, alpha);
    super::camera_wiring::update_camera_uniforms(state, alpha, cutscene_camera_override);
    update_atmosphere_fog_uniforms(state, alpha, dt);
    let grain_intensity = (state
        .menu_ctrl
        .options_menu
        .original_config
        .video
        .grain_intensity as f32)
        / 100.0;
    update_post_process_uniforms(state, grain_intensity, dt_sec, false, false);

    // 5. Submit 3D map, skeletal meshes (plus full-body planar mirror reflections in RestroomStart), and optional collision wireframe overlay
    scene::submit_scene_draw(state, is_in_game, player_pos);
}

#[cfg(test)]
mod tests {
    use super::{should_step_combat_arena_simulation, should_step_fps_event_head_follow};

    #[test]
    fn campaign_event_lock_steps_fps_head_follow_while_user_pause_does_not() {
        // Live Campaign item pickup: `allow_sim == false` -> `render_paused = true`, so
        // `should_step_combat_arena_simulation(true, true) == false` (`ticks_processed == 0`),
        // while `render_dt_sec = campaign_dt_sec > 0.0` -> head-follow MUST step.
        assert!(!should_step_combat_arena_simulation(true, true));
        assert!(should_step_fps_event_head_follow(0, 1.0 / 60.0));

        // User Pause Menu or sync load zeroes `render_dt_sec` -> head-follow MUST NOT step.
        assert!(!should_step_fps_event_head_follow(0, 0.0));
        assert!(!should_step_fps_event_head_follow(0, -0.01));

        // Normal 60 Hz frame where `sim_core.update(dt)` already stepped -> avoid double-stepping.
        assert!(!should_step_fps_event_head_follow(1, 1.0 / 60.0));
    }
}
