// SPDX-License-Identifier: MIT OR Apache-2.0
//! Kore Ink's shell (docs/04, docs/10). The GTK pages are built in milestone M4.
#![forbid(unsafe_code)]

use koreink_text::{Text, tr};

fn main() -> std::process::ExitCode {
    let text = Text::from_env();
    eprintln!("{}", tr!(text, "shell-not-built"));
    std::process::ExitCode::FAILURE
}
