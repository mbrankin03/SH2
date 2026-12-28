//! Per-frame Toluca Lake (`HH_Class_Water_80`) and indoor flooded room (`HH_Class_Water_01, 03..09, 10..15`)
//! water simulation, retail `.tbn2` texture upload, and GPU uniform updates (`SH2-394`).

use crate::state::AppState;
use sh2_core::effects::{
    hotel_water_override, indoor_water_spec_for_room, water_base_uv_offset, water_dudv_uv_addition,
    water_room_profile, TolucaLakeWaterSim, FOREST_WATER_DEFAULT_SPOTLIGHT_RGB,
    LAKE_WATER_AMBIENT_RGBA, LAKE_WATER_GRID_SPACING_MM, LAKE_WATER_LIGHT_ALPHA,
    LAKE_WATER_LIGHT_BASE_RGB, LAKE_WATER_LIGHT_DIR, ROOM_APT_W_STAIRCASE_N, ROOM_TOWN_LAKE,
    WATER_SHORELINE_DEPTH_EXTERIOR_MM, WATER_WORLD_SCALE,
};
use sh2_renderer::fog::FogUniforms;

/// Resolves the canonical PS2 `RoomNameJms()` room ID for water dispatch (`SLUS_202.28` `0x001af0a0`),
/// preferring `room_name_for_stage_pos` whenever a live campaign stage is loaded and falling back
/// to `fallback_ps2_room_id` for standalone test rooms.
pub(super) fn resolve_water_room_id(
    state: &AppState,
    fallback_ps2_room_id: u32,
    player_pos: glam::Vec3,
) -> u32 {
    let stage_id = state.sim_core.scenario.current_stage;
    if stage_id != 0 {
        let rn =
            sh2_core::campaign::room_name::room_name_for_stage_pos(stage_id, player_pos.to_array())
                as u32;
        if rn != 0 {
            return rn;
        }
    }
    fallback_ps2_room_id
}

/// Steps and uploads Stage 38 Toluca Lake water (`HH_Class_Water_80` `0x00296b90` / `sh2pc.exe`
/// `FUN_004d56a0`, Room `0x0E`).
pub(super) fn update_toluca_lake_water(
    state: &mut AppState,
    curr_sim_tick: u64,
    water_room_id: u32,
    player_pos: glam::Vec3,
    in_drama_demo: bool,
    effective_fog: &FogUniforms,
) {
    let video_cfg = &state.menu_ctrl.options_menu.original_config.video;
    let water_quality = video_cfg.water_quality;
    let enable_reflections = video_cfg.enable_water_reflections;
    let visible = TolucaLakeWaterSim::is_visible(
        water_room_id,
        player_pos.z,
        water_quality.uses_dudv_refraction(),
    );
    let steps = curr_sim_tick
        .saturating_sub(state.last_toluca_water_tick)
        .min(6) as u32;
    state.last_toluca_water_tick = curr_sim_tick;

    if !visible {
        state.render_ctx.disable_toluca_water();
        return;
    }

    for _ in 0..steps {
        state
            .toluca_water_sim
            .step(1.0 / 60.0, [player_pos.x, player_pos.z], in_drama_demo);
    }
    let origin = state.toluca_water_sim.grid_origin_mm(in_drama_demo);
    let spotlight_rgb = sh2_core::lighting::lookup_draw_env("CD", 0)
        .map_or(FOREST_WATER_DEFAULT_SPOTLIGHT_RGB, |e| e.flashlight_color);
    let timer_ms = (state.fog_uniforms.time as f64 * 1000.0) as i64;
    let profile = water_room_profile(ROOM_TOWN_LAKE, 0);
    let (dudv_scale, dudv_spec_scale, spec_mult, spec_uv_mult, shore_mm) = match profile {
        Some(p) => (
            p.dudv_scale,
            p.dudv_spec_scale,
            p.spec_mult,
            p.spec_uv_mult,
            p.shoreline_depth_mm,
        ),
        None => (0.005, 0.04, 0.07, 1.0, WATER_SHORELINE_DEPTH_EXTERIOR_MM),
    };
    let base_uv_off = water_base_uv_offset(ROOM_TOWN_LAKE, 0, timer_ms, [origin[0], origin[2]]);

    let uniforms = sh2_renderer::water::ForestWaterUniforms {
        origin_spacing: [origin[0], origin[1], origin[2], LAKE_WATER_GRID_SPACING_MM],
        light_dir: [
            LAKE_WATER_LIGHT_DIR[0],
            LAKE_WATER_LIGHT_DIR[1],
            LAKE_WATER_LIGHT_DIR[2],
            0.0,
        ],
        light_rgba: [
            spotlight_rgb[0] * LAKE_WATER_LIGHT_BASE_RGB[0],
            spotlight_rgb[1] * LAKE_WATER_LIGHT_BASE_RGB[1],
            spotlight_rgb[2] * LAKE_WATER_LIGHT_BASE_RGB[2],
            LAKE_WATER_LIGHT_ALPHA,
        ],
        ambient_rgba: LAKE_WATER_AMBIENT_RGBA,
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
            water_dudv_uv_addition(timer_ms),
            dudv_scale,
            dudv_spec_scale,
        ],
        caustics_and_shore: [spec_mult, spec_uv_mult, shore_mm, 0.0],
        base_uv_offset: [base_uv_off[0], base_uv_off[1], WATER_WORLD_SCALE, 0.0],
        ..sh2_renderer::water::ForestWaterUniforms::default()
    };

    state.render_ctx.update_toluca_water(
        uniforms,
        state.toluca_water_sim.heights_mm(),
        enable_reflections,
    );
}

/// Uploads the active indoor water room's `_Area_Info_List` mesh, retail `.tbn2` texture, and
/// per-frame uniforms (`HH_Class_Water_01, 03..09, 10..15, 30`, `SH2-394`, `SH2-386`).
pub(super) fn update_indoor_room_water(
    state: &mut AppState,
    water_room_id: u32,
    player_pos: glam::Vec3,
    dt_secs: f32,
    effective_fog: &FogUniforms,
) {
    let Some(spec) = indoor_water_spec_for_room(water_room_id) else {
        state.active_indoor_water_key = None;
        state.render_ctx.disable_indoor_water();
        return;
    };
    if !spec.is_visible_for_player_y(player_pos.y) {
        state.render_ctx.disable_indoor_water();
        return;
    }

    // Blue Creek Stairwell (`ap88`, `HH_Class_Water_30`, `SLUS_202.28` `0x00267940:534-549`,
    // `sh2pc.exe` `0x004e317f..0x004e31d3`): while `flag(148)` (`0x100000`) is clear, render the
    // flooded stairwell surface; once `flag(147)` (`0x80000`) is set, lower Y by `150.0` mm/s up
    // to `1700.0` mm and then raise `flag(148)` to unlock stairwell descent.
    // Note: in `sh2pc.exe` `0x005964fc..0x005965c6`, `0x2716` ramps at `t * 0.45454544` (`0x0073f4cc`)
    // before `flag(148)` and fades at `1.0 - t * 0.29411763` (`0x0073f4c8`) after, while `0x3e95`
    // fades across `4.5s` (`0x0071158c`) / `0.6666667` (`0x00633460`) before setting `flag(526)`
    // (`0x005965bc`). Setting `flag(526)` on drain completion simplifies that `0x3e95` tail check.
    let mut surface_y_offset_mm = 0.0_f32;
    if spec.room_id == ROOM_APT_W_STAIRCASE_N {
        let already_drained = state.sim_core.scenario.has_flag(148);
        if already_drained {
            state.ap88_water_drain.step(0.0, false, true);
            state.render_ctx.disable_indoor_water();
            return;
        }
        let draining = state.sim_core.scenario.has_flag(147);
        let (y_off, finished_now) = state
            .ap88_water_drain
            .step(dt_secs, draining, already_drained);
        if finished_now {
            state.sim_core.scenario.set_flag(148);
            state.sim_core.scenario.set_flag(526);
            if let Some(ref mut bank) = state.audio_bank {
                bank.stop_looping_se_id(0x2716);
                bank.stop_spatial_se(0x2716);
            }
            let mut stop_actions = Vec::new();
            state.se_pool.stop(0x2716, &mut stop_actions);
            crate::audio_dispatch::dispatch_se_pool_actions(state, &stop_actions);
            state.render_ctx.disable_indoor_water();
            return;
        }
        surface_y_offset_mm = y_off;
    }

    let video_cfg = &state.menu_ctrl.options_menu.original_config.video;
    let water_quality = video_cfg.water_quality;
    let water_enhanced = water_quality.uses_dudv_refraction();
    let key = (spec.room_id, water_enhanced);
    if state.active_indoor_water_key != Some(key) {
        let z_uv_stretch = if water_quality.uses_hotel_water_fixes() {
            hotel_water_override(spec.room_id, water_enhanced).map_or(1.0, |ov| ov.z_uv_stretch)
        } else {
            1.0
        };
        state
            .render_ctx
            .set_indoor_water_room_mesh(spec, z_uv_stretch);

        let resolver = sh2_assets::AssetPathResolver::resolve();
        let tex_loader = sh2_assets::formats::TextureLoader::new(
            &resolver.data_dir,
            resolver.sh2e_dir.as_deref(),
        );
        let prefer_sh2ee = state
            .menu_ctrl
            .options_menu
            .original_config
            .game
            .enable_sh2ee_world_fixes;
        let apply_4k = matches!(
            video_cfg.texture_quality,
            sh2_core::config::WorldTextureQuality::Ai4kMaster
                | sh2_core::config::WorldTextureQuality::Ai4kNeuralPbr
        );
        let fallback_etc = spec.texture_rel_path.replacen("pic/", "etc/", 1);
        let decoded = tex_loader
            .load_texture_for_quality(spec.texture_rel_path, prefer_sh2ee, apply_4k)
            .or_else(|_| tex_loader.load_texture_for_quality(&fallback_etc, prefer_sh2ee, apply_4k))
            .ok();
        if let Some(tex) = decoded {
            state.render_ctx.upload_indoor_water_base_texture(
                tex.width as u32,
                tex.height as u32,
                &tex.rgba,
            );
        }
        state.active_indoor_water_key = Some(key);
    }

    let draw_env = sh2_core::lighting::lookup_draw_env_by_room_code(
        &state.sim_core.scenario.current_room,
        false,
    );
    let spotlight_rgb = draw_env.map_or(FOREST_WATER_DEFAULT_SPOTLIGHT_RGB, |e| e.flashlight_color);
    let ambient_rgb = draw_env.map_or([0.25, 0.25, 0.25], |e| e.ambient);

    let spot = state.dust_spotlight;
    let timer_ms = (state.fog_uniforms.time as f64 * 1000.0) as i64;
    let mut uniforms = sh2_renderer::water::IndoorWaterUniforms::for_room(
        spec,
        water_quality,
        timer_ms,
        spot.enabled,
        spotlight_rgb,
        ambient_rgb,
    );
    uniforms.spot_pos_and_cos = [
        spot.position_mm.x,
        spot.position_mm.y,
        spot.position_mm.z,
        spot.outer_cos,
    ];
    uniforms.spot_dir_and_range = [
        spot.direction.x,
        spot.direction.y,
        spot.direction.z,
        spot.range_mm,
    ];
    uniforms.fog_color = [
        effective_fog.fog_color[0],
        effective_fog.fog_color[1],
        effective_fog.fog_color[2],
        if effective_fog.density > 0.0 {
            effective_fog.fog_color[3]
        } else {
            0.0
        },
    ];
    uniforms.fog_and_uv[0] = effective_fog.fog_near;
    uniforms.fog_and_uv[1] = effective_fog.fog_far;
    uniforms.surface_offset_mm[1] = surface_y_offset_mm;

    state.render_ctx.update_indoor_water(uniforms);
}

/// Evaluates and uploads the Stage 38 Toluca Lake lighthouse beacon (`sh2pc.exe` Effect2 Class `56`
/// / `0x38`, `0x004dc160` + `0x004dbb60`, `flear.tbn2`, Room `0x0E`, `SH2-428`).
pub(super) fn update_lighthouse_beacon(
    state: &mut AppState,
    water_room_id: u32,
    player_pos: glam::Vec3,
    view_mat: glam::Mat4,
) {
    if water_room_id != ROOM_TOWN_LAKE {
        state.render_ctx.disable_lighthouse_beacon();
        return;
    }
    let Some(beacon) = sh2_core::effects::evaluate_lighthouse_beacon(player_pos.to_array()) else {
        state.render_ctx.disable_lighthouse_beacon();
        return;
    };
    let view_proj = state.render_ctx.last_camera_view_proj();
    let row2 = view_mat.row(2);
    let cam_yaw_rad = (-row2.x).atan2(-row2.z);
    if let Some((top, bot, rgba)) =
        sh2_core::effects::project_lighthouse_beacon_quad_ndc(&beacon, view_proj, cam_yaw_rad)
    {
        state.render_ctx.update_lighthouse_beacon(top, bot, rgba);
    } else {
        state.render_ctx.disable_lighthouse_beacon();
    }
}
