use super::*;

#[test]
fn with_excluded_4k_map_tids_tracks_denylisted_ids() {
    let loader = TextureLoader::with_4k_dir("/nonexistent/data", None::<&str>, None::<&str>)
        .with_excluded_4k_map_tids([2492, 2493]);
    assert!(loader.is_4k_map_tid_excluded(2492));
    assert!(loader.is_4k_map_tid_excluded(2493));
    assert!(!loader.is_4k_map_tid_excluded(2494));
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
    let _ = fs::create_dir_all(&map_dir);
    fs::write(map_dir.join("2493.dds"), b"DDS ").expect("write dummy dds");
    let loader = TextureLoader::with_4k_dir(&tmp_dir, None::<&str>, Some(&tmp_dir));
    assert!(loader.is_4k_map_tid_excluded(2493));
    assert!(loader.load_4k_map_texture_dds(2493).is_none());
    assert!(loader.load_4k_map_texture_override(2493).is_none());

    let _ = fs::remove_dir_all(&tmp_dir);
}
