// SPDX-License-Identifier: MIT OR Apache-2.0
//! The crash catcher (D146, the owner: "Add a bug/crash catcher"). Kore Ink's own programs keep
//! a report when they make a mistake (`koreink_text::problems::catch`); the shell also keeps one
//! when the keyboard stops by a crash, and for every crash of the person's programs that the
//! system caught (`coredumpctl`, systemd's crash keeper). New reports are told in one
//! notification, whose button opens Settings > About > Problem Reports. Nothing leaves the
//! device: a report is a text file the person can read, delete or pass on by hand.

use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::Duration;

use gtk4::glib;
use koreink_text::problems::{self, Report};
use koreink_text::{Text, tr};

/// How often the system's crash list is looked at while the shell runs.
const LOOK_EVERY: Duration = Duration::from_secs(10 * 60);
/// At most this many lines of what the system knows about one crash.
const INFO_LINES: usize = 200;

thread_local! {
    /// Opens Settings > About > Problem Reports.
    static SHOW: RefCell<Option<Rc<dyn Fn()>>> = const { RefCell::new(None) };
    /// The shell's text, once looking started.
    static TEXT: RefCell<Option<Rc<Text>>> = const { RefCell::new(None) };
    /// When a notification was last posted, so a keyboard that keeps crashing is told once in
    /// [`LOOK_EVERY`], not at every start.
    static TOLD_AT: std::cell::Cell<Option<std::time::Instant>> = const { std::cell::Cell::new(None) };
}

/// What opens Settings > About > Problem Reports, from the notification's button.
pub fn on_show(f: Rc<dyn Fn()>) {
    SHOW.with(|s| s.replace(Some(f)));
}

/// The keyboard app `app` stopped by a crash; `how` says how, such as its exit status.
pub fn keyboard_stopped(app: &str, how: &str) {
    // text-check: not for people (a report for developers)
    let _ = problems::save(
        app,
        "",
        &format!("the keyboard stopped: {how}"), // text-check: not for people (a report or file name)
        "Kore Ink started it again (docs/15).",
    );
    // Told a few seconds later, unless a notification was posted a short while ago.
    let recent = TOLD_AT
        .with(std::cell::Cell::get)
        .is_some_and(|t| t.elapsed() < LOOK_EVERY);
    if !recent && let Some(t) = TEXT.with(|s| s.borrow().clone()) {
        TOLD_AT.with(|c| c.set(Some(std::time::Instant::now())));
        glib::timeout_add_seconds_local_once(3, move || tell(&t));
    }
}

/// A name for the program as people know it.
pub fn program_name(t: &Text, program: &str) -> String {
    match program {
        // text-check: not for people (program names)
        "koreink" | "koreink-shell" => tr!(t, "shell-problems-kore-ink"),
        // text-check: not for people (a program name)
        "koreink-reader" => tr!(t, "shell-settings-about-reader"),
        p => p.to_owned(),
    }
}

/// A report's time as people read it: the day and time, in local time.
pub fn when(at: i64) -> String {
    glib::DateTime::from_unix_local(at)
        .ok()
        // text-check: not for people (date format pattern)
        .and_then(|d| d.format("%Y-%m-%d %H:%M").ok())
        .map(|s| s.to_string())
        .unwrap_or_default()
}

fn seen_path() -> Option<PathBuf> {
    problems::dir().map(|d| d.join(".seen"))
}

fn number_in(path: Option<PathBuf>) -> i64 {
    path.and_then(|p| std::fs::read_to_string(p).ok())
        .and_then(|s| s.trim().parse().ok())
        .unwrap_or(0)
}

fn keep_number(path: Option<PathBuf>, n: i64) {
    if let Some(p) = path {
        if let Some(d) = p.parent() {
            let _ = std::fs::create_dir_all(d);
        }
        let _ = std::fs::write(p, n.to_string());
    }
}

/// The reports not told yet, newest first.
pub fn untold(all: &[Report], seen: i64) -> Vec<Report> {
    all.iter().filter(|r| r.at > seen).cloned().collect()
}

/// Start looking: now, then every [`LOOK_EVERY`].
pub fn start(text: Rc<Text>) {
    TEXT.with(|s| s.replace(Some(Rc::clone(&text))));
    // The first look waits a little, so the notification server is up.
    let t = Rc::clone(&text);
    glib::timeout_add_seconds_local_once(10, move || look(&t));
    glib::timeout_add_local(LOOK_EVERY, move || {
        look(&text);
        glib::ControlFlow::Continue
    });
}

/// Keep reports of the system's new crashes, then tell of every report not told yet.
pub fn look(text: &Rc<Text>) {
    let t = Rc::clone(text);
    let found = gtk4::gio::spawn_blocking(import_crashes);
    glib::spawn_future_local(async move {
        let _ = found.await;
        tell(&t);
    });
}

/// One notification for the reports not told yet.
fn tell(t: &Text) {
    let seen = number_in(seen_path());
    let new = untold(&problems::list(), seen);
    let Some(newest) = new.first() else {
        return;
    };
    keep_number(seen_path(), newest.at);
    TOLD_AT.with(|c| c.set(Some(std::time::Instant::now())));
    let title = if new.len() == 1 {
        tr!(
            t,
            "shell-problems-one",
            program = program_name(t, &newest.program)
        )
    } else {
        tr!(
            t,
            "shell-problems-many",
            count = i64::try_from(new.len()).unwrap_or(i64::MAX)
        )
    };
    crate::notify::own_ask(
        &title,
        &tr!(t, "shell-problems-kept"),
        // text-check: not for people (a button's key)
        vec![("read".to_owned(), tr!(t, "shell-problems-read"))],
        Rc::new(|_| {
            let f = SHOW.with(|s| s.borrow().clone());
            if let Some(f) = f {
                f();
            }
        }),
    );
}

/// Keep a report for each crash the system caught of this person's programs since the last
/// look. With no `coredumpctl`, nothing.
fn import_crashes() {
    let Some(dir) = problems::dir() else { return };
    let mark = Some(dir.join(".crashes"));
    if !dir.join(".crashes").exists() {
        // The first look only starts counting, so crashes from before Kore Ink kept reports are
        // not all told at once.
        let now = glib::real_time();
        keep_number(mark, now);
        return;
    }
    let since = number_in(mark.clone());
    let uid = rustix::process::getuid().as_raw();
    // text-check: not for people (a command and its arguments)
    let Ok(out) = std::process::Command::new("coredumpctl")
        .args(["--no-pager", "--json=short", "list"])
        .arg(format!("--since=@{}", since / 1_000_000 + 1)) // text-check: not for people (a report or file name)
        .stderr(std::process::Stdio::null())
        .output()
    else {
        return;
    };
    let Ok(list) = serde_json::from_slice::<serde_json::Value>(&out.stdout) else {
        return;
    };
    let mut newest = since;
    for c in list.as_array().into_iter().flatten() {
        let time = c
            .get("time")
            .and_then(serde_json::Value::as_i64)
            .unwrap_or(0);
        let pid = c
            .get("pid")
            .and_then(serde_json::Value::as_u64)
            .unwrap_or(0);
        let own = c.get("uid").and_then(serde_json::Value::as_u64) == Some(u64::from(uid));
        if time <= since || pid == 0 || !own {
            continue;
        }
        newest = newest.max(time);
        let exe = c
            .get("exe")
            .and_then(serde_json::Value::as_str)
            .unwrap_or("");
        let program = exe.rsplit('/').next().unwrap_or(exe);
        let sig = c
            .get("sig")
            .and_then(serde_json::Value::as_i64)
            .unwrap_or(0);
        // text-check: not for people (a command and its arguments)
        let info = std::process::Command::new("coredumpctl")
            .args(["--no-pager", "info"])
            .arg(pid.to_string())
            .stderr(std::process::Stdio::null())
            .output()
            .map(|o| {
                String::from_utf8_lossy(&o.stdout)
                    .lines()
                    .take(INFO_LINES)
                    .collect::<Vec<_>>()
                    .join("\n")
            })
            .unwrap_or_default();
        // text-check: not for people (a report for developers)
        let _ = problems::save_in(
            &dir,
            program,
            "",
            &format!("stopped by signal {sig} ({exe})"), // text-check: not for people (a report or file name)
            &info,
        );
    }
    if newest > since {
        keep_number(mark, newest);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_reports_after_the_last_told_are_told() {
        let r = |at| Report {
            path: PathBuf::from(format!("/x/{at}.txt")),
            program: "p".into(),
            at,
            what: String::new(),
        };
        let all = vec![r(30), r(20), r(10)];
        assert_eq!(untold(&all, 0).len(), 3);
        assert_eq!(untold(&all, 20), vec![r(30)]);
        assert!(untold(&all, 30).is_empty());
    }
}
