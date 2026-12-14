//! End-to-end GPU verification & visual proof suite for `SH2-283`:
//! - Angela's staircase Fire & Smoke (`fire01.tbn2` + `playable0.tbn2`, Vanilla PS2 vs Enhanced)
//! - Combat Ballistic VFX: brass shell casings (`FxTextureSlot::SolidWhite`), impact sparks
//!   (`spark.tbn2`), and GunFire/GunSmoke (`playable0.tbn2`, zero slot collision)
//! - Indoor/Boat Water Ripples (`water40.tbn2`) & 6-droplet Radial Splashes (`sprash.tbn2`)
//! - Toluca Lake Rowboat Interior Water Occlusion Mask (`Effect2/hh_class_boatmask.c` +
//!   `boatmask.tbn2` + `boat.mdl` + `LakeWaterPipeline`, proving water is occluded inside the hull)
//!
//! Set `SH2_283_PROOF_DIR=/path/to/dir` to save deterministic offscreen verification PNGs.

use std::path::{Path, PathBuf};

use glam::{Mat4, Vec3};
use sh2_assets::formats::anm::{
    compute_bind_locals, compute_skin_matrices_with_inv, evaluate_pose, parse_anm,
};
use sh2_assets::formats::mdls::parse_mdl;
use sh2_assets::formats::texture::decode_texture_bytes;
use sh2_core::boat::WaterGridSim;
use sh2_core::effects::{
    boatmask_world_matrix_from_row_major, FirePhenomenon, FxRng, GunFxSystem, GunFxWeaponKind,
    ImpactSparkSystem, ShellCasingSystem, ShellWeaponKind, SmokeSystem, WaterPoolSystem,
    WaterSplashSystem, BOATMASK_TEXTURE_PATH,
};
use sh2_renderer::effects::{
    append_fire_phenomenon_quads, append_gun_fx_quads, append_impact_spark_quads,
    append_shell_casing_quads, append_smoke_systems_quads, append_water_pool_quads,
    append_water_splash_quads, solid_white_fx_slot, FxTextureSlot, FIRE_FX_ATLAS_PATH,
    GUN_FX_ATLAS_PATH, GUN_FX_TEXTURE_SLOT, SPARK_FX_ATLAS_PATH, WATER_POOL_FX_ATLAS_PATH,
    WATER_SPLASH_FX_ATLAS_PATH,
};
use sh2_renderer::post::{PostUniforms, POST_FLAG_FIRE_HEAT_HAZE, POST_FLAG_PS2_LCG_NOISE};
use sh2_renderer::water::{WaterRippleBuffer, WaterUniforms, DEFAULT_WATER_HEIGHT_MM};
use sh2_renderer::{RenderContext, RendererConfig};

use super::harness::readback_ldr_rgba8;

fn retail_data_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../Silent-Hill-2-Restless-Dreams_Win_EN_Full-Rip/Silent Hill 2/data")
}

fn load_retail_tbn2(rel: &str) -> Option<sh2_assets::formats::DecodedTexture> {
    let path = retail_data_root().join(rel);
    let bytes = std::fs::read(&path).ok()?;
    decode_texture_bytes(&bytes, &path).ok()
}

fn maybe_save_proof_png(name: &str, w: u32, h: u32, rgba: &[u8]) {
    let Ok(dir) = std::env::var("SH2_283_PROOF_DIR") else {
        return;
    };
    let out_dir = Path::new(&dir);
    let _ = std::fs::create_dir_all(out_dir);
    let path = out_dir.join(name);
    let img = image::RgbaImage::from_raw(w, h, rgba.to_vec()).expect("valid rgba buffer");
    img.save(&path).expect("save proof png");
}

fn upload_all_vfx_textures(ctx: &mut RenderContext) {
    let slots = [
        (FxTextureSlot::Fire, FIRE_FX_ATLAS_PATH),
        (GUN_FX_TEXTURE_SLOT, GUN_FX_ATLAS_PATH),
        (FxTextureSlot::Water, WATER_POOL_FX_ATLAS_PATH),
        (FxTextureSlot::Splash, WATER_SPLASH_FX_ATLAS_PATH),
        (FxTextureSlot::Spark, SPARK_FX_ATLAS_PATH),
    ];
    for (slot, rel) in slots {
        if let Some(tex) = load_retail_tbn2(rel) {
            ctx.upload_billboard_fx_texture(slot, &tex.rgba, tex.width as u32, tex.height as u32);
        }
    }
    if let Some(mask) = load_retail_tbn2(BOATMASK_TEXTURE_PATH) {
        ctx.upload_boatmask_texture(&mask.rgba, mask.width as u32, mask.height as u32);
    }
}

fn count_non_dark_pixels(rgba: &[u8], luma_thresh: u8) -> usize {
    rgba.as_chunks::<4>()
        .0
        .iter()
        .filter(|px| px[0].max(px[1]).max(px[2]) > luma_thresh)
        .count()
}

#[test]
fn sh2_283_fire_smoke_ballistic_and_water_splash_gpu_proof() {
    let (w, h) = (640, 480);
    let Some(mut ctx) = RenderContext::new_headless(RendererConfig {
        width: w,
        height: h,
        enable_hdr: true,
        enable_fog: false,
        enable_post: true,
    }) else {
        return;
    };
    upload_all_vfx_textures(&mut ctx);

    // 1. Angela's staircase FirePhenomenon (`fire01.tbn2`) + SmokeSystem (`playable0.tbn2`)
    let mut fire = FirePhenomenon::new_hotel_staircase(283);
    let origin = fire.emitters[0].origin;
    let cam_pos = origin + Vec3::new(0.0, -500.0, 2400.0);
    let target = origin + Vec3::new(0.0, -350.0, 0.0);
    let view = Mat4::look_at_rh(cam_pos, target, Vec3::NEG_Y);
    let (proj, inv_proj) = ctx.perspective_projection(45f32.to_radians(), 25.0, 50000.0);
    ctx.update_camera_with_mode(proj * view, inv_proj, cam_pos, 0.0);

    let mut rng = FxRng::new(283);
    let mut smoke = SmokeSystem::new(origin + Vec3::new(0.0, -200.0, 0.0), &mut rng);
    for _ in 0..12 {
        fire.step(1.0 / 30.0, false);
        smoke.step(1.0 / 30.0);
    }

    let (mut fire_add, mut fire_dark, mut embers, mut smoke_q) =
        (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    append_fire_phenomenon_quads(&fire, false, &mut fire_add, &mut fire_dark, &mut embers);
    append_smoke_systems_quads(&[smoke.clone()], &mut smoke_q);
    assert!(embers.is_empty(), "Vanilla PS2 mode must emit zero embers");
    assert!(!fire_add.is_empty());

    ctx.update_billboard_fx_batches(
        &[(FxTextureSlot::Fire, &fire_add)],
        &[
            (FxTextureSlot::Fire, &fire_dark),
            (FxTextureSlot::Smoke, &smoke_q),
        ],
    );
    ctx.update_post(&PostUniforms {
        time: 0.4,
        flags: POST_FLAG_PS2_LCG_NOISE,
        ..PostUniforms::default()
    });
    ctx.render_scene(None, None, &[]);
    let fire_vanilla = readback_ldr_rgba8(&ctx);
    assert!(count_non_dark_pixels(&fire_vanilla, 20) > 1000);
    maybe_save_proof_png("sh2_283_fire_smoke_vanilla.png", w, h, &fire_vanilla);

    // Enhanced mode: embers + heat haze
    for _ in 0..8 {
        fire.step(1.0 / 30.0, true);
    }
    fire_add.clear();
    fire_dark.clear();
    embers.clear();
    append_fire_phenomenon_quads(&fire, true, &mut fire_add, &mut fire_dark, &mut embers);
    assert!(!embers.is_empty(), "Enhanced mode must emit glowing embers");
    ctx.update_billboard_fx_batches(
        &[
            (FxTextureSlot::Fire, &fire_add),
            (solid_white_fx_slot(), &embers),
        ],
        &[
            (FxTextureSlot::Fire, &fire_dark),
            (FxTextureSlot::Smoke, &smoke_q),
        ],
    );
    ctx.update_post(&PostUniforms {
        time: 0.6,
        flags: POST_FLAG_PS2_LCG_NOISE | POST_FLAG_FIRE_HEAT_HAZE,
        ..PostUniforms::default()
    });
    ctx.render_scene(None, None, &[]);
    let fire_enhanced = readback_ldr_rgba8(&ctx);
    assert!(count_non_dark_pixels(&fire_enhanced, 20) > 1000);
    assert_ne!(fire_vanilla, fire_enhanced);
    maybe_save_proof_png("sh2_283_fire_smoke_enhanced.png", w, h, &fire_enhanced);

    // 2. Combat Ballistic VFX: Shell Casings + Impact Sparks + GunFire/GunSmoke (no slot collision)
    let cam_c = Vec3::new(0.0, -300.0, 900.0);
    let view_c = Mat4::look_at_rh(cam_c, Vec3::new(0.0, -200.0, 0.0), Vec3::NEG_Y);
    ctx.update_camera_with_mode(proj * view_c, inv_proj, cam_c, 0.0);

    let mut gun_fx = GunFxSystem::default();
    gun_fx.spawn_gunshot(
        Vec3::new(-180.0, -220.0, 0.0),
        Vec3::X,
        GunFxWeaponKind::Shotgun,
        false,
        true,
        &mut rng,
    );
    let mut shells = ShellCasingSystem::default();
    for i in 0..6 {
        shells.spawn_shell(
            Vec3::new(-80.0 + (i as f32) * 35.0, -200.0, 0.0),
            ShellWeaponKind::Handgun,
            &mut rng,
        );
        shells.step(1.0 / 60.0, 0.0);
    }
    let mut sparks = ImpactSparkSystem::default();
    sparks.spawn_impact(Vec3::new(160.0, -180.0, 0.0), true, &mut rng);
    sparks.spawn_impact(Vec3::new(200.0, -210.0, 40.0), true, &mut rng);
    sparks.step(0.05);

    let (mut gun_q, mut spark_q, mut shell_q) = (Vec::new(), Vec::new(), Vec::new());
    append_gun_fx_quads(&gun_fx, Vec3::X, Vec3::NEG_Y, &mut gun_q);
    append_impact_spark_quads(&sparks, &mut spark_q);
    append_shell_casing_quads(
        &shells,
        &sh2_renderer::effects::ShellCasingLighting::default(),
        &mut shell_q,
    );

    ctx.update_billboard_fx_batches(
        &[
            (GUN_FX_TEXTURE_SLOT, &gun_q),
            (FxTextureSlot::Spark, &spark_q),
        ],
        &[(solid_white_fx_slot(), &shell_q)],
    );
    ctx.update_post(&PostUniforms {
        time: 0.2,
        flags: POST_FLAG_PS2_LCG_NOISE,
        ..PostUniforms::default()
    });
    ctx.render_scene(None, None, &[]);
    let combat_rgba = readback_ldr_rgba8(&ctx);
    assert!(count_non_dark_pixels(&combat_rgba, 15) > 200);
    maybe_save_proof_png("sh2_283_combat_ballistic_fx.png", w, h, &combat_rgba);

    // 3. Water Ripples (`water40.tbn2`) + 6-droplet Radial Splashes (`sprash.tbn2`)
    let cam_w = Vec3::new(0.0, -520.0, 620.0);
    let view_w = Mat4::look_at_rh(cam_w, Vec3::new(0.0, -40.0, 0.0), Vec3::NEG_Y);
    ctx.update_camera_with_mode(proj * view_w, inv_proj, cam_w, 0.0);

    let mut pools = WaterPoolSystem::default();
    let mut splashes = WaterSplashSystem::default();
    for offset in [
        Vec3::new(-140.0, 0.0, -40.0),
        Vec3::new(0.0, 0.0, 0.0),
        Vec3::new(140.0, 0.0, 60.0),
    ] {
        pools.spawn_ripple(offset, &mut rng);
        splashes.spawn_footstep_splash(offset, Vec3::new(0.0, 950.0, 0.0), &mut rng);
    }
    for _ in 0..6 {
        pools.step(1.0 / 30.0);
        splashes.step(1.0 / 30.0);
    }
    let (mut pool_q, mut splash_q) = (Vec::new(), Vec::new());
    append_water_pool_quads(&pools, &mut pool_q);
    append_water_splash_quads(&splashes, &mut splash_q);
    assert!(!pool_q.is_empty());
    assert!(!splash_q.is_empty());

    ctx.update_billboard_fx_batches(
        &[(FxTextureSlot::Splash, &splash_q)],
        &[(FxTextureSlot::Water, &pool_q)],
    );
    ctx.render_scene(None, None, &[]);
    let water_fx_rgba = readback_ldr_rgba8(&ctx);
    assert!(count_non_dark_pixels(&water_fx_rgba, 15) > 300);
    maybe_save_proof_png("sh2_283_water_ripples_splashes.png", w, h, &water_fx_rgba);
}

#[test]
fn sh2_283_boatmask_occludes_lake_water_inside_rowboat_hull() {
    let (w, h) = (640, 480);
    let Some(mut ctx) = RenderContext::new_headless(RendererConfig {
        width: w,
        height: h,
        enable_hdr: true,
        enable_fog: false,
        enable_post: true,
    }) else {
        return;
    };

    // Load retail `boatmask.tbn2` and `boat.mdl` + `boat.anm` if retail assets are present
    if let Some(mask) = load_retail_tbn2(BOATMASK_TEXTURE_PATH) {
        ctx.upload_boatmask_texture(&mask.rgba, mask.width as u32, mask.height as u32);
    }

    let boat_y = DEFAULT_WATER_HEIGHT_MM;
    let boat_pos = Vec3::new(0.0, boat_y, 0.0);

    // Overhead angled camera looking directly down into the rowboat interior floating on Toluca Lake
    let cam_pos = Vec3::new(1400.0, boat_y - 2200.0, 2600.0);
    let target = Vec3::new(0.0, boat_y - 100.0, 0.0);
    let view = Mat4::look_at_rh(cam_pos, target, Vec3::NEG_Y);
    let (proj, inv_proj) = ctx.perspective_projection(45f32.to_radians(), 25.0, 50000.0);
    let vp = proj * view;
    ctx.update_camera_with_mode(vp, inv_proj, cam_pos, 0.0);

    // Enable bright-teal Toluca Lake water so occlusion inside the boat hull is unmistakably clear
    let grid = WaterGridSim::default();
    let water_uniforms = WaterUniforms {
        view_proj: vp.to_cols_array_2d(),
        inv_proj: inv_proj.to_cols_array_2d(),
        cam_pos: [cam_pos.x, cam_pos.y, cam_pos.z, 1.0],
        light_dir: [0.2, -0.9, 0.3, 0.0],
        water_tint: [0.08, 0.32, 0.42, 0.92],
        fog_color: [0.05, 0.08, 0.12, 0.0],
        params: [boat_y, 0.0, 0.0, 0.0],
        ..WaterUniforms::default()
    };
    ctx.water_pipeline.update_grid(&ctx.queue, grid.heights());
    ctx.water_pipeline
        .update(&ctx.queue, &water_uniforms, &WaterRippleBuffer::default());
    ctx.lake_water_enabled
        .store(true, std::sync::atomic::Ordering::Relaxed);

    // Optional real retail `boat.mdl` + `boat.anm` skeletal mesh & bone-0 parts matrix
    let boat_mdl_path = retail_data_root().join("chr/boat/boat.mdl");
    let boat_anm_path = retail_data_root().join("chr/boat/boat.anm");
    let mut boat_gpu = None;
    let mut boat_tex_bgs = Vec::new();
    let mut boat_skin: Vec<[[f32; 4]; 4]> = Vec::new();
    let world_mat = [
        [1.0, 0.0, 0.0, boat_pos.x],
        [0.0, 1.0, 0.0, boat_pos.y],
        [0.0, 0.0, 1.0, boat_pos.z],
        [0.0, 0.0, 0.0, 1.0],
    ];
    // Default bone-0 maps boatmask local +X (245..275 mm) to world -Y (above water in PS2 Y-down)
    let mut bone0_pose = [
        [0.0, 1.0, 0.0, 0.0],
        [-1.0, 0.0, 0.0, 0.0],
        [0.0, 0.0, 1.0, 0.0],
        [0.0, 0.0, 0.0, 1.0],
    ];

    if let (Ok(mdl_bytes), Ok(anm_bytes)) =
        (std::fs::read(&boat_mdl_path), std::fs::read(&boat_anm_path))
    {
        if let Ok(model) = parse_mdl(&mdl_bytes) {
            if let Ok(anm) = parse_anm(&anm_bytes, model.bone_count, &model.parents) {
                let gpu_mesh = ctx.compile_skeletal_mesh(&model);
                let mut unique_tex_ids: Vec<u16> =
                    model.primitives.iter().map(|pr| pr.texture_index).collect();
                unique_tex_ids.sort_unstable();
                unique_tex_ids.dedup();
                for raw_tid in unique_tex_ids {
                    if let Some(tex) = model.textures.get(&u32::from(raw_tid)) {
                        if let Ok(rgba) = tex.to_rgba() {
                            boat_tex_bgs.push(ctx.create_texture_bind_group(
                                tex.width as u32,
                                tex.height as u32,
                                &rgba,
                                Some("Boat Texture"),
                            ));
                        }
                    }
                }
                let bind_locals = compute_bind_locals(&model.parents, &model.initial_matrices);
                let pose = evaluate_pose(&model.parents, &bind_locals, &anm.frames[0]);
                if let Some(b0) = pose.first() {
                    bone0_pose = *b0;
                }
                let mut skin = compute_skin_matrices_with_inv(&pose, &model.inv_initial_matrices);
                for m in &mut skin {
                    let orig = *m;
                    for r in 0..4 {
                        for c in 0..4 {
                            m[r][c] = world_mat[r][0] * orig[0][c]
                                + world_mat[r][1] * orig[1][c]
                                + world_mat[r][2] * orig[2][c]
                                + world_mat[r][3] * orig[3][c];
                        }
                    }
                }
                boat_skin = skin;
                boat_gpu = Some(gpu_mesh);
            }
        }
    }

    let skeletal_items: Vec<sh2_renderer::SkeletalDrawItem<'_>> = boat_gpu
        .as_ref()
        .map(|g| vec![(g, boat_skin.as_slice(), Some(boat_tex_bgs.as_slice()))])
        .unwrap_or_default();

    ctx.update_post(&PostUniforms {
        time: 0.0,
        flags: 0,
        ..PostUniforms::default()
    });

    // Pass A: Boatmask DISABLED (water clips inside boat hull)
    ctx.disable_boatmask();
    ctx.render_scene(None, None, &skeletal_items);
    let mask_off = readback_ldr_rgba8(&ctx);
    maybe_save_proof_png("sh2_283_boatmask_off.png", w, h, &mask_off);

    // Pass B: Boatmask ENABLED (`hh_class_boatmask.c` occludes lake water inside the hull)
    let mask_model = boatmask_world_matrix_from_row_major(&world_mat, &bone0_pose);
    ctx.update_boatmask(mask_model);
    ctx.render_scene(None, None, &skeletal_items);
    let mask_on = readback_ldr_rgba8(&ctx);
    maybe_save_proof_png("sh2_283_boatmask_on.png", w, h, &mask_on);

    // Verify pixels inside the boat hull actually differ (lake water was occluded by BoatMaskPipeline)
    let diff_pixels = mask_off
        .as_chunks::<4>()
        .0
        .iter()
        .zip(mask_on.as_chunks::<4>().0.iter())
        .filter(|(a, b)| {
            a[0].abs_diff(b[0]) > 4 || a[1].abs_diff(b[1]) > 4 || a[2].abs_diff(b[2]) > 4
        })
        .count();
    assert!(
        diff_pixels > 500,
        "Expected BoatMaskPipeline to occlude >500 lake water pixels inside rowboat hull, got {diff_pixels}"
    );
}
