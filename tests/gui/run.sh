#!/usr/bin/env bash
set -euo pipefail
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
cd "$ROOT"
TARGET="${CARGO_TARGET_DIR:-$ROOT/target}"
export AUTOMATA_TARGET_DIR="$TARGET"
export TARGET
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
    echo "run.sh: automata-web binary missing; set AUTOMATA_WEB" >&2
    exit 2
}
export AUTOMATA_WEB="$WEB"
PORT="$(node -e "const net=require('net');const s=net.createServer();s.listen(0,'127.0.0.1',()=>{console.log(s.address().port);s.close()})")"
mkdir -p tests/gui/artifacts
xvfb-run -a -s "-screen 0 1440x900x24" bash -c '
  set -euo pipefail
  "$AUTOMATA_WEB" --port '"$PORT"' --step-ms 30 >/tmp/automata-gui-backend.log 2>&1 &
  SERVER=$!
  GUI=""
  cleanup() { kill "$SERVER" 2>/dev/null || true; if [ -n "$GUI" ]; then kill "$GUI" 2>/dev/null || true; fi; }
  trap cleanup EXIT
  curl --retry 30 --retry-connrefused --retry-delay 0 -sf http://127.0.0.1:'"$PORT"'/api/health >/dev/null
  env -u WAYLAND_DISPLAY -u NO_COLOR WINIT_UNIX_BACKEND=x11 "$TARGET/debug/automata-gui" --backend http://127.0.0.1:'"$PORT"' >/tmp/automata-gui.log 2>&1 &
  GUI=$!
  WIN="$(timeout 15 xdotool search --sync --onlyvisible --name "^Automata$" | head -1)"
  test -n "$WIN"
  import -window "$WIN" '"$ROOT"'/tests/gui/artifacts/gui-showcase.png
  # Sidebar toggle via session button click.
  xdotool mousemove --window "$WIN" 24 22 click 1
  import -window "$WIN" '"$ROOT"'/tests/gui/artifacts/gui-sidebar-closed.png
  if cmp -s '"$ROOT"'/tests/gui/artifacts/gui-showcase.png '"$ROOT"'/tests/gui/artifacts/gui-sidebar-closed.png; then
    echo "sidebar click did not change the frame"; exit 1
  fi
  # Command palette via Ctrl+K, then Escape.
  xdotool windowfocus --sync "$WIN" || true
  xdotool mousemove --window "$WIN" 600 300 click 1
  xdotool key ctrl+k
  import -window "$WIN" '"$ROOT"'/tests/gui/artifacts/gui-palette.png
  if cmp -s '"$ROOT"'/tests/gui/artifacts/gui-sidebar-closed.png '"$ROOT"'/tests/gui/artifacts/gui-palette.png; then
    echo "ctrl+k did not open the command palette"; exit 1
  fi
  xdotool windowfocus --sync "$WIN" 2>/dev/null || true
  xdotool key Escape
  import -window "$WIN" '"$ROOT"'/tests/gui/artifacts/gui-palette-closed.png
  # Help via F1 then Escape.
  for attempt in 1 2 3; do
    xdotool windowfocus --sync "$WIN" 2>/dev/null || true
    xdotool mousemove --window "$WIN" 600 300 click 1
    xdotool key --clearmodifiers F1
    import -window "$WIN" '"$ROOT"'/tests/gui/artifacts/gui-help.png
    if ! cmp -s '"$ROOT"'/tests/gui/artifacts/gui-palette-closed.png '"$ROOT"'/tests/gui/artifacts/gui-help.png; then break; fi
  done
  if cmp -s '"$ROOT"'/tests/gui/artifacts/gui-palette-closed.png '"$ROOT"'/tests/gui/artifacts/gui-help.png; then
    echo "F1 did not open help"; exit 1
  fi
  xdotool windowfocus --sync "$WIN" 2>/dev/null || true
  xdotool key Escape
  test -s '"$ROOT"'/tests/gui/artifacts/gui-showcase.png
  echo "gui-window=$WIN screenshots=$(ls '"$ROOT"'/tests/gui/artifacts/gui-*.png | wc -l)"
'
