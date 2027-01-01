// SPDX-License-Identifier: MIT OR Apache-2.0
//! Recovery in the shell (`docs/23`, D132): safe start, going back to the last working version,
//! recovery codes and resetting the device. The changes to the device are made by the root
//! helper `koreink-recovery`, through polkit; this module asks it and reads what it leaves.

use std::cell::Cell;
use std::io::Write as _;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::rc::Rc;
use std::time::Duration;

use gtk4::glib;
use gtk4::prelude::*;
use koreink_text::{Text, tr};
use koreink_update::kept;

use crate::ui::Ui;

/// Set by the compositor when the shell starts safe, with why (`docs/23`).
const SAFE_VAR: &str = "KOREINK_SAFE"; // text-check: not for people (a setting)
/// Home has to show this long before a start counts as finished.
const FINISHED_AFTER: Duration = Duration::from_secs(60);
/// And this long, not safe, before the version installed counts as working.
const WORKING_AFTER: Duration = Duration::from_secs(120);
/// How long Reset has to be held.
pub const HOLD_SECONDS: u32 = 5;

/// Why the shell started safe.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Safe {
    /// Two starts did not finish.
    Starts,
    /// The shell kept stopping soon after it started.
    Crashed,
    /// The person chose Start Safely.
    Chosen,
}

/// Whether this shell started safe, and why.
pub fn safe() -> Option<Safe> {
    match std::env::var(SAFE_VAR).ok()?.as_str() {
        "starts" => Some(Safe::Starts), // text-check: not for people (a setting)
        "crashed" => Some(Safe::Crashed), // text-check: not for people (a setting)
        "chosen" => Some(Safe::Chosen), // text-check: not for people (a setting)
        _ => None,
    }
}

/// Start the shell again, safe or not. Returns only when it could not.
pub fn start_again(safe: bool) -> std::io::Error {
    use std::os::unix::process::CommandExt as _;
    let exe = match std::env::current_exe() {
        Ok(e) => e,
        Err(e) => return e,
    };
    let mut cmd = Command::new(exe);
    cmd.args(std::env::args_os().skip(1));
    if safe {
        cmd.env(SAFE_VAR, "chosen"); // text-check: not for people (a setting)
    } else {
        cmd.env_remove(SAFE_VAR);
        finished_start();
    }
    cmd.exec()
}

fn state_dir() -> Option<PathBuf> {
    std::env::var_os("XDG_STATE_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/state")))
        .map(|d| d.join("koreink"))
}

/// This start finished: `koreink-session` counts from nothing again.
pub fn finished_start() {
    if let Some(d) = state_dir() {
        let _ = std::fs::write(d.join("starting"), "0\n"); // text-check: not for people (a file)
    }
}

/// After Home has shown a while: the start finished, and, when not safe, the version installed
/// works. Called once, when Home first shows.
pub fn home_shown() {
    glib::timeout_add_local_once(FINISHED_AFTER, finished_start);
    if safe().is_some() {
        return;
    }
    glib::timeout_add_local_once(WORKING_AFTER, || {
        glib::MainContext::default().spawn_local(async {
            let _ = gtk4::gio::spawn_blocking(mark_working).await;
        });
    });
}

fn installed() -> Option<String> {
    use koreink_update::System as _;
    koreink_update::Real::new().installed(koreink_update::MAIN_PACKAGE)
}

/// Ask the helper to note the installed version as working, unless it already is.
fn mark_working() {
    let Some(v) = installed() else {
        return;
    };
    let s = kept::read(std::path::Path::new(kept::DIR));
    if s.working.as_deref() == Some(v.as_str()) && s.pending.is_none() {
        return;
    }
    let _ = run_helper(&["working"], None); // text-check: not for people (a command)
}

/// The version to offer going back to, if any.
pub fn back_to() -> Option<String> {
    kept::back_to(std::path::Path::new(kept::DIR), installed().as_deref())
}

/// The last going back, when this person has not been told yet; telling them is noted.
pub fn went_back_untold() -> Option<kept::WentBack> {
    let b = kept::read(std::path::Path::new(kept::DIR)).went_back?;
    let mark = state_dir()?.join("went-back-told");
    let line = format!("{} {}\n", b.from, b.to); // text-check: not for people (a file)
    if std::fs::read_to_string(&mark).is_ok_and(|t| t == line) {
        return None;
    }
    let _ = std::fs::create_dir_all(mark.parent()?);
    let _ = std::fs::write(&mark, line);
    Some(b)
}

/// What the helper said, one line each, and whether it ended well. `None` when pkexec was
/// refused or could not run.
fn run_helper(args: &[&str], input: Option<String>) -> Option<(bool, Vec<String>)> {
    let mut child = Command::new(koreink_update::PKEXEC)
        .arg(koreink_recovery_helper())
        .args(args)
        .stdin(if input.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stdout(Stdio::piped())
        .spawn()
        .ok()?;
    if let (Some(text), Some(mut s)) = (input, child.stdin.take()) {
        let _ = s.write_all(text.as_bytes());
    }
    let out = child.wait_with_output().ok()?;
    // pkexec: 126 the password was not given, 127 not allowed.
    if matches!(out.status.code(), Some(126 | 127)) {
        return None;
    }
    let lines = String::from_utf8_lossy(&out.stdout)
        .lines()
        .map(str::to_owned)
        .collect();
    Some((out.status.success(), lines))
}

fn koreink_recovery_helper() -> &'static str {
    "/usr/libexec/koreink/koreink-recovery" // text-check: not for people (a path)
}

/// How a step through the helper ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    /// Done; for a code, the code made.
    Done(Option<String>),
    /// The password was not given, or the person may not.
    NotAllowed,
    /// The code was wrong; tries left.
    Wrong(u32),
    /// Wait this many seconds before trying again.
    Wait(u64),
    /// Refused for this many seconds after too many wrong tries.
    Refused(u64),
    /// There is no code.
    NoCode,
    /// It went wrong.
    Failed,
}

fn outcome(got: Option<(bool, Vec<String>)>) -> Outcome {
    let Some((ok, lines)) = got else {
        return Outcome::NotAllowed;
    };
    let last = lines.last().cloned().unwrap_or_default();
    let (word, rest) = last.split_once(' ').unwrap_or((last.as_str(), ""));
    let n = rest.trim().parse::<u64>().unwrap_or(1);
    match word {
        "done" if ok => Outcome::Done(None), // text-check: not for people (protocol)
        "code" if ok && koreink_code(rest) => Outcome::Done(Some(rest.trim().to_owned())), // text-check: not for people (protocol)
        "wrong" => Outcome::Wrong(u32::try_from(n).unwrap_or(0)), // text-check: not for people (protocol)
        "wait" => Outcome::Wait(n), // text-check: not for people (protocol)
        "refused" => Outcome::Refused(n), // text-check: not for people (protocol)
        "no-code" => Outcome::NoCode, // text-check: not for people (protocol)
        "failed" if rest == "not-allowed" => Outcome::NotAllowed, // text-check: not for people (protocol)
        _ => Outcome::Failed,
    }
}

fn koreink_code(s: &str) -> bool {
    let s = s.trim();
    s.len() == 16 && s.chars().all(|c| c.is_ascii_digit())
}

/// Run the helper with `args` off the main thread, then `then` with how it ended.
fn ask(args: Vec<String>, input: Option<String>, then: impl FnOnce(Outcome) + 'static) {
    glib::MainContext::default().spawn_local(async move {
        let got = gtk4::gio::spawn_blocking(move || {
            let a: Vec<&str> = args.iter().map(String::as_str).collect();
            outcome(run_helper(&a, input))
        })
        .await
        .unwrap_or(Outcome::Failed);
        then(got);
    });
}

/// Make a new recovery code for the person; polkit asks for their own password.
pub fn make_code(then: impl FnOnce(Outcome) + 'static) {
    ask(vec!["code-make".into()], None, then); // text-check: not for people (a command)
}

/// Remove the person's recovery code; polkit asks for their own password.
pub fn clear_code(then: impl FnOnce(Outcome) + 'static) {
    ask(vec!["code-clear".into()], None, then); // text-check: not for people (a command)
}

/// Set a new password for `user` with their recovery code.
pub fn use_code(user: &str, code: &str, password: &str, then: impl FnOnce(Outcome) + 'static) {
    ask(
        vec!["code-use".into(), user.to_owned()], // text-check: not for people (a command)
        Some(format!("{code}\n{password}\n")),
        then,
    );
}

/// True when `user` has a recovery code. The folder lets anyone look up a name they know, but
/// not list who has one.
pub fn has_code(user: &str) -> bool {
    crate::people::valid_user_name(user)
        && std::path::Path::new("/var/lib/koreink/recovery") // text-check: not for people (a path)
            .join(format!("{user}.code")) // text-check: not for people (a file name)
            .exists()
}

/// Ask for a reset at the next start, then start the device again. With the administrator's
/// password books may be kept; `forgotten` asks without one, and erases them too.
pub fn reset(keep_books: bool, forgotten: bool, then: impl FnOnce(Outcome) + 'static) {
    let mut args = vec![
        if forgotten {
            "reset-forgotten"
        } else {
            "reset"
        }
        .to_owned(),
    ]; // text-check: not for people (a command)
    if keep_books && !forgotten {
        args.push("--keep-books".into()); // text-check: not for people (an option)
    }
    ask(args, None, move |o| {
        if o == Outcome::Done(None) {
            crate::sleep::power(crate::sleep::Power::Restart);
        }
        then(o);
    });
}

/// Install the last working version again; polkit asks for an administrator's password. `then`
/// hears the version installed, or why not.
pub fn go_back(then: impl FnOnce(Result<String, koreink_update::Problem>) + 'static) {
    glib::MainContext::default().spawn_local(async move {
        let got = gtk4::gio::spawn_blocking(|| {
            let Some((_, lines)) = run_helper(&["go-back"], None) else {
                return Err(koreink_update::Problem::NotAllowed);
            };
            let said = lines
                .iter()
                .rev()
                .find_map(|l| koreink_update::Said::parse(l));
            match said {
                Some(koreink_update::Said::Done(v)) => Ok(v),
                Some(koreink_update::Said::Failed(p)) => Err(p),
                _ => Err(koreink_update::Problem::InstallFailed),
            }
        })
        .await
        .unwrap_or(Err(koreink_update::Problem::InstallFailed));
        then(got);
    });
}

/// A button that must be held for [`HOLD_SECONDS`]: while it is held its words count down, one
/// number a second, with no animation (`docs/23`, "Confirming"). Letting go early does nothing.
pub fn hold_button(ui: &Ui, t: &Rc<Text>, done: Rc<dyn Fn()>) -> gtk4::Button {
    let b = ui.button(&tr!(t, "shell-recovery-hold"), true);
    let held = Rc::new(Cell::new(None::<glib::SourceId>));
    let press = gtk4::GestureClick::new();
    press.set_propagation_phase(gtk4::PropagationPhase::Capture);
    {
        let (b2, held, t) = (b.clone(), held.clone(), t.clone());
        press.connect_pressed(move |_, _, _, _| {
            let left = Rc::new(Cell::new(HOLD_SECONDS));
            b2.set_label(&tr!(t, "shell-recovery-holding", seconds = HOLD_SECONDS));
            let (b3, t2, done) = (b2.clone(), t.clone(), done.clone());
            let held2 = held.clone();
            let id = glib::timeout_add_seconds_local(1, move || {
                let n = left.get().saturating_sub(1);
                left.set(n);
                if n == 0 {
                    held2.set(None);
                    done();
                    return glib::ControlFlow::Break;
                }
                b3.set_label(&tr!(t2, "shell-recovery-holding", seconds = n));
                glib::ControlFlow::Continue
            });
            if let Some(old) = held.replace(Some(id)) {
                old.remove();
            }
        });
    }
    {
        let (b2, held, t) = (b.clone(), held.clone(), t.clone());
        press.connect_released(move |_, _, _, _| {
            if let Some(id) = held.take() {
                id.remove();
                b2.set_label(&tr!(t, "shell-recovery-hold"));
            }
        });
    }
    b.add_controller(press);
    b
}

/// Why going back did not work, in words.
pub fn back_problem_words(t: &Text, p: &koreink_update::Problem) -> String {
    use koreink_update::Problem;
    match p {
        Problem::NotAllowed => tr!(t, "shell-update-not-allowed"),
        Problem::Busy => tr!(t, "shell-update-busy"),
        Problem::NothingNew => tr!(t, "shell-recovery-back-nothing"),
        Problem::NotSigned | Problem::Damaged | Problem::NotAnUpdate | Problem::NoChecker => {
            tr!(t, "shell-recovery-back-damaged")
        }
        Problem::NoSpace => tr!(t, "shell-update-no-space"),
        _ => tr!(t, "shell-recovery-back-failed"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn helper_lines() {
        let o = |ok: bool, l: &str| outcome(Some((ok, vec![l.to_owned()])));
        assert_eq!(o(true, "done"), Outcome::Done(None));
        assert_eq!(
            o(true, "code 1234567812345678"),
            Outcome::Done(Some("1234567812345678".into()))
        );
        assert_eq!(o(true, "code 12"), Outcome::Failed);
        assert_eq!(o(false, "wrong 3"), Outcome::Wrong(3));
        assert_eq!(o(false, "wait 4"), Outcome::Wait(4));
        assert_eq!(o(false, "refused 3600"), Outcome::Refused(3600));
        assert_eq!(o(false, "no-code"), Outcome::NoCode);
        assert_eq!(o(false, "failed not-allowed"), Outcome::NotAllowed);
        assert_eq!(o(false, "failed write"), Outcome::Failed);
        assert_eq!(outcome(None), Outcome::NotAllowed);
    }
}
