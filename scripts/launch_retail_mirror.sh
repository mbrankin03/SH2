#!/usr/bin/env bash
# Launch both `sh2-app --mirror-retail` and retail `sh2pc.exe` (via `sh2-retail-bridge mirror`)
# side-by-side in a single command (`SH2-401`).
#
# Usage:
#   ./scripts/launch_retail_mirror.sh                 # Compare against SH2:EE retail
#   ./scripts/launch_retail_mirror.sh --vanilla       # Compare against pure Vanilla sh2pc.exe
#   ./scripts/launch_retail_mirror.sh --hz 30         # Custom poll rate
#   SH2PC_EXE_PATH=/path/to/sh2pc.exe ./scripts/launch_retail_mirror.sh

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "$SCRIPT_DIR/.." && pwd)"

PORT="47202"
HZ="60"
VANILLA_FLAG=()

while [[ $# -gt 0 ]]; do
    case "$1" in
        --vanilla)
            VANILLA_FLAG=(--vanilla)
            shift
            ;;
        --port)
            PORT="${2:?--port requires a port number}"
            shift 2
            ;;
        --hz)
            HZ="${2:?--hz requires a frequency}"
            shift 2
            ;;
        -h|--help)
            sed -n '2,9p' "$0" | sed 's/^# \{0,1\}//'
            exit 0
            ;;
        *)
            echo "Unknown option: $1" >&2
            exit 2
            ;;
    esac
done

SH2PC_EXE="${SH2PC_EXE_PATH:-$REPO_ROOT/Silent-Hill-2-Restless-Dreams_Win_EN_Full-Rip/Silent Hill 2/sh2pc.exe}"
if [[ ! -f "$SH2PC_EXE" ]]; then
    echo "error: retail sh2pc.exe not found at: $SH2PC_EXE" >&2
    echo "hint: set SH2PC_EXE_PATH=/path/to/sh2pc.exe or symlink Silent-Hill-2-Restless-Dreams_Win_EN_Full-Rip in $REPO_ROOT" >&2
    exit 1
fi

cd "$REPO_ROOT"
echo "Building sh2-app and sh2-retail-bridge (release)..."
cargo build --release -p sh2-app -p sh2-retail-bridge

APP_BIN="$REPO_ROOT/target/release/sh2-app"
BRIDGE_BIN="$REPO_ROOT/target/release/sh2-retail-bridge"

# Ensure no stale mirror processes from a previous run are still holding the UDP port.
pkill -f "sh2-app --mirror-retail=$PORT" 2>/dev/null || true
pkill -f "sh2-retail-bridge mirror" 2>/dev/null || true
sleep 0.2

APP_PID=""
BRIDGE_PID=""
cleanup() {
    for p in "$BRIDGE_PID" "$APP_PID"; do
        if [[ -n "$p" ]] && kill -0 "$p" 2>/dev/null; then
            kill "$p" 2>/dev/null || true
        fi
    done
    wait 2>/dev/null || true
}
trap cleanup EXIT INT TERM

echo "Starting sh2-app --mirror-retail=$PORT (F11: Visual Mode, F12: Retail vs Local Camera)..."
"$APP_BIN" --mirror-retail="$PORT" &
APP_PID=$!

echo "Starting sh2-retail-bridge mirror -> 127.0.0.1:$PORT ($HZ Hz)..."
if pgrep -fi "sh2pc\.exe" >/dev/null 2>&1; then
    echo "Detected running sh2pc.exe — attaching directly (no duplicate Wine launch)."
    "$BRIDGE_BIN" mirror \
        --target "127.0.0.1:$PORT" \
        --hz "$HZ" &
else
    "$BRIDGE_BIN" mirror \
        --target "127.0.0.1:$PORT" \
        --launch "$SH2PC_EXE" \
        --hz "$HZ" \
        "${VANILLA_FLAG[@]}" &
fi
BRIDGE_PID=$!

# Return the terminal cleanly as soon as either sh2-app or sh2pc.exe/bridge exits.
wait -n "$APP_PID" "$BRIDGE_PID" 2>/dev/null || true
