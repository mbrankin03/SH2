//! Active `.dds` cutscene `SpotlightUniforms` and `CharacterLightPool` assembly (`SH2-93`, `SH2-356`,
//! `SH2-407`, `SH2-412`).

use crate::state::AppState;

/// Snapshot of the active locking `DramaDemo` session captured before assembling cutscene lights.
pub(super) struct ActiveDemoLightSnapshot {
    pub stage_name: &'static str,
    pub ambient_tint: [f32; 4],
    pub cam_eye: glam::Vec3,
    pub actor_pos: glam::Vec3,
    pub flashlight_suppressed: bool,
    pub demo_lights: Vec<sh2_assets::formats::demo::DemoLightState>,
    pub demo_id: u32,
    pub scene_frame: f32,
    pub angela_z_mm: f32,
    pub cached_james_chest_light: Option<(glam::Vec3, glam::Vec3)>,
}

/// Assembles `SpotlightUniforms` and uploads the cutscene `CharacterLightPool` for an active
/// `.dds` drama demo (`SLUS_202.28` `sh2gfw_LightSet_ForBG` `0x0017daf0`, `sh2pc.exe`
/// `FUN_0047a090` `0x0047a090`, `FUN_0047a420` `0x0047a420`).
#[allow(clippy::too_many_arguments)]
pub(super) fn build_cutscene_spotlight_uniforms(
    state: &mut AppState,
    snapshot: ActiveDemoLightSnapshot,
    effective_room_code: &str,
    draw_env: Option<&sh2_core::lighting::DrawEnvData>,
    packed_map_id: Option<u32>,
    world_color_rgb: Option<[u8; 3]>,
    is_dark_room: bool,
    base_amb_scale: f32,
    spot_pos: glam::Vec3,
    light_dir: glam::Vec3,
    outer_cos: f32,
) -> sh2_renderer::light::SpotlightUniforms {
    let video = &state.menu_ctrl.options_menu.original_config.video;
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
    let jms_flashlight_on = is_dark_room
        && !snapshot.flashlight_suppressed
        && has_flashlight
        && state.sim_core.scenario.flashlight_on;
    // Pass `flashlight_on: jms_flashlight_on` only (NOT `has_visible_demo_spot || jms_flashlight_on`)
    // so `.dds` cutscene spotlights (e.g. `ru25` `red_taiketsu`) do not zero `s_flash_level`
    // (`0x0050a3c0` `0xd0019 = 0.75f`) / `dark_trim` in `FUN_0047a090` (`0x0047a090`, `SH2-412`).
    let darkness =
        sh2_core::lighting::evaluate_room_darkness(&sh2_core::lighting::RoomDarknessInput {
            packed_map_id,
            room_id: sh2_core::lighting::darkness_room_id_from_code(effective_room_code),
            chapter,
            is_dark_room,
            has_flashlight,
            flashlight_on: jms_flashlight_on,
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
        let (fl_pos, fl_dir) = snapshot
            .cached_james_chest_light
            .unwrap_or((spot_pos, light_dir));
        let fl_rgb =
            sh2_core::lighting::evaluate_ps2_flashlight_rgb(draw_env, 1.0, video.lighting_profile);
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
            draw_env,
            demo_lights: &snapshot.demo_lights,
            ambient_tint: snapshot.ambient_tint,
            base_amb_scale: cutscene_amb_scale,
            is_dark_room,
            cam_eye: snapshot.cam_eye,
            actor_pos: snapshot.actor_pos,
            flashlight_suppressed: snapshot.flashlight_suppressed,
            dark_trim: darkness.flash_level,
        },
        jms_flashlight.as_ref(),
        gun_light,
        video.lighting_profile,
    );
    // Upload the active cutscene `CharacterLightPool` (`is_cutscene = true`) with BFWA/room
    // context so skeletal actors use the cutscene stage's `DrawEnvData` + `.dds` lights +
    // `fake_point_lights` / `fake_spot_lights` (`SH2-407`, `SH2-439`).
    state.char_light_pool.frame_ctx.has_flashlight = has_flashlight;
    state.char_light_pool.frame_ctx.is_bfw_maria = state.active_maria;
    state.char_light_pool.frame_ctx.room_name_id =
        sh2_core::campaign::room_name::room_name_for_stage_pos(
            state.sim_core.scenario.current_stage,
            state.sim_core.scenario.player_position.to_array(),
        );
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
}
