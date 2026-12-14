# Credits & Attribution

## Original Game

**Silent Hill 2** (2001 / Director's Cut / Restless Dreams) was created by **Team Silent** and published by **Konami Computer Entertainment Tokyo**.

This repository (**Silent Hill 2: Mira's Edition — Open Port**) is an open-source, asset-free clean-room Rust engine port. It contains **zero** copyrighted retail game files and requires a legal retail copy of Silent Hill 2 (PC Director's Cut / Restless Dreams) to run.

---

## Silent Hill 2: Enhanced Edition (SH2:EE)

- **Official Project Website:** <https://enhanced.townofsilenthill.com/SH2/>
- **Source Repository:** <https://github.com/elishacloud/Silent-Hill-2-Enhancements>

We honor and credit **Elisha Riedlinger** and the entire **Silent Hill 2: Enhanced Edition (SH2:EE)** team for their landmark preservation work, reverse-engineering documentation, and PC community patches.

### How SH2:EE Integration Works in This Port

1. **Detection-Gated Runtime Ingestion (Zero Bundled SH2:EE Assets):**
   - No SH2:EE binary assets (textures, FMVs, audio, `.glb` models, DuDv/caustics PNGs) or C++ source files are bundled in this repository.
   - At startup, `AssetPathResolver::detect_sh2ee_install()` checks whether the user has installed the official `sh2e/` directory alongside their retail `data/` directory.
   - When `sh2e/` is **not** installed, all SH2:EE enhancements and fixes are locked off and the engine defaults to strict **1:1 Vanilla PS2/PC** parity, directing interested players to <https://enhanced.townofsilenthill.com/SH2/>.
   - When `sh2e/` **is** detected and enabled, the engine ingests the user's own `sh2e/` packs at runtime — including playing **`sh2e/movie/credits.bik`** (the SH2:EE team's 1080p credits roll) during ending credits and from the Movies / Credits menu, and optionally importing preferences from the user's `d3d8.ini`.

2. **1:1 PS2 Parity Baseline vs. Optional SH2:EE Enhancements (`SH2-301`):**
   - **Always-On 1:1 PS2 Parity Baseline (`SLUS_202.28` / `SLPM_123.45`):** Behavior that Team Silent's original PS2 build already got right — such as PS2 flashlight wall brightness (`1.2×` vs. unpatched PC `4.0×`) and `RowboatAnimationFix` (`0x4C` / 76-frame oar loop wrap) — is part of the native PS2 baseline and does not require any SH2:EE toggle.
   - **Strictly Opt-In SH2:EE Enhancements (`World Fixes (SH2:EE)` & `sh2e/` Packs):** Editorial, gameplay, lighting, and text changes that diverge from original PS2 behavior (e.g., `OldManCoinFix`, `FireEscapeKey`, `TeddyBearLookFix`, `ShowerRoomFlashlightFix`, `ElevatorCursorColorFix`, `ClosetSpawnFix`, `DelayedFadeIn`, `CutsceneUnequip`, `8500 mm` flashlight reach, `11000 mm` draw distance, `WaterEnhancedRender`, `HalogenLightFix`, `CatacombsMeatRoomFix`, `Room312ShadowFix`, and `sh2e/etc/message/*.mes` text overrides) are clean-room Rust re-implementations gated behind explicit Options toggles (`Options → Enhanced → World Fixes (SH2:EE)` and `Lighting Profile`). In **PS2 Authentic (1:1 Original)** mode, `enable_sh2ee_world_fixes` is `false` and `sh2e/etc/message/*.mes` overrides are never loaded.
   - Enhanced water utility maps (128×128 DuDv distortion and caustics) are generated procedurally in Rust (`crates/sh2-renderer/src/water/dudv_assets.rs`), while Classic PS2 water uses the vanilla retail `data/etc/effect/water*.tbn2` textures. See [`docs/06_EE_PATCH_CROSS_REFERENCE.md`](docs/06_EE_PATCH_CROSS_REFERENCE.md) for the full attribution table.
