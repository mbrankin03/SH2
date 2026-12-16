//! Look-coupled pocket/eye flashlight, `.dds` cutscene spotlight, `CharacterLightPool`,
//! and PS2 room darkness/shadow uniform synchronization (`SH2-93`, `SH2-136`).

mod character_pool;
mod gameplay_uniforms;
mod shadow_volumes;

pub(crate) use shadow_volumes::RuntimeShadowPassState;

use crate::state::AppState;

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
            (
                s.player.info.stage_name,
                s.player.atmosphere.ambient_tint_rgba,
                s.player.camera.eye,
                s.player
                    .player_handoff_transform()
                    .map(|(pos, _)| pos)
                    .unwrap_or(state.sim_core.scenario.player_position),
                s.player.closet_fix.flashlight_suppressed
                    || sh2_core::lighting::should_disable_cutscene_flashlight(
                        u32::from(s.player.info.demo_no),
                        lighting_profile,
                    ),
                demo_lights,
                u32::from(s.player.info.demo_no),
                s.player.scene_frame,
                angela_z_mm,
            )
        });
    let ambient_tint = active_demo_snapshot
        .as_ref()
        .map(|(_, tint, _, _, _, _, _, _, _)| *tint)
        .unwrap_or([1.0, 1.0, 1.0, 1.0]);

    let video = &state.menu_ctrl.options_menu.original_config.video;
    let effective_room_code = active_demo_snapshot
        .as_ref()
        .map(|(stage, _, _, _, _, _, _, _, _)| *stage)
        .unwrap_or(state.sim_core.scenario.current_room.as_str());
    let effective_room_owned = effective_room_code.to_string();
    let (stage_code, room_num) = parse_ps2_stage_and_room(effective_room_code);
    let stage_is_night = state.sim_core.scenario.has_flag(251);
    let (draw_env, is_dark_room) = resolve_room_draw_env_and_night_mode(
        stage_code,
        room_num,
        effective_room_code,
        stage_is_night,
        state.sim_core.scenario.scenario,
        video.lighting_profile,
    );
    let (outer_cos, packed_map_id, world_color_rgb) = if let Some(env) = draw_env {
        (
            env.flashlight_outer_rad.cos(),
            sh2_core::lighting::packed_map_id_from_draw_env(&env),
            Some(env.clear_color_rgb),
        )
    } else {
        (std::f32::consts::FRAC_PI_4.cos(), None, None)
    };
    let enemy_reveal_scale = sh2_core::lighting::evaluate_enemy_reveal_lighting(
        active_demo_snapshot
            .as_ref()
            .map(|(_, _, _, _, _, _, d, _, _)| *d),
        active_demo_snapshot
            .as_ref()
            .map_or(0.0, |(_, _, _, _, _, _, _, f, _)| *f),
        effective_room_code,
        state.jms_spot_man.spot_on,
        video.lighting_profile,
    );
    let base_amb_scale = resolve_base_ambient_scale(enemy_reveal_scale);

    let is_demo_active = active_demo_snapshot.is_some();
    let demo_meta = active_demo_snapshot.as_ref().map(
        |(_, _, cam_eye, _, _, _, demo_id, demo_frame, angela_z)| {
            (*demo_id, *demo_frame, *angela_z, *cam_eye)
        },
    );
    let demo_lights_for_clustered: Option<Vec<sh2_assets::formats::demo::DemoLightState>> =
        active_demo_snapshot
            .as_ref()
            .map(|(_, _, _, _, _, lights, _, _, _)| lights.clone());
    let mut spot_uniforms =
        if let Some((_, _, cam_eye, actor_pos, flashlight_suppressed, demo_lights, _, _, _)) =
            active_demo_snapshot
        {
            sh2_renderer::light::build_cutscene_light_uniforms(
                &mut state.char_light_pool,
                &sh2_renderer::light::CutsceneLightInput {
                    draw_env: draw_env.as_ref(),
                    demo_lights: &demo_lights,
                    ambient_tint,
                    base_amb_scale,
                    is_dark_room,
                    cam_eye,
                    actor_pos,
                    flashlight_suppressed,
                },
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
                },
            )
        };

    let halogen_fullbright = lighting_profile != sh2_core::config::LightingProfile::Ps2Authentic
        && sh2_core::lighting::is_halogen_fullbright_room(&effective_room_owned);
    spot_uniforms.set_halogen_fullbright_mode3(halogen_fullbright);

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
    let effective_shadow_mode = if has_active_spotlight_cone {
        video.shadow_quality
    } else {
        sh2_core::config::ShadowQualityMode::ClassicPs2Stencil
    };
    let sh2ee_shadow_fixes_enabled = enable_sh2ee_world_fixes
        && video.lighting_profile != sh2_core::config::LightingProfile::Ps2Authentic;
    let opacity_u8 = if video.lighting_profile != sh2_core::config::LightingProfile::Ps2Authentic
        && effective_shadow_mode != sh2_core::config::ShadowQualityMode::ClassicPs2Stencil
    {
        sh2_core::lighting::sh2ee_room_shadow_opacity_u8(chapter, sh2ee_room_id)
    } else {
        sh2_core::lighting::SH2EE_DEFAULT_SHADOW_OPACITY_U8
    };
    let opacity = f32::from(opacity_u8) / 255.0;
    let is_james_chest_flashlight = !is_demo_active && state.jms_spot_man.spot_on;
    state
        .render_ctx
        .update_shadow_config(effective_shadow_mode, opacity, specular_scale);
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
        opacity,
    );

    // Sync SH2-136 PS2 room clear color (`0x00175930` / `SetupDrawEnvData` `0x00251370:357-399`),
    // soft stencil shadow blur (`0x001767e0`), dual GS composite mode (`0x00175f90`), and
    // `Check_DrawOrder` (`0x001a08a0`). Note: `DrawEnvData::clear_color_rgb` in `draw_env_tables.rs`
    // holds header bytes `+0x08..+0x0b` (not `+0x1a0`), so pass `None` to use the exact
    // `SetupDrawEnvData` defaults (`[0x46, 0x46, 0x46, 0x40]` Day / `[0x00, 0x00, 0x00, 0x7c]` Night).
    let _ = world_color_rgb;
    state.render_ctx.set_room_clear_color(is_dark_room, None);
    state.render_ctx.set_soft_shadow_blur_enabled(
        effective_shadow_mode != sh2_core::config::ShadowQualityMode::NativePcss,
    );
    state.render_ctx.set_shadow_composite_mode(if is_dark_room {
        sh2_renderer::shadow::ShadowCompositeMode::Multiplicative
    } else {
        sh2_renderer::shadow::ShadowCompositeMode::Subtractive
    });
    state.render_ctx.set_shadow_blur_opacity(opacity);
    state
        .render_ctx
        .set_shadow_draw_order(sh2_renderer::shadow::check_draw_order(
            packed_map_id.unwrap_or(0),
            demo_id,
        ));
    shadow_volumes::sync_runtime_shadow_volumes(
        state,
        shadow_volumes::ShadowPassContext {
            effective_room_code,
            packed_map_id,
            sh2ee_room_id,
            sh2ee_shadow_fixes_enabled,
            effective_shadow_mode,
            opacity,
            has_active_spotlight_cone,
            jms_spot_on: is_james_chest_flashlight,
            demo_id,
            demo_frame,
            angela_z_mm,
            cam_eye,
            spot_uniforms,
        },
    );
}

/// Resolves `(draw_env, is_night_or_day)` matching `SLUS_202.28` `Set_DrawEnvData` (`0x00251060`,
/// `GFW/sh2_DrawEnvData.c:220-252`) -> `SetLightMode` (`0x0017e1c0`) -> `sh2gfw_Get_NightOrDay`
/// (`0x0017e1a0`) and retail `sh2pc.exe` `FUN_0047c2d0` (`0x0047c2d0:9270-9325`).
///
/// - For Town East (`"CB"`) and Town West (`"CC"`): retail PC Born From a Wish (`DAT_01dbc00c == 1`)
///   forces Daytime (`0xFFFFFFFE`); otherwise Event Flag `251` (`_DAT_0112644c >> 0x1b & 1` /
///   `DAT_01f7a9fc & 0x8000000`) selects Night (`0xFFFF`) vs Day (`0xFFFE`).
/// - For East Restroom / Outdoor Interior (`"ER"`): Event Flag `251` selects Night vs Day entry.
/// - For all other stages: `DrawEnvData.shadow_darkness` (`+0x09`) directly determines
///   `sh2gfw_Get_NightOrDay() != 0` via [`sh2_core::lighting::draw_env_is_night_or_day`].
pub(crate) fn resolve_room_draw_env_and_night_mode(
    stage_code: &str,
    room_num: u16,
    effective_room_code: &str,
    stage_is_night: bool,
    scenario: sh2_core::scenario::ScenarioKind,
    lighting_profile: sh2_core::config::LightingProfile,
) -> (Option<sh2_core::lighting::DrawEnvData>, bool) {
    let is_bfw_town = scenario == sh2_core::scenario::ScenarioKind::BornFromAWish
        && (stage_code.eq_ignore_ascii_case("CB") || stage_code.eq_ignore_ascii_case("CC"));
    let lookup_night = stage_is_night && !is_bfw_town;
    let draw_env = sh2_core::lighting::lookup_draw_env_for_time(stage_code, room_num, lookup_night)
        .map(|raw| {
            sh2_core::lighting::apply_draw_env_fixes(raw, effective_room_code, lighting_profile)
        });
    let is_dark_room = draw_env
        .as_ref()
        .map_or(lookup_night, sh2_core::lighting::draw_env_is_night_or_day);
    (draw_env, is_dark_room)
}

/// Computes the normalized ambient multiplier (`1.0` in strict Vanilla PS2, or clamped
/// `EnemyRevealLighting` scale when active in Enhanced/Native modes).
///
/// Actual per-room ambient brightness comes 1:1 from `DrawEnvData.ambient` via
/// `SpotlightUniforms::set_draw_env_constants` (`sh2pc.exe` `FUN_0047a090` / `FUN_00479da0`
/// and `SLUS_202.28` `Model3UpdateGlobalAmbient` `0x00128e70`), with zero invented scale factors.
#[inline]
pub(crate) fn resolve_base_ambient_scale(enemy_reveal_scale: f32) -> f32 {
    if enemy_reveal_scale < 1.0 {
        enemy_reveal_scale.max(sh2_core::lighting::ENEMY_REVEAL_MIN_LEVEL)
    } else {
        1.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sh2_core::config::LightingProfile;
    use sh2_core::scenario::ScenarioKind;

    #[test]
    fn night_or_day_uses_draw_env_shadow_darkness_not_ambient_luminance() {
        // `HP[2]` rm=125 (`amb = 0.50`, `shadow_darkness = 1`), `RR[19]` rm=91 (`amb = 0.65`,
        // `shadow_darkness = 1`), `RU[2]` rm=21 (`amb = 0.60`, `shadow_darkness = 1`) are all
        // Night (`sh2gfw_Get_NightOrDay() == 1`) despite ambient >= 0.45.
        for (stage, room, code) in [("HP", 125, "hp125"), ("RR", 91, "rr91"), ("RU", 21, "ru21")] {
            let (env, is_night) = resolve_room_draw_env_and_night_mode(
                stage,
                room,
                code,
                false,
                ScenarioKind::LetterFromSilentHeaven,
                LightingProfile::Ps2Authentic,
            );
            assert!(env.is_some(), "{code} must resolve DrawEnvData");
            assert!(is_night, "{code} must be Night (shadow_darkness == 1)");
        }

        // `RU[10]` rm=73 (Final Boss Rooftop: `amb = 0.15`, `shadow_darkness = 0`) is Day
        // (`sh2gfw_Get_NightOrDay() == 0`) despite ambient < 0.45.
        let (ru73, ru73_night) = resolve_room_draw_env_and_night_mode(
            "RU",
            73,
            "ru73",
            false,
            ScenarioKind::LetterFromSilentHeaven,
            LightingProfile::Ps2Authentic,
        );
        assert!(ru73.is_some());
        assert!(!ru73_night, "ru73 must be Day (shadow_darkness == 0)");

        // Restroom `er01` is Day (`shadow_darkness == 0`); Wood Side `ap18` is Night (`== 1`).
        let (_, er01_night) = resolve_room_draw_env_and_night_mode(
            "ER",
            1,
            "er01",
            false,
            ScenarioKind::LetterFromSilentHeaven,
            LightingProfile::Ps2Authentic,
        );
        assert!(!er01_night);
        let (_, ap18_night) = resolve_room_draw_env_and_night_mode(
            "AP",
            18,
            "ap18",
            false,
            ScenarioKind::LetterFromSilentHeaven,
            LightingProfile::Ps2Authentic,
        );
        assert!(ap18_night);

        // Town East `CB` obeys Flag 251 (`stage_is_night`), except Born From a Wish forces Day
        // (`sh2pc.exe` `FUN_0047c2d0` `0x0047c2d0:9271-9279`).
        let (_, cb_day) = resolve_room_draw_env_and_night_mode(
            "CB",
            54,
            "cb54",
            false,
            ScenarioKind::LetterFromSilentHeaven,
            LightingProfile::Ps2Authentic,
        );
        assert!(!cb_day);
        let (_, cb_night) = resolve_room_draw_env_and_night_mode(
            "CB",
            54,
            "cb54",
            true,
            ScenarioKind::LetterFromSilentHeaven,
            LightingProfile::Ps2Authentic,
        );
        assert!(cb_night);
        let (_, cb_bfw) = resolve_room_draw_env_and_night_mode(
            "CB",
            54,
            "cb54",
            true,
            ScenarioKind::BornFromAWish,
            LightingProfile::Ps2Authentic,
        );
        assert!(!cb_bfw);
    }

    #[test]
    fn base_ambient_scale_has_no_heuristic_multiplier() {
        assert!((resolve_base_ambient_scale(1.0) - 1.0).abs() < 1e-6);
        assert!((resolve_base_ambient_scale(0.7) - 0.7).abs() < 1e-6);
        assert!(
            (resolve_base_ambient_scale(0.01) - sh2_core::lighting::ENEMY_REVEAL_MIN_LEVEL).abs()
                < 1e-6
        );
    }
}
