//! Rust hot-path replacement for the carbon-native TS CLI.
//!
//! Cache-HIT runs are pure Rust (~10–15 ms wall). Cache-MISS runs shell out
//! to `bun cli/src/index.ts <args>` for the actual bundling pipeline (Babel +
//! preset-solid + bun.build), so this binary stays small and the heavy
//! pipeline keeps its single source of truth.

mod cache;
mod commands;
mod config;
mod log;
mod paths;
mod spawn;

use std::process::ExitCode;

const HELP: &str = include_str!("help.txt");

fn print_help() {
    print!("{}", HELP);
}

fn main() -> ExitCode {
    let argv: Vec<String> = std::env::args().collect();
    let cmd = argv.get(1).cloned();
    let rest: Vec<String> = argv.iter().skip(2).cloned().collect();

    let result: anyhow::Result<i32> = match cmd.as_deref() {
        Some("run") => commands::run::run(&rest),
        Some("build") => commands::build::run(&rest),
        Some("dev") => commands::dev::run(&rest),
        Some("init") | Some("new") => commands::init::run(&rest),
        Some("plugin") => commands::plugin::run(&rest),
        Some("create") => commands::create::run(&rest),
        Some("refresh-extension") | Some("refresh-ext") => {
            commands::refresh_extension::run(&rest)
        }
        None | Some("help") | Some("--help") | Some("-h") => {
            print_help();
            Ok(0)
        }
        Some("--version") | Some("-v") => {
            println!("carbon {} (rust)", env!("CARGO_PKG_VERSION"));
            Ok(0)
        }
        Some(unknown) => {
            log::error(format!("unknown command: {}", log::red(unknown)));
            print_help();
            Ok(1)
        }
    };

    match result {
        Ok(code) => ExitCode::from(code as u8),
        Err(e) => {
            log::error(format!("{}", e));
            ExitCode::from(1)
        }
    }
}
