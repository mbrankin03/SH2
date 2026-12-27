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

    // Populate & evaluate 12-slot `CharacterLightPool` (`Chacter_Draw/light_n.c` `0x001260b0..0x00127360`)
    state.char_light_pool.delete_all();
    // Exact `Programed_Light_Set` (`SLUS_202.28` `0x0028eaf0` lines 456-463):
    // Daytime (`sh2gfw_Get_NightOrDay() == 0`) scales `0x0037b570` (`[1, 1, 1]`) by `0.7` (`0x3f333333`);
    // nighttime uses `[1, 1, 1]` directly.
    let refl_scale = if is_dark_room {
        1.0
    } else {
        sh2_renderer::light::DAYTIME_REFLECTION_HIGHLIGHT_SCALE
    };
    let refl_color =
        glam::Vec3::from_array(sh2_renderer::light::BASE_REFLECTION_HIGHLIGHT_RGB) * refl_scale;
    // Build BG `.map` directional lights strictly from `DrawEnvData.directional_lights[0..3]`
    // (`SLUS_202.28` `sh2gfw_LightSet_ForBG` `0x0017daf0:493-495`, `Get_DemoOrPresetLight`
    // `0x0017e1e0`), keeping `DrawEnvData +0x06` `fake_point_lights` strictly character-only in
    // `CharacterLightPool` (`sh2gfw_set_CommonCharacterLight` `0x00130d20:1085-1093`,
    // `sh2pc.exe` `FUN_00508e40:6042-6060`).
    let mut bg_parallels = [sh2_renderer::light::ParallelLightParams::default(); 3];
    if let Some(env) = draw_env {
        // Enforce `DrawEnvData +0x04` (`para_num`) directional light suppression
        // (`SLUS_202.28` `SetupDrawEnvData` `0x00251370:308-323`, `sh2pc.exe` `FUN_0047b990:9009-9032`):
        // `para_num == 1` (`ap72`, `ap84`, `ap199`) zeros `dir[2]`; `>= 2` zeros `dir[1..=2]`.
        // Always register slot 0 in `CharacterLightPool` (even when `[0; 3]`, matching
        // `sh2gfw_set_CommonCharacterLight` `0x00130d20:1012-1047`) so `update_parallels()` keeps
        // column 0 = `dir[0]` and never shifts `fpt[0]` in slot 1 into skipped column 0.
        for (i, dl) in env.directional_lights.iter().enumerate() {
            let col = glam::Vec3::from_array(env.effective_directional_light_color(i));
            let dir = glam::Vec3::from_array(dl.direction).normalize_or(glam::Vec3::Z);
            if i == 0 || col.max_element() > 1e-4 {
                state.char_light_pool.set_parallel(i, dir, col);
            }
            if col.max_element() > 1e-4 {
                bg_parallels[i] = sh2_renderer::light::ParallelLightParams {
                    direction: dir.to_array(),
                    color: (col * sh2_renderer::light::CHARACTER_POOL_LINEAR_SCALE).to_array(),
                    enabled: true,
                };
            }
        }
        for (i, pt) in env.active_point_lights().iter().take(4).enumerate() {
            let col = glam::Vec3::from_array(pt.color);
            // Allow `far_dist == near_dist > 0` (e.g. SH2:EE `rr83` `500.0 == 500.0`);
            // `compute_ps2_falloff_params` guards `denom.abs() < 1e-4` safely.
            if col.max_element() > 1e-4 && pt.far_dist > 0.0 && pt.far_dist >= pt.near_dist {
                state.char_light_pool.set_point(
                    3 + i,
                    glam::Vec3::from_array(pt.position),
                    col,
                    pt.near_dist,
                    pt.far_dist,
                );
            }
        }
        // Unpack `DrawEnvData +0x06` (`fake_point_light_count`, `SLUS_202.28` `0x00130d20:1085-1093`,
        // `sh2pc.exe` `FUN_00508e40:6042-6060`) into character-only parallel slots `1..=2`
        // (`PS[12/16/17]`, `RU[15]`) without polluting BG `.map` `bg_parallels`.
        for (i, fpt) in env.active_fake_point_lights().iter().take(2).enumerate() {
            let col = glam::Vec3::from_array(fpt.color);
            if col.max_element() > 1e-4 && fpt.far_dist > 0.0 && fpt.far_dist >= fpt.near_dist {
                state.char_light_pool.set_fake_point(
                    1 + i,
                    glam::Vec3::from_array(fpt.position),
                    col,
                    fpt.near_dist,
                    fpt.far_dist,
                );
            }
        }
        state.char_light_pool.set_reflection(
            7,
            glam::Vec3::from_array(env.directional_lights[0].direction),
            refl_color,
        );
    } else {
        state
            .char_light_pool
            .set_parallel(0, glam::Vec3::Z, glam::Vec3::ZERO);
        state
            .char_light_pool
            .set_reflection(7, light_dir, refl_color);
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
    let sh2ee_room_id = {
        let rn = u32::from(sh2_core::campaign::room_name::room_name_for_stage_pos(
            state.sim_core.scenario.current_stage,
            state.sim_core.scenario.player_position.to_array(),
        ));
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

    if spot_active {
        // Exact `SLUS_202.28` `DrawEnvData.flashlight_color` (`SetupDrawEnvData` `0x00251370:305`)
        // + `Calculate_Jms_Spot` (`0x0028e940:402-404`) + `sh2pc.exe` `FUN_0047a420` (`0x0047a420:8121`).
        let spot_color = glam::Vec3::from_array(sh2_core::lighting::evaluate_ps2_flashlight_rgb(
            draw_env.as_ref(),
            spot_gain,
            lighting_profile,
        ));
        match transition_mode {
            sh2_core::lighting::SpotLightTransitionMode::Point => {
                // `Patches/LightingTransition.cpp:35-72` (`sh2pc.exe` `0x0050D6F0`):
                // emit slot 8 as Point (`2`) instead of Spot (`3`) in smooth-transition rooms.
                state.char_light_pool.set_point(
                    8,
                    spot_pos,
                    spot_color,
                    sh2_renderer::light::PS2_DEFAULT_FLASHLIGHT_NEAR_MM,
                    sh2_renderer::light::PS2_DEFAULT_FLASHLIGHT_FAR_MM,
                );
            }
            sh2_core::lighting::SpotLightTransitionMode::Spot => {
                state.char_light_pool.set_spot(
                    8,
                    spot_pos,
                    light_dir,
                    spot_color,
                    outer_cos,
                    (
                        sh2_renderer::light::PS2_DEFAULT_FLASHLIGHT_NEAR_MM,
                        sh2_renderer::light::PS2_DEFAULT_FLASHLIGHT_FAR_MM,
                    ),
                );
            }
        }
    } else if let Some(bg) = active_bg_spot {
        // Retail `sh2pc.exe` `FUN_0047a420` (`0x0047a420:8121`) + `EnhancedFlashlight.cpp:38-76`:
        // BG spotlights are unattenuated (`[7, 7, 7]` in `ap30`), NOT scaled by `0.3x` (`SH2-412`).
        let bg_color = glam::Vec3::from_array(bg.color);
        match transition_mode {
            sh2_core::lighting::SpotLightTransitionMode::Point => {
                state.char_light_pool.set_point(
                    8,
                    glam::Vec3::from_array(bg.position),
                    bg_color,
                    bg.near_dist,
                    bg.far_dist,
                );
            }
            sh2_core::lighting::SpotLightTransitionMode::Spot => {
                state.char_light_pool.set_spot(
                    8,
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
