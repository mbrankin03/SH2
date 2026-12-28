//! Retail-asset & headless GPU visual proof tests for `SH2-268`:
//! - `Effect/ef_stage.c` GunFire (12-vane radial cone) & GunSmoke (expanding billboard +
//!   `EFCTDecreaseAlpha` decay) rendered with authentic retail `data/pic/effect/playable0.tbn2`.
//! - `sh2shd/` (`shadow_env`, `shadow_off`, `self_shadow`, `JamesSelfShadowExclusion`,
//!   `compute_drop_shadow_height_range` + `evaluate_drop_shadow_height_alpha`) on retail `jms.kg1`.

use std::path::{Path, PathBuf};

use glam::{Mat4, Vec3};
use sh2_assets::formats::kg::parse_kg;
use sh2_assets::formats::texture::decode_texture_bytes;
use sh2_assets::TextureLoader;
use sh2_core::config::ShadowQualityMode;
use sh2_core::effects::{
    FxRng, GunFxSystem, GunFxWeaponKind, GUN_FIRE_UV_RECT, GUN_SMOKE_UV_TILES,
};
use sh2_renderer::effects::{append_gun_fx_quads, GUN_FX_ATLAS_PATH, GUN_FX_TEXTURE_SLOT};
use sh2_renderer::light::SpotlightUniforms;
use sh2_renderer::post::{PostUniforms, POST_FLAG_ACES_TONEMAP};
use sh2_renderer::shadow::{
    build_character_shadow_volumes, CharacterShadowBuildInput, ShadowCompositeMode, ShadowOffWork,
    ShadowVolumeScratch,
};
use sh2_renderer::{RenderContext, RendererConfig};

use super::harness::{mean_luma, readback_ldr_rgba8, save_png_rgba, upload_map_for_tier};

fn find_retail_data_dir() -> Option<PathBuf> {
    if let Ok(env_dir) = std::env::var("SH2_DATA_DIR") {
        let p = PathBuf::from(env_dir);
        if p.join(GUN_FX_ATLAS_PATH).is_file() {
            return Some(p);
        }
        let nested = p.join("data");
        if nested.join(GUN_FX_ATLAS_PATH).is_file() {
            return Some(nested);
        }
    }
    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let candidates = [
        manifest_dir.join("../../Silent-Hill-2-Restless-Dreams_Win_EN_Full-Rip/Silent Hill 2/data"),
        manifest_dir.join("../../Silent-Hill-2-Restless-Dreams_Win_EN_Full-Rip/data"),
    ];
    candidates
        .into_iter()
        .find(|p| p.join(GUN_FX_ATLAS_PATH).is_file())
}

fn proof_dir() -> Option<PathBuf> {
    std::env::var("SH2_268_PROOF_DIR").ok().map(PathBuf::from)
}

fn tile_nonzero_alpha_pixels(rgba: &[u8], w: usize, h: usize, uv: [f32; 4]) -> usize {
    let u0 = uv[0].min(uv[2]);
    let u1 = uv[0].max(uv[2]);
    let v0 = uv[1].min(uv[3]);
    let v1 = uv[1].max(uv[3]);
    let x0 = ((u0 * w as f32).floor() as usize).min(w);
    let x1 = ((u1 * w as f32).ceil() as usize).min(w);
    let y0 = ((v0 * h as f32).floor() as usize).min(h);
    let y1 = ((v1 * h as f32).ceil() as usize).min(h);
    let mut count = 0;
    for y in y0..y1 {
        for x in x0..x1 {
            let a = rgba[(y * w + x) * 4 + 3];
            if a > 8 {
                count += 1;
            }
        }
    }
    count
}

fn setup_room_camera(ctx: &RenderContext, eye: Vec3, target: Vec3) -> (Vec3, Vec3) {
    let up = Vec3::NEG_Y; // PS2 Y-down world
    let forward = (target - eye).normalize();
    let right = forward.cross(up).normalize();
    let cam_up = right.cross(forward).normalize();
    let view = Mat4::look_at_rh(eye, target, up);
    let (proj, inv_proj) = ctx.perspective_projection(55.0_f32.to_radians(), 50.0, 50_000.0);
    ctx.update_camera_with_mode(proj * view, inv_proj, eye, 0.0);
    (right, cam_up)
}

fn configure_mode(ctx: &RenderContext, enhanced: bool) {
    let post = PostUniforms {
        flags: if enhanced { POST_FLAG_ACES_TONEMAP } else { 0 },
        ..Default::default()
    };
    ctx.update_post(&post);
    ctx.update_shadow_config(ShadowQualityMode::ClassicPs2Stencil, 170.0 / 255.0, 1.0);
    ctx.set_soft_shadow_blur_enabled(enhanced);
    ctx.set_shadow_composite_mode(ShadowCompositeMode::Subtractive);
    ctx.set_room_clear_color(false, None);
}

fn save_if_requested(dir: Option<&Path>, filename: &str, w: u32, h: u32, rgba: &[u8]) {
    if let Some(d) = dir {
        save_png_rgba(&d.join(filename), w, h, rgba);
    }
}

#[test]
fn test_sh2_268_gun_fx_and_shadow_parity_visual_proof() {
    let Some(data_dir) = find_retail_data_dir() else {
        eprintln!("Skipping SH2-268 retail test: retail data dir not found");
        return;
    };

    // 1. Decode authentic retail `data/pic/effect/playable0.tbn2` and verify UV cells
    let atlas_path = data_dir.join(GUN_FX_ATLAS_PATH);
    let atlas_bytes = std::fs::read(&atlas_path).expect("read playable0.tbn2");
    let atlas = decode_texture_bytes(&atlas_bytes, &atlas_path).expect("decode playable0.tbn2");
    assert_eq!((atlas.width, atlas.height), (512, 512));
    assert!(
        tile_nonzero_alpha_pixels(&atlas.rgba, atlas.width, atlas.height, GUN_FIRE_UV_RECT) > 100,
        "playable0.tbn2 GunFire cell (2,6) must contain non-zero alpha texels"
    );
    for (idx, tile) in GUN_SMOKE_UV_TILES.iter().enumerate() {
        assert!(
            tile_nonzero_alpha_pixels(&atlas.rgba, atlas.width, atlas.height, *tile) > 100,
            "playable0.tbn2 GunSmoke tile {idx} must contain non-zero alpha texels"
        );
    }

    let out_dir = proof_dir();
    if let Some(ref d) = out_dir {
        save_png_rgba(
            &d.join("SH2-268_playable0_atlas.png"),
            atlas.width as u32,
            atlas.height as u32,
            &atlas.rgba,
        );
    }

    let Some(mut ctx) = RenderContext::new_headless(RendererConfig {
        width: 640,
        height: 480,
        enable_hdr: true,
        enable_fog: false,
        enable_post: true,
    }) else {
        eprintln!("Skipping SH2-268 GPU visual proof: no headless adapter available");
        return;
    };

    // Upload retail `playable0.tbn2` to GunFX slot (`FxTextureSlot::Smoke`)
    ctx.upload_billboard_fx_texture(
        GUN_FX_TEXTURE_SLOT,
        &atlas.rgba,
        atlas.width as u32,
        atlas.height as u32,
    );

    // Load retail restroom `er01.map` for authentic architectural backdrop
    let loader = TextureLoader::new(&data_dir, None::<&Path>);
    let (gpu_map, tex_bgs) = upload_map_for_tier(&ctx, &loader, "bg/er/er01.map", "er01", false);

    // Dim moody room lighting so additive GunFire/GunSmoke pops clearly against real er01 walls/tiles
    let gun_spot = SpotlightUniforms {
        ambient_tint: [0.45, 0.45, 0.48, 1.0],
        color_outer: [0.65, 0.65, 0.60, 0.5],
        position: [-18_100.0, -1450.0, 18_900.0, 1.0],
        direction_inner: [-0.85, 0.15, 0.50, 0.85],
        fill_and_range: [0.22, 6000.0, 0.0, 0.0],
        ..Default::default()
    };
    ctx.update_spotlight(&gun_spot);

    // Inside er01 restroom (`james_pos = (-19350, 0, 19800)`)
    let muzzle_pos = Vec3::new(-19_300.0, -1100.0, 19_650.0);
    let cam_eye = Vec3::new(-18_250.0, -1350.0, 18_950.0);
    let (cam_right, cam_up) = setup_room_camera(&ctx, cam_eye, muzzle_pos);

    let mut rng = FxRng::new(268);
    let mut gun_sys = GunFxSystem::default();
    gun_sys.spawn_gunshot(
        muzzle_pos,
        Vec3::new(-0.35, 0.0, 0.93).normalize(),
        GunFxWeaponKind::Shotgun,
        true,
        true,
        &mut rng,
    );
    let mut gun_quads = Vec::new();
    append_gun_fx_quads(&gun_sys, cam_right, cam_up, &mut gun_quads);
    assert_eq!(gun_quads.len(), 15);

    // Baseline frame (no GunFX) vs Vanilla PS2 GunFX vs Enhanced GunFX
    ctx.update_billboard_fx_batches(&[], &[]);
    ctx.update_shadow_volumes(&[], &[], 0.0);
    configure_mode(&ctx, false);
    ctx.render_scene(Some(&gpu_map), Some(&tex_bgs), &[]);
    let baseline_luma = mean_luma(&readback_ldr_rgba8(&ctx));

    ctx.update_billboard_fx_batches(&[(GUN_FX_TEXTURE_SLOT, &gun_quads)], &[]);
    ctx.render_scene(Some(&gpu_map), Some(&tex_bgs), &[]);
    let gun_vanilla = readback_ldr_rgba8(&ctx);
    assert!(
        mean_luma(&gun_vanilla) > baseline_luma,
        "GunFire + GunSmoke additive quads must brighten the frame"
    );
    save_if_requested(
        out_dir.as_deref(),
        "SH2-268_gun_fx_vanilla.png",
        ctx.config.width,
        ctx.config.height,
        &gun_vanilla,
    );

    configure_mode(&ctx, true);
    ctx.render_scene(Some(&gpu_map), Some(&tex_bgs), &[]);
    let gun_enhanced = readback_ldr_rgba8(&ctx);
    assert!(mean_luma(&gun_enhanced) > 2.0);
    save_if_requested(
        out_dir.as_deref(),
        "SH2-268_gun_fx_enhanced.png",
        ctx.config.width,
        ctx.config.height,
        &gun_enhanced,
    );

    // 2. Shadow parity visual proof using real retail `hhh_jms.kg1` + `build_character_shadow_volumes`
    ctx.update_billboard_fx_batches(&[], &[]);
    let jms_kg_bytes =
        std::fs::read(data_dir.join("chr/jms/hhh_jms.kg1")).expect("read hhh_jms.kg1");
    let jms_kg = parse_kg(&jms_kg_bytes).expect("parse hhh_jms.kg1");

    let floor_y = 0.0_f32;
    let chara_pos = Vec3::new(-19_350.0, floor_y, 19_800.0);
    let mut bone_mats = vec![Mat4::from_translation(chara_pos).to_cols_array_2d(); 64];
    // Pose head (bone 8), pelvis (bone 3), and feet (bones 0x1d/0x1e) in PS2 Y-down mm
    bone_mats[3][3][1] = floor_y - 900.0;
    bone_mats[8][3][1] = floor_y - 1600.0;
    bone_mats[0x1d][3][1] = floor_y;
    bone_mats[0x1e][3][1] = floor_y;

    let mut shadow_off = ShadowOffWork::default();
    let mut scratch = ShadowVolumeScratch::default();
    let mut stencil_verts = Vec::new();
    let mut drop_verts = Vec::new();

    // Stage 0x0c, Room 0x01 -> retail `FUN_005ac920:5808` sets `shadow_type = 3` (self-parallel + Head exclusion `[8, 0x0f]`;
    // prototype `SLUS_202.28` `0x0027f1b0` used `2` = UpperBody).
    let input = CharacterShadowBuildInput {
        kg: &jms_kg,
        bone_matrices: &bone_mats,
        chara_id: 0x100,
        sub_id: 0,
        stage_id: 0x0c,
        room_id: 0x01,
        caller_shadow_type: 0,
        drama_demo_number: 0,
        event_progress: 0,
        jms_spot_on: true,
        chara_pos_mm: chara_pos,
        ground_y_mm: floor_y,
        view_pos_mm: cam_eye,
        light_pos_mm: Vec3::new(-18_600.0, -2200.0, 19_100.0),
        parallel_light_dir: None,
        drop_light_dir: Vec3::new(0.35, 1.0, 0.25).normalize(),
        drop_floor_bias_mm: sh2_renderer::shadow::DROP_SHADOW_FLOOR_BIAS_MM,
    };
    let build = build_character_shadow_volumes(
        &input,
        &mut shadow_off,
        &mut scratch,
        &mut stencil_verts,
        &mut drop_verts,
    );
    assert_eq!(build.effective_shadow_type, 3);
    assert!(!build.all_parts_suppressed);
    assert!(build.excluded_parts.contains(&0x0f));
    assert!(!stencil_verts.is_empty());
    assert!(!drop_verts.is_empty());
    assert!(
        drop_verts.iter().any(|v| v.alpha < 0.99),
        "drop shadow vertices above feet must have height-attenuated alpha < 1.0"
    );

    // Brighten room lighting so the floor drop shadow & stencil shadow are clearly visible on er01 tiles
    let shd_spot = SpotlightUniforms {
        ambient_tint: [0.75, 0.75, 0.72, 1.0],
        color_outer: [0.9, 0.9, 0.85, 0.4],
        position: [-18_100.0, -1800.0, 18_800.0, 1.0],
        direction_inner: [-0.6, 0.55, 0.55, 0.8],
        fill_and_range: [0.45, 8000.0, 0.0, 0.0],
        ..Default::default()
    };
    ctx.update_spotlight(&shd_spot);

    let shd_cam_eye = Vec3::new(-18_250.0, -1650.0, 18_800.0);
    setup_room_camera(&ctx, shd_cam_eye, Vec3::new(-19_350.0, -150.0, 19_800.0));
    ctx.update_shadow_volumes(&stencil_verts, &drop_verts, 170.0 / 255.0);

    configure_mode(&ctx, false);
    ctx.render_scene(Some(&gpu_map), Some(&tex_bgs), &[]);
    let shd_vanilla = readback_ldr_rgba8(&ctx);
    assert!(mean_luma(&shd_vanilla) > 5.0);
    save_if_requested(
        out_dir.as_deref(),
        "SH2-268_shadow_vanilla.png",
        ctx.config.width,
        ctx.config.height,
        &shd_vanilla,
    );

    configure_mode(&ctx, true);
    ctx.render_scene(Some(&gpu_map), Some(&tex_bgs), &[]);
    let shd_enhanced = readback_ldr_rgba8(&ctx);
    assert!(mean_luma(&shd_enhanced) > 5.0);
    save_if_requested(
        out_dir.as_deref(),
        "SH2-268_shadow_enhanced.png",
        ctx.config.width,
        ctx.config.height,
        &shd_enhanced,
    );
}
