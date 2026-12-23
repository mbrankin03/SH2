//! Thin `sh2-app` builder feeding strictly binary-sourced lights (James's flashlight,
//! `DrawEnvData` point lights & BG spotlights, and `.dds` cutscene lights) into
//! [`sh2_renderer::RenderContext::update_clustered_lights`] (`SH2-11`).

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

    let mut lights = build_clustered_light_inputs(
        spot_uniforms,
        draw_env,
        demo_lights,
        has_active_spotlight_cone,
        is_james_chest_flashlight,
        bg_spot_active,
        shadow_opacity,
        hero_pcss_shadows,
    );

    // 5. Optional native-upgrade VFX dynamic point lights (strictly gated off in Vanilla PS2 mode,
    // `SH2-283`): Angela staircase flickering fire bounce (`enable_fire_heat_haze`) and metallic
    // bullet impact spark micro-flashes (`enable_spark_flash_lights`).
    let video_cfg = &state.menu_ctrl.options_menu.original_config.video;
    if video_cfg.enable_fire_heat_haze {
        if let Some(fire_light) = state
            .vfx
            .fire_phenomenon
            .as_ref()
            .and_then(|f| f.flickering_point_light(true))
        {
            lights.push(ClusteredLightInput {
                kind: ClusterLightKind::Point,
                position_mm: fire_light.position,
                color: fire_light.color,
                near_mm: fire_light.near_mm,
                far_mm: fire_light.far_mm,
                casts_shadow: false,
                ..Default::default()
            });
        }
    }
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

/// Pure builder assembling binary-sourced clustered light inputs (primary spotlight, `.dds`
/// cutscene lights, `DrawEnvData` BG spotlights, and room point lights) without requiring a live
/// GPU context.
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
                    let outer_cos = dl.cone[1].max(dl.cone[0]).cos().clamp(0.25, 0.96);
                    let inner_cos = dl.cone[0].cos().clamp(outer_cos + 0.02, 0.99);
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
        // `stg_apart_e2f` `0x0059bae0`, `SH2-374`) so `ap30` Room 205's mannequin fake spotlight is
        // suppressed once James picks up the flashlight.
        if bg_spot_active {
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
                    let outer_cos = bg.cos_outer.clamp(0.45, 0.96);
                    let inner_cos = (outer_cos + 0.08).min(0.99);
                    lights.push(ClusteredLightInput {
                        kind: ClusterLightKind::Spot,
                        position_mm: bg.position,
                        direction: bg.direction,
                        color: [
                            bg.color[0] * sh2_core::lighting::PS2_FLASHLIGHT_COLOR_SCALE,
                            bg.color[1] * sh2_core::lighting::PS2_FLASHLIGHT_COLOR_SCALE,
                            bg.color[2] * sh2_core::lighting::PS2_FLASHLIGHT_COLOR_SCALE,
                        ],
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

        // 4. All `DrawEnvData` room point lights (`+0xb0..+0x1af`, up to 5 per room)
        for pt in env.active_point_lights() {
            if pt.is_active() && pt.far_dist > pt.near_dist {
                lights.push(ClusteredLightInput {
                    kind: ClusterLightKind::Point,
                    position_mm: pt.position,
                    color: pt.color,
                    near_mm: pt.near_dist,
                    far_mm: pt.far_dist,
                    casts_shadow: false,
                    ..Default::default()
                });
            }
        }
    }

    lights
}
