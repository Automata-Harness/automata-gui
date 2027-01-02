# replen-gui

Pure-Rust egui desktop client for Replen that consumes the same snapshot/action
backend as the TUI and Web clients. The binary is a thin wrapper around the
`replen-gui-lib` library and the `replen-base` startup helpers.

## Status

Pre-1.0 and experimental. The source is public, but the `replen-gui` package is
not published to crates.io. `dev` is the default integration branch and `main`
is release-only. Feature and fix PRs target `dev` and are squash-merged;
release PRs target `main` from `dev` with a merge commit. GitHub Actions
workflows are currently disabled; run the local gates.

## Install and build

Prerequisites are Rust 1.100 and sibling checkouts of `replen-base`,
`replen-gui-lib`, `replen-daemon` and `replend` next to this repository:

    ../replen-base
    ../replen-daemon
    ../replen-gui-lib
    ../replend

From a fresh clone:

```sh
bash scripts/bootstrap-dev.sh
cargo build --locked --bin replen-gui
```

`bootstrap-dev.sh` checks out the pinned sibling repositories listed in
`deps.toml` and installs the commit hook. The binary discovers a running daemon
or starts `replend`; a checkout `cargo run` builds or updates the sibling
daemon with the same profile automatically. An installed binary never
auto-builds; set `REPLEN_NO_AUTOBUILD=1` to disable checkout auto-build, put
`replend` on `PATH`, or set `REPLEN_DAEMON` to the binary.

## Package layout

| Path          | Contents                                                                 |
| ------------- | ------------------------------------------------------------------------ |
| `src/main.rs` | CLI flags, backend auto-start, headless `--help` and `replen_gui_lib::run` |
| `tests/gui`   | Interactive Xvfb and Wayland scripts with recorded screenshots           |

The egui application, AccessKit integration, shared theme token mapping and UI
document adapter live in the sibling `replen-gui-lib` repository.

## Quickstart

```sh
cargo run --locked --bin replen-gui -- --workspace ~/project
```

The client connects to a loopback backend, or starts `replend` when none is
listening. Run the client with `--help` for `--backend`, `--port`,
`--state-dir` and `--no-start` options.

## Documentation

- Client surfaces and parity matrix: [docs/clients.md](../replen-base/docs/clients.md)
- Terminal and TUI contracts: [docs/tui.md](../replen-base/docs/tui.md)
- Architecture and install: [docs/architecture.md](../replen-base/docs/architecture.md), [docs/install.md](../replen-base/docs/install.md)
- Change history and roadmap: [CHANGELOG.md](CHANGELOG.md), [ROADMAP.md](ROADMAP.md)

## Contributing

Use Angular commit messages with a DCO `Signed-off-by:` trailer (`git commit -s`), and open PRs against `dev`. See [CONTRIBUTING.md](CONTRIBUTING.md), [GOVERNANCE.md](GOVERNANCE.md) and [CODE_OF_CONDUCT.md](CODE_OF_CONDUCT.md).

Install hooks with `bash scripts/install-hooks.sh`. Run `bash scripts/ci/gates.sh` and `bash scripts/gates/config.sh` before review; a missing tool is exit 2, never green. Interactive GUI scripts in `tests/gui/` need Xvfb, `xdotool`, ImageMagick `import` and built daemon, web and sandbox binaries. GitHub Actions workflows are currently disabled.

## Security

Follow [SECURITY.md](SECURITY.md) to report vulnerabilities; do not open a public issue for an exploitable defect.

## License

Licensed under MIT OR Apache-2.0. See [LICENSE-MIT](LICENSE-MIT) and [LICENSE-APACHE](LICENSE-APACHE).
