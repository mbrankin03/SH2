//! Look-coupled pocket/eye flashlight, `.dds` cutscene spotlight, `CharacterLightPool`,
//! and PS2 room darkness/shadow uniform synchronization (`SH2-93`, `SH2-136`).

mod character_pool;
mod gameplay_uniforms;
mod shadow_volumes;
mod stage_hooks;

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
                s.cached_james_chest_light,
            )
        });
    let ambient_tint = active_demo_snapshot
        .as_ref()
        .map(|(_, tint, _, _, _, _, _, _, _, _)| *tint)
        .unwrap_or([1.0, 1.0, 1.0, 1.0]);

    let video = &state.menu_ctrl.options_menu.original_config.video;
    let effective_room_code = active_demo_snapshot
        .as_ref()
        .map(|(stage, _, _, _, _, _, _, _, _, _)| *stage)
        .unwrap_or(state.sim_core.scenario.current_room.as_str());
    let effective_room_owned = effective_room_code.to_string();
    let (stage_code, room_num) = parse_ps2_stage_and_room(effective_room_code);
    let stage_is_night = state.sim_core.scenario.has_flag(251);
    let (mut draw_env, is_dark_room) = sh2_core::lighting::resolve_room_draw_env_and_night_mode(
        stage_code,
        room_num,
        effective_room_code,
        stage_is_night,
        state.sim_core.scenario.scenario,
        video.lighting_profile,
    );
    let initial_packed_map_id = draw_env
        .as_ref()
        .and_then(sh2_core::lighting::packed_map_id_from_draw_env);
    let (pre_demo_id, pre_demo_frame, pre_cam_eye) = active_demo_snapshot
        .as_ref()
        .map(|(_, _, cam_eye, _, _, _, d, f, _, _)| (*d, *f, *cam_eye))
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
    }
    let video = &state.menu_ctrl.options_menu.original_config.video;
    let (outer_cos, packed_map_id, world_color_rgb) = if let Some(env) = draw_env {
        (
            env.flashlight_outer_rad.cos(),
            sh2_core::lighting::packed_map_id_from_draw_env(&env),
            Some(
                stage_predraw
                    .clear_color_rgb_override
                    .unwrap_or_else(|| env.effective_fog_color_rgb(is_dark_room)),
            ),
        )
    } else {
        (
            std::f32::consts::FRAC_PI_4.cos(),
            None,
            stage_predraw.clear_color_rgb_override,
        )
    };
    let enemy_reveal_scale = sh2_core::lighting::evaluate_enemy_reveal_lighting(
        active_demo_snapshot
            .as_ref()
            .map(|(_, _, _, _, _, _, d, _, _, _)| *d),
        active_demo_snapshot
            .as_ref()
            .map_or(0.0, |(_, _, _, _, _, _, _, f, _, _)| *f),
        &effective_room_owned,
        state.jms_spot_man.spot_on,
        video.lighting_profile,
    );
    let base_amb_scale = sh2_core::lighting::resolve_base_ambient_scale(enemy_reveal_scale);

    let is_demo_active = active_demo_snapshot.is_some();
    let demo_meta = active_demo_snapshot.as_ref().map(
        |(_, _, cam_eye, _, _, _, demo_id, demo_frame, angela_z, _)| {
            (*demo_id, *demo_frame, *angela_z, *cam_eye)
        },
    );
    let demo_lights_for_clustered: Option<Vec<sh2_assets::formats::demo::DemoLightState>> =
        active_demo_snapshot
            .as_ref()
            .map(|(_, _, _, _, _, lights, _, _, _, _)| lights.clone());
    let mut spot_uniforms = if let Some((
        _,
        _,
        cam_eye,
        actor_pos,
        flashlight_suppressed,
        demo_lights,
        _,
        _,
        _,
        cached_james_chest_light,
    )) = active_demo_snapshot
    {
        // `SLUS_202.28` `sh2gfw_LightSet_ForBG` (`0x0017daf0`) & `sh2gfw_Store_SpotLight`
        // (`0x0017dcd0` -> `shGetJamesLightPosOriginal` `0x0010f0c0`): in dark rooms with no
        // `.dds` spotlight override, James's chest-bone flashlight remains active when ON, and
        // `sh2pc.exe` `FUN_0047a090` (`0x0047a090`) dark-room ambient modulation
        // (`0.5 + 0.25 * s_flash_level`) applies identically to gameplay (`SH2-356`).
        let chapter = match state.sim_core.scenario.scenario {
            sh2_core::scenario::ScenarioKind::LetterFromSilentHeaven => {
                sh2_core::lighting::ShadowChapter::MainScenario
            }
            sh2_core::scenario::ScenarioKind::BornFromAWish => {
                sh2_core::lighting::ShadowChapter::BornFromAWish
            }
        };
        let has_flashlight = state.sim_core.scenario.has_flashlight();
        let has_visible_demo_spot = !flashlight_suppressed
            && demo_lights.iter().any(|dl| {
                dl.kind == sh2_assets::formats::demo::DemoLightKind::Spot
                    && dl.visible
                    && dl.color[0].max(dl.color[1]).max(dl.color[2]) > 1e-4
            });
        let jms_flashlight_on = is_dark_room
            && !flashlight_suppressed
            && has_flashlight
            && state.sim_core.scenario.flashlight_on;
        let darkness =
            sh2_core::lighting::evaluate_room_darkness(&sh2_core::lighting::RoomDarknessInput {
                packed_map_id,
                room_id: sh2_core::lighting::darkness_room_id_from_code(&effective_room_owned),
                chapter,
                is_dark_room,
                has_flashlight,
                flashlight_on: has_visible_demo_spot || jms_flashlight_on,
                flag_625_set: state.sim_core.scenario.has_flag(u32::from(
                    sh2_core::lighting::FLAG_WOODSIDE_FLASHLIGHT_PICKUP,
                )),
                world_color_rgb,
                lighting_profile: video.lighting_profile,
            });
        let cutscene_amb_scale = if is_dark_room {
            base_amb_scale * darkness.ambient_scale
        } else {
            base_amb_scale
        };
        let jms_flashlight = if jms_flashlight_on {
            let (fl_pos, fl_dir) = cached_james_chest_light.unwrap_or((spot_pos, light_dir));
            let fl_rgb = sh2_core::lighting::evaluate_ps2_flashlight_rgb(
                draw_env.as_ref(),
                1.0,
                video.lighting_profile,
            );
            Some(sh2_renderer::light::CutsceneJamesFlashlight {
                position: fl_pos,
                direction: fl_dir,
                color_rgb: fl_rgb,
                inner_cos: sh2_core::lighting::PS2_FLASHLIGHT_INNER_COS,
                outer_cos,
                near_mm: sh2_renderer::light::PS2_DEFAULT_FLASHLIGHT_NEAR_MM,
                far_mm: darkness.flashlight_reach_mm,
            })
        } else {
            None
        };
        let gun_light = state.jms_spot_man.gun_light();
        state
            .render_ctx
            .update_jms_gun_light(state.jms_spot_man.jms_gun_light());
        let mut u = sh2_renderer::light::build_cutscene_light_uniforms_with_profile(
            &mut state.char_light_pool,
            &sh2_renderer::light::CutsceneLightInput {
                draw_env: draw_env.as_ref(),
                demo_lights: &demo_lights,
                ambient_tint,
                base_amb_scale: cutscene_amb_scale,
                is_dark_room,
                cam_eye,
                actor_pos,
                flashlight_suppressed,
            },
            jms_flashlight.as_ref(),
            gun_light,
            video.lighting_profile,
        );
        // Upload the active cutscene `CharacterLightPool` (`is_cutscene = true`) so skeletal
        // actors use the cutscene stage's `DrawEnvData` + `.dds` lights + `fake_point_lights`
        // instead of any stale prior-room gameplay pool (`SH2-407`).
        state.render_ctx.update_gameplay_character_light_pool(Some((
            state.char_light_pool.clone(),
            is_dark_room,
            true,
        )));
        if is_dark_room {
            u.fill_and_range[0] = darkness.camera_fill_k;
            u.fill_and_range[2] = darkness.flash_level;
        }
        u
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
    let bg_spot_active = sh2_core::lighting::is_bg_spot_active_for_room(
        effective_room_code,
        state.sim_core.scenario.has_flashlight(),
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
    state.render_ctx.set_shadow_blur_opacity(opacity);
    state
        .render_ctx
        .set_shadow_draw_order(sh2_renderer::shadow::check_draw_order(
            packed_map_id.unwrap_or(0),
            demo_id,
        ));
    let is_fps_hide_head = !is_demo_active
        && state.sim_core.modern_camera.curr_frame.player_visibility
            == sh2_core::PlayerMeshVisibility::HideHeadOnly;
    shadow_volumes::sync_runtime_shadow_volumes(
        state,
        shadow_volumes::ShadowPassContext {
            effective_room_code,
            packed_map_id,
            sh2ee_room_id,
            sh2ee_shadow_fixes_enabled,
            effective_shadow_mode,
            opacity,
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
            is_fps_hide_head,
            demo_id,
            demo_frame,
            angela_z_mm,
            cam_eye,
            spot_uniforms,
        },
    );
}
