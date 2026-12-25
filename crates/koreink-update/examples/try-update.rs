// SPDX-License-Identifier: MIT OR Apache-2.0
//! Does what Settings > About > Update Kore Ink does, from a terminal, to test an update file on
//! a device: `cargo run -p koreink-update --example try-update -- FILE [install]`.

use std::path::PathBuf;

fn main() {
    let mut args = std::env::args_os().skip(1);
    let Some(file) = args.next().map(PathBuf::from) else {
        eprintln!("usage: try-update FILE [install]");
        std::process::exit(2);
    };
    let install = args.next().is_some_and(|a| a == "install");
    let runtime = std::env::temp_dir();
    match koreink_update::preview(&file, &runtime) {
        Ok(plan) => {
            println!("update {}", plan.version);
            for s in &plan.steps {
                println!("  {} {} -> {} ({} bytes)", s.name, s.from, s.to, s.bytes);
            }
        }
        Err(p) => {
            println!("refused: {p}");
            if !install {
                std::process::exit(1);
            }
        }
    }
    if install {
        let got = koreink_update::run_helper(&file, |s| println!("helper: {}", s.line()));
        println!("result: {got:?}");
        std::process::exit(i32::from(got.is_err()));
    }
}
