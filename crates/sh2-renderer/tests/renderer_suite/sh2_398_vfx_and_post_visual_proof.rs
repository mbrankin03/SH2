//! Retail-asset & headless GPU visual proof tests for `SH2-398`:
//! 1. `sh2gfw_Swap_GlowSoft` (`0x00178d60`, `sh2pc.exe` `0x00578f80` `RR91_GLOW_SOFT_PARAMS`)
//!    additive bloom in Hotel Room 312 (`bg/rr/rr91.map`).
//! 2. `sh2gfw_Filter_Blur` (`enSetBlur` `0x00146c30` -> `0x60`) & `sh2gfw_Filter_Dark_Blur`
//!    (`0x00177680`, `POST_FLAG_DARK_BLUR`, `ATST = 3 LEQUAL` dark-only temporal trails).
//! 3. Squashed Creeper 2D decal (`pic/effect/msi00.tbn2`, `enEfctDrawTYU2D` `0x00150630`),
//!    Eddie revolver gunfire + 6 casings (`EFCTSetGunFireEddie` `0x0013c0d0`,
//!    `EFCTSetDischargeCartridgeEddie` `0x00222940`), Broken Glass (`glas03.tbn2`), Rising Smoke
//!    (`playable0.tbn2`), and Ambient Fly (`fly1.tbn2`).

use std::path::{Path, PathBuf};

use glam::{Mat4, Vec3};
use sh2_assets::TextureLoader;
use sh2_core::ai::creatures::insects::AmbientFlyController;
use sh2_core::effects::{
    FxRng, GlassBreakSystem, GunFxSystem, GunFxWeaponKind, ShellCasingSystem, SmokeSystem,
    SquashedCreeperDecalSystem, SQUASHED_CREEPER_TEX_PATH,
};
use sh2_renderer::effects::{
    append_gun_fx_quads, append_shell_casing_quads, append_smoke_systems_quads,
    append_squashed_creeper_quads, solid_white_fx_slot, FxTextureSlot, GpuFxQuad,
    ShellCasingLighting, GUN_FX_ATLAS_PATH, GUN_FX_TEXTURE_SLOT,
};
use sh2_renderer::light::SpotlightUniforms;
use sh2_renderer::post::{
    ps2_filter_blur_alpha_for_dt, FilterDarkBlurParams, PostUniforms, POST_FLAG_DARK_BLUR,
    PS2_FILTER_BLUR_EN_ALPHA_U8, RR91_GLOW_SOFT_PARAMS,
};
use sh2_renderer::{RenderContext, RendererConfig};

use super::harness::{readback_ldr_rgba8, save_png_rgba, upload_map_for_tier};

fn find_retail_data_dir() -> Option<PathBuf> {
    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let candidates = [
        manifest_dir.join("../../Silent-Hill-2-Restless-Dreams_Win_EN_Full-Rip/Silent Hill 2/data"),
        manifest_dir.join("../../Silent-Hill-2-Restless-Dreams_Win_EN_Full-Rip/data"),
    ];
    candidates
        .into_iter()
        .find(|p| p.join("bg/rr/rr91.map").is_file() && p.join("pic/effect/msi00.tbn2").is_file())
}

fn proof_dir() -> Option<PathBuf> {
    std::env::var("SH2_398_PROOF_DIR").ok().map(PathBuf::from)
}

fn save_if_requested(dir: Option<&Path>, filename: &str, w: u32, h: u32, rgba: &[u8]) {
    if let Some(d) = dir {
        save_png_rgba(&d.join(filename), w, h, rgba);
    }
}

fn setup_camera(ctx: &RenderContext, eye: Vec3, target: Vec3) {
    let view = Mat4::look_at_rh(eye, target, Vec3::NEG_Y);
    let (proj, inv_proj) = ctx.perspective_projection(55.0_f32.to_radians(), 50.0, 50_000.0);
    ctx.update_camera_with_mode(proj * view, inv_proj, eye, 0.0);
}

fn count_differing_pixels(a: &[u8], b: &[u8], threshold: u8) -> usize {
    a.as_chunks::<4>()
        .0
        .iter()
        .zip(b.as_chunks::<4>().0.iter())
        .filter(|(pa, pb)| {
            pa[0].abs_diff(pb[0]) > threshold
                || pa[1].abs_diff(pb[1]) > threshold
                || pa[2].abs_diff(pb[2]) > threshold
        })
        .count()
}

#[test]
fn sh2_398_rr91_glow_soft_and_dark_blur_visual_proof() {
    let Some(data_dir) = find_retail_data_dir() else {
        eprintln!("SKIP sh2_398_rr91_glow_soft_and_dark_blur_visual_proof: retail assets absent");
        return;
    };
    let (w, h) = (480, 360);
    let ctx = RenderContext::new_headless(RendererConfig {
        width: w,
        height: h,
        enable_fog: false,
        ..Default::default()
    })
    .expect("create headless RenderContext");
    let tex_loader = TextureLoader::new(&data_dir, None::<&Path>);
    let (gpu_map, tex_bgs) =
        upload_map_for_tier(&ctx, &tex_loader, "bg/rr/rr91.map", "rr91", false);

    // Place camera inside Hotel Room 312 (`rr91.cam` first rail center, looking across the room).
    let cam_bytes = std::fs::read(data_dir.join("bg/rr/rr91.cam")).expect("read rr91.cam");
    let cam_file = sh2_assets::formats::cam::parse_cam(&cam_bytes).expect("parse rr91.cam");
    let rec = &cam_file.records[0];
    let cx = (rec.lim_rd.x0 + rec.lim_rd.x1) * 0.5;
    let cz = (rec.lim_rd.z0 + rec.lim_rd.z1) * 0.5;
    let eye = Vec3::new(cx, -1_500.0, cz);
    let target = Vec3::new(
        (rec.lim_sw.x0 + rec.lim_sw.x1) * 0.5,
        -1_100.0,
        (rec.lim_sw.z0 + rec.lim_sw.z1) * 0.5,
    );
    let light_dir = (target - eye).normalize();
    ctx.update_spotlight(&SpotlightUniforms {
        ambient_tint: [1.35, 1.35, 1.30, 1.0],
        color_outer: [1.5, 1.48, 1.42, 0.25],
        position: [eye.x, eye.y, eye.z, 1.0],
        direction_inner: [light_dir.x, light_dir.y, light_dir.z, 0.72],
        fill_and_range: [0.85, 10_000.0, 0.0, 0.0],
        ..Default::default()
    });
    setup_camera(&ctx, eye, target);
    ctx.set_room_clear_color(false, Some([235, 240, 248, 255]));

    // 1. Baseline rr91 without Swap_GlowSoft
    ctx.update_post(&PostUniforms {
        flags: 0,
        exposure: 1.55,
        grain_intensity: 0.0,
        ..Default::default()
    });
    ctx.render_scene(Some(&gpu_map), Some(&tex_bgs), &[]);
    let base_rgba = readback_ldr_rgba8(&ctx);

    // 2. rr91 with exact `sh2pc.exe` `0x00578f80` `RR91_GLOW_SOFT_PARAMS`
    let p = RR91_GLOW_SOFT_PARAMS;
    ctx.update_post(&PostUniforms {
        flags: 0,
        exposure: 1.55,
        grain_intensity: 0.0,
        glow_threshold: f32::from(p.aref) / 255.0,
        glow_strength: f32::from(p.blend_alpha) / 128.0,
        glow_step_px: p.step_param as f32 * 0.25,
        ..Default::default()
    });
    ctx.render_scene(Some(&gpu_map), Some(&tex_bgs), &[]);
    let glow_rgba = readback_ldr_rgba8(&ctx);

    let glow_diff = count_differing_pixels(&base_rgba, &glow_rgba, 2);
    let max_luma = base_rgba
        .as_chunks::<4>()
        .0
        .iter()
        .map(|p| (0.3 * p[0] as f32 + 0.6 * p[1] as f32 + 0.1 * p[2] as f32) / 255.0)
        .fold(0.0f32, f32::max);
    let out = proof_dir();
    save_if_requested(out.as_deref(), "rr91_base.png", w, h, &base_rgba);
    save_if_requested(out.as_deref(), "rr91_glow_soft.png", w, h, &glow_rgba);
    assert!(
        glow_diff > 100,
        "RR91_GLOW_SOFT_PARAMS bloom must visibly brighten high-luma pixels (diff={glow_diff}, max_luma={max_luma:.3}, eye={eye:?}, target={target:?})"
    );

    // 3. `sh2gfw_Filter_Dark_Blur` (`0x00177680`): frame 1 at `eye`, frame 2 shifted camera.
    let dark_params = FilterDarkBlurParams {
        blend_alpha: PS2_FILTER_BLUR_EN_ALPHA_U8,
        aref: 0x60,
    };
    setup_camera(&ctx, eye, target);
    ctx.update_post(&PostUniforms {
        flags: POST_FLAG_DARK_BLUR,
        exposure: 1.35,
        grain_intensity: 0.0,
        frame_count: 1,
        motion_blur_strength: dark_params.blend_weight_for_dt(1.0 / 30.0),
        photo_params: [0.0, dark_params.threshold(), 0.0, 0.0],
        ..Default::default()
    });
    ctx.render_scene(Some(&gpu_map), Some(&tex_bgs), &[]);
    setup_camera(&ctx, eye + Vec3::new(600.0, 0.0, 0.0), target);
    ctx.update_post(&PostUniforms {
        flags: POST_FLAG_DARK_BLUR,
        exposure: 1.35,
        grain_intensity: 0.0,
        frame_count: 2,
        motion_blur_strength: dark_params.blend_weight_for_dt(1.0 / 30.0),
        photo_params: [0.0, dark_params.threshold(), 0.0, 0.0],
        ..Default::default()
    });
    ctx.render_scene(Some(&gpu_map), Some(&tex_bgs), &[]);
    let dark_blur_rgba = readback_ldr_rgba8(&ctx);

    // Compare against full `enSetBlur` (`0x60` -> `0.75` at 30 Hz) over the identical camera jump:
    // frame 3 primes `prev_frame_texture` with `enSetBlur` active; frame 4 shifts camera.
    let en_alpha = ps2_filter_blur_alpha_for_dt(PS2_FILTER_BLUR_EN_ALPHA_U8, 1.0 / 30.0);
    setup_camera(&ctx, eye, target);
    ctx.update_post(&PostUniforms {
        flags: 0,
        exposure: 1.35,
        grain_intensity: 0.0,
        frame_count: 3,
        motion_blur_strength: en_alpha,
        ..Default::default()
    });
    ctx.render_scene(Some(&gpu_map), Some(&tex_bgs), &[]);
    setup_camera(&ctx, eye + Vec3::new(600.0, 0.0, 0.0), target);
    ctx.update_post(&PostUniforms {
        flags: 0,
        exposure: 1.35,
        grain_intensity: 0.0,
        frame_count: 4,
        motion_blur_strength: en_alpha,
        ..Default::default()
    });
    ctx.render_scene(Some(&gpu_map), Some(&tex_bgs), &[]);
    let en_blur_rgba = readback_ldr_rgba8(&ctx);

    let blur_mode_diff = count_differing_pixels(&dark_blur_rgba, &en_blur_rgba, 2);
    assert!(
        blur_mode_diff > 50,
        "Filter_Dark_Blur must selectively mask bright pixels vs full enSetBlur (diff={blur_mode_diff})"
    );

    save_if_requested(
        out.as_deref(),
        "dark_blur_00177680.png",
        w,
        h,
        &dark_blur_rgba,
    );
    save_if_requested(
        out.as_deref(),
        "en_set_blur_00146c30.png",
        w,
        h,
        &en_blur_rgba,
    );
}

#[test]
fn sh2_398_squashed_creeper_eddie_casings_and_vfx_spawners_visual_proof() {
    let Some(data_dir) = find_retail_data_dir() else {
        eprintln!(
            "SKIP sh2_398_squashed_creeper_eddie_casings_and_vfx_spawners_visual_proof: retail assets absent"
        );
        return;
    };
    let (w, h) = (480, 360);
    let mut ctx = RenderContext::new_headless(RendererConfig {
        width: w,
        height: h,
        enable_fog: false,
        ..Default::default()
    })
    .expect("create headless RenderContext");
    let tex_loader = TextureLoader::new(&data_dir, None::<&Path>);

    // Upload real retail textures: msi00.tbn2, playable0.tbn2, glas03.tbn2, fly1.tbn2
    for (slot, path) in [
        (FxTextureSlot::SquashedCreeper, SQUASHED_CREEPER_TEX_PATH),
        (GUN_FX_TEXTURE_SLOT, GUN_FX_ATLAS_PATH),
        (FxTextureSlot::Glass, "pic/effect/glas03.tbn2"),
        (FxTextureSlot::Insect, "pic/effect/fly1.tbn2"),
    ] {
        let tex = tex_loader
            .load_texture_for_quality(path, false, false)
            .unwrap_or_else(|e| panic!("decode retail {path}: {e}"));
        ctx.upload_billboard_fx_texture(slot, &tex.rgba, tex.width as u32, tex.height as u32);
    }

    let eye = Vec3::new(0.0, -500.0, -650.0);
    let target = Vec3::new(0.0, -100.0, 0.0);
    setup_camera(&ctx, eye, target);
    ctx.set_room_clear_color(true, Some([20, 23, 28, 255]));
    ctx.update_post(&PostUniforms {
        flags: 0,
        grain_intensity: 0.0,
        ..Default::default()
    });

    // Empty baseline
    ctx.render_scene(None, None, &[]);
    let empty_rgba = readback_ldr_rgba8(&ctx);

    let mut rng = FxRng::new(0x398);
    let lighting = ShellCasingLighting {
        ambient_rgb: [0.85, 0.85, 0.85],
        ..Default::default()
    };

    // 1. Squashed Creeper 2D decals (`enEfctSetTYU2D` / `enEfctDrawTYU2D` `msi00.tbn2`)
    let mut decals = SquashedCreeperDecalSystem::default();
    decals.spawn(Vec3::new(-180.0, 0.0, 0.0), Vec3::new(0.0, 0.35, 0.0));
    decals.spawn(Vec3::new(160.0, 0.0, 60.0), Vec3::new(0.0, -0.8, 0.0));
    let mut decal_quads = Vec::new();
    append_squashed_creeper_quads(&decals, &lighting, &mut decal_quads);

    // 2. Eddie gunfire flash (`EFCTSetGunFireEddie`) + 6 revolver casings (`EFCTSetDischargeCartridgeEddie`)
    let mut gun_fx = GunFxSystem::default();
    gun_fx.spawn_gunshot(
        Vec3::new(-120.0, -240.0, 0.0),
        Vec3::Z,
        GunFxWeaponKind::Handgun,
        false,
        true,
        &mut rng,
    );
    let mut gun_quads = Vec::new();
    append_gun_fx_quads(&gun_fx, Vec3::X, Vec3::NEG_Y, &mut gun_quads);

    let mut shells = ShellCasingSystem::default();
    shells.spawn_eddie_revolver_casings(Vec3::new(0.0, -220.0, 0.0), 0.25, &mut rng);
    shells.step(0.08, 0.0);
    let mut shell_quads = Vec::new();
    append_shell_casing_quads(&shells, &lighting, &mut shell_quads);

    // 3. Broken Glass (`ef_broken_glass.c`) + Rising Smoke (`ef_smoke.c`) + Ambient Fly (`en_fly.c`)
    let mut glass = GlassBreakSystem::default();
    glass.trigger_window_burst(
        Vec3::new(150.0, -250.0, 80.0),
        Vec3::new(-0.3, -0.5, -0.8),
        &mut rng,
    );
    glass.step(0.12, 0.0, &mut rng);
    let mut glass_quads = Vec::new();
    for wb in &glass.window_bursts {
        for p in &wb.particles {
            glass_quads.push(GpuFxQuad::from_broken_glass_particle(p, wb.dir_angle));
        }
    }

    let mut smoke = SmokeSystem::new(Vec3::new(40.0, -140.0, 120.0), &mut rng);
    smoke.step(0.25);
    let mut smoke_quads = Vec::new();
    append_smoke_systems_quads(&[smoke], &mut smoke_quads);

    let mut fly = AmbientFlyController::new(Vec3::new(0.0, -320.0, -80.0), 0.5);
    fly.update(4.0, 0.01, 1.0 / 30.0);
    let fly_quads = [GpuFxQuad::from_ambient_fly(&fly)];

    ctx.update_billboard_fx_batches(
        &[(GUN_FX_TEXTURE_SLOT, &gun_quads)],
        &[
            (FxTextureSlot::SquashedCreeper, &decal_quads),
            (solid_white_fx_slot(), &shell_quads),
            (FxTextureSlot::Glass, &glass_quads),
            (FxTextureSlot::Smoke, &smoke_quads),
            (FxTextureSlot::Insect, &fly_quads),
        ],
    );
    ctx.render_scene(None, None, &[]);
    let vfx_rgba = readback_ldr_rgba8(&ctx);

    let lit_pixels = count_differing_pixels(&empty_rgba, &vfx_rgba, 4);
    assert!(
        lit_pixels > 500,
        "SH2-398 VFX showcase (msi00 decal, Eddie flash/casings, glass, smoke, fly) must render visibly (diff={lit_pixels})"
    );
    save_if_requested(
        proof_dir().as_deref(),
        "sh2_398_vfx_showcase.png",
        w,
        h,
        &vfx_rgba,
    );
}
