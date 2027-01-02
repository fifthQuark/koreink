// SPDX-License-Identifier: MIT OR Apache-2.0
//! The root helper that installs Kore Ink updates (D82) and whole-system updates (D111).
//! Started by the shell as
//!
//! ```sh
//! pkexec /usr/libexec/koreink/koreink-update install < koreink-update-….tar
//! pkexec /usr/libexec/koreink/koreink-update system look
//! pkexec /usr/libexec/koreink/koreink-update system install
//! pkexec /usr/libexec/koreink/koreink-update system resume
//! ```
//!
//! and as root with `system resume` by the start-time service, before the session starts.
//!
//! polkit decides who may run it (`org.koreink.update.install`). `install` reads the update file
//! from standard input, so it never opens a path the person chose, unpacks it into a folder only
//! root can write, checks everything as `koreink_update::check` says, and installs. `system`
//! updates the whole system from the distribution's own signed packages, as
//! `koreink_update::system` describes. It prints one line per stage on standard output
//! (`koreink_update::Said`); what apk or apt print goes to standard error. It runs only while an
//! update is looked for or installed, and never in the background (docs/08).
//!
//! Before anything is replaced it writes a journal. If the power goes, `system resume` finishes
//! the update from the packages already on the device, and every other command does that first.

#![forbid(unsafe_code)]

use std::io::{BufRead as _, Write as _};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use koreink_update::system::{self, Journal, Journaled, Plan, Rule};
use koreink_update::{Kind, Problem, Real, Said, Stage, System as _};

/// Locked while the helper runs. A lock on an open file, so that it goes away with the helper
/// however it stops, power cut or not.
const LOCK: &str = "/run/koreink-update.flock"; // text-check: not for people (a path)
/// Where update files are unpacked.
const CACHE: &str = "/var/cache/koreink"; // text-check: not for people (a path)
const STEM: &str = "update"; // text-check: not for people (a folder name)

fn say(s: &Said) {
    let mut out = std::io::stdout().lock();
    let _ = writeln!(out, "{}", s.line());
    let _ = out.flush();
}

/// What the helper was asked to do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Asked {
    File,
    Look,
    Upgrade,
    Resume,
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let asked = match args.as_slice() {
        ["install"] => Asked::File,
        ["system", "look"] => Asked::Look,
        ["system", "install"] => Asked::Upgrade,
        ["system", "resume"] => Asked::Resume,
        _ => {
            eprintln!("usage: koreink-update install < UPDATE.tar | system look|install|resume"); // text-check: not for people (usage)
            return ExitCode::from(2);
        }
    };
    if !rustix::process::geteuid().is_root() {
        say(&Said::Failed(Problem::NotAllowed));
        return ExitCode::FAILURE;
    }
    // Another update at the same time would mix two package managers' runs.
    let lock = std::fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(LOCK);
    let locked = lock.as_ref().is_ok_and(|f| {
        rustix::fs::flock(f, rustix::fs::FlockOperation::NonBlockingLockExclusive).is_ok()
    });
    if !locked {
        say(&Said::Failed(Problem::Busy));
        return ExitCode::FAILURE;
    }
    let got = run(asked);
    drop(lock);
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

fn run(asked: Asked) -> Result<String, Problem> {
    let kind = Real::new().kind().ok_or(Problem::WrongSystem)?;
    let journal = Path::new(system::JOURNAL);
    // Whatever was asked, a stopped update is finished first.
    let finished = finish(kind, journal)?;
    match asked {
        Asked::Resume => Ok(if finished { "finished" } else { "nothing" }.to_owned()), // text-check: not for people (protocol)
        Asked::File => install_file(kind, journal),
        Asked::Look => look(kind),
        Asked::Upgrade => upgrade(kind, journal),
    }
}

fn plan(kind: Kind) -> Plan {
    Plan {
        kind,
        cache: PathBuf::from(system::CACHE),
    }
}

/// Says each progress line, once per percent.
fn progress_teller() -> impl FnMut(&str) {
    let mut last = None;
    move |line| {
        if let Some(n) = system::progress(line)
            && last != Some(n)
        {
            last = Some(n);
            say(&Said::Progress(n));
        }
    }
}

/// Says each percent of a whole made of several steps, once.
fn percent_teller() -> impl FnMut(u8) {
    let mut last = None;
    move |n| {
        if last != Some(n) {
            last = Some(n);
            say(&Said::Progress(n));
        }
    }
}

/// Finish an update that the journal says was stopped. True when there was one.
fn finish(kind: Kind, journal: &Path) -> Result<bool, Problem> {
    let Some(j) = Journal::read(journal)? else {
        return Ok(false);
    };
    if j.kind != kind {
        return Err(Problem::WrongSystem);
    }
    say(&Said::Stage(Stage::Finishing));
    let p = match &j.what {
        Journaled::System(dir) => Plan {
            kind,
            cache: dir.clone(),
        },
        Journaled::File(..) => plan(kind),
    };
    // The package manager's own repair first. It may fail where there is nothing to repair, and
    // the install below says whether all is well.
    let reinstall = match p.states() {
        Some(cmd) => {
            let mut states = String::new();
            system::run(&cmd, |l| {
                states.push_str(l);
                states.push('\n');
            });
            let cache = match &j.what {
                Journaled::System(dir) => dir.clone(),
                Journaled::File(dir, _) => dir.clone(),
            };
            system::must_reinstall(&states, &cache)
        }
        None => Vec::new(),
    };
    for c in p.repair(&reinstall) {
        let _ = system::run(&c, |_| {});
    }
    let (ok, lines) = match &j.what {
        Journaled::System(_) => system::run_steps_kept(&p.install(), percent_teller()),
        Journaled::File(dir, files) => {
            system::run_kept(&p.install_files(dir, files), progress_teller())
        }
    };
    if !ok {
        return Err(failed(kind, &lines));
    }
    system::clear_journal(journal);
    match &j.what {
        Journaled::System(dir) => clear_folder(dir),
        Journaled::File(dir, _) => {
            // The `update-…` folder that holds `files`.
            if let Some(parent) = dir.parent().filter(|d| d.starts_with(CACHE)) {
                let _ = std::fs::remove_dir_all(parent);
            }
        }
    }
    Ok(true)
}

/// Read the package lists again and say what an upgrade would change.
fn look(kind: Kind) -> Result<String, Problem> {
    say(&Said::Stage(Stage::Looking));
    let p = plan(kind);
    std::fs::create_dir_all(&p.cache).map_err(|e| koreink_update::write_problem(&e))?;
    if !system::run(&p.refresh(), |_| {}) {
        return Err(Problem::Offline);
    }
    let changes = simulate(&p)?;
    for c in &changes {
        say(&Said::Change(c.clone()));
    }
    Ok(changes.len().to_string())
}

/// The package manager failed: say its reason, then `install-failed`.
fn failed(kind: Kind, lines: &[String]) -> Problem {
    if let Some((package, why)) = system::failure(kind, lines) {
        say(&Said::Why(package, why));
    }
    Problem::InstallFailed
}

fn simulate(p: &Plan) -> Result<Vec<system::Change>, Problem> {
    let mut out = String::new();
    let (ok, lines) = system::run_kept(&p.simulate(), |l| {
        out.push_str(l);
        out.push('\n');
    });
    if !ok {
        return Err(failed(p.kind, &lines));
    }
    Ok(match p.kind {
        Kind::Apk => system::apk_upgradable(&out),
        Kind::Deb => system::apt_changes(&out),
    })
}

fn charge() -> Result<(), Problem> {
    system::check_charge(
        Rule::read(Path::new("/")),
        system::read_charge(Path::new(system::SUPPLY_DIR)),
    )
}

/// Download, wait for the shell's `go`, then install with the network off.
fn upgrade(kind: Kind, journal: &Path) -> Result<String, Problem> {
    charge()?;
    let p = plan(kind);
    std::fs::create_dir_all(&p.cache).map_err(|e| koreink_update::write_problem(&e))?;
    say(&Said::Stage(Stage::Looking));
    if !system::run(&p.refresh(), |_| {}) {
        return Err(Problem::Offline);
    }
    let changes = simulate(&p)?;
    if changes.is_empty() {
        return Err(Problem::NothingNew);
    }
    say(&Said::Stage(Stage::Downloading));
    if !system::run(&p.download(), progress_teller()) {
        // What was downloaded stays, for the next try.
        return Err(if free(&p.cache).is_some_and(|f| f < 1 << 20) {
            Problem::NoSpace
        } else {
            Problem::Offline
        });
    }
    // Room to unpack: twice what was downloaded, as for an update file (D82).
    let size = system::folder_size(&p.cache);
    if free(Path::new("/")).is_some_and(|f| f < size.saturating_mul(2)) {
        return Err(Problem::NoSpace);
    }
    say(&Said::Stage(Stage::Ready));
    let mut answer = String::new();
    let _ = std::io::stdin().lock().read_line(&mut answer);
    if answer.trim() != "go" {
        return Err(Problem::Cancelled);
    }
    charge()?;
    Journal {
        kind,
        what: Journaled::System(p.cache.clone()),
        changes: changes.clone(),
    }
    .write(journal)?;
    say(&Said::Stage(Stage::Installing));
    let (ok, lines) = system::run_steps_kept(&p.install(), percent_teller());
    if !ok {
        // The journal stays: the next start, or the next try, finishes it.
        return Err(failed(kind, &lines));
    }
    system::clear_journal(journal);
    clear_folder(&p.cache);
    Ok(changes.len().to_string())
}

/// Free bytes on the file system that holds `p`.
fn free(p: &Path) -> Option<u64> {
    let s = rustix::fs::statvfs(p).ok()?;
    Some(s.f_bavail.saturating_mul(s.f_frsize))
}

/// Remove what is in `dir`, keeping the folder.
fn clear_folder(dir: &Path) {
    if let Ok(entries) = std::fs::read_dir(dir) {
        for e in entries.flatten() {
            let p = e.path();
            if p.is_dir() {
                let _ = std::fs::remove_dir_all(&p);
            } else {
                let _ = std::fs::remove_file(&p);
            }
        }
    }
}

fn install_file(kind: Kind, journal: &Path) -> Result<String, Problem> {
    say(&Said::Stage(Stage::Checking));
    let cache = Path::new(CACHE);
    std::fs::create_dir_all(cache).map_err(|_| Problem::Unreadable)?;
    clear_old(cache);
    let dir = koreink_update::private_dir(cache, STEM)?;
    let got = unpack_and_install(kind, &dir, journal);
    // Kept while the journal needs its packages.
    if !matches!(Journal::read(journal), Ok(Some(_)) | Err(_)) {
        let _ = std::fs::remove_dir_all(&dir);
    }
    got
}

fn unpack_and_install(kind: Kind, dir: &Path, journal: &Path) -> Result<String, Problem> {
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
    let keys = koreink_update::keys_for(Some(kind));
    let checked = koreink_update::check(&contents, &keys, &scratch, &sys)?;
    charge()?;
    let files: Vec<String> = checked.steps.iter().map(|s| s.file.clone()).collect();
    Journal {
        kind,
        what: Journaled::File(unpacked.clone(), files.clone()),
        changes: checked
            .steps
            .iter()
            .map(|s| system::Change {
                name: s.name.clone(),
                from: Some(s.from.clone()),
                to: s.to.clone(),
            })
            .collect(),
    }
    .write(journal)?;
    say(&Said::Stage(Stage::Installing));
    let (ok, lines) = system::run_kept(
        &plan(kind).install_files(&unpacked, &files),
        progress_teller(),
    );
    if !ok {
        // Kept, with the journal, for the next start to finish.
        return Err(failed(kind, &lines));
    }
    system::clear_journal(journal);
    keep(&contents, &checked, &unpacked);
    Ok(checked.version)
}

/// Keep an update of Kore Ink itself, so the device can go back to it (D132, docs/23). An update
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

/// Remove folders left by an update file that stopped before it was journaled.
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
