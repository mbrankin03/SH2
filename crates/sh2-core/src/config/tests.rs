use super::*;

#[test]
fn test_config_defaults_and_cycling() {
    let mut cfg = AppConfig::default();
    assert_eq!(cfg.video.resolution, InternalResolution::Native);
    assert_eq!(cfg.video.resolution.next(), InternalResolution::Res720p);
    assert_eq!(
        InternalResolution::Res720p.dimensions(1920, 1080),
        (1280, 720)
    );
    assert_eq!(
        InternalResolution::Res720p.next(),
        InternalResolution::Res1080p
    );
    assert_eq!(cfg.video.resolution.prev(), InternalResolution::Res4k);

    assert_eq!(cfg.video.display_mode.next(), WindowDisplayMode::Windowed);
    assert_eq!(cfg.video.fog_quality, FogQuality::ClassicPs2);
    assert_eq!(cfg.video.fog_quality.toggle(), FogQuality::ModernVolumetric);
    assert_eq!(cfg.video.texture_quality, WorldTextureQuality::Sh2eeHd);
    assert_eq!(
        cfg.video.texture_quality.next(),
        WorldTextureQuality::OriginalPs2
    );
    assert_eq!(
        cfg.video.texture_quality.prev(),
        WorldTextureQuality::Ai4kMaster
    );
    assert_eq!(
        WorldTextureQuality::Ai4kMaster.prev(),
        WorldTextureQuality::Ai4kNeuralPbr
    );
    assert_eq!(
        WorldTextureQuality::Ai4kNeuralPbr.next(),
        WorldTextureQuality::Ai4kMaster
    );
    assert_eq!(
        WorldTextureQuality::OriginalPs2.next(),
        WorldTextureQuality::Ai4kNeuralPbr
    );
    assert!(WorldTextureQuality::Ai4kNeuralPbr.uses_4k_albedo());
    assert!(WorldTextureQuality::Ai4kNeuralPbr.uses_pbr_normals());
    assert!(WorldTextureQuality::Ai4kNeuralPbr.prefers_neural_pbr());
    assert!(WorldTextureQuality::Ai4kMaster.uses_4k_albedo());
    assert!(WorldTextureQuality::Ai4kMaster.uses_pbr_normals());
    assert!(!WorldTextureQuality::Ai4kMaster.prefers_neural_pbr());
    assert!(!WorldTextureQuality::Sh2eeHd.uses_pbr_normals());
    assert!(!WorldTextureQuality::OriginalPs2.uses_pbr_normals());
    assert!(!cfg.video.aces_tonemapping);
    assert!(!cfg.video.volumetric_light);
    assert_eq!(cfg.video.cutaway_quality, CutawayQuality::Sh2eeHd);
    assert_eq!(
        cfg.video.shadow_quality,
        ShadowQualityMode::EnhancedEditionSoft
    );
    assert_eq!(cfg.video.lighting_profile, LightingProfile::EnhancedEdition);
    assert_eq!(
        cfg.video.outdoor_streaming_mode,
        OutdoorStreamingMode::ClassicPs2LoadBg2x2
    );
    assert_eq!(cfg.video.fmv_source, FmvCutsceneSource::Enhanced1080p60);
    assert!(!cfg.video.fmv_film_grain_enabled);
    assert_eq!(cfg.video.fmv_sharpen_level, FmvSharpenLevel::Off);
    assert_eq!(FmvSharpenLevel::Off.strength(), 0.0);
    assert_eq!(FmvSharpenLevel::Soft.strength(), 0.35);
    assert_eq!(FmvSharpenLevel::Medium.strength(), 0.7);
    assert_eq!(FmvSharpenLevel::Strong.strength(), 1.0);
    assert!(!cfg.video.enable_water_reflections);
    assert!(!cfg.video.enable_oar_ripples);
    assert!(!cfg.video.enable_spark_flash_lights);
    assert!(!cfg.video.contact_gtao);
    assert!(!cfg.video.low_latency_mode);

    // Legacy config JSON containing removed `enable_fire_heat_haze` and omitting `SH2-492` FMV
    // post-filter & `SH2-329` `low_latency_mode` fields must deserialize cleanly to strict 1:1 Off/false defaults.
    let mut legacy_json = serde_json::to_value(&cfg).expect("serialize config");
    legacy_json["video"]["enable_fire_heat_haze"] = serde_json::json!(true);
    let legacy_video = legacy_json["video"]
        .as_object_mut()
        .expect("video JSON object");
    legacy_video.remove("fmv_film_grain_enabled");
    legacy_video.remove("fmv_sharpen_level");
    legacy_video.remove("low_latency_mode");
    let parsed_legacy: AppConfig =
        serde_json::from_value(legacy_json).expect("deserialize legacy config");
    assert_eq!(
        parsed_legacy.video.enable_oar_ripples,
        cfg.video.enable_oar_ripples
    );
    assert!(!parsed_legacy.video.fmv_film_grain_enabled);
    assert_eq!(parsed_legacy.video.fmv_sharpen_level, FmvSharpenLevel::Off);
    assert!(!parsed_legacy.video.low_latency_mode);
    assert_eq!(
        parsed_legacy.video.ui_aspect_layout_mode,
        UiAspectLayoutMode::Authentic4x3Pillarbox
    );

    // Verify SH2-102 Contact GTAO, SH2-86 SMAA/Grain, SH2-329 Low-Latency Pacing, & SH2-76 LoadingScreenStyle preset gating.
    let mut preset_cfg = AppConfig::default();
    preset_cfg.apply_enhanced_preset(EnhancedPreset::Ps2Authentic);
    assert!(!preset_cfg.video.contact_gtao);
    assert!(!preset_cfg.video.low_latency_mode);
    assert!(!preset_cfg.video.fmv_film_grain_enabled);
    assert_eq!(preset_cfg.video.fmv_sharpen_level, FmvSharpenLevel::Off);
    assert_eq!(preset_cfg.video.anti_aliasing, AntiAliasingMode::Off);
    assert_eq!(
        preset_cfg.video.film_grain_style,
        FilmGrainStyle::Ps2Classic448p
    );
    assert_eq!(
        preset_cfg.game.loading_screen_style,
        LoadingScreenStyle::RetailFootstepsOriginal
    );
    assert_eq!(
        preset_cfg.detect_enhanced_preset(),
        EnhancedPreset::Ps2Authentic
    );

    preset_cfg.apply_enhanced_preset(EnhancedPreset::Sh2ee);
    assert!(!preset_cfg.video.contact_gtao);
    assert!(!preset_cfg.video.low_latency_mode);
    assert!(!preset_cfg.video.fmv_film_grain_enabled);
    assert_eq!(preset_cfg.video.fmv_sharpen_level, FmvSharpenLevel::Off);
    assert_eq!(preset_cfg.video.anti_aliasing, AntiAliasingMode::Off);
    assert_eq!(
        preset_cfg.video.film_grain_style,
        FilmGrainStyle::Sh2EeNative128px
    );
    assert_eq!(
        preset_cfg.game.loading_screen_style,
        LoadingScreenStyle::RetailFootstepsSh2eeHd
    );
    assert_eq!(preset_cfg.detect_enhanced_preset(), EnhancedPreset::Sh2ee);

    preset_cfg.apply_enhanced_preset(EnhancedPreset::NativeEnhanced);
    assert!(!preset_cfg.video.aces_tonemapping);
    assert!(!preset_cfg.video.contact_gtao);
    assert!(preset_cfg.video.low_latency_mode);
    assert!(preset_cfg.video.fmv_film_grain_enabled);
    assert_eq!(preset_cfg.video.fmv_sharpen_level, FmvSharpenLevel::Soft);
    assert_eq!(preset_cfg.video.anti_aliasing, AntiAliasingMode::Msaa4x);
    assert_eq!(
        preset_cfg.video.film_grain_style,
        FilmGrainStyle::Sh2EeVirtualScaled
    );
    assert_eq!(
        preset_cfg.game.loading_screen_style,
        LoadingScreenStyle::RetailFootstepsSh2eeHd
    );
    assert_eq!(
        preset_cfg.detect_enhanced_preset(),
        EnhancedPreset::NativeEnhanced
    );

    // Selecting Ps2PrototypeText or Instant moves EnhancedPreset to Custom
    preset_cfg.game.loading_screen_style = LoadingScreenStyle::Ps2PrototypeText;
    assert_eq!(preset_cfg.detect_enhanced_preset(), EnhancedPreset::Custom);
    preset_cfg.game.loading_screen_style = LoadingScreenStyle::RetailFootstepsSh2eeHd;
    preset_cfg.debug.instant_room_transitions = true;
    assert_eq!(
        preset_cfg.effective_loading_screen_style(),
        LoadingScreenStyle::Instant
    );
    assert_eq!(preset_cfg.detect_enhanced_preset(), EnhancedPreset::Custom);

    assert_eq!(
        cfg.audio.speaker_config.next(),
        SpeakerConfiguration::Monaural
    );
    assert_eq!(
        SpeakerConfiguration::Monaural.next(),
        SpeakerConfiguration::Headphones
    );
    assert_eq!(cfg.controls.glyph_style.next(), ButtonGlyphStyle::Xbox);
    assert_eq!(cfg.game.action_difficulty.next(), ActionDifficulty::Hard);
    assert_eq!(cfg.game.riddle_difficulty.next(), RiddleDifficulty::Hard);
    assert_eq!(cfg.game.language.next(), GameLanguage::Japanese);
    assert_eq!(cfg.game.language.code(), 'e');
    assert_eq!(cfg.game.bullet_multiplier.next(), BulletMultiplier::Two);

    cfg.video.grain_intensity = 80;
    cfg.audio.sfx_volume = 0.75;
    assert_eq!(cfg.video.grain_intensity, 80);
    assert_eq!(cfg.audio.sfx_volume, 0.75);

    // Verify SH2-56 FrameRateCap cycle: 60 -> 120 -> 144 -> 240 -> Uncapped -> 30 -> 60
    let cap0 = FrameRateCap::default();
    assert_eq!(cap0, FrameRateCap::Fps60);
    assert_eq!(cap0.target_fps(), Some(60));
    let cap1 = cap0.next();
    assert_eq!(cap1, FrameRateCap::Fps120);
    assert_eq!(cap1.target_fps(), Some(120));
    let cap2 = cap1.next();
    assert_eq!(cap2, FrameRateCap::Fps144);
    assert_eq!(cap2.target_fps(), Some(144));
    let cap3 = cap2.next();
    assert_eq!(cap3, FrameRateCap::Fps240);
    assert_eq!(cap3.target_fps(), Some(240));
    let cap4 = cap3.next();
    assert_eq!(cap4, FrameRateCap::Uncapped);
    assert_eq!(cap4.target_fps(), None);
    let cap5 = cap4.next();
    assert_eq!(cap5, FrameRateCap::Fps30);
    assert_eq!(cap5.target_fps(), Some(30));
    assert_eq!(cap5.next(), FrameRateCap::Fps60);

    // Verify SH2-59 AudioPackPreference cycle: Auto -> Sh2eeLossless -> Ps2Original -> Auto
    let ap0 = AudioPackPreference::default();
    assert_eq!(ap0, AudioPackPreference::Auto);
    let ap1 = ap0.next();
    assert_eq!(ap1, AudioPackPreference::Sh2eeLossless);
    let ap2 = ap1.next();
    assert_eq!(ap2, AudioPackPreference::Ps2Original);
    assert_eq!(ap2.next(), AudioPackPreference::Auto);
    assert_eq!(ap0.prev(), AudioPackPreference::Ps2Original);

    // Verify AudioPackDetectionStatus resolution logic
    let both = AudioPackDetectionStatus {
        sh2ee_lossless_present: true,
        ps2_original_present: true,
        sh2ee_extra_present: true,
    };
    assert!(both.both_detected());
    assert_eq!(
        both.resolve_source(AudioPackPreference::Auto),
        AudioPackPreference::Sh2eeLossless
    );
    assert_eq!(
        both.resolve_source(AudioPackPreference::Ps2Original),
        AudioPackPreference::Ps2Original
    );

    let only_ps2 = AudioPackDetectionStatus {
        sh2ee_lossless_present: false,
        ps2_original_present: true,
        sh2ee_extra_present: false,
    };
    assert!(!only_ps2.both_detected());
    assert_eq!(
        only_ps2.resolve_source(AudioPackPreference::Auto),
        AudioPackPreference::Ps2Original
    );
    assert_eq!(
        only_ps2.resolve_source(AudioPackPreference::Sh2eeLossless),
        AudioPackPreference::Ps2Original
    );

    let only_ee = AudioPackDetectionStatus {
        sh2ee_lossless_present: true,
        ps2_original_present: false,
        sh2ee_extra_present: true,
    };
    assert!(!only_ee.both_detected());
    assert_eq!(
        only_ee.resolve_source(AudioPackPreference::Auto),
        AudioPackPreference::Sh2eeLossless
    );
    assert_eq!(
        only_ee.resolve_source(AudioPackPreference::Ps2Original),
        AudioPackPreference::Sh2eeLossless
    );
}

#[test]
fn test_config_serialization_roundtrip_and_legacy_instant_compat() {
    let mut original = AppConfig::default();
    original.video.resolution = InternalResolution::Res1440p;
    original.video.grain_intensity = 45;
    original.audio.master_volume = 0.8;
    original.controls.tank_controls = false;
    original.controls.default_camera_mode = GameplayCameraMode::OverTheShoulder;
    original.controls.camera_cycle_preset = CameraCyclePreset::ClassicAndOts;
    original.controls.ots_shoulder = OtsShoulderSide::Left;
    original.controls.ots_reticle = ReticleMode::AlwaysSubtle;
    original.controls.first_person_fov_deg = 85;
    original.controls.first_person_head_bob = false;
    original.game.language = GameLanguage::Spanish;
    original.game.loading_screen_style = LoadingScreenStyle::Ps2PrototypeText;

    let json = serde_json::to_string(&original).expect("serialize config");
    let decoded: AppConfig = serde_json::from_str(&json).expect("deserialize config");

    assert_eq!(original, decoded);

    // Backwards-compatible serde: legacy config.json without `loading_screen_style`
    // and with `debug.instant_room_transitions = true` resolves to `LoadingScreenStyle::Instant`.
    let legacy_json = r#"{
        "video": {
            "resolution": "Native",
            "display_mode": "BorderlessFullscreen",
            "vsync": true,
            "framerate_cap": "Fps60",
            "fog_quality": "ClassicPs2",
            "grain_intensity": 100,
            "volumetric_light": false,
            "lens_flare": true,
            "depth_of_field": false
        },
        "audio": {
            "master_volume": 1.0,
            "bgm_volume": 1.0,
            "sfx_volume": 1.0,
            "dialogue_volume": 1.0,
            "speaker_config": "Stereo",
            "spatial_audio_mode": "ClassicPs2Stereo",
            "mute_in_background": false
        },
        "controls": {
            "tank_controls": true,
            "glyph_style": "PlayStation",
            "stick_deadzone": 0.15,
            "stick_sensitivity": 1.0,
            "vibration_intensity": 1.0
        },
        "game": {
            "action_difficulty": "Normal",
            "riddle_difficulty": "Normal",
            "subtitles": true,
            "language": "English",
            "bullet_multiplier": "One",
            "save_anywhere": true
        },
        "debug": {
            "instant_room_transitions": true,
            "min_loading_screen_seconds": 2,
            "require_press_to_continue": false,
            "show_collision_wireframe": false,
            "show_camera_debug": false
        }
    }"#;
    let legacy: AppConfig = serde_json::from_str(legacy_json).expect("deserialize legacy config");
    assert_eq!(
        legacy.effective_loading_screen_style(),
        LoadingScreenStyle::Instant
    );
    assert_eq!(legacy.video.custom_vulkan_driver_path, None);
    assert!(!legacy.video.handheld_low_ram_mode);
    assert!(!legacy.video.fmv_film_grain_enabled);
    assert_eq!(legacy.video.fmv_sharpen_level, FmvSharpenLevel::Off);
}

#[test]
fn test_custom_vulkan_driver_path_serde_and_ps2_authentic_preservation() {
    let mut cfg = AppConfig::default();
    assert_eq!(cfg.video.custom_vulkan_driver_path, None);

    let driver_path =
        "/data/user/0/org.sh2.port/files/vulkan_drivers/mesa-turnip-24-3-0/vulkan.ad07xx.so";
    cfg.video.custom_vulkan_driver_path = Some(driver_path.to_string());

    let json = serde_json::to_string(&cfg).expect("serialize config with custom driver path");
    let decoded: AppConfig =
        serde_json::from_str(&json).expect("deserialize config with custom driver path");
    assert_eq!(
        decoded.video.custom_vulkan_driver_path.as_deref(),
        Some(driver_path)
    );

    // Hardware driver path must remain untouched when applying Ps2Authentic preset (SH2-299).
    let mut ps2_cfg = decoded;
    ps2_cfg.apply_enhanced_preset(EnhancedPreset::Ps2Authentic);
    assert_eq!(
        ps2_cfg.video.custom_vulkan_driver_path.as_deref(),
        Some(driver_path)
    );
    assert_eq!(
        ps2_cfg.detect_enhanced_preset(),
        EnhancedPreset::Ps2Authentic
    );
}

#[test]
fn test_handheld_low_ram_profile_and_ps2_authentic_untouched() {
    let mut cfg = AppConfig::default();
    cfg.apply_enhanced_preset(EnhancedPreset::NativeEnhanced);
    assert!(cfg.video.clustered_lighting);
    assert!(!cfg.video.contact_gtao);
    assert!(!cfg.video.aces_tonemapping);
    assert!(cfg.video.volumetric_light);
    assert!(cfg.video.enable_water_reflections);
    assert!(!cfg.video.handheld_low_ram_mode);

    cfg.apply_handheld_low_ram_profile();
    assert!(cfg.video.handheld_low_ram_mode);
    assert_eq!(cfg.video.resolution, InternalResolution::Res720p);
    assert_eq!(
        cfg.video.outdoor_streaming_mode,
        OutdoorStreamingMode::ClassicPs2LoadBg2x2
    );
    assert_eq!(cfg.video.texture_quality, WorldTextureQuality::Sh2eeHd);
    assert_eq!(
        cfg.video.shadow_quality,
        ShadowQualityMode::EnhancedEditionSoft
    );
    assert_eq!(cfg.video.anti_aliasing, AntiAliasingMode::SmaaHigh);
    assert!(!cfg.video.clustered_lighting);
    assert!(!cfg.video.contact_gtao);
    assert!(!cfg.video.volumetric_light);
    assert!(!cfg.video.enable_water_reflections);

    // Strict 1:1 Ps2Authentic remains completely untouched by default.
    let mut ps2 = AppConfig::default();
    ps2.apply_enhanced_preset(EnhancedPreset::Ps2Authentic);
    assert_eq!(ps2.detect_enhanced_preset(), EnhancedPreset::Ps2Authentic);
    assert!(!ps2.video.handheld_low_ram_mode);
    assert_eq!(ps2.video.texture_quality, WorldTextureQuality::OriginalPs2);
    assert_eq!(
        ps2.video.shadow_quality,
        ShadowQualityMode::ClassicPs2Stencil
    );

    // Switching back from Handheld / Low-RAM to any EnhancedPreset clears handheld_low_ram_mode.
    for preset in [
        EnhancedPreset::Ps2Authentic,
        EnhancedPreset::Sh2ee,
        EnhancedPreset::NativeEnhanced,
    ] {
        cfg.apply_handheld_low_ram_profile();
        assert!(cfg.video.handheld_low_ram_mode);
        cfg.apply_enhanced_preset(preset);
        assert!(
            !cfg.video.handheld_low_ram_mode,
            "apply_enhanced_preset({preset:?}) must clear handheld_low_ram_mode"
        );
    }
}

#[test]
fn sh2_433_anti_aliasing_msaa4x_cycle_serde_and_vanilla_guard() {
    assert_eq!(AntiAliasingMode::default(), AntiAliasingMode::Off);
    assert_eq!(AntiAliasingMode::Off.sample_count(), 1);
    assert!(!AntiAliasingMode::Off.uses_msaa());
    assert!(!AntiAliasingMode::Off.uses_msaa4x());
    assert!(!AntiAliasingMode::Off.uses_msaa8x());
    assert_eq!(AntiAliasingMode::SmaaUltra.next(), AntiAliasingMode::Msaa4x);
    assert_eq!(AntiAliasingMode::Msaa4x.next(), AntiAliasingMode::Msaa8x);
    assert_eq!(AntiAliasingMode::Msaa8x.next(), AntiAliasingMode::Off);
    assert_eq!(AntiAliasingMode::Off.prev(), AntiAliasingMode::Msaa8x);
    assert_eq!(AntiAliasingMode::Msaa8x.prev(), AntiAliasingMode::Msaa4x);
    assert_eq!(AntiAliasingMode::Msaa4x.prev(), AntiAliasingMode::SmaaUltra);
    assert!(AntiAliasingMode::Msaa4x.is_enabled());
    assert!(AntiAliasingMode::Msaa4x.uses_msaa());
    assert!(AntiAliasingMode::Msaa4x.uses_msaa4x());
    assert!(!AntiAliasingMode::Msaa4x.uses_msaa8x());
    assert_eq!(AntiAliasingMode::Msaa4x.sample_count(), 4);
    assert_eq!(AntiAliasingMode::Msaa4x.label(), "4x MSAA + A2C");
    assert!(AntiAliasingMode::Msaa8x.is_enabled());
    assert!(AntiAliasingMode::Msaa8x.uses_msaa());
    assert!(AntiAliasingMode::Msaa8x.uses_msaa8x());
    assert!(!AntiAliasingMode::Msaa8x.uses_msaa4x());
    assert_eq!(AntiAliasingMode::Msaa8x.sample_count(), 8);
    assert_eq!(AntiAliasingMode::Msaa8x.label(), "8x MSAA + A2C");

    // Round-trip JSON persistence for Msaa4x and Msaa8x while legacy configs still parse.
    for mode in [AntiAliasingMode::Msaa4x, AntiAliasingMode::Msaa8x] {
        let mut cfg = AppConfig::default();
        cfg.video.anti_aliasing = mode;
        let json = serde_json::to_string(&cfg).expect("serialize AppConfig with MSAA");
        let decoded: AppConfig = serde_json::from_str(&json).expect("deserialize MSAA AppConfig");
        assert_eq!(decoded.video.anti_aliasing, mode);

        // Strict 1:1 Vanilla PS2 and SH2:EE presets must reset anti_aliasing to Off (sample_count = 1).
        let mut ps2 = decoded.clone();
        ps2.apply_enhanced_preset(EnhancedPreset::Ps2Authentic);
        assert_eq!(ps2.video.anti_aliasing, AntiAliasingMode::Off);
        assert_eq!(ps2.video.anti_aliasing.sample_count(), 1);

        let mut sh2ee = decoded;
        sh2ee.apply_enhanced_preset(EnhancedPreset::Sh2ee);
        assert_eq!(sh2ee.video.anti_aliasing, AntiAliasingMode::Off);
        assert_eq!(sh2ee.video.anti_aliasing.sample_count(), 1);
    }
}
