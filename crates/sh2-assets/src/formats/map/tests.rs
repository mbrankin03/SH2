use super::geometry::parse_mesh_group;
use super::*;

#[test]
fn test_map_material_d3dcolor_unpacking_matches_sh2pc_005b2190() {
    // Retail `data/bg/ob/ob01.map` mat[2] / mat[11]: untextured, color = 0xffb2b2b2
    let mat_light_grey = MapMaterial {
        mode: 1,
        texture_id: 0,
        color: 0xffb2_b2b2,
        overlay: 0xff00_0000,
        specularity: 0.0,
    };
    assert!(mat_light_grey.is_untextured());
    assert_eq!(mat_light_grey.diffuse_rgba_u8(), [0xb2, 0xb2, 0xb2, 0xff]);
    let f = mat_light_grey.diffuse_rgba_f32();
    assert!((f[0] - (178.0 / 255.0)).abs() < 1e-6);
    assert!((f[1] - (178.0 / 255.0)).abs() < 1e-6);
    assert!((f[2] - (178.0 / 255.0)).abs() < 1e-6);
    assert_eq!(f[3], 1.0);

    // Retail `data/bg/ob/ob01.map` mat[22]: untextured, color = 0xff7f7f7f
    let mat_mid_grey = MapMaterial {
        mode: 1,
        texture_id: 0,
        color: 0xff7f_7f7f,
        overlay: 0xff00_0000,
        specularity: 0.0,
    };
    assert!(mat_mid_grey.is_untextured());
    assert_eq!(mat_mid_grey.diffuse_rgba_u8(), [0x7f, 0x7f, 0x7f, 0xff]);

    // Asymmetric channel order check (`0xAARRGGBB` -> R=0xaa, G=0x55, B=0x11, A forced to 1.0
    // per `sh2pc.exe` `FUN_005b2190` `0x005b2190`: `_DAT_01db888c = 0x3f800000`)
    let mat_asym = MapMaterial {
        mode: 1,
        texture_id: 0,
        color: 0x33aa_5511,
        overlay: 0,
        specularity: 0.0,
    };
    assert_eq!(mat_asym.diffuse_rgba_u8(), [0xaa, 0x55, 0x11, 0xff]);
    let fa = mat_asym.diffuse_rgba_f32();
    assert!((fa[0] - (0xaa as f32 / 255.0)).abs() < 1e-6);
    assert!((fa[1] - (0x55 as f32 / 255.0)).abs() < 1e-6);
    assert!((fa[2] - (0x11 as f32 / 255.0)).abs() < 1e-6);
    assert_eq!(fa[3], 1.0);
}

#[test]
fn test_interleaved_vertices_modulates_mode_1_2_6_material_color() {
    let batch = MapBatch {
        group: BatchGroup::Opaque,
        material_index: 0,
        geo_id: 0,
        bounds_min: [0.0; 3],
        bounds_max: [0.0; 3],
        positions: vec![[0.0, 0.0, 0.0]],
        uvs: vec![[0.5, 0.5]],
        colors: vec![[255, 255, 255, 128]],
        normals: vec![[0.0, 1.0, 0.0]],
        indices: vec![0],
    };

    let untextured = MapMaterial {
        mode: 1,
        texture_id: 0,
        color: 0xff80_4020,
        overlay: 0,
        specularity: 0.0,
    };
    let verts_untex = batch.interleaved_vertices_for_material(Some(&untextured));
    assert!((verts_untex[0].color[0] - (0x80 as f32 / 255.0)).abs() < 1e-6);
    assert!((verts_untex[0].color[1] - (0x40 as f32 / 255.0)).abs() < 1e-6);
    assert!((verts_untex[0].color[2] - (0x20 as f32 / 255.0)).abs() < 1e-6);
    // Vertex alpha must be preserved (`c26.w = 1.0`).
    assert!((verts_untex[0].color[3] - (128.0 / 255.0)).abs() < 1e-6);

    // `sh2pc.exe` `FUN_005b4940` (`0x005b4940:2243`) uploads `c26` unconditionally and
    // `VS[5]`/`VS[7]` (`mode 1/2/6`) multiply lit diffuse by `c26` for textured batches too.
    let textured = MapMaterial {
        mode: 1,
        texture_id: 4654,
        color: 0xff80_4020,
        overlay: 0,
        specularity: 0.0,
    };
    let verts_tex = batch.interleaved_vertices_for_material(Some(&textured));
    assert!((verts_tex[0].color[0] - (0x80 as f32 / 255.0)).abs() < 1e-6);
    assert!((verts_tex[0].color[1] - (0x40 as f32 / 255.0)).abs() < 1e-6);
    assert!((verts_tex[0].color[2] - (0x20 as f32 / 255.0)).abs() < 1e-6);
    assert!((verts_tex[0].color[3] - (128.0 / 255.0)).abs() < 1e-6);
}

#[test]
fn test_parse_textures_subfile_preserves_first_non_empty_sprite() {
    // Subfile body: 16B header + 32B block header (tex_id=500, sprite_count=2)
    // + sprite 0 (2x2 BGRA8, len=16, blue=11) + sprite 1 (1x1 BGRA8, len=4, blue=99)
    let mut buf = vec![0u8; 16];
    let mut blk = [0u8; 32];
    blk[0..4].copy_from_slice(&500u32.to_le_bytes());
    blk[12..16].copy_from_slice(&2u32.to_le_bytes());
    buf.extend_from_slice(&blk);

    // Sprite 0: 2x2 BGRA8
    let mut spr0 = [0u8; 32];
    spr0[8..10].copy_from_slice(&2u16.to_le_bytes());
    spr0[10..12].copy_from_slice(&2u16.to_le_bytes());
    spr0[12] = 0x20;
    spr0[13] = 0;
    spr0[16..20].copy_from_slice(&16u32.to_le_bytes());
    buf.extend_from_slice(&spr0);
    buf.extend_from_slice(&[11u8; 16]);

    // Sprite 1: 1x1 BGRA8 (must not overwrite sprite 0)
    let mut spr1 = [0u8; 32];
    spr1[8..10].copy_from_slice(&1u16.to_le_bytes());
    spr1[10..12].copy_from_slice(&1u16.to_le_bytes());
    spr1[12] = 0x20;
    spr1[13] = 0;
    spr1[16..20].copy_from_slice(&4u32.to_le_bytes());
    buf.extend_from_slice(&spr1);
    buf.extend_from_slice(&[99u8; 4]);

    let mut map = MapFile::default();
    parse_textures_subfile(&buf, 0, &mut map).expect("subfile must parse");
    let tex = map.textures.get(&500).expect("tex_id 500 must exist");
    assert_eq!((tex.width, tex.height), (2, 2));
    assert_eq!(tex.data, vec![11u8; 16]);
}

#[test]
fn test_parse_mesh_group_index_mult_not_clamped() {
    // Minimal mesh group with 1 mesh, 1 vertex section (3 verts, stride 0x14), 3 indices,
    // and 1 part group with 2 parts:
    // - part 0: prim_type_idx=1 (list), strip_len=1, index_mult=0 -> advances cursor by 0 (NOT 3)
    // - part 1: prim_type_idx=1 (list), strip_len=1, index_mult=3 -> consumes indices[0..3]
    let mut buf = Vec::new();
    buf.extend_from_slice(&1u32.to_le_bytes()); // mesh count = 1
    buf.extend_from_slice(&8u32.to_le_bytes()); // mesh[0] offset = 8

    let mesh_start = buf.len();
    buf.resize(mesh_start + 52, 0);

    // Part group header (12B): material=0, section=0, part_count=2
    buf.extend_from_slice(&0u32.to_le_bytes());
    buf.extend_from_slice(&0u32.to_le_bytes());
    buf.extend_from_slice(&2u32.to_le_bytes());
    // Part 0 (8B): strip_len=1, prim_type_idx=1, index_mult=0
    buf.extend_from_slice(&1u16.to_le_bytes());
    buf.push(1);
    buf.push(0);
    buf.extend_from_slice(&0u32.to_le_bytes());
    // Part 1 (8B): strip_len=1, prim_type_idx=1, index_mult=3
    buf.extend_from_slice(&1u16.to_le_bytes());
    buf.push(1);
    buf.push(3);
    buf.extend_from_slice(&0u32.to_le_bytes());

    // Vertex section at `vtx_ofs`
    let vtx_ofs = (buf.len() - mesh_start) as u32;
    buf.extend_from_slice(&0u32.to_le_bytes());
    buf.extend_from_slice(&1u32.to_le_bytes()); // section count = 1
    buf.extend_from_slice(&0u32.to_le_bytes()); // sec[0] ofs = 0
    buf.extend_from_slice(&0x14u32.to_le_bytes()); // stride = 0x14
    buf.extend_from_slice(&(3 * 0x14u32).to_le_bytes()); // length = 3 * 0x14
    for i in 0..3 {
        let x = i as f32;
        buf.extend_from_slice(&x.to_le_bytes());
        buf.extend_from_slice(&0.0f32.to_le_bytes());
        buf.extend_from_slice(&0.0f32.to_le_bytes());
        buf.extend_from_slice(&0.0f32.to_le_bytes());
        buf.extend_from_slice(&0.0f32.to_le_bytes());
    }

    // Index buffer at `idx_ofs`: [0, 1, 2]
    let idx_ofs = (buf.len() - mesh_start) as u32;
    for idx in [0u16, 1, 2] {
        buf.extend_from_slice(&idx.to_le_bytes());
    }
    let idx_len = 6u32;

    buf[mesh_start + 32..mesh_start + 36].copy_from_slice(&vtx_ofs.to_le_bytes());
    buf[mesh_start + 36..mesh_start + 40].copy_from_slice(&idx_ofs.to_le_bytes());
    buf[mesh_start + 40..mesh_start + 44].copy_from_slice(&idx_len.to_le_bytes());
    buf[mesh_start + 48..mesh_start + 52].copy_from_slice(&1u32.to_le_bytes()); // pg_count = 1

    let mut map = MapFile::default();
    parse_mesh_group(&buf, 0, BatchGroup::Opaque, &mut map).expect("mesh group must parse");
    assert_eq!(
        map.batches.len(),
        1,
        "part 0 with index_mult=0 must not advance cursor past the 3 indices needed by part 1"
    );
    assert_eq!(map.batches[0].indices, vec![0, 1, 2]);
}

#[test]
fn test_interleaved_vertices_respects_shader_mode_c26_gating() {
    let batch = MapBatch {
        group: BatchGroup::Opaque,
        material_index: 0,
        geo_id: 0,
        bounds_min: [0.0; 3],
        bounds_max: [0.0; 3],
        positions: vec![[0.0, 0.0, 0.0]],
        uvs: vec![[0.5, 0.5]],
        colors: vec![[200, 150, 100, 128]],
        normals: vec![[0.0, 1.0, 0.0]],
        indices: vec![0],
    };

    // Modes 0, 3, 4, 5, 7 ignore `c26` in `sh2pc.exe` (`VS[1..4, 6, 8]`).
    // Even with `color == 0xff000000` (seen on 19 retail `data/bg/` untextured batches),
    // vertex RGB and alpha must remain untouched.
    for mode in [0u16, 3, 4, 5, 7] {
        let mat = MapMaterial {
            mode,
            texture_id: 0,
            color: 0xff00_0000,
            overlay: 0,
            specularity: 0.0,
        };
        assert!(
            !mat.uses_diffuse_color_constant(),
            "mode {mode} must not consume c26"
        );
        let verts = batch.interleaved_vertices_for_material(Some(&mat));
        assert!((verts[0].color[0] - (200.0 / 255.0)).abs() < 1e-6);
        assert!((verts[0].color[1] - (150.0 / 255.0)).abs() < 1e-6);
        assert!((verts[0].color[2] - (100.0 / 255.0)).abs() < 1e-6);
        assert!((verts[0].color[3] - (128.0 / 255.0)).abs() < 1e-6);
    }

    // Modes 1, 2, 6 consume `c26` (`VS[5]` `0x008ef230` / `VS[7]` `0x008efa10`), modulating
    // vertex RGB by `diffuse_rgba_f32()` while preserving vertex alpha.
    for mode in [1u16, 2, 6] {
        let mat = MapMaterial {
            mode,
            texture_id: 0,
            color: 0xff80_4020,
            overlay: 0,
            specularity: 0.0,
        };
        assert!(
            mat.uses_diffuse_color_constant(),
            "mode {mode} must consume c26"
        );
        let verts = batch.interleaved_vertices_for_material(Some(&mat));
        assert!((verts[0].color[0] - (200.0 / 255.0) * (0x80 as f32 / 255.0)).abs() < 1e-6);
        assert!((verts[0].color[1] - (150.0 / 255.0) * (0x40 as f32 / 255.0)).abs() < 1e-6);
        assert!((verts[0].color[2] - (100.0 / 255.0) * (0x20 as f32 / 255.0)).abs() < 1e-6);
        assert!((verts[0].color[3] - (128.0 / 255.0)).abs() < 1e-6);
    }
}

#[test]
fn test_texture_uv_wrap_axes_clamps_within_bounds_and_wraps_tiling_axes() {
    let mut map = MapFile::default();
    for tid in [4650u16, 4660, 3336, 1864] {
        map.materials.push(MapMaterial {
            mode: 1,
            texture_id: tid,
            color: 0xffff_ffff,
            overlay: 0,
            specularity: 0.0,
        });
    }
    // mat[0] (tid=4650): strictly within [0, 1] + tiny float rounding (-0.0004..=1.0004)
    map.batches.push(MapBatch {
        group: BatchGroup::Decal,
        material_index: 0,
        geo_id: 0,
        bounds_min: [0.0; 3],
        bounds_max: [0.0; 3],
        positions: vec![[0.0; 3]; 3],
        uvs: vec![[-0.0004, 0.0003], [1.0004, 0.0], [0.5, 0.999]],
        colors: vec![[255; 4]; 3],
        normals: vec![[0.0, 1.0, 0.0]; 3],
        indices: vec![0, 1, 2],
    });
    // mat[2] (tid=3336): wraps horizontally (U=[-0.6156, 1.4953]), clamped vertically
    map.batches.push(MapBatch {
        group: BatchGroup::Opaque,
        material_index: 2,
        geo_id: 0,
        bounds_min: [0.0; 3],
        bounds_max: [0.0; 3],
        positions: vec![[0.0; 3]; 3],
        uvs: vec![[-0.6156, 0.0], [1.4953, 1.0], [0.5, 0.5]],
        colors: vec![[255; 4]; 3],
        normals: vec![[0.0, 1.0, 0.0]; 3],
        indices: vec![0, 1, 2],
    });
    // mat[3] (tid=1864): wraps vertically only
    map.batches.push(MapBatch {
        group: BatchGroup::Opaque,
        material_index: 3,
        geo_id: 0,
        bounds_min: [0.0; 3],
        bounds_max: [0.0; 3],
        positions: vec![[0.0; 3]; 3],
        uvs: vec![[0.0, 0.0], [1.0, 2.0], [0.5, 0.5]],
        colors: vec![[255; 4]; 3],
        normals: vec![[0.0, 1.0, 0.0]; 3],
        indices: vec![0, 1, 2],
    });

    assert_eq!(map.texture_uv_wrap_axes(0), (false, false));
    assert_eq!(map.texture_uv_wrap_axes(4650), (false, false));
    assert_eq!(map.texture_uv_wrap_axes(4660), (false, false));
    assert_eq!(map.texture_uv_wrap_axes(3336), (true, false));
    assert_eq!(map.texture_uv_wrap_axes(1864), (false, true));
}

#[test]
fn test_map_texture_rgba8_zero_swizzle_matches_bgra8_parity() {
    let rgba_pixels = vec![
        10, 20, 30, 255, // px 0
        200, 150, 100, 128, // px 1
        0, 255, 64, 0, // px 2
        12, 34, 56, 78, // px 3
    ];
    let mut bgra_pixels = rgba_pixels.clone();
    for px in bgra_pixels.as_chunks_mut::<4>().0 {
        px.swap(0, 2);
    }

    let rgba_tex = MapTexture {
        id: 42,
        width: 2,
        height: 2,
        kind: MapTexture::KIND_RGBA8,
        data: rgba_pixels.clone(),
    };
    let bgra_tex = MapTexture {
        id: 42,
        width: 2,
        height: 2,
        kind: MapTexture::KIND_BGRA8,
        data: bgra_pixels,
    };

    assert_eq!(rgba_tex.to_rgba().unwrap(), bgra_tex.to_rgba().unwrap());
    assert_eq!(rgba_tex.to_rgba().unwrap(), rgba_pixels);
    let cow = rgba_tex.to_rgba_cow().unwrap();
    assert!(matches!(cow, std::borrow::Cow::Borrowed(_)));
    assert_eq!(&*cow, rgba_pixels.as_slice());
    assert_eq!(rgba_tex.into_rgba().unwrap(), rgba_pixels);
    assert_eq!(bgra_tex.into_rgba().unwrap(), rgba_pixels);
}

#[test]
fn test_parse_map_textures_only_skips_geometry_and_filters_tids() {
    // Build a synthetic `.map` with 2 sub-files:
    // - sub-file 0: type=1 (corrupt/dummy geometry body that would fail `parse_geometry_subfile`)
    // - sub-file 1: type=2 (textures 100 and 200)
    let mut tex_body = vec![0u8; 16];
    for (tid, fill) in [(100u32, 0x11u8), (200u32, 0x22u8)] {
        let mut blk = [0u8; 32];
        blk[0..4].copy_from_slice(&tid.to_le_bytes());
        blk[12..16].copy_from_slice(&1u32.to_le_bytes());
        tex_body.extend_from_slice(&blk);

        let mut spr = [0u8; 32];
        spr[8..10].copy_from_slice(&2u16.to_le_bytes());
        spr[10..12].copy_from_slice(&2u16.to_le_bytes());
        spr[12] = 0x20;
        spr[13] = 0;
        spr[16..20].copy_from_slice(&16u32.to_le_bytes());
        tex_body.extend_from_slice(&spr);
        tex_body.extend_from_slice(&[fill; 16]);
    }

    let dummy_geo = vec![0xFFu8; 32];
    let mut map_bytes = Vec::new();
    map_bytes.extend_from_slice(&MAP_MAGIC.to_le_bytes());
    map_bytes.extend_from_slice(&0u32.to_le_bytes());
    map_bytes.extend_from_slice(&2u32.to_le_bytes()); // sub_count = 2
    map_bytes.extend_from_slice(&0u32.to_le_bytes());

    // Sub-file 1 (geometry, type=1)
    map_bytes.extend_from_slice(&1u32.to_le_bytes());
    map_bytes.extend_from_slice(&(dummy_geo.len() as u32).to_le_bytes());
    map_bytes.extend_from_slice(&[0u8; 8]);
    map_bytes.extend_from_slice(&dummy_geo);

    // Sub-file 2 (textures, type=2)
    map_bytes.extend_from_slice(&2u32.to_le_bytes());
    map_bytes.extend_from_slice(&(tex_body.len() as u32).to_le_bytes());
    map_bytes.extend_from_slice(&[0u8; 8]);
    map_bytes.extend_from_slice(&tex_body);

    let all = parse_map_textures_only(&map_bytes, None).expect("unfiltered parse");
    assert_eq!(all.len(), 2);
    assert_eq!(all[&100].data, vec![0x11u8; 16]);
    assert_eq!(all[&200].data, vec![0x22u8; 16]);

    let mut filter = std::collections::HashSet::new();
    filter.insert(200u32);
    let filtered = parse_map_textures_only(&map_bytes, Some(&filter)).expect("filtered parse");
    assert_eq!(filtered.len(), 1);
    assert!(!filtered.contains_key(&100));
    assert_eq!(filtered[&200].data, vec![0x22u8; 16]);
}
