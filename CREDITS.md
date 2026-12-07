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

2. **Clean-Room Rust Re-Implementations of Documented PC Fixes:**
   - All SH2:EE-inspired PC bugfixes (e.g., `EnhancedFlashlight`, `HalogenLightFix`, `SpecularFix`, `Room312ShadowFix`, `OldManCoinFix`, `CatacombsMeatRoomFix`, `DelayedFadeIn`, `CutsceneUnequip`, `RowboatAnimationFix`, `WaterEnhancedRender`) are clean-room Rust implementations guided by PS2/PC binary ground truth (`SLUS_202.28`, `SLPM_123.45`, `sh2pc.exe`) and SH2:EE's public documentation, with explicit attribution in Rust doc comments and [`docs/06_EE_PATCH_CROSS_REFERENCE.md`](docs/06_EE_PATCH_CROSS_REFERENCE.md).
   - Enhanced water utility maps (128×128 DuDv distortion and caustics) are generated procedurally in Rust (`crates/sh2-renderer/src/water/dudv_assets.rs`), while Classic PS2 water uses the vanilla retail `data/etc/effect/water*.tbn2` textures.
