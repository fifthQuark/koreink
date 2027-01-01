// SPDX-License-Identifier: MIT OR Apache-2.0
//! `koreink-recovery`: the root helper for recovery (`docs/23`, D132).
//!
//! ```text
//! koreink-recovery working                # through pkexec, the person at the device: the
//!                                         # installed version works
//! koreink-recovery go-back                # through pkexec, an administrator: install the last
//!                                         # working version again
//! koreink-recovery code-make              # through pkexec, the caller's own password: a new
//!                                         # recovery code, printed once
//! koreink-recovery code-clear             # through pkexec, the caller's own password
//! koreink-recovery code-use USER          # through pkexec, the person at the device: the code
//!                                         # and a new password on standard input, one a line
//! koreink-recovery reset [--keep-books]   # through pkexec, an administrator
//! koreink-recovery reset-forgotten        # through pkexec, the person at the device: books too
//! koreink-recovery boot                   # once at each start, before the login service
//! ```
//!
//! It prints one line on standard output for the shell: `done [VERSION]`, `code DIGITS`,
//! `wrong LEFT`, `wait SECONDS`, `refused SECONDS`, `no-code`, or `failed WHAT`; `go-back` prints
//! the update helper's lines instead (`koreink_update::Said`). Messages for the log go to
//! standard error. It never runs in the background: `boot` does its work and ends (docs/08).
//!
//! Exit status: 0 done, 1 refused or wrong, 2 misuse, 3 not allowed, 4 failed.

#![forbid(unsafe_code)]

use std::io::{Read as _, Write as _};
use std::path::Path;
use std::process::{Command, ExitCode, Stdio};

use koreink_recovery::{code, reset};
use koreink_update::kept::{self, Boot};
use koreink_update::{Problem, Real, Said, Stage, System as _};

/// Locked while an update or a going back installs, the same file as the update helper's
/// (System updates). The lock goes away with the process, so a cut-off run never leaves it behind.
const LOCK: &str = "/run/koreink-update.flock"; // text-check: not for people (a path)

/// Take the update lock, or `None` when another update holds it.
fn take_lock() -> Option<std::fs::File> {
    use std::os::unix::fs::OpenOptionsExt as _;
    let f = std::fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .mode(0o600)
        .open(LOCK)
        .ok()?;
    rustix::fs::flock(&f, rustix::fs::FlockOperation::NonBlockingLockExclusive).ok()?;
    Some(f)
}
/// Where kept versions are checked.
const CACHE: &str = "/var/cache/koreink"; // text-check: not for people (a path)
/// The longest standard input read: a code and a password.
const MAX_INPUT: u64 = 4096;

fn say(line: &str) {
    let mut out = std::io::stdout().lock();
    let _ = writeln!(out, "{line}");
    let _ = out.flush();
}

fn log(line: &str) {
    eprintln!("koreink-recovery: {line}"); // text-check: not for people (log)
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    if !rustix::process::geteuid().is_root() {
        say("failed not-allowed"); // text-check: not for people (protocol)
        return ExitCode::from(3);
    }
    match args.as_slice() {
        ["working"] => working(),
        ["go-back"] => {
            if go_back(false) {
                ExitCode::SUCCESS
            } else {
                ExitCode::from(4)
            }
        }
        ["code-make"] => code_make(),
        ["code-clear"] => code_clear(),
        ["code-use", user] => code_use(user),
        ["reset"] => ask_reset(true, false),
        ["reset", "--keep-books"] => ask_reset(true, true),
        ["reset-forgotten"] => ask_reset(false, false),
        ["boot"] => boot(),
        _ => {
            eprintln!(
                // text-check: not for people (log)
                "usage: koreink-recovery working|go-back|code-make|code-clear|code-use USER|reset [--keep-books]|reset-forgotten|boot"
            ); // text-check: not for people (usage)
            ExitCode::from(2)
        }
    }
}

fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

fn installed() -> Option<String> {
    Real::new().installed(koreink_update::MAIN_PACKAGE)
}

/// The user who ran pkexec, from `PKEXEC_UID`, which only pkexec sets for a root program.
fn caller() -> Option<String> {
    let uid: u32 = std::env::var("PKEXEC_UID").ok()?.parse().ok()?;
    let passwd = std::fs::read_to_string("/etc/passwd").ok()?; // text-check: not for people (a path)
    passwd.lines().find_map(|l| {
        let f: Vec<&str> = l.split(':').collect();
        match f.as_slice() {
            [name, _, id, ..] if id.parse::<u32>().ok() == Some(uid) => Some((*name).to_owned()),
            _ => None,
        }
    })
}

fn working() -> ExitCode {
    let Some(v) = installed() else {
        say("failed not-installed"); // text-check: not for people (protocol)
        return ExitCode::from(4);
    };
    match kept::mark_working(Path::new(kept::DIR), &v) {
        Ok(_) => {
            say(&format!("done {v}")); // text-check: not for people (protocol)
            ExitCode::SUCCESS
        }
        Err(e) => {
            log(&format!("could not note version {v} as working: {e}")); // text-check: not for people (log)
            say("failed write"); // text-check: not for people (protocol)
            ExitCode::from(4)
        }
    }
}

/// Install the last working version again. `by_itself` when a start of the device decided it.
/// True when it did.
fn go_back(by_itself: bool) -> bool {
    let dir = Path::new(kept::DIR);
    let from = installed();
    let Some(to) = kept::back_to(dir, from.as_deref()) else {
        say(&Said::Failed(Problem::NothingNew).line());
        return false;
    };
    let Some(lock) = take_lock() else {
        say(&Said::Failed(Problem::Busy).line());
        return false;
    };
    say(&Said::Stage(Stage::Checking).line());
    let got = install_back(dir, &to);
    drop(lock);
    match got {
        Ok(()) => {
            let from = from.unwrap_or_default();
            if let Err(e) = kept::went_back(dir, &from, &to, by_itself) {
                log(&format!("went back to {to}, but could not note it: {e}")); // text-check: not for people (log)
            }
            log(&format!("went back from {from} to {to}")); // text-check: not for people (log)
            say(&Said::Done(to).line());
            true
        }
        Err(p) => {
            log(&format!("could not go back to {to}: {p}")); // text-check: not for people (log)
            say(&Said::Failed(p).line());
            false
        }
    }
}

fn install_back(dir: &Path, version: &str) -> Result<(), Problem> {
    let folder = kept::folder(dir, version).ok_or(Problem::NotAnUpdate)?;
    let contents = koreink_update::read_folder(&folder)?;
    let sys = Real::new();
    let keys = koreink_update::keys_for(sys.kind());
    let cache = Path::new(CACHE);
    std::fs::create_dir_all(cache).map_err(|_| Problem::Unreadable)?;
    let scratch = koreink_update::private_dir(cache, "back")?; // text-check: not for people (a folder name)
    let plan = koreink_update::check_back(&contents, &keys, &scratch, &sys);
    let _ = std::fs::remove_dir_all(&scratch);
    let plan = plan?;
    say(&Said::Stage(Stage::Installing).line());
    koreink_update::install(&plan, &folder)
}

fn code_make() -> ExitCode {
    let Some(user) = caller() else {
        say("failed not-allowed"); // text-check: not for people (protocol)
        return ExitCode::from(3);
    };
    let dir = Path::new(code::DIR);
    let made = make_code_dir(dir)
        .map_err(code::Error::Io)
        .and_then(|()| code::new_code())
        .and_then(|c| code::set(dir, &user, &c).map(|()| c));
    match made {
        Ok(c) => {
            say(&format!("code {c}")); // text-check: not for people (protocol)
            ExitCode::SUCCESS
        }
        Err(e) => {
            log(&format!("could not make a recovery code for {user}: {e}")); // text-check: not for people (log)
            say("failed write"); // text-check: not for people (protocol)
            ExitCode::from(4)
        }
    }
}

/// The codes' folder: root only, but others may look up a name they know, so the shell can see
/// whether its own person has a code without being able to list who has one.
fn make_code_dir(dir: &Path) -> std::io::Result<()> {
    use std::os::unix::fs::PermissionsExt as _;
    std::fs::create_dir_all(dir)?;
    std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o711))
}

fn code_clear() -> ExitCode {
    let Some(user) = caller() else {
        say("failed not-allowed"); // text-check: not for people (protocol)
        return ExitCode::from(3);
    };
    match code::clear(Path::new(code::DIR), &user) {
        Ok(()) => {
            say("done"); // text-check: not for people (protocol)
            ExitCode::SUCCESS
        }
        Err(e) => {
            log(&format!(
                // text-check: not for people (log)
                "could not remove the recovery code of {user}: {e}"
            ));
            say("failed write"); // text-check: not for people (protocol)
            ExitCode::from(4)
        }
    }
}

fn code_use(user: &str) -> ExitCode {
    let mut input = Vec::new();
    if std::io::stdin()
        .lock()
        .take(MAX_INPUT)
        .read_to_end(&mut input)
        .is_err()
    {
        return ExitCode::from(2);
    }
    let text = String::from_utf8_lossy(&input);
    let mut lines = text.split('\n');
    let (Some(typed), Some(password)) = (lines.next(), lines.next()) else {
        return ExitCode::from(2);
    };
    if password.is_empty() || password.contains(['\0', '\r']) {
        say("failed password"); // text-check: not for people (protocol)
        return ExitCode::from(1);
    }
    let answer = match code::check(Path::new(code::DIR), user, typed, now()) {
        Ok(a) => a,
        Err(e) => {
            log(&format!("could not check the recovery code of {user}: {e}")); // text-check: not for people (log)
            say("failed read"); // text-check: not for people (protocol)
            return ExitCode::from(4);
        }
    };
    match answer {
        code::Answer::Right => {}
        code::Answer::Wrong { left } => {
            say(&format!("wrong {left}")); // text-check: not for people (protocol)
            return ExitCode::from(1);
        }
        code::Answer::Wait(d) => {
            say(&format!("wait {}", d.as_secs().max(1))); // text-check: not for people (protocol)
            return ExitCode::from(1);
        }
        code::Answer::Refused(d) => {
            say(&format!("refused {}", d.as_secs().max(1))); // text-check: not for people (protocol)
            return ExitCode::from(1);
        }
        code::Answer::NoCode => {
            say("no-code"); // text-check: not for people (protocol)
            return ExitCode::from(1);
        }
    }
    if let Err(e) = set_password(user, password) {
        log(&format!(
            // text-check: not for people (log)
            "the recovery code of {user} was right, but chpasswd failed: {e}"
        ));
        say("failed password"); // text-check: not for people (protocol)
        return ExitCode::from(4);
    }
    // The new password works now, so the PIN does again too.
    let _ = koreink_pin::password_used(Path::new(koreink_pin::DIR), user);
    log(&format!(
        // text-check: not for people (log)
        "{user} set a new password with their recovery code"
    ));
    say("done"); // text-check: not for people (protocol)
    ExitCode::SUCCESS
}

/// Set `user`'s password with `chpasswd`, which both Debian and Alpine have, through its standard
/// input so it never shows in a process list.
fn set_password(user: &str, password: &str) -> std::io::Result<()> {
    let mut child = Command::new("chpasswd") // text-check: not for people (a program)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .spawn()?;
    if let Some(mut s) = child.stdin.take() {
        s.write_all(format!("{user}:{password}\n").as_bytes())?;
    }
    let st = child.wait()?;
    if st.success() {
        Ok(())
    } else {
        Err(std::io::Error::other("chpasswd")) // text-check: not for people (log)
    }
}

/// Ask for a reset at the next start. With the administrator's password books may be kept;
/// without it everything goes.
fn ask_reset(with_password: bool, keep_books: bool) -> ExitCode {
    let Some(t) = reset::Target::system() else {
        say("failed not-allowed"); // text-check: not for people (protocol)
        return ExitCode::from(3);
    };
    let r = reset::Request {
        keep_books: with_password && keep_books,
    };
    match reset::ask(&t, r) {
        Ok(()) => {
            log(&format!(
                // text-check: not for people (log)
                "a reset was asked for, keeping books: {}",
                r.keep_books
            ));
            say("done"); // text-check: not for people (protocol)
            ExitCode::SUCCESS
        }
        Err(e) => {
            log(&format!("could not ask for a reset: {e}")); // text-check: not for people (log)
            say("failed write"); // text-check: not for people (protocol)
            ExitCode::from(4)
        }
    }
}

/// Removes people with the system's own tools: `userdel` where it is, else BusyBox's `deluser`.
#[derive(Debug)]
struct SystemUsers;

impl reset::Users for SystemUsers {
    fn remove(&mut self, user: &str) -> std::io::Result<()> {
        let tried = Command::new("userdel").args(["-r", user]).status(); // text-check: not for people (a program)
        match tried {
            Ok(st) if st.success() => return Ok(()),
            Ok(st) => log(&format!("userdel {user} ended with {st}")), // text-check: not for people (log)
            Err(_) => {}
        }
        let st = Command::new("deluser") // text-check: not for people (a program)
            .args(["--remove-home", user])
            .status()?;
        if st.success() {
            Ok(())
        } else {
            Err(std::io::Error::other(format!("deluser {user}"))) // text-check: not for people (log)
        }
    }
}

/// Where the update helper notes an update before replacing anything (System updates, docs/20 step 2).
const UPDATE_JOURNAL: &str = "/var/lib/koreink/update/journal.toml"; // text-check: not for people (a path)

/// Finish an update that the power stopped, offline, before anything else at a start.
fn resume_update() -> bool {
    if !Path::new(UPDATE_JOURNAL).exists() {
        return true;
    }
    log("an update was stopped halfway, finishing it");
    let got = Command::new(koreink_update::HELPER)
        .args(["system", "resume"]) // text-check: not for people (a command)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .status();
    match got {
        Ok(st) if st.success() => true,
        Ok(st) => {
            log(&format!("finishing the stopped update ended with {st}")); // text-check: not for people (log)
            false
        }
        Err(e) => {
            log(&format!("could not finish the stopped update: {e}")); // text-check: not for people (log)
            false
        }
    }
}

fn boot() -> ExitCode {
    // An update cut off by the power is finished first, so what follows counts the version that
    // is really installed (docs/23, System updates).
    let mut failed = !resume_update();
    if let Some(t) = reset::Target::system() {
        if let Some(r) = reset::waiting(&t) {
            log("resetting this device, as asked");
            let plan = reset::plan(&t, r);
            if let Err(e) = reset::run(&t, &plan, &mut SystemUsers) {
                // The request stays, so the next start tries again.
                log(&format!("the reset stopped: {e}")); // text-check: not for people (log)
                failed = true;
            }
        }
        if let Some(first) = reset::people(&t).into_iter().min_by_key(|p| p.uid) {
            match reset::give_kept_books(&t, &first) {
                Ok(true) => log(&format!("gave the books kept by a reset to {}", first.user)), // text-check: not for people (log)
                Ok(false) => {}
                Err(e) => log(&format!("could not give kept books to {}: {e}", first.user)), // text-check: not for people (log)
            }
        }
    }
    let dir = Path::new(kept::DIR);
    let mut state = kept::read(dir);
    let before = state.clone();
    let now_installed = installed();
    let decided = kept::on_boot(&mut state, now_installed.as_deref(), &kept::kept(dir));
    if state != before
        && let Err(e) = kept::write(dir, &state)
    {
        log(&format!("could not count this start: {e}")); // text-check: not for people (log)
    }
    if let Boot::GoBack { from, to } = decided {
        log(&format!(
            // text-check: not for people (log)
            "version {from} started {} times without working, going back to {to}",
            state.starts
        ));
        if !go_back(true) {
            failed = true;
        }
    }
    if failed {
        ExitCode::from(4)
    } else {
        ExitCode::SUCCESS
    }
}
