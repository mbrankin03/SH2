//! Layer 4 offscreen visual verification tests for Stage 5 Town East (`SH2-214` Vachss Rd tunnel
//! James + Wooden Plank + First Lying Figure, `SH2-228` multi-instance Lying Figures + acid spit
//! + Health Drink).

use sh2_assets::AssetPathResolver;
use sh2_core::config::WorldTextureQuality;
use sh2_renderer::{MapDrawItem, RenderContext, RendererConfig, SkeletalDrawItem};

use super::super::pickups::CampaignPickupCache;
use super::harness::{
    count_diff_pixels_gt, readback_ldr, save_preview_png_in_env_dir, setup_classic_ps2_fog,
    setup_daytime_draw_env_lighting,
};

/// Layer 4 visual parity test (`SH2-214`): renders Stage 5 Vachss Road tunnel (`cb54.map`)
/// immediately after `ev_prog[5]` (`saisho_c.dds`, `0x0059d850`) with James holding the
/// auto-equipped Wooden Plank (`wp_kakuzai.mdl` on bone `35`) and the spawned First Lying Figure
/// (`scu.mdl`, `id=4, sub_type=0x10`) at exact `sh2pc.exe` coordinates (`0x008e6c18`, `0x008e6c28`).
#[test]
fn test_sh2_214_vachss_tunnel_james_plank_and_first_scu_visual_render() {
    use crate::assets::{
        load_character_asset, load_map_for_quality_from_roots, EnemyAssetCache, EnemyAssetSlot,
        MapTierAssets,
    };
    use sh2_assets::formats::anm::{
        compute_skin_matrices_with_inv_into, evaluate_pose_into, interpolate_frames_into,
    };
    use sh2_core::events::{
        STG5_FIRST_BATTLE_POST_PLAYER_POS, STG5_FIRST_BATTLE_POST_PLAYER_YAW,
        STG5_FIRST_SCU_SPAWN_POS, STG5_FIRST_SCU_SPAWN_YAW,
    };

    let resolver = AssetPathResolver::resolve();
    if !resolver.data_dir.join("bg/cb/cb54.map").exists()
        || !resolver.data_dir.join("chr/scu/scu.mdl").exists()
        || !resolver.data_dir.join("chr/wp/wp_kakuzai.mdl").exists()
    {
        eprintln!(
            "[SH2-214] Skipping visual test: retail cb54/scu/wp_kakuzai assets not available"
        );
        return;
    }

    let Some(ctx) = RenderContext::new_headless(RendererConfig {
        width: 640,
        height: 360,
        enable_hdr: true,
        enable_fog: true,
        enable_post: true,
    }) else {
        eprintln!("[SH2-214] Skipping headless GPU test (no adapter)");
        return;
    };

    let map =
        load_map_for_quality_from_roots("bg/cb/cb54.map", "cb54", WorldTextureQuality::OriginalPs2)
            .expect("load cb54.map");
    let map_assets = MapTierAssets::from_map(&ctx, map);

    let mut james = load_character_asset(
        &ctx,
        "James",
        &["data/chr/jms/hhh_jms.mdl", "data/chr/jms/hll_jms.mdl"],
        &["data/chr/jms/jms_wpkaku.anm", "data/chr/jms/p_hhh_jms.anm"],
        WorldTextureQuality::OriginalPs2,
    )
    .expect("load James hhh_jms.mdl");
    let plank = load_character_asset(
        &ctx,
        "WoodenPlank",
        &["data/chr/wp/wp_kakuzai.mdl"],
        &[],
        WorldTextureQuality::OriginalPs2,
    )
    .expect("load Wooden Plank wp_kakuzai.mdl");
    let mut enemy_cache = EnemyAssetCache::new();
    enemy_cache.preload_for_slots(
        &ctx,
        &[EnemyAssetSlot::Scu],
        WorldTextureQuality::OriginalPs2,
    );
    let scu = enemy_cache
        .get_mut(EnemyAssetSlot::Scu)
        .expect("load Lying Figure scu.mdl");

    // Retail Vachss Rd tunnel camera (`cb54.cam` #0: `(47250.0, -1400.0, 53250.0)`) looking down
    // the tunnel toward the Lying Figure `(47239.11, 0, 51215.22)` and James `(47408.53, 0, 49275.65)`.
    let eye = glam::Vec3::new(47_250.0, -1_400.0, 53_250.0);
    let target = glam::Vec3::new(47_320.0, -900.0, 50_250.0);
    let view = glam::Mat4::look_at_rh(eye, target, glam::Vec3::NEG_Y);
    let (proj, inv_proj) = ctx.perspective_projection(50.0_f32.to_radians(), 100.0, 30_000.0);
    ctx.update_camera(proj * view, inv_proj, eye);
    setup_daytime_draw_env_lighting(&ctx, "CB", 54, eye, target);
    setup_classic_ps2_fog(&ctx, sh2_core::fog::R_TOWN_EAST_ID);

    let mul_world = |world: [[f32; 4]; 4], mats: &mut [[[f32; 4]; 4]]| {
        for m in mats {
            let orig = *m;
            for r in 0..4 {
                for c in 0..4 {
                    m[r][c] = world[r][0] * orig[0][c]
                        + world[r][1] * orig[1][c]
                        + world[r][2] * orig[2][c]
                        + world[r][3] * orig[3][c];
                }
            }
        }
    };

    // Skin James at `STG5_FIRST_BATTLE_POST_PLAYER_POS` (`0x008e6c18`) + Wooden Plank on bone 35.
    interpolate_frames_into(
        &james.anm.frames[0],
        &james.anm.frames[0],
        0.0,
        &mut james.frame_scratch_a,
    );
    evaluate_pose_into(
        &james.model.parents,
        &james.bind_locals,
        &james.frame_scratch_a,
        &mut james.pose_scratch,
    );
    let mut james_skin = Vec::new();
    compute_skin_matrices_with_inv_into(
        &james.pose_scratch,
        &james.model.inv_initial_matrices,
        &mut james_skin,
    );
    let (js, jc) = STG5_FIRST_BATTLE_POST_PLAYER_YAW.sin_cos();
    let j_world = [
        [jc, 0.0, js, STG5_FIRST_BATTLE_POST_PLAYER_POS[0]],
        [0.0, 1.0, 0.0, STG5_FIRST_BATTLE_POST_PLAYER_POS[1]],
        [-js, 0.0, jc, STG5_FIRST_BATTLE_POST_PLAYER_POS[2]],
        [0.0, 0.0, 0.0, 1.0],
    ];
    mul_world(j_world, &mut james_skin);

    // Attach Wooden Plank to right-hand bone `35` (`0x23`).
    let hand_pose = james.pose_scratch[35.min(james.pose_scratch.len().saturating_sub(1))];
    let mut hand_world = [[0.0_f32; 4]; 4];
    for r in 0..4 {
        for c in 0..4 {
            hand_world[r][c] = j_world[r][0] * hand_pose[0][c]
                + j_world[r][1] * hand_pose[1][c]
                + j_world[r][2] * hand_pose[2][c]
                + j_world[r][3] * hand_pose[3][c];
        }
    }
    let plank_skin = vec![hand_world; plank.model.bone_count.max(1)];

    // Skin First Lying Figure at `STG5_FIRST_SCU_SPAWN_POS` (`0x008e6c28`) yaw `-2.7488914`.
    interpolate_frames_into(
        &scu.anm.frames[0],
        &scu.anm.frames[0],
        0.0,
        &mut scu.frame_scratch_a,
    );
    evaluate_pose_into(
        &scu.model.parents,
        &scu.bind_locals,
        &scu.frame_scratch_a,
        &mut scu.pose_scratch,
    );
    compute_skin_matrices_with_inv_into(
        &scu.pose_scratch,
        &scu.model.inv_initial_matrices,
        &mut scu.skin_scratch,
    );
    let (ss, sc) = STG5_FIRST_SCU_SPAWN_YAW.sin_cos();
    let s_world = [
        [sc, 0.0, ss, STG5_FIRST_SCU_SPAWN_POS[0]],
        [0.0, 1.0, 0.0, STG5_FIRST_SCU_SPAWN_POS[1]],
        [-ss, 0.0, sc, STG5_FIRST_SCU_SPAWN_POS[2]],
        [0.0, 0.0, 0.0, 1.0],
    ];
    mul_world(s_world, &mut scu.skin_scratch);

    let map_item = [MapDrawItem::new(
        map_assets.gpu_map.as_ref(),
        Some(&map_assets.texture_bind_groups),
    )];

    // 1. Empty tunnel baseline.
    ctx.render_scene_multi_map(&map_item, &[]);
    let empty_tunnel = readback_ldr(&ctx, "SH2-214 Readback");

    // 2. Tunnel with James + Wooden Plank + First Lying Figure.
    let draw_items = [
        (
            &james.gpu_mesh,
            james_skin.as_slice(),
            Some(james.texture_bind_groups.as_slice()),
        ),
        (
            &plank.gpu_mesh,
            plank_skin.as_slice(),
            Some(plank.texture_bind_groups.as_slice()),
        ),
        (
            &scu.gpu_mesh,
            scu.skin_scratch.as_slice(),
            Some(scu.texture_bind_groups.as_slice()),
        ),
    ];
    ctx.render_scene_multi_map(&map_item, &draw_items);
    let with_encounter = readback_ldr(&ctx, "SH2-214 Readback");

    let changed_pixels = count_diff_pixels_gt(&empty_tunnel, &with_encounter, 4);
    assert!(
        changed_pixels > 2_000,
        "James + Wooden Plank + First Lying Figure must render visibly in cb54 tunnel (changed_pixels={changed_pixels})"
    );

    if let Ok(out_path) = std::env::var("SH2_214_PREVIEW_OUT") {
        image::save_buffer(out_path, &with_encounter, 640, 360, image::ColorType::Rgba8)
            .expect("save SH2-214 preview PNG");
    }
}

#[test]
fn sh2_228_visual_two_lying_figures_acid_spit_and_health_drink_render_cleanly() {
    use sh2_core::lighting::HyperSprayEmitter;
    use sh2_core::world::{ActiveRoomPickup, StayObjectState};
    use sh2_renderer::{effects::GpuSprayParticle, fog::FogUniforms};

    let resolver = AssetPathResolver::resolve();
    if !resolver.data_dir.join("chr/scu/scu.mdl").exists()
        || !resolver.data_dir.join("chr/item/x_drink.mdl").exists()
        || !resolver.data_dir.join("pic/effect/poison.tbn2").exists()
    {
        return;
    }

    let Some(mut ctx) = RenderContext::new_headless(RendererConfig {
        width: 320,
        height: 240,
        enable_fog: true,
        enable_post: true,
        ..Default::default()
    }) else {
        return;
    };

    // Upload retail `poison.tbn2` just like `bootstrap.rs`.
    let poison_bytes =
        std::fs::read(resolver.data_dir.join("pic/effect/poison.tbn2")).expect("read poison.tbn2");
    let poison_texs = sh2_assets::formats::texture::parse_texture_container(&poison_bytes, 0)
        .expect("parse poison.tbn2");
    let poison_rgba = poison_texs[0].to_rgba().expect("decode poison.tbn2");
    ctx.upload_spray_mist_texture(
        &poison_rgba,
        poison_texs[0].width as u32,
        poison_texs[0].height as u32,
    );

    let scu = crate::assets::load_character_asset(
        &ctx,
        "LyingFigure",
        &["data/chr/scu/scu.mdl"],
        &["data/chr/scu/scu.anm"],
        WorldTextureQuality::OriginalPs2,
    )
    .expect("load scu.mdl");

    // 1. Two concurrent Lying Figures sharing the SAME `&scu.gpu_mesh` pointer (`SH2-228` #12).
    let bone_count = scu.model.bone_count.max(1);
    let make_row_major = |m: glam::Mat4| -> [[f32; 4]; 4] {
        let c = m.to_cols_array_2d();
        [
            [c[0][0], c[1][0], c[2][0], c[3][0]],
            [c[0][1], c[1][1], c[2][1], c[3][1]],
            [c[0][2], c[1][2], c[2][2], c[3][2]],
            [c[0][3], c[1][3], c[2][3], c[3][3]],
        ]
    };
    let left_mats = vec![
        make_row_major(glam::Mat4::from_translation(glam::Vec3::new(
            -900.0, 0.0, 0.0,
        )));
        bone_count
    ];
    let right_mats = vec![
        make_row_major(glam::Mat4::from_translation(glam::Vec3::new(
            900.0, 0.0, 0.0,
        )));
        bone_count
    ];

    let eye = glam::Vec3::new(0.0, -900.0, 3200.0);
    let target = glam::Vec3::new(0.0, -800.0, 0.0);
    let view = glam::Mat4::look_at_rh(eye, target, glam::Vec3::new(0.0, -1.0, 0.0));
    let proj = sh2_renderer::perspective_rh_reverse_z(
        45.0_f32.to_radians(),
        320.0 / 240.0,
        50.0,
        50_000.0,
    );
    let vp = proj * view;
    ctx.update_camera(vp, proj.inverse(), eye);
    ctx.update_fog(&FogUniforms {
        fog_color: [0.22, 0.24, 0.26, 1.0],
        fog_near: 3000.0,
        fog_far: 8000.0,
        density: 1.0,
        ..Default::default()
    });

    let two_scus: [SkeletalDrawItem<'_>; 2] = [
        (
            &scu.gpu_mesh,
            left_mats.as_slice(),
            Some(scu.texture_bind_groups.as_slice()),
        ),
        (
            &scu.gpu_mesh,
            right_mats.as_slice(),
            Some(scu.texture_bind_groups.as_slice()),
        ),
    ];

    ctx.update_spray_particles(&[]);
    ctx.render_scene_multi_map(&[], &two_scus);
    let img_no_spit = readback_ldr(&ctx, "SH2-228 Readback");

    // Verify BOTH halves of the frame have substantial non-background pixels (both Lying Figures
    // rendered at their own distinct X coordinates without bone clobbering or inside-out culling).
    let count_fg = |rgba: &[u8], x0: usize, x1: usize| -> usize {
        let mut count = 0usize;
        for y in 40..220 {
            for x in x0..x1 {
                let p = (y * 320 + x) * 4;
                // Distinct from flat grey fog background
                if rgba[p] > 10 || rgba[p + 1] > 10 || rgba[p + 2] > 10 {
                    let dr = (rgba[p] as i32 - rgba[0] as i32).abs();
                    let dg = (rgba[p + 1] as i32 - rgba[1] as i32).abs();
                    let db = (rgba[p + 2] as i32 - rgba[2] as i32).abs();
                    if dr + dg + db > 18 {
                        count += 1;
                    }
                }
            }
        }
        count
    };
    let left_px = count_fg(&img_no_spit, 0, 160);
    let right_px = count_fg(&img_no_spit, 160, 320);
    assert!(
        left_px > 400 && right_px > 400,
        "Both concurrent Lying Figures must render distinctly (left={left_px}, right={right_px})"
    );
    let ratio = (left_px.min(right_px) as f32) / (left_px.max(right_px) as f32);
    assert!(
        ratio > 0.75,
        "Second Lying Figure must have symmetric solid silhouette coverage (not inside-out): left={left_px}, right={right_px}, ratio={ratio:.2}"
    );

    // 2. Spawn Lying Figure acid-spit poison-fog cloud in front of the Lying Figures with
    //    `shadow_before_character = true` + `enable_fog = true` (`SH2-228` #8).
    let mut emitter = HyperSprayEmitter::new();
    for _ in 0..8 {
        emitter.spawn_poison_fog(
            glam::Vec3::new(0.0, -700.0, 200.0),
            glam::Vec3::new(0.0, 0.0, 2500.0),
            false,
            true,
            false,
        );
        emitter.update(1.0 / 30.0);
    }
    let gpu_spray: Vec<GpuSprayParticle> = emitter.particles().iter().map(Into::into).collect();
    assert!(!gpu_spray.is_empty());
    ctx.update_spray_particles(&gpu_spray);
    ctx.render_scene_multi_map(&[], &two_scus);
    let img_with_spit = readback_ldr(&ctx, "SH2-228 Readback");

    let mut spit_diff_pixels = 0usize;
    for (a, b) in img_no_spit
        .as_chunks::<4>()
        .0
        .iter()
        .zip(img_with_spit.as_chunks::<4>().0.iter())
    {
        let diff = (a[0] as i32 - b[0] as i32).abs()
            + (a[1] as i32 - b[1] as i32).abs()
            + (a[2] as i32 - b[2] as i32).abs();
        if diff > 6 {
            spit_diff_pixels += 1;
        }
    }
    assert!(
        spit_diff_pixels > 200,
        "Acid spit poison-fog billboards must visibly composite post-character & post-fog (changed_px={spit_diff_pixels})"
    );

    // 3. Health Drink pickup (`0x0700` `x_drink.mdl`) loaded via `CampaignPickupCache` (`SH2-228` #10).
    let mut pickup_cache = CampaignPickupCache::new();
    let drink = [ActiveRoomPickup {
        chr_id: 0x0700,
        flag_id: 0x0381,
        asset_rel_path: "chr/item/x_drink.mdl",
        position_mm: [0.0, -600.0, 2200.0],
        rot_y_rad: 0.0,
        stay_state: StayObjectState::default(),
    }];
    assert!(pickup_cache.sync_active_pickups(&ctx, &drink, WorldTextureQuality::OriginalPs2));
    pickup_cache.evaluate_transforms();
    let mut drink_draw = Vec::new();
    pickup_cache.collect_draw_items(&mut drink_draw);
    assert_eq!(drink_draw.len(), 1);
    ctx.update_spray_particles(&[]);
    ctx.render_scene_multi_map(&[], &drink_draw);
    let img_drink = readback_ldr(&ctx, "SH2-228 Readback");
    let drink_px = count_fg(&img_drink, 0, 320);
    assert!(
        drink_px > 20,
        "Health Drink x_drink.mdl must render visible pixels in-world (drink_px={drink_px})"
    );

    for (name, buf) in [
        ("two_scu_no_spit.png", &img_no_spit),
        ("two_scu_with_spit.png", &img_with_spit),
        ("health_drink.png", &img_drink),
    ] {
        save_preview_png_in_env_dir("SH2_228_VERIFY_OUT", name, buf, 320, 240);
    }
}
