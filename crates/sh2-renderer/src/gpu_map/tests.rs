use super::*;
use sh2_assets::formats::map::{MapBatch, MapFile, MapMaterial};

fn make_triangle_batch(group: BatchGroup, material_index: usize, x_offset: f32) -> MapBatch {
    MapBatch {
        group,
        material_index,
        geo_id: 0,
        bounds_min: [0.0; 3],
        bounds_max: [0.0; 3],
        positions: vec![
            [x_offset, 0.0, 0.0],
            [x_offset + 10.0, 0.0, 0.0],
            [x_offset, 10.0, 0.0],
        ],
        normals: vec![[0.0, 0.0, 1.0]; 3],
        uvs: vec![[0.0, 0.0], [1.0, 0.0], [0.0, 1.0]],
        colors: vec![[255, 255, 255, 255]; 3],
        indices: vec![0, 1, 2],
    }
}

fn make_test_map() -> MapFile {
    let default_mat = MapMaterial {
        mode: 1,
        texture_id: 1,
        color: 0xffff_ffff,
        overlay: 0,
        specularity: 0.0,
    };
    MapFile {
        name: "er01.map".to_string(),
        materials: vec![default_mat; 6],
        batches: vec![
            // Transparent batches intentionally out of material order: 5, 1, 4
            make_triangle_batch(BatchGroup::Transparent, 5, 100.0),
            // Opaque batches out of material order: 3, 1, 3, 0
            make_triangle_batch(BatchGroup::Opaque, 3, 0.0),
            make_triangle_batch(BatchGroup::Decal, 4, 200.0),
            make_triangle_batch(BatchGroup::Opaque, 1, 10.0),
            make_triangle_batch(BatchGroup::Transparent, 1, 110.0),
            make_triangle_batch(BatchGroup::Decal, 2, -20_000.0),
            make_triangle_batch(BatchGroup::Opaque, 3, 20.0),
            make_triangle_batch(BatchGroup::Transparent, 4, 120.0),
            make_triangle_batch(BatchGroup::Opaque, 0, 30.0),
        ],
        ..Default::default()
    }
}

#[test]
fn pack_map_geometry_sorts_opaque_and_decal_by_material_and_preserves_transparent_order() {
    let map = make_test_map();
    let packed = pack_map_geometry(&map);

    assert_eq!(packed.batches.len(), 9);
    assert_eq!(packed.opaque_range, 0..4);
    assert_eq!(packed.decal_range, 4..6);
    assert_eq!(packed.transparent_range, 6..9);

    // Opaque sorted by material_index: 0, 1, 3, 3 (stable by source_batch_index: 1 before 6)
    let opaque_mats: Vec<usize> = packed.batches[packed.opaque_range.clone()]
        .iter()
        .map(|b| b.material_index)
        .collect();
    assert_eq!(opaque_mats, vec![0, 1, 3, 3]);
    assert_eq!(packed.batches[2].source_batch_index, 1);
    assert_eq!(packed.batches[3].source_batch_index, 6);

    // Decal sorted by material_index: 2, 4
    let decal_mats: Vec<usize> = packed.batches[packed.decal_range.clone()]
        .iter()
        .map(|b| b.material_index)
        .collect();
    assert_eq!(decal_mats, vec![2, 4]);

    // Transparent preserves exact original order: 5, 1, 4 (source indices 0, 4, 7)
    let trans_mats: Vec<usize> = packed.batches[packed.transparent_range.clone()]
        .iter()
        .map(|b| b.material_index)
        .collect();
    let trans_src: Vec<usize> = packed.batches[packed.transparent_range.clone()]
        .iter()
        .map(|b| b.source_batch_index)
        .collect();
    assert_eq!(trans_mats, vec![5, 1, 4]);
    assert_eq!(trans_src, vec![0, 4, 7]);
}

#[test]
fn pack_map_geometry_assigns_contiguous_base_vertex_and_first_index() {
    let map = make_test_map();
    let packed = pack_map_geometry(&map);

    assert_eq!(packed.vertices.len(), 9 * 3);
    assert_eq!(packed.indices.len(), 9 * 3);

    for (i, batch) in packed.batches.iter().enumerate() {
        assert_eq!(batch.base_vertex, (i * 3) as i32);
        assert_eq!(batch.first_index, (i * 3) as u32);
        assert_eq!(batch.num_indices, 3);
        // Verify the indexed vertices match the batch's bounds_min[0]
        let v0_idx =
            (batch.base_vertex as usize) + (packed.indices[batch.first_index as usize] as usize);
        assert_eq!(packed.vertices[v0_idx].position[0], batch.bounds_min[0]);
    }

    let expected_bytes =
        packed.vertices.len() * std::mem::size_of::<MapVertex>() + packed.indices.len() * 4;
    assert_eq!(packed.total_gpu_bytes, expected_bytes);
}

#[test]
fn resolve_mirror_decal_batch_handles_both_map_and_gpu_map_indices() {
    let mut map = make_test_map();
    // Make source batch 5 a flat mirror decal on X = -20000.0
    map.batches[5].positions = vec![
        [-20_000.0, -931.0, 20_350.0],
        [-20_000.0, -661.0, 20_350.0],
        [-20_000.0, -661.0, 20_569.0],
    ];
    let packed = pack_map_geometry(&map);
    let gpu_map = GpuMap {
        vertex_buffer: None,
        index_buffer: None,
        batches: packed.batches,
        opaque_range: packed.opaque_range,
        decal_range: packed.decal_range,
        transparent_range: packed.transparent_range,
        material_count: map.materials.len(),
        base_room_id: 1,
        visibility_filter: None,
        bounds_min: [-20_000.0, -931.0, 20_350.0],
        bounds_max: [-20_000.0, -661.0, 20_569.0],
        total_gpu_bytes: packed.total_gpu_bytes,
    };

    // Spec from `for_room_and_map` carries original source index 5
    let spec_from_map = PlanarMirrorSpec::for_room_and_map(0x01, &map).expect("er01 spec");
    assert_eq!(spec_from_map.decal_batch_index, Some(5));
    let resolved_map = gpu_map
        .resolve_mirror_decal_batch(&spec_from_map)
        .expect("must resolve source_batch_index after sorting");
    assert_eq!(resolved_map.source_batch_index, 5);

    // Spec from `for_room_and_gpu_map` carries sorted GpuMap index 4
    let spec_from_gpu =
        PlanarMirrorSpec::for_room_and_gpu_map(0x01, &gpu_map).expect("er01 gpu spec");
    assert_eq!(spec_from_gpu.decal_batch_index, Some(4));
    let resolved_gpu = gpu_map
        .resolve_mirror_decal_batch(&spec_from_gpu)
        .expect("must resolve sorted GpuMap index");
    assert_eq!(resolved_gpu.source_batch_index, 5);
}

#[test]
fn gpu_map_batch_index_range_checks_u32_overflow() {
    let mut batch = GpuMapBatch {
        first_index: 12,
        num_indices: 6,
        base_vertex: 4,
        source_batch_index: 0,
        gpu_bytes: 0,
        group: BatchGroup::Opaque,
        is_transparent: false,
        material_index: 0,
        geo_id: 0,
        part_group: 0,
        variant_index: 0,
        bounds_min: [0.0; 3],
        bounds_max: [1.0; 3],
    };
    assert_eq!(batch.index_range(), Some(12..18));
    batch.first_index = u32::MAX - 2;
    batch.num_indices = 6;
    assert_eq!(batch.index_range(), None);
}

#[test]
fn pack_map_geometry_injects_fog_matched_abyss_floor_only_for_cc74_to_cc77() {
    let mut map = make_test_map();
    let base_packed = pack_map_geometry(&map);
    assert_eq!(base_packed.batches.len(), 9);

    for (stem, (x0, x1, z0, z1)) in [
        ("bg/cc/cc74.map", (40_000.0, 60_000.0, -80_000.0, -60_000.0)),
        (
            "data/bg/cc/cc75.map",
            (40_000.0, 60_000.0, -60_000.0, -40_000.0),
        ),
        ("cc76.MAP", (60_000.0, 80_000.0, -80_000.0, -60_000.0)),
        ("cc77", (60_000.0, 80_000.0, -60_000.0, -40_000.0)),
    ] {
        map.name = stem.to_string();
        let packed = pack_map_geometry(&map);
        assert_eq!(packed.batches.len(), 10, "expected abyss floor on {stem}");
        assert_eq!(packed.opaque_range, 0..5);
        assert_eq!(packed.decal_range, 5..7);
        assert_eq!(packed.transparent_range, 7..10);

        let abyss = &packed.batches[4];
        assert_eq!(abyss.group, BatchGroup::Opaque);
        assert!(!abyss.is_transparent);
        assert_eq!(abyss.num_indices, 6);
        assert_eq!(abyss.material_index, 0);
        assert_eq!(abyss.variant_index, 0);
        assert_eq!(abyss.bounds_min[1], CC_PIER_ABYSS_FLOOR_Y_MM);
        assert_eq!(abyss.bounds_max[1], CC_PIER_ABYSS_FLOOR_Y_MM);
        assert!(abyss.bounds_min[0] <= x0 && abyss.bounds_max[0] >= x1);
        assert!(abyss.bounds_min[2] <= z0 && abyss.bounds_max[2] >= z1);

        let bv = abyss.base_vertex as usize;
        for vert in &packed.vertices[bv..bv + 4] {
            assert_eq!(vert.shader_mode, MAP_SHADER_FLAG_FOG_MATCHED_ABYSS);
            assert_eq!(vert.position[1], CC_PIER_ABYSS_FLOOR_Y_MM);
            assert_eq!(vert.normal, [0.0, -1.0, 0.0]);
        }
    }

    assert_eq!(cc_pier_abyss_tile_xz_bounds("cc73.map"), None);
    assert_eq!(cc_pier_abyss_tile_xz_bounds("ob01.map"), None);
}
