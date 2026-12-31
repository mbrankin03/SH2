//! Look-coupled pocket/eye flashlight, `.dds` cutscene spotlight, `CharacterLightPool`,
//! and PS2 room darkness/shadow uniform synchronization (`SH2-93`, `SH2-136`).

mod character_pool;
mod cutscene_uniforms;
mod gameplay_uniforms;
mod shadow_volumes;
mod stage_hooks;

pub(crate) use shadow_volumes::RuntimeShadowPassState;

use crate::state::AppState;

use super::super::room_code::StackRoomCode;
use super::parse_ps2_stage_and_room;

/// Uploads the active look-coupled pocket/eye flashlight ray (or `.dds` cutscene spotlight override)
/// into `RenderContext` (`SH2-93`).
pub(crate) fn update_spotlight_uniforms(state: &mut AppState, alpha: f32) {
    #[cfg(feature = "dev-tools")]
    let (mut spot_pos, light_dir) =
        crate::photo_mode_hud::resolve_photo_flashlight_ray(state, alpha);
    #[cfg(not(feature = "dev-tools"))]
    let (mut spot_pos, light_dir) = state.sim_core.interpolated_flashlight_ray(alpha);
    // Exact `SLUS_202.28` `shGetJamesLightPosOriginal` (`0x0010f0c0`) / `shGetJamesLightPos_Calc_Chest`
    // (`0x0010f0f0`): anchor the gameplay flashlight & lens flare origin to James's live bone 3
    // left-breast pocket `(60.98, -78.37, 94.97)` mm whenever his full body is rendered (keep the
    // eye-blended origin only when First-Person `HideHeadOnly` mode is active, or when Photo Mode
    // overrides the flashlight). `light_dir` intentionally remains from `interpolated_flashlight_ray`
    // because `shGetJamesLightPos_Calc_Chest` (`0x0010f0f0` lines 4582-4630) blends raw bone-3 dir
    // with yaw-stabilized forward (`_DAT_003c7f78` `0.25..0.75`) and OTS/FPS aim overrides.
    #[cfg(feature = "dev-tools")]
    let photo_override = state.photo_mode.active;
    #[cfg(not(feature = "dev-tools"))]
    let photo_override = false;
    let is_fps_hide_head = state.sim_core.modern_camera.curr_frame.player_visibility
        == sh2_core::PlayerMeshVisibility::HideHeadOnly;
    if !photo_override && !is_fps_hide_head {
        if let (Some(b3_pos), Some(b3_rot)) = (
            state.combat_arena.player_bone_pose.chest_bone_pos,
            state.combat_arena.player_bone_pose.chest_bone_rot,
        ) {
            let (pocket_pos, _) =
                sh2_core::timing::FlashlightSweepState::compute_chest_bone_light_original(
                    b3_pos, &b3_rot,
                );
            spot_pos = pocket_pos;
        }
    }
    let lighting_profile = state
        .menu_ctrl
        .options_menu
        .original_config
        .video
        .lighting_profile;
    let active_demo_snapshot = state
        .drama_demo_session
        .as_ref()
        .filter(|s| s.player.locks_gameplay_input())
        .map(|s| {
            let demo_lights: Vec<sh2_assets::formats::demo::DemoLightState> =
                s.player.dds_lights().to_vec();
            let angela_z_mm = s
                .player
                .actors
                .iter()
                .find(|a| a.actor_name.contains("agl"))
                .map_or(0.0, |a| a.position.z);
            cutscene_uniforms::ActiveDemoLightSnapshot {
                stage_name: s.player.info.stage_name,
                ambient_tint: s.player.atmosphere.ambient_tint_rgba,
                cam_eye: s.player.camera.eye,
                actor_pos: s
                    .player
                    .player_handoff_transform()
                    .map(|(pos, _)| pos)
                    .unwrap_or(state.sim_core.scenario.player_position),
                flashlight_suppressed: s.player.closet_fix.flashlight_suppressed
                    || sh2_core::lighting::should_disable_cutscene_flashlight(
                        u32::from(s.player.info.demo_no),
                        lighting_profile,
                    ),
                demo_lights,
                demo_id: u32::from(s.player.info.demo_no),
                scene_frame: s.player.scene_frame,
                angela_z_mm,
                cached_james_chest_light: s.cached_james_chest_light,
            }
        });
    let ambient_tint = active_demo_snapshot
        .as_ref()
        .map(|s| s.ambient_tint)
        .unwrap_or([1.0, 1.0, 1.0, 1.0]);

    let video = &state.menu_ctrl.options_menu.original_config.video;
    let effective_room_owned = StackRoomCode::from_str_lossy(
        active_demo_snapshot
            .as_ref()
            .map(|s| s.stage_name)
            .unwrap_or(state.sim_core.scenario.current_room.as_str()),
    );
    let (stage_code, room_num) = parse_ps2_stage_and_room(&effective_room_owned);
    let stage_is_night = state.sim_core.scenario.has_flag(251);
    let (mut draw_env, is_dark_room) = sh2_core::lighting::resolve_room_draw_env_and_night_mode(
        stage_code,
        room_num,
        &effective_room_owned,
        stage_is_night,
        state.sim_core.scenario.scenario,
        video.lighting_profile,
    );
    let initial_packed_map_id = draw_env
        .as_ref()
        .and_then(sh2_core::lighting::packed_map_id_from_draw_env);
    let (pre_demo_id, pre_demo_frame, pre_cam_eye) = active_demo_snapshot
        .as_ref()
        .map(|s| (s.demo_id, s.scene_frame, s.cam_eye))
        .unwrap_or_else(|| (0, 0.0, state.sim_core.active_camera_eye(alpha)));
    let stage_predraw = stage_hooks::evaluate_runtime_stage_predraw(
        state,
        alpha,
        &effective_room_owned,
        initial_packed_map_id,
        is_dark_room,
        pre_demo_id,
        pre_demo_frame,
        pre_cam_eye,
    );
    if let Some(ref mut env) = draw_env {
        stage_predraw.apply_to_draw_env(env);
        if state.seamless_door.crossfade.is_active() {
            *env = state.seamless_door.blend_draw_env(env);
        }
        state.seamless_door.last_effective_draw_env = Some(*env);
    } else {
        state.seamless_door.last_effective_draw_env = None;
    }
    let video = &state.menu_ctrl.options_menu.original_config.video;
    let (outer_cos, packed_map_id, world_color_rgb) = if let Some(env) = draw_env {
        (
            sh2_renderer::light::spot_cone_cos_for_profile(
                env.flashlight_outer_rad.cos(),
                video.lighting_profile,
            )
            .1,
            sh2_core::lighting::packed_map_id_from_draw_env(&env),
            Some(
                stage_predraw
                    .clear_color_rgb_override
                    .unwrap_or_else(|| env.effective_fog_color_rgb(is_dark_room)),
            ),
        )
    } else {
        (
            sh2_renderer::light::spot_cone_cos_for_profile(
                std::f32::consts::FRAC_PI_4.cos(),
                video.lighting_profile,
            )
            .1,
            None,
            stage_predraw.clear_color_rgb_override,
        )
    };
    let enemy_reveal_scale = sh2_core::lighting::evaluate_enemy_reveal_lighting(
        active_demo_snapshot.as_ref().map(|s| s.demo_id),
        active_demo_snapshot.as_ref().map_or(0.0, |s| s.scene_frame),
        &effective_room_owned,
        state.jms_spot_man.spot_on,
        video.lighting_profile,
    );
    let base_amb_scale = sh2_core::lighting::resolve_base_ambient_scale(enemy_reveal_scale);

    let is_demo_active = active_demo_snapshot.is_some();
    let demo_meta = active_demo_snapshot
        .as_ref()
        .map(|s| (s.demo_id, s.scene_frame, s.angela_z_mm, s.cam_eye));
    let demo_lights_for_clustered: Option<Vec<sh2_assets::formats::demo::DemoLightState>> =
        active_demo_snapshot.as_ref().map(|s| s.demo_lights.clone());
    let mut spot_uniforms = if let Some(snapshot) = active_demo_snapshot {
        cutscene_uniforms::build_cutscene_spotlight_uniforms(
            state,
            snapshot,
            &effective_room_owned,
            draw_env.as_ref(),
            packed_map_id,
            world_color_rgb,
            is_dark_room,
            base_amb_scale,
            spot_pos,
            light_dir,
            outer_cos,
        )
    } else {
        gameplay_uniforms::build_gameplay_spotlight_uniforms(
            state,
            alpha,
            gameplay_uniforms::GameplaySpotlightContext {
                spot_pos,
                light_dir,
                ambient_tint,
                room_num,
                draw_env,
                outer_cos,
                packed_map_id,
                world_color_rgb,
                is_dark_room,
                base_amb_scale,
                stage_predraw,
            },
        )
    };

    let halogen_fullbright = lighting_profile != sh2_core::config::LightingProfile::Ps2Authentic
        && sh2_core::lighting::is_halogen_fullbright_room(&effective_room_owned);
    spot_uniforms.set_halogen_fullbright_mode3(halogen_fullbright);
    let decouple_baked_v5 = state
        .menu_ctrl
        .options_menu
        .original_config
        .video
        .decouple_baked_vertex_lighting
        && lighting_profile != sh2_core::config::LightingProfile::Ps2Authentic;
    spot_uniforms.set_decouple_baked_vertex_lighting(decouple_baked_v5);

    let (demo_id, demo_frame, angela_z_mm, cam_eye) =
        demo_meta.unwrap_or_else(|| (0, 0.0, 0.0, state.sim_core.active_camera_eye(alpha)));
    state.render_ctx.update_spotlight(&spot_uniforms);
    sync_shadows_dust_and_clustered(
        state,
        &spot_uniforms,
        draw_env.as_ref(),
        demo_lights_for_clustered.as_deref(),
        &effective_room_owned,
        is_demo_active,
        demo_id,
        demo_frame,
        angela_z_mm,
        cam_eye,
        is_dark_room,
        packed_map_id,
        world_color_rgb,
    );
}

#[allow(clippy::too_many_arguments)]
fn sync_shadows_dust_and_clustered(
    state: &mut AppState,
    spot_uniforms: &sh2_renderer::light::SpotlightUniforms,
    draw_env: Option<&sh2_core::lighting::DrawEnvData>,
    demo_lights_for_clustered: Option<&[sh2_assets::formats::demo::DemoLightState]>,
    effective_room_code: &str,
    is_demo_active: bool,
    demo_id: u32,
    demo_frame: f32,
    angela_z_mm: f32,
    cam_eye: glam::Vec3,
    is_dark_room: bool,
    packed_map_id: Option<u32>,
    world_color_rgb: Option<[u8; 3]>,
) {
    let video = &state.menu_ctrl.options_menu.original_config.video;
    let enable_sh2ee_world_fixes = state
        .menu_ctrl
        .options_menu
        .original_config
        .game
        .enable_sh2ee_world_fixes;
    let active_char_model_name = if state.active_maria {
        state
            .maria
            .as_ref()
            .map(|c| c.gpu_mesh.model_name.as_str())
            .unwrap_or("lxx_mar")
    } else {
        state
            .character
            .as_ref()
            .map(|c| c.gpu_mesh.model_name.as_str())
            .unwrap_or("hhh_jms")
    };
    let specular_scale = sh2_core::lighting::specular_intensity_scale(
        active_char_model_name,
        0,
        video.lighting_profile,
    );
    let chapter = match state.sim_core.scenario.scenario {
        sh2_core::scenario::ScenarioKind::LetterFromSilentHeaven => {
            sh2_core::lighting::ShadowChapter::MainScenario
        }
        sh2_core::scenario::ScenarioKind::BornFromAWish => {
            sh2_core::lighting::ShadowChapter::BornFromAWish
        }
    };
    let sh2ee_room_id =
        sh2_core::lighting::darkness_room_id_from_code(effective_room_code).unwrap_or(0);
    // Only cast directional PCSS spotlight shadows when an actual forward spotlight cone is active
    // (`outer_cos > 0` and non-zero intensity), not on wide omnidirectional indoor ambient fill lights.
    let has_active_spotlight_cone = spot_uniforms.color_outer[3] > 0.0
        && (spot_uniforms.color_outer[0]
            + spot_uniforms.color_outer[1]
            + spot_uniforms.color_outer[2])
            > 0.01;
    state.dust_spotlight = sh2_core::lighting::DustSpotlightParams {
        enabled: has_active_spotlight_cone,
        position_mm: glam::Vec3::new(
            spot_uniforms.position[0],
            spot_uniforms.position[1],
            spot_uniforms.position[2],
        ),
        direction: glam::Vec3::new(
            spot_uniforms.direction_inner[0],
            spot_uniforms.direction_inner[1],
            spot_uniforms.direction_inner[2],
        )
        .normalize_or(glam::Vec3::NEG_Z),
        outer_cos: spot_uniforms.color_outer[3],
        range_mm: spot_uniforms.fill_and_range[1],
    };
    let effective_shadow_mode =
        resolve_effective_shadow_mode(video.shadow_quality, has_active_spotlight_cone);
    let sh2ee_shadow_fixes_enabled = enable_sh2ee_world_fixes
        && video.lighting_profile != sh2_core::config::LightingProfile::Ps2Authentic;
    let is_bfw =
        state.sim_core.scenario.scenario == sh2_core::scenario::ScenarioKind::BornFromAWish;
    let opacity = sh2_core::lighting::resolve_room_shadow_opacity(
        draw_env,
        is_bfw,
        chapter,
        sh2ee_room_id,
        video.lighting_profile,
        effective_shadow_mode,
    );
    let is_james_chest_flashlight = !is_demo_active && state.jms_spot_man.spot_on;
    let bg_spot_active = sh2_core::lighting::is_bg_spot_active_for_room(
        effective_room_code,
        state.sim_core.scenario.has_flashlight(),
    );
    let flashlight_shadow_scale = resolve_flashlight_shadow_scale(
        is_demo_active,
        is_dark_room,
        bg_spot_active,
        &state.jms_spot_man,
    );
    let stencil_opacity = opacity * flashlight_shadow_scale;
    state
        .render_ctx
        .update_shadow_config(effective_shadow_mode, stencil_opacity, specular_scale);
    state.render_ctx.pcss_skip_player_mesh.store(
        is_james_chest_flashlight && has_active_spotlight_cone,
        std::sync::atomic::Ordering::Relaxed,
    );
    super::clustered_lights::sync_clustered_lights(
        state,
        spot_uniforms,
        draw_env,
        demo_lights_for_clustered,
        has_active_spotlight_cone,
        is_james_chest_flashlight,
        bg_spot_active,
        opacity,
    );

    // Sync SH2-136 / SH2-392 PS2/PC room clear color (`SLUS_202.28` `SetupDrawEnvData`
    // `0x00251370:357-399,429`, `sh2pc.exe` `FUN_0047b990:9146-9215,9239`), soft stencil shadow
    // blur (`0x001767e0`), dual GS composite mode (`0x00175f90`), and `Check_DrawOrder` (`0x001a08a0`).
    let _ = world_color_rgb;
    let is_bfw =
        state.sim_core.scenario.scenario == sh2_core::scenario::ScenarioKind::BornFromAWish;
    let is_fog_room = sh2_core::fog::is_fog_room_stage_code(effective_room_code);
    let base_clear_rgba = match (
        draw_env.map(|env| env.effective_clear_color_rgba(is_dark_room, is_bfw, is_fog_room)),
        state.last_stage_predraw.clear_color_rgb_override,
    ) {
        (Some([_, _, _, a]), Some([r, g, b])) => Some([r, g, b, a]),
        (None, Some([r, g, b])) => Some([r, g, b, if is_dark_room { 0x7c } else { 0x40 }]),
        (clear, None) => clear,
    };
    let effective_clear_rgba = sh2_core::fog::resolve_final_boss_clear_color_rgba(
        base_clear_rgba,
        packed_map_id,
        cam_eye.y,
        enable_sh2ee_world_fixes,
    );
    state
        .render_ctx
        .set_room_clear_color(is_dark_room, effective_clear_rgba);
    state.render_ctx.set_soft_shadow_blur_enabled(
        effective_shadow_mode != sh2_core::config::ShadowQualityMode::NativePcss,
    );
    state.render_ctx.set_shadow_composite_mode(if is_dark_room {
        sh2_renderer::shadow::ShadowCompositeMode::Multiplicative
    } else {
        sh2_renderer::shadow::ShadowCompositeMode::Subtractive
    });
    state.render_ctx.set_shadow_blur_opacity(stencil_opacity);
    state
        .render_ctx
        .set_shadow_draw_order(sh2_renderer::shadow::check_draw_order(
            packed_map_id.unwrap_or(0),
            demo_id,
        ));
    let is_fps_hide_head = !is_demo_active
        && state.sim_core.modern_camera.curr_frame.player_visibility
            == sh2_core::PlayerMeshVisibility::HideHeadOnly;
    let use_pc_drop_bias =
        video.lighting_profile != sh2_core::config::LightingProfile::Ps2Authentic;
    let cull_behind_hemisphere_force_draw =
        video.lighting_profile == sh2_core::config::LightingProfile::NativeEnhanced;
    shadow_volumes::sync_runtime_shadow_volumes(
        state,
        shadow_volumes::ShadowPassContext {
            effective_room_code,
            packed_map_id,
            sh2ee_room_id,
            sh2ee_shadow_fixes_enabled,
            effective_shadow_mode,
            opacity: stencil_opacity,
            is_dark_room,
            draw_env: draw_env.copied(),
            shadow_dense: draw_env.map_or(-1, |env| env.shadow_dense),
            has_active_spotlight_cone,
            jms_spot_on: if is_demo_active {
                has_active_spotlight_cone
            } else {
                state.jms_spot_man.spot_on
            },
            bg_spot_active,
            use_pc_drop_bias,
            cull_behind_hemisphere_force_draw,
            is_fps_hide_head,
            demo_id,
            demo_frame,
            angela_z_mm,
            cam_eye,
            spot_uniforms,
        },
    );
}

/// Evaluates the retail `sh2pc.exe` `FUN_004456d0` (`0x004456d0`) / `FUN_0050a860` (`0x0050a860`)
/// / `FUN_0050ab80` (`0x0050ab80:7205-7252`) stencil shadow opacity scale driven by James's
/// flashlight turn-on/off ramp and LCG flicker (`SH2-445`).
///
/// Prototype-vs-retail drift: `SLUS_202.28` `sh2gfw_Set_ShadowColorScaleFactor` (`0x00176130`)
/// was stubbed to `1.0` (`0x3f800000`); retail PC `FUN_004456d0` stores `_DAT_00932b1c` and
/// multiplies stencil shadow alpha in `FUN_00445670`.
///
/// Returns `1.0` during cutscenes, daytime rooms, active BG fake spotlights, or when James's
/// flashlight is fully off (protecting room point-light rooms like `ru25` from dimming to
/// `dark_trim_factor = 0.3`). On the initial odd 60 Hz tick immediately after `turn_on()` (before
/// the next 30 Hz `step_ramp()` tick clears stale `dark_trim_factor`), returns `0.0`.
#[must_use]
pub(crate) fn resolve_flashlight_shadow_scale(
    is_demo_active: bool,
    is_dark_room: bool,
    bg_spot_active: bool,
    jms_spot_man: &sh2_renderer::light::JmsSpotManager,
) -> f32 {
    if is_demo_active || !is_dark_room || bg_spot_active || !jms_spot_man.spot_on {
        return 1.0;
    }
    if jms_spot_man.flicker_tick == 0
        && jms_spot_man.ramp_step > 0
        && jms_spot_man.ramp_count <= jms_spot_man.ramp_min
    {
        return 0.0;
    }
    jms_spot_man.shadow_scale_factor.clamp(0.0, 1.0)
}

/// Resolves the active [`sh2_core::config::ShadowQualityMode`] for the current room lighting state.
///
/// Directional PCSS (`NativePcss`) requires an active forward spotlight cone (`outer_cos > 0`).
/// When the spotlight is off (daytime / lit rooms or FL-OFF), `NativePcss` falls back cleanly to
/// `EnhancedEditionSoft` (depth-aware bilateral soft stencil/drop shadows) rather than dropping to
/// blocky `256x256` PS2 blur, while `EnhancedEditionSoft` and `ClassicPs2Stencil` (`Ps2Authentic`)
/// remain untouched (`SH2-442`).
pub(crate) fn resolve_effective_shadow_mode(
    requested: sh2_core::config::ShadowQualityMode,
    has_active_spotlight_cone: bool,
) -> sh2_core::config::ShadowQualityMode {
    match requested {
        sh2_core::config::ShadowQualityMode::NativePcss if !has_active_spotlight_cone => {
            sh2_core::config::ShadowQualityMode::EnhancedEditionSoft
        }
        other => other,
    }
}

#[cfg(test)]
mod tests {
    use super::{resolve_effective_shadow_mode, resolve_flashlight_shadow_scale};
    use sh2_core::config::ShadowQualityMode;
    use sh2_renderer::light::JmsSpotManager;

    #[test]
    fn sh2_445_flashlight_shadow_scale_ramps_smoothly_and_protects_non_flashlight_rooms() {
        let mut spot = JmsSpotManager::new();
        // Before flashlight turns on in a dark room with point light (`ru25`), keep 1.0x.
        spot.tick_at_sim_tick(0, true, true, 0);
        assert_eq!(
            resolve_flashlight_shadow_scale(false, true, false, &spot),
            1.0
        );

        // Immediately after `turn_on()` (odd tick before `step_ramp()` runs), return 0.0 (no pop).
        spot.turn_on();
        assert_eq!(
            resolve_flashlight_shadow_scale(false, true, false, &spot),
            0.0
        );

        // Advance 15 ticks at 30 Hz (0.5 s) -> ~0.5 opacity; 30 ticks (1.0 s) -> 1.0 opacity.
        spot.tick_at_sim_tick(1, true, true, 0);
        let s1 = resolve_flashlight_shadow_scale(false, true, false, &spot);
        assert!(
            s1 > 0.0 && s1 < 0.1,
            "first 30Hz step should be 2 / 60 (~0.0333), got {s1}"
        );
        for t in 2..=15 {
            spot.tick_at_sim_tick(t, true, true, 0);
        }
        let s_mid = resolve_flashlight_shadow_scale(false, true, false, &spot);
        assert!(
            s_mid > 0.45 && s_mid < 0.6,
            "0.5s mid-ramp should be ~0.5, got {s_mid}"
        );
        for t in 16..=32 {
            spot.tick_at_sim_tick(t, true, true, 0);
        }
        assert_eq!(
            resolve_flashlight_shadow_scale(false, true, false, &spot),
            1.0
        );

        // Cutscenes, daytime rooms, and BG fake spotlights ignore pocket flashlight ramp.
        let mut half = JmsSpotManager::new();
        half.turn_on();
        half.tick_at_sim_tick(1, true, true, 0);
        assert_eq!(
            resolve_flashlight_shadow_scale(true, true, false, &half),
            1.0
        );
        assert_eq!(
            resolve_flashlight_shadow_scale(false, false, false, &half),
            1.0
        );
        assert_eq!(
            resolve_flashlight_shadow_scale(false, true, true, &half),
            1.0
        );
    }

    #[test]
    fn sh2_442_resolve_effective_shadow_mode_matrix() {
        // ClassicPs2Stencil (`Ps2Authentic`) is always untouched regardless of spotlight state.
        assert_eq!(
            resolve_effective_shadow_mode(ShadowQualityMode::ClassicPs2Stencil, true),
            ShadowQualityMode::ClassicPs2Stencil
        );
        assert_eq!(
            resolve_effective_shadow_mode(ShadowQualityMode::ClassicPs2Stencil, false),
            ShadowQualityMode::ClassicPs2Stencil
        );

        // EnhancedEditionSoft preserves depth-aware bilateral blur even when flashlight is OFF.
        assert_eq!(
            resolve_effective_shadow_mode(ShadowQualityMode::EnhancedEditionSoft, true),
            ShadowQualityMode::EnhancedEditionSoft
        );
        assert_eq!(
            resolve_effective_shadow_mode(ShadowQualityMode::EnhancedEditionSoft, false),
            ShadowQualityMode::EnhancedEditionSoft
        );

        // NativePcss uses PCSS with an active spotlight cone and falls back to EnhancedEditionSoft
        // (never blocky 256x256 PS2 blur) when no forward spotlight cone is active.
        assert_eq!(
            resolve_effective_shadow_mode(ShadowQualityMode::NativePcss, true),
            ShadowQualityMode::NativePcss
        );
        assert_eq!(
            resolve_effective_shadow_mode(ShadowQualityMode::NativePcss, false),
            ShadowQualityMode::EnhancedEditionSoft
        );
    }
}
