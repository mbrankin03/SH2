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

#[test]
fn test_sh2_302_universal_sh2e_overlay_dropin_fallback_and_vanilla_isolation() {
    use crate::vfs::ModVfs;

    let unique = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let base = std::env::temp_dir().join(format!("sh2_302_overlay_{unique}"));
    let data = base.join("data");
    let sh2e = base.join("sh2e");

    // Populate retail data/ assets.
    std::fs::create_dir_all(data.join("bg/er")).unwrap();
    std::fs::create_dir_all(data.join("pic/etc")).unwrap();
    std::fs::create_dir_all(data.join("chr/jms")).unwrap();
    std::fs::create_dir_all(data.join("sound/adx")).unwrap();
    std::fs::create_dir_all(data.join("etc/message")).unwrap();

    // Valid minimal 1-record `.cam` file (`128` bytes per `VC_ROAD_DATA` record).
    let valid_cam = vec![0u8; 128];
    std::fs::write(data.join("bg/er/er01.cam"), &valid_cam).unwrap();
    std::fs::write(data.join("bg/er/er01.map"), b"RETAIL_MAP").unwrap();
    std::fs::write(data.join("pic/etc/start00.tex"), b"RETAIL_TEX").unwrap();
    std::fs::write(data.join("chr/jms/hhh_jms.mdl"), b"RETAIL_MDL").unwrap();
    std::fs::write(data.join("sound/adx/bgm01.adx"), b"RETAIL_ADX").unwrap();
    std::fs::write(data.join("etc/message/stage_msg_e.mes"), b"RETAIL_MES").unwrap();

    // Drop in future SH2:EE overrides (including format upgrades + corrupt `.cam` + new `.glb`).
    std::fs::create_dir_all(sh2e.join("bg/er")).unwrap();
    std::fs::create_dir_all(sh2e.join("pic/etc")).unwrap();
    std::fs::create_dir_all(sh2e.join("model")).unwrap();
    std::fs::create_dir_all(sh2e.join("sound/adx")).unwrap();
    std::fs::create_dir_all(sh2e.join("etc/message")).unwrap();

    // Corrupt future `.cam` (7 bytes, invalid) in sh2e/ — must warn and fall back to retail data/!
    std::fs::write(sh2e.join("bg/er/er01.cam"), b"CORRUPT").unwrap();
    std::fs::write(sh2e.join("bg/er/er01.map"), b"SH2EE_FUTURE_MAP").unwrap();
    // Drop-in `.png` format upgrade for `.tex`, `.glb` for `.mdl`, `.ogg` for `.adx`.
    std::fs::write(sh2e.join("pic/etc/start00.png"), b"SH2EE_PNG_UPGRADE").unwrap();
    std::fs::write(sh2e.join("model/hhh_jms.glb"), b"SH2EE_GLB_UPGRADE").unwrap();
    std::fs::write(sh2e.join("model/future_prop.glb"), b"SH2EE_FUTURE_GLB").unwrap();
    std::fs::write(sh2e.join("sound/adx/bgm01.ogg"), b"SH2EE_OGG_UPGRADE").unwrap();
    std::fs::write(sh2e.join("etc/message/stage_msg_e.mes"), b"SH2EE_MES").unwrap();

    let resolver = AssetPathResolver {
        game_root: base.clone(),
        data_dir: data.clone(),
        sh2e_dir: Some(sh2e.clone()),
    };

    // 1. Dynamic pack detection scans subdirectories automatically.
    let status = resolver.detect_sh2ee_install();
    assert!(status.is_installed());
    assert!(status.has_model_pack);
    assert!(status.detected_subdirs.contains(&"bg".to_string()));
    assert!(status.detected_subdirs.contains(&"model".to_string()));
    assert!(status.pack_summary().contains("sh2e/"));

    // 2. Dynamic `.glb` model discovery picks up future drop-in models with zero allowlists.
    let models = resolver.discover_sh2e_models();
    assert_eq!(models.len(), 2);
    assert!(resolver
        .resolve_sh2e_model_for_stem("future_prop")
        .is_some());
    assert!(resolver.resolve_sh2e_model_for_stem("HHH_JMS").is_some());

    // 3. Universal overlay resolves drop-in upgrades when enabled, and strictly isolates data/ in Vanilla mode.
    let (tex_ee, from_ee) = resolver
        .resolve_asset_with_upgrades("pic/etc/start00.tex", true)
        .expect("sh2e png upgrade");
    assert!(from_ee);
    assert!(tex_ee.ends_with("sh2e/pic/etc/start00.png"));

    let (tex_van, from_van) = resolver
        .resolve_asset_with_upgrades("pic/etc/start00.tex", false)
        .expect("vanilla tex");
    assert!(!from_van);
    assert!(tex_van.ends_with("data/pic/etc/start00.tex"));

    let (mdl_ee, from_ee) = resolver
        .resolve_asset_with_upgrades("chr/jms/hhh_jms.mdl", true)
        .expect("sh2e glb upgrade");
    assert!(from_ee);
    assert!(mdl_ee.ends_with("sh2e/model/hhh_jms.glb"));

    // 4. Corrupt sh2e/ `.cam` falls back cleanly to retail data/ without error.
    let cam = resolver
        .load_single_cam_file("er01", true)
        .expect("corrupt sh2e .cam must fall back cleanly to retail data/")
        .expect("retail er01.cam");
    assert_eq!(cam.source, CamSourceKind::VanillaRetail);
    assert!(cam.resolved_path.ends_with("data/bg/er/er01.cam"));

    // 5. ModVfs respects sh2ee_enabled toggle and supports format upgrades.
    let vfs_ee = ModVfs::from_packages(&[], Some(sh2e.clone()), data.clone());
    assert!(vfs_ee.is_sh2ee_enabled());
    let (p_ogg, bytes_ogg) = vfs_ee
        .read_bytes_with_format_upgrades("sound/adx/bgm01.adx")
        .expect("vfs ogg upgrade");
    assert!(p_ogg.ends_with("sh2e/sound/adx/bgm01.ogg"));
    assert_eq!(bytes_ogg, b"SH2EE_OGG_UPGRADE");

    let vfs_van = vfs_ee.with_sh2ee_enabled(false);
    assert!(!vfs_van.is_sh2ee_enabled());
    let (p_adx, bytes_adx) = vfs_van
        .read_bytes_with_format_upgrades("sound/adx/bgm01.adx")
        .expect("vfs vanilla adx");
    assert!(p_adx.ends_with("data/sound/adx/bgm01.adx"));
    assert_eq!(bytes_adx, b"RETAIL_ADX");

    // 6. Forward-compatible d3d8.ini parser handles unknown future keys gracefully.
    let prefs = Sh2eeD3d8IniPrefs::parse_str(
        "[FutureSection2027]\nFutureAwesomeFeature = 1\nFullscreenVideos = 0\n\
         DelayedFadeIn = 0\nCutsceneUnequip = 1\nRainParticles = 1\n\
         PlayUnusedAudio = 1\nChainsawSoundFix = 1\nDisableRedCross = 1\n\
         SwapLightHeavyAttack = 1\nDisableCutsceneBorders = 2\n",
    );
    assert_eq!(prefs.unknown_keys, vec!["FutureAwesomeFeature".to_string()]);
    assert_eq!(prefs.fullscreen_videos, Some(0));
    assert_eq!(prefs.delayed_fade_in, Some(false));
    assert_eq!(prefs.cutscene_unequip, Some(true));
    assert_eq!(prefs.rain_particles, Some(true));
    assert_eq!(prefs.play_unused_audio, Some(true));
    assert_eq!(prefs.chainsaw_sound_fix, Some(true));
    assert_eq!(prefs.disable_red_cross, Some(true));
    assert_eq!(prefs.swap_light_heavy_attack, Some(true));
    assert_eq!(prefs.disable_cutscene_borders, Some(2));

    // 7. Corrupt sh2e/ global outdoor `<area>GB.cam` falls back cleanly to retail data/ in load_cam_for_room.
    std::fs::create_dir_all(data.join("bg/ca")).unwrap();
    std::fs::create_dir_all(sh2e.join("bg/ca")).unwrap();
    std::fs::write(data.join("bg/ca/ca11.cam"), &valid_cam).unwrap();
    std::fs::write(data.join("bg/ca/caGB.cam"), &valid_cam).unwrap();
    std::fs::write(sh2e.join("bg/ca/caGB.cam"), b"BAD_GB").unwrap();
    let ca_cam = resolver
        .load_cam_for_room("ca11", true)
        .expect("load ca11 with corrupt sh2e caGB.cam fallback")
        .expect("ca11 cam");
    assert_eq!(
        ca_cam.cam_file.records.len(),
        2,
        "corrupt sh2e caGB.cam must fall back to retail data/bg/ca/caGB.cam"
    );

    // 8. Mod priority outranks format-upgrade extension across mods (higher-priority .tex beats lower-priority .png).
    let mod_hi = base.join("mods/high_prio");
    let mod_lo = base.join("mods/low_prio");
    std::fs::create_dir_all(mod_hi.join("pic/etc")).unwrap();
    std::fs::create_dir_all(mod_lo.join("pic/etc")).unwrap();
    std::fs::write(mod_hi.join("pic/etc/start00.tex"), b"HI_PRIO_TEX").unwrap();
    std::fs::write(mod_lo.join("pic/etc/start00.png"), b"LO_PRIO_PNG").unwrap();
    let mods = vec![
        crate::vfs::ModPackage {
            id: "low_prio".into(),
            metadata: Default::default(),
            source: crate::vfs::ModSource::Directory(mod_lo.clone()),
            enabled: true,
            priority: 10,
            overrides: vec![],
        },
        crate::vfs::ModPackage {
            id: "high_prio".into(),
            metadata: Default::default(),
            source: crate::vfs::ModSource::Directory(mod_hi.clone()),
            enabled: true,
            priority: 100,
            overrides: vec![],
        },
    ];
    let vfs_mods = ModVfs::from_packages(&mods, Some(sh2e.clone()), data.clone());
    let (resolved_p, resolved_bytes) = vfs_mods
        .read_bytes_with_format_upgrades("pic/etc/start00.tex")
        .expect("higher-priority mod tex");
    assert_eq!(resolved_bytes, b"HI_PRIO_TEX");
    assert!(resolved_p.ends_with("high_prio/pic/etc/start00.tex"));

    // Within the same higher-priority mod, its own `.png` upgrade beats its own `.tex`.
    std::fs::write(mod_hi.join("pic/etc/start00.png"), b"HI_PRIO_PNG").unwrap();
    let (_, upgraded_bytes) = vfs_mods
        .read_bytes_with_format_upgrades("pic/etc/start00.tex")
        .expect("same-mod png upgrade");
    assert_eq!(upgraded_bytes, b"HI_PRIO_PNG");

    let _ = std::fs::remove_dir_all(&base);
}
