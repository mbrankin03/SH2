use super::*;
use crate::formats::cam::CamSourceKind;

#[test]
fn test_sh2_50_resolve_and_load_cam_with_sh2ee_override_priority() {
    let resolver = AssetPathResolver::resolve();
    if !resolver.data_dir.exists() {
        return;
    }

    // 1. Rooms that have SH2:EE override .cam files in `sh2e/bg/` and `sh2e/bg2/`
    let sh2ee_override_rooms = [
        ("er01", "bg/er/er01.cam"),
        ("ob01", "bg/ob/ob01.cam"),
        ("ap01", "bg/ap/ap01.cam"),
        ("ap108", "bg/ap/ap108.cam"),
        ("cc11", "bg/cc/cc11.cam"),
        ("hp121", "bg/hp/hp121.cam"),
        ("ps66", "bg/ps/ps66.cam"),
        ("rr25", "bg/rr/rr25.cam"),
        ("ma61", "bg2/ma/ma61.cam"),
        ("ma69", "bg2/ma/ma69.cam"),
    ];

    for (room_id, expected_rel) in sh2ee_override_rooms {
        // With `prefer_sh2ee = true`, must resolve to `sh2e/` (`Sh2eeOverride`)
        let asset = resolver
            .load_cam_for_room(room_id, true)
            .expect("Should parse .cam without error")
            .unwrap_or_else(|| panic!("Expected .cam asset for {room_id}"));
        assert_eq!(asset.room_id, room_id);
        assert_eq!(asset.relative_path, expected_rel);
        assert_eq!(
            asset.source,
            CamSourceKind::Sh2eeOverride,
            "Expected {room_id} to resolve from sh2e/"
        );
        assert!(!asset.cam_file.records.is_empty());

        // With `prefer_sh2ee = false`, must resolve to `data/` (`VanillaRetail`)
        let vanilla_asset = resolver
            .load_cam_for_room(room_id, false)
            .expect("Should parse vanilla .cam without error")
            .unwrap_or_else(|| panic!("Expected vanilla .cam asset for {room_id}"));
        assert_eq!(vanilla_asset.source, CamSourceKind::VanillaRetail);
        assert!(!vanilla_asset.cam_file.records.is_empty());
    }

    // 2. Rooms that only exist in vanilla `data/bg/` or `data/bg2/` must gracefully fall back
    let vanilla_only_rooms = [
        ("rr21", "bg/rr/rr21.cam"),
        ("th09", "bg/th/th09.cam"),
        ("ma01", "bg2/ma/ma01.cam"),
        ("bw01", "bg/bw/bw01.cam"),
    ];

    for (room_id, expected_rel) in vanilla_only_rooms {
        let asset = resolver
            .load_cam_for_room(room_id, true)
            .expect("Should parse fallback .cam")
            .unwrap_or_else(|| panic!("Expected fallback .cam for {room_id}"));
        assert_eq!(asset.room_id, room_id);
        assert_eq!(asset.relative_path, expected_rel);
        assert_eq!(asset.source, CamSourceKind::VanillaRetail);
        assert!(!asset.cam_file.records.is_empty());
    }
}

#[test]
fn test_sh2_256_sh2ee_detection_and_credits_bik_fallback() {
    let unique = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let base = std::env::temp_dir().join(format!("sh2_256_resolver_{unique}"));
    let data_movie = base.join("data/movie");
    std::fs::create_dir_all(&data_movie).unwrap();
    std::fs::write(data_movie.join("credits.bik"), b"VANILLA_CREDITS").unwrap();

    // 1. Without sh2e/ installed: detection reports absent, credits.bik falls back to data/.
    let vanilla_only = AssetPathResolver {
        game_root: base.clone(),
        data_dir: base.join("data"),
        sh2e_dir: None,
    };
    let status = vanilla_only.detect_sh2ee_install();
    assert!(!status.is_installed());
    assert!(!status.has_credits_bik);
    assert!(!status.has_footmark_hd);
    assert!(!status.has_d3d8_ini());

    let (path, src) = vanilla_only
        .resolve_credits_bik(true)
        .expect("should fall back to data/movie/credits.bik");
    assert_eq!(src, MovieResolutionSource::VanillaRetail);
    assert!(path.ends_with("data/movie/credits.bik"));

    // 2. With sh2e/ installed: opt-in resolves sh2e/movie/credits.bik; Vanilla strictly isolates.
    let sh2e_movie = base.join("sh2e/movie");
    std::fs::create_dir_all(&sh2e_movie).unwrap();
    std::fs::write(sh2e_movie.join("credits.bik"), b"SH2EE_CREDITS").unwrap();
    std::fs::write(
        base.join("d3d8.ini"),
        "[Effects]\nEnableSoftShadows = 1\nSpecularFix = 1\nWaterEnhancedRender = 1\n",
    )
    .unwrap();

    let with_sh2e = AssetPathResolver {
        game_root: base.clone(),
        data_dir: base.join("data"),
        sh2e_dir: Some(base.join("sh2e")),
    };
    let status = with_sh2e.detect_sh2ee_install();
    assert!(status.is_installed());
    assert!(status.has_credits_bik);
    assert!(status.has_movie_pack);
    assert!(!status.has_footmark_hd);
    assert!(status.has_d3d8_ini());

    let sh2e_effect = base.join("sh2e/effect");
    std::fs::create_dir_all(&sh2e_effect).unwrap();
    std::fs::write(sh2e_effect.join("footmark.tbn2"), b"SH2EE_FOOTMARK").unwrap();
    assert!(with_sh2e.detect_sh2ee_install().has_footmark_hd);

    let (sh2ee_path, sh2ee_src) = with_sh2e
        .resolve_credits_bik(true)
        .expect("should resolve sh2e/movie/credits.bik when enabled");
    assert_eq!(sh2ee_src, MovieResolutionSource::Sh2eeOverride);
    assert!(sh2ee_path.ends_with("sh2e/movie/credits.bik"));

    let (van_path, van_src) = with_sh2e
        .resolve_credits_bik(false)
        .expect("should resolve vanilla data/movie/credits.bik when disabled");
    assert_eq!(van_src, MovieResolutionSource::VanillaRetail);
    assert!(van_path.ends_with("data/movie/credits.bik"));

    // 3. Strict Vanilla isolation: even if a movie only exists in sh2e/, prefer_sh2ee=false returns None.
    std::fs::write(sh2e_movie.join("only_in_sh2e.bik"), b"ONLY_SH2E").unwrap();
    assert!(with_sh2e
        .resolve_movie_file_with_preference("only_in_sh2e.bik", false)
        .is_none());
    assert_eq!(
        with_sh2e
            .resolve_movie_file_with_preference("only_in_sh2e.bik", true)
            .map(|(_, s)| s),
        Some(MovieResolutionSource::Sh2eeOverride)
    );

    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn test_sh2_256_parse_d3d8_ini_prefs() {
    let sample = r#"
; SH2:EE config
[Fullscreen Media]
FullscreenImages = 2 ; Fill 16:9

[Shaders]
EnableSMAA = 1

[Images]
EnableTexAddrHack = 1

[Effects]
EnableSoftShadows = 1
SpecularFix = 0
WaterEnhancedRender = 1
PS2StyleNoiseFilter = 1
EnableSFXAddrHack = 1
CatacombsMeatRoomFix = 1
"#;
    let prefs = Sh2eeD3d8IniPrefs::parse_str(sample);
    assert_eq!(prefs.fullscreen_images, Some(2));
    assert_eq!(prefs.enable_smaa, Some(true));
    assert_eq!(prefs.enable_tex_addr_hack, Some(true));
    assert_eq!(prefs.enable_soft_shadows, Some(true));
    assert_eq!(prefs.specular_fix, Some(false));
    assert_eq!(prefs.water_enhanced_render, Some(true));
    assert_eq!(prefs.ps2_style_noise_filter, Some(true));
    assert_eq!(prefs.enable_sfx_addr_hack, Some(true));
    assert_eq!(prefs.enable_world_fixes, Some(true));
}

#[test]
fn test_sh2_256_retail_credits_bik_resolution() {
    let resolver = AssetPathResolver::resolve();
    if !resolver.data_dir.join("movie/credits.bik").is_file() {
        return;
    }
    let (_, van_src) = resolver
        .resolve_credits_bik(false)
        .expect("retail data/movie/credits.bik");
    assert_eq!(van_src, MovieResolutionSource::VanillaRetail);

    if resolver
        .sh2e_dir
        .as_deref()
        .is_some_and(|d| d.join("movie/credits.bik").is_file())
    {
        let (_, ee_src) = resolver
            .resolve_credits_bik(true)
            .expect("sh2e/movie/credits.bik");
        assert_eq!(ee_src, MovieResolutionSource::Sh2eeOverride);
    }
}
