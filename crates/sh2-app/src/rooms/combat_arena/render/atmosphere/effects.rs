//! World-space dust motes, blood decals, Stage 4 Forest Pond water, weather/lens-flare,
//! and per-frame post-processing uniform updates (`SH2-79`, `SH2-199`).

use crate::state::AppState;
use sh2_renderer::fog::FogUniforms;

/// Steps airborne dust motes, impact-queue blood decals, Stage 4 Forest/Cemetery pond water,
/// and weather/lens-flare overlays for the current frame.
pub(super) fn update_world_effects(
    state: &mut AppState,
    alpha: f32,
    fog_dt: f32,
    ps2_room_id: u32,
    cam_eye: glam::Vec3,
    view_mat: glam::Mat4,
    effective_fog: &FogUniforms,
) {
    let curr_sim_tick = state.sim_core.tick_counter;
    // Step `Effect2/hh_class_dust_00.c` (`0x00257f30`) airborne dust motes on fixed 60 Hz ticks
    // and evaluate `HH_ClassWrapper_SpotLight_ColorRatio_Calculator` (`0x00269840`).
    let dust_steps = curr_sim_tick.saturating_sub(state.last_dust_tick).min(6) as u32;
    state.last_dust_tick = curr_sim_tick;
    for _ in 0..dust_steps {
        state.dust_system.tick(sh2_core::lighting::DUST_DT_60HZ);
    }
    state.dust_particle_scratch.clear();
    for mote in &state.dust_system.motes {
        state
            .dust_particle_scratch
            .push(sh2_renderer::effects::GpuDustParticle::from_mote(
                mote,
                &state.dust_spotlight,
            ));
    }
    state
        .render_ctx
        .update_dust_particles(&state.dust_particle_scratch);

    // Step `Effect2/hh_class_blood_*.c` Impact Queue Blood System (`SH2-79`)
    let blood_steps = curr_sim_tick.saturating_sub(state.last_blood_tick).min(6) as u32;
    state.last_blood_tick = curr_sim_tick;
    let game_cfg = &state.menu_ctrl.options_menu.original_config.game;
    let blood_cfg = sh2_core::effects::BloodSystemConfig {
        blood_color: game_cfg.blood_color,
        blood_size_scale: sh2_core::effects::resolve_blood_size_scale(
            game_cfg.enable_sh2ee_world_fixes,
        ),
        persistent_room_decals: game_cfg.enable_persistent_blood_decals,
        non_subtractive_fallback: false,
    };
    let footstep_now = state.sim_core.blood_footstep_triggered;
    state.sim_core.blood_footstep_triggered = false;
    let player_pos = state.sim_core.scenario.player_position;
    let player_yaw = state.sim_core.scenario.player_yaw;
    let collision = &state.sim_core.collision;
    for step_idx in 0..blood_steps {
        state.blood_system.step(
            sh2_core::effects::blood::BLOOD_DT_60HZ,
            |pos| {
                // `clCollectCharaHeightNormal` (`SLUS_202.28` `0x00135090`, `cl_main.c:1198-1202`):
                // probe `[pos.y - 500, pos.y + 1500]` mm.
                collision
                    .sample_floor_surface(pos.x, pos.z, pos.y, 500.0, 1500.0)
                    .map_or(player_pos.y, |s| s.height_y)
            },
            player_pos,
            player_yaw,
            footstep_now && step_idx == 0,
            blood_cfg,
        );
    }
    state
        .blood_system
        .build_render_items(blood_cfg, &mut state.blood_item_scratch);
    state.blood_quad_scratch.clear();
    for item in &state.blood_item_scratch {
        state
            .blood_quad_scratch
            .push(sh2_renderer::effects::GpuBloodQuad::from_render_item(item));
    }
    state.render_ctx.update_blood_quads(
        &state.blood_quad_scratch,
        !blood_cfg.non_subtractive_fallback,
    );

    // Step & upload Stage 4 Forest / Cemetery pond water (`HH_Class_Water_90` `0x00297ce0`, `SH2-199`).
    let in_drama_demo = state
        .drama_demo_session
        .as_ref()
        .is_some_and(|s| s.player.locks_gameplay_input());
    let forest_water_visible = sh2_core::effects::ForestPondWaterSim::is_visible(
        ps2_room_id,
        [player_pos.x, player_pos.z],
        in_drama_demo,
        false,
    );
    let forest_water_steps = curr_sim_tick
        .saturating_sub(state.last_forest_water_tick)
        .min(6) as u32;
    state.last_forest_water_tick = curr_sim_tick;
    if forest_water_visible {
        for _ in 0..forest_water_steps {
            state.forest_water_sim.step(1.0 / 60.0);
        }
        let spotlight_rgb = sh2_core::lighting::lookup_draw_env("CA", 13)
            .map_or(sh2_core::effects::FOREST_WATER_DEFAULT_SPOTLIGHT_RGB, |e| {
                e.flashlight_color
            });
        let video_cfg = &state.menu_ctrl.options_menu.original_config.video;
        let water_quality = video_cfg.water_quality;
        let enable_reflections = video_cfg.enable_water_reflections;
        let timer_ms = (state.fog_uniforms.time as f64 * 1000.0) as i64;
        let profile =
            sh2_core::effects::water_room_profile(sh2_core::effects::ROOM_FOREST_CEMETERY, 0);
        let (dudv_scale, dudv_spec_scale, spec_mult, spec_uv_mult, shore_mm) = match profile {
            Some(p) => (
                p.dudv_scale,
                p.dudv_spec_scale,
                p.spec_mult,
                p.spec_uv_mult,
                p.shoreline_depth_mm,
            ),
            None => (
                0.005,
                0.04,
                0.1,
                0.85,
                sh2_core::effects::WATER_SHORELINE_DEPTH_EXTERIOR_MM,
            ),
        };
        let base_uv_off = sh2_core::effects::water_base_uv_offset(
            sh2_core::effects::ROOM_FOREST_CEMETERY,
            0,
            timer_ms,
            [0.0, 0.0],
        );
        let uniforms = sh2_renderer::water::ForestWaterUniforms {
            light_rgba: [
                spotlight_rgb[0] * sh2_core::effects::FOREST_WATER_LIGHT_BASE_RGB[0],
                spotlight_rgb[1] * sh2_core::effects::FOREST_WATER_LIGHT_BASE_RGB[1],
                spotlight_rgb[2] * sh2_core::effects::FOREST_WATER_LIGHT_BASE_RGB[2],
                sh2_core::effects::FOREST_WATER_LIGHT_ALPHA,
            ],
            fog_color: [
                effective_fog.fog_color[0],
                effective_fog.fog_color[1],
                effective_fog.fog_color[2],
                if effective_fog.density > 0.0 {
                    effective_fog.fog_color[3]
                } else {
                    0.0
                },
            ],
            params: [
                effective_fog.fog_near,
                effective_fog.fog_far,
                if enable_reflections { 1.0 } else { 0.0 },
                0.75,
            ],
            enhance_params: [
                water_quality.shader_mode(),
                sh2_core::effects::water_dudv_uv_addition(timer_ms),
                dudv_scale,
                dudv_spec_scale,
            ],
            caustics_and_shore: [spec_mult, spec_uv_mult, shore_mm, 0.0],
            base_uv_offset: [
                base_uv_off[0],
                base_uv_off[1],
                sh2_core::effects::WATER_WORLD_SCALE,
                0.0,
            ],
            ..sh2_renderer::water::ForestWaterUniforms::default()
        };
        state.render_ctx.update_forest_water(
            uniforms,
            state.forest_water_sim.heights_mm(),
            enable_reflections,
        );
    } else {
        state.render_ctx.disable_forest_water();
    }

    // Step & upload Stage 38 Toluca Lake (`HH_Class_Water_80`) and all 13 indoor flooded rooms
    // (`HH_Class_Water_01, 03..09, 10..15`, `SH2-394`).
    let water_room_id = super::water::resolve_water_room_id(state, ps2_room_id, player_pos);
    super::water::update_toluca_lake_water(
        state,
        curr_sim_tick,
        water_room_id,
        player_pos,
        in_drama_demo,
        effective_fog,
    );
    super::water::update_indoor_room_water(state, water_room_id, player_pos, fog_dt, effective_fog);
    super::water::update_lighthouse_beacon(state, water_room_id, player_pos, view_mat);

    let camera_far_clip_mm =
        crate::rooms::combat_arena::camera_wiring::resolve_active_camera_far_clip_mm(state);
    super::super::weather_fx::update_weather_and_lens_flare(
        state,
        alpha,
        fog_dt,
        cam_eye,
        view_mat,
        effective_fog.fog_near,
        effective_fog.fog_far.max(1000.0),
        camera_far_clip_mm,
        [
            effective_fog.fog_color[0],
            effective_fog.fog_color[1],
            effective_fog.fog_color[2],
        ],
        in_drama_demo,
    );
}

/// Uploads per-frame post-processing uniforms (DoF, `enSetBlur` boss motion blur, `Swap_GlowSoft`
/// Room 312 bloom, `POST_FLAG_FILTER_RETAIN`, film grain, brightness, and tonemapping) to GPU
/// (`SH2-105`, `SH2-136`, `SH2-398`).
pub(crate) fn update_post_process_uniforms(
    state: &mut AppState,
    grain_intensity: f32,
    dt_sec: f32,
    is_viewer: bool,
    is_grapple_room: bool,
) {
    let det_fog_time = state.fog_uniforms.time;
    let video = &state.menu_ctrl.options_menu.original_config.video;
    let dof_enabled = video.depth_of_field;
    let active_cutscene_stage = state
        .drama_demo_session
        .as_ref()
        .filter(|s| s.player.locks_gameplay_input())
        .map(|s| s.player.info.stage_name);
    let current_room = super::resolve_active_atmosphere_room_code(
        state.sim_core.scenario.current_room.as_str(),
        active_cutscene_stage,
    );
    let (dof_tap_offset_px, dof_strength, dof_focus_params, motion_blur_strength) =
        if is_viewer || is_grapple_room {
            ([1.0 / 3.0, 2.0 / 3.0], 0.0, [0.0; 4], 0.0)
        } else if let Some(session) = state
            .drama_demo_session
            .as_ref()
            .filter(|s| s.player.locks_gameplay_input())
        {
            let fx = &session.player.special_fx;
            if dof_enabled {
                (
                    fx.dof_tap_offset_px,
                    fx.dof_strength,
                    [
                        fx.dof_focus_dist_mm,
                        fx.dof_near_strength,
                        fx.dof_far_strength,
                        fx.dof_step_ps2_px,
                    ],
                    fx.motion_blur_strength,
                )
            } else {
                (
                    [1.0 / 3.0, 2.0 / 3.0],
                    0.0,
                    [0.0; 4],
                    fx.motion_blur_strength,
                )
            }
        } else {
            // Gameplay `enSetBlur()` (`SLUS_202.28` `0x00146c30` -> `sh2gfw_Set_FilterBlur(0x60)`
            // `0x0017ae50`) for boss deaths (`en_pap`, `en_ike`, `en_edb`, `en_bos`).
            let gameplay_blur = if state.combat_arena.ai.is_boss_death_blur_active() {
                sh2_renderer::post::ps2_filter_blur_alpha_for_dt(
                    sh2_renderer::post::PS2_FILTER_BLUR_EN_ALPHA_U8,
                    dt_sec,
                )
            } else {
                0.0
            };
            ([1.0 / 3.0, 2.0 / 3.0], 0.0, [0.0; 4], gameplay_blur)
        };

    // Stage `Exec_PostDraw_OVfunc` 2D glow filters (`SH2-393`, `SH2-398`):
    // - Hotel Room 312 (`rr91`, `sh2pc.exe` `0x00578f80`): `sh2gfw_Swap_GlowSoft` (`0x00178d60`).
    // - Angela's burning staircase (`ru21`, `demo_id == 0x53`, `sh2pc.exe` `0x005755c0` ->
    //   `0x004782e0(64, 64)` -> `FUN_00478cd0`): thresholded additive glow (`aref = 128`, `alpha = 64`).
    let active_post_filter = if is_viewer || is_grapple_room {
        sh2_core::lighting::stage_draw_hooks::StagePostDrawFilter::None
    } else if current_room.eq_ignore_ascii_case("rr91") {
        sh2_core::lighting::stage_draw_hooks::StagePostDrawFilter::Rr91GlowSoft
    } else {
        state.last_stage_predraw.post_filter
    };
    let (glow_threshold, glow_strength, glow_step_px) = match active_post_filter {
        sh2_core::lighting::stage_draw_hooks::StagePostDrawFilter::Rr91GlowSoft => {
            let p = sh2_renderer::post::RR91_GLOW_SOFT_PARAMS;
            (
                f32::from(p.aref) / 255.0,
                f32::from(p.blend_alpha) / 128.0,
                p.step_param as f32 * 0.25,
            )
        }
        sh2_core::lighting::stage_draw_hooks::StagePostDrawFilter::Ru21FireGlow {
            aref,
            blend_alpha,
        } => (f32::from(aref) / 255.0, f32::from(blend_alpha) / 128.0, 1.0),
        sh2_core::lighting::stage_draw_hooks::StagePostDrawFilter::None => (0.0, 0.0, 0.0),
    };

    let in_hdr_wizard =
        state.menu_ctrl.options_menu.sub_screen == sh2_ui::OptionsSubScreen::HdrCalibrationWizard;
    let active_cfg = if in_hdr_wizard {
        &state.menu_ctrl.options_menu.draft_config
    } else {
        &state.menu_ctrl.options_menu.original_config
    };
    let brightness_level = active_cfg.game.brightness_level;
    let hdr_peak_nits = active_cfg.video.hdr_peak_nits;
    let hdr_paper_white_nits = active_cfg.video.hdr_paper_white_nits;
    let mut post_flags = sh2_renderer::post::POST_FLAG_PS2_LCG_NOISE;
    if video.aces_tonemapping {
        post_flags |= sh2_renderer::post::POST_FLAG_ACES_TONEMAP;
    }
    // PS2 `sh2gfw_Set_PauseRetain` (`0x0017ae90`, `pause.c:108,213`) -> `sh2gfw_Filter_Retain`
    // (`0x00179b10`): freezes the displayed framebuffer while the in-game Pause menu is open
    // (disabled while Options/HDR Wizard/Photo Mode/Dev Console is open so live previews update).
    #[cfg(feature = "dev-tools")]
    let pause_retain_blocked_by_dev =
        state.photo_mode.active || state.bug_reporter.is_open || state.dev_console.is_open;
    #[cfg(not(feature = "dev-tools"))]
    let pause_retain_blocked_by_dev = false;
    if !is_viewer
        && !is_grapple_room
        && !pause_retain_blocked_by_dev
        && state.menu_ctrl.pause_menu.is_open
        && state.menu_ctrl.pause_menu.sub_phase != sh2_ui::pause::PauseSubPhase::InOptionsMenu
    {
        post_flags |= sh2_renderer::post::POST_FLAG_FILTER_RETAIN;
    }
    match video.film_grain_style {
        sh2_core::config::FilmGrainStyle::Ps2Classic448p => {}
        sh2_core::config::FilmGrainStyle::Sh2EeVirtualScaled => {
            post_flags |= sh2_renderer::post::POST_FLAG_SH2EE_NOISE
                | sh2_renderer::post::POST_FLAG_VIRTUAL_PS2_GRAIN;
        }
        sh2_core::config::FilmGrainStyle::Sh2EeNative128px => {
            post_flags |= sh2_renderer::post::POST_FLAG_SH2EE_NOISE;
        }
    }

    // Live toggle for subtle grime Contact GTAO (`native-upgrade`, `SH2-102`).
    state
        .render_ctx
        .set_contact_gtao_enabled(video.contact_gtao);
    // Live toggle for Clustered Forward+ multi-light grid & 4096x4096 shadow atlas (`SH2-11`).
    state
        .render_ctx
        .set_clustered_lighting_enabled(video.clustered_lighting);
    // Live toggle for Pre-Grain SMAA 1x (`SH2-86`) or Hardware 4x/8x MSAA + A2C (`SH2-433`, `SH2-486`).
    let (smaa_quality, msaa_samples) =
        resolve_effective_aa(video.anti_aliasing, state.render_ctx.is_msaa4x_supported());
    state.render_ctx.set_smaa_quality(smaa_quality);
    state.render_ctx.set_msaa_sample_count(msaa_samples);
    // Live HDR calibration update (`SH2-97`) whenever an `Rgba16Float` scRGB swapchain is active.
    if state.render_ctx.is_hdr_output_enabled() {
        state
            .render_ctx
            .update_hdr_output(&sh2_renderer::post::HdrOutputUniforms::with_contrast(
                hdr_peak_nits as f32,
                hdr_paper_white_nits as f32,
                active_cfg.video.hdr_contrast,
            ));
    }

    #[cfg(feature = "dev-tools")]
    let (mut effective_grain, vignette_strength) = if state.photo_mode.active {
        let base_pct = (grain_intensity * 100.0).round().clamp(0.0, 100.0) as u32;
        (
            state
                .photo_mode
                .overrides
                .effective_grain_intensity(base_pct),
            state.photo_mode.overrides.vignette_strength,
        )
    } else {
        (grain_intensity, 0.0)
    };
    #[cfg(not(feature = "dev-tools"))]
    let (effective_grain, vignette_strength) = (grain_intensity, 0.0);

    #[cfg(feature = "dev-tools")]
    let mut effective_exposure = sh2_renderer::post::ps2_brightness_scale(brightness_level);
    #[cfg(not(feature = "dev-tools"))]
    let effective_exposure = sh2_renderer::post::ps2_brightness_scale(brightness_level);
    #[cfg(feature = "dev-tools")]
    if state.rosetta_tuner.is_effective(state.dev_console.enabled) {
        if let Some(scale) = state.rosetta_tuner.gamma.effective_exposure_scale() {
            effective_exposure *= scale;
        }
        effective_grain = state
            .rosetta_tuner
            .noise
            .effective_grain_intensity(effective_grain);
    }

    state
        .render_ctx
        .update_post(&sh2_renderer::post::PostUniforms {
            time: det_fog_time,
            grain_intensity: effective_grain,
            exposure: effective_exposure,
            frame_count: state.frame_counter,
            dof_tap_offset_px,
            dof_strength,
            motion_blur_strength,
            flags: post_flags,
            glow_threshold,
            glow_strength,
            glow_step_px,
            dof_focus_params,
            photo_params: [vignette_strength, 0.0, 0.0, 0.0],
            ..sh2_renderer::post::PostUniforms::default()
        });
}

/// Resolves effective `(SmaaQuality, msaa_sample_count)` from `AntiAliasingMode` and GPU
/// adapter 4x MSAA support (`SH2-433`, `SH2-486`).
///
/// Strict `AntiAliasingMode::Off` (`Ps2Authentic` / `Sh2ee`) always returns `(Off, 1)`.
/// When `Msaa4x` or `Msaa8x` is selected on an adapter without 4x MSAA support, cleanly falls
/// back to `(SmaaQuality::High, 1)` rather than silently disabling anti-aliasing.
#[must_use]
pub(crate) const fn resolve_effective_aa(
    mode: sh2_core::config::AntiAliasingMode,
    msaa4x_supported: bool,
) -> (sh2_renderer::post::SmaaQuality, u32) {
    match mode {
        sh2_core::config::AntiAliasingMode::Off => (sh2_renderer::post::SmaaQuality::Off, 1),
        sh2_core::config::AntiAliasingMode::SmaaLow => (sh2_renderer::post::SmaaQuality::Low, 1),
        sh2_core::config::AntiAliasingMode::SmaaHigh => (sh2_renderer::post::SmaaQuality::High, 1),
        sh2_core::config::AntiAliasingMode::SmaaUltra => {
            (sh2_renderer::post::SmaaQuality::Ultra, 1)
        }
        sh2_core::config::AntiAliasingMode::Msaa4x => {
            if msaa4x_supported {
                (sh2_renderer::post::SmaaQuality::Off, 4)
            } else {
                (sh2_renderer::post::SmaaQuality::High, 1)
            }
        }
        sh2_core::config::AntiAliasingMode::Msaa8x => {
            if msaa4x_supported {
                (sh2_renderer::post::SmaaQuality::Off, 8)
            } else {
                (sh2_renderer::post::SmaaQuality::High, 1)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::resolve_effective_aa;
    use sh2_core::config::AntiAliasingMode;
    use sh2_renderer::post::SmaaQuality;

    #[test]
    fn sh2_486_msaa_falls_back_to_smaa_high_when_unsupported() {
        assert_eq!(
            resolve_effective_aa(AntiAliasingMode::Off, false),
            (SmaaQuality::Off, 1)
        );
        assert_eq!(
            resolve_effective_aa(AntiAliasingMode::Off, true),
            (SmaaQuality::Off, 1)
        );
        assert_eq!(
            resolve_effective_aa(AntiAliasingMode::Msaa4x, true),
            (SmaaQuality::Off, 4)
        );
        assert_eq!(
            resolve_effective_aa(AntiAliasingMode::Msaa4x, false),
            (SmaaQuality::High, 1)
        );
        assert_eq!(
            resolve_effective_aa(AntiAliasingMode::Msaa8x, true),
            (SmaaQuality::Off, 8)
        );
        assert_eq!(
            resolve_effective_aa(AntiAliasingMode::Msaa8x, false),
            (SmaaQuality::High, 1)
        );
        assert_eq!(
            resolve_effective_aa(AntiAliasingMode::SmaaHigh, false),
            (SmaaQuality::High, 1)
        );
    }
}
