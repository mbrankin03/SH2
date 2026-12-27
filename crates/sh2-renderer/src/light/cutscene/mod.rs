//! 1:1 PS2 cutscene (`DramaDemoMain`) + room `DrawEnvData` multi-light uniform builder.
//!
//! Combines `DrawEnvData` room lights with active `.dds` cutscene dynamic lights using the
//! exact 12-slot [`CharacterLightPool`] layering from `SLUS_202.28`:
//! - `Event/demoview.c` `DramaDemoMain` (`0x001b0f00` lines 444–551):
//!   - Point lights -> `sh2gfw_Set_DemoPointLight` (`0x0017d600`, up to 3 slots)
//!   - Spot lights -> `sh2gfw_Set_SpotLight` (`0x0017d750`)
//!   - Infinite/directional lights -> `sh2gfw_Set_PallarelLight` (`0x0017d3c0`, slots `1..=2`, `dir = -normalize(pos)`)
//! - `Chacter_Draw/sh2gfw_model_light.c` `sh2gfw_set_CommonCharacterLight` (`0x00130d20` lines 982–1125):
//!   - Populates room `DrawEnvData` directional (`0..3`) and point (`3..7`) lights first, then overlays
//!     `.dds` parallel lights on slots `1..=2` and appends up to 3 `.dds` demo point lights.
//! - `GFW/sh2gfw_LightSet.c` `sh2gfw_LightSet_ForBG` (`0x0017daf0` lines 493–534) &
//!   `sh2gfw_Store_SpotLight` (`0x0017dcd0` lines 541–565):
//!   - Lit rooms (`sh2gfw_Get_NightOrDay() == 0`) use `Parallel3` (`sh2gfw_setparal3LGT_blk` `0x0017d7f0`).
//!   - Dark rooms (`sh2gfw_Get_NightOrDay() != 0`) use `Spot1Parallel2` (`sh2gfw_setsp1para2LGT_blk`
//!     `0x0017ddd0`) when a `.dds` spotlight is active **or** when James's pocket flashlight is ON
//!     (`sh2gfw_Check_JmsSpotOnOff() != 0 && LightSpotOnOffCheck() != 0`, anchored via
//!     `shGetJamesLightPosOriginal` `0x0010f0c0`), otherwise `Parallel3`.

#[cfg(test)]
mod tests;

use glam::Vec3;
use sh2_assets::formats::demo::{DemoLightKind, DemoLightState};
use sh2_core::lighting::DrawEnvData;

use super::character_pool::{CharacterLightPool, CharacterLightType, MODEL3_LIGHT_ENV_RADIUS_MM};
use super::jms_spot::{BASE_REFLECTION_HIGHLIGHT_RGB, DAYTIME_REFLECTION_HIGHLIGHT_SCALE};
use super::uniforms::{
    compute_ps2_falloff_params, DemoPointLightParams, ParallelLightParams, SpotlightUniforms,
};
use crate::skeletal::ENVIRON_PACKET_RGB_U8;

/// Exact `SLUS_202.28` `sh2gfw_set_CommonCharacterLight` (`0x00130d20`, `sceVu0ScaleVector(0x3f800000, ...)`)
/// `1.0` scale for `DrawEnvData` / `CharacterLightPool` directional and point light colors.
/// (Background `.map` `VS[1..8]` applies `4.0 * 0.0625 = 0.25` in `pipeline.rs` per `sh2pc.exe` `FUN_0047a420:8121-8125`.)
pub const CHARACTER_POOL_LINEAR_SCALE: f32 = 1.0;

/// Maximum number of `.dds` demo point lights (`sh2gfw_Set_DemoPointLight` `0x0017d600`, 3 slots).
const MAX_DEMO_POINT_LIGHTS: usize = 3;

/// Maximum number of `.dds` demo directional lights overriding parallel slots `1..=2`
/// (`demoview.c` `0x001b0f00` line 548, `sh2gfw_Set_PallarelLight` `0x0017d3c0`).
const MAX_DEMO_PARALLEL_LIGHTS: usize = 2;

/// Inputs for evaluating 1:1 PS2 cutscene lighting (`DramaDemoMain` + `sh2gfw_set_CommonCharacterLight`).
#[derive(Debug, Clone, Copy)]
pub struct CutsceneLightInput<'a> {
    /// Active room `DrawEnvData` preset (`lookup_draw_env` + `apply_draw_env_fixes`), if resolved.
    pub draw_env: Option<&'a DrawEnvData>,
    /// Full `.dds` dynamic light slice (`DramaDemoPlayer::dds_lights`, preserving exact slot indices).
    pub demo_lights: &'a [DemoLightState],
    /// Atmospheric grading ambient tint `(R, G, B, scale)` from `DramaDemoPlayer::atmosphere`.
    pub ambient_tint: [f32; 4],
    /// Base room ambient scale derived from `DrawEnvData::ambient` (`(env_lum * 2.2).clamp(0.25, 2.2)`).
    pub base_amb_scale: f32,
    /// Whether the room is dark (`env_lum < 0.45`, matching `sh2gfw_Get_NightOrDay() != 0`).
    pub is_dark_room: bool,
    /// Active cutscene camera eye position in PS2 world mm.
    pub cam_eye: Vec3,
    /// Primary cutscene actor (or player) world position in PS2 world mm.
    pub actor_pos: Vec3,
    /// True during `CS_APT_RPT_CLOSET` (`demo_no == 14`, `ClosetCutscene.cpp:164`) when spotlight
    /// emission is explicitly suppressed.
    pub flashlight_suppressed: bool,
    /// Active dark-room `s_flash_level` (`sh2pc.exe` `FUN_0050a3c0` `0x0050a3c0` / `FUN_0050a3b0`,
    /// e.g. `0.75` in `ru25` `0x000d_0019` when James's flashlight is OFF, `0.0` in lit rooms or
    /// when James's flashlight is ON) forwarded to `FUN_0047a090` (`0x0047a090`, `SH2-412`).
    pub dark_trim: f32,
}

/// James's live chest-bone pocket flashlight (`SLUS_202.28` `sh2gfw_Store_SpotLight` `0x0017dcd0`
/// -> `shGetJamesLightPosOriginal` `0x0010f0c0`), used in dark-room cutscenes whenever no `.dds`
/// spotlight overrides it (`active_demo_spot.is_none()`) and the flashlight is ON.
#[derive(Debug, Clone, Copy)]
pub struct CutsceneJamesFlashlight {
    /// World-space pocket origin in PS2 mm (bone 3 + `(60.98, -78.37, 94.97)` mm).
    pub position: Vec3,
    /// Unit world-space beam direction from bone 3 forward.
    pub direction: Vec3,
    /// Linear PS2 flashlight RGB color (`evaluate_ps2_flashlight_rgb`).
    pub color_rgb: [f32; 3],
    /// Cosine of inner spotlight cone angle (`PS2_FLASHLIGHT_INNER_COS`).
    pub inner_cos: f32,
    /// Cosine of outer spotlight cone angle (`DrawEnvData::flashlight_outer_rad.cos()`).
    pub outer_cos: f32,
    /// PS2 linear distance attenuation near bound in mm (`PS2_DEFAULT_FLASHLIGHT_NEAR_MM`).
    pub near_mm: f32,
    /// PS2 linear distance attenuation far bound in mm (`flashlight_reach_mm`).
    pub far_mm: f32,
}

/// Builds 1:1 PS2 [`SpotlightUniforms`] for an active in-engine `.dds` cutscene by populating
/// `pool` with room `DrawEnvData` lights first and layering active `.dds` lights on top, matching
/// `sh2gfw_set_CommonCharacterLight` (`0x00130d20`) and `sh2gfw_LightSet_ForBG` (`0x0017daf0`).
pub fn build_cutscene_light_uniforms(
    pool: &mut CharacterLightPool,
    input: &CutsceneLightInput<'_>,
) -> SpotlightUniforms {
    build_cutscene_light_uniforms_with_extras(pool, input, None, 0.0)
}

/// Extended entry point for [`build_cutscene_light_uniforms`] that also accepts James's live
/// chest-bone pocket flashlight (`sh2gfw_Store_SpotLight` `0x0017dcd0` ->
/// `shGetJamesLightPosOriginal` `0x0010f0c0`) and active gunshot flash intensity
/// (`sh2gfw_Set_JmsGunLight` `0x0028e220` / `sh2gfw_Get_GunLight` `0x0028e290`), using strict
/// [`sh2_core::config::LightingProfile::Ps2Authentic`].
pub fn build_cutscene_light_uniforms_with_extras(
    pool: &mut CharacterLightPool,
    input: &CutsceneLightInput<'_>,
    james_flashlight: Option<&CutsceneJamesFlashlight>,
    gun_light: f32,
) -> SpotlightUniforms {
    build_cutscene_light_uniforms_with_profile(
        pool,
        input,
        james_flashlight,
        gun_light,
        sh2_core::config::LightingProfile::Ps2Authentic,
    )
}

/// Full entry point for cutscene lighting that honors the active user [`sh2_core::config::LightingProfile`]
/// alongside James's chest-bone pocket flashlight and gunshot flash intensity (`SH2-407`).
pub fn build_cutscene_light_uniforms_with_profile(
    pool: &mut CharacterLightPool,
    input: &CutsceneLightInput<'_>,
    james_flashlight: Option<&CutsceneJamesFlashlight>,
    gun_light: f32,
    lighting_profile: sh2_core::config::LightingProfile,
) -> SpotlightUniforms {
    let scaled_ambient_tint = [
        input.ambient_tint[0],
        input.ambient_tint[1],
        input.ambient_tint[2],
        input.ambient_tint[3] * input.base_amb_scale,
    ];

    // 1. Seed `CharacterLightPool` from room `DrawEnvData` (`sh2gfw_set_CommonCharacterLight` `0x00130d20`).
    // Note (`SH2-259`): `input.flashlight_suppressed` only suppresses `DemoLightKind::Spot` / pocket
    // flashlight — never early-return a zeroed `SpotlightUniforms`, because rooms like `bw01`
    // (`BW_DrawEnvData` `0x00363820`, `DramaDemo #25` `bp_edi_1`) still require `DrawEnvData`,
    // `.dds` point/parallel lights, and `set_draw_env_constants(...)`.
    pool.delete_all();
    let refl_scale = if input.is_dark_room {
        1.0
    } else {
        DAYTIME_REFLECTION_HIGHLIGHT_SCALE
    };
    let refl_color = Vec3::from_array(BASE_REFLECTION_HIGHLIGHT_RGB) * refl_scale;
    let view_dir = (input.cam_eye - input.actor_pos).normalize_or(Vec3::Z);

    let mut next_point_slot = 3usize;
    // Exact `SLUS_202.28` `sh2gfw_LightSet_ForBG` (`0x0017daf0:493-495`) & `Get_DemoOrPresetLight`
    // (`0x0017e1e0`): `.map` BG geometry ONLY uses preset `DrawEnvData.directional_lights[0..3]`
    // (after `para_num` suppression) plus `.dds` `DemoLightKind::Directional` overrides on slots
    // `1..=2` — never character-only `fake_point_lights` (`+0x06`, `0x00130d20:1085-1093`).
    let mut bg_parallels = [ParallelLightParams::default(); 3];
    if let Some(env) = input.draw_env {
        // Enforce `DrawEnvData +0x04` (`para_num`) directional light suppression
        // (`SLUS_202.28` `SetupDrawEnvData` `0x00251370:308-323`, `sh2pc.exe` `FUN_0047b990:9009-9032`):
        // `para_num == 1` (`ap72`, `ap84`, `ap199`) zeros `dir[2]`; `>= 2` zeros `dir[1..=2]`.
        // Always register slot 0 in `CharacterLightPool` (even when `[0; 3]`, matching
        // `sh2gfw_set_CommonCharacterLight` `0x00130d20:1012-1047`) so `update_parallels()` keeps
        // column 0 = `dir[0]` and never shifts `fpt[0]` in slot 1 into skipped column 0.
        for (i, dl) in env.directional_lights.iter().enumerate() {
            let col = Vec3::from_array(env.effective_directional_light_color(i));
            let dir = Vec3::from_array(dl.direction).normalize_or(Vec3::Z);
            if i == 0 || col.max_element() > 1e-4 {
                pool.set_parallel(i, dir, col);
            }
            if col.max_element() > 1e-4 {
                bg_parallels[i] = ParallelLightParams {
                    direction: dir.to_array(),
                    color: (col * CHARACTER_POOL_LINEAR_SCALE).to_array(),
                    enabled: true,
                };
            }
        }
        for pt in env.active_point_lights().iter().take(4) {
            let col = Vec3::from_array(pt.color);
            if col.max_element() > 1e-4 && pt.far_dist > pt.near_dist {
                pool.set_point(
                    next_point_slot,
                    Vec3::from_array(pt.position),
                    col,
                    pt.near_dist,
                    pt.far_dist,
                );
                next_point_slot += 1;
            }
        }
        // Unpack `DrawEnvData +0x06` (`fake_point_light_count`, `SLUS_202.28` `0x00130d20:1085-1093`,
        // `sh2pc.exe` `FUN_00508e40:6042-6060`) into character-only parallel slots `1..=2` before
        // `.dds` overrides without polluting BG `.map` `bg_parallels`.
        for (i, fpt) in env.active_fake_point_lights().iter().take(2).enumerate() {
            let col = Vec3::from_array(fpt.color);
            if col.max_element() > 1e-4 && fpt.far_dist > 0.0 && fpt.far_dist >= fpt.near_dist {
                pool.set_fake_point(
                    1 + i,
                    Vec3::from_array(fpt.position),
                    col,
                    fpt.near_dist,
                    fpt.far_dist,
                );
            }
        }
        pool.set_reflection(
            7,
            Vec3::from_array(env.directional_lights[0].direction),
            refl_color,
        );
    } else {
        pool.set_parallel(0, Vec3::Z, Vec3::ZERO);
        pool.set_reflection(7, view_dir, refl_color);
    }

    // 2. Layer `.dds` cutscene lights preserving exact `.dds` per-kind slot indices
    //    (`DramaDemoMain` `0x001b0f00` lines 444–551):
    //    - Point (`lVar5` in `0..3`) -> `sh2gfw_Set_DemoPointLight(..., lVar5, ...)` (`slots 8..11`)
    //    - Spot (`lVar5`) -> `sh2gfw_Set_SpotLight` (`Spot1Parallel2` in dark rooms)
    //    - Directional (`lVar5` in `0..2`) -> `sh2gfw_Set_PallarelLight(..., (int)lVar5 + 1)` (`slots 1..=2`)
    let mut demo_point_slot = 0usize;
    let mut demo_parallel_slot = 0usize;
    let mut active_demo_spot: Option<DemoLightState> = None;

    for &light in input.demo_lights {
        match light.kind {
            DemoLightKind::Point => {
                let slot_idx = demo_point_slot;
                demo_point_slot += 1;
                if !light.visible || slot_idx >= MAX_DEMO_POINT_LIGHTS {
                    continue;
                }
                let col = Vec3::from_array(light.color);
                if col.max_element() <= 1e-4 {
                    continue;
                }
                // `DramaDemoMain` (`0x001b0f00` lines 457–461) passes `decay[0]` (near) and `decay[1]` (far) directly.
                pool.set_point(
                    8 + slot_idx,
                    Vec3::from_array(light.position),
                    col,
                    light.decay[0],
                    light.decay[1],
                );
            }
            DemoLightKind::Spot => {
                if !input.flashlight_suppressed && light.visible && active_demo_spot.is_none() {
                    let col = Vec3::from_array(light.color);
                    if col.max_element() > 1e-4 {
                        active_demo_spot = Some(light);
                    }
                }
            }
            DemoLightKind::Directional => {
                let slot_idx = demo_parallel_slot;
                demo_parallel_slot += 1;
                if !light.visible || slot_idx >= MAX_DEMO_PARALLEL_LIGHTS {
                    continue;
                }
                let col = Vec3::from_array(light.color);
                if col.max_element() <= 1e-4 {
                    continue;
                }
                let dir = (-Vec3::from_array(light.position)).normalize_or(Vec3::Y);
                pool.set_parallel(1 + slot_idx, dir, col);
                bg_parallels[1 + slot_idx] = ParallelLightParams {
                    direction: dir.to_array(),
                    color: (col * CHARACTER_POOL_LINEAR_SCALE).to_array(),
                    enabled: true,
                };
            }
        }
    }

    // 3. Evaluate `CharacterLightPool` fake lights, parallel matrices & top-3 extra point lights
    pool.update_fake_lights(input.actor_pos);
    pool.update_parallels();
    pool.update_reflections(view_dir, Vec3::NEG_Y);
    pool.update_extras(MODEL3_LIGHT_ENV_RADIUS_MM, input.actor_pos);

    let pool_parallels = bg_parallels;
    let aux_parallels = [
        ParallelLightParams::default(),
        pool_parallels[1],
        pool_parallels[2],
    ];

    let mut extra_points = [DemoPointLightParams::default(); 3];
    let mut pt_out = 0usize;
    for i in 0..pool.valid_extra_count() {
        if pt_out >= extra_points.len() {
            break;
        }
        if let Some(entry) = pool.nth_valid_extra(i) {
            if entry.kind == CharacterLightType::Point {
                extra_points[pt_out] = DemoPointLightParams {
                    position: entry.world_pos.to_array(),
                    color: (entry.color * CHARACTER_POOL_LINEAR_SCALE).to_array(),
                    near_mm: entry.falloff_near_mm,
                    far_mm: entry.falloff_far_mm,
                    enabled: true,
                };
                pt_out += 1;
            }
        }
    }

    let nhm = pool.nhm();
    let nhm_half = Vec3::new(nhm.x_axis.z, nhm.y_axis.z, nhm.z_axis.z);
    let refl_dir = if nhm_half.length_squared() > 1e-4 {
        nhm_half.normalize()
    } else {
        view_dir
    };
    let env_alpha_u8 = (pool.reflection_brightness() * f32::from(ENVIRON_PACKET_RGB_U8))
        .round()
        .clamp(0.0, f32::from(ENVIRON_PACKET_RGB_U8)) as u8;

    // 4. Assemble final `SpotlightUniforms` matching `sh2gfw_LightSet_ForBG` (`0x0017daf0`)
    let mut primary_is_james_flashlight = false;
    let mut u = if input.is_dark_room {
        if let Some(spot) = active_demo_spot {
            let l_pos = Vec3::from_array(spot.position);
            let l_tgt = Vec3::from_array(spot.interest);
            let dir = (l_tgt - l_pos).normalize_or(Vec3::Z);
            // Exact `sh2pc.exe` `FUN_0047a420` (`0x0047a420:8136`) -> `FUN_005b3b00` (`0x005b3b00:1443`):
            // `param_2 = 0.0` -> `inner_cos = cos(0.0 * 0.5) = 1.0`,
            // `param_3 = FRAC_PI_2 - cos(spot.cone[0])` -> `outer_cos = cos((0.0 + param_3) * 0.5)`.
            // Prototype-vs-PC drift: `SLUS_202.28` `sh2gfw_Set_SpotLight` (`0x0017d750`) stores
            // `_DAT_00e1cb74 = shCosF(param_3)` directly for VU1 `-cos(outer)` (`0x0017ddd0:624`),
            // while retail PC feeds `FRAC_PI_2 - cos(param_3)` into `FUN_005b3b00` (`SH2-412`).
            let inner_cos = sh2_core::lighting::PS2_FLASHLIGHT_INNER_COS;
            let outer_cos =
                ((std::f32::consts::FRAC_PI_2 - spot.cone[0].cos()).max(0.0) * 0.5).cos();
            let near_mm = spot.decay[0];
            let far_mm = spot.decay[1];
            SpotlightUniforms {
                position: [l_pos.x, l_pos.y, l_pos.z, 1.0],
                direction_inner: [dir.x, dir.y, dir.z, inner_cos],
                color_outer: [
                    spot.color[0] * CHARACTER_POOL_LINEAR_SCALE,
                    spot.color[1] * CHARACTER_POOL_LINEAR_SCALE,
                    spot.color[2] * CHARACTER_POOL_LINEAR_SCALE,
                    outer_cos,
                ],
                ambient_tint: scaled_ambient_tint,
                fill_and_range: [0.0, far_mm, 0.0, 0.0],
                ps2_falloff_params: compute_ps2_falloff_params(near_mm, far_mm),
                ..Default::default()
            }
        } else if !input.flashlight_suppressed {
            if let Some(fl) = james_flashlight {
                primary_is_james_flashlight = true;
                let dir = fl.direction.normalize_or(Vec3::Z);
                SpotlightUniforms {
                    position: [fl.position.x, fl.position.y, fl.position.z, 1.0],
                    direction_inner: [dir.x, dir.y, dir.z, fl.inner_cos],
                    color_outer: [
                        fl.color_rgb[0],
                        fl.color_rgb[1],
                        fl.color_rgb[2],
                        fl.outer_cos,
                    ],
                    ambient_tint: scaled_ambient_tint,
                    fill_and_range: [0.0, fl.far_mm, 0.0, 0.0],
                    ps2_falloff_params: compute_ps2_falloff_params(fl.near_mm, fl.far_mm),
                    ..Default::default()
                }
            } else {
                build_parallel3_primary_uniforms(
                    pool_parallels[0],
                    input.actor_pos,
                    scaled_ambient_tint,
                )
            }
        } else {
            build_parallel3_primary_uniforms(
                pool_parallels[0],
                input.actor_pos,
                scaled_ambient_tint,
            )
        }
    } else {
        build_parallel3_primary_uniforms(pool_parallels[0], input.actor_pos, scaled_ambient_tint)
    };

    u.set_primary_spot_prescaled_2x(primary_is_james_flashlight);
    u.set_parallel_lights(&aux_parallels);
    u.set_demo_point_lights(&extra_points);
    u.set_gun_and_dark_trim(gun_light, input.dark_trim, input.is_dark_room);
    u.set_reflection(
        refl_dir.to_array(),
        pool.reflection_brightness(),
        pool.reflection_color().to_array(),
        env_alpha_u8,
    );
    if let Some(env) = input.draw_env {
        // Forward active `input.dark_trim` (`sh2pc.exe` `FUN_0050a3c0` `s_flash_level`) so dark-room
        // cutscenes without James's flashlight (e.g. `ru25` `red_taiketsu`, `0xd0019 = 0.75`) match
        // `FUN_0047a090` (`0x0047a090`), while `gun_light` adds `gun_light * 2.0` (`0x0017ddd0:633`).
        u.set_draw_env_constants(
            env,
            gun_light,
            input.dark_trim,
            input.is_dark_room,
            lighting_profile,
        );
    }
    u
}

fn build_parallel3_primary_uniforms(
    primary: ParallelLightParams,
    anchor_pos: Vec3,
    ambient_tint: [f32; 4],
) -> SpotlightUniforms {
    let (dir, color) = if primary.enabled {
        let d = Vec3::from_array(primary.direction).normalize_or(Vec3::Y);
        (
            d,
            [primary.color[0], primary.color[1], primary.color[2], -1.0],
        )
    } else {
        (Vec3::Y, [0.0, 0.0, 0.0, -1.0])
    };
    let far_pos = anchor_pos - dir * 50_000.0;
    SpotlightUniforms {
        position: [far_pos.x, far_pos.y, far_pos.z, 0.0],
        direction_inner: [dir.x, dir.y, dir.z, -1.0],
        color_outer: color,
        ambient_tint,
        fill_and_range: [0.0, 1_000_000.0, 0.0, 0.0],
        ..Default::default()
    }
}
