#!/usr/bin/env bash
# Configure workstation-local Cargo acceleration (mold + shared sccache) for
# Silent Hill 2 Open Port and all sibling /swarm Git worktrees (SH2-289).
#
# Keeping mold and sccache in ~/.cargo/config.toml instead of the repository's
# .cargo/config.toml ensures Windows, Android NDK, and Linux runners without
# mold/sccache installed continue to build cleanly with zero breakage.
set -euo pipefail

if [ "$(uname -s)" != "Linux" ]; then
  echo "scripts/setup_dev_toolchain.sh is for Linux (x86_64-unknown-linux-gnu) hosts only."
  exit 1
fi

MISSING=()
for tool in clang mold sccache cargo-nextest; do
  if ! command -v "$tool" >/dev/null 2>&1; then
    MISSING+=("$tool")
  fi
done

if [ "${#MISSING[@]}" -gt 0 ]; then
  echo "Missing required tools: ${MISSING[*]}"
  echo "Install them first (e.g. on Arch/CachyOS):"
  echo "  sudo pacman -S --needed clang mold sccache cargo-nextest"
  exit 1
fi

CARGO_CONFIG="${HOME}/.cargo/config.toml"
SCCACHE_CACHE_DIR="${SCCACHE_DIR:-${HOME}/.cache/sccache}"
mkdir -p "${HOME}/.cargo" "${SCCACHE_CACHE_DIR}"

if [ -f "${CARGO_CONFIG}" ] && grep -q "SH2-289" "${CARGO_CONFIG}"; then
  echo "${CARGO_CONFIG} already contains SH2-289 toolchain settings. No changes made."
  exit 0
fi

# Guard against duplicating existing TOML tables (TOML forbids repeated table headers).
if [ -f "${CARGO_CONFIG}" ] && grep -Eq '^[[:space:]]*\[(build|env|target\.x86_64-unknown-linux-gnu)\][[:space:]]*(#.*)?$' "${CARGO_CONFIG}"; then
  echo "Refusing to append to ${CARGO_CONFIG}: it already defines [build], [env], or [target.x86_64-unknown-linux-gnu]."
  echo "Please merge the following settings into your existing sections manually:"
  cat <<EOF

[build]
rustc-wrapper = "sccache"

[env]
SCCACHE_DIR = "${SCCACHE_CACHE_DIR}"
SCCACHE_CACHE_SIZE = "30G"

[target.x86_64-unknown-linux-gnu]
linker = "clang"
rustflags = ["-C", "link-arg=-fuse-ld=mold"]
EOF
  exit 1
fi

if [ -f "${CARGO_CONFIG}" ]; then
  cp "${CARGO_CONFIG}" "${CARGO_CONFIG}.bak.$(date +%Y%m%d%H%M%S)"
  echo "Backed up existing ${CARGO_CONFIG}."
fi

cat >> "${CARGO_CONFIG}" <<EOF

# --- SH2-289: Local Linux fast-link (mold) & cross-worktree cache (sccache) ---
[build]
# sccache caches all ~170 registry dependencies (wgpu, naga, kira, winit, etc.)
# across ~/dev/SH2 and all ~/dev/SH2-worktrees/* while keeping Cargo incremental
# compilation enabled for sub-second local edits.
rustc-wrapper = "sccache"

[env]
SCCACHE_DIR = "${SCCACHE_CACHE_DIR}"
SCCACHE_CACHE_SIZE = "30G"

[target.x86_64-unknown-linux-gnu]
linker = "clang"
rustflags = ["-C", "link-arg=-fuse-ld=mold"]
# --- End SH2-289 ---
EOF

echo "Configured ${CARGO_CONFIG} with mold + shared sccache (${SCCACHE_CACHE_DIR})."
echo "Verify with: sccache --show-stats && cargo nextest --version"
