//! Atmospheric fog uniforms, UV-scrolling screen fog (`fog_view_screen_fog`), 3D proximity fog
//! sprites, and steam-vent (`fog_blow`) particle updates.

mod effects;

#[cfg(feature = "dev-tools")]
pub(crate) use effects::resolve_effective_aa;
mod fog_params;
#[cfg(test)]
mod tests;
mod water;

pub(crate) use effects::update_post_process_uniforms;
pub(crate) use fog_params::{
    evaluate_effective_room_fog, resolve_active_atmosphere_room_code, resolve_ps2_room_id,
    StageFclCache,
};
use fog_params::{fcl_env_to_runtime_params, load_or_get_stage_fcl};

use super::super::room_code::StackRoomCode;
use crate::state::AppState;
use sh2_core::fog::R_OBSV_DECK_ID;
use sh2_renderer::fog::{
    GpuFogParticle, PS2_FOG_DEFAULT_COLOR_ALPHA_U8, ROOM_BLOW_PS185, ROOM_BLOW_PS189,
    ROOM_BLOW_PS193,
};

pub(crate) fn update_atmosphere_fog_uniforms(
    state: &mut AppState,
    alpha: f32,
    dt: std::time::Duration,
) {
    let det_fog_time = state.sim_core.deterministic_fog_time(alpha);
    let curr_sim_tick = state.sim_core.tick_counter;
    let mut blow_frame_steps = curr_sim_tick
        .saturating_sub(state.last_fog_blow_tick)
        .min(6) as i32;
    state.last_fog_blow_tick = curr_sim_tick;
    let mut fog_dt = (det_fog_time - state.last_fog_time).clamp(0.0, 0.1);
    state.last_fog_time = det_fog_time;

    // In `SLUS_202.28` `sh2gfw_fogtest_calcmain` (`0x0016e760`, `Fog/sh2gfw_fogtest_main.c:71-72`)
    // -> `fogMoveParticle` (`0x0016a540`, `Fog/fog.c`) / `fogMoveParticle2` (`0x00274f30`,
    // `Fog/fog_blow.c`), outdoor fog continues drifting during locked stage event programs (e.g.
    // Stage 5 `cb05` `ev_prog[3]` where `allow_gameplay_sim == false` pauses
    // `sim_core.tick_counter`), freezing only when an explicit Pause/Inventory/Map/Memo menu is
    // open (`SH2-227`).
    let menu_paused = state.menu_ctrl.pause_menu.is_open
        || state.ingame_menus.is_any_open()
        || matches!(
            state.campaign_orchestrator.as_ref().map(|o| &o.phase),
            Some(sh2_core::campaign::CampaignPhase::OverlayMenu(_))
        );
    if fog_dt <= 1e-6 && !menu_paused {
        let fallback_dt = dt.as_secs_f32().clamp(0.0, 0.1);
        if fallback_dt > 0.0 {
            fog_dt = fallback_dt;
            state.fog_event_clock_accum_secs += fallback_dt;
            let extra_ticks = (state.fog_event_clock_accum_secs * 60.0).floor() as i32;
            if extra_ticks > 0 {
                state.fog_event_clock_accum_secs -= (extra_ticks as f32) / 60.0;
                blow_frame_steps = (blow_frame_steps + extra_ticks).min(6);
            }
        }
    } else {
        state.fog_event_clock_accum_secs = 0.0;
    }
    state.fog_uniforms.time += fog_dt;

    // Step 1:1 `fog_view_screen_fog` (`SLUS_202.28` `0x0016c1c0`) camera/view lookup and resolve
    // the active room code from the locking `DramaDemo` `stage_name` (e.g. `"ap84"` during
    // `knife_agl`) rather than stale `ScenarioState::current_room` (`"ap92"`, `SH2-407`).
    let active_cutscene_stage_name = state
        .drama_demo_session
        .as_ref()
        .filter(|s| s.player.locks_gameplay_input())
        .map(|s| s.player.info.stage_name);
    let active_room_owned = StackRoomCode::from_str_lossy(resolve_active_atmosphere_room_code(
        state.sim_core.scenario.current_room.as_str(),
        active_cutscene_stage_name,
    ));
    let (cam_eye, view_mat) = state
        .drama_demo_session
        .as_ref()
        .filter(|s| s.player.locks_gameplay_input())
        .map(|s| (s.player.camera.eye, s.player.camera.view_matrix()))
        .unwrap_or_else(|| {
            (
                state.sim_core.active_camera_eye(alpha),
                state.sim_core.active_view_matrix(alpha),
            )
        });
    // Sync fog evaluation position from the active locking `DramaDemo`'s handoff transform
    // (leaving `sim_core.scenario.player_position` untouched for `SH2-354`) so `.fcl` zone lookup
    // and fog particle anchors track cutscene movement (`SH2-412`).
    let player_pos = state
        .drama_demo_session
        .as_ref()
        .filter(|s| s.player.locks_gameplay_input())
        .and_then(|s| s.player.player_handoff_transform().map(|(pos, _)| pos))
        .unwrap_or(state.sim_core.scenario.player_position);
    let ps2_room_id = resolve_ps2_room_id(&active_room_owned, state.active_test_room);

    let video = &state.menu_ctrl.options_menu.original_config.video;
    let enable_sh2ee_world_fixes = state
        .menu_ctrl
        .options_menu
        .original_config
        .game
        .enable_sh2ee_world_fixes;
    let is_night_time_of_day = state.sim_core.scenario.has_flag(251);
    let (mut effective_fog, mut room_eval) = evaluate_effective_room_fog(
        &state.fog_uniforms,
        &active_room_owned,
        ps2_room_id,
        player_pos.y,
        cam_eye.y,
        state.sim_core.scenario.is_flashlight_active(),
        is_night_time_of_day,
        state.sim_core.scenario.scenario,
        video,
        enable_sh2ee_world_fixes,
    );
    // Apply retail `sh2pc.exe` per-stage `PreDraw` dynamic fog overrides (`SH2-393`: Town West
    // sunset, `ob01`/`ca*`/`cb*`/`cc*`/`cd*`, and Night Town camera-depth `fog_near` `0x0047c7a0`).
    if let Some(ref ov) = state.last_stage_predraw.fog_override {
        let near = ov.fog_near_mm.unwrap_or(effective_fog.fog_near);
        let far = ov.fog_far_mm.unwrap_or(effective_fog.fog_far);
        let fog_min = ov.fog_min_gs.map_or(room_eval.fog_min, |gs| {
            ((255.0 - gs) / 255.0).clamp(0.0, 1.0)
        });
        let fog_max = ov.fog_max_gs.map_or(room_eval.fog_max, |gs| {
            ((255.0 - gs) / 255.0).clamp(0.0, 1.0)
        });
        effective_fog.set_depth_fog_bounds(near, far, fog_min, fog_max);
        if let Some([r, g, b]) = ov.fog_color_rgb {
            effective_fog.fog_color[0] = f32::from(r) / 255.0;
            effective_fog.fog_color[1] = f32::from(g) / 255.0;
            effective_fog.fog_color[2] = f32::from(b) / 255.0;
        }
        if let Some(rgb) = ov.particle_color_rgb {
            room_eval.particle_color_rgb = rgb;
            effective_fog.particle_color = [rgb[0], rgb[1], rgb[2], 1.0];
        }
    }

    let cutscene_locks_gameplay = state
        .drama_demo_session
        .as_ref()
        .is_some_and(|s| s.player.locks_gameplay_input());
    let modern_fog_comp = state.sim_core.evaluate_modern_camera_fog_compensation(
        alpha,
        if menu_paused {
            0.0
        } else {
            dt.as_secs_f32().clamp(0.0, 0.1)
        },
        cutscene_locks_gameplay,
        video.modern_camera_fog_compensation,
    );
    let bypass_dark_fog = sh2_core::fog::should_bypass_fog_compensation_for_dark_fog([
        effective_fog.fog_color[0],
        effective_fog.fog_color[1],
        effective_fog.fog_color[2],
    ]);
    effective_fog.apply_modern_camera_compensation(if bypass_dark_fog {
        &sh2_core::fog::ModernCameraFogCompensation::NONE
    } else {
        &modern_fog_comp
    });

    if let Some(ref session) = state.drama_demo_session {
        if session.player.locks_gameplay_input() {
            if let Some(rgb) = session.player.atmosphere.horizon_fog_rgb_override {
                effective_fog.fog_color[0] = rgb[0];
                effective_fog.fog_color[1] = rgb[1];
                effective_fog.fog_color[2] = rgb[2];
            }
            effective_fog.fog_color[3] *= session.player.atmosphere.fog_density_scale;
        }
    }

    state.fog_particle_scratch.clear();

    // Evaluate active `.fcl` zone (`fogSetAreaEnvironment` `0x0016e4a0`), step 1:1 PS2 wind &
    // localized 3D proximity fog particles (`fogMoveParticle` `0x0016a540`), then feed the live
    // unscaled wind vector `_DAT_005814b0` into `fog_view_screen_fog` (`0x0016c1c0`) and GPU uniforms.
    let mut active_area_mm = room_eval.particle_range_z_mm;
    let mut active_size_mm = room_eval.particle_size_mm;
    let mut active_alpha_u8 = room_eval.particle_alpha_u8;
    let mut active_fcl_env_zone: Option<usize> = None;
    let mut active_fog_anchor = player_pos;
    if effective_fog.layer2_params[3] > 0.5 && effective_fog.density > 0.0 {
        let env_params = if let Some(fcl) = load_or_get_stage_fcl(
            &mut state.cached_stage_fcl,
            &active_room_owned,
            [player_pos.x, player_pos.y, player_pos.z],
            state.active_test_room,
        ) {
            if let Some((env_idx, fcl_env)) = fcl.evaluate_area_env(player_pos.x, player_pos.z) {
                active_fcl_env_zone = Some(env_idx);
                fcl_env_to_runtime_params(
                    fcl_env,
                    ps2_room_id,
                    &room_eval,
                    enable_sh2ee_world_fixes,
                )
            } else {
                sh2_core::fog::FogEnvParams {
                    part_num: if room_eval.particle_count > 0 {
                        room_eval.particle_count
                    } else {
                        sh2_core::fog::PS2_DEFAULT_FOG_PARTICLE_COUNT
                    },
                    range_x_mm: room_eval.particle_range_x_mm,
                    range_z_mm: room_eval.particle_range_z_mm,
                    size_mm: room_eval.particle_size_mm,
                    y_fix_mm: room_eval.particle_fixed_y_mm.unwrap_or(0.0),
                    wind_type: if ps2_room_id == R_OBSV_DECK_ID {
                        0x12
                    } else {
                        0
                    },
                    flags: if room_eval.particle_floor_follow {
                        0x08
                    } else {
                        0
                    },
                    subdiv: room_eval.particle_subdiv,
                    alpha_u8: room_eval.particle_alpha_u8,
                    ..sh2_core::fog::FogEnvParams::default()
                }
            }
        } else {
            sh2_core::fog::FogEnvParams {
                part_num: if room_eval.particle_count > 0 {
                    room_eval.particle_count
                } else {
                    sh2_core::fog::PS2_DEFAULT_FOG_PARTICLE_COUNT
                },
                range_x_mm: room_eval.particle_range_x_mm,
                range_z_mm: room_eval.particle_range_z_mm,
                size_mm: room_eval.particle_size_mm,
                y_fix_mm: room_eval.particle_fixed_y_mm.unwrap_or(0.0),
                wind_type: if ps2_room_id == R_OBSV_DECK_ID {
                    0x12
                } else {
                    0
                },
                flags: if room_eval.particle_floor_follow {
                    0x08
                } else {
                    0
                },
                subdiv: room_eval.particle_subdiv,
                alpha_u8: room_eval.particle_alpha_u8,
                ..sh2_core::fog::FogEnvParams::default()
            }
        };

        active_area_mm = env_params.range_z_mm;
        active_size_mm = env_params.size_mm;
        active_alpha_u8 = env_params.alpha_u8;
        state
            .fog_particles
            .set_environment(env_params, ps2_room_id == R_OBSV_DECK_ID);

        let floor_follow = (env_params.flags & 0x08) != 0;
        let fixed_y_mm = if env_params.subdiv != 0 && !floor_follow {
            Some(env_params.y_fix_mm)
        } else {
            None
        };

        // Exact `SLUS_202.28` `Fog/fogdata.c:150-156,166-171` (`0x0016c8a0`) & `fogSetLocalPosV`
        // (`0x0016c6d0`, `Fog/fog.c:2965-2983`):
        // - `ob01` (`DAT_00581534 == 0x05`) pins `anchor_y = +1000.0 mm`, `anchor_z = +7000.0 mm`.
        // - `ps189` (`DAT_00581534 == 'h'`, `0x8f`) pins `_DAT_00581480` to `(100000.0, 0.0, -100000.0)`
        //   so the `1300 mm` `psGB.fcl` `env[2]` cold-storage volume and `fog_blow` vents stay centered
        //   on the meat locker instead of spilling behind the walls (`SH2-389`).
        // - Other stages clamp anchor to `2000.0 mm` along camera->player when `|player - cam| > 2000.0`.
        let cam_to_player = player_pos - cam_eye;
        let cam_dist = cam_to_player.length();
        let anchor = if ps2_room_id == R_OBSV_DECK_ID {
            [
                player_pos.x,
                sh2_core::fog::OB_FOG_ANCHOR_Y_MM,
                sh2_core::fog::OB_FOG_ANCHOR_Z_MM,
            ]
        } else if ps2_room_id == ROOM_BLOW_PS189 {
            sh2_core::fog::PS189_FOG_ANCHOR_MM
        } else if cam_dist > sh2_core::fog::PS2_DEFAULT_FOG_VOLUME_HALF_EXTENT_MM {
            let projected = cam_eye
                + (cam_to_player / cam_dist) * sh2_core::fog::PS2_DEFAULT_FOG_VOLUME_HALF_EXTENT_MM;
            // Exact `fogSetLocalPosV` (`0x0016c6d0`, `Fog/fog.c:2980-2982`): when `subdiv != 0` and
            // `!floor_follow` (e.g. `cbGB.fcl` `env[0]` `y_fix = -100 mm`, `subdiv = 1`), pin
            // `anchor_y` to `y_fix` so the bottom slab edge stays flush with `floor_y` and receives
            // the full 300 mm floor fade instead of floating mid-air and creating a sharp horizontal
            // cutoff band (`cb64`, `SH2-229`).
            let anchor_y = fixed_y_mm.unwrap_or(projected.y);
            [projected.x, anchor_y, projected.z]
        } else {
            let anchor_y = fixed_y_mm.unwrap_or(player_pos.y);
            [player_pos.x, anchor_y, player_pos.z]
        };
        active_fog_anchor = glam::Vec3::from_array(anchor);
        let player_arr = [player_pos.x, player_pos.y, player_pos.z];
        state.fog_particles.step_ps2(
            fog_dt,
            room_eval.grid_repulsion_override,
            anchor,
            player_arr,
            room_eval.james_fog_influence_mm,
        );

        let particle_rgb = room_eval.particle_color_rgb;
        // Exact `fogMakePacket` (`0x0016bb70`, `Fog/fog.c:2338-2339`) & `FUN_004896e0` (`0x004896e0`,
        // `sh2pc_00480000.c:5603-5604, 5678`): `floor_y` tracks `player_pos.y` when `flags & 0x08 != 0`,
        // otherwise uses `.fcl` `y_fix` (except `ob01` valley fog below cliff where `y_fix = +10000 mm`).
        let floor_y = if floor_follow {
            Some(player_pos.y)
        } else if ps2_room_id == R_OBSV_DECK_ID {
            None
        } else {
            fixed_y_mm
        };
        state
            .fog_particle_scratch
            .extend(state.fog_particles.particles().iter().map(|p| {
                let wy = anchor[1] + p.local_pos[1];
                let alpha = sh2_core::fog::evaluate_ps2_particle_raw_floor_alpha(
                    wy,
                    p.clamped_alpha_raw,
                    floor_y,
                    env_params.size_mm,
                );
                GpuFogParticle {
                    world_pos_radius: [
                        anchor[0] + p.local_pos[0],
                        wy,
                        anchor[2] + p.local_pos[2],
                        p.radius_mm,
                    ],
                    color_alpha: [particle_rgb[0], particle_rgb[1], particle_rgb[2], alpha],
                }
            }));
    }

    let live_wind = state.fog_particles.wind_vec();
    let vol_drift = state.fog_particles.volumetric_wind_drift();
    effective_fog.wind_vec = [vol_drift[0], vol_drift[1], 0.0, 1.0];

    // Exact 1:1 `fog_view_screen_fog` (`SLUS_202.28` `0x0016c1c0`, `Fog/fog.c:2638,2666-2671`;
    // `sh2pc.exe` `FUN_00487210` `0x00487210`, `sh2pc_00480000.c:4334-4336`):
    // - displacement is `prev_cam - curr_cam` (clamped on large camera-cut teleports > 5000 mm),
    // - divisor is `_DAT_00581514` (`fogSetProjection(_VbScreenInfo)` `0x0016c530` ≈ `512.0`),
    //   NOT `FogEnv.area` (`_DAT_00581508`), restoring 1:1 camera-coupled mist parallax (`SH2-229`).
    let raw_prev_minus_curr = state.last_screen_fog_cam - cam_eye;
    let cam_delta = if raw_prev_minus_curr.length_squared() > 5_000.0 * 5_000.0 {
        glam::Vec3::ZERO
    } else {
        raw_prev_minus_curr
    };
    state.last_screen_fog_cam = cam_eye;
    let _ = active_area_mm;
    if effective_fog.layer2_params[3] > 0.5 && effective_fog.density > 0.0 {
        let fog_color_a = (effective_fog.fog_color[3] * f32::from(PS2_FOG_DEFAULT_COLOR_ALPHA_U8))
            .round()
            .clamp(0.0, 255.0) as u8;
        let screen_eval = state.screen_fog_state.step_with_options(
            &sh2_renderer::fog::ScreenFogStepInput {
                cam_delta,
                area_size: sh2_renderer::fog::PS2_FOG_DEFAULT_PROJECTION,
                wind_vec: glam::Vec3::from_array(live_wind),
                // Exact `fog_view_screen_fog` (`0x0016c1c0`): unscaled `dt_scale = fog_dt * 60.0`
                // (`FogSpeedFix` ONLY modifies `fog_part_grid` repulsion, NEVER screen fog!).
                dt_scale: fog_dt * 60.0,
                world_view_rot: glam::Mat3::from_mat4(view_mat),
                fog_color_a,
                fog_alpha_param: active_alpha_u8,
            },
            video.enable_forward_fog_parallax,
        );
        effective_fog.screen_fog_uv = state.screen_fog_state.to_gpu_vec4(&screen_eval);
    } else {
        effective_fog.screen_fog_uv[3] = 0.0;
    }
    #[cfg(feature = "dev-tools")]
    if state.photo_mode.active {
        let ov = &state.photo_mode.overrides;
        effective_fog.density = (effective_fog.density * ov.fog_density_scale).max(0.0);
        if let Some([r, g, b]) = ov.fog_color_override {
            effective_fog.fog_color[0] = r;
            effective_fog.fog_color[1] = g;
            effective_fog.fog_color[2] = b;
        }
    }
    #[cfg(feature = "dev-tools")]
    if state.rosetta_tuner.is_effective(state.dev_console.enabled) {
        let rt = &state.rosetta_tuner;
        if let Some(near) = rt.fog.fog_near_mm {
            effective_fog.fog_near = near;
        }
        if let Some(far) = rt.fog.fog_far_mm {
            effective_fog.fog_far = far.max(effective_fog.fog_near + 5.0);
        }
        if let Some(scale) = rt.fog.density_scale_override() {
            effective_fog.density = (effective_fog.density * scale).max(0.0);
        }
        if rt.ambifog.fog_enable == Some(false) {
            effective_fog.density = 0.0;
        }
        if let Some([r, g, b]) = rt.ambifog.fog_color_norm() {
            effective_fog.fog_color[0] = r;
            effective_fog.fog_color[1] = g;
            effective_fog.fog_color[2] = b;
        }
    }
    if state.seamless_door.crossfade.is_active() {
        effective_fog = state.seamless_door.blend_fog_uniforms(&effective_fog);
    }
    state.seamless_door.last_effective_fog = Some(effective_fog);
    state.render_ctx.update_fog(&effective_fog);
    #[cfg(feature = "dev-tools")]
    {
        state.active_fog_telemetry = crate::playtest_hud::ActiveFogTelemetry {
            fcl_env_zone: active_fcl_env_zone,
            fog_near_mm: effective_fog.fog_near,
            fog_far_mm: effective_fog.fog_far,
        };
    }
    #[cfg(not(feature = "dev-tools"))]
    let _ = active_fcl_env_zone;

    // Step 1:1 `Fog/fog_blow.c` (`0x00274ca0..0x00275480`) steam-vent particles for indoor
    // meat-locker / Eddie boss rooms (`0x8e`, `0x8f`, `0x90`) on fixed 60 Hz ticks.
    // Use `room_eval.particle_color_rgb` (`PS2_FOG_PARTICLE_MIST_RGB`) rather than depth-fog
    // `fog_rgb` (which is `[0.0, 0.0, 0.0]` black for indoor rooms, making steam-vent mist
    // invisible in `ps189`/`ps193`, `SH2-385`).
    if state.fog_blow_system.active_room_id != ps2_room_id {
        state.fog_blow_system.set_room(ps2_room_id);
    }
    if effective_fog.density > 0.0
        && matches!(
            ps2_room_id,
            ROOM_BLOW_PS185 | ROOM_BLOW_PS189 | ROOM_BLOW_PS193
        )
    {
        // Sync active `psGB.fcl` `FogEnv` max particle size (`_DAT_00581510`) and target GS alpha
        // (`_DAT_0058152e`: `80` in `ps189` `env[2]`, `64` in `ps193` `env[1]`) matching
        // `fogSetEnvironment` (`0x00168dd0`) -> `fogBlow`/`fogMoveParticle2` (`0x00274dc0`, `SH2-389`).
        state
            .fog_blow_system
            .set_environment_params(active_size_mm, f32::from(active_alpha_u8));
        for _ in 0..blow_frame_steps {
            state.fog_blow_system.tick(1.0 / 60.0, 1, active_fog_anchor);
        }
        state.fog_blow_system.write_gpu_instances(
            room_eval.particle_color_rgb,
            &mut state.fog_particle_scratch,
        );
    }

    state
        .render_ctx
        .update_fog_particles(&state.fog_particle_scratch);

    effects::update_world_effects(
        state,
        alpha,
        fog_dt,
        ps2_room_id,
        cam_eye,
        view_mat,
        &effective_fog,
    );
}
