# replen-gui - project facts

Read `~/workspace/replen/AGENTS.md` first; global policy is
`~/.config/opencode/AGENTS.md`.

Native GUI. Gate runs the sibling web build when present, then cargo checks. Interactive tests `tests/gui/{run,autostart,wayland}.sh` need Xvfb, xdotool, ImageMagick and built daemon/web/sandbox binaries.

Checkout `cargo run --release --bin replen-gui` builds the local path crates
and sibling `replend` automatically; `REPLEN_NO_AUTOBUILD=1` disables this.

Commit with Angular + DCO as in the workspace policy. Keep secrets, runtime
state, caches and built binaries out of git.
