# replen-gui - project facts

Read `~/workspace/replen/AGENTS.md` first; global policy is
`~/.config/opencode/AGENTS.md`.

Thin native GUI binary package. The egui library, AccessKit integration and UI
document adapter live in the sibling `replen-gui-lib` repository; this package
builds the `replen-gui` binary against `replen-base` (`ui` feature) and
`replen-gui-lib`.

Gate runs the sibling web build when present, then cargo checks. Interactive
tests `tests/gui/{run,autostart,wayland}.sh` need Xvfb, xdotool, ImageMagick
and built replen-web/replend/sandbox binaries.

Checkout `cargo run --release --bin replen-gui` builds the local path crates
and sibling `replend` automatically; `REPLEN_NO_AUTOBUILD=1` disables this.

Commit with Angular + DCO as in the workspace policy. Keep secrets, runtime
state, caches and built binaries out of git.
