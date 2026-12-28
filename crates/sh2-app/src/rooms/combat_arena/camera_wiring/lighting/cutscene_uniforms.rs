//! Active `.dds` cutscene `SpotlightUniforms` and `CharacterLightPool` assembly (`SH2-93`, `SH2-356`,
//! `SH2-407`, `SH2-412`).

use super::gameplay_uniforms::{apply_lighting_profile_mat1_flag, resolve_effective_dark_trim};
use crate::state::AppState;

/// Advances `sh2_JmsSpot_Man` (`SLUS_202.28` `Programed_Light_Set` `0x0028eaf0`, `sh2pc.exe`
/// `FUN_0050ab80` `0x0050ab80`) during an active `.dds` cutscene so `s_flash_level` /
/// `dark_ramp_count` (`0..=450` at 30 Hz) progresses continuously across cutscene entry and exit.
///
/// When `has_parallel_demo_light` is `true` (`sh2gfw_Check_ParallelDemoLight(1) != 0`) and the
/// flashlight is OFF, preserves `dark_ramp_step`/`dark_ramp_count`/`dark_trim_factor` per
/// `0x0028eaf0:501` & `0x0050ab80:7212`.
pub(super) fn step_cutscene_jms_spot_man(
    jms_spot_man: &mut sh2_renderer::light::JmsSpotManager,
    ps2_draw_tick_30hz: u64,
    is_dark_room: bool,
    has_flashlight: bool,
    jms_flashlight_on: bool,
    has_parallel_demo_light: bool,
    packed_map_id: u32,
) {
    if jms_flashlight_on && !jms_spot_man.spot_on {
        jms_spot_man.turn_on();
    } else if !jms_flashlight_on && jms_spot_man.spot_on && jms_spot_man.ramp_step >= 0 {
        jms_spot_man.turn_off();
    }
    let saved_dark_ramp = (has_parallel_demo_light && !jms_spot_man.spot_on).then_some((
        jms_spot_man.dark_ramp_step,
        jms_spot_man.dark_ramp_count,
        jms_spot_man.dark_trim_factor,
    ));
    jms_spot_man.tick_at_sim_tick(
        ps2_draw_tick_30hz,
        is_dark_room,
        has_flashlight,
        packed_map_id,
    );
    if let Some((step, count, trim)) = saved_dark_ramp {
        jms_spot_man.dark_ramp_step = step;
        jms_spot_man.dark_ramp_count = count;
        jms_spot_man.dark_trim_factor = trim;
    }
}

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
    let has_parallel_demo_light = snapshot.demo_lights.iter().any(|dl| {
        dl.kind == sh2_assets::formats::demo::DemoLightKind::Directional
            && dl.color.iter().any(|&c| c > 1e-4)
    });
    let ps2_draw_tick_30hz = state.sim_core.tick_counter / 2;
    step_cutscene_jms_spot_man(
        &mut state.jms_spot_man,
        ps2_draw_tick_30hz,
        is_dark_room,
        has_flashlight,
        jms_flashlight_on,
        has_parallel_demo_light,
        packed_map_id.unwrap_or(0),
    );
    let spot_active = state.jms_spot_man.spot_on;
    let spot_gain = state.jms_spot_man.normalized_spot_intensity();
    // Pass `flashlight_on: spot_active` (NOT `has_visible_demo_spot || spot_active`)
    // so `.dds` cutscene spotlights (e.g. `ru25` `red_taiketsu`) do not zero `s_flash_level`
    // (`0x0050a3c0` `0xd0019 = 0.75f`) / `dark_trim` in `FUN_0047a090` (`0x0047a090`, `SH2-412`).
    let darkness =
        sh2_core::lighting::evaluate_room_darkness(&sh2_core::lighting::RoomDarknessInput {
            packed_map_id,
            room_id: sh2_core::lighting::darkness_room_id_from_code(effective_room_code),
            chapter,
            is_dark_room,
            has_flashlight,
            flashlight_on: spot_active,
            flag_625_set: state.sim_core.scenario.has_flag(u32::from(
                sh2_core::lighting::FLAG_WOODSIDE_FLASHLIGHT_PICKUP,
            )),
            world_color_rgb,
            lighting_profile: video.lighting_profile,
        });
    let effective_dark_trim = resolve_effective_dark_trim(
        &state.jms_spot_man,
        is_dark_room,
        spot_active,
        darkness.flash_level,
        video.lighting_profile,
    );
    let cutscene_amb_scale = if is_dark_room {
        base_amb_scale * darkness.ambient_scale
    } else {
        base_amb_scale
    };
    let jms_flashlight = if spot_active && !snapshot.flashlight_suppressed {
        let (fl_pos, fl_dir) = snapshot
            .cached_james_chest_light
            .unwrap_or((spot_pos, light_dir));
        let fl_rgb = sh2_core::lighting::evaluate_ps2_flashlight_rgb(
            draw_env,
            spot_gain,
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
            draw_env,
            demo_lights: &snapshot.demo_lights,
            ambient_tint: snapshot.ambient_tint,
            base_amb_scale: cutscene_amb_scale,
            is_dark_room,
            cam_eye: snapshot.cam_eye,
            actor_pos: snapshot.actor_pos,
            flashlight_suppressed: snapshot.flashlight_suppressed,
            dark_trim: effective_dark_trim,
        },
        jms_flashlight.as_ref(),
        gun_light,
        video.lighting_profile,
    );
    apply_lighting_profile_mat1_flag(&mut u, video.lighting_profile);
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
        let ramp_ratio = if darkness.flash_level > 1e-6 {
            (effective_dark_trim / darkness.flash_level).clamp(0.0, 1.0)
        } else {
            0.0
        };
        u.fill_and_range[0] = darkness.camera_fill_k * ramp_ratio;
        u.fill_and_range[2] = effective_dark_trim;
    }
    u
}

#[cfg(test)]
mod tests {
    use super::step_cutscene_jms_spot_man;
    use crate::rooms::combat_arena::camera_wiring::lighting::gameplay_uniforms::resolve_effective_dark_trim;
    use sh2_core::config::LightingProfile;
    use sh2_renderer::light::JmsSpotManager;

    #[test]
    fn sh2_443_cutscene_entry_and_exit_dark_trim_ramp_continuity() {
        let mut spot = JmsSpotManager::new();
        // Gameplay in dark room with flashlight steady ON (`0x0028eaf0` / `0x0050ab80`).
        spot.force_on();
        spot.tick_at_sim_tick(10, true, true, 0);
        assert!(spot.spot_on);
        assert_eq!(spot.ramp_step, 0);
        assert_eq!(
            resolve_effective_dark_trim(
                &spot,
                true,
                spot.spot_on,
                0.3,
                LightingProfile::EnhancedEdition
            ),
            0.0
        );

        // Enter cutscene that suppresses flashlight (`flashlight_suppressed = true`, no parallel
        // demo light): 6-tick turn-off ramp (ticks 11..16) -> `true_off()` starts 450-tick ramp!
        for t in 11..=16 {
            step_cutscene_jms_spot_man(&mut spot, t, true, true, false, false, 0);
        }
        assert!(!spot.spot_on, "flashlight must finish 6-tick turn-off ramp");
        assert_eq!(spot.dark_ramp_step, 1);

        // Mid-cutscene (after 90 ticks = 3.0s of 15.0s ramp): NO instantaneous snap to 0.3!
        for t in 17..=106 {
            step_cutscene_jms_spot_man(&mut spot, t, true, true, false, false, 0);
        }
        let mid_ps2 = resolve_effective_dark_trim(
            &spot,
            true,
            spot.spot_on,
            0.3,
            LightingProfile::Ps2Authentic,
        );
        let mid_ee = resolve_effective_dark_trim(
            &spot,
            true,
            spot.spot_on,
            0.3,
            LightingProfile::EnhancedEdition,
        );
        assert!(
            (mid_ps2 - 0.3 * (90.0 / 450.0)).abs() < 1e-3,
            "PS2 dark_trim must ramp linearly during cutscene: got {mid_ps2}"
        );
        assert!(
            (mid_ee - 0.3 * (90.0 / 450.0)).abs() < 1e-3,
            "EE dark_trim must ramp linearly during cutscene: got {mid_ee}"
        );

        // Exit cutscene into gameplay (tick 107): gameplay continues smoothly from tick 90 -> 91
        // with zero discontinuity.
        spot.tick_at_sim_tick(107, true, true, 0);
        let exit_ps2 = resolve_effective_dark_trim(
            &spot,
            true,
            spot.spot_on,
            0.3,
            LightingProfile::Ps2Authentic,
        );
        assert!(
            exit_ps2 > mid_ps2 && (exit_ps2 - mid_ps2) < 0.002,
            "cutscene exit must continue ramp continuously: {mid_ps2} -> {exit_ps2}"
        );
    }

    #[test]
    fn sh2_443_cutscene_parallel_demo_light_freezes_dark_ramp_matching_ps2_pc() {
        let mut spot = JmsSpotManager::new();
        spot.force_on();
        spot.tick_at_sim_tick(1, true, true, 0);
        // Turn off and advance 30 ticks into the 450-tick dark ramp.
        spot.turn_off();
        for t in 2..=37 {
            spot.tick_at_sim_tick(t, true, true, 0);
        }
        assert!(!spot.spot_on);
        let frozen_count = spot.dark_ramp_count;
        let frozen_trim = spot.dark_trim_factor;
        assert!(frozen_count > 0 && frozen_trim > 0.0);

        // While a `.dds` parallel demo light is active (`sh2gfw_Check_ParallelDemoLight(1) != 0`),
        // `0x0028eaf0:501` & `0x0050ab80:7212` bypass dark-ramp progression.
        for t in 38..=68 {
            step_cutscene_jms_spot_man(&mut spot, t, true, true, false, true, 0);
        }
        assert_eq!(spot.dark_ramp_count, frozen_count);
        assert_eq!(spot.dark_trim_factor, frozen_trim);
    }
}
