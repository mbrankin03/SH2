# Security & Supply-Chain Audit Report (`SH2-321`)

- **Audit Date:** 2026-12-15
- **Repository:** `mbrankin03/SH2` (`~/dev/SH2`)
- **Scope:** Full Rust workspace (`crates/*`), optional report ingestion service (`services/sh2-reports`), Android host (`android/`), build/helper scripts (`scripts/`), CI workflows (`.github/workflows/`), `Cargo.lock` dependency graphs across all four target platforms (**macOS Apple Silicon `aarch64-apple-darwin`**, **Linux `x86_64-unknown-linux-gnu`**, **Windows `x86_64-pc-windows-msvc`**, **Android `aarch64-linux-android`**), and full Git `main` history.
- **Verdict:** **PASS — Zero malicious code, backdoors, honeypot behavior, credential stealers, obfuscated payloads, or unauthorized network/system activity found.** Several real dependency vulnerabilities and one offline-build feature leak were discovered and remediated during this audit.

---

## 1. Source Code, Build Scripts & CI Workflows

### 1.1 Build Scripts & Proc-Macros
- **`build.rs` files:** **0** across the workspace.
- **Local proc-macro crates:** **0** across the workspace.
- **Helper scripts (`scripts/`):** Audited all shell and Python scripts (`build_android_apk.sh`, `setup_dev_toolchain.sh`, `parity_check.py`, `verify_decomp_symbols.py`, `check_orphaned_parity_helpers.py`, `extract_symbols.py`, `generate_header.py`, `make_c_header.py`, `make_sh2_types.py`). Zero network calls, zero `eval`/`exec`, zero obfuscated/base64 payloads, zero persistence mechanisms. `subprocess` calls are limited to local `git` diffs and `readelf`/`objdump` inspection.
- **CI workflows (`.github/workflows/`):** Audited `ci.yml` and `nightly-retail-parity.yml`. Both use standard pinned GitHub Actions (`actions/checkout@v4`, `dtolnay/rust-toolchain@stable`, `taiki-e/install-action`, `Swatinem/rust-cache@v2`, `actions/upload-artifact@v4`) with zero unexpected network exfiltration or credential harvesting.
- **Android host (`android/`):** Audited `AndroidManifest.xml`, `MainActivity.kt`, and `build.gradle.kts`.
  - Requests **zero** dangerous Android permissions (not even `android.permission.INTERNET`).
  - `MainActivity.kt` is a minimal 130-line `NativeActivity` subclass that loads `libsh2_app.so` and forwards hardware gamepad `KeyEvent` / `MotionEvent` frames to JNI.

### 1.2 Complete `unsafe`, FFI & Dynamic Library Loading Inventory
- `sh2-assets` (all binary file parsers) and `sh2-audio` enforce `#![forbid(unsafe_code)]`.
- Every `unsafe` block in production code across the entire workspace is accounted for:
  1. `crates/sh2-app/src/gamepad/sdl3_backend.rs`: Optional runtime `libloading::Library::new` of system `libSDL3.so.0` (Linux), `SDL3.dll` (Windows), or `libSDL3.0.dylib` / `libSDL3.dylib` (macOS), initializing only `SDL_INIT_GAMEPAD`. Falls back cleanly to `gilrs` if absent.
  2. `crates/sh2-app/src/bootstrap/vulkan_driver/adrenotools.rs`: Gated behind `#[cfg(all(target_os = "android", feature = "android-adrenotools"))]` (disabled by default). Wraps `adrenotools_open_libvulkan` + `dlsym("vkGetInstanceProcAddr")` into `wgpu::Instance::from_hal` with explicit `DropCallback` cleanup. ZIP driver extraction in `package.rs` enforces strict zip-slip path traversal rejection.
  3. `crates/sh2-app/src/android_jni.rs`: Three `#[cfg(target_os = "android")]` `extern "system"` JNI entrypoints (`nativeOnKeyEvent`, `nativeOnMotionEvent`, `nativeClearGamepadState`) pushing into a bounded 256-entry `Mutex<VecDeque>`.
- Test-only `unsafe`: Two `GlobalAlloc` tracking wrappers in `crates/sh2-core/tests/zero_allocation_test.rs` and `crates/sh2-audio/tests/zero_alloc_audio_callback_test.rs`.

### 1.3 Complete `std::process::Command` Inventory
Only two legitimate external tool invocations exist in production code:
1. `crates/sh2-audio/src/device_routing.rs` (`#[cfg(target_os = "linux")]` only): Invokes `pactl` with fixed argument arrays to enumerate/move PulseAudio/PipeWire audio sinks.
2. `crates/sh2-assets/src/formats/bink/{video,audio,header}.rs`: Invokes `ffmpeg` / `ffprobe` with fixed argument arrays to decode retail `.bik` / `.mp4` FMV cutscenes.

### 1.4 Network, Environment & Filesystem Footprint
- **Outbound network:** Zero network activity by default. The sole HTTP client in the entire client workspace is `crates/sh2-debug/src/bug_reporter/upload.rs` (`ureq` + `rustls` + `webpki-roots`), which is:
  - Disabled by default (`report_upload_enabled = false`, `crash_upload_enabled = false`, forced `false` in `Ps2Authentic`).
  - Strictly HTTPS-only (`validate_endpoint_url` rejects plain `http://` except exact `localhost` / `127.0.0.1` and blocks `@` userinfo smuggling).
  - E2E-encrypted in RAM with `age` before transmission, with PII/home-path sanitization (`sanitize.rs`).
  - **Audit Remediation (Feature Unification Fix):** Previously, `sh2-renderer` and `sh2-ui` inherited `sh2-debug` with default features enabled, pulling `ureq`/`age` even under `sh2-app --no-default-features`. Fixed by setting `default-features = false` on workspace `sh2-debug`; verified `cargo tree -p sh2-app --no-default-features -i ureq` and `-i age` now return empty (100% network-free offline/Android builds).
- **Environment variables:** Only game-scoped `SH2_*` overrides, `RUST_LOG`, and `HOME`/`USERPROFILE` (for default save-directory resolution). Zero credential, SSH, browser, or keychain reads.
- **Filesystem writes:** Strictly limited to `config.json` (atomic temp+rename), save slots & `clear_data.json` (atomic temp+rename), `reports/` bug/crash bundles, `screenshots/` (Photo Mode), Android `vulkan_drivers/` (zip-slip protected), and dev CLI sweep outputs.

---

## 2. Dependency & Supply-Chain Integrity

### 2.1 Source Verification
- **100% of crates** in both `Cargo.lock` and `services/sh2-reports/Cargo.lock` resolve exclusively from `registry+https://github.com/rust-lang/crates.io-index`.
- **Zero** git dependencies, **zero** custom registries, **zero** vendored native binaries/DLLs.
- Internal workspace crates (`crates/*`) now declare `publish = false` to prevent accidental publication and enable strict `cargo-deny` wildcard checking.

### 2.2 Vulnerabilities & Advisories Discovered and Remediated

| Advisory | Crate | Action Taken | Status |
| :--- | :--- | :--- | :--- |
| `RUSTSEC-2026-0649`, `-0650`, `-0659` | `serde_json 1.0.154` | Updated to `1.0.157` | **Fixed** |
| `RUSTSEC-2026-0620` | `curve25519-dalek 4.1.3` (via `age 0.11`) | Upgraded `age` to `0.13.0` (`curve25519-dalek 5.1.0`) | **Fixed** |
| `RUSTSEC-2026-0002`, `-0253` | `lru 0.12.5` (unsound) | Upgraded `lru` to `0.19.2` | **Fixed** |
| `RUSTSEC-2026-0459` (CVE-2026-119375) | `libsqlite3-sys 0.30.1` (`sh2-reports`) | Upgraded `rusqlite` to `0.44.0` (`libsqlite3-sys 0.41.0`) | **Fixed** |
| 5 Yanked Crates | `serde* 1.0.229`, `pin-project-lite 0.2.17`, `owned_ttf_parser 0.25.1` | Updated (`serde* 1.0.230`, `pin-project-lite 0.2.19`, `owned_ttf_parser 0.25.3`, `ab_glyph 0.2.33`) | **Fixed** |
| `RUSTSEC-2026-0293` | `ringbuf 0.3.3` (pinned by `kira 0.9.6`) | Mitigated & documented in `deny.toml` (only triggers if `Drop::drop` panics; `sh2-audio` stores POD frames/commands with non-panicking `Drop` and release builds use `panic = "abort"`). Tracked for future `kira` upgrade. | **Mitigated** |

### 2.3 Cross-Platform `cargo-deny` Verification
`deny.toml` evaluates `advisories`, `bans`, `licenses`, and `sources` across **all four supported target triples**:
- `x86_64-unknown-linux-gnu` (Linux)
- `x86_64-pc-windows-msvc` (Windows)
- `aarch64-apple-darwin` (macOS Apple Silicon)
- `aarch64-linux-android` (Android ARM64)

Result: `advisories ok, bans ok, licenses ok, sources ok` (zero errors, zero warnings on workspace).

---

## 3. Secret, Binary-Blob & Malware Verification

- **Tracked binary files in Git:** Only 7 benign data/UI assets exist in the repository:
  - `crates/sh2-audio/data/bgm_sound_data.bin` (PS2 static BGM table, verified by `scripts/verify_decomp_symbols.py`)
  - `crates/sh2-core/data/draw_env_tables.bin` (PS2 static lighting tables, verified by `scripts/verify_decomp_symbols.py`)
  - `scripts/data/code_ranges.bin` (PS2 ELF symbol range table)
  - `crates/sh2-ui/assets/{font_normal.png,font_palatino.otf,start_prompt.png,test_rooms_btn.png}` (UI font & sprites, with `GUST-FONT-LICENSE.txt`)
- **Tracked executables / native libraries:** **0** (`.exe`, `.dll`, `.so`, `.dylib`, `.apk`, `.wasm`, etc.) — now continuously enforced by CI.
- **Secret & credential scan:** Scanned working tree and full `main` Git history for AWS keys, GitHub PATs, Slack tokens, PEM private keys, `AGE-SECRET-KEY-1...`, OpenAI/Google API keys — **0 matches**.
- **Unsigned binary / AV guidance:** Documented in [`SECURITY.md`](../SECURITY.md) for Windows SmartScreen, macOS Apple Silicon Gatekeeper, Linux, and Android sideloading, along with SHA-256 checksum verification and from-source build commands.
