#!/usr/bin/env bash
set -euo pipefail
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
cd "$ROOT"
if [ -z "${WAYLAND_DISPLAY:-}" ]; then
    echo "wayland gui test skipped: WAYLAND_DISPLAY is unset"
    exit 0
fi
TARGET="${CARGO_TARGET_DIR:-$ROOT/target}"
cargo build -q -p automata-gui
WEB="${AUTOMATA_WEB:-$TARGET/debug/automata-web}"
if [ ! -x "$WEB" ]; then
    for manifest in "$ROOT/../automata-daemon/Cargo.toml" "$ROOT/components/daemon/Cargo.toml" "$ROOT/../daemon/Cargo.toml"; do
        if [ -f "$manifest" ]; then
            CARGO_TARGET_DIR="$TARGET" cargo build -q --manifest-path "$manifest" -p automata-web
            break
        fi
    done
fi
[ -x "$WEB" ] || {
    echo "wayland.sh: automata-web binary missing; set AUTOMATA_WEB" >&2
    exit 2
}
PORT="$(node -e "const net=require('net');const s=net.createServer();s.listen(0,'127.0.0.1',()=>{console.log(s.address().port);s.close()})")"
mkdir -p tests/gui/artifacts
"$WEB" --port "$PORT" --step-ms 30 >/tmp/automata-wayland-backend.log 2>&1 &
SERVER=$!
GUI=""
cleanup() {
    kill "$SERVER" 2>/dev/null || true
    if [ -n "$GUI" ]; then kill "$GUI" 2>/dev/null || true; fi
}
trap cleanup EXIT
curl --retry 30 --retry-connrefused --retry-delay 0 -sf "http://127.0.0.1:$PORT/api/health" >/dev/null
env -u WINIT_UNIX_BACKEND -u NO_COLOR "$TARGET/debug/automata-gui" --backend "http://127.0.0.1:$PORT" >/tmp/automata-wayland-gui.log 2>&1 &
GUI=$!
# Bounded wait: either the process exits early (failure) or stays alive for the timeout.
timeout 3 tail --pid="$GUI" -f /dev/null || true
if ! kill -0 "$GUI" 2>/dev/null; then
    echo "native Wayland GUI exited early"
    cat /tmp/automata-wayland-gui.log
    exit 1
fi
grim tests/gui/artifacts/gui-wayland.png
test -s tests/gui/artifacts/gui-wayland.png
echo "wayland gui alive, screenshot-bytes=$(stat -c%s tests/gui/artifacts/gui-wayland.png)"
