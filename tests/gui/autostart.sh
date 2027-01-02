#!/usr/bin/env bash
set -euo pipefail
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
cd "$ROOT"
TARGET="${CARGO_TARGET_DIR:-$ROOT/target}"
cargo build -q -p replen-gui
BASE_PYTHON="${REPLEN_PYTHON_PATH:-}"
if [ -z "$BASE_PYTHON" ]; then
    for candidate in "$ROOT/../replen-base/python" "$ROOT/components/replen-base/python" "$ROOT/../base/python" "$ROOT/components/base/python" "$ROOT/python"; do
        if [ -f "$candidate/replen_runtime/__init__.py" ]; then
            BASE_PYTHON="$candidate"
            break
        fi
    done
fi
[ -n "$BASE_PYTHON" ] || {
    echo "autostart.sh: Base python runtime missing; set REPLEN_PYTHON_PATH" >&2
    exit 2
}
DAEMON="${REPLEN_DAEMON:-$TARGET/debug/replend}"
SANDBOX="${REPLEN_SANDBOX_EXEC:-$TARGET/debug/replen-sandbox-exec}"
if [ ! -x "$DAEMON" ]; then
    for manifest in "$ROOT/../replend/Cargo.toml" "$ROOT/components/replend/Cargo.toml"; do
        if [ -f "$manifest" ]; then
            CARGO_TARGET_DIR="$TARGET" cargo build -q --manifest-path "$manifest" -p replend
            break
        fi
    done
fi
if [ ! -x "$SANDBOX" ]; then
    for manifest in "$ROOT/../replen-sandbox-exec/Cargo.toml" "$ROOT/components/replen-sandbox-exec/Cargo.toml"; do
        if [ -f "$manifest" ]; then
            CARGO_TARGET_DIR="$TARGET" cargo build -q --manifest-path "$manifest" -p replen-sandbox-exec
            break
        fi
    done
fi
[ -x "$DAEMON" ] && [ -x "$SANDBOX" ] || {
    echo "autostart.sh: daemon binaries missing; set REPLEN_DAEMON/REPLEN_SANDBOX_EXEC" >&2
    exit 2
}
export REPLEN_TARGET_DIR="$TARGET" REPLEN_PYTHON_PATH="$BASE_PYTHON" REPLEN_DAEMON="$DAEMON" REPLEN_SANDBOX_EXEC="$SANDBOX"
PORT="$(node -e "const s=require('net').createServer();s.listen(0,'127.0.0.1',()=>{console.log(s.address().port);s.close()})")"
STATE="$(mktemp -d /tmp/opencode/replen-gui-auto-state-XXXXXX)"
WS="$(mktemp -d /tmp/opencode/replen-gui-auto-ws-XXXXXX)"
DPID=""
cleanup() {
    if [ -z "$DPID" ] && [ -f "$STATE/server.json" ]; then
        DPID="$(python3 -c "import json;print(json.load(open('$STATE/server.json'))['pid'])" 2>/dev/null || true)"
    fi
    if [ -n "$DPID" ]; then kill "$DPID" 2>/dev/null || true; fi
    rm -rf "$STATE" "$WS"
}
trap cleanup EXIT
mkdir -p tests/gui/artifacts
xvfb-run -a -s "-screen 0 1440x900x24" bash -c '
  set -euo pipefail
  export REPLEN_STATE_DIR="'"$STATE"'"
  export REPLEN_PORT="'"$PORT"'"
  export REPLEN_WORKSPACE="'"$WS"'"
  export REPLEN_PYTHON_PATH="'"$REPLEN_PYTHON_PATH"'"
  export REPLEN_SANDBOX_EXEC="'"$REPLEN_SANDBOX_EXEC"'"
  export REPLEN_DAEMON="'"$REPLEN_DAEMON"'"
  unset REPLEN_BACKEND REPLEN_NO_START
  env -u WAYLAND_DISPLAY -u NO_COLOR WINIT_UNIX_BACKEND=x11 "'"$REPLEN_TARGET_DIR"'/debug/replen-gui" >/tmp/replen-gui-autostart.log 2>&1 &
  GUI=$!
  trap "kill $GUI 2>/dev/null || true" EXIT
  WIN="$(timeout 20 xdotool search --sync --onlyvisible --name "^Replen$" | head -1)"
  test -n "$WIN"
  import -window "$WIN" "'"$ROOT"'/tests/gui/artifacts/gui-autostart.png"
  test -s "'"$ROOT"'/tests/gui/artifacts/gui-autostart.png"
  echo "gui-autostart-window=$WIN"
'
test -f "$STATE/server.json"
DPID="$(python3 -c "import json;print(json.load(open('$STATE/server.json'))['pid'])")"
URL="$(python3 -c "import json;print(json.load(open('$STATE/server.json'))['url'])")"
test "$URL" = "http://127.0.0.1:$PORT"
health=$(curl -fsS "$URL/api/health")
case "$health" in
*'"service":"replen-web"'*) ;;
*)
    echo "autostart: health endpoint did not identify replen-web" >&2
    exit 1
    ;;
esac
echo "gui-autostart-daemon=$DPID url=$URL screenshot-bytes=$(stat -c%s tests/gui/artifacts/gui-autostart.png)"
