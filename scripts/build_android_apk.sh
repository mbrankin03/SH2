#!/usr/bin/env bash
# Build and optionally deploy the Silent Hill 2 Open Port single-screen Android APK (`SH2-7`).
#
# Usage:
#   ANDROID_NDK_HOME=/path/to/ndk ./scripts/build_android_apk.sh [--debug|--release] [--dev-tools] [--install] [--push-assets <path>]
#
# Requirements:
#   - Rust `aarch64-linux-android` target (`rustup target add aarch64-linux-android`)
#   - `cargo-ndk` (`cargo install cargo-ndk`)
#   - Android NDK r26+ (`ANDROID_NDK_HOME`) & Android SDK / Gradle (JDK 17)
#   - Optional: `adb` for `--install` and `--push-assets`

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "${SCRIPT_DIR}/.." && pwd)"
ANDROID_DIR="${REPO_ROOT}/android"
JNILIBS_DIR="${ANDROID_DIR}/app/src/main/jniLibs"
APP_ID="org.sh2.port"

BUILD_PROFILE="release"
ENABLE_DEV_TOOLS=0
DO_INSTALL=0
PUSH_ASSETS_PATH=""

while [[ $# -gt 0 ]]; do
    case "$1" in
        --debug)
            BUILD_PROFILE="debug"
            shift
            ;;
        --release)
            BUILD_PROFILE="release"
            shift
            ;;
        --dev-tools)
            ENABLE_DEV_TOOLS=1
            shift
            ;;
        --install)
            DO_INSTALL=1
            shift
            ;;
        --push-assets)
            PUSH_ASSETS_PATH="${2:-}"
            if [[ -z "${PUSH_ASSETS_PATH}" ]]; then
                echo "error: --push-assets requires a path to the retail Silent Hill 2 'data' directory" >&2
                exit 1
            fi
            shift 2
            ;;
        -h|--help)
            sed -n '2,12p' "$0"
            exit 0
            ;;
        *)
            echo "error: unknown option '$1'" >&2
            exit 1
            ;;
    esac
done

# Auto-detect ANDROID_NDK_HOME if ANDROID_HOME / ANDROID_SDK_ROOT is set.
if [[ -z "${ANDROID_NDK_HOME:-}" ]]; then
    SDK_ROOT="${ANDROID_HOME:-${ANDROID_SDK_ROOT:-}}"
    if [[ -n "${SDK_ROOT}" && -d "${SDK_ROOT}/ndk" ]]; then
        LATEST_NDK="$(ls -1 "${SDK_ROOT}/ndk" | sort -V | tail -n 1 || true)"
        if [[ -n "${LATEST_NDK}" ]]; then
            export ANDROID_NDK_HOME="${SDK_ROOT}/ndk/${LATEST_NDK}"
        fi
    fi
fi

if [[ -z "${ANDROID_NDK_HOME:-}" || ! -d "${ANDROID_NDK_HOME}" ]]; then
    echo "error: ANDROID_NDK_HOME is not set or does not exist." >&2
    echo "       Install Android NDK r26+ and export ANDROID_NDK_HOME=/path/to/android-ndk" >&2
    exit 1
fi

if ! command -v cargo-ndk >/dev/null 2>&1; then
    echo "error: cargo-ndk not found. Install with: cargo install cargo-ndk" >&2
    exit 1
fi

if ! rustup target list --installed | grep -q '^aarch64-linux-android$'; then
    echo "error: Rust target 'aarch64-linux-android' is not installed." >&2
    echo "       Run: rustup target add aarch64-linux-android" >&2
    exit 1
fi

echo "==> Building libsh2_app.so (arm64-v8a, ${BUILD_PROFILE}) with ANDROID_NDK_HOME=${ANDROID_NDK_HOME}"
mkdir -p "${JNILIBS_DIR}"

CARGO_NDK_ARGS=(
    -t arm64-v8a
    -p 29
    -o "${JNILIBS_DIR}"
    build
    -p sh2-app
    --lib
)
if [[ "${BUILD_PROFILE}" == "release" ]]; then
    CARGO_NDK_ARGS+=(--release)
    # Remap local developer paths out of release libsh2_app.so (SH2-266).
    # Use CARGO_ENCODED_RUSTFLAGS (handles spaces in paths) and always preserve
    # .cargo/config.toml's Android NDK link args plus any caller RUSTFLAGS.
    CARGO_HOME_DIR="${CARGO_HOME:-${HOME}/.cargo}"
    RUSTUP_HOME_DIR="${RUSTUP_HOME:-${HOME}/.rustup}"
    ANDROID_FLAGS=("-C" "link-arg=-landroid" "-C" "link-arg=-llog")
    if [[ -n "${RUSTFLAGS:-}" ]]; then
        # shellcheck disable=SC2206
        ANDROID_FLAGS+=(${RUSTFLAGS})
    fi
    ANDROID_FLAGS+=(
        "--remap-path-prefix=${HOME}=/build"
        "--remap-path-prefix=${CARGO_HOME_DIR}=/cargo"
        "--remap-path-prefix=${RUSTUP_HOME_DIR}=/rustup"
        "--remap-path-prefix=${REPO_ROOT}=/workspace"
    )
    ENCODED_ANDROID_FLAGS=""
    for flag in "${ANDROID_FLAGS[@]}"; do
        if [[ -n "${ENCODED_ANDROID_FLAGS}" ]]; then
            ENCODED_ANDROID_FLAGS+=$'\x1f'
        fi
        ENCODED_ANDROID_FLAGS+="${flag}"
    done
    export CARGO_ENCODED_RUSTFLAGS="${ENCODED_ANDROID_FLAGS}"
fi
if [[ "${ENABLE_DEV_TOOLS}" -eq 0 ]]; then
    CARGO_NDK_ARGS+=(--no-default-features)
fi

(cd "${REPO_ROOT}" && cargo ndk "${CARGO_NDK_ARGS[@]}")

GRADLE_TASK="assembleRelease"
APK_PATH="${ANDROID_DIR}/app/build/outputs/apk/release/app-release.apk"
if [[ "${BUILD_PROFILE}" == "debug" ]]; then
    GRADLE_TASK="assembleDebug"
    APK_PATH="${ANDROID_DIR}/app/build/outputs/apk/debug/app-debug.apk"
fi

echo "==> Packaging APK via Gradle (${GRADLE_TASK})"
if [[ -x "${ANDROID_DIR}/gradlew" ]]; then
    (cd "${ANDROID_DIR}" && ./gradlew "${GRADLE_TASK}")
elif command -v gradle >/dev/null 2>&1; then
    (cd "${ANDROID_DIR}" && gradle "${GRADLE_TASK}")
else
    echo "error: neither android/gradlew nor system 'gradle' was found in PATH." >&2
    echo "       Install Gradle 8.7+ (or generate the wrapper in android/) and re-run." >&2
    exit 1
fi

echo "==> Built APK: ${APK_PATH}"

if [[ "${DO_INSTALL}" -eq 1 ]]; then
    echo "==> Installing APK via adb"
    adb install -r "${APK_PATH}"
fi

if [[ -n "${PUSH_ASSETS_PATH}" ]]; then
    if [[ ! -d "${PUSH_ASSETS_PATH}" ]]; then
        echo "error: asset directory '${PUSH_ASSETS_PATH}' does not exist" >&2
        exit 1
    fi
    DEST="/sdcard/Android/data/${APP_ID}/files/data"
    echo "==> Pushing retail assets from ${PUSH_ASSETS_PATH} -> ${DEST}"
    adb shell "mkdir -p ${DEST}"
    adb push "${PUSH_ASSETS_PATH}/." "${DEST}/"
fi
