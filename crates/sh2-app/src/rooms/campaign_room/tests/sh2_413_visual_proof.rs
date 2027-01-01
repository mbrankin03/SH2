//! Layer 4 headless GPU visual proof tests for `SH2-413`:
//! 1. `ap88` flooded stairwell water (`HH_Class_Water_30`, `ROOM_APT_W_STAIRCASE_N`):
//!    - Strict Vanilla PS2 (`ClassicPs2` + retail `apstair00.tbn2`)
//!    - NativeEnhanced + 4K (`NativeEnhanced` + `apstair00.dds`)
//!    - Exact 2026-12-27 playtest camera/player pose (`[100800, -1822.2, -99400]`)
//!    - Drained reference (proves water contributes visibly & `shore_fade` does not erase it)
//! 2. `ps66` Labyrinth wire-cage elevator gate (`b_ell.mdl`, `0x0530`) with `Ry(PI)` transform order:
//!    - Default `!flag(312) && !flag(314)` -> WIDE OPEN (`450 mm`, leaves `1800 mm` apart)
//!    - `flag(312)` elapsed -> CLOSED (`0 mm`, leaves meet cleanly)
//! 3. `rr87` locked grating shutter (`W_STG42_A3` barrier at `Z = 20116`) at playtest camera pose.
//! 4. `hp178` Brookhaven Otherworld Hospital 1F corridor at `HOSPITAL_OTHERWORLD_1F_HP178_POSE`.

use sh2_assets::{AssetPathResolver, TextureLoader};
use sh2_core::config::{WaterQualityMode, WorldTextureQuality};
use sh2_core::effects::{
    indoor_water_spec_for_room, FOREST_WATER_DEFAULT_SPOTLIGHT_RGB, ROOM_APT_W_STAIRCASE_N,
};
use sh2_core::events::stagemdl::{
    StageModelManager, StageModelTickInput, FLAG_LABYRINTH_ELEVATOR_CLOSE,
};
use sh2_core::events::EventFlags;
use sh2_renderer::fog::FogUniforms;
use sh2_renderer::light::SpotlightUniforms;
use sh2_renderer::water::IndoorWaterUniforms;
use sh2_renderer::{MapDrawItem, RenderContext, RendererConfig};

use super::super::stage_models::CampaignStageModelCache;
use super::harness::{
    count_diff_pixels_gt, readback_ldr, save_preview_png_in_env_dir, setup_classic_ps2_fog,
};
use crate::assets::{load_map_for_quality_from_roots, MapTierAssets};

#[allow(clippy::too_many_arguments)]
fn render_ap88_shot(
    ctx: &mut RenderContext,
    tex_loader: &TextureLoader,
    assets: &MapTierAssets,
    eye: glam::Vec3,
    target: glam::Vec3,
    mode: Option<WaterQualityMode>,
    use_4k: bool,
    flashlight_on: bool,
    out_png: &str,
) -> Vec<u8> {
    ctx.set_room_clear_color(true, Some([5, 5, 8, 255]));
    let view = glam::Mat4::look_at_rh(eye, target, glam::Vec3::NEG_Y);
    let (proj, inv_proj) = ctx.perspective_projection(45.0_f32.to_radians(), 100.0, 20_000.0);
    ctx.update_camera(proj * view, inv_proj, eye);

    let fwd = (target - eye).normalize_or(glam::Vec3::Z);
    let spot = if flashlight_on {
        SpotlightUniforms {
            position: [eye.x, eye.y, eye.z, 1.0],
            direction_inner: [fwd.x, fwd.y, fwd.z, 0.90],
            color_outer: [1.05, 1.05, 1.05, 0.707],
            fill_and_range: [0.08, 8_000.0, 1.0, 0.0],
            ..Default::default()
        }
    } else {
        SpotlightUniforms {
            position: [eye.x, eye.y, eye.z, 0.0],
            direction_inner: [fwd.x, fwd.y, fwd.z, 0.90],
            color_outer: [0.0, 0.0, 0.0, 0.707],
            fill_and_range: [0.12, 8_000.0, 0.0, 0.0],
            ..Default::default()
        }
    };
    ctx.update_spotlight(&spot);
    let fog_u = setup_classic_ps2_fog(ctx, ROOM_APT_W_STAIRCASE_N);

    if let Some(water_mode) = mode {
        let spec = indoor_water_spec_for_room(ROOM_APT_W_STAIRCASE_N)
            .expect("WATER_30_APART_STAIRWELL spec");
        ctx.set_indoor_water_room_mesh(spec, 1.0);
        let decoded = tex_loader
            .load_texture_for_quality(spec.texture_rel_path, false, use_4k)
            .expect("decode pic/effect/apstair00");
        ctx.upload_indoor_water_base_texture(
            decoded.width as u32,
            decoded.height as u32,
            &decoded.rgba,
        );
        let mut uniforms = IndoorWaterUniforms::for_room(
            spec,
            water_mode,
            1_500,
            flashlight_on,
            FOREST_WATER_DEFAULT_SPOTLIGHT_RGB,
            [0.35, 0.35, 0.35],
        );
        uniforms.spot_pos_and_cos = [eye.x, eye.y, eye.z, 0.707];
        uniforms.spot_dir_and_range = [fwd.x, fwd.y, fwd.z, 8_000.0];
        uniforms.fog_color = [
            fog_u.fog_color[0],
            fog_u.fog_color[1],
            fog_u.fog_color[2],
            if fog_u.density > 0.0 {
                fog_u.fog_color[3]
            } else {
                0.0
            },
        ];
        uniforms.fog_and_uv[0] = fog_u.fog_near;
        uniforms.fog_and_uv[1] = fog_u.fog_far;
        ctx.update_indoor_water(uniforms);
    } else {
        ctx.disable_indoor_water();
    }

    let draw_item = MapDrawItem {
        gpu_map: &assets.gpu_map,
        texture_bind_groups: Some(&assets.texture_bind_groups),
    };
    ctx.render_scene_multi_map(&[draw_item], &[]);
    let rgba = readback_ldr(ctx, out_png);
    save_preview_png_in_env_dir("SH2_413_PROOF_DIR", out_png, &rgba, 640, 360);
    rgba
}

#[test]
fn sh2_413_layer4_ap88_ps66_rr87_hp178_visual_proof() {
    let resolver = AssetPathResolver::resolve();
    for rel in [
        "bg/ap/ap88.map",
        "bg/ps/ps66.map",
        "bg/rr/rr87.map",
        "bg/hp/hp178.map",
        "chr/item/b_ell.mdl",
    ] {
        if !resolver.data_dir.join(rel).exists() {
            eprintln!("[SH2-413] Skipping visual proof: missing {rel}");
            return;
        }
    }

    let Some(mut ctx) = RenderContext::new_headless(RendererConfig {
        width: 640,
        height: 360,
        enable_hdr: true,
        enable_fog: true,
        enable_post: true,
    }) else {
        eprintln!("[SH2-413] Skipping headless GPU test (no adapter)");
        return;
    };
    let tex_loader = TextureLoader::new(&resolver.data_dir, resolver.sh2e_dir.as_deref());

    // 1. `ap88` flooded stairwell water — Vanilla PS2, NativeEnhanced + 4K, playtest camera, drained.
    let ap88_ps2 = MapTierAssets::from_map(
        &ctx,
        load_map_for_quality_from_roots("bg/ap/ap88.map", "ap88", WorldTextureQuality::OriginalPs2)
            .expect("load ap88.map ps2"),
    );
    let ap88_4k = MapTierAssets::from_map(
        &ctx,
        load_map_for_quality_from_roots("bg/ap/ap88.map", "ap88", WorldTextureQuality::Ai4kMaster)
            .expect("load ap88.map 4k"),
    );
    let ap_eye = glam::Vec3::new(99_300.0, -2_300.0, -101_400.0);
    let ap_tgt = glam::Vec3::new(100_250.0, -1_200.0, -99_650.0);

    let ap_vanilla = render_ap88_shot(
        &mut ctx,
        &tex_loader,
        &ap88_ps2,
        ap_eye,
        ap_tgt,
        Some(WaterQualityMode::ClassicPs2),
        false,
        true,
        "sh2_413_ap88_vanilla_ps2.png",
    );
    let ap_enhanced = render_ap88_shot(
        &mut ctx,
        &tex_loader,
        &ap88_4k,
        ap_eye,
        ap_tgt,
        Some(WaterQualityMode::EnhancedEdition),
        true,
        true,
        "sh2_413_ap88_native_enhanced_4k.png",
    );
    let ap_drained = render_ap88_shot(
        &mut ctx,
        &tex_loader,
        &ap88_ps2,
        ap_eye,
        ap_tgt,
        None,
        false,
        true,
        "sh2_413_ap88_drained.png",
    );
    let _ap_playtest = render_ap88_shot(
        &mut ctx,
        &tex_loader,
        &ap88_4k,
        glam::Vec3::new(100_800.0, -1_822.202_9, -99_400.0),
        glam::Vec3::new(99_850.0, -1_250.0, -99_000.0),
        Some(WaterQualityMode::EnhancedEdition),
        true,
        true,
        "sh2_413_ap88_playtest_cam_enhanced.png",
    );
    let _ap_playtest_off = render_ap88_shot(
        &mut ctx,
        &tex_loader,
        &ap88_ps2,
        ap_eye,
        ap_tgt,
        Some(WaterQualityMode::ClassicPs2),
        false,
        false,
        "sh2_413_ap88_vanilla_flash_off.png",
    );
    let diff_van = count_diff_pixels_gt(&ap_vanilla, &ap_drained, 2);
    let diff_enh = count_diff_pixels_gt(&ap_enhanced, &ap_drained, 2);
    assert!(
        diff_van > 500 && diff_enh > 500,
        "ap88 WATER_30 must remain visibly rendered in both Vanilla ({diff_van}) and NativeEnhanced ({diff_enh})"
    );
    ctx.disable_indoor_water();

    // 2. `ps66` Labyrinth elevator cage gate (`b_ell.mdl`, `0x0530`) OPEN vs CLOSED with `Ry(PI)`.
    let ps66_assets = MapTierAssets::from_map(
        &ctx,
        load_map_for_quality_from_roots("bg/ps/ps66.map", "ps66", WorldTextureQuality::OriginalPs2)
            .expect("load ps66.map"),
    );
    let ps_eye = glam::Vec3::new(-21_100.0, -1_500.0, -100_000.0);
    let ps_tgt = glam::Vec3::new(-19_000.0, -1_000.0, -100_000.0);
    let view = glam::Mat4::look_at_rh(ps_eye, ps_tgt, glam::Vec3::NEG_Y);
    let (proj, inv_proj) = ctx.perspective_projection(48.0_f32.to_radians(), 100.0, 20_000.0);
    ctx.update_camera(proj * view, inv_proj, ps_eye);
    ctx.update_spotlight(&SpotlightUniforms {
        position: [ps_eye.x, ps_eye.y, ps_eye.z, 1.0],
        direction_inner: [1.0, 0.15, 0.0, 0.85],
        color_outer: [2.0, 1.9, 1.8, 0.50],
        fill_and_range: [0.35, 10_000.0, 1.0, 0.0],
        ambient_tint: [0.9, 0.85, 0.8, 1.0],
        ..Default::default()
    });
    setup_classic_ps2_fog(&ctx, 0x78);

    let render_ps66 = |ctx: &RenderContext, close_flag: bool, png: &str| -> Vec<u8> {
        let mut flags = EventFlags::new();
        if close_flag {
            flags.set(FLAG_LABYRINTH_ELEVATOR_CLOSE, true);
        }
        let mut mgr = StageModelManager::new();
        let mut last = mgr.tick(&StageModelTickInput {
            stage_id: 34,
            dt_secs: 1.0 / 60.0,
            flags: &flags,
            enable_sh2ee_fixes: false,
            sixty_fps_mode: true,
            room_id: Some(0x78),
            camera_pos_mm: Some([ps_eye.x, ps_eye.y, ps_eye.z]),
            player_pos_mm: None,
            retract_doorway_piston: false,
        });
        if close_flag {
            for _ in 0..120 {
                last = mgr.tick(&StageModelTickInput {
                    stage_id: 34,
                    dt_secs: 1.0 / 60.0,
                    flags: &flags,
                    enable_sh2ee_fixes: false,
                    sixty_fps_mode: true,
                    room_id: Some(0x78),
                    camera_pos_mm: Some([ps_eye.x, ps_eye.y, ps_eye.z]),
                    player_pos_mm: None,
                    retract_doorway_piston: false,
                });
            }
        }
        let mut cache = CampaignStageModelCache::new();
        cache.sync_active_models(ctx, &last.instances, WorldTextureQuality::OriginalPs2);
        cache.evaluate_transforms(0.0, false);
        let mut char_items = Vec::new();
        cache.collect_draw_items(&mut char_items);
        let map_item = MapDrawItem {
            gpu_map: &ps66_assets.gpu_map,
            texture_bind_groups: Some(&ps66_assets.texture_bind_groups),
        };
        ctx.render_scene_multi_map(&[map_item], &char_items);
        let rgba = readback_ldr(ctx, png);
        save_preview_png_in_env_dir("SH2_413_PROOF_DIR", png, &rgba, 640, 360);
        rgba
    };
    let ps_open = render_ps66(&ctx, false, "sh2_413_ps66_gate_open.png");
    let ps_closed = render_ps66(&ctx, true, "sh2_413_ps66_gate_closed.png");
    let ps_diff = count_diff_pixels_gt(&ps_open, &ps_closed, 4);
    assert!(
        ps_diff > 1_000,
        "ps66 b_ell.mdl open (450 mm) vs closed (0 mm) must differ visibly (diff={ps_diff})"
    );

    // 3. `rr87` locked grating shutter (`W_STG42_A3` barrier at `Z = 20116`).
    let rr87_assets = MapTierAssets::from_map(
        &ctx,
        load_map_for_quality_from_roots("bg/rr/rr87.map", "rr87", WorldTextureQuality::OriginalPs2)
            .expect("load rr87.map"),
    );
    let rr_eye = glam::Vec3::new(16_300.0, -900.0, 20_605.75);
    let rr_tgt = glam::Vec3::new(16_526.14, -750.0, 19_906.3);
    let rr_view = glam::Mat4::look_at_rh(rr_eye, rr_tgt, glam::Vec3::NEG_Y);
    ctx.update_camera(proj * rr_view, inv_proj, rr_eye);
    let rr_fwd = (rr_tgt - rr_eye).normalize_or(glam::Vec3::NEG_Z);
    ctx.update_spotlight(&SpotlightUniforms {
        position: [rr_eye.x, rr_eye.y, rr_eye.z, 1.0],
        direction_inner: [rr_fwd.x, rr_fwd.y, rr_fwd.z, 0.85],
        color_outer: [1.8, 1.8, 1.8, 0.50],
        fill_and_range: [0.28, 9_000.0, 1.0, 0.0],
        ambient_tint: [0.85, 0.85, 0.85, 1.0],
        ..Default::default()
    });
    setup_classic_ps2_fog(&ctx, 0xa3);
    ctx.render_scene_multi_map(
        &[MapDrawItem {
            gpu_map: &rr87_assets.gpu_map,
            texture_bind_groups: Some(&rr87_assets.texture_bind_groups),
        }],
        &[],
    );
    let rr_rgba = readback_ldr(&ctx, "sh2_413_rr87_shutter.png");
    save_preview_png_in_env_dir(
        "SH2_413_PROOF_DIR",
        "sh2_413_rr87_shutter.png",
        &rr_rgba,
        640,
        360,
    );

    // 4. `hp178` Brookhaven Otherworld 1F corridor at `HOSPITAL_OTHERWORLD_1F_HP178_POSE`.
    let hp178_assets = MapTierAssets::from_map(
        &ctx,
        load_map_for_quality_from_roots(
            "bg/hp/hp178.map",
            "hp178",
            WorldTextureQuality::OriginalPs2,
        )
        .expect("load hp178.map"),
    );
    let hp_eye = glam::Vec3::new(-105_100.0, -1_350.0, -260_200.0);
    let hp_tgt = glam::Vec3::new(-102_000.0, -1_100.0, -260_200.0);
    let hp_view = glam::Mat4::look_at_rh(hp_eye, hp_tgt, glam::Vec3::NEG_Y);
    ctx.update_camera(proj * hp_view, inv_proj, hp_eye);
    let hp_fwd = (hp_tgt - hp_eye).normalize_or(glam::Vec3::X);
    ctx.update_spotlight(&SpotlightUniforms {
        position: [hp_eye.x, hp_eye.y, hp_eye.z, 1.0],
        direction_inner: [hp_fwd.x, hp_fwd.y, hp_fwd.z, 0.85],
        color_outer: [1.9, 1.85, 1.75, 0.50],
        fill_and_range: [0.30, 10_000.0, 1.0, 0.0],
        ambient_tint: [0.85, 0.85, 0.85, 1.0],
        ..Default::default()
    });
    ctx.update_fog(&FogUniforms {
        fog_near: 3_000.0,
        fog_far: 7_500.0,
        density: 1.0,
        fog_color: [0.02, 0.02, 0.02, 1.0],
        ..Default::default()
    });
    ctx.render_scene_multi_map(
        &[MapDrawItem {
            gpu_map: &hp178_assets.gpu_map,
            texture_bind_groups: Some(&hp178_assets.texture_bind_groups),
        }],
        &[],
    );
    let hp_rgba = readback_ldr(&ctx, "sh2_413_hp178_otherworld.png");
    save_preview_png_in_env_dir(
        "SH2_413_PROOF_DIR",
        "sh2_413_hp178_otherworld.png",
        &hp_rgba,
        640,
        360,
    );
}
