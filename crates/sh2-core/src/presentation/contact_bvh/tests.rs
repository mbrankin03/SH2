use std::path::PathBuf;
use std::time::Instant;

use glam::Vec3;
use sh2_assets::formats::map::{parse_map, BatchGroup, MapBatch, MapFile, MapMaterial, MapTexture};

use super::cutout::texture_has_alpha_cutout;
use super::*;
use crate::config::{AppConfig, EnhancedPreset};
use crate::events::stageparts::MapPartVisibilityFilter;

fn quad_batch(group: BatchGroup, material_index: usize, geo_id: u16, y: f32) -> MapBatch {
    MapBatch {
        group,
        material_index,
        geo_id,
        bounds_min: [-500.0, y, -500.0],
        bounds_max: [500.0, y, 500.0],
        positions: vec![
            [-500.0, y, -500.0],
            [500.0, y, -500.0],
            [500.0, y, 500.0],
            [-500.0, y, 500.0],
        ],
        uvs: vec![[0.0, 0.0]; 4],
        colors: vec![[255, 255, 255, 255]; 4],
        normals: vec![[0.0, -1.0, 0.0]; 4],
        indices: vec![0, 1, 2, 0, 2, 3],
    }
}

fn empty_map(name: &str) -> MapFile {
    MapFile {
        name: name.to_string(),
        ..MapFile::default()
    }
}

fn mat(texture_id: u16) -> MapMaterial {
    MapMaterial {
        mode: 1,
        texture_id,
        color: 0xffff_ffff,
        overlay: 0,
        specularity: 0.0,
    }
}

fn retail_map_path(rel: &str) -> Option<PathBuf> {
    let candidates = [PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../Silent-Hill-2-Restless-Dreams_Win_EN_Full-Rip/Silent Hill 2/data")
        .join(rel)];
    candidates.into_iter().find(|p| p.exists())
}

#[test]
fn bvh_node_and_tri_meta_sizes_match_spec() {
    assert_eq!(std::mem::size_of::<BvhNode>(), 32);
    assert_eq!(std::mem::size_of::<TriMeta>(), 4);
}

#[test]
fn disabled_presets_report_zero_bvh_need() {
    let mut cfg = AppConfig::default();
    cfg.apply_enhanced_preset(EnhancedPreset::Ps2Authentic);
    assert!(!needs_static_contact_bvh(&cfg.game));
    cfg.apply_enhanced_preset(EnhancedPreset::Sh2ee);
    assert!(!needs_static_contact_bvh(&cfg.game));
    cfg.apply_enhanced_preset(EnhancedPreset::NativeEnhanced);
    assert!(needs_static_contact_bvh(&cfg.game));
}

#[test]
fn filters_non_opaque_cutout_and_degenerate_triangles() {
    let mut map = empty_map("hp37.map");
    // Material 0: untextured solid; Material 1: RGBA8 cutout; Material 2: RGBA8 solid.
    map.materials.push(mat(0));
    map.materials.push(mat(10));
    map.materials.push(mat(11));

    map.textures.insert(
        10,
        MapTexture {
            id: 10,
            width: 2,
            height: 2,
            kind: MapTexture::KIND_RGBA8,
            data: vec![
                255, 255, 255, 255, 255, 255, 255, 0, // cutout pixel
                255, 255, 255, 255, 255, 255, 255, 255,
            ],
        },
    );
    map.textures.insert(
        11,
        MapTexture {
            id: 11,
            width: 2,
            height: 2,
            kind: MapTexture::KIND_RGBA8,
            data: vec![255; 16],
        },
    );

    map.batches
        .push(quad_batch(BatchGroup::Opaque, 0, 0x0000, 100.0));
    map.batches
        .push(quad_batch(BatchGroup::Opaque, 1, 0x0000, 50.0)); // cutout — must skip
    map.batches
        .push(quad_batch(BatchGroup::Transparent, 2, 0x0000, 10.0)); // non-opaque
    map.batches
        .push(quad_batch(BatchGroup::Decal, 2, 0x0000, 20.0)); // decal

    let mut degen = quad_batch(BatchGroup::Opaque, 2, 0x0000, 0.0);
    degen.indices = vec![0, 0, 1, 0, 1, 2]; // 1 repeated-index tri + 1 valid tri
    map.batches.push(degen);

    let bvh = StaticMapContactBvh::from_map(&map);
    let stats = bvh.stats();
    assert_eq!(stats.triangle_count, 3);
    assert_eq!(stats.cutout_tris_skipped, 2);
    assert_eq!(stats.degenerate_tris_skipped, 1);

    let hit = bvh
        .raycast_vertical(0.0, -50.0, 200.0, 0.0, None)
        .expect("should hit solid quad at y=0");
    assert!((hit.point.y - 0.0).abs() < 1e-3);
    assert!(hit.normal.y <= 0.0, "floor normal must face up (-Y)");
}

#[test]
fn alpha_cutout_block_detector_handles_dxt_formats() {
    // DXT1 opaque (c0 > c1)
    let dxt1_opaque = MapTexture {
        id: 1,
        width: 4,
        height: 4,
        kind: MapTexture::KIND_DXT1,
        data: vec![0xff, 0xff, 0x00, 0x00, 0xff, 0xff, 0xff, 0xff],
    };
    assert!(!texture_has_alpha_cutout(&dxt1_opaque));

    // DXT1 cutout (c0 <= c1 with index 3 used)
    let dxt1_cut = MapTexture {
        id: 2,
        width: 4,
        height: 4,
        kind: MapTexture::KIND_DXT1,
        data: vec![0x00, 0x00, 0xff, 0xff, 0x03, 0x00, 0x00, 0x00],
    };
    assert!(texture_has_alpha_cutout(&dxt1_cut));

    // DXT3 solid vs zero alpha nibble
    let mut dxt3 = MapTexture {
        id: 3,
        width: 4,
        height: 4,
        kind: MapTexture::KIND_DXT3,
        data: vec![0xff; 16],
    };
    assert!(!texture_has_alpha_cutout(&dxt3));
    dxt3.data[0] = 0xf0;
    assert!(texture_has_alpha_cutout(&dxt3));

    // DXT5 6-step mode (`a0 == a1 == 200`) with index 6 -> 0
    let dxt5_cut = MapTexture {
        id: 4,
        width: 4,
        height: 4,
        kind: MapTexture::KIND_DXT5,
        data: vec![200, 200, 6, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
    };
    assert!(texture_has_alpha_cutout(&dxt5_cut));

    // DXT5 8-step mode (`a0 = 255 > a1 = 128`) -> never 0
    let dxt5_solid = MapTexture {
        id: 5,
        width: 4,
        height: 4,
        kind: MapTexture::KIND_DXT5,
        data: vec![
            255, 128, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0, 0, 0, 0, 0, 0, 0, 0,
        ],
    };
    assert!(!texture_has_alpha_cutout(&dxt5_solid));
}

#[test]
fn visibility_filter_toggles_variant_without_rebuild() {
    let mut map = empty_map("hp37.map");
    map.materials.push(mat(0));
    // Variant door at y=20 (`geo_id = 0x0201` -> part_group=2, variant=1 -> room 37+2=39 bit 0).
    map.batches
        .push(quad_batch(BatchGroup::Opaque, 0, 0x0201, 20.0));
    // Base floor at y=100 (`geo_id = 0x0000`).
    map.batches
        .push(quad_batch(BatchGroup::Opaque, 0, 0x0000, 100.0));

    let bvh = StaticMapContactBvh::from_map(&map);
    assert_eq!(bvh.base_room_id(), 37);

    let mut hide_filter = MapPartVisibilityFilter::new();
    hide_filter.set_room_mask(39, 0);
    let hit_hidden = bvh
        .raycast_vertical(0.0, -50.0, 200.0, 0.0, Some(&hide_filter))
        .expect("should bypass hidden variant and hit base floor");
    assert!((hit_hidden.point.y - 100.0).abs() < 1e-3);

    let mut show_filter = MapPartVisibilityFilter::new();
    show_filter.set_room_mask(39, 1);
    let hit_visible = bvh
        .raycast_vertical(0.0, -50.0, 200.0, 0.0, Some(&show_filter))
        .expect("should hit visible variant door");
    assert!((hit_visible.point.y - 20.0).abs() < 1e-3);
}

#[test]
fn sphere_pushout_reports_penetration_and_respects_filter() {
    let mut map = empty_map("hp37.map");
    map.materials.push(mat(0));
    map.batches
        .push(quad_batch(BatchGroup::Opaque, 0, 0x0201, 0.0));
    let bvh = StaticMapContactBvh::from_map(&map);

    let mut hits = Vec::new();
    let mut hide = MapPartVisibilityFilter::new();
    hide.set_room_mask(39, 0);
    bvh.query_sphere_pushout(Vec3::new(0.0, -30.0, 0.0), 50.0, Some(&hide), &mut hits);
    assert!(hits.is_empty());

    bvh.query_sphere_pushout(Vec3::new(0.0, -30.0, 0.0), 50.0, None, &mut hits);
    assert!(!hits.is_empty());
    let max_pen = hits.iter().map(|h| h.distance).fold(0.0f32, f32::max);
    assert!(
        (max_pen - 20.0).abs() < 1e-2,
        "expected 20 mm penetration, got {max_pen}"
    );
}

#[test]
fn retail_ps125_meets_memory_and_build_budget() {
    let Some(path) = retail_map_path("bg/ps/ps125.map") else {
        return;
    };
    let bytes = std::fs::read(&path).expect("read ps125.map");
    let map = parse_map(&bytes, "ps125.map").expect("parse ps125.map");

    let start = Instant::now();
    let bvh = StaticMapContactBvh::from_map(&map);
    let elapsed_ms = start.elapsed().as_secs_f64() * 1000.0;
    let stats = bvh.stats();
    assert_eq!(stats.triangle_count, 14_059);
    assert_eq!(stats.cutout_tris_skipped, 8_659);
    assert_eq!(stats.degenerate_tris_skipped, 3);
    assert!(
        bvh.max_depth() < super::types::MAX_BVH_STACK_DEPTH,
        "ps125 BVH depth {} exceeded stack cap {}",
        bvh.max_depth(),
        super::types::MAX_BVH_STACK_DEPTH
    );
    assert!(
        stats.resident_bytes < 1_500_000,
        "ps125 BVH RAM {} B exceeded 1.5 MB budget",
        stats.resident_bytes
    );
    // Use generous debug-mode guard while printing measured wall time; release builds stay < 2.5 ms.
    let limit_ms = if cfg!(debug_assertions) { 100.0 } else { 5.0 };
    assert!(
        elapsed_ms < limit_ms,
        "ps125 BVH build took {elapsed_ms:.2} ms (limit {limit_ms:.1} ms)"
    );
}

#[test]
fn retail_hp37_variant_0x201_filters_dynamically() {
    let Some(path) = retail_map_path("bg/hp/hp37.map") else {
        return;
    };
    let bytes = std::fs::read(&path).expect("read hp37.map");
    let map = parse_map(&bytes, "hp37.map").expect("parse hp37.map");
    let door_batch = map
        .batches
        .iter()
        .find(|b| b.group == BatchGroup::Opaque && b.geo_id == 0x0201)
        .expect("hp37.map must contain opaque geo_id 0x0201 Examination Room door");

    let center =
        Vec3::from_array(door_batch.bounds_min).lerp(Vec3::from_array(door_batch.bounds_max), 0.5);
    let mut best_tri_center = center;
    if door_batch.indices.len() >= 3 {
        let a = Vec3::from_array(door_batch.positions[door_batch.indices[0] as usize]);
        let b = Vec3::from_array(door_batch.positions[door_batch.indices[1] as usize]);
        let c = Vec3::from_array(door_batch.positions[door_batch.indices[2] as usize]);
        best_tri_center = (a + b + c) / 3.0;
    }
    let bvh = StaticMapContactBvh::from_map(&map);
    assert_eq!(bvh.base_room_id(), 37);

    let mut hide = MapPartVisibilityFilter::new();
    hide.set_room_mask(39, 0);
    let mut show = MapPartVisibilityFilter::new();
    show.set_room_mask(39, 1);

    let mut hits_hidden = Vec::new();
    bvh.query_sphere_pushout(best_tri_center, 40.0, Some(&hide), &mut hits_hidden);
    assert!(
        hits_hidden
            .iter()
            .all(|h| !(h.meta.part_group == 2 && h.meta.variant_index == 1)),
        "hidden hp37 0x0201 variant must never register contact hits"
    );

    let mut hits_visible = Vec::new();
    bvh.query_sphere_pushout(best_tri_center, 40.0, Some(&show), &mut hits_visible);
    assert!(
        hits_visible
            .iter()
            .any(|h| h.meta.part_group == 2 && h.meta.variant_index == 1),
        "visible hp37 0x0201 variant must register contact hits"
    );
}

#[test]
fn hybrid_ground_height_and_segment_raycast_work_with_cld_clamp() {
    use crate::collision::CollisionWorld;
    use sh2_assets::formats::cld::FloorTriangle;

    let mut map = empty_map("ap01.map");
    map.materials.push(mat(0));
    map.batches
        .push(quad_batch(BatchGroup::Opaque, 0, 0x0000, 120.0));
    let bvh = StaticMapContactBvh::from_map(&map);
    let seg_hit = bvh
        .raycast_segment(Vec3::new(0.0, 0.0, 0.0), Vec3::new(0.0, 300.0, 0.0), None)
        .expect("segment raycast should hit y=120");
    assert!((seg_hit.point.y - 120.0).abs() < 1e-3);

    // Empty .cld falls back cleanly to BVH.
    let empty_cld = CollisionWorld::new();
    let (h, n) = hybrid_ground_height(&empty_cld, Some(&bvh), None, (0.0, 0.0), 0.0, 300.0, 200.0)
        .expect("hybrid query should fall back to BVH when .cld has no floor");
    assert!((h - 120.0).abs() < 1e-3);
    assert!(n.y <= 0.0);

    // Real .cld floor at y = 200: BVH delta = 80 mm <= 100 mm prefers BVH (y = 120);
    // delta = 80 mm > 50 mm clamps safely back to .cld (y = 200).
    let mut cld = CollisionWorld::new();
    cld.floors.push(FloorTriangle::new(
        [
            [-600.0, 200.0, -600.0],
            [600.0, 200.0, -600.0],
            [600.0, 200.0, 600.0],
        ],
        0,
    ));
    cld.floors.push(FloorTriangle::new(
        [
            [-600.0, 200.0, -600.0],
            [600.0, 200.0, 600.0],
            [-600.0, 200.0, 600.0],
        ],
        0,
    ));
    let (prefer_bvh, _) =
        hybrid_ground_height(&cld, Some(&bvh), None, (0.0, 0.0), -100.0, 400.0, 100.0)
            .expect("hybrid hit within delta");
    assert!((prefer_bvh - 120.0).abs() < 1e-3);

    let (clamped_cld, _) =
        hybrid_ground_height(&cld, Some(&bvh), None, (0.0, 0.0), -100.0, 400.0, 50.0)
            .expect("hybrid hit outside delta");
    assert!((clamped_cld - 200.0).abs() < 1e-3);
}

#[test]
fn vertical_raycast_hits_exact_aabb_xz_boundaries_without_nan() {
    let mut map = empty_map("ap01.map");
    map.materials.push(mat(0));
    map.batches
        .push(quad_batch(BatchGroup::Opaque, 0, 0x0000, 10.0));
    let bvh = StaticMapContactBvh::from_map(&map);

    for (x, z) in [
        (-500.0_f32, -500.0_f32),
        (500.0, -500.0),
        (500.0, 500.0),
        (-500.0, 500.0),
        (-500.0, 0.0),
        (500.0, 0.0),
        (0.0, -500.0),
        (0.0, 500.0),
    ] {
        let hit = bvh
            .raycast_vertical(x, -50.0, 50.0, z, None)
            .unwrap_or_else(|| panic!("missed exact AABB boundary ({x}, {z})"));
        assert!((hit.point.y - 10.0).abs() < 1e-3);
    }
}

#[test]
fn skewed_geometry_stays_within_stack_depth_with_zero_dropped_tris() {
    let mut map = empty_map("ap01.map");
    map.materials.push(mat(0));
    let mut positions = Vec::new();
    let mut indices = Vec::new();
    let n = 160usize;
    let mut centers = Vec::with_capacity(n);
    for i in 0..n {
        let x0 = (1.07_f32).powi(i as i32) * 10.0;
        let x1 = x0 + 10.0;
        let base = positions.len() as u32;
        positions.push([x0, 0.0, -10.0]);
        positions.push([x1, 0.0, -10.0]);
        positions.push([x0, 0.0, 10.0]);
        indices.push(base);
        indices.push(base + 1);
        indices.push(base + 2);
        centers.push((x0 + 2.0, 0.0));
    }
    let count = positions.len();
    map.batches.push(MapBatch {
        group: BatchGroup::Opaque,
        material_index: 0,
        geo_id: 0,
        bounds_min: [0.0, 0.0, -5.0],
        bounds_max: [1e12, 0.0, 5.0],
        positions,
        uvs: vec![[0.0, 0.0]; count],
        colors: vec![[255; 4]; count],
        normals: vec![[0.0, -1.0, 0.0]; count],
        indices,
    });
    let bvh = StaticMapContactBvh::from_map_with_config(
        &map,
        ContactBvhConfig {
            max_leaf_tris: 1,
            sah_bins: 12,
        },
    );
    assert_eq!(bvh.triangle_count(), n);
    assert!(
        bvh.max_depth() < super::types::MAX_BVH_STACK_DEPTH,
        "skewed tree depth {} exceeded stack cap {}",
        bvh.max_depth(),
        super::types::MAX_BVH_STACK_DEPTH
    );
    for (idx, (cx, cz)) in centers.iter().enumerate() {
        assert!(
            bvh.raycast_vertical(*cx, -10.0, 10.0, *cz, None).is_some(),
            "triangle {idx} at x={cx} was dropped by BVH traversal"
        );
    }
}
