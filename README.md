# Silent Hill 2: Mira's Edition — Open Port (Rust)

An open-source, memory-safe, clean-room engine port of **Silent Hill 2 (Director's Cut / Restless Dreams)** written in **Rust** (`#![forbid(unsafe_code)]` in parsers, 0 `unsafe` blocks across the workspace), targeting **Linux** and the **AYN Thor** dual-screen Android handheld.

## Core Philosophy: 1:1 PS2/PC Parity + Toggleable Modern Upgrades

Every core game system is reverse-engineered directly from Team Silent's unstripped PS2 prototype binaries (`SLUS_202.28`, `SLPM_123.45`) and the retail PC binary (`sh2pc.exe`). All modern enhancements (4K textures, volumetric fog, OTS/FPS cameras, HRTF binaural audio, acoustic occlusion, Foot IK) are **explicitly toggleable** so players can always run a strict **1:1 Vanilla PS2/PC** baseline.

## Workspace Architecture

| Crate | Responsibility |
|---|---|
| `sh2-assets` | Pure binary format parsers (`.map`, `.mdl`, `.anm`, `.cls`, `.cam`, `.cld`, `.kg1`, `.dds`, `.mes`, `.sdm`/`.sdb`, `.aix`/`.adx`, `.bik`) |
| `sh2-core` | Deterministic 60 Hz simulation, collision, camera kinematics, combat/grapples, enemy/boss AI, inventory, puzzles, all 58 stage event tables & coroutines |
| `sh2-renderer` | `wgpu` rendering pipeline: PS2/PC lighting & depth fog, 3D proximity fog particles, stencil shadows, 9-pass `Swap_Soft` DoF, water surfaces, multi-tile outdoor streaming, Bink FMV blitter |
| `sh2-audio` | Ringbuffer-streamed `.aix`/`.adx` BGM & FMV audio, 2D/3D SFX pools, Pocket Radio, cutscene voice, and optional HRTF/occlusion |
| `sh2-ui` | Retail Title/Boot, Options, Save/Load, Inventory, Paper Map (908 markers), Memo Reader, 10-Star Results, subtitles & PS2 bitmap font |
| `sh2-debug` | Toggleable `F3` playtest debug overlay, model/animation/grapple/FMV viewers |
| `sh2-app` | Cross-platform `winit` / Android NDK runtime shell, input routing, and campaign/test-room orchestration |

## Current Progress

- **996 workspace tests** passing across all 7 crates (~255k LOC, ~12 MB stripped release binary).
- **Stage 1–4 Campaign Vertical Slice playable:** Opening Restroom (`er01`) → Observation Deck (`ob01`) → Forest Trail (`ca*` multi-tile outdoor streaming & fog) → Graveyard (`hakaba.bik` FMV, `haka_agl` cutscene & Angela NPC) → Town East (`cb*` handoff).
- **All 17 retail campaign FMVs**, runtime ambient/horror SFX (`EvSoundCallAfterLoad` / `EvAllTime`), and 58-stage `ev_prog` dispatch tables wired; live playtest progression is currently at **Stage 5 (Vachss Rd)**.

## Building & Running

Requires legal retail **Silent Hill 2 (PC Director's Cut / Restless Dreams)** game files placed in (or symlinked as) `Silent-Hill-2-Restless-Dreams_Win_EN_Full-Rip/` at the repository root.

```bash
# Run the game (release build recommended for smooth gameplay)
cargo run --release -p sh2-app

# Quality gates
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

### Useful CLI Flags & Shortcuts

| Flag / Key | Description |
|---|---|
| `F3` | Toggle the live playtest debug overlay (stage/room/tile, coordinates, camera, fog zone, audio state) |
| `--room=<alias>` | Jump directly to a test room (`ob01`, `er01`, `rr21`, `combat`, `grapple`, `audio`, `sfx`, `inventory`, `puzzles`, `horror`, `story`) |
| `--model-viewer [name]` | Launch the 3D Model & Texture Viewer (optionally loading a specific `.mdl`) |
| `--fmv-viewer [name]` | Launch the Bink FMV Cutscene Viewer (optionally playing a specific `.bik`) |
| `--test-fog` | Launch the Synthetic Fog Runway with fog debug HUD enabled |
| `--verify-fmv-pack` | Verify retail/HQ FMV pack availability and exit |

## Documentation Index

- [Agent Engineering & Architecture Rules](AGENTS.md)
- [Master Architecture & Core Pillars](docs/00_MASTER_ARCHITECTURE.md)
- [Task Breakdown & Implementation Roadmap](docs/01_TASK_ROADMAP.md)
- [Feature Parity Matrix & Hardware Relief](docs/02_FEATURE_PARITY_MATRIX.md)
- [Dual-Screen & Touch UX Specification](docs/03_DUAL_SCREEN_THOR_SPEC.md)
- [Prototype Ground Truth & Rosetta Stone Map](docs/04_PROTOTYPE_ROSETTA_STONE.md)
- [Team Process & PR Guardrails](docs/05_TEAM_PROCESS_AND_GUARDRAILS.md)
- [SH2:EE Patch Cross-Reference](docs/06_EE_PATCH_CROSS_REFERENCE.md)
- [Reflections Design](docs/07_REFLECTIONS_DESIGN.md)
- [Stage Events & Horror Triggers](docs/STAGE_EVENTS_AND_HORROR_TRIGGERS.md)
- [Repo-Wide 1:1 Binary Parity Audit (2026-11-26)](docs/PARITY_AUDIT_2026-11-26.md)

## Acknowledgments & Attribution

- **Team Silent / Konami Computer Entertainment Tokyo:** Creators of the original **Silent Hill 2** (2001). This project is an open-source, asset-free engine port and requires legal retail game files to run.
- **Silent Hill 2: Enhanced Edition (SH2:EE) Team** ([enhanced.townofsilenthill.com/SH2](https://enhanced.townofsilenthill.com/SH2/)): We deeply appreciate the years of reverse-engineering, preservation, and restoration work by Elisha Riedlinger and the entire SH2:EE team.
  - **User-Supplied `sh2e/` Asset Packs:** All SH2:EE enhancements — including HD textures, 1080p60 FMVs (and `sh2e/movie/credits.bik`), 48 kHz lossless audio, `.glb` replacement models, widescreen `.cam` files, and SH2:EE bugfix toggles — are **strictly opt-in and locked behind detecting the user's own external `sh2e/` installation**. To use SH2:EE features, please download and install the official SH2:EE project from [enhanced.townofsilenthill.com/SH2](https://enhanced.townofsilenthill.com/SH2/).
  - **1:1 PS2 Parity Baseline vs. Opt-In SH2:EE Enhancements:** Native 1:1 PS2 parity (`SLUS_202.28` / `SLPM_123.45` ground truth, including PS2 `1.2×` flashlight wall brightness and `0x4C` rowboat oar wrap) is always the untouched baseline under **PS2 Authentic (1:1 Original)** — strictly loading retail `data/etc/message/*.mes` with `enable_sh2ee_world_fixes = false`. Optional SH2:EE editorial/world/lighting fixes (e.g., `OldManCoinFix`, `FireEscapeKey`, `DelayedFadeIn`, `CutsceneUnequip`, `8500 mm` flashlight reach, `11000 mm` draw distance, `WaterEnhancedRender`, `sh2e/etc/message/*.mes` overrides) are clean-room Rust re-implementations exposed via **Options → Enhanced → World Fixes (SH2:EE)** with explicit credit in doc comments and [CREDITS.md](CREDITS.md); zero SH2:EE binary assets or C++ source files are bundled in this repository.

See [CREDITS.md](CREDITS.md) for full attribution details.

## License

Open source (`MIT OR Apache-2.0`) and asset-free. Requires legal retail game files (PC Director's Cut / PS2) to run.
