//! Layer 3 & Layer 4 parity tests + headless `wgpu` visual proof for **SH2-388**:
//! - Stage 22 `hp37` (Flesh Lips boss room): spawns `0x0419` (`data/chr/item/b_d01.mdl`) at
//!   `[-140000.0, -487.5, -21600.0]` (`sh2pc.exe` `0x0058b5ef..0x0058b604`, `0x008d7330`) while
//!   `flag(521) && !flag(213)`, and `hp37.cld` `WALL[1]` (`Z = -21500.0`) blocks James from
//!   walking into the doorway recess.
//! - Stage 37 `ps189` / `ps193` (Eddie Room 1 & Room 2): spawns `0x0429` (`b_d06.mdl`) at
//!   `[100225.0, 0.0, -98560.0]` (`flag(376)`) and `0x0438` (`b_d10.mdl`) at
//!   `[140225.0, 0.0, -104235.0]` (`flag(378)`), verified live via `sh2-retail-bridge`.

use super::harness::{readback_ldr, save_preview_png_in_env_dir};
use crate::assets::{load_map_for_quality_from_roots, MapTierAssets};
use crate::rooms::campaign_room::props::CampaignStagePropCache;
use glam::Vec3;
use sh2_assets::formats::cld::parse_cld;
use sh2_assets::AssetPathResolver;
use sh2_core::campaign::evaluate_stage_model_props_for_room_into;
use sh2_core::collision::{CollisionConfig, CollisionWorld};
use sh2_core::config::WorldTextureQuality;
use sh2_core::events::EventFlags;
use sh2_renderer::light::SpotlightUniforms;
use sh2_renderer::{MapDrawItem, RenderContext, RendererConfig};

#[test]
fn sh2_388_boss_room_door_spawns_and_hp37_cld_collision() {
    // 1. Stage 22 `hp37` (room 0x30): `b_d01.mdl` (`0x0419`) active iff `flag(521) && !flag(213)`.
    let mut flags = EventFlags::new();
    let mut props = Vec::new();
    flags.set(521, true);
    evaluate_stage_model_props_for_room_into(22, &flags, Some(0x30), &mut props);
    let hp37_door = props
        .iter()
        .find(|p| p.kind == 0x0419)
        .expect("SH2-388: Stage 22 hp37 must spawn b_d01.mdl (0x0419) during Flesh Lips fight");
    assert_eq!(hp37_door.mdl_rel_path, "data/chr/item/b_d01.mdl");
    assert_eq!(hp37_door.position_mm, [-140_000.0, -487.5, -21_600.0]);

    // Negative room-filter assertion: another Stage 22 room (e.g. `0x01`) must NOT spawn `0x0419`.
    evaluate_stage_model_props_for_room_into(22, &flags, Some(0x01), &mut props);
    assert!(
        props.iter().all(|p| p.kind != 0x0419),
        "b_d01.mdl must not spawn in non-hp37 Stage 22 rooms"
    );

    flags.set(213, true);
    evaluate_stage_model_props_for_room_into(22, &flags, Some(0x30), &mut props);
    assert!(
        props.iter().all(|p| p.kind != 0x0419),
        "b_d01.mdl must despawn once Flesh Lips defeat flag 213 is set"
    );

    // 2. Stage 37 `ps189` (`b_d06.mdl`, `flag(376)`) and `ps193` (`b_d10.mdl`, `flag(378)`).
    let mut ed_flags = EventFlags::new();
    ed_flags.set(376, true);
    evaluate_stage_model_props_for_room_into(37, &ed_flags, None, &mut props);
    let ps189_door = props
        .iter()
        .find(|p| p.kind == 0x0429)
        .expect("SH2-388: Stage 37 ps189 must spawn b_d06.mdl (0x0429) when flag 376 is set");
    assert_eq!(ps189_door.mdl_rel_path, "data/chr/item/b_d06.mdl");
    assert_eq!(ps189_door.position_mm, [100_225.0, 0.0, -98_560.0]);

    ed_flags.set(378, true);
    evaluate_stage_model_props_for_room_into(37, &ed_flags, None, &mut props);
    let ps193_door = props
        .iter()
        .find(|p| p.kind == 0x0438)
        .expect("SH2-388: Stage 37 ps193 must spawn b_d10.mdl (0x0438) when flag 378 is set");
    assert_eq!(ps193_door.mdl_rel_path, "data/chr/item/b_d10.mdl");
    assert_eq!(ps193_door.position_mm, [140_225.0, 0.0, -104_235.0]);

    // 3. Retail `hp37.cld` collision: walking south from inside `hp37` (`-140000, 0, -20000`)
    //    must be blocked by `WALL[1]` (`Z = -21500.0`), preventing entry into the doorway recess.
    let resolver = AssetPathResolver::resolve();
    let cld_path = resolver.data_dir.join("bg/hp/hp37.cld");
    if cld_path.exists() {
        let bytes = std::fs::read(&cld_path).expect("read hp37.cld");
        let cld = parse_cld(&bytes).expect("parse hp37.cld");
        let world = CollisionWorld::from_cld(&cld);
        let cfg = CollisionConfig::default();
        let mut pos = Vec3::new(-140_000.0, 0.0, -20_000.0);
        for _ in 0..80 {
            let desired = pos + Vec3::new(0.0, 0.0, -50.0);
            pos = world.resolve_character_movement(pos, desired, &cfg);
        }
        assert!(
            pos.z >= -21_500.0,
            "SH2-388: hp37.cld WALL[1] (Z=-21500) must block James from walking into doorway recess, got z={}",
            pos.z
        );
    }
}

#[test]
fn sh2_388_hp37_and_ps189_connecting_doors_visual_proof() {
    let resolver = AssetPathResolver::resolve();
    if !resolver.data_dir.join("bg/hp/hp37.map").exists()
        || !resolver.data_dir.join("bg/ps/ps189.map").exists()
        || !resolver.data_dir.join("chr/item/b_d01.mdl").exists()
        || !resolver.data_dir.join("chr/item/b_d06.mdl").exists()
    {
        return;
    }

    let Some(ctx) = RenderContext::new_headless(RendererConfig {
        width: 640,
        height: 480,
        ..Default::default()
    }) else {
        return;
    };

    let render_room_with_door = |map_rel: &str,
                                 stage_id: u16,
                                 flag_bit: usize,
                                 eye: Vec3,
                                 target: Vec3,
                                 out_png: &str| {
        let map_file =
            load_map_for_quality_from_roots(map_rel, map_rel, WorldTextureQuality::OriginalPs2)
                .expect("load retail room map");
        let map_assets = MapTierAssets::from_map(&ctx, map_file);
        let map_item = MapDrawItem {
            gpu_map: &map_assets.gpu_map,
            texture_bind_groups: Some(&map_assets.texture_bind_groups),
        };

        let mut flags = EventFlags::new();
        flags.set(flag_bit, true);
        let mut props = Vec::new();
        evaluate_stage_model_props_for_room_into(stage_id, &flags, None, &mut props);

        let mut prop_cache = CampaignStagePropCache::new();
        prop_cache.sync_active_props(&ctx, &props, WorldTextureQuality::OriginalPs2);
        prop_cache.evaluate_transforms_with_clock(None);

        let view = glam::Mat4::look_at_rh(eye, target, Vec3::NEG_Y);
        let (proj, inv_proj) = ctx.perspective_projection(45.0_f32.to_radians(), 50.0, 25_000.0);
        ctx.update_camera(proj * view, inv_proj, eye);
        ctx.set_room_clear_color(false, None);

        let dir = (target - eye).normalize();
        let light = SpotlightUniforms {
            position: [eye.x, eye.y, eye.z, 1.0],
            direction_inner: [dir.x, dir.y, dir.z, 0.80],
            color_outer: [1.0, 0.96, 0.90, 0.55],
            ambient_tint: [0.30, 0.30, 0.30, 1.0],
            ..Default::default()
        };
        ctx.update_spotlight(&light);

        // Baseline without door model
        ctx.render_scene_multi_map(&[map_item], &[]);
        let baseline = readback_ldr(&ctx, "sh2_388_baseline");

        // With connecting door prop rendered
        let mut draw_items = Vec::new();
        prop_cache.collect_draw_items(&mut draw_items);
        assert!(
            !draw_items.is_empty(),
            "SH2-388: {map_rel} must have connecting door prop loaded"
        );
        ctx.render_scene_multi_map(&[map_item], &draw_items);
        let with_door = readback_ldr(&ctx, "sh2_388_with_door");

        let changed_px = baseline
            .as_chunks::<4>()
            .0
            .iter()
            .zip(with_door.as_chunks::<4>().0.iter())
            .filter(|(a, b)| {
                a[0].abs_diff(b[0]) > 4 || a[1].abs_diff(b[1]) > 4 || a[2].abs_diff(b[2]) > 4
            })
            .count();
        assert!(
            changed_px > 2_000,
            "SH2-388: connecting door in {map_rel} must visibly fill doorway (changed_px={changed_px})"
        );

        save_preview_png_in_env_dir("SH2_PREVIEW_OUT", out_png, &with_door, 640, 480);
    };

    // 1. `hp37` (Stage 22 Flesh Lips): exact playtest camera from `note_20261218_144343` facing `b_d01.mdl`.
    render_room_with_door(
        "bg/hp/hp37.map",
        22,
        521,
        Vec3::new(-140_062.0, -1_200.0, -20_247.0),
        Vec3::new(-140_000.0, -1_100.0, -21_600.0),
        "sh2_388_hp37_b_d01_door.png",
    );

    // 2. `ps189` (Stage 37 Eddie Room 1): exact playtest camera from `note_20261218_162211` facing `b_d06.mdl`.
    render_room_with_door(
        "bg/ps/ps189.map",
        37,
        376,
        Vec3::new(100_033.0, -1_200.0, -101_095.0),
        Vec3::new(100_225.0, -1_100.0, -98_560.0),
        "sh2_388_ps189_b_d06_door.png",
    );
}
