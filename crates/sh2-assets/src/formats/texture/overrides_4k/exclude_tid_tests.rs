use super::super::{DEFAULT_EXCLUDED_CORRUPT_4K_MAP_TIDS, DEFAULT_EXCLUDED_WALL_MAP_TIDS};
use super::*;
use crate::formats::dxt::encode_dds_rgba;

#[test]
fn with_excluded_4k_map_tids_tracks_denylisted_ids() {
    let loader = TextureLoader::with_4k_dir("/nonexistent/data", None::<&str>, None::<&str>)
        .with_excluded_4k_map_tids([2492, 2493]);
    assert!(loader.is_4k_map_tid_excluded(2492));
    assert!(loader.is_4k_map_tid_excluded(2493));
    assert!(!loader.is_4k_map_tid_excluded(2494));
    for &tid in DEFAULT_EXCLUDED_WALL_MAP_TIDS {
        assert!(
            loader.is_4k_map_tid_excluded(tid),
            "with_4k_dir must pre-seed DEFAULT_EXCLUDED_WALL_MAP_TIDS tid={tid}"
        );
    }
    for &tid in DEFAULT_EXCLUDED_CORRUPT_4K_MAP_TIDS {
        assert!(
            loader.is_4k_map_tid_excluded(tid),
            "with_4k_dir must pre-seed DEFAULT_EXCLUDED_CORRUPT_4K_MAP_TIDS tid={tid}"
        );
    }
    for tid in [3609, 5063, 5529, 5897, 5542, 4341, 6224] {
        assert!(
            !loader.is_4k_map_tid_excluded(tid),
            "Non-smudgy / Lanczos4 tid={tid} must NOT be excluded by default"
        );
    }
}

#[test]
fn default_excluded_corrupt_4k_map_tid_5787_preserves_rr91_window_glass() {
    let resolver = crate::resolver::AssetPathResolver::resolve();
    if !resolver.data_dir.join("bg/rr/rr91.map").is_file() {
        return;
    }
    let loader = TextureLoader::new(&resolver.data_dir, resolver.sh2e_dir.as_deref());
    assert_eq!(DEFAULT_EXCLUDED_CORRUPT_4K_MAP_TIDS, &[5787]);
    assert!(loader.is_4k_map_tid_excluded(5787));
    assert!(loader.load_4k_map_texture_dds(5787).is_none());
    assert!(loader.load_4k_map_texture_override(5787).is_none());
    assert!(loader.load_4k_normal_dds_for_mode(5787, false).is_none());
    assert!(loader.load_4k_normal_dds_for_mode(5787, true).is_none());
    assert!(loader.load_4k_normal_map_override(5787).is_none());
    assert!(loader
        .load_4k_neural_pbr_normal_map_override(5787)
        .is_none());

    // Positive control when the 4K pack is present: neighboring `rr91` texture `5786` remains enabled.
    if loader.ai_4k_dir().is_some() {
        assert!(
            loader.load_4k_map_texture_dds(5786).is_some(),
            "rr91 tid=5786 must remain enabled so tid=5787 exclusion is verified selectively"
        );
    }

    let sh2e = loader
        .load_sh2e_map("bg/rr/rr91.map", "rr91")
        .expect("load sh2e rr91.map");
    let hd4k = loader
        .load_map_with_hd_overrides("bg/rr/rr91.map", "rr91")
        .expect("load 4k rr91.map");
    let sh2e_5787 = sh2e.textures.get(&5787).expect("sh2e 5787");
    let hd4k_5787 = hd4k.textures.get(&5787).expect("4k 5787");
    assert_eq!(
        (hd4k_5787.width, hd4k_5787.height, hd4k_5787.kind),
        (sh2e_5787.width, sh2e_5787.height, sh2e_5787.kind),
        "rr91 tid=5787 must skip corrupt 4K DDS and keep sh2e/retail 512x512 DXT3"
    );
    assert_eq!(hd4k_5787.data, sh2e_5787.data);
    if loader.ai_4k_dir().is_some() {
        let hd4k_5786 = hd4k.textures.get(&5786).expect("4k 5786");
        assert_eq!((hd4k_5786.width, hd4k_5786.height), (2048, 2048));
    }
}

#[test]
fn load_exclude_map_tids_from_dir_parses_comments_and_isolates_chr_normals() {
    let tmp_dir =
        std::env::temp_dir().join(format!("sh2_455_exclude_tids_test_{}", std::process::id()));
    let _ = fs::remove_dir_all(&tmp_dir);
    let _ = fs::create_dir_all(&tmp_dir);
    let file_path = tmp_dir.join("exclude_map_tids.txt");
    fs::write(
        &file_path,
        "# Full line comment\n\n  2492  # ca28 newspaper\n2493\nnot_a_number\n-5\n",
    )
    .expect("write exclude_map_tids.txt");

    let parsed = load_exclude_map_tids_from_dir(Some(&tmp_dir));
    assert!(parsed.contains(&2492));
    assert!(parsed.contains(&2493));
    assert_eq!(parsed.len(), 2);

    let map_dir = tmp_dir.join("map");
    let normal_dir = tmp_dir.join("normal");
    let _ = fs::create_dir_all(&map_dir);
    let _ = fs::create_dir_all(&normal_dir);
    let valid_dds = encode_dds_rgba(&[128u8; 4 * 4 * 4], 4, 4);
    fs::write(map_dir.join("2493.dds"), &valid_dds).expect("write dummy map dds");
    fs::write(normal_dir.join("2493.dds"), &valid_dds).expect("write dummy normal dds");
    let loader = TextureLoader::with_4k_dir(&tmp_dir, None::<&str>, Some(&tmp_dir));
    assert!(loader.is_4k_map_tid_excluded(2493));
    assert!(loader.load_4k_map_texture_dds(2493).is_none());
    assert!(loader.load_4k_map_texture_override(2493).is_none());
    assert!(loader.load_4k_normal_dds_for_mode(2493, false).is_none());
    assert!(loader.load_4k_normal_dds_for_mode(2493, true).is_none());
    assert!(loader.load_4k_normal_map_override(2493).is_none());
    assert!(loader
        .load_4k_neural_pbr_normal_map_override(2493)
        .is_none());
    // Character normal loaders bypass exclude_map_tids so map exclusions never suppress chr normals.
    assert!(loader
        .load_4k_chr_normal_dds_for_mode(2493, false)
        .is_some());
    assert!(loader.load_4k_chr_normal_dds_for_mode(2493, true).is_some());
    assert!(loader
        .load_4k_chr_normal_map_for_mode(2493, false)
        .is_some());
    assert!(loader.load_4k_chr_normal_map_for_mode(2493, true).is_some());
    // Default wall map TIDs remain unioned with exclude_map_tids.txt.
    assert!(loader.is_4k_map_tid_excluded(6239));

    let _ = fs::remove_dir_all(&tmp_dir);
}

#[test]
fn default_excluded_wall_map_tids_skip_albedo_and_normal_loaders_while_keeping_lanczos_and_3609() {
    let resolver = crate::resolver::AssetPathResolver::resolve();
    if !resolver.data_dir.join("bg/hp/hp01.map").is_file() {
        return;
    }
    let loader = TextureLoader::new(&resolver.data_dir, resolver.sh2e_dir.as_deref());
    assert_eq!(DEFAULT_EXCLUDED_WALL_MAP_TIDS, &[6239, 2003, 1929]);
    for &tid in DEFAULT_EXCLUDED_WALL_MAP_TIDS {
        assert!(loader.is_4k_map_tid_excluded(tid));
        assert!(loader.load_4k_map_texture_dds(tid).is_none());
        assert!(loader.load_4k_map_texture_override(tid).is_none());
        assert!(loader.load_4k_normal_dds_for_mode(tid, false).is_none());
        assert!(loader.load_4k_normal_dds_for_mode(tid, true).is_none());
        assert!(loader.load_4k_normal_map_override(tid).is_none());
        assert!(loader.load_4k_neural_pbr_normal_map_override(tid).is_none());
    }

    // `3609` (plastic sheeting/grime atlas, not a floorplan) and the 5 already-remastered
    // `lanczos4_bounded_cas` maps from `SH2-203` must stay enabled under `Ai4kMaster`.
    for tid in [3609u32, 5063, 5529, 5897, 5542, 4341, 6224] {
        assert!(
            !loader.is_4k_map_tid_excluded(tid),
            "tid={tid} must NOT be excluded by default"
        );
        if loader.ai_4k_dir().is_some() {
            assert!(
                loader.load_4k_map_texture_dds(tid).is_some(),
                "tid={tid} must retain its 4K map override DDS"
            );
        }
    }

    let cases = [
        ("bg/hp/hp01.map", "hp01", 6239u32),
        ("bg/ap/ap22.map", "ap22", 2003u32),
        ("bg/ap/ap108.map", "ap108", 1929u32),
    ];
    for (rel, name, tid) in cases {
        let van = loader
            .load_vanilla_map(rel, name)
            .unwrap_or_else(|e| panic!("load vanilla {rel}: {e}"));
        let sh2e = loader
            .load_sh2e_map(rel, name)
            .unwrap_or_else(|e| panic!("load sh2e {rel}: {e}"));
        let hd4k = loader
            .load_map_with_hd_overrides(rel, name)
            .unwrap_or_else(|e| panic!("load 4k {rel}: {e}"));
        assert!(van.textures.contains_key(&tid));
        let sh2e_tex = sh2e.textures.get(&tid).expect("sh2e tex");
        let hd4k_tex = hd4k.textures.get(&tid).expect("4k tex");
        assert_eq!(
            (hd4k_tex.width, hd4k_tex.height, hd4k_tex.kind),
            (sh2e_tex.width, sh2e_tex.height, sh2e_tex.kind),
            "{rel} tid={tid} must retain exact sh2e/retail dimensions and format"
        );
        assert_eq!(hd4k_tex.data, sh2e_tex.data);
    }

    if loader.ai_4k_dir().is_some() {
        let hd4k_hp01 = loader
            .load_map_with_hd_overrides("bg/hp/hp01.map", "hp01")
            .expect("load 4k hp01.map");
        let hd4k_6224 = hd4k_hp01.textures.get(&6224).expect("hp01 tid 6224");
        assert_eq!((hd4k_6224.width, hd4k_6224.height), (2048, 2048));
    }
}
