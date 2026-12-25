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
PORT2="$(node -e "const net=require('net');const s=net.createServer();s.listen(0,'127.0.0.1',()=>{console.log(s.address().port);s.close()})")"
xvfb-run -a -s "-screen 0 1440x900x24" bash -c '
  set -euo pipefail
  "$AUTOMATA_WEB" --port '"$PORT2"' --step-ms 30 >/tmp/automata-gui-backend-matrix.log 2>&1 &
  SERVER=$!
  GUI=""
  cleanup() { kill "$SERVER" 2>/dev/null || true; if [ -n "$GUI" ]; then kill "$GUI" 2>/dev/null || true; fi; }
  trap cleanup EXIT
  curl --retry 30 --retry-connrefused --retry-delay 0 -sf http://127.0.0.1:'"$PORT2"'/api/health >/dev/null
  curl -sf -X POST -H "Content-Type: application/json" -H "X-Automata-UI: 1" -d "{\"type\":\"reset\",\"scenario\":\"terminal\"}" http://127.0.0.1:'"$PORT2"'/api/action >/dev/null
  start_gui() {
    env -u WAYLAND_DISPLAY -u NO_COLOR WINIT_UNIX_BACKEND=x11 "$@" "'"$TARGET"'/debug/automata-gui" --backend http://127.0.0.1:'"$PORT2"' >/tmp/automata-gui-matrix.log 2>&1 &
    GUI=$!
    WIN="$(timeout 15 xdotool search --sync --onlyvisible --name "^Automata$" | head -1)"
    test -n "$WIN"
  }
  stop_gui() {
    kill "$GUI" 2>/dev/null || true
    wait "$GUI" 2>/dev/null || true
    GUI=""
  }
  start_gui AUTOMATA_GUI_THEME=ayu-dark
  import -window "$WIN" "'"$ROOT"'/tests/gui/artifacts/gui-terminal-owner.png"
  xdotool windowsize "$WIN" 1024 700
  import -window "$WIN" "'"$ROOT"'/tests/gui/artifacts/gui-1024x700.png"
  xdotool windowsize "$WIN" 800 600
  import -window "$WIN" "'"$ROOT"'/tests/gui/artifacts/gui-800x600.png"
  xdotool windowsize "$WIN" 1280 800
  stop_gui
  start_gui AUTOMATA_GUI_THEME=ayu-light
  import -window "$WIN" "'"$ROOT"'/tests/gui/artifacts/gui-theme-ayu-light.png"
  stop_gui
  start_gui AUTOMATA_GUI_THEME=ayu-light AUTOMATA_REDUCED_MOTION=1 AUTOMATA_GUI_OBSERVER=1
  import -window "$WIN" "'"$ROOT"'/tests/gui/artifacts/gui-observer-reduced-motion.png"
  stop_gui
  start_gui WINIT_X11_SCALE_FACTOR=1.5 AUTOMATA_GUI_THEME=ayu-dark
  import -window "$WIN" "'"$ROOT"'/tests/gui/artifacts/gui-dpi-1.5.png"
  stop_gui
  test -s '"$ROOT"'/tests/gui/artifacts/gui-terminal-owner.png
  test -s '"$ROOT"'/tests/gui/artifacts/gui-1024x700.png
  test -s '"$ROOT"'/tests/gui/artifacts/gui-800x600.png
  test -s '"$ROOT"'/tests/gui/artifacts/gui-theme-ayu-light.png
  test -s '"$ROOT"'/tests/gui/artifacts/gui-observer-reduced-motion.png
  test -s '"$ROOT"'/tests/gui/artifacts/gui-dpi-1.5.png
  echo "gui-matrix screenshots=$(ls '"$ROOT"'/tests/gui/artifacts/gui-*.png | wc -l)"
'
