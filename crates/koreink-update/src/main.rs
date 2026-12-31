// SPDX-License-Identifier: MIT OR Apache-2.0
//! The root helper that installs a Kore Ink update (D82). Started by the shell as
//!
//! ```sh
//! pkexec /usr/libexec/koreink/koreink-update install < koreink-update-….tar
//! ```
//!
//! polkit decides who may run it (`org.koreink.update.install`). It reads the update file from
//! standard input, so it never opens a path the person chose, unpacks it into a folder only root
//! can write, checks everything as `koreink_update::check` says, installs, and prints one line per
//! stage on standard output (`koreink_update::Said`). What apk or apt print goes to standard
//! error. It runs only while an update is installed, and never in the background (docs/08).

#![forbid(unsafe_code)]

use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use koreink_update::{Problem, Real, Said, Stage, System as _};

/// Held while an update is installed; `/run` is emptied when the device starts.
const LOCK: &str = "/run/koreink-update.lock"; // text-check: not for people (a path)
/// Where updates are unpacked.
const CACHE: &str = "/var/cache/koreink"; // text-check: not for people (a path)
const STEM: &str = "update"; // text-check: not for people (a folder name)

fn say(s: &Said) {
    let mut out = std::io::stdout().lock();
    let _ = writeln!(out, "{}", s.line());
    let _ = out.flush();
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.iter().map(String::as_str).ne(["install"]) {
        eprintln!("usage: koreink-update install < UPDATE.tar"); // text-check: not for people (usage)
        return ExitCode::from(2);
    }
    if !rustix::process::geteuid().is_root() {
        say(&Said::Failed(Problem::NotAllowed));
        return ExitCode::FAILURE;
    }
    // Another update at the same time would mix two package managers' runs.
    if std::fs::create_dir(LOCK).is_err() {
        say(&Said::Failed(Problem::Busy));
        return ExitCode::FAILURE;
    }
    let got = install();
    let _ = std::fs::remove_dir(LOCK);
    match got {
        Ok(version) => {
            say(&Said::Done(version));
            ExitCode::SUCCESS
        }
        Err(p) => {
            say(&Said::Failed(p));
            ExitCode::FAILURE
        }
    }
}

fn install() -> Result<String, Problem> {
    say(&Said::Stage(Stage::Checking));
    let cache = Path::new(CACHE);
    std::fs::create_dir_all(cache).map_err(|_| Problem::Unreadable)?;
    clear_old(cache);
    let dir = koreink_update::private_dir(cache, STEM)?;
    let got = unpack_and_install(&dir);
    let _ = std::fs::remove_dir_all(&dir);
    got
}

fn unpack_and_install(dir: &Path) -> Result<String, Problem> {
    let unpacked = dir.join("files"); // text-check: not for people (a folder name)
    let scratch = dir.join("check"); // text-check: not for people (a folder name)
    for d in [&unpacked, &scratch] {
        std::fs::create_dir(d).map_err(|_| Problem::Unreadable)?;
    }
    let stdin = std::io::stdin().lock();
    // A zip update is copied here first, in the folder only root can write (D89).
    let spill = dir.join("update.zip"); // text-check: not for people (a file name)
    let contents =
        koreink_update::read_stream(std::io::BufReader::new(stdin), &spill, Some(&unpacked))?;
    let sys = Real::new();
    let keys = koreink_update::keys_for(sys.kind());
    let plan = koreink_update::check(&contents, &keys, &scratch, &sys)?;
    say(&Said::Stage(Stage::Installing));
    koreink_update::install(&plan, &unpacked)?;
    keep(&contents, &plan, &unpacked);
    Ok(plan.version)
}

/// Keep an update of Kore Ink itself, so the device can go back to it (D101, docs/23). An update
/// of Kore Ink Reader alone is not kept. Failing to keep it does not undo the update.
fn keep(contents: &koreink_update::Contents, plan: &koreink_update::Plan, unpacked: &Path) {
    let main = plan
        .steps
        .iter()
        .find(|s| s.name == koreink_update::MAIN_PACKAGE);
    let Some(main) = main else {
        return;
    };
    let dir = Path::new(koreink_update::kept::DIR);
    // The cache and the kept versions are both in /var, so the folder is moved, not copied.
    let kept = koreink_update::save_folder(contents, unpacked)
        .and_then(|()| koreink_update::kept::keep(dir, &main.to, unpacked));
    if let Err(e) = kept {
        eprintln!("could not keep version {} to go back to: {e}", main.to); // text-check: not for people (log)
    }
}

/// Remove folders left by an update that stopped, such as when the power went.
fn clear_old(cache: &Path) {
    let Ok(entries) = std::fs::read_dir(cache) else {
        return;
    };
    let old: Vec<PathBuf> = entries
        .flatten()
        .filter(|e| {
            e.file_name()
                .to_str()
                .is_some_and(|n| n.starts_with(&format!("{STEM}-"))) // text-check: not for people (a folder name)
        })
        .map(|e| e.path())
        .collect();
    for p in old {
        let _ = std::fs::remove_dir_all(p);
    }
}
