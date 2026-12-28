//! Gameplay `SpotlightUniforms` assembly across PS2 flashlight ON, daytime 3-parallel,
//! dark-room BG fake spotlight, and dark-room flashlight OFF branches (`SH2-93`, `SH2-103`, `SH2-256`).

use crate::state::AppState;
use sh2_renderer::light::SpotlightUniforms;

use super::character_pool::sync_flashlight_and_character_pool;

/// Context resolved in `lighting/mod.rs` for assembling gameplay `SpotlightUniforms`.
pub(super) struct GameplaySpotlightContext {
    pub spot_pos: glam::Vec3,
    pub light_dir: glam::Vec3,
    pub ambient_tint: [f32; 4],
    pub room_num: u16,
    pub draw_env: Option<sh2_core::lighting::DrawEnvData>,
    pub outer_cos: f32,
    pub packed_map_id: Option<u32>,
    pub world_color_rgb: Option<[u8; 3]>,
    pub is_dark_room: bool,
    pub base_amb_scale: f32,
}

/// Evaluates `CharacterLightPool`, PS2 room darkness, and SH2:EE flashlight reflections to
/// construct the final gameplay [`SpotlightUniforms`].
pub(super) fn build_gameplay_spotlight_uniforms(
    state: &mut AppState,
    alpha: f32,
    ctx: GameplaySpotlightContext,
) -> SpotlightUniforms {
    let pool = sync_flashlight_and_character_pool(
        state,
        alpha,
        ctx.spot_pos,
        ctx.light_dir,
        ctx.room_num,
        ctx.draw_env,
        ctx.outer_cos,
        ctx.packed_map_id,
        ctx.is_dark_room,
    );

    let room_code = state.sim_core.scenario.current_room.as_str();
    let chapter = match state.sim_core.scenario.scenario {
        sh2_core::scenario::ScenarioKind::LetterFromSilentHeaven => {
            sh2_core::lighting::ShadowChapter::MainScenario
        }
        sh2_core::scenario::ScenarioKind::BornFromAWish => {
            sh2_core::lighting::ShadowChapter::BornFromAWish
        }
    };
    let video = &state.menu_ctrl.options_menu.original_config.video;

    let darkness =
        sh2_core::lighting::evaluate_room_darkness(&sh2_core::lighting::RoomDarknessInput {
            packed_map_id: ctx.packed_map_id,
            room_id: sh2_core::lighting::darkness_room_id_from_code(room_code),
            chapter,
            is_dark_room: ctx.is_dark_room,
            has_flashlight: pool.has_flashlight,
            flashlight_on: pool.spot_active,
            flag_625_set: state.sim_core.scenario.has_flag(u32::from(
                sh2_core::lighting::FLAG_WOODSIDE_FLASHLIGHT_PICKUP,
            )),
            world_color_rgb: ctx.world_color_rgb,
            lighting_profile: video.lighting_profile,
        });

    // Scale PS2 DrawEnvData.ambient (0.15..0.90) by authentic `0.5 + 0.25 * s_flash_level`
    // (`sh2pc.exe` `0x47a090..0x47a18b`), keeping sunlit rooms naturally lit.
    let modulated_ambient = if ctx.is_dark_room {
        ctx.base_amb_scale * darkness.ambient_scale
    } else {
        ctx.base_amb_scale
    };

    // In dark rooms with flashlight OFF, retail PC `sh2pc.exe` `FUN_0050ab80` (`0x0050b054..0x0050b0c0`)
    // drives `s_flash_level` (`0x0089ffc0`) from `FUN_0050a3c0` (`0.0`/`0.3`/`0.75`/`1.0`) and
    // scales it by `8.0f` (`DAT_008a0038`) in `ru41`/`ru45`/`ru49`/`ru57`, ramping linearly over
    // 450 ticks (`DAT_0089ff90 = 0x1c2`) after turning the flashlight off (`SH2-436`).
    // Under `LightingProfile::Ps2Authentic`, preserve `SLUS_202.28` `JmsSpotManager::dark_trim_factor`
    // verbatim (`0x0028eaf0`).
    let effective_dark_trim = if !pool.spot_active
        && ctx.is_dark_room
        && !matches!(
            video.lighting_profile,
            sh2_core::config::LightingProfile::Ps2Authentic
        ) {
        let ramp_ratio = if state.jms_spot_man.dark_ramp_step == 0
            || state.jms_spot_man.dark_ramp_count > state.jms_spot_man.dark_ramp_max
        {
            1.0
        } else {
            f32::from(state.jms_spot_man.dark_ramp_count)
                / f32::from(state.jms_spot_man.dark_ramp_max.max(1))
        };
        darkness.flash_level * ramp_ratio
    } else {
        pool.dark_trim
    };

    let mut u = if pool.spot_active {
        // Flashlight ON (including 30-frame turn-on ramp, 6-frame turn-off ramp, and LCG flicker):
        // 1-spot + 2-parallel (`sh2gfw_setsp1para2LGT_blk` @ 0x0017ddd0, `Calculate_Jms_Spot` @ 0x0028e940,
        // `sh2pc.exe` `FUN_0047a420` @ 0x0047a420 & `FUN_005b3b00` @ 0x005b3b00).
        let fl_rgb = sh2_core::lighting::evaluate_ps2_flashlight_rgb(
            ctx.draw_env.as_ref(),
            pool.spot_gain,
            video.lighting_profile,
        );
        let mut u = SpotlightUniforms {
            position: [ctx.spot_pos.x, ctx.spot_pos.y, ctx.spot_pos.z, 1.0],
            direction_inner: [
                ctx.light_dir.x,
                ctx.light_dir.y,
                ctx.light_dir.z,
                sh2_core::lighting::PS2_FLASHLIGHT_INNER_COS,
            ],
            color_outer: [fl_rgb[0], fl_rgb[1], fl_rgb[2], ctx.outer_cos],
            ambient_tint: [
                ctx.ambient_tint[0],
                ctx.ambient_tint[1],
                ctx.ambient_tint[2],
                modulated_ambient,
            ],
            fill_and_range: [
                darkness.camera_fill_k,
                darkness.flashlight_reach_mm,
                darkness.flash_level,
                0.0,
            ],
            ..Default::default()
        };
        u.set_parallel_lights(&pool.aux_parallels);
        // `SLUS_202.28` `sh2gfw_LightSet_ForBG` (`0x0017daf0`): BG `.map` geometry only uses
        // 1 spot + 2 parallels or 3 parallels; `sh2gfw_Get_DemoPointLight` (`0x0017d680`) and
        // `CharacterLightPool` (`CalcInfluence` `0x001269b0`) are character-only (`SH2-257`).
        u.set_ps2_falloff(
            sh2_renderer::light::PS2_DEFAULT_FLASHLIGHT_NEAR_MM,
            darkness.flashlight_reach_mm,
            false,
        );
        u.set_primary_spot_prescaled_2x(true);
        u.set_gun_and_dark_trim(pool.gun_light, pool.dark_trim, ctx.is_dark_room);
        u.set_reflection(
            pool.refl_dir.to_array(),
            state.char_light_pool.reflection_brightness(),
            state.char_light_pool.reflection_color().to_array(),
            pool.env_alpha_u8,
        );
        u
    } else if !ctx.is_dark_room {
        // Daytime / lit room (`sh2gfw_Get_NightOrDay() == 0`): 3-parallel directional lights
        // (`sh2gfw_setparal3LGT_blk` @ `SLUS_202.28` `0x0017d7f0`), sourced from `parallel_nlm` / `parallel_lcm`.
        let (dir, color) = if pool.pool_parallels[0].enabled {
            let d = glam::Vec3::from_array(pool.pool_parallels[0].direction)
                .normalize_or(glam::Vec3::new(0.0, 1.0, 0.0));
            (
                d,
                [
                    pool.pool_parallels[0].color[0],
                    pool.pool_parallels[0].color[1],
                    pool.pool_parallels[0].color[2],
                    -1.0,
                ],
            )
        } else {
            (glam::Vec3::new(0.0, 1.0, 0.0), [0.0, 0.0, 0.0, -1.0])
        };
        let far_pos = ctx.spot_pos - dir * 50_000.0;
        let mut u = SpotlightUniforms {
            position: [far_pos.x, far_pos.y, far_pos.z, 0.0],
            direction_inner: [dir.x, dir.y, dir.z, -1.0],
            color_outer: color,
            ambient_tint: [
                ctx.ambient_tint[0],
                ctx.ambient_tint[1],
                ctx.ambient_tint[2],
                modulated_ambient,
            ],
            fill_and_range: [0.0, 1_000_000.0, darkness.flash_level, 0.0],
            ..Default::default()
        };
        u.set_parallel_lights(&pool.aux_parallels);
        u.set_gun_and_dark_trim(pool.gun_light, pool.dark_trim, false);
        u.set_reflection(
            pool.refl_dir.to_array(),
            state.char_light_pool.reflection_brightness(),
            state.char_light_pool.reflection_color().to_array(),
            pool.env_alpha_u8,
        );
        u
    } else if let Some(bg) = pool.active_bg_spot {
        // Dark room, James's Flashlight OFF, BG fake spotlight ON (`sh2gde_CheckSpot_JmsOrBG`
        // `0x00175700`, `sh2pc.exe` `0x0059bae0` Room 205 `ap30` glowing dress beam at
        // `[-20000, -720, 20000]` mm + permanent `ru05`/`ru09` spotlights `0x0047c910`).
        // Retail `sh2pc.exe` `FUN_0047a420` (`0x0047a420:8121`) + `EnhancedFlashlight.cpp:38-76`:
        // BG spotlights use `4.0f` (`0.25` in `geometry.wgsl`), NOT James's `1.2/4.0 = 0.3x`
        // `PS2_FLASHLIGHT_COLOR_SCALE` (`SH2-412`).
        let bg_outer = bg.cos_outer;
        let bg_inner = sh2_core::lighting::PS2_FLASHLIGHT_INNER_COS;
        let mut u = SpotlightUniforms {
            position: [bg.position[0], bg.position[1], bg.position[2], 1.0],
            direction_inner: [bg.direction[0], bg.direction[1], bg.direction[2], bg_inner],
            color_outer: [bg.color[0], bg.color[1], bg.color[2], bg_outer],
            ambient_tint: [
                ctx.ambient_tint[0],
                ctx.ambient_tint[1],
                ctx.ambient_tint[2],
                modulated_ambient,
            ],
            fill_and_range: [
                darkness.camera_fill_k,
                bg.far_dist,
                darkness.flash_level,
                0.0,
            ],
            ..Default::default()
        };
        u.set_parallel_lights(&pool.aux_parallels);
        u.set_ps2_falloff(bg.near_dist, bg.far_dist, false);
        u.set_gun_and_dark_trim(pool.gun_light, effective_dark_trim, true);
        u.set_reflection(
            pool.refl_dir.to_array(),
            state.char_light_pool.reflection_brightness(),
            state.char_light_pool.reflection_color().to_array(),
            pool.env_alpha_u8,
        );
        u
    } else {
        // Dark room, Flashlight OFF: spotlight is OFF (`[0, 0, 0]`), while dark rooms receive
        // authentic `s_flash_level` ambient modulation, `DARK_Hosei` trim, and aux parallels.
        let mut u = SpotlightUniforms {
            position: [ctx.spot_pos.x, ctx.spot_pos.y, ctx.spot_pos.z, 1.0],
            direction_inner: [
                ctx.light_dir.x,
                ctx.light_dir.y,
                ctx.light_dir.z,
                sh2_core::lighting::PS2_FLASHLIGHT_INNER_COS,
            ],
            color_outer: [0.0, 0.0, 0.0, ctx.outer_cos],
            ambient_tint: [
                ctx.ambient_tint[0],
                ctx.ambient_tint[1],
                ctx.ambient_tint[2],
                modulated_ambient,
            ],
            fill_and_range: [
                darkness.camera_fill_k,
                darkness.flashlight_reach_mm,
                darkness.flash_level,
                0.0,
            ],
            ..Default::default()
        };
        u.set_parallel_lights(&pool.aux_parallels);
        u.set_gun_and_dark_trim(pool.gun_light, effective_dark_trim, true);
        u.set_reflection(
            pool.refl_dir.to_array(),
            state.char_light_pool.reflection_brightness(),
            state.char_light_pool.reflection_color().to_array(),
            pool.env_alpha_u8,
        );
        u
    };

    if let Some(ref env) = ctx.draw_env {
        u.set_draw_env_constants(
            env,
            pool.gun_light,
            effective_dark_trim,
            ctx.is_dark_room,
            video.lighting_profile,
        );
    }

    // SH2:EE grimy window & hospital glass door flashlight specular glint (`SH2-103`, `SH2-256`).
    // Strictly gated on `enable_sh2ee_world_fixes`, non-Vanilla texture quality, and detected `sh2e/`.
    static HAS_SH2E_DIR: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    let has_sh2e_dir =
        *HAS_SH2E_DIR.get_or_init(|| sh2_assets::AssetPathResolver::resolve().sh2e_dir.is_some());
    let enable_sh2ee_fl_refl = state
        .menu_ctrl
        .options_menu
        .original_config
        .game
        .enable_sh2ee_world_fixes
        && video.texture_quality != sh2_core::config::WorldTextureQuality::OriginalPs2
        && has_sh2e_dir;
    let ps2_room_id = sh2_core::fog::room_id_from_stage_code(room_code);
    let brightness_red = if pool.spot_active {
        sh2_renderer::light::HOSPITAL_DOOR_BRIGHTNESS_DIVISOR * pool.spot_gain
    } else {
        0.0
    };
    u.set_flashlight_reflection(
        enable_sh2ee_fl_refl,
        ps2_room_id,
        ctx.world_color_rgb.unwrap_or([0, 0, 0]),
        brightness_red,
    );
    #[cfg(feature = "dev-tools")]
    if state.rosetta_tuner.is_effective(state.dev_console.enabled) {
        let rt = &state.rosetta_tuner;
        if let Some(amb) = rt.ambifog.ambient_scale {
            u.ambient_tint[3] = amb;
        }
        if let Some([r, g, b]) = rt.spot_light.color_rgb {
            u.color_outer[0] = r;
            u.color_outer[1] = g;
            u.color_outer[2] = b;
        }
        if let Some(outer_cos) = rt.spot_light.outer_cos() {
            u.color_outer[3] = outer_cos;
        }
        if let Some(range) = rt.spot_light.range_mm {
            u.fill_and_range[1] = range;
        }
        if rt.spot_light.spot_near_mm.is_some() || rt.spot_light.spot_far_mm.is_some() {
            let near = rt
                .spot_light
                .spot_near_mm
                .unwrap_or(sh2_renderer::light::PS2_DEFAULT_FLASHLIGHT_NEAR_MM);
            let far = rt
                .spot_light
                .spot_far_mm
                .unwrap_or(u.fill_and_range[1])
                .max(near + 50.0);
            u.set_ps2_falloff(near, far, false);
        }
    }
    u
}
