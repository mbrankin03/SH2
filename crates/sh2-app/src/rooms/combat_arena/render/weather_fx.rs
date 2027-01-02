//! Thin per-frame GPU dispatch for PS2 rain particles (`Effect/ef_rain.c`), shattering glass
//! (`ef_broken_glass.c` + `hh_class_glass_piece_00.c`), and 4-layer flashlight lens flares
//! (`Lens/lens_flare.c` + `kari_lf_draw.c`) (`SH2-119`).

use crate::state::AppState;
use glam::{Mat4, Vec3};
use sh2_core::effects::compute_ps2_rain_alpha;
use sh2_core::lighting::{
    evaluate_ps2_lens_flare_4layer_into, is_lens_flare_center_visible, resolve_room_night_or_day,
    sh_lens_flare_make_effect_target_rate, sh_lens_flare_make_screen_angle, spotlight_color_ratio,
    Ps2DirectionalLensFlareInput, LENS_FLARE_ANGLE_MIN_RAD,
};
use sh2_renderer::effects::{
    append_gun_fx_quads, FxTextureSlot, GpuFxQuad, GpuRainSegment, RainUniforms,
    ShellCasingLighting, GUN_FX_TEXTURE_SLOT,
};

/// Retail Stage 22 Room `0x49` (`hp170`, Brookhaven Otherworld 1F Garden) rain particle count
/// (`sh2pc.exe` `EvInit` `0x0058bdd5` / `EvMain` `0x0058c066`: `FUN_004ee9a0(0x20, 0)` = `32`).
pub(crate) const STG22_GARDEN_RAIN_PARTICLE_COUNT: usize = 32;

/// Retail Stage 22 Room `0x49` (`hp170`) `EvMain` (`sh2pc.exe` `0x0058c077`, `0x0062fe1c` = `0.5f`)
/// interval in seconds between incremental `FUN_004ee9a0(1, 0)` rain particle spawns after
/// `flag(214)` is raised at `go_to_ura_b` frame `> 430.0`.
pub(crate) const STG22_GARDEN_RAIN_STEP_SECS: f32 = 0.5;

/// Steps retail Stage 22 Room `0x49` (`hp170`) rain particle spawning (`sh2pc.exe` `EvMain`
/// `0x0058c066..0x0058c0c1`: `FUN_004ee9a0(1, 0)` every `0.5s` up to `32` particles once
/// `flag(214)` is set).
#[allow(clippy::too_many_arguments)]
pub(crate) fn step_stg22_garden_rain_spawner(
    stage_id: u16,
    room_code: &str,
    flag_214: bool,
    cam_eye: Vec3,
    cam_yaw: f32,
    dt_secs: f32,
    ramp_secs: &mut f32,
    rain_system: &mut sh2_core::effects::RainDropSystem,
    rng: &mut sh2_core::effects::FxRng,
) {
    if stage_id != 22
        || !room_code.eq_ignore_ascii_case("hp170")
        || !flag_214
        || rain_system.drops.len() >= STG22_GARDEN_RAIN_PARTICLE_COUNT
    {
        return;
    }
    *ramp_secs += dt_secs.max(0.0);
    while rain_system.drops.len() < STG22_GARDEN_RAIN_PARTICLE_COUNT
        && *ramp_secs >= STG22_GARDEN_RAIN_STEP_SECS
    {
        *ramp_secs -= STG22_GARDEN_RAIN_STEP_SECS;
        rain_system.spawn_around_yaw(cam_eye, cam_yaw, 1, rng);
    }
}

/// Steps and uploads rain particles, shattering glass shards, and the 4-layer flashlight lens
/// flare for the current frame (`SH2-119`).
#[allow(clippy::too_many_arguments)]
pub(crate) fn update_weather_and_lens_flare(
    state: &mut AppState,
    alpha: f32,
    dt_secs: f32,
    cam_eye: Vec3,
    view_mat: Mat4,
    fog_near_mm: f32,
    far_clip_mm: f32,
    camera_far_clip_mm: f32,
    fog_color_rgb: [f32; 3],
    in_drama_demo: bool,
) {
    let player_pos = state.sim_core.scenario.player_position;
    let player_yaw = state.sim_core.scenario.player_yaw;
    let flashlight_on = state.sim_core.scenario.is_flashlight_active();
    let bg_spot_active = !in_drama_demo
        && sh2_core::lighting::is_bg_spot_active_for_room(
            state.sim_core.scenario.current_room.as_str(),
            state.sim_core.scenario.has_flashlight(),
        );
    let vw = state.render_ctx.config.width.max(1) as f32;
    let vh = state.render_ctx.config.height.max(1) as f32;
    let aspect = vw / vh;

    super::vfx_spawners::poll_runtime_vfx_spawners(state, dt_secs);

    update_rain(
        state,
        dt_secs,
        cam_eye,
        view_mat,
        player_pos,
        player_yaw,
        flashlight_on,
        far_clip_mm,
        fog_color_rgb[2],
        vw,
        vh,
    );
    update_broken_glass(
        state,
        alpha,
        dt_secs,
        cam_eye,
        view_mat,
        player_pos,
        fog_near_mm,
        far_clip_mm,
        fog_color_rgb,
    );
    update_flashlight_lens_flare(
        state,
        alpha,
        dt_secs,
        cam_eye,
        view_mat,
        aspect,
        camera_far_clip_mm,
        flashlight_on,
        bg_spot_active,
        in_drama_demo,
    );
}

#[allow(clippy::too_many_arguments)]
fn update_rain(
    state: &mut AppState,
    dt_secs: f32,
    cam_eye: Vec3,
    view_mat: Mat4,
    player_pos: Vec3,
    player_yaw: f32,
    flashlight_on: bool,
    far_clip_mm: f32,
    ambient_b: f32,
    vw: f32,
    vh: f32,
) {
    let cam_forward = Vec3::new(-view_mat.x_axis.z, 0.0, -view_mat.z_axis.z).normalize_or_zero();
    let cam_yaw = cam_forward.x.atan2(cam_forward.z);
    step_stg22_garden_rain_spawner(
        state.sim_core.scenario.current_stage,
        state.sim_core.scenario.current_room.as_str(),
        state.sim_core.scenario.has_flag(214),
        cam_eye,
        cam_yaw,
        dt_secs,
        &mut state.hp170_rain_ramp_secs,
        &mut state.rain_system,
        &mut state.fx_rng,
    );
    if state.rain_system.drops.is_empty() {
        state
            .render_ctx
            .update_rain_particles(&RainUniforms::default(), &[]);
        return;
    }

    let enable_enhanced_rain = state
        .menu_ctrl
        .options_menu
        .original_config
        .video
        .enable_enhanced_rain;
    // `clCollectCharaHeightNormal` (`SLUS_202.28` `0x00135090`, `cl_main.c:1198-1202`):
    // probe `[y - 500, y + 1500]` mm.
    let floor_y = state
        .sim_core
        .collision
        .sample_floor_surface(player_pos.x, player_pos.z, player_pos.y, 500.0, 1500.0)
        .map_or(player_pos.y, |s| s.height_y);

    state
        .rain_system
        .step_with_yaw(cam_eye, cam_yaw, floor_y, dt_secs, &mut state.fx_rng);
    state
        .rain_system
        .collect_segments_into(&mut state.rain_segment_scratch);

    // Per-drop alpha (`efRainDropDrawLINE` `0x0022cce0` lines 334-357):
    // spotlight ratio via `HH_ClassWrapper_SpotLight_ColorRatio_Calculator` (`0x00269840`)
    // when active, or per-drop depth weight + room ambient blue when inactive.
    let inv_far = 1.0 / far_clip_mm.max(1.0);
    let spot = state.dust_spotlight;
    state.gpu_rain_scratch.clear();
    for seg in &state.rain_segment_scratch {
        let drop_alpha = if flashlight_on && spot.enabled {
            let spot_ratio = spotlight_color_ratio(&spot, seg.start);
            compute_ps2_rain_alpha(true, spot_ratio, ambient_b, 0.0)
        } else {
            let dist = (seg.start - cam_eye).length();
            let depth_weight_64 = (1.0 - dist * inv_far).clamp(0.0, 1.0) * 64.0;
            compute_ps2_rain_alpha(false, 0.0, ambient_b, depth_weight_64)
        };
        state
            .gpu_rain_scratch
            .push(GpuRainSegment::from_segment(seg, drop_alpha));
    }

    let flash_dir = if spot.enabled && spot.direction.length_squared() > 1e-4 {
        spot.direction
    } else {
        Vec3::new(player_yaw.sin(), 0.0, player_yaw.cos())
    };
    let rain_uniforms = RainUniforms::new_with_viewport(
        player_pos,
        flash_dir,
        flashlight_on,
        enable_enhanced_rain,
        vw,
        vh,
    );
    state
        .render_ctx
        .update_rain_particles(&rain_uniforms, &state.gpu_rain_scratch);
}

#[allow(clippy::too_many_arguments)]
fn update_broken_glass(
    state: &mut AppState,
    alpha: f32,
    dt_secs: f32,
    cam_eye: Vec3,
    view_mat: Mat4,
    player_pos: Vec3,
    fog_near_mm: f32,
    fog_far_mm: f32,
    fog_color_rgb: [f32; 3],
) {
    state.glass_quad_scratch.clear();
    if !state.glass_system.is_empty() {
        // `clCollectCharaHeightNormal` (`SLUS_202.28` `0x00135090`, `cl_main.c:1198-1202`):
        // probe `[y - 500, y + 1500]` mm.
        let floor_y = state
            .sim_core
            .collision
            .sample_floor_surface(player_pos.x, player_pos.z, player_pos.y, 500.0, 1500.0)
            .map_or(player_pos.y, |s| s.height_y);
        state.glass_system.step(dt_secs, floor_y, &mut state.fx_rng);

        if !state.glass_system.is_empty() {
            let view_dir = (cam_eye - player_pos).normalize_or_zero();
            let light_dir = if state.dust_spotlight.enabled
                && state.dust_spotlight.direction.length_squared() > 1e-4
            {
                -state.dust_spotlight.direction.normalize()
            } else {
                Vec3::new(0.0, -1.0, 0.0)
            };
            for shard in &state.glass_system.shards {
                state
                    .glass_quad_scratch
                    .push(GpuFxQuad::from_glass_shard_lit(shard, light_dir, view_dir));
            }
            for wb in &state.glass_system.window_bursts {
                for p in &wb.particles {
                    state
                        .glass_quad_scratch
                        .push(GpuFxQuad::from_broken_glass_particle(p, wb.dir_angle));
                }
            }
        }
    }

    // Collect active `RoomInsect` (`en_insect.c`, `0x0f`) dual billboards (`enEfctDrawInsect`
    // `SLUS_202.28 0x0014f440`) for `fly1.tbn2` rendering (`SH2-102`).
    state.insect_quad_scratch.clear();
    for enemy in &state.combat_arena.ai.enemies {
        if enemy.is_dead() || enemy.is_sleeping {
            continue;
        }
        if let sh2_core::ai::ActiveEnemy::RoomInsect(ref ctrl) = enemy.controller {
            let pair = GpuFxQuad::from_room_insect_pair_interpolated(ctrl, alpha);
            state.insect_quad_scratch.extend_from_slice(&pair);
        }
    }
    super::vfx_spawners::append_ambient_fly_quads(
        &state.vfx.ambient_flies,
        &mut state.insect_quad_scratch,
    );

    // Collect active `Effect/ef_stage.c` GunFire (12-vane) & GunSmoke (3-layer) additive quads
    // into `GUN_FX_TEXTURE_SLOT` (`FxTextureSlot::Smoke`, `playable0.tbn2`, `SH2-268`).
    state.gun_fx_quad_scratch.clear();
    if !state.gun_fx_system.flashes.is_empty() || !state.gun_fx_system.smokes.is_empty() {
        let cam_right = Vec3::new(view_mat.x_axis.x, view_mat.y_axis.x, view_mat.z_axis.x)
            .normalize_or(Vec3::X);
        let cam_up = Vec3::new(view_mat.x_axis.y, view_mat.y_axis.y, view_mat.z_axis.y)
            .normalize_or(Vec3::NEG_Y);
        append_gun_fx_quads(
            &state.gun_fx_system,
            cam_right,
            cam_up,
            &mut state.gun_fx_quad_scratch,
        );
    }

    // `clCollectCharaHeightNormal` (`SLUS_202.28` `0x00135090`, `cl_main.c:1198-1202`):
    // probe `[y - 500, y + 1500]` mm.
    let floor_y = state
        .sim_core
        .collision
        .sample_floor_surface(player_pos.x, player_pos.z, player_pos.y, 500.0, 1500.0)
        .map_or(player_pos.y, |s| s.height_y);
    let stage_is_night = state.sim_core.scenario.has_flag(251);
    let (draw_env, is_night) = resolve_room_night_or_day(
        state.sim_core.scenario.current_stage,
        state.sim_core.scenario.current_room.as_str(),
        stage_is_night,
    );
    let (ambient_rgb, fog_max_gs, fog_min_gs) = if let Some(env) = draw_env {
        let (_, _, f_max, f_min) = env.effective_fog_bounds(is_night);
        (env.ambient, f_max, f_min)
    } else if is_night {
        ([0.15, 0.15, 0.15], 100.0, 255.0)
    } else {
        ([0.65, 0.65, 0.65], 20.0, 235.0)
    };
    let mut spotlight = state.dust_spotlight;
    spotlight.enabled = spotlight.enabled && state.sim_core.scenario.is_flashlight_active();
    let shell_lighting = ShellCasingLighting {
        ambient_rgb,
        is_night,
        spotlight,
        camera_pos: cam_eye,
        fog_near: fog_near_mm,
        fog_far: fog_far_mm,
        fog_max_gs,
        fog_min_gs,
        fog_color_rgb,
    };
    super::vfx::step_and_build_vfx_quads(
        &mut state.vfx,
        state.sim_core.scenario.current_room.as_str(),
        floor_y,
        dt_secs,
        &shell_lighting,
    );

    let mut additive_batches: Vec<(FxTextureSlot, &[GpuFxQuad])> = Vec::with_capacity(4);
    if !state.gun_fx_quad_scratch.is_empty() {
        additive_batches.push((GUN_FX_TEXTURE_SLOT, &state.gun_fx_quad_scratch));
    }
    let mut alpha_batches: Vec<(FxTextureSlot, &[GpuFxQuad])> = Vec::with_capacity(7);
    if !state.glass_quad_scratch.is_empty() {
        alpha_batches.push((FxTextureSlot::Glass, &state.glass_quad_scratch));
    }
    if !state.insect_quad_scratch.is_empty() {
        alpha_batches.push((FxTextureSlot::Insect, &state.insect_quad_scratch));
    }
    super::vfx::push_vfx_draw_batches(&state.vfx, &mut additive_batches, &mut alpha_batches);
    let ru73_pit_quad = sh2_core::fog::evaluate_ru73_black_pit_quad_y_mm(
        sh2_core::fog::room_id_from_stage_code(state.sim_core.scenario.current_room.as_str()),
        player_pos.y,
        cam_eye.y,
        state
            .sim_core
            .scenario
            .has_flag(sh2_core::fog::FLAG_RU73_BLACK_PIT_FORCE_ROOF),
        state
            .menu_ctrl
            .options_menu
            .original_config
            .game
            .enable_sh2ee_world_fixes,
    )
    .map(|y| [GpuFxQuad::ru73_black_pit_cover(y)]);
    let mut post_fog_alpha_batches: Vec<(FxTextureSlot, &[GpuFxQuad])> = Vec::with_capacity(1);
    if let Some(ref quad) = ru73_pit_quad {
        post_fog_alpha_batches.push((FxTextureSlot::SolidWhite, quad));
    }
    state.render_ctx.update_billboard_fx_batches_with_unfogged(
        &additive_batches,
        &alpha_batches,
        &post_fog_alpha_batches,
    );
}

#[allow(clippy::too_many_arguments)]
fn update_flashlight_lens_flare(
    state: &mut AppState,
    alpha: f32,
    dt_secs: f32,
    cam_eye: Vec3,
    view_mat: Mat4,
    aspect: f32,
    camera_far_clip_mm: f32,
    flashlight_on: bool,
    bg_spot_active: bool,
    in_drama_demo: bool,
) {
    let lens_flare_enabled = state
        .menu_ctrl
        .options_menu
        .original_config
        .video
        .lens_flare;
    // `shLensFlareCameraIsSmooth` (`0x00187070` line 42): `(_demo_status & 1) == 0`
    let camera_is_smooth = !in_drama_demo;
    let spot = state.dust_spotlight;
    if !lens_flare_enabled
        || !(flashlight_on || bg_spot_active)
        || !spot.enabled
        || !camera_is_smooth
    {
        let _ = state
            .render_ctx
            .step_lens_flare_smoother_dt(false, 0.0, camera_is_smooth, dt_secs);
        state.render_ctx.update_lens_flares(&[]);
        return;
    }

    let mut flash_pos = spot.position_mm;
    let flash_dir = spot.direction.normalize_or_zero();
    // Exact `SLUS_202.28` `shGetJamesLightInfo` (`0x00187850:269-277`, `Lens/lens_flare.c`):
    // when the active spotlight is a BG fake spotlight (`sh2gde_CheckSpot_JmsOrBG() == 0`,
    // e.g. `ap30` Room 205 mannequin dress flashlight before pickup), offset the flare bulb origin.
    if bg_spot_active && !flashlight_on {
        flash_pos.y += flash_dir.y * 50.0 - 3.0;
        flash_pos.z += flash_dir.z * 50.0 - 20.0;
    }
    let visible = is_lens_flare_center_visible(cam_eye, flash_pos, Some(&state.sim_core.collision));
    let pos_view = (view_mat * flash_pos.extend(1.0)).truncate();
    let dir_view = (view_mat * flash_dir.extend(0.0)).truncate();
    let (_roll_ang, view_ang) = sh_lens_flare_make_screen_angle(pos_view, dir_view);
    let target_rate = if view_ang >= LENS_FLARE_ANGLE_MIN_RAD {
        sh_lens_flare_make_effect_target_rate(1.0, pos_view.z.abs(), view_ang)
    } else {
        0.0
    };
    let rate = state.render_ctx.step_lens_flare_smoother_dt(
        visible && target_rate > 0.0,
        target_rate,
        camera_is_smooth,
        dt_secs,
    );
    if rate > 0.001 {
        // Use the exact Reverse-Z projection (`RenderContext::perspective_projection`) matching
        // `scene_depth` so `LensFlarePipeline::fs_main` compares identical NDC Z values (`SH2-420`).
        let fov_y = state.sim_core.active_fov_y(alpha);
        let near_clip =
            super::super::camera_wiring::resolve_active_camera_near_clip_mm(state, alpha);
        let (proj_mat, _) =
            state
                .render_ctx
                .perspective_projection(fov_y, near_clip, camera_far_clip_mm);
        let input = Ps2DirectionalLensFlareInput {
            light_pos_world: flash_pos,
            light_dir_world: flash_dir,
            color: Vec3::ONE,
            brightness_norm: 1.0,
        };
        evaluate_ps2_lens_flare_4layer_into(
            &input,
            view_mat,
            proj_mat,
            aspect,
            rate,
            &mut state.lens_flare_scratch,
        );
        // Project `flash_pos` and retail `sh2pc.exe` `FUN_00511520` (`0x00511520`) 6-vertex
        // visibility prism into Reverse-Z NDC so `LensFlarePipeline::fs_main` performs 1:1 GPU
        // Z-buffer occlusion without `x_jlight.mdl` (`0x0705`) self-occluding its own bulb (`SH2-446`).
        let view_proj = proj_mat * view_mat;
        let clip = view_proj * flash_pos.extend(1.0);
        let (center_uv, light_ndc_z) = if clip.w > 1e-5 {
            let ndc = clip.truncate() / clip.w;
            ([ndc.x * 0.5 + 0.5, 0.5 - ndc.y * 0.5], ndc.z)
        } else {
            ([-1.0, -1.0], -1.0)
        };
        let prism_uvz = sh2_renderer::effects::project_lens_flare_prism_uvz(flash_pos, view_proj);
        state.gpu_lens_flare_scratch.clear();
        for q in &state.lens_flare_scratch {
            state.gpu_lens_flare_scratch.push(
                sh2_renderer::effects::GpuLensFlareQuad::from(*q).with_prism_depth(
                    center_uv,
                    light_ndc_z,
                    prism_uvz,
                ),
            );
        }
        state
            .render_ctx
            .update_lens_flares(&state.gpu_lens_flare_scratch);
    } else {
        state.render_ctx.update_lens_flares(&[]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sh2_524_stg22_hp170_rain_spawner_ramps_to_32_drops_only_when_flag214_set() {
        let mut rain = sh2_core::effects::RainDropSystem::default();
        let mut rng = sh2_core::effects::FxRng::new(0x5348_0524);
        let mut ramp = 0.0_f32;
        let eye = Vec3::new(-68_146.0, -1_500.0, -299_992.0);

        // Before `flag(214)` or in another room (`hp37`), zero drops spawn.
        step_stg22_garden_rain_spawner(
            22, "hp170", false, eye, 0.0, 2.0, &mut ramp, &mut rain, &mut rng,
        );
        step_stg22_garden_rain_spawner(
            22, "hp37", true, eye, 0.0, 2.0, &mut ramp, &mut rain, &mut rng,
        );
        assert!(rain.drops.is_empty());

        // Once `flag(214)` is set in `hp170` (`0x49`), 1 drop spawns every 0.5s up to 32 drops.
        step_stg22_garden_rain_spawner(
            22, "hp170", true, eye, 0.0, 0.5, &mut ramp, &mut rain, &mut rng,
        );
        assert_eq!(rain.drops.len(), 1);
        step_stg22_garden_rain_spawner(
            22, "hp170", true, eye, 0.0, 20.0, &mut ramp, &mut rain, &mut rng,
        );
        assert_eq!(rain.drops.len(), STG22_GARDEN_RAIN_PARTICLE_COUNT);
    }
}
