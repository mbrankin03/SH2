use super::super::DEFAULT_EXCLUDED_WALL_MAP_TIDS;
use super::*;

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
}

#[test]
fn load_exclude_map_tids_from_dir_parses_comments_and_short_circuits_loaders() {
    let tmp_dir =
        std::env::temp_dir().join(format!("sh2_225_exclude_tids_test_{}", std::process::id()));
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
    fs::write(map_dir.join("2493.dds"), b"DDS ").expect("write dummy map dds");
    fs::write(normal_dir.join("2493.dds"), b"DDS ").expect("write dummy normal dds");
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
    // Default wall map TIDs remain unioned with exclude_map_tids.txt.
    assert!(loader.is_4k_map_tid_excluded(6239));

    let _ = fs::remove_dir_all(&tmp_dir);
}

#[test]
fn default_excluded_wall_map_tids_skip_albedo_and_all_three_normal_loaders_on_retail_pack() {
    let resolver = crate::resolver::AssetPathResolver::resolve();
    if !resolver.data_dir.join("bg/hp/hp01.map").is_file() {
        return;
    }
    let loader = TextureLoader::new(&resolver.data_dir, resolver.sh2e_dir.as_deref());
    assert_eq!(
        DEFAULT_EXCLUDED_WALL_MAP_TIDS,
        &[6239, 3609, 2003, 1929, 5063, 5529, 5897, 5542, 4341]
    );
    for &tid in DEFAULT_EXCLUDED_WALL_MAP_TIDS {
        assert!(
            loader.is_4k_map_tid_excluded(tid),
            "TextureLoader::new must exclude wall map tid={tid}"
        );
        assert!(
            loader.load_4k_map_texture_dds(tid).is_none(),
            "load_4k_map_texture_dds({tid}) must return None"
        );
        assert!(
            loader.load_4k_map_texture_override(tid).is_none(),
            "load_4k_map_texture_override({tid}) must return None"
        );
        assert!(
            loader.load_4k_normal_dds_for_mode(tid, false).is_none(),
            "load_4k_normal_dds_for_mode({tid}, false) must return None"
        );
        assert!(
            loader.load_4k_normal_dds_for_mode(tid, true).is_none(),
            "load_4k_normal_dds_for_mode({tid}, true) must return None"
        );
        assert!(
            loader.load_4k_normal_map_override(tid).is_none(),
            "load_4k_normal_map_override({tid}) must return None"
        );
        assert!(
            loader.load_4k_neural_pbr_normal_map_override(tid).is_none(),
            "load_4k_neural_pbr_normal_map_override({tid}) must return None"
        );
    }

    // Verify hp01.map preserves crisp SH2:EE/retail tex 6239 while non-map textures still get 4K.
    let van_hp01 = loader
        .load_vanilla_map("bg/hp/hp01.map", "hp01")
        .expect("load vanilla hp01.map");
    let sh2e_hp01 = loader
        .load_sh2e_map("bg/hp/hp01.map", "hp01")
        .expect("load sh2e hp01.map");
    let hd4k_hp01 = loader
        .load_map_with_hd_overrides("bg/hp/hp01.map", "hp01")
        .expect("load 4k hp01.map");

    let van_6239 = van_hp01
        .textures
        .get(&6239)
        .expect("vanilla hp01.map must contain tid 6239");
    let sh2e_6239 = sh2e_hp01
        .textures
        .get(&6239)
        .expect("sh2e hp01.map must contain tid 6239");
    let hd4k_6239 = hd4k_hp01
        .textures
        .get(&6239)
        .expect("4k hp01.map must contain tid 6239");
    assert_eq!(
        (hd4k_6239.width, hd4k_6239.height, hd4k_6239.kind),
        (sh2e_6239.width, sh2e_6239.height, sh2e_6239.kind),
        "Excluded tid 6239 must retain exact sh2e/retail dimensions and format under Ai4kMaster"
    );
    assert_eq!(
        hd4k_6239.data, sh2e_6239.data,
        "Excluded tid 6239 bytes must match sh2e/retail exactly"
    );
    assert!(
        van_6239.width <= sh2e_6239.width,
        "Vanilla tid 6239 must remain untouched"
    );

    if loader.ai_4k_dir().is_some() {
        let non_map_tid = 6224u32;
        assert!(!loader.is_4k_map_tid_excluded(non_map_tid));
        let hd4k_6224 = hd4k_hp01
            .textures
            .get(&non_map_tid)
            .expect("hp01.map must contain non-map tid 6224");
        assert_eq!(
            (hd4k_6224.width, hd4k_6224.height),
            (2048, 2048),
            "Non-map hp01.map tid 6224 must still receive 4K override"
        );
    }
}

#[test]
fn all_nine_default_excluded_tids_exist_in_their_retail_maps() {
    let resolver = crate::resolver::AssetPathResolver::resolve();
    if !resolver.data_dir.join("bg/hp/hp01.map").is_file() {
        return;
    }
    let loader = TextureLoader::new(&resolver.data_dir, resolver.sh2e_dir.as_deref());
    let cases = [
        ("bg/hp/hp01.map", "hp01", 6239u32),
        ("bg/hp/hp150.map", "hp150", 3609u32),
        ("bg/ap/ap22.map", "ap22", 2003u32),
        ("bg/ap/ap108.map", "ap108", 1929u32),
        ("bg/ps/ps19.map", "ps19", 5063u32),
        ("bg/rr/rr29.map", "rr29", 5529u32),
        ("bg/ru/ru29.map", "ru29", 5897u32),
        ("bg/rr/rr33.map", "rr33", 5542u32),
        ("bg2/ma/ma41.map", "ma41", 4341u32),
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
        assert!(
            van.textures.contains_key(&tid),
            "vanilla {rel} missing tid={tid}"
        );
        let sh2e_tex = sh2e
            .textures
            .get(&tid)
            .unwrap_or_else(|| panic!("sh2e {rel} missing tid={tid}"));
        let hd4k_tex = hd4k
            .textures
            .get(&tid)
            .unwrap_or_else(|| panic!("4k {rel} missing tid={tid}"));
        assert_eq!(
            (hd4k_tex.width, hd4k_tex.height, hd4k_tex.kind),
            (sh2e_tex.width, sh2e_tex.height, sh2e_tex.kind),
            "{rel} tid={tid} must stay at sh2e/retail resolution under Ai4kMaster"
        );
        assert_eq!(hd4k_tex.data, sh2e_tex.data);
    }
}
