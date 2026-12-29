//! Gameplay `sh2_JmsSpot_Man` flashlight lifecycle and 12-slot `CharacterLightPool`
//! evaluation (`SLUS_202.28` `0x0028e410..0x0028eaf0`, `Chacter_Draw/light_n.c` `0x001260b0..0x00127360`).

use crate::state::AppState;

/// Evaluated gameplay flashlight + `CharacterLightPool` outputs consumed by `SpotlightUniforms` assembly.
pub(super) struct GameplayPoolSnapshot {
    pub has_flashlight: bool,
    pub spot_active: bool,
    pub spot_gain: f32,
    pub gun_light: f32,
    pub dark_trim: f32,
    pub active_bg_spot: Option<sh2_core::lighting::DrawEnvBgSpotlight>,
    pub pool_parallels: [sh2_renderer::light::ParallelLightParams; 3],
    pub aux_parallels: [sh2_renderer::light::ParallelLightParams; 3],
    pub refl_dir: glam::Vec3,
    pub env_alpha_u8: u8,
}

/// Steps `sh2_JmsSpot_Man` at 30 Hz, populates & evaluates the 12-slot `CharacterLightPool`,
/// uploads the character light pool snapshot to `RenderContext`, and extracts packed uniforms.
#[allow(clippy::too_many_arguments)]
pub(super) fn sync_flashlight_and_character_pool(
    state: &mut AppState,
    alpha: f32,
    spot_pos: glam::Vec3,
    light_dir: glam::Vec3,
    room_num: u16,
    draw_env: Option<sh2_core::lighting::DrawEnvData>,
    outer_cos: f32,
    packed_map_id: Option<u32>,
    is_dark_room: bool,
) -> GameplayPoolSnapshot {
    let room_code = state.sim_core.scenario.current_room.as_str();
    #[cfg(feature = "dev-tools")]
    let flashlight_active = crate::photo_mode_hud::resolve_photo_flashlight_active(state);
    #[cfg(not(feature = "dev-tools"))]
    let flashlight_active = state.sim_core.scenario.is_flashlight_active();
    let has_flashlight = state.sim_core.scenario.has_flashlight();

    // Sync & tick 1:1 `sh2_JmsSpot_Man.c` lifecycle (`0x0028e410..0x0028eaf0`)
    if flashlight_active && !state.jms_spot_man.spot_on {
        state.jms_spot_man.turn_on();
    } else if !flashlight_active && state.jms_spot_man.spot_on && state.jms_spot_man.ramp_step >= 0
    {
        state.jms_spot_man.turn_off();
    }
    // Step `Programed_Light_Set` (`SLUS_202.28` `0x0028eaf0`, called from 30 Hz `draw_main`
    // `0x0019feb0:169`) at exact 30 Hz (`tick_counter / 2` from the 60 Hz sim clock) for 1:1
    // flashlight turn-on (1.0 s), turn-off (0.2 s), flicker, and 15 s dark-trim adaptation.
    let ps2_draw_tick_30hz = state.sim_core.tick_counter / 2;
    state.jms_spot_man.tick_at_sim_tick(
        ps2_draw_tick_30hz,
        is_dark_room,
        has_flashlight,
        packed_map_id.unwrap_or(0),
    );
    let gun_light = state.jms_spot_man.gun_light();
    let jms_gun_light = state.jms_spot_man.jms_gun_light();
    state.render_ctx.update_jms_gun_light(jms_gun_light);
    let dark_trim = state.jms_spot_man.dark_trim_factor();
    let spot_active = state.jms_spot_man.spot_on;
    let spot_gain = state.jms_spot_man.normalized_spot_intensity();

    // Populate 12-slot `CharacterLightPool` 1:1 per `sh2gfw_set_CommonCharacterLight`
    // (`SLUS_202.28` `0x00130d20:982-1125`, `sh2pc.exe` `FUN_00508e40`): bypasses `para_num` BG
    // zeroing for characters, gates `dir[0]` on `day && BgIsOut()`, seeds reflection from
    // `dir[2]` at `0.5` day / `1.0` night, and wires `fake_point_lights` (+0x06) and
    // `fake_spot_lights` (+0x05).
    sh2_renderer::light::character_pool::populate_common_character_lights(
        &mut state.char_light_pool,
        draw_env.as_ref(),
        is_dark_room,
        light_dir,
        &[],
        &[],
    );
    // Build BG `.map` directional lights strictly from `DrawEnvData.directional_lights[0..3]`
    // (`SLUS_202.28` `sh2gfw_LightSet_ForBG` `0x0017daf0:493-495`, `Get_DemoOrPresetLight`
    // `0x0017e1e0`), keeping `DrawEnvData +0x05/+0x06` fake lights strictly character-only.
    let mut bg_parallels = [sh2_renderer::light::ParallelLightParams::default(); 3];
    if let Some(env) = draw_env {
        for (i, dl) in env.directional_lights.iter().enumerate() {
            let col = glam::Vec3::from_array(env.effective_directional_light_color(i));
            let dir = glam::Vec3::from_array(dl.direction).normalize_or(glam::Vec3::Z);
            if col.max_element() > 1e-4 {
                bg_parallels[i] = sh2_renderer::light::ParallelLightParams {
                    direction: dir.to_array(),
                    color: (col * sh2_renderer::light::CHARACTER_POOL_LINEAR_SCALE).to_array(),
                    enabled: true,
                };
            }
        }
    }
    // Resolve active `DrawEnvData` BG fake spotlight (`sh2gde_CheckSpot_JmsOrBG`
    // `0x00175700`, `sh2pc.exe` `0x0059bae0` Room 205 `ap30` glowing dress beam before
    // flashlight pickup + permanent `ru05`/`ru09` spotlights `0x0047c910`).
    let active_bg_spot = if state.campaign_orchestrator.is_some() {
        state.campaign_room_fake_spot
    } else {
        sh2_core::campaign::evaluate_room_fake_spot(
            state.sim_core.scenario.current_stage,
            room_code,
            room_num,
            has_flashlight,
        )
    };

    let lighting_profile = state
        .menu_ctrl
        .options_menu
        .original_config
        .video
        .lighting_profile;
    let room_name_id = sh2_core::campaign::room_name::room_name_for_stage_pos(
        state.sim_core.scenario.current_stage,
        state.sim_core.scenario.player_position.to_array(),
    );
    let sh2ee_room_id = {
        let rn = u32::from(room_name_id);
        if rn != 0 {
            rn
        } else {
            sh2_core::lighting::darkness_room_id_from_code(room_code).unwrap_or(0)
        }
    };
    let transition_mode = sh2_core::lighting::lighting_transition_mode(
        sh2ee_room_id,
        !state.active_maria,
        lighting_profile,
    );

    // Raw unattenuated `DrawEnvData.flashlight_color * spot_gain` (`sh2gde_getspotKTParams`
    // `0x00175c00`, e.g. `[7.0, 7.0, 7.0]` / `[4.9, 4.9, 4.9]`) for 1:1 `sh2gfw_set_JmsLIGHT`
    // (`0x00130050`) bounce & `sh2gfw_set_OtherLIGHT` (`0x00130710`) character spotlight (`SH2-439`).
    let raw_fl_color = draw_env
        .as_ref()
        .map(|e| glam::Vec3::from_array(e.flashlight_color))
        .unwrap_or(glam::Vec3::splat(7.0))
        * spot_gain;
    let fl_far_mm = draw_env
        .as_ref()
        .map(|e| e.flashlight_range)
        .filter(|&r| r > 100.0)
        .unwrap_or(sh2_renderer::light::PS2_DEFAULT_FLASHLIGHT_FAR_MM);
    let jms_spot_snapshot =
        spot_active.then(
            || sh2_renderer::light::character_pool::CharacterSpotSnapshot {
                position: spot_pos,
                direction: light_dir.normalize_or(glam::Vec3::Z),
                color: raw_fl_color,
                inner_cos: sh2_core::lighting::PS2_FLASHLIGHT_INNER_COS,
                outer_cos,
                near_mm: sh2_renderer::light::PS2_DEFAULT_FLASHLIGHT_NEAR_MM,
                far_mm: fl_far_mm,
            },
        );
    let bg_spot_snapshot = (!spot_active)
        .then_some(active_bg_spot)
        .flatten()
        .map(
            |bg| sh2_renderer::light::character_pool::CharacterSpotSnapshot {
                position: glam::Vec3::from_array(bg.position),
                direction: glam::Vec3::from_array(bg.direction).normalize_or(glam::Vec3::Z),
                color: glam::Vec3::from_array(bg.color),
                inner_cos: sh2_core::lighting::PS2_FLASHLIGHT_INNER_COS,
                outer_cos: bg.cos_outer,
                near_mm: bg.near_dist,
                far_mm: bg.far_dist,
            },
        );
    state.char_light_pool.frame_ctx =
        sh2_renderer::light::character_pool::CharacterLightFrameContext {
            active: true,
            james_flashlight: jms_spot_snapshot,
            bg_spot: bg_spot_snapshot,
            demo_spot: None,
            has_flashlight,
            is_bfw_maria: state.active_maria,
            room_name_id,
            is_day_outdoor: !is_dark_room
                && draw_env
                    .as_ref()
                    .is_some_and(|e| sh2_renderer::light::character_pool::is_bg_is_out(e.stage_id)),
            fake_spot_num: draw_env
                .as_ref()
                .map_or(0, |e| ((e.flags >> 8) & 0xff) as i8),
        };

    if spot_active {
        // Slot 0 in the base pool holds the active flashlight for `UpdateExtras` night reflection
        // brightness gating (`0x00127360`), while `skeletal_pass` overrides Slot 0 per actor via
        // `sh2gfw_set_JmsLIGHT` (`0x00130050`) vs `sh2gfw_set_OtherLIGHT` (`0x00130710`).
        match transition_mode {
            sh2_core::lighting::SpotLightTransitionMode::Point => {
                state.char_light_pool.set_point(
                    0,
                    spot_pos,
                    raw_fl_color,
                    sh2_renderer::light::PS2_DEFAULT_FLASHLIGHT_NEAR_MM,
                    fl_far_mm,
                );
            }
            sh2_core::lighting::SpotLightTransitionMode::Spot => {
                state.char_light_pool.set_spot(
                    0,
                    spot_pos,
                    light_dir,
                    raw_fl_color,
                    outer_cos,
                    (
                        sh2_renderer::light::PS2_DEFAULT_FLASHLIGHT_NEAR_MM,
                        fl_far_mm,
                    ),
                );
            }
        }
    } else if let Some(bg) = active_bg_spot {
        let bg_color = glam::Vec3::from_array(bg.color);
        match transition_mode {
            sh2_core::lighting::SpotLightTransitionMode::Point => {
                state.char_light_pool.set_point(
                    0,
                    glam::Vec3::from_array(bg.position),
                    bg_color,
                    bg.near_dist,
                    bg.far_dist,
                );
            }
            sh2_core::lighting::SpotLightTransitionMode::Spot => {
                state.char_light_pool.set_spot(
                    0,
                    glam::Vec3::from_array(bg.position),
                    glam::Vec3::from_array(bg.direction),
                    bg_color,
                    bg.cos_outer,
                    (bg.near_dist, bg.far_dist),
                );
            }
        }
    }
    let cam_eye = state.sim_core.active_camera_eye(alpha);
    let char_pos = state.sim_core.scenario.player_position;
    let view_dir = (cam_eye - char_pos).normalize_or(glam::Vec3::Z);
    state.char_light_pool.update_fake_lights(char_pos);
    state.char_light_pool.update_parallels();
    state
        .char_light_pool
        .update_reflections(view_dir, glam::Vec3::NEG_Y);
    state.char_light_pool.update_extras_with_context(
        sh2_renderer::light::MODEL3_LIGHT_ENV_RADIUS_MM,
        char_pos,
        is_dark_room,
        false,
        false,
    );
    state.render_ctx.update_gameplay_character_light_pool(Some((
        state.char_light_pool.clone(),
        is_dark_room,
        false,
    )));

    // BG `.map` directional lights (`sh2gfw_LightSet_ForBG` `0x0017daf0:493-495`,
    // `Get_DemoOrPresetLight` `0x0017e1e0`) come strictly from `DrawEnvData.directional_lights[0..3]`
    // (`bg_parallels`) and never include character-only `fake_point_lights` (`+0x06`).
    let pool_parallels = bg_parallels;
    let aux_parallels = [
        sh2_renderer::light::ParallelLightParams::default(),
        pool_parallels[1],
        pool_parallels[2],
    ];

    // Note: `CharacterLightPool::update_extras` (`0x00127360`, culled by `CalcInfluence` `0x001269b0`
    // against James's position + 800 mm) is strictly character-only; `sh2gfw_LightSet_ForBG`
    // (`0x0017daf0`) never uploads demo point lights onto `.map` BG geometry (`SH2-257`).

    // Extract NHM halfway vector (`UpdateReflections` `0x00126f90`) and `MakeEnvironPacket`
    // (`0x0012cf20`) environment reflection alpha byte (`0..=0x80`).
    let nhm = state.char_light_pool.nhm();
    let nhm_half = glam::Vec3::new(nhm.x_axis.z, nhm.y_axis.z, nhm.z_axis.z);
    let refl_dir = if nhm_half.length_squared() > 1e-4 {
        nhm_half.normalize()
    } else {
        light_dir
    };
    let env_alpha_u8 = (state.char_light_pool.reflection_brightness()
        * f32::from(sh2_renderer::skeletal::ENVIRON_PACKET_RGB_U8))
    .round()
    .clamp(
        0.0,
        f32::from(sh2_renderer::skeletal::ENVIRON_PACKET_RGB_U8),
    ) as u8;

    GameplayPoolSnapshot {
        has_flashlight,
        spot_active,
        spot_gain,
        gun_light,
        dark_trim,
        active_bg_spot,
        pool_parallels,
        aux_parallels,
        refl_dir,
        env_alpha_u8,
    }
}
