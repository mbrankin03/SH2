# Android Single-Screen Build & Deployment Guide (`SH2-7`)

This document describes how to compile `libsh2_app.so` for `arm64-v8a` Android devices (such as the **AYN Thor** and standard Vulkan 1.1+ Android handhelds), package the single-screen APK, deploy via `adb`, and stage retail Silent Hill 2 assets.

> **Scope Note:** This guide covers the single-screen Android NDK runtime (`SH2-7`). Secondary AYN Thor `Presentation` display support is tracked separately under `SH2-300`.

## Prerequisites

1. **Rust Android target:**
   ```bash
   rustup target add aarch64-linux-android
   ```
2. **`cargo-ndk`:**
   ```bash
   cargo install cargo-ndk
   ```
3. **Android NDK r26+ & Android SDK (API 34, minSdk 29):**
   Install via Android Studio SDK Manager or `sdkmanager`, then export:
   ```bash
   export ANDROID_HOME="$HOME/Android/Sdk"
   export ANDROID_NDK_HOME="$ANDROID_HOME/ndk/<version>"
   ```
4. **JDK 17 & Gradle 8.7+** (or generate `android/gradlew` via `gradle wrapper` inside `android/`).
5. **`adb`** (Android Platform Tools) for device installation and asset transfer.

## Building the APK

Run the packaging script from the repository root:

```bash
# Release APK (arm64-v8a, without desktop dev-tools)
ANDROID_NDK_HOME="$HOME/Android/Sdk/ndk/27.2.12479018" \
  ./scripts/build_android_apk.sh --release

# Debug APK with dev-tools enabled and automatic adb install
ANDROID_NDK_HOME="$HOME/Android/Sdk/ndk/27.2.12479018" \
  ./scripts/build_android_apk.sh --debug --dev-tools --install
```

The script performs two steps:
1. `cargo ndk -t arm64-v8a -p 29 -o android/app/src/main/jniLibs build -p sh2-app --lib --release --no-default-features`
2. `gradle assembleRelease` (or `./gradlew assembleRelease`) inside `android/`, producing `android/app/build/outputs/apk/release/app-release.apk`.

## Pushing Retail Silent Hill 2 Assets

The APK does not bundle copyrighted retail game assets. On launch, `sh2-app` searches app-private storage in this order:
1. `SH2_DATA_DIR` environment variable (if set)
2. External app-private files: `/sdcard/Android/data/org.sh2.port/files/Silent Hill 2/data` or `/sdcard/Android/data/org.sh2.port/files/data`
3. Internal app-private files: `/data/user/0/org.sh2.port/files/Silent Hill 2/data` or `/data/user/0/org.sh2.port/files/data`

Push your retail PC `data/` (and optional `sh2e/`) directory over USB/ADB without root:

```bash
adb shell "mkdir -p /sdcard/Android/data/org.sh2.port/files"
adb push "Silent-Hill-2-Restless-Dreams_Win_EN_Full-Rip/Silent Hill 2/data" \
  /sdcard/Android/data/org.sh2.port/files/data
```

Or pass `--push-assets` directly to `scripts/build_android_apk.sh`:

```bash
ANDROID_NDK_HOME="$ANDROID_NDK_HOME" ./scripts/build_android_apk.sh \
  --release --install \
  --push-assets "Silent-Hill-2-Restless-Dreams_Win_EN_Full-Rip/Silent Hill 2/data"
```

Save files and `config.json` are stored automatically in app-private internal storage (`/data/user/0/org.sh2.port/files/saves` and `/data/user/0/org.sh2.port/files/config.json`).

## Runtime Architecture Notes

- **Entry Point:** `crates/sh2-app/src/lib.rs` exports `android_main(app: AndroidApp)` and drives `SilentHillApp` (`crates/sh2-app/src/runner.rs`) via `winit::platform::android::EventLoopBuilderExtAndroid`.
- **Surface Lifecycle:** `crates/sh2-app/src/lifecycle.rs` drops `wgpu::Surface` on `ApplicationHandler::suspended` (when Android destroys `ANativeWindow`) and recreates the `Window` + `wgpu::Surface` on subsequent `resumed` while keeping `sh2-core` simulation state and the Vulkan `Device`/`Queue` intact.
- **Gamepad JNI Bridge:** `android/app/src/main/kotlin/org/sh2/port/MainActivity.kt` intercepts hardware gamepad `KeyEvent` and `MotionEvent` callbacks and forwards them via `crates/sh2-app/src/android_jni.rs` into `gamepad::android_backend::AndroidGamepadState` (`SH2-279`).
