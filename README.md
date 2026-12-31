# automata-gui

Pure-Rust egui desktop client for Automata that consumes the same snapshot/action backend as the TUI and Web clients.

## Status

Pre-1.0 and experimental. The source is public, but the `automata-gui` crate is not published to crates.io. `dev` is the default integration branch and `main` is release-only. Feature and fix PRs target `dev` and are squash-merged; release PRs target `main` from `dev` with a merge commit. GitHub Actions workflows are currently disabled; run the local gates.

## Install and build

Prerequisites are Rust 1.100 and the pinned sibling repositories. From a fresh clone:

```sh
bash scripts/bootstrap-dev.sh
cargo build --locked -p automata-gui
```

`bootstrap-dev.sh` clones the pinned `automata-base` and `automata-daemon` siblings listed in `deps.toml` and installs the commit hook. The binary discovers a running daemon or starts `automatad`; put `automatad` on `PATH` or set `AUTOMATA_DAEMON` to the binary.

## Package layout

| Path                                | Contents                                                                           |
| ----------------------------------- | ---------------------------------------------------------------------------------- |
| `crates/automata-gui`               | `automata-gui` binary, egui library, AccessKit integration and UI document adapter |
| `crates/automata-gui/src/tokens.rs` | Shared `automata-ui` theme token mapping                                           |
| `crates/automata-gui/tests`         | Accessibility, custom pane, terminal and UI document tests                         |
| `tests/gui`                         | Interactive Xvfb and Wayland scripts with recorded screenshots                     |

## Quickstart

```sh
cargo run --locked -p automata-gui -- --workspace ~/project
```

The client connects to a loopback backend, or starts `automatad` when none is listening. Run the client with `--help` for `--backend`, `--port`, `--state-dir` and `--no-start` options.

## Documentation

- Client surfaces and parity matrix: [docs/clients.md](../automata/docs/clients.md)
- Terminal and TUI contracts: [docs/tui.md](../automata/docs/tui.md)
- Architecture and install: [docs/architecture.md](../automata/docs/architecture.md), [docs/install.md](../automata/docs/install.md)
- Change history and roadmap: [CHANGELOG.md](CHANGELOG.md), [ROADMAP.md](ROADMAP.md)

## Contributing

Use Angular commit messages with a DCO `Signed-off-by:` trailer (`git commit -s`), and open PRs against `dev`. See [CONTRIBUTING.md](CONTRIBUTING.md), [GOVERNANCE.md](GOVERNANCE.md) and [CODE_OF_CONDUCT.md](CODE_OF_CONDUCT.md).

Install hooks with `bash scripts/install-hooks.sh`. Run `bash scripts/ci/gates.sh` and `bash scripts/gates/config.sh` before review; a missing tool is exit 2, never green. Interactive GUI scripts in `tests/gui/` need Xvfb, `xdotool`, ImageMagick `import` and built daemon, web and sandbox binaries. GitHub Actions workflows are currently disabled.

## Security

Follow [SECURITY.md](SECURITY.md) to report vulnerabilities; do not open a public issue for an exploitable defect.

## License

Licensed under MIT OR Apache-2.0. See [LICENSE-MIT](LICENSE-MIT) and [LICENSE-APACHE](LICENSE-APACHE).
