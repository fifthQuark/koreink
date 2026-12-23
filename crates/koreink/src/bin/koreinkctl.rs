// SPDX-License-Identifier: MIT OR Apache-2.0
//! `koreinkctl`, the command-line control program (docs/01). Commands for the compositor come with
//! it in milestone M2.

use std::process::ExitCode;

use koreink_text::{Text, tr};

fn main() -> ExitCode {
    let text = Text::from_env();
    let mut args = std::env::args().skip(1);
    match args.next().as_deref() {
        Some("--help" | "-h") => {
            println!("{}", tr!(text, "ctl-help"));
            ExitCode::SUCCESS
        }
        Some("--version") => {
            println!("{}", tr!(text, "ctl-version", version = koreink::VERSION));
            ExitCode::SUCCESS
        }
        None => {
            eprintln!("{}", tr!(text, "ctl-no-command"));
            ExitCode::from(2)
        }
        Some(command) => {
            eprintln!("{}", tr!(text, "ctl-unknown-command", command = command));
            ExitCode::from(2)
        }
    }
}
