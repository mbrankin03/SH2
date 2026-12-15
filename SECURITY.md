# Security Policy

## Supported Platforms

Silent Hill 2 Open Port is built from pure open-source Rust (plus a minimal Kotlin `NativeActivity` shim for Android) and targets four platforms:

| Platform | Target Triple | Graphics Backend |
| :--- | :--- | :--- |
| **Linux (x86_64)** | `x86_64-unknown-linux-gnu` | Vulkan (`wgpu`) |
| **Windows (x86_64)** | `x86_64-pc-windows-msvc` | DirectX 12 / Vulkan (`wgpu`) |
| **macOS (Apple Silicon)** | `aarch64-apple-darwin` | Metal (`wgpu`) |
| **Android (ARM64)** | `aarch64-linux-android` | Vulkan (`wgpu`) |

## Security & Privacy Guarantees

- **Zero hidden telemetry or phone-home behavior:** By default, the game makes **zero outbound network connections**.
- **Strictly opt-in bug & crash reports:** Optional E2E-encrypted (`age` X25519 + ChaCha20-Poly1305 over HTTPS via `rustls`) playtest report uploads are disabled by default (`report_upload_enabled = false`, `crash_upload_enabled = false`), require an explicit user-supplied ingest token, and are forced off in `PS2 Authentic` mode.
- **100% network-free offline builds:** Passing `--no-default-features` to `cargo build -p sh2-app` strips the entire HTTP/TLS/crypto stack (`ureq`, `rustls`, `age`) at compile time, verified continuously in CI. Android release APKs built via `scripts/build_android_apk.sh` use `--no-default-features` and do not even declare `android.permission.INTERNET` in `AndroidManifest.xml`.
- **Memory safety:** `sh2-assets` (all binary file parsers) and `sh2-audio` enforce `#![forbid(unsafe_code)]`. All remaining `unsafe` blocks are strictly scoped to dynamic SDL3 gamepad loading (`libloading`), optional Android `libadrenotools` custom Vulkan ICD loading, and test allocators.
- **100% crates.io supply chain:** All Rust dependencies are pinned in `Cargo.lock` and come exclusively from official `crates.io` — zero git dependencies, zero custom registries, and zero precompiled executables or DLLs committed to Git. Continuous CI checks (`cargo deny check` across all 4 target triples and `cargo audit`) run on every push and pull request.

## Building From Source & Verifying Integrity

Users and testers are encouraged to build directly from source or verify CI-produced release artifacts.

### 1. Build From Source

#### Linux (`x86_64-unknown-linux-gnu`)
```bash
# Standard build (with dev tools & opt-in report upload disabled by default)
cargo build --release -p sh2-app

# 100% network-free offline build (strips ureq/rustls/age at compile time)
cargo build --release -p sh2-app --no-default-features
```

#### Windows (`x86_64-pc-windows-msvc`)
```powershell
cargo build --release -p sh2-app
# Or 100% network-free offline build:
cargo build --release -p sh2-app --no-default-features
```

#### macOS Apple Silicon (`aarch64-apple-darwin`)
```bash
# Requires Xcode Command Line Tools (`xcode-select --install`) and Rust stable
cargo build --release -p sh2-app --target aarch64-apple-darwin
# Or 100% network-free offline build:
cargo build --release -p sh2-app --target aarch64-apple-darwin --no-default-features
```

#### Android ARM64 (`aarch64-linux-android`)
```bash
# Requires Android NDK r26+, JDK 17, cargo-ndk, and `rustup target add aarch64-linux-android`
# Builds a 100% offline release APK (--no-default-features) by default:
ANDROID_NDK_HOME=/path/to/ndk ./scripts/build_android_apk.sh --release
```

### 2. Verifying Supply Chain Locally
```bash
cargo deny check
cargo audit --ignore RUSTSEC-2026-0293
(cd services/sh2-reports && cargo audit)
```

### 3. Verifying Release Checksums & Unsigned-Binary OS Warnings

All official release binaries are built transparently by GitHub Actions CI (never opaque local-only uploads) and published alongside a `SHA256SUMS.txt` manifest:

```bash
# Linux / macOS
sha256sum -c SHA256SUMS.txt       # Linux
shasum -a 256 -c SHA256SUMS.txt   # macOS

# Windows (PowerShell)
Get-FileHash sh2-app.exe -Algorithm SHA256
```

Because community open-source builds are currently **unsigned** (no paid Authenticode / Apple Developer ID / Play Store signing certificates), operating systems may display standard unsigned-binary prompts:
- **Windows:** SmartScreen *"Windows protected your PC"* warning (unsigned `.exe`).
- **macOS (Apple Silicon):** Gatekeeper *"cannot be opened because the developer cannot be verified"* (unsigned Mach-O binary; clear quarantine with `xattr -dr com.apple.quarantine ./sh2-app` after verifying the SHA-256 checksum, or build locally from source).
- **Android:** *"Install unknown apps"* / Play Protect prompt for unsigned sideloaded APKs.

These prompts reflect the absence of commercial code-signing certificates, not malicious behavior. Always verify the SHA-256 checksum against the GitHub Release or compile from source.

## Reporting a Vulnerability

If you discover a security vulnerability (e.g., an out-of-bounds panic/memory safety bug in an asset parser, a zip-slip traversal bypass, or a supply-chain issue):

1. **Do not** open a public GitHub issue with exploit details.
2. Use GitHub's **Private Vulnerability Reporting** ("Security" tab -> "Report a vulnerability") on this repository, or email the maintainer listed in `Cargo.toml`.
3. Include a minimal reproduction, affected platform(s), and commit SHA. We aim to acknowledge reports within 72 hours.
