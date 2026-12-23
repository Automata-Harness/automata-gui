use std::process::ExitCode;

use std::path::PathBuf;

use automata_ui::server::{BackendOptions, ensure_backend};

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut backend: Option<String> = None;
    let mut workspace: Option<PathBuf> = None;
    let mut port: Option<u16> = None;
    let mut state_dir: Option<PathBuf> = None;
    let mut no_start = false;
    let mut index = 0;
    while index < args.len() {
        match args[index].as_str() {
            "--backend" => {
                index += 1;
                backend = args.get(index).cloned();
            }
            "--workspace" => {
                index += 1;
                workspace = args.get(index).map(PathBuf::from);
            }
            "--port" => {
                index += 1;
                port = args.get(index).and_then(|value| value.parse().ok());
            }
            "--state-dir" => {
                index += 1;
                state_dir = args.get(index).map(PathBuf::from);
            }
            "--no-start" => no_start = true,
            "--help" | "-h" => {
                println!(
                    "usage: automata-gui [--backend URL] [--workspace DIR] [--port N] [--state-dir DIR] [--no-start]"
                );
                return ExitCode::SUCCESS;
            }
            other => {
                eprintln!("automata-gui: unknown argument `{other}`");
                return ExitCode::from(2);
            }
        }
        index += 1;
    }
    let options = BackendOptions {
        backend,
        port,
        workspace,
        state_dir,
        no_start,
        daemon_binary: None,
    };
    let client = match ensure_backend(&options) {
        Ok(client) => client.with_surface("gui"),
        Err(error) => {
            eprintln!("automata-gui: {error}");
            return ExitCode::FAILURE;
        }
    };
    match automata_gui::run(client) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("automata-gui: {error}");
            ExitCode::FAILURE
        }
    }
}
