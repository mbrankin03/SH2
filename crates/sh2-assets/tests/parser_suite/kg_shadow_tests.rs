//! Retail integration tests for `.kg1` character shadow models, `.kg2` room shadow models,
//! `lens_flare.tbn2`, and `poison.tbn2` (`SH2-81`).

use super::ROOT_ASSETS;
use sh2_assets::error::AssetError;
use sh2_assets::formats::kg::{
    parse_kg, parse_kg1, parse_kg2, KgBoundingSphere, KgStrip, KgStripGeometry,
};
use sh2_assets::formats::texture::parse_texture_container;
use std::fs;
use std::path::{Path, PathBuf};

#[test]
fn empty_kg1_placeholder_and_truncated_kg_behavior() {
    let kg = parse_kg1(&[]).expect("empty .kg1 must parse cleanly");
    assert!(kg.parts.is_empty());
    assert_eq!(kg.total_strip_count(), 0);
    assert_eq!(kg.total_triangle_count(), 0);

    let err = parse_kg(&[0u8; 8]).unwrap_err();
    assert!(matches!(err, AssetError::BufferUnderflow { .. }));
}

#[test]
fn synthetic_kg1_triangle_strip_and_winding_polarity_match_sh2pc_00444830() {
    // 16B header + 96B part + 16B strip header + 2 payload qwords (3 vertices, 1 normal)
    let mut buf = vec![0u8; 16 + 0x60 + 48];
    buf[4..8].copy_from_slice(&1u32.to_le_bytes()); // part_count = 1
    let p = 16;
    buf[p + 4..p + 6].copy_from_slice(&3u16.to_le_bytes()); // bone_id = 3
    buf[p + 6..p + 8].copy_from_slice(&1u16.to_le_bytes()); // strip_count = 1
    let s = p + 0x60;
    buf[s..s + 2].copy_from_slice(&3u16.to_le_bytes()); // vertex_count = 3
    buf[s + 2..s + 4].copy_from_slice(&6u16.to_le_bytes()); // strip_type = 6 (+1 polarity)
    buf[s + 4..s + 6].copy_from_slice(&5u16.to_le_bytes());
    buf[s + 6..s + 8].copy_from_slice(&3u16.to_le_bytes()); // qword_count = 3
    let q1 = s + 16;
    buf[q1 + 6..q1 + 8].copy_from_slice(&1i16.to_le_bytes());
    buf[q1 + 8..q1 + 10].copy_from_slice(&100i16.to_le_bytes());
    buf[q1 + 14..q1 + 16].copy_from_slice(&1i16.to_le_bytes());
    let q2 = s + 32;
    buf[q2 + 2..q2 + 4].copy_from_slice(&32767i16.to_le_bytes());
    buf[q2 + 12..q2 + 14].copy_from_slice(&100i16.to_le_bytes());
    buf[q2 + 14..q2 + 16].copy_from_slice(&1i16.to_le_bytes());

    let kg = parse_kg1(&buf).expect("synthetic kg1 must parse");
    assert_eq!(kg.parts.len(), 1);
    assert_eq!(kg.parts[0].bone_or_object_id, 3);
    assert!(!kg.parts[0].has_embedded_matrix());
    let tris = kg.parts[0].strips[0].to_triangles();
    assert_eq!(tris.len(), 1);
    assert!((tris[0].normal[1] - 1.0).abs() < 1e-3);

    // Verify `part_count` is read strictly as `u16` at `+0x04` (ignoring `+0x06..+0x08`)
    buf[6..8].copy_from_slice(&0xBEEFu16.to_le_bytes());
    let kg_u16 = parse_kg1(&buf).expect("non-zero +0x06..+0x08 must not corrupt u16 part_count");
    assert_eq!(kg_u16.parts.len(), 1);

    // Verify `strip_type == 5 | 8` (`DAT_00932b0d = -1`) flips winding relative to `6 | 9` (`+1`).
    let make_strip = |strip_type: u16| KgStrip {
        vertex_count: 4,
        strip_type,
        bounding_sphere: KgBoundingSphere::default(),
        geometry: KgStripGeometry::TriangleStrip {
            vertices: vec![[0, 0, 0], [100, 0, 0], [0, 0, 100], [100, 0, 100]],
            face_normals: vec![[0.0, -1.0, 0.0], [0.0, -1.0, 0.0]],
        },
    };
    let t6 = make_strip(6).to_triangles();
    let t9 = make_strip(9).to_triangles();
    let t5 = make_strip(5).to_triangles();
    let t8 = make_strip(8).to_triangles();
    assert_eq!(t6, t9);
    assert_eq!(t5, t8);
    assert_eq!(
        t6[0].vertices,
        [[0.0, 0.0, 0.0], [100.0, 0.0, 0.0], [0.0, 0.0, 100.0]]
    );
    assert_eq!(
        t5[0].vertices,
        [[100.0, 0.0, 0.0], [0.0, 0.0, 0.0], [0.0, 0.0, 100.0]]
    );
    assert_eq!(
        t6[1].vertices,
        [[0.0, 0.0, 100.0], [100.0, 0.0, 0.0], [100.0, 0.0, 100.0]]
    );
    assert_eq!(
        t5[1].vertices,
        [[100.0, 0.0, 0.0], [0.0, 0.0, 100.0], [100.0, 0.0, 100.0]]
    );
}

#[test]
fn retail_kg1_and_kg2_strip_type_5_6_8_9_geometric_normals_match_q15_outward_normals() {
    let data_dir = Path::new(ROOT_ASSETS).join("data");
    if !data_dir.exists() {
        return;
    }
    for rel in [
        "bg/hp/hp37.kg2",
        "bg/ap/ap06.kg2",
        "chr/red/red.kg1",
        "chr/ike/ike.kg1",
    ] {
        let path = data_dir.join(rel);
        if !path.exists() {
            continue;
        }
        let kg = parse_kg(&fs::read(&path).expect("read retail kg")).expect("parse retail kg");
        let mut checked = 0usize;
        for part in &kg.parts {
            for strip in &part.strips {
                if !matches!(strip.strip_type, 5 | 6 | 8 | 9) {
                    continue;
                }
                for tri in strip.to_triangles() {
                    let [a, b, c] = tri.vertices;
                    let e1 = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
                    let e2 = [c[0] - a[0], c[1] - a[1], c[2] - a[2]];
                    let cr = [
                        e1[1] * e2[2] - e1[2] * e2[1],
                        e1[2] * e2[0] - e1[0] * e2[2],
                        e1[0] * e2[1] - e1[1] * e2[0],
                    ];
                    let cr_len_sq = cr[0] * cr[0] + cr[1] * cr[1] + cr[2] * cr[2];
                    if cr_len_sq < 1e-2 {
                        continue;
                    }
                    let dot = cr[0] * tri.normal[0] + cr[1] * tri.normal[1] + cr[2] * tri.normal[2];
                    assert!(
                        dot > 0.0,
                        "{rel} strip_type={} triangle winding disagrees with Q15 normal (dot={dot})",
                        strip.strip_type
                    );
                    checked += 1;
                }
            }
        }
        assert!(checked > 50, "{rel} must validate > 50 triangles");
    }
}

fn collect_files_with_ext(root: &Path, ext: &str, out: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(root) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect_files_with_ext(&path, ext, out);
        } else if path
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case(ext))
        {
            out.push(path);
        }
    }
}

#[test]
fn parse_all_retail_kg1_character_shadow_models() {
    let data_dir = Path::new(ROOT_ASSETS).join("data");
    if !data_dir.exists() {
        return;
    }

    let mut files = Vec::new();
    collect_files_with_ext(&data_dir, "kg1", &mut files);
    assert!(
        files.len() >= 100,
        "Expected >= 100 retail .kg1 files, found {}",
        files.len()
    );

    let mut with_parts = 0usize;
    let mut total_tris = 0usize;
    for path in &files {
        let bytes = fs::read(path).expect("read retail .kg1");
        let kg = parse_kg1(&bytes).unwrap_or_else(|e| panic!("failed to parse {path:?}: {e}"));
        if !kg.parts.is_empty() {
            with_parts += 1;
            total_tris += kg.total_triangle_count();
        }
    }
    assert!(with_parts >= 60);
    assert!(total_tris > 5_000);
}

#[test]
fn parse_all_retail_kg2_room_shadow_models() {
    let data_dir = Path::new(ROOT_ASSETS).join("data");
    if !data_dir.exists() {
        return;
    }

    let mut files = Vec::new();
    collect_files_with_ext(&data_dir, "kg2", &mut files);
    assert!(
        files.len() >= 300,
        "Expected >= 300 retail .kg2 files, found {}",
        files.len()
    );

    let mut total_parts = 0usize;
    let mut total_tris = 0usize;
    for path in &files {
        let bytes = fs::read(path).expect("read retail .kg2");
        let kg = parse_kg2(&bytes).unwrap_or_else(|e| panic!("failed to parse {path:?}: {e}"));
        total_parts += kg.parts.len();
        total_tris += kg.total_triangle_count();
    }
    assert!(total_parts > 1000);
    assert!(total_tris > 5000);
}

#[test]
fn parse_retail_lens_flare_and_spray_textures() {
    let effect_dir = Path::new(ROOT_ASSETS).join("data/pic/effect");
    if !effect_dir.exists() {
        return;
    }

    let flare_bytes = fs::read(effect_dir.join("lens_flare.tbn2")).expect("read lens_flare.tbn2");
    let flare_texs = parse_texture_container(&flare_bytes, 0).expect("parse lens_flare.tbn2");
    assert!(
        !flare_texs.is_empty(),
        "lens_flare.tbn2 must contain at least 1 texture"
    );
    assert_eq!(flare_texs[0].width, 128);
    assert_eq!(flare_texs[0].height, 128);

    let spray_bytes = fs::read(effect_dir.join("poison.tbn2")).expect("read poison.tbn2");
    let spray_texs = parse_texture_container(&spray_bytes, 0).expect("parse poison.tbn2");
    assert!(
        !spray_texs.is_empty(),
        "poison.tbn2 must contain at least 1 texture"
    );
}

#[test]
fn companion_shadow_kg1_path_matches_slus_chara_data_load_table() {
    use sh2_assets::formats::kg::companion_shadow_kg1_path;

    // `SLUS_202.28` `CharaDataLoadStage` (`0x00235fe0`): all non-reflection James LODs -> `hhh_jms.kg1`
    for mdl in [
        "data/chr/jms/hhh_jms.mdl",
        "data/chr/jms/hhl_jms.mdl",
        "data/chr/jms/hll_jms.mdl",
        "data/chr/jms/lll_jms.mdl",
        "data/chr/jms/lll_jms_hand.mdl",
        "data/chr/jms/lll_jms_kaku.mdl",
        "data/chr/jms/lll_jms_normal.mdl",
        "data/chr/jms/lll_jms_n.mdl",
        "data/chr/jms/hll_jms_notex.mdl",
        "sh2e/chr/jms/hll_jms.mdl",
    ] {
        assert_eq!(
            companion_shadow_kg1_path(mdl),
            Some("data/chr/jms/hhh_jms.kg1"),
            "James LOD {mdl} must resolve to data/chr/jms/hhh_jms.kg1"
        );
    }

    // `SLUS_202.28` `CharaDataLoadRoom` (`0x00236170`): companion Maria -> `hhh_mar.kg1`
    assert_eq!(
        companion_shadow_kg1_path("data/chr/mar/lll_mar.mdl"),
        Some("data/chr/mar/hhh_mar.kg1")
    );
    assert_eq!(
        companion_shadow_kg1_path("data/chr/mar/hhh_mar_notex.mdl"),
        Some("data/chr/mar/hhh_mar.kg1")
    );
    assert_eq!(
        companion_shadow_kg1_path("data/chr2/mar/lxx_mar.mdl"),
        Some("data/chr2/mar/hhh_mar.kg1")
    );

    // Eddie LODs -> `hhh_edi.kg1`
    assert_eq!(
        companion_shadow_kg1_path("data/chr/edi/lll_edi.mdl"),
        Some("data/chr/edi/hhh_edi.kg1")
    );
    assert_eq!(
        companion_shadow_kg1_path("data/chr/edi/hhh_edi_notex.mdl"),
        Some("data/chr/edi/hhh_edi.kg1")
    );

    // Mirror reflections (`CharaDataLoadRoom` `0x120`/`0x121`) & shadowless 0-byte assets -> `None`
    for none_mdl in [
        "data/chr/jms/rhhh_jms.mdl",
        "data/chr/jms/rhll_jms.mdl",
        "data/chr/jms/rlll_jms.mdl",
        "data/chr/mar/rlll_mar.mdl",
        "data/chr2/mar/rlxx_mar.mdl",
        "data/chr/edi/rhhh_edi.mdl",
        "data/chr/boat/boat.mdl",
        "data/chr/bos/bos.mdl",
        "data/chr/tyu/tyu.mdl",
        "data/chr/item/c1b.mdl",
    ] {
        assert_eq!(
            companion_shadow_kg1_path(none_mdl),
            None,
            "{none_mdl} must not map to a fallback .kg1"
        );
    }
}

#[test]
fn retail_zero_byte_kg1_audit_and_bone_index_compatibility() {
    use sh2_assets::formats::kg::companion_shadow_kg1_path;
    use sh2_assets::formats::mdls::parse_mdl;

    let root = Path::new(ROOT_ASSETS);
    let data_dir = root.join("data");
    if !data_dir.exists() {
        return;
    }

    let mut all_kg1 = Vec::new();
    collect_files_with_ext(&data_dir, "kg1", &mut all_kg1);

    let mut zero_byte_paths: Vec<String> = all_kg1
        .iter()
        .filter(|p| fs::metadata(p).map(|m| m.len()).unwrap_or(1) == 0)
        .map(|p| {
            p.strip_prefix(root)
                .unwrap()
                .to_string_lossy()
                .replace('\\', "/")
        })
        .collect();
    zero_byte_paths.sort();

    // Exact 19 zero-byte `.kg1` files in retail PC (`Silent Hill 2: Restless Dreams`).
    assert_eq!(
        zero_byte_paths.len(),
        19,
        "Expected 19 retail 0-byte .kg1 files, found {}: {zero_byte_paths:?}",
        zero_byte_paths.len()
    );

    let mut resolved_char_lods = 0usize;
    let mut shadowless_placeholders = 0usize;
    for kg_rel in &zero_byte_paths {
        let mdl_rel = kg_rel.replace(".kg1", ".mdl");
        if let Some(comp_kg_rel) = companion_shadow_kg1_path(&mdl_rel) {
            let kg_bytes = fs::read(root.join(comp_kg_rel)).expect("read companion .kg1");
            assert!(
                !kg_bytes.is_empty(),
                "companion {comp_kg_rel} for {kg_rel} must be non-empty"
            );
            let kg = parse_kg1(&kg_bytes).expect("parse companion .kg1");
            assert!(
                !kg.parts.is_empty(),
                "companion {comp_kg_rel} must have shadow parts"
            );
            // `lll_mar.mdl` (`0x105`, 36 bones) shares 73-bone `hhh_mar.kg1` (`0x106`, bone IDs
            // `0..=41`) per `CharaDataLoadRoom` (`0x00236170`) and remaps bone IDs via
            // `sh2shd_remap_p_maria_bone_id` (`0x0018c420`, verified `< 36` in `sh2-app`);
            // verify raw `hhh_mar.kg1` parts against `hhh_mar.mdl` (`73` bones) and all James
            // LODs directly against their own `.mdl`.
            let check_mdl_rel = if mdl_rel.ends_with("lll_mar.mdl") {
                "data/chr/mar/hhh_mar.mdl"
            } else {
                mdl_rel.as_str()
            };
            let mdl_bytes = fs::read(root.join(check_mdl_rel)).expect("read LOD .mdl");
            let mdl = parse_mdl(&mdl_bytes).expect("parse LOD .mdl");
            for part in &kg.parts {
                assert!(
                    (part.bone_or_object_id as usize) < mdl.bone_count,
                    "{comp_kg_rel} part bone {} out of range for {check_mdl_rel} (bone_count={})",
                    part.bone_or_object_id,
                    mdl.bone_count
                );
            }
            resolved_char_lods += 1;
        } else {
            let empty_kg = parse_kg1(&[]).expect("0-byte .kg1 parses cleanly");
            assert!(empty_kg.parts.is_empty());
            shadowless_placeholders += 1;
        }
    }

    assert_eq!(
        resolved_char_lods, 7,
        "7 zero-byte character LOD .kg1s (6 jms + lll_mar) must resolve to canonical .kg1"
    );
    assert_eq!(
        shadowless_placeholders, 12,
        "12 intentionally shadowless 0-byte .kg1s (boat, bos, tyu, 9 items)"
    );
}
