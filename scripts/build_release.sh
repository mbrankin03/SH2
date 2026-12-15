#!/usr/bin/env bash
# Build a path-scrubbed release binary of Silent Hill 2 Open Port (SH2-266).
#
# Remaps local workspace, HOME, CARGO_HOME, and RUSTUP_HOME prefixes via
# rustc's `--remap-path-prefix` so local usernames and filesystem paths never
# leak into panic messages, `file!()` macros, or dependency metadata, and then
# audits the resulting binary with `strings`.
#
# Usage:
#   ./scripts/build_release.sh [--no-default-features] [--package <pkg>] [-- <extra cargo args>]
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "${SCRIPT_DIR}/.." && pwd)"

PACKAGE="sh2-app"
NO_DEFAULT_FEATURES=0
EXTRA_CARGO_ARGS=()

while [[ $# -gt 0 ]]; do
    case "$1" in
        --no-default-features)
            NO_DEFAULT_FEATURES=1
            shift
            ;;
        --package|-p)
            PACKAGE="${2:-}"
            if [[ -z "${PACKAGE}" ]]; then
                echo "error: --package requires a crate name" >&2
                exit 1
            fi
            shift 2
            ;;
        --)
            shift
            EXTRA_CARGO_ARGS+=("$@")
            break
            ;;
        -h|--help)
            sed -n '2,12p' "$0"
            exit 0
            ;;
        *)
            EXTRA_CARGO_ARGS+=("$1")
            shift
            ;;
    esac
done

CARGO_HOME_DIR="${CARGO_HOME:-${HOME}/.cargo}"
RUSTUP_HOME_DIR="${RUSTUP_HOME:-${HOME}/.rustup}"

# rustc evaluates --remap-path-prefix in reverse order (last matching prefix wins),
# so list the broadest prefix ($HOME) first and more specific paths after.
REMAP_FLAGS=(
    "--remap-path-prefix=${HOME}=/build"
    "--remap-path-prefix=${CARGO_HOME_DIR}=/cargo"
    "--remap-path-prefix=${RUSTUP_HOME_DIR}=/rustup"
    "--remap-path-prefix=${REPO_ROOT}=/workspace"
)

# Preserve any existing RUSTFLAGS (or mold linker on Linux if present).
COMBINED_FLAGS=()
if [[ -n "${RUSTFLAGS:-}" ]]; then
    # shellcheck disable=SC2206
    COMBINED_FLAGS+=(${RUSTFLAGS})
elif [[ "$(uname -s)" == "Linux" ]] && command -v mold >/dev/null 2>&1 && command -v clang >/dev/null 2>&1; then
    COMBINED_FLAGS+=("-C" "link-arg=-fuse-ld=mold")
fi
COMBINED_FLAGS+=("${REMAP_FLAGS[@]}")

ENCODED=""
for flag in "${COMBINED_FLAGS[@]}"; do
    if [[ -n "${ENCODED}" ]]; then
        ENCODED+=$'\x1f'
    fi
    ENCODED+="${flag}"
done

CARGO_ARGS=(build --release -p "${PACKAGE}")
if [[ "${NO_DEFAULT_FEATURES}" -eq 1 ]]; then
    CARGO_ARGS+=(--no-default-features)
fi
if [[ "${#EXTRA_CARGO_ARGS[@]}" -gt 0 ]]; then
    CARGO_ARGS+=("${EXTRA_CARGO_ARGS[@]}")
fi

echo "==> Building path-scrubbed release binary (${PACKAGE})..."
(
    cd "${REPO_ROOT}"
    CARGO_ENCODED_RUSTFLAGS="${ENCODED}" cargo "${CARGO_ARGS[@]}"
)

BIN_PATH="${REPO_ROOT}/target/release/${PACKAGE}"
if [[ ! -f "${BIN_PATH}" && -f "${BIN_PATH}.exe" ]]; then
    BIN_PATH="${BIN_PATH}.exe"
fi

if [[ ! -f "${BIN_PATH}" ]]; then
    echo "WARNING: Expected binary '${BIN_PATH}' not found (e.g. custom --target used); skipping strings audit." >&2
elif ! command -v strings >/dev/null 2>&1; then
    echo "WARNING: 'strings' utility not found in PATH; skipping binary strings audit." >&2
else
    echo "==> Auditing ${BIN_PATH} with strings..."
    BIN_STRINGS="$(strings "${BIN_PATH}")"
    # Allow the runtime bug-reporter sanitizer's own literal prefix strings ("/home/", "/Users/", "C:\Users\")
    # when not followed by a username segment (e.g. "/home/<user>/").
    PATH_HITS="$(printf '%s\n' "${BIN_STRINGS}" | grep -E '(/home/[A-Za-z0-9._-]+/|/Users/[A-Za-z0-9._-]+/|C:\\Users\\[A-Za-z0-9._-]+\\)' || true)"
    USER_HITS=""
    CURRENT_USER="$(id -un 2>/dev/null || echo "${USER:-}")"
    if [[ -n "${CURRENT_USER}" && "${#CURRENT_USER}" -ge 4 ]]; then
        USER_HITS="$(printf '%s\n' "${BIN_STRINGS}" | grep -F "${CURRENT_USER}" || true)"
    fi
    if [[ -n "${PATH_HITS}" || -n "${USER_HITS}" ]]; then
        echo "ERROR: Local path or username leaked into ${BIN_PATH}:" >&2
        printf '%s\n%s\n' "${PATH_HITS}" "${USER_HITS}" | sed '/^$/d' | head -n 20 >&2
        exit 1
    fi
    echo "OK: Zero local user paths or username occurrences found in ${BIN_PATH}."
fi
