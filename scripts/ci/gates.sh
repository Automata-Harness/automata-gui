#!/usr/bin/env bash
set -euo pipefail
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
cd "$ROOT"
# The web backend embeds generated frontend files; build the sibling web bundle first.
WEB_BUILD="$ROOT/../replen-ui-web/scripts/build-web.sh"
if [ -x "$WEB_BUILD" ]; then
    bash "$WEB_BUILD"
fi
sh scripts/gates/shell_lint.sh
bash scripts/gates/format.sh
python3 scripts/gates/rust_deps.py
command -v cargo >/dev/null || {
    echo "gates: cargo missing" >&2
    exit 2
}
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --all-features --locked -- -D warnings
RUSTDOCFLAGS="-Dwarnings" cargo doc --workspace --no-deps --all-features --locked
cargo test --workspace --locked
