# Task Breakdown & Implementation Roadmap

## Milestone Overview

```
Phase 1: Environment & Tooling Setup
       ↓
Phase 2: Prototype Ground Truth Extraction
       ↓
Phase 3: Rust Workspace & Asset Ingestion (`sh2-assets`)
       ↓
Phase 4: Modern `wgpu` Renderer & Volumetric Atmosphere (`sh2-renderer`)
       ↓
Phase 5: Gameplay Logic & Dual-Scenario Execution (`sh2-core`)
       ↓
Phase 6: Dual-Screen & Touch Companion UI (`sh2-ui`)
       ↓
Phase 7: Packaging, Android NDK & AYN Thor Deployment (`sh2-app`)
```

---

## Phase 1: Environment & Tooling Setup
- [x] Install Rust toolchain on CachyOS (`rustup`, `cargo`, `cargo-ndk`).
- [x] Initialize Cargo workspace in `dev/SH2/Cargo.toml`.
- [x] Configure `ccache`, `clang`, and Android NDK toolchain targets (`aarch64-linux-android`).
- [x] Verify ADB connection and authorization to AYN Thor (`adb devices`).

## Phase 2: Prototype Ground Truth Extraction
- [x] Build extraction script for `SLUS_202.28` (July 13, 2001 Prototype) symbol table.
- [x] Build extraction script for `SLPM_123.45` (E3 2001 Trial) symbols & debug routines.
- [x] Generate unified symbol dictionary in JSON (`docs/symbols_july13.json`, `docs/symbols_e3.json`).
- [x] Extract original C struct headers from DWARF debug sections (`m3_play.h`, `clani.h`, `anime.h`).
- [x] Map SH2:EE patch addresses (`Patches/`) to real unstripped function names.

## Phase 3: Rust Workspace & Asset Ingestion (`sh2-assets`)
- [x] Implement VROM / archive reader for PC Restless Dreams and PS2 ISO formats.
- [x] Build parser for `.map` level geometry and collision meshes.
- [x] Build parser for `.mdls` 3D character models and skeletal bone hierarchies.
- [x] Build parser for `.anm` skeletal animation tracks.
- [x] Build parser for `.sdm` / `.sdb` audio banks and `.mes` dialogue script tables.
- [x] Implement high-resolution texture loader supporting SH2:EE DDS/PNG replacement packs.

## Phase 4: Modern `wgpu` Renderer & Hardware Relief (`sh2-renderer`)
- [x] Setup `wgpu` Vulkan/OpenGL ES backend with 32-bit floating-point depth buffer.
- [x] Implement compute-shader 3D volumetric fog based on `dbg_fogparm_ctl` / `dbg_ambifog_ctl`.
- [x] Implement dynamic spotlight & flashlight cone calculations (`dbg_spotL_ctl`).
- [x] Implement film grain post-processing shader with configurable intensity.
- [x] Build skeletal mesh skinning shader for James, Maria, and creatures.
- [x] Implement 1080p60 FMV video player with audio sync (FFmpeg / software decoder).
- [x] Cutscene & FMV music: per-cutscene BGM/audio-track mapping and playback (SH2-39):
  - Per-cutscene audio mapping table connecting all 21 FMVs and in-engine demos to retail BGM files, Bink audio tracks, start/stop actions, and master volumes (`0x8a73b4` / `SLUS_202.28`).
  - CRI AIX multi-channel / multi-stream container parser, demuxer, and stereo downmixer (`crates/sh2-assets/src/formats/aix.rs`).
  - Dedicated FMV audio sub-track and life cycle controls in `AudioEngine` allowing seamless independent streaming of paired ADX/AIX background music.
  - Interactive FMV Player HUD display for cutscene music tracks and live playback integration.
- [x] **SH2-70: Alpha-Test Cutout & Two-Pass Transparent Foliage Rendering** (`sh2-renderer`, `sh2-assets`):
  - Add WGSL alpha-test fragment discard (`out_alpha < 0.05`) in `GeometryPipeline` so tree branches, pine needles, and chain-link fences cut out cleanly without writing opaque bounding cards to the color/depth buffers.
  - Render `BatchGroup::Opaque` before alpha-blended foliage/transparent passes.
- [x] **SH2-71: Perspective Far Clip Plane (`z_far`) & Outdoor Vista Draw Distance Calibration** (`sh2-renderer`, `sh2-app`):
  - Extend perspective camera `z_far` beyond `30000.0` (`150_000.0`) with `Depth32Float` so large outdoor stages (`ob01.map` Toluca Lake vista) do not frustum-clip distant mountain/shoreline shells.
  - Align sky/background clear color and `FogComputePipeline` horizon blending so `depth == 1.0` sky pixels blend seamlessly into the Toluca Lake mist without dark clear-color banding.
- [x] **SH2-72: Separate Decal & Transparent Pipelines with Depth Bias & Alpha Blending (Fix Glass/Decal Z-Fighting)** (`sh2-renderer`):
  - Preserve `BatchGroup` (`Opaque`, `Decal`, `Transparent`) in `GpuMapBatch`.
  - Add dedicated `decal_pipeline` (with slope-scale/constant `DepthBiasState`, `BlendState::ALPHA_BLENDING`, and `depth_write_enabled: false`) and `transparent_pipeline` to eliminate window glass and wall poster/sign flickering.
- [x] **SH2-73: Fix Missing Level Textures on Room Transitions & Complete `.map` Material Texture Resolution** (`sh2-assets`, `sh2-app`):
  - Rebuild `state.map_texture_bind_groups` whenever `state.active_test_room` switches in `sh2-app`.
  - Automatically resolve and merge shared stage area texture banks (`<area>.map`, e.g. `bg/ob/ob.map` for `ob01.map`) in `TextureLoader::load_map_with_hd_overrides`, and support 16-byte alignment padding and uncompressed BGRA8 textures in `parse_textures_subfile` / `MapTexture::to_rgba`.
- [ ] **[Bonus / Extended Graphics]** Native HDR Display Pipeline:
  - Configure swapchain presentation for wide-gamut / high-dynamic-range surfaces (`Rgba16Float` / `Rgb10a2Unorm` with PQ / ScRGB Linear).
  - Implement HDR-calibrated color grading and filmic tonemapping (preserving inky pitch blacks while raising high-nit peaks for flashlights, streetlamps, and emergency strobes).
- [ ] **[Bonus / Extended Graphics]** Omnipresent Shadow Casting & Clustered Lighting:
  - Upgrade lighting system to Clustered Forward / Forward+ shading to support every scene spotlight/point light casting real-time shadows.
  - Implement a dynamic shadow map atlas allocator with static geometry depth caching.
  - Integrate spotlight shadow tests directly into volumetric fog raymarching for dynamic light shafts and god rays.

## Phase 5: Gameplay Core & Scenarios (`sh2-core`)
- [x] Decouple simulation clock from rendering (fixed 60 Hz physics/animation tick rate).
- [ ] Implement camera system (third-person exploration, fixed cinematic cameras, right-stick search):
  - [x] **SH2-31: Authentic PS2 `.cam` Binary Parser & Volume Switching**
    - 128-byte `_VC_ROAD_DATA` record parser with sentinel values (`ofs_watch_hy`, `projection`, `tmp.chs.ofs_hy`).
    - Lookahead watch targeting (`vcSetWatchTgtXzPos`), screen framing (`vcAdjCamOfsAngByCharaInScreen`), and yaw limits (`vcCorrectCamMatAngForcibly`).
  - [x] **SH2-50: Automated Room Loader Hook & SH2:EE Override Resolution for `.cam` Files**
    - Connect room lifecycle in `sh2-app` / `sh2-core` to auto-ingest `data/bg/<area>/<room>.cam` (and `data/bg2/ma/<room>.cam` plus outdoor `<area>GB.cam` road volumes) on initial room spawn, stage changes, and door warps (`EventExecMove`).
    - Check and prioritize SH2:EE widescreen/high-framerate override `.cam` files in `sh2e/bg/<area>/<room>.cam` (`sh2e/bg2/ma/<room>.cam`) before falling back to vanilla retail `.cam` files.
    - Snap both `curr_snapshot` and `prev_snapshot` on `reset_to_player()` and `VC_RD_WARP_IN_F` / `VC_RD_WARP_OUT_F` volume cuts so 120–240 Hz sub-frame interpolation never smears across instant cuts.
  - [ ] **SH2-51: Authentic PS2 `LOCUS_CIRCLE` and `THROUGH_DOOR` Camera Algorithms**
    - Port `vcMakeIdealCamPosForLocusCircleCam` for circular tracking rails (spiral staircases, gazebos).
    - Port `THROUGH_DOOR` camera transition lerp when James transitions through doors.
  - [ ] **SH2-52: Scripted Event Camera Triggers, Enemy Encounter Framing & Cutscene Handoffs**
    - Support `VC_RD_USE_NEAR_ENEMY_F` (0x0040) combat volume switches.
    - Connect `.mes` dialogue events and cutscene script triggers (`vcSetCameraScript`).
    - Seamless handoff between gameplay `.cam` volumes and FMV playback.
- [ ] Port Main Scenario (*Letter from Silent Heaven*): James's inventory, state machines, and puzzles.
- [ ] Port Sub-Scenario (*Born from a Wish*): Maria's Baldwin Mansion stages 53–58 from `prog_wish.c`.
- [x] **SH2-63: In-Engine Real-Time 3D Cutscene Player (`.dds` script, `.cls` facial clusters & voice sync)**
  - Parse all 130 retail `data/demo/<folder>/<name>.dds` and `data/demo2/<folder>/<name>.dds` cutscene scripts (`parse_demo_dds`, `dds_f16_to_f32`, `dds_rotation_to_interest`, `DemoDdsEvaluator`).
  - Parse all 113 retail `.cls` facial morph cluster animation files (`parse_cls`, `ClsFile`, `ClsBlock`, `ClsTrack::evaluate_calc1`) and apply vertex displacements to high-LOD character `.mdl` facial cluster targets (`ModelFile::apply_cluster_weights_into` & `GpuSkeletalMesh::update_morphed_positions`).
  - Complete 84-entry `DRAMA_DEMO_ANIM_INFO` table (`0x2ba080` PS2 / `0x88ed20` PC), light distance decay ramp (`DEMO_LIGHT_DECAY_RAMP`), `demo_fov_scale_for_demo_no`, and `DramaDemoPlayer` with `voice.afs` audio streaming, `.mes` subtitle windows, and `DramaDemoSkipLast` gameplay hand-off (`CharaSetPos`).
- [ ] **SH2-47: Scripted Sequence System & Environmental Horror Triggers**
  - Implement spatial event trigger bounds (aabb / action walls `clActWallList_*`).
  - Create Stage Event State Machine (`EvRoomInit`, `EvAllTimeFunc`, `ev_s_step`, `ev_p_step`).
  - Toluca Prison bathroom stall jumpscare and stall knocking sequence.
  - Blue Creek Apartments (Room 209 "See?") and Prison courtyard invisible execution whispers.
  - Link directional 3D audio cues to stage event state progression.
- [x] Wire in SH2:EE timing constants for 60 FPS pacing (flashlight speed, fog animation, boat rowing).

## Phase 6: Dual-Screen & Touch Companion UI (`sh2-ui`)
- [x] In-Game Pause Menu (`SH2-45`):
  - Authentic 1:1 Pause Menu state machine (`CONTINUE`, `SAVE`, `LOAD`, `OPTIONS`, `QUIT`) with PS2 parity (event `0x10`).
  - Simulation freeze: halts game tick, physics, character locomotion, and camera while keeping background sound effects and options responsive.
  - Quit confirmation dialog ("Exit to Main Menu? [YES / NO]") with default focus on NO.
  - Full seamless roundtrip integration with `OptionsMenu` for live audio/video/controls adjustment from inside active gameplay.
  - Authentic 50% alpha dark scrim backdrop and proportional PS2 bitmap atlas typography.
- [ ] **SH2-48: Smooth Selection Gradient & Anti-Banding for Main Menu & Scenario Selection**
  - Replace quantized / banded sprite gradient with smooth procedural analytic elliptical glow (Gaussian / cosine falloff).
  - Add spatial alpha dithering (Bayer / blue noise) to eliminate 8-bit stepped banding on dark backgrounds.
  - Dynamically size and feather glow pill across varying item widths (Main Menu options vs long Scenario title lines).
- [ ] Port `sh23ds/port/source/map.c`: Real-time town map (Maps 1–35) and Baldwin Mansion (Map 36).
- [ ] Implement real-time marker pen drawing system for discovered keys, memos, and locked doors.
- [ ] Port `touchui_quick.c`: One-tap bottom-screen healing item quick-slots and weapon hot-swap.
- [ ] Port `touchui_panel.c`: Memo notebook display for examined letters, codes, and documents.
- [ ] Port developer console overlay (`touchui_debug.c` / Controller 2 debug system):
  - Free-cam noclip mode.
  - Stage/room teleporter.
  - Collision & attack hitbox visualizer (`clDbgDrawHitPolygon`).
  - Real-time perf & memory meters.

## Phase 7: Packaging & AYN Thor Deployment (`sh2-app`)
- [ ] Android NativeActivity / dual-display Presentation API integration.
- [ ] Native controller input mapping (standard XInput / Android GameController + touchscreen).
- [ ] Multi-swapchain rendering: Primary OLED (3D gameplay) + Secondary screen (Companion UI).
- [ ] Automated Gradle / `cargo-apk` build pipeline for instant ADB install to Thor.

## Native Architectural Replacements (Overcoming SH2:EE Mod Ingestion)

To maintain a lean, modern, and memory-safe Rust codebase, the engine implements core functionality natively in code rather than ingesting patched or hardcoded mod binary files from SH2:EE:

- [ ] **SH2-53: Native Dynamic Aspect-Ratio Rail Clearance & Ultrawide Wall Protection** (`sh2-core`)
  - Aspect-ratio dynamic scaling in `clamp_to_road_rail` ($16:9$, $16:10$, $20:9$, $21:9$ ultrawide) across all 354 rooms.
  - Authentic 4:3 CRT toggle preserving original PS2 camera rails.
  - Configurable intra-room camera transition smoothing eliminating jarring cuts.
- [ ] **SH2-54: Native Aspect-Ratio-Independent 2D UI & HUD Anchoring System** (`sh2-ui`)
  - Dynamic anchoring (Pillarbox 4:3 center, 16:9 safe zone, 20:9 companion) without stretched `.tex` replacements.
  - Pixel-perfect 1:1 scaling across 1080p, 1440p, 4K, and dual-screen handheld displays.
- [ ] **SH2-55: Native Sample-Accurate ADX/WAV Audio Looping & Spatial Room Acoustics** (`sh2-audio`)
  - Dynamic loop boundary evaluation from vanilla `.adx` / `.sddata` headers without pre-baked audio bloat.
  - Sample-accurate boundary crossfading eliminating pop/click artifacts.
  - Spatial reverberation based on active `.cam` room properties (`rd_type`).
- [x] **SH2-59: Dual-Source Audio Pack Detection & Options Menu Toggle (Lossless vs PS2)** (`sh2-core`, `sh2-assets`, `sh2-audio`, `sh2-ui`, `sh2-app`)
  - Filesystem detection (`AudioPackDetectionStatus::detect_from_root`) for SH2:EE 48 kHz lossless (`sh2e/sound/`) and original PS2/PC (`data/sound/`) audio packs.
  - `AudioPackPreference` enum (`Auto`, `Sh2eeLossless`, `Ps2Original`) with automatic single-pack resolution and backwards-compatible serde aliases.
  - Dynamic `Audio Pack` row exposed in the Audio Options tab when both packs are detected (`both_detected()`), with live hot-swapping across `BgmManager`, `MenuAudioBank`, and `AssetPathResolver::resolve_sound_file`.
- [x] **SH2-60: 1:1 Music Track Streaming Engine & Multi-Channel AIX Room Area Mixing** (`sh2-audio`, `sh2-app`)
  - Complete `SeBgmChange` (`0x515C20`), `BgmPageSet` (`0x515690`), `sndGetSoundAryByCharaPos` (`0x5187E0`), and `SeBgmManager` (`0x516080`) 7-layer `.aix` & `.adx` mixing engine with 879 extracted `_SOUND_DATA` bounding boxes.
- [x] **SH2-56: Native High-Refresh Rate (60–240 Hz+) Animation Slerp & Deterministic Clock Pacing** (`sh2-core`)
  - Fixed 60 Hz deterministic physics, locomotion, and secondary springs decoupled from render clock.
  - Continuous quaternion bone interpolation (Slerp / Hermite-Slerp) delivering smooth 120/144/240 Hz motion.
  - Native normalization of boat rowing (`RowboatAnimation.cpp`, `RowboatFix.cpp`), fog flow, and flashlight sweeping (`SixtyFPSPatch.cpp`).
  - Zero-jitter `FramePacer` deadline scheduler and framerate cap options (`30`, `60`, `120`, `144`, `240` FPS, `Uncapped` VRR).

## High Priority / Urgent Optimization & Hardening

### **SH2-49: Engine Hardening, Zero-Allocation Hot Paths & Codebase Deduplication**
- **Priority**: High / Urgent (Execute immediately following completion of SH2-31)
- **Status**: [x] Completed
- **Scope**: All workspace crates (`sh2-audio`, `sh2-assets`, `sh2-core`, `sh2-renderer`, `sh2-app`, `sh2-ui`, `sh2-debug`).
- **Stage 1 — Memory Leak Elimination & Decoder Buffer Stability**:
  - [x] Eliminate explicit `Box::leak` in `crates/sh2-audio/src/engine.rs` (`migrate_stream_to_device`) by replacing leaked `&str` with owned `String` / client index matching.
  - [x] Fix faux-pooling 3 MB/frame reallocation in FMV decoder (`crates/sh2-assets/src/formats/bink.rs`) by replacing `std::mem::take` with double-buffered vector swap / direct plane buffer reuse.
  - [x] Bound static `RetailCueCache` in `bink.rs` to active FMV sessions or enforce bounded capacity.
- **Stage 2 — Zero-Allocation Hot Paths (60–240 Hz Render Loop)**:
  - [x] Pre-invert bind pose matrices (`inv_initial_matrices`) once at model ingest in `sh2-assets::formats::anm` instead of recalculating 41–71 matrix inverses on CPU every frame.
  - [x] Add reusable scratch buffers in `AppState` / `CharacterAsset` (`dynamic_locals`, `pose_scratch`, `skin_scratch`) to eliminate per-frame `bind_locals.clone()` and vector reallocations in secondary physics & animation evaluation.
  - [x] Replace per-frame string allocations in menu controller dirty check (`overlay_text().join(" | ")`) with a dirty revision counter / state discriminant.
  - [x] Avoid per-frame intermediate vector allocations for debug line rendering (`floors.iter().map().collect()`, `all_walls().map().collect()`) by passing iterators or pre-allocated vertex slices directly.
- **Stage 3 — Architectural Trimming, Deduplication & Modularization**:
  - [x] Consolidate duplicate binary reader functions (`read_u16`, `read_i16`, `read_u32`, `read_f32`) from `map.rs`, `anm.rs`, `mdls.rs`, and `sound.rs` into a shared `sh2_assets::formats::binary` helper module.
  - [x] Unify hardcoded retail search paths across `sh2-app`, `sh2-assets`, and `sh2-audio` into a centralized `AssetPathResolver` with `SH2_DATA_DIR` environment support.
  - [x] Extract synthetic test rooms and duplicate `add_quad` geometry builders from `crates/sh2-app/src/main.rs` into a dedicated `crates/sh2-app/src/synthetic_geometry.rs` module.
  - [x] Implement proper off-screen target resize handling in `RenderContext::resize` for HDR, depth, fog, and LDR surfaces.
  - [x] Fix pause menu quit handling to properly transition to Main Menu.
- **Stage 4 — Automated CI Guardrails & Allocation Regression Testing**:
  - [x] Add `[workspace.lints.clippy]` to root `Cargo.toml` configuring `box_leak = "deny"`, `clone_on_ref_ptr = "warn"`, `cloned_instead_of_copied = "warn"`, and `inefficient_to_string = "warn"`.
  - [x] Add CI AST/grep guardrail step in `.github/workflows/ci.yml` blocking forbidden patterns (`Box::leak`, `mem::take` on capacity pools, and hardcoded `/home/` developer paths).
  - [x] Implement zero-allocation regression unit tests in `sh2-core/tests` using a tracking allocator to verify 0 heap allocations during the 60 Hz simulation game tick.
  - [x] Standardize in-place `_into` API conventions (`evaluate_pose_into`, `compute_skin_matrices_into`) across asset and rendering layers.
