// SPDX-License-Identifier: MIT OR Apache-2.0
//! `koreink`, the compositor. Milestone M2 builds it; for now it only answers `--version`.

use std::process::ExitCode;

use koreink_text::{Text, tr};

fn main() -> ExitCode {
    let text = Text::from_env();
    if std::env::args().nth(1).as_deref() == Some("--version") {
        println!(
            "{}",
            tr!(text, "compositor-version", version = koreink::VERSION)
        );
        return ExitCode::SUCCESS;
    }
    eprintln!("{}", tr!(text, "compositor-not-built"));
    ExitCode::FAILURE
}
