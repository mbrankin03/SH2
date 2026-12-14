# Silent Hill 2: Enhanced Edition (`d3d8.ini`) Configuration Audit (`SH2-302`)

Audited 1:1 against the official SH2:EE Configuration Reference (<https://enhanced.townofsilenthill.com/SH2/config.htm>) and `Silent-Hill-2-Enhancements/Common/Settings.h`.

All `d3d8.ini` imports are strictly gated on detecting an external `sh2e/` directory (`AppConfig::apply_sh2ee_d3d8_ini`). Unknown or newly introduced keys in future SH2:EE releases are logged at `tracing::debug!` and recorded in `Sh2eeD3d8IniPrefs::unknown_keys` without ever breaking import.

## 1. Mapped `d3d8.ini` Keys

| `d3d8.ini` Key | Type | Mapped `AppConfig` Field(s) | Notes |
|---|---|---|---|
| `EnableTexAddrHack` | bool | `video.texture_quality`, `video.cutaway_quality`, `game.loading_screen_style`, `video.enable_enhanced_title_screen` | `1` → `Sh2eeHd` / `RetailFootstepsSh2eeHd` / enhanced title; `0` → `OriginalPs2` / `RetailFootstepsOriginal` / original title. |
| `EnableSFXAddrHack` | bool | `audio.audio_pack_source` | `1` → `Sh2eeLossless`; `0` → `Ps2Original`. |
| `EnableSoftShadows` | bool | `video.shadow_quality` | `1` → `EnhancedEditionSoft`; `0` → `ClassicPs2Stencil`. |
| `SpecularFix` | bool | `video.lighting_profile` | `1` → `EnhancedEdition`; `0` → `Ps2Authentic`. |
| `WaterEnhancedRender` | bool | `video.water_quality` | `1` → `EnhancedEdition`; `0` → `ClassicPs2`. |
| `PS2StyleNoiseFilter` | bool | `video.film_grain_style` | `1` → `Sh2EeVirtualScaled`; `0` → `Sh2EeNative128px`. |
| `EnableSMAA` | bool | `video.anti_aliasing` | `1` → `SmaaHigh`; `0` → `Off`. |
| `FullscreenImages` | u8 (`0..=3`) | `video.cutaway_aspect_mode` | `0`/`1` → `Fit4x3Pillarbox`; `2`/`3` → `Fill16x9WidescreenCrop`. |
| `FullscreenVideos` | u8 (`0..=3`) | `video.fmv_source` | `0` → `VanillaPc`; `1..=3` → `Enhanced1080p60`. |
| `DelayedFadeIn` | bool | `game.enable_delayed_fade_in` | Explicit toggle; falls back to `enable_world_fixes` only if omitted. |
| `CutsceneUnequip` | bool | `game.enable_cutscene_unequip` | Explicit toggle; falls back to `enable_world_fixes` only if omitted. |
| `RainParticles` | bool | `video.enable_enhanced_rain` | `1` → SH2:EE rain streaks; `0` → classic PS2 rain. |
| `DisableCutsceneBorders` | u8 (`0..=3`) | `video.cutscene_border_mode` | `0` → `Enabled`; `1` → `Disabled`; `2`/`3` → `Auto`. |
| `PlayUnusedAudio` | bool | `audio.enable_restored_cut_audio` | Restores cut Mary letter voiceover & bonus SFX. |
| `ChainsawSoundFix` | bool | `audio.enable_chainsaw_sound_fix` | Fixes chainsaw idle audio loop. |
| `DisableRedCross` | bool | `game.show_low_health_cross` (inverted) | `1` → `false` (PS2); `0` → `true` (PC Red Cross). |
| `SwapLightHeavyAttack` | bool | `controls.combat_input_mode` | `1` → `Sh2eeTapHold`; `0` → `Ps2Pressure`. |
| World/Room/Event Fix Keys (`CatacombsMeatRoomFix`, `FixAptClockFlashlight`, `FixFinalBossRoom`, `WoodsideRoom205Fix`, `PistonRoomFix`, `FlashlightReflection`, `BFaWAtticFix`, `OldManCoinFix`, `FireEscapeKeyFix`, `TeddyBearLookFix`, `ShowerRoomFlashlightFix`, `FixElevatorCursorColor`, `ChangeClosetSpawn`, `ClosetCutsceneFix`, `ClosetRoomEnhanced`, `CockroachesReplacement`, `DogRoomEnhanced`, `HospitalChaseFix`, `FixCreatureVehicleSpawn`, `IncreaseDrawDistance`, `ObservationDeckFogFix`, `Room312ShadowFix`, `HalogenLightFix`, `LightingFix`, `LightingTransitionFix`, `RoomLightingFix`, `EnemyRevealLighting`, `PS2FlashlightBrightness`, `HotelWaterFix`, `RowboatAnimationFix`, `RowboatSpawnFix`, `MariaCutsceneReplacement`, `MariaSpawnFix`, `FixTownGateEvents`, `FixChainsawSpawn`, `FixMissingWallChunks`, `PuzzleAlignmentFixes`) | bool | `game.enable_sh2ee_world_fixes` | Logical OR across any present world-fix keys. |

## 2. Intentionally Ignored `d3d8.ini` Keys (DX8 / Windows / Legacy PC-Only)

| Category | Representative Keys | Reason Ignored in Native Rust / `wgpu` Port |
|---|---|---|
| **Direct3D 8 / DirectDraw / Win32 Hooks** | `d3d8to9`, `Direct3DCreate9On12`, `HookDirect3D`, `HookDirectInput`, `HookDirectSound`, `HookWndProc`, `WrapperType`, `SetSwapEffectUpgradeShim`, `FrontBufferControl`, `ForceHybridEnumeration`, `LegacyFixGPUAntiAliasing`, `SingleCoreAffinityLegacy`, `CheckCompatibilityMode`, `CheckForAdminAccess`, `DisableGameUX`, `DisableHighDPIScaling`, `DisableMaximizedWindowedMode`, `DisableSafeMode`, `DisableScreenSaver`, `SteamCrashFix`, `NoCDPatch`, `LoadD3d8FromScriptsFolder`, `LoadFromScriptsOnly`, `LoadModulesFromMemory`, `LoadPlugins` | Win32 DLL injection / Direct3D 8 wrapper shims; native engine uses `wgpu` + `winit` across Linux, Windows, and Android. |
| **Windowing / Resolution / Framerate Shims** | `ResX`, `ResY`, `ScreenMode`, `EnableWndMode`, `FullscreenWndMode`, `WndModeBorder`, `DynamicResolution`, `LockResolution`, `LockScreenPosition`, `ScaleWindowedResolution`, `ForceTopMost`, `SetSixtyFPS`, `LimitPerFrameFPS`, `AutoUpdateModule`, `DisableLogging`, `EnableDebugOverlay`, `EnableInfoOverlay`, `EnableScreenshots`, `SpeedrunMode` | Managed natively by `AppConfig.video` (`resolution`, `display_mode`, `framerate_cap`) and `AppConfig.debug`. |
| **Legacy PC Audio / DirectSound Shims** | `UseDSOAL`, `EnableCriWareReimplementation`, `LockSpeakerConfig`, `AudioClipDetection`, `AudioFadeOutDelayMS`, `PreserveSoundsOnLoad`, `SpecificSoundLoopFix`, `FixInventoryBGM`, `MenuSoundsFix`, `LabyrinthElevatorVolumeFix`, `MusicBoxVolume`, `VHSAudioFix`, `FlashlightToggleSFX`, `ClosetCutsceneBonusAudio` | Native `kira` + ADX/AIX/SDT audio engine implements 1:1 PS2 mixing and loop semantics directly. |
| **Legacy PC Input / Mouse / Font Layout Shims** | `GamepadControlsFix`, `DPadMovementFix`, `PadNumber`, `RemoveForceFeedbackFilter`, `RestoreVibration`, `RestoreSearchCamMovement`, `EnableEnhancedMouse`, `EnhanceMouseCursor`, `AutoHideMouseCursor`, `CommandWindowMouseFix`, `EnableMouseWheelSwap`, `EnableHoldToStomp`, `EnableToggleSprint`, `Southpaw`, `ReplaceButtonText`, `UseCustomFonts`, `CustomFont*`, `NormalFont*`, `SmallFont*`, `LetterSpacing`, `SpaceSize`, `UseCustomExeStr`, `CustomModFolder`, `UseCustomModFolder` | Handled natively by `sh2-app` input, `sh2-ui` bitmap/vector font engine, and `ModVfs` (`mods/`). |
| **Low-Level Shader / Fog / Water Fine-Tuning Constants** | `fog_layer1_*`, `fog_layer2_*`, `fog_transparency_*`, `water_alpha_*`, `water_rgb_*`, `water_spec_*`, `water_uv_*`, `closet_replacement_model_*`, `CRTShader`, `AnisotropicFiltering`, `AntiAliasing`, `IncreaseNoiseEffectRes` | Native `wgpu` renderer derives fog and water parameters from 1:1 PS2 `.fcl` / `DrawEnvData` and typed `WaterQualityMode` / `FogQuality` presets. |
