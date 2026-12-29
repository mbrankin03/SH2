//! Layer 4 offscreen visual proof test for **SH2-441** ([Lighting Overhaul P3]):
//! - `ru49` (`bg/ru/ru49.map`): FL-OFF & FL-ON under `Ps2Authentic` and `EnhancedEdition`
//!   (verifying slot-1 camera fill replacement + no double-halving + `c20` placement + `c21` `0.5` vs `2.0`).
//! - `ps09` (`bg/ps/ps09.map`): FL-ON under `Ps2Authentic` (raw `cos_outer = 0.7071`) vs `EnhancedEdition`
//!   (`retail_pc_spot_cone_cos`).
//! - `ps89` (`bg/ps/ps89.map`): Labyrinth BG vs character split (signed slot `-2` `[0.6, 0.6, 0.6]`
//!   character-only; BG `.map` unaffected while character receives it).
//! - `ap30` (`bg/ap/ap30.map`): Room 205 mannequin reveal (`ap30` fix) + BG fake spot cone profile parity.
//! - `ap88` (`bg/ap/ap88.map`): Blue Creek Stairwell PH fight / siren dynamic light (`0x0059643f`, slot `+2`).

use glam::{Mat4, Vec3};
use sh2_core::config::{FogQuality, LightingProfile, WorldTextureQuality};
use sh2_core::fog::{evaluate_stage_fog_with_fixes, room_id_from_stage_code, RoomFogContext};
use sh2_core::lighting::stage_draw_hooks::{
    evaluate_stage_predraw_hooks, StageDrawHookState, StagePreDrawInput,
};
use sh2_core::lighting::{
    darkness_room_id_from_code, evaluate_enemy_reveal_lighting, evaluate_ps2_flashlight_rgb,
    evaluate_room_darkness, lookup_draw_env, packed_map_id_from_draw_env,
    resolve_base_ambient_scale, RoomDarknessInput, ShadowChapter, CAMERA_FILL_BASE,
    CAMERA_FILL_NORM, PS2_FLASHLIGHT_INNER_COS,
};
use sh2_renderer::fog::FogUniforms;
use sh2_renderer::light::{
    spot_cone_cos_for_profile, ParallelLightParams, SpotlightUniforms, CHARACTER_POOL_LINEAR_SCALE,
    PS2_DEFAULT_FLASHLIGHT_NEAR_MM,
};
use sh2_renderer::{RenderContext, RendererConfig};

use super::harness::{readback_ldr, save_preview_png_in_env_dir};
use crate::assets::{load_map_for_quality_from_roots_with_fixes, MapTierAssets};

fn mean_luma(rgba: &[u8]) -> f32 {
    let sum: f64 = rgba
        .as_chunks::<4>()
        .0
        .iter()
        .map(|px| 0.299 * f64::from(px[0]) + 0.587 * f64::from(px[1]) + 0.114 * f64::from(px[2]))
        .sum();
    (sum / (rgba.len() / 4).max(1) as f64) as f32
}

fn configure_post_and_fog(ctx: &RenderContext, room: &str, cam_y: f32, ply_y: f32, enhanced: bool) {
    ctx.set_contact_gtao_enabled(false);
    ctx.set_clustered_lighting_enabled(false);
    ctx.update_post(&sh2_renderer::post::PostUniforms {
        grain_intensity: 0.0,
        exposure: 1.0,
        flags: sh2_renderer::post::POST_FLAG_PS2_LCG_NOISE,
        ..Default::default()
    });
    let fog_eval = evaluate_stage_fog_with_fixes(
        room,
        &RoomFogContext {
            room_id: room_id_from_stage_code(room),
            camera_pos_y_mm: cam_y,
            james_pos_y_mm: ply_y,
            ..Default::default()
        },
        enhanced,
    );
    let q = if enhanced {
        FogQuality::ModernVolumetric
    } else {
        FogQuality::ClassicPs2
    };
    let mut fog_u = FogUniforms::from_room_evaluation(&fog_eval, q, enhanced);
    fog_u.time = 0.0;
    ctx.update_fog(&fog_u);
}

fn room_cam_from_cld_or_map(
    map_path: &str,
    map: &sh2_assets::formats::map::MapFile,
) -> (Vec3, Vec3) {
    let cld_rel = map_path.replace(".map", ".cld");
    let resolver = sh2_assets::AssetPathResolver::resolve();
    if let Ok(bytes) = std::fs::read(resolver.data_dir.join(&cld_rel)) {
        if let Ok(cld) = sh2_assets::parse_cld(&bytes) {
            if !cld.floors.is_empty() {
                let mut sum = Vec3::ZERO;
                for tri in &cld.floors {
                    sum += (Vec3::from_array(tri.v[0])
                        + Vec3::from_array(tri.v[1])
                        + Vec3::from_array(tri.v[2]))
                        / 3.0;
                }
                let center = sum / (cld.floors.len() as f32);
                let first = &cld.floors[0];
                let fc = (Vec3::from_array(first.v[0])
                    + Vec3::from_array(first.v[1])
                    + Vec3::from_array(first.v[2]))
                    / 3.0;
                let eye = Vec3::new(fc.x, fc.y - 1_400.0, fc.z);
                let to_center = Vec3::new(center.x - fc.x, 0.0, center.z - fc.z);
                let dir = if to_center.length_squared() > 100.0 {
                    to_center.normalize()
                } else {
                    Vec3::new(0.707, 0.0, 0.707)
                };
                let target = eye + dir * 2_000.0 + Vec3::new(0.0, 350.0, 0.0);
                return (eye, target);
            }
        }
    }
    let mut min = Vec3::splat(f32::MAX);
    let mut max = Vec3::splat(f32::MIN);
    for b in &map.batches {
        min = min.min(Vec3::from_array(b.bounds_min));
        max = max.max(Vec3::from_array(b.bounds_max));
    }
    let center = (min + max) * 0.5;
    let size = max - min;
    let eye_y = min.y + size.y * 0.55;
    let look_axis = if size.x >= size.z {
        Vec3::new(1.0, 0.0, 0.0)
    } else {
        Vec3::new(0.0, 0.0, 1.0)
    };
    let eye = Vec3::new(center.x, eye_y, center.z) - look_axis * (size.x.max(size.z) * 0.12);
    let target = Vec3::new(center.x, eye_y + 150.0, center.z) + look_axis * 1_800.0;
    (eye, target)
}

#[allow(clippy::too_many_arguments)]
fn render_room_case(
    ctx: &RenderContext,
    map_path: &str,
    stage: &str,
    room_no: u16,
    room_code: &str,
    cam_override: Option<(Vec3, Vec3)>,
    profile: LightingProfile,
    flashlight_on: bool,
    has_flashlight: bool,
    ap88_siren: bool,
    out_file: &str,
) -> (f32, SpotlightUniforms) {
    let enhanced = profile != LightingProfile::Ps2Authentic;
    let map = load_map_for_quality_from_roots_with_fixes(
        map_path,
        room_code,
        WorldTextureQuality::OriginalPs2,
        enhanced,
    )
    .unwrap_or_else(|| panic!("load {map_path}"));
    let (cam_eye, cam_target) =
        cam_override.unwrap_or_else(|| room_cam_from_cld_or_map(map_path, &map));
    let map_assets = MapTierAssets::from_map(ctx, map);

    let view = Mat4::look_at_rh(cam_eye, cam_target, Vec3::NEG_Y);
    let (proj, inv_proj) = ctx.perspective_projection(48.0_f32.to_radians(), 25.0, 20_000.0);
    ctx.update_camera(proj * view, inv_proj, cam_eye);

    let base_env = *lookup_draw_env(stage, room_no).expect("DrawEnvData");
    let mut hook_state = StageDrawHookState::default();
    let cam_forward = (cam_target - cam_eye).normalize_or(Vec3::Z);
    let packed_id = packed_map_id_from_draw_env(&base_env).unwrap_or(0);
    let predraw = evaluate_stage_predraw_hooks(
        &mut hook_state,
        &StagePreDrawInput {
            packed_map_id: packed_id,
            is_night: true,
            cam_pos_mm: cam_eye.to_array(),
            cam_forward: cam_forward.to_array(),
            flag_ap88_ph_siren_active: ap88_siren,
            ticks_30hz: 5,
            ..Default::default()
        },
    );
    let mut env = base_env;
    predraw.apply_to_draw_env(&mut env);

    let darkness = evaluate_room_darkness(&RoomDarknessInput {
        packed_map_id: Some(packed_id),
        room_id: darkness_room_id_from_code(room_code),
        chapter: ShadowChapter::MainScenario,
        is_dark_room: true,
        has_flashlight,
        flashlight_on,
        flag_625_set: has_flashlight,
        world_color_rgb: Some(env.effective_fog_color_rgb(true)),
        lighting_profile: profile,
    });

    // Build BG parallel lights with SH2-441 rules:
    // - Positive stage hook overrides bypass `para_num` zeroing.
    // - Negative-slot (`character_only`) overrides (Labyrinth `-2`) are skipped for BG.
    // - Unused slot 1 (`predraw.dir_lights[1].is_none()`) receives camera-space fill when FL-OFF.
    let mut bg_parallels = [ParallelLightParams::default(); 3];
    for (i, dl) in env.directional_lights.iter().enumerate() {
        let (dir, col) = match predraw.dir_lights[i] {
            Some(ov) if !ov.character_only => (
                Vec3::from_array(ov.direction).normalize_or(Vec3::Z),
                Vec3::from_array(ov.color),
            ),
            _ => (
                Vec3::from_array(dl.direction).normalize_or(Vec3::Z),
                Vec3::from_array(env.effective_directional_light_color(i)),
            ),
        };
        if col.max_element() > 1e-4 {
            bg_parallels[i] = ParallelLightParams {
                direction: dir.to_array(),
                color: (col * CHARACTER_POOL_LINEAR_SCALE).to_array(),
                enabled: true,
            };
        }
    }
    let active_bg_spot = env.bg_spotlight.filter(|_| !has_flashlight);
    if !flashlight_on && active_bg_spot.is_none() && predraw.dir_lights[1].is_none() {
        let fill_scalar = match profile {
            LightingProfile::Ps2Authentic => CAMERA_FILL_BASE * darkness.flash_level,
            LightingProfile::EnhancedEdition | LightingProfile::NativeEnhanced => {
                darkness.camera_fill_k / CAMERA_FILL_NORM
            }
        };
        if fill_scalar > 1e-6 {
            let fdir = Vec3::from_array(predraw.smoothed_cam_fill_dir).normalize_or(Vec3::Z);
            bg_parallels[1] = ParallelLightParams {
                direction: fdir.to_array(),
                color: [fill_scalar; 3],
                enabled: true,
            };
        }
    }

    let reveal = evaluate_enemy_reveal_lighting(None, 0.0, room_code, flashlight_on, profile);
    let amb_scale = resolve_base_ambient_scale(reveal) * darkness.ambient_scale;
    let spot_pos = cam_eye + Vec3::new(0.0, 200.0, 0.0);
    let light_dir = (cam_target - spot_pos).normalize_or(Vec3::Z);

    let mut spot = if flashlight_on {
        let (inner_cos, outer_cos) =
            spot_cone_cos_for_profile(env.flashlight_outer_rad.cos(), profile);
        let fl_rgb = evaluate_ps2_flashlight_rgb(Some(&env), 1.0, profile);
        let mut u = SpotlightUniforms {
            position: [spot_pos.x, spot_pos.y, spot_pos.z, 1.0],
            direction_inner: [light_dir.x, light_dir.y, light_dir.z, inner_cos],
            color_outer: [fl_rgb[0], fl_rgb[1], fl_rgb[2], outer_cos],
            ambient_tint: [1.0, 1.0, 1.0, amb_scale],
            fill_and_range: [0.0, darkness.flashlight_reach_mm, darkness.flash_level, 0.0],
            ..Default::default()
        };
        u.set_ps2_falloff(
            PS2_DEFAULT_FLASHLIGHT_NEAR_MM,
            darkness.flashlight_reach_mm,
            false,
        );
        u.set_primary_spot_prescaled_2x(true);
        u
    } else if let Some(bg) = active_bg_spot {
        let (bg_in, bg_out) = spot_cone_cos_for_profile(bg.cos_outer, profile);
        let mut u = SpotlightUniforms {
            position: [bg.position[0], bg.position[1], bg.position[2], 1.0],
            direction_inner: [bg.direction[0], bg.direction[1], bg.direction[2], bg_in],
            color_outer: [bg.color[0], bg.color[1], bg.color[2], bg_out],
            ambient_tint: [1.0, 1.0, 1.0, amb_scale],
            fill_and_range: [0.0, bg.far_dist, darkness.flash_level, 0.0],
            ..Default::default()
        };
        u.set_ps2_falloff(bg.near_dist, bg.far_dist, false);
        u
    } else {
        let (_, outer_cos) = spot_cone_cos_for_profile(env.flashlight_outer_rad.cos(), profile);
        SpotlightUniforms {
            position: [spot_pos.x, spot_pos.y, spot_pos.z, 1.0],
            direction_inner: [
                light_dir.x,
                light_dir.y,
                light_dir.z,
                PS2_FLASHLIGHT_INNER_COS,
            ],
            color_outer: [0.0, 0.0, 0.0, outer_cos],
            ambient_tint: [1.0, 1.0, 1.0, amb_scale],
            fill_and_range: [0.0, darkness.flashlight_reach_mm, darkness.flash_level, 0.0],
            ..Default::default()
        }
    };
    spot.set_parallel_lights(&[
        ParallelLightParams::default(),
        bg_parallels[1],
        bg_parallels[2],
    ]);
    spot.set_gun_and_dark_trim(0.0, darkness.flash_level, true);
    spot.set_draw_env_constants(&env, 0.0, darkness.flash_level, true, profile);

    ctx.update_spotlight(&spot);
    ctx.set_room_clear_color(
        true,
        Some(env.effective_clear_color_rgba(true, false, false)),
    );
    configure_post_and_fog(ctx, room_code, cam_eye.y, cam_target.y, enhanced);
    ctx.update_clustered_lights(&[]);
    ctx.render_scene(
        Some(&map_assets.gpu_map),
        Some(&map_assets.texture_bind_groups),
        &[],
    );
    let rgba = readback_ldr(ctx, out_file);
    let luma = mean_luma(&rgba);
    save_preview_png_in_env_dir(
        "SH2_PREVIEW_OUT",
        out_file,
        &rgba,
        ctx.config.width,
        ctx.config.height,
    );
    (luma, spot)
}

#[test]
fn sh2_441_world_lighting_visual_proof() {
    let resolver = sh2_assets::AssetPathResolver::resolve();
    for rel in [
        "bg/ru/ru49.map",
        "bg/ps/ps09.map",
        "bg/ps/ps89.map",
        "bg/ap/ap30.map",
        "bg/ap/ap88.map",
    ] {
        if !resolver.data_dir.join(rel).exists() {
            eprintln!("[SH2-441] Skipping visual proof: missing {rel}");
            return;
        }
    }

    let config = RendererConfig {
        width: 640,
        height: 480,
        ..Default::default()
    };
    let Some(ctx) = RenderContext::new_headless(config) else {
        eprintln!("[SH2-441] Skipping headless GPU test: no adapter");
        return;
    };

    let ru49_cam = (
        Vec3::new(102_783.336, -1_550.0, -17_050.0),
        Vec3::new(99_783.336, -900.0, -19_650.0),
    );
    let ap30_cam = (
        Vec3::new(-18_600.0, -1_250.0, 20_200.0),
        Vec3::new(-20_000.0, -650.0, 22_000.0),
    );

    // 1. `ru49` FL-OFF & FL-ON (Ps2Authentic vs EnhancedEdition)
    let (ru49_off_ps2, u_ru49_off_ps2) = render_room_case(
        &ctx,
        "bg/ru/ru49.map",
        "RU",
        49,
        "ru49",
        Some(ru49_cam),
        LightingProfile::Ps2Authentic,
        false,
        true,
        false,
        "ru49_fl_off_ps2.png",
    );
    let (ru49_off_ee, u_ru49_off_ee) = render_room_case(
        &ctx,
        "bg/ru/ru49.map",
        "RU",
        49,
        "ru49",
        Some(ru49_cam),
        LightingProfile::EnhancedEdition,
        false,
        true,
        false,
        "ru49_fl_off_enhanced.png",
    );
    let (ru49_on_ps2, _) = render_room_case(
        &ctx,
        "bg/ru/ru49.map",
        "RU",
        49,
        "ru49",
        Some(ru49_cam),
        LightingProfile::Ps2Authentic,
        true,
        true,
        false,
        "ru49_fl_on_ps2.png",
    );
    let (ru49_on_ee, _) = render_room_case(
        &ctx,
        "bg/ru/ru49.map",
        "RU",
        49,
        "ru49",
        Some(ru49_cam),
        LightingProfile::EnhancedEdition,
        true,
        true,
        false,
        "ru49_fl_on_enhanced.png",
    );
    assert!(u_ru49_off_ps2.parallel_dirs[1][3] > 0.5);
    assert!((u_ru49_off_ps2.parallel_colors[1][0] - 0.3).abs() < 1e-5);
    assert!((u_ru49_off_ee.parallel_colors[1][0] - 0.003).abs() < 1e-5);
    assert!(ru49_off_ps2 > 2.0 && ru49_off_ee > ru49_off_ps2);
    assert!(ru49_on_ps2 > 2.0 && ru49_on_ee > 2.0);

    // 2. `ps09` FL-ON (Ps2Authentic raw 0.7071 vs EnhancedEdition retail_pc_spot_cone_cos)
    let (ps09_ps2, u_ps09_ps2) = render_room_case(
        &ctx,
        "bg/ps/ps09.map",
        "PS",
        9,
        "ps09",
        None,
        LightingProfile::Ps2Authentic,
        true,
        true,
        false,
        "ps09_fl_on_ps2.png",
    );
    let (ps09_ee, u_ps09_ee) = render_room_case(
        &ctx,
        "bg/ps/ps09.map",
        "PS",
        9,
        "ps09",
        None,
        LightingProfile::EnhancedEdition,
        true,
        true,
        false,
        "ps09_fl_on_enhanced.png",
    );
    assert!((u_ps09_ps2.color_outer[3] - std::f32::consts::FRAC_PI_4.cos()).abs() < 1e-4);
    assert!(u_ps09_ee.color_outer[3] > u_ps09_ps2.color_outer[3]);
    assert!(ps09_ps2 > 0.5 && ps09_ee > 0.5);

    // 3. `ps89` Labyrinth (BG must NOT receive `-2` `[0.6, 0.6, 0.6]` light; flashlight ON shows corridor)
    let (ps89_ps2, u_ps89_ps2) = render_room_case(
        &ctx,
        "bg/ps/ps89.map",
        "PS",
        89,
        "ps89",
        None,
        LightingProfile::Ps2Authentic,
        true,
        true,
        false,
        "ps89_labyrinth_ps2.png",
    );
    let (ps89_ee, u_ps89_ee) = render_room_case(
        &ctx,
        "bg/ps/ps89.map",
        "PS",
        89,
        "ps89",
        None,
        LightingProfile::EnhancedEdition,
        true,
        true,
        false,
        "ps89_labyrinth_enhanced.png",
    );
    assert!(
        u_ps89_ps2.parallel_colors[2][0] < 0.55 && u_ps89_ee.parallel_colors[2][0] < 0.55,
        "ps89 BG slot 2 must not receive Labyrinth character-only [0.6, 0.6, 0.6] light"
    );
    assert!(ps89_ps2 > 1.0 && ps89_ee > 1.0);

    // 4. `ap30` Room 205 (BG fake spot + ap30 mannequin reveal fix)
    let (ap30_ps2, u_ap30_ps2) = render_room_case(
        &ctx,
        "bg/ap/ap30.map",
        "AP",
        30,
        "ap30",
        Some(ap30_cam),
        LightingProfile::Ps2Authentic,
        false,
        false,
        false,
        "ap30_ps2.png",
    );
    let (ap30_ee, u_ap30_ee) = render_room_case(
        &ctx,
        "bg/ap/ap30.map",
        "AP",
        30,
        "ap30",
        Some(ap30_cam),
        LightingProfile::EnhancedEdition,
        false,
        false,
        false,
        "ap30_enhanced.png",
    );
    assert!((u_ap30_ps2.color_outer[3] - 0.642).abs() < 1e-3);
    assert!(u_ap30_ee.color_outer[3] > u_ap30_ps2.color_outer[3]);
    // Per `SLUS_202.28` `Programed_Light_Set` (`0x0028eaf0:465-483`) / `sh2pc.exe`
    // `FUN_0050ab80:7179-7192`, an active BG fake spotlight sets `JmsSpotOnOff = 1` and
    // skips the FL-OFF slot-1 camera-fill write, leaving `ap30`'s preset slot-1 light intact.
    let ap30_env = lookup_draw_env("AP", 30).expect("AP 30 DrawEnvData");
    let ap30_preset_slot1 = ap30_env.effective_directional_light_color(1);
    for (label, u) in [("ps2", u_ap30_ps2), ("ee", u_ap30_ee)] {
        assert!(
            (u.parallel_colors[1][0] - ap30_preset_slot1[0]).abs() < 1e-5
                && (u.parallel_colors[1][1] - ap30_preset_slot1[1]).abs() < 1e-5
                && (u.parallel_colors[1][2] - ap30_preset_slot1[2]).abs() < 1e-5,
            "ap30 ({label}) with active BG fake spot must skip slot-1 camera fill and retain preset {:?}, got {:?}",
            ap30_preset_slot1,
            &u.parallel_colors[1][..3]
        );
    }
    assert!(ap30_ps2 > 1.0 && ap30_ee > 1.0);

    // 5. `ap88` Blue Creek Stairwell PH fight / siren dynamic light (slot `+2`, `[2.2, 2.2, 2.4]`)
    let (ap88_ps2, u_ap88_ps2) = render_room_case(
        &ctx,
        "bg/ap/ap88.map",
        "AP",
        88,
        "ap88",
        None,
        LightingProfile::Ps2Authentic,
        false,
        true,
        true,
        "ap88_ps2.png",
    );
    let (ap88_ee, u_ap88_ee) = render_room_case(
        &ctx,
        "bg/ap/ap88.map",
        "AP",
        88,
        "ap88",
        None,
        LightingProfile::EnhancedEdition,
        false,
        true,
        true,
        "ap88_enhanced.png",
    );
    assert!((u_ap88_ps2.parallel_colors[2][0] - 2.2).abs() < 1e-5);
    assert!((u_ap88_ee.parallel_colors[2][2] - 2.4).abs() < 1e-5);
    assert!(ap88_ps2 > 1.0 && ap88_ee > 1.0);

    eprintln!(
        "[SH2-441] luma: ru49_off(ps2={ru49_off_ps2:.2}, ee={ru49_off_ee:.2}) ru49_on(ps2={ru49_on_ps2:.2}, ee={ru49_on_ee:.2}) ps09(ps2={ps09_ps2:.2}, ee={ps09_ee:.2}) ps89(ps2={ps89_ps2:.2}, ee={ps89_ee:.2}) ap30(ps2={ap30_ps2:.2}, ee={ap30_ee:.2}) ap88(ps2={ap88_ps2:.2}, ee={ap88_ee:.2})"
    );
}
