//! Thin `sh2-app` builder feeding strictly binary-sourced BG lights (James's flashlight,
//! `DrawEnvData` BG spotlights, and `.dds` cutscene spotlights) into
//! [`sh2_renderer::RenderContext::update_clustered_lights`] (`SH2-11`, `SH2-412`).

use sh2_assets::formats::demo::{DemoLightKind, DemoLightState};
use sh2_core::lighting::DrawEnvData;
use sh2_renderer::light::{ClusterLightKind, ClusteredLightInput, SpotlightUniforms};
use sh2_renderer::shadow::ShadowTileSize;

use crate::state::AppState;

/// Synchronizes `VideoOptions::clustered_lighting` and uploads the active binary-sourced light
/// list for the Clustered Forward+ grid, `4096x4096` shadow atlas, and multi-light god rays.
#[allow(clippy::too_many_arguments)]
pub(super) fn sync_clustered_lights(
    state: &AppState,
    spot_uniforms: &SpotlightUniforms,
    draw_env: Option<&DrawEnvData>,
    demo_lights: Option<&[DemoLightState]>,
    has_active_spotlight_cone: bool,
    is_james_chest_flashlight: bool,
    bg_spot_active: bool,
    shadow_opacity: f32,
) {
    let video = &state.menu_ctrl.options_menu.original_config.video;
    let enabled = video.clustered_lighting;
    state.render_ctx.set_clustered_lighting_enabled(enabled);
    if !enabled {
        return;
    }
    let hero_pcss_shadows = video.shadow_quality == sh2_core::config::ShadowQualityMode::NativePcss;

    let mut lights = build_clustered_light_inputs_with_profile(
        spot_uniforms,
        draw_env,
        demo_lights,
        has_active_spotlight_cone,
        is_james_chest_flashlight,
        bg_spot_active,
        shadow_opacity,
        hero_pcss_shadows,
        video.lighting_profile,
    );

    // 5. Optional native-upgrade VFX dynamic point lights (strictly gated off in Vanilla PS2 mode,
    // `SH2-283`): metallic bullet impact spark micro-flashes (`enable_spark_flash_lights`).
    // Synthetic orange `ru21` fire point light was removed for 1:1 retail PC parity (`sh2pc.exe`
    // `0x005755c0..0x00575601` has no dynamic fire point light in `ru21`).
    let video_cfg = &state.menu_ctrl.options_menu.original_config.video;
    if video_cfg.enable_spark_flash_lights {
        for fl in state.vfx.impact_sparks.active_flash_lights(true) {
            lights.push(ClusteredLightInput {
                kind: ClusterLightKind::Point,
                position_mm: fl.position,
                color: fl.color,
                near_mm: fl.near_mm,
                far_mm: fl.far_mm,
                casts_shadow: false,
                ..Default::default()
            });
        }
    }

    state.render_ctx.update_clustered_lights(&lights);
}

/// Pure builder assembling binary-sourced clustered BG light inputs (primary spotlight, `.dds`
/// secondary spotlights, and `DrawEnvData` BG spotlights) without requiring a live GPU context.
///
/// Per `SLUS_202.28` `sh2gfw_LightSet_ForBG` (`0x0017daf0`) and `sh2pc.exe` `FUN_0047b3c0`
/// (`0x0047b3c0`), BG `.map` geometry never receives `DrawEnvData::point_lights` or `.dds`
/// `DemoLightKind::Point` lights; those are strictly character-only (`SH2-412`).
#[cfg(any(test, feature = "dev-tools"))]
#[allow(clippy::too_many_arguments)]
pub(crate) fn build_clustered_light_inputs(
    spot_uniforms: &SpotlightUniforms,
    draw_env: Option<&DrawEnvData>,
    demo_lights: Option<&[DemoLightState]>,
    has_active_spotlight_cone: bool,
    is_james_chest_flashlight: bool,
    bg_spot_active: bool,
    shadow_opacity: f32,
    hero_pcss_shadows: bool,
) -> Vec<ClusteredLightInput> {
    build_clustered_light_inputs_with_profile(
        spot_uniforms,
        draw_env,
        demo_lights,
        has_active_spotlight_cone,
        is_james_chest_flashlight,
        bg_spot_active,
        shadow_opacity,
        hero_pcss_shadows,
        sh2_core::config::LightingProfile::NativeEnhanced,
    )
}

/// Profile-aware builder assembling binary-sourced clustered BG light inputs (`SH2-441`).
#[allow(clippy::too_many_arguments)]
pub(crate) fn build_clustered_light_inputs_with_profile(
    spot_uniforms: &SpotlightUniforms,
    draw_env: Option<&DrawEnvData>,
    demo_lights: Option<&[DemoLightState]>,
    has_active_spotlight_cone: bool,
    is_james_chest_flashlight: bool,
    bg_spot_active: bool,
    shadow_opacity: f32,
    hero_pcss_shadows: bool,
    lighting_profile: sh2_core::config::LightingProfile,
) -> Vec<ClusteredLightInput> {
    let mut lights = Vec::with_capacity(16);

    // 1. Hero Slot 0 (`2048x2048`): primary forward spotlight cone (James flashlight or active BG/demo spot)
    if has_active_spotlight_cone {
        lights.push(ClusteredLightInput {
            kind: ClusterLightKind::Spot,
            position_mm: [
                spot_uniforms.position[0],
                spot_uniforms.position[1],
                spot_uniforms.position[2],
            ],
            direction: [
                spot_uniforms.direction_inner[0],
                spot_uniforms.direction_inner[1],
                spot_uniforms.direction_inner[2],
            ],
            color: [
                spot_uniforms.color_outer[0],
                spot_uniforms.color_outer[1],
                spot_uniforms.color_outer[2],
            ],
            near_mm: sh2_renderer::light::PS2_DEFAULT_FLASHLIGHT_NEAR_MM,
            far_mm: spot_uniforms.fill_and_range[1].max(1000.0),
            inner_cos: spot_uniforms.direction_inner[3],
            outer_cos: spot_uniforms.color_outer[3],
            casts_shadow: hero_pcss_shadows,
            shadow_tile_size: ShadowTileSize::Hero2048,
            shadow_near_mm: 240.0,
            shadow_opacity,
            include_skeletal_shadows: true,
            // Exclude James's own mesh (`slot 0`) ONLY when the primary light is James's own
            // chest-mounted flashlight; external BG spotlights (e.g. `ap30` mannequin dress beam)
            // and `.dds` cutscene spotlights keep James as a full shadow caster.
            skip_skeletal_index: if is_james_chest_flashlight {
                Some(0)
            } else {
                None
            },
            casts_volumetric: true,
            volumetric_gain: 1.0,
            is_primary_flashlight: true,
        });
    }

    // 2. Cutscene `.dds` lights (`DemoLightState`: point & secondary spot lights)
    if let Some(d_lights) = demo_lights {
        let mut skipped_primary_demo_spot = false;
        for dl in d_lights {
            if !dl.visible {
                continue;
            }
            let max_rgb = dl.color[0].max(dl.color[1]).max(dl.color[2]);
            if max_rgb <= 1e-4 {
                continue;
            }
            match dl.kind {
                DemoLightKind::Point => {
                    // `SLUS_202.28` `sh2gfw_Set_DemoPointLight` (`0x0017d600`) ->
                    // `sh2gfw_Get_DemoPointLight` (`0x0017d680`, called ONLY in
                    // `Chacter_Draw/sh2gfw_model_light.c:1116`): `.dds` point lights are
                    // character-only and are NEVER applied to BG `.map` geometry by
                    // `sh2gfw_LightSet_ForBG` (`0x0017daf0`) / `sh2pc.exe` `FUN_0047b3c0`
                    // (`0x0047b3c0`). Characters receive them via `SpotlightUniforms::point_positions`
                    // in `skinning.wgsl` (`SH2-356`).
                }
                DemoLightKind::Spot => {
                    // `build_cutscene_light_uniforms` (`cutscene.rs:157`) already placed the first
                    // visible `.dds` spotlight into `spot_uniforms` (Hero Slot 0); skip it here
                    // so it is never double-shaded or rendered with a tight `100 mm` near plane.
                    if has_active_spotlight_cone && !skipped_primary_demo_spot {
                        skipped_primary_demo_spot = true;
                        continue;
                    }
                    let near = dl.decay[0].max(0.0);
                    let far = dl.decay[1].max(near + 500.0);
                    let dir = (glam::Vec3::from_array(dl.interest)
                        - glam::Vec3::from_array(dl.position))
                    .normalize_or(glam::Vec3::NEG_Z);
                    // Unified spotlight cone-angle math by `LightingProfile` (`SH2-441`).
                    let (inner_cos, outer_cos) = sh2_renderer::light::spot_cone_cos_for_profile(
                        dl.cone[0].cos(),
                        lighting_profile,
                    );
                    lights.push(ClusteredLightInput {
                        kind: ClusterLightKind::Spot,
                        position_mm: dl.position,
                        direction: dir.to_array(),
                        color: dl.color,
                        near_mm: near,
                        far_mm: far,
                        inner_cos,
                        outer_cos,
                        casts_shadow: true,
                        shadow_tile_size: ShadowTileSize::Medium1024,
                        shadow_near_mm: 240.0,
                        shadow_opacity,
                        include_skeletal_shadows: true,
                        skip_skeletal_index: None,
                        casts_volumetric: true,
                        volumetric_gain: 1.0,
                        is_primary_flashlight: false,
                    });
                }
                DemoLightKind::Directional => {}
            }
        }
    } else if let Some(env) = draw_env {
        // 3. Secondary `DrawEnvData` BG spotlight (`bg_spot_mode != 0xff`, e.g. `ap30`, `ru05`, `ru09`),
        // gated 1:1 by `is_bg_spot_active_for_room` (`sh2pc.exe` `FUN_0047c910` `0x0047c910` +
        // `stg_apart_e2f` `0x0059bae0`, `SH2-374`). Per `SLUS_202.28` `sh2gfw_LightSet_ForBG`
        // (`0x0017daf0`) / `sh2gde_CheckSpot_JmsOrBG` (`0x00175700`) and `sh2pc.exe` `FUN_0047b3c0`
        // (`0x0047b3c0`), BG `.map` geometry only has 1 spotlight slot: never upload `env.bg_spotlight`
        // as a second BG spotlight when James's flashlight is already the active primary spotlight (`SH2-442`).
        if bg_spot_active && !is_james_chest_flashlight {
            if let Some(bg) = env.bg_spotlight {
                let same_as_primary = has_active_spotlight_cone
                    && (glam::Vec3::from_array(bg.position)
                        - glam::Vec3::new(
                            spot_uniforms.position[0],
                            spot_uniforms.position[1],
                            spot_uniforms.position[2],
                        ))
                    .length_squared()
                        < 1.0;
                if !same_as_primary && bg.far_dist > bg.near_dist {
                    // Unified spotlight cone-angle math by `LightingProfile` (`SH2-441`).
                    let (inner_cos, outer_cos) = sh2_renderer::light::spot_cone_cos_for_profile(
                        bg.cos_outer,
                        lighting_profile,
                    );
                    lights.push(ClusteredLightInput {
                        kind: ClusterLightKind::Spot,
                        position_mm: bg.position,
                        direction: bg.direction,
                        // Retail `sh2pc.exe` `FUN_0047a420` (`0x0047a420:8121`) + `EnhancedFlashlight.cpp:38-76`:
                        // BG spotlights use `4.0f` (`0.25` in `geometry.wgsl`), NOT James's `1.2/4.0 = 0.3x`
                        // `PS2_FLASHLIGHT_COLOR_SCALE` (`SH2-412`).
                        color: bg.color,
                        near_mm: bg.near_dist,
                        far_mm: bg.far_dist,
                        inner_cos,
                        outer_cos,
                        casts_shadow: true,
                        shadow_tile_size: ShadowTileSize::Medium1024,
                        shadow_near_mm: 100.0,
                        shadow_opacity,
                        include_skeletal_shadows: true,
                        skip_skeletal_index: None,
                        casts_volumetric: true,
                        volumetric_gain: 1.0,
                        is_primary_flashlight: false,
                    });
                }
            }
        }

        // `SLUS_202.28` `sh2gfw_LightSet_ForBG` (`0x0017daf0`) & `sh2pc.exe` `FUN_0047b3c0`
        // (`0x0047b3c0`): `DrawEnvData::point_lights` (`+0xb0..+0x1af`) are strictly
        // character-only and NEVER illuminate `.map` BG geometry (`SH2-412`).
    }

    lights
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sh2_412_clustered_bg_excludes_draw_env_points_and_keeps_unscaled_bg_spot() {
        let ap30 = sh2_core::lighting::lookup_draw_env("AP", 30).expect("AP 30");
        let spot_u = SpotlightUniforms::default();
        let lights =
            build_clustered_light_inputs(&spot_u, Some(ap30), None, false, false, true, 0.5, false);
        assert!(
            lights.iter().all(|l| l.kind != ClusterLightKind::Point),
            "DrawEnvData::point_lights must never upload to BG clustered lights"
        );
        let bg_spot = lights
            .iter()
            .find(|l| l.kind == ClusterLightKind::Spot && !l.is_primary_flashlight)
            .expect("ap30 BG spotlight present");
        assert_eq!(
            bg_spot.color,
            [7.0, 7.0, 7.0],
            "ap30 BG spotlight must not apply 0.3x PS2_FLASHLIGHT_COLOR_SCALE"
        );
        // `AP_DrawEnvData[3] + 0xc0 = 0.642` -> `FUN_0047a420` -> `FUN_005b3b00` (`SH2-412`).
        let (exp_in, exp_out) = sh2_renderer::light::retail_pc_spot_cone_cos(0.642);
        assert_eq!(bg_spot.inner_cos, exp_in);
        assert!((bg_spot.outer_cos - exp_out).abs() < 1e-6);

        // Secondary `.dds` spotlight uses the exact same `retail_pc_spot_cone_cos(dl.cone[0].cos())`
        // helper with zero heuristic clamps (`SH2-412`).
        let dds_spots = [DemoLightState {
            kind: DemoLightKind::Spot,
            visible: true,
            position: [0.0, -500.0, 0.0],
            interest: [0.0, -500.0, 1000.0],
            color: [1.0, 1.0, 1.0],
            decay: [500.0, 4000.0],
            cone: [0.6, 1.1],
        }];
        let sec_lights = build_clustered_light_inputs(
            &spot_u,
            None,
            Some(&dds_spots),
            false,
            false,
            false,
            0.5,
            false,
        );
        assert_eq!(sec_lights.len(), 1);
        let (dds_in, dds_out) = sh2_renderer::light::retail_pc_spot_cone_cos(0.6_f32.cos());
        assert_eq!(sec_lights[0].inner_cos, dds_in);
        assert!((sec_lights[0].outer_cos - dds_out).abs() < 1e-6);

        let er01 = sh2_core::lighting::lookup_draw_env("ER", 1).expect("ER 1");
        assert!(!er01.active_point_lights().is_empty());
        let er_lights = build_clustered_light_inputs(
            &spot_u,
            Some(er01),
            None,
            false,
            false,
            false,
            0.5,
            false,
        );
        assert!(
            er_lights.is_empty(),
            "er01 BG clustered lights must exclude DrawEnvData::point_lights"
        );
    }

    #[test]
    fn sh2_442_no_double_bg_spotlight_when_james_flashlight_active() {
        // Per `SLUS_202.28` `sh2gfw_LightSet_ForBG` (`0x0017daf0`) & `sh2pc.exe` `FUN_0047b3c0`
        // (`0x0047b3c0`), BG `.map` geometry has only 1 spotlight slot: when James's chest
        // flashlight is active (`is_james_chest_flashlight == true`), permanent `ru05`/`ru09`
        // and `ap30` `DrawEnvData::bg_spotlight` entries must NOT be uploaded as a second BG spot.
        let spot_u = SpotlightUniforms {
            position: [1000.0, -1200.0, 2000.0, 1.0],
            color_outer: [1.05, 1.05, 1.05, 0.707],
            ..Default::default()
        };
        for (stage, room) in [("RU", 5), ("RU", 9), ("AP", 30)] {
            let env = sh2_core::lighting::lookup_draw_env(stage, room).expect("room draw_env");
            assert!(env.bg_spotlight.is_some());
            let lights =
                build_clustered_light_inputs(&spot_u, Some(env), None, true, true, true, 0.5, true);
            assert_eq!(
                lights.len(),
                1,
                "{stage}{room:02} must have only Hero Slot 0 (James flashlight) when FL is ON"
            );
            assert!(lights[0].is_primary_flashlight);
        }
    }
}
