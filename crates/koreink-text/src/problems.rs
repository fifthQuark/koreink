// SPDX-License-Identifier: MIT OR Apache-2.0
//! Problem reports (D146): when a Kore Ink program stops by a mistake of its own, or an app or
//! the keyboard stops with a crash, what is known goes into a small text file, so it can be read
//! in Settings > About > Problem Reports and passed on by hand. Nothing leaves the device.
//!
//! The files are `~/.local/state/koreink/problems/<time>-<program>.txt`, the newest [`KEPT`].

use std::path::{Path, PathBuf};

/// How many reports are kept, newest first.
pub const KEPT: usize = 30;

/// One report, as the list shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Report {
    /// Its file.
    pub path: PathBuf,
    /// The program that stopped.
    pub program: String,
    /// When, in seconds since 1970.
    pub at: i64,
    /// What happened, in one line.
    pub what: String,
}

/// The folder the reports are in.
pub fn dir() -> Option<PathBuf> {
    std::env::var_os("XDG_STATE_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/state")))
        .map(|s| s.join("koreink/problems"))
}

fn now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_secs()).unwrap_or(i64::MAX))
}

/// Keep a report about `program` in `dir`: `what` in one line, then `details`. Older reports
/// beyond [`KEPT`] are removed. Returns the file.
pub fn save_in(
    dir: &Path,
    program: &str,
    version: &str,
    what: &str,
    details: &str,
) -> Option<PathBuf> {
    std::fs::create_dir_all(dir).ok()?;
    let at = now();
    let name: String = program
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' {
                c
            } else {
                '_'
            }
        })
        .take(40)
        .collect();
    let mut path = dir.join(format!("{at}-{name}.txt")); // text-check: not for people (a report or file name)
    let mut n = 1;
    while path.exists() {
        n += 1;
        path = dir.join(format!("{at}-{name}-{n}.txt")); // text-check: not for people (a report or file name)
    }
    let what = what.lines().next().unwrap_or_default();
    // text-check: not for people (a report's fields, read back by `read`)
    let text =
        format!("Program: {program}\nVersion: {version}\nTime: {at}\nWhat: {what}\n\n{details}\n"); // text-check: not for people (a report or file name)
    std::fs::write(&path, text).ok()?;
    let old = list_in(dir);
    for r in old.iter().skip(KEPT) {
        let _ = std::fs::remove_file(&r.path);
    }
    Some(path)
}

/// Keep a report in [`dir`].
pub fn save(program: &str, version: &str, what: &str, details: &str) -> Option<PathBuf> {
    save_in(&dir()?, program, version, what, details)
}

/// The reports in `dir`, newest first.
pub fn list_in(dir: &Path) -> Vec<Report> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut v: Vec<Report> = entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "txt"))
        .filter_map(|p| read(&p))
        .collect();
    v.sort_by(|a, b| b.at.cmp(&a.at).then_with(|| b.path.cmp(&a.path)));
    v
}

/// The reports in [`dir`], newest first.
pub fn list() -> Vec<Report> {
    dir().map(|d| list_in(&d)).unwrap_or_default()
}

/// A report's fields, from its first lines.
pub fn read(path: &Path) -> Option<Report> {
    let text = std::fs::read_to_string(path).ok()?;
    let field = |name: &str| {
        text.lines()
            .take(6)
            .find_map(|l| l.strip_prefix(name))
            .map(|v| v.trim().to_owned())
    };
    Some(Report {
        path: path.to_owned(),
        program: field("Program:")?,
        at: field("Time:")?.parse().ok()?,
        what: field("What:").unwrap_or_default(),
    })
}

/// Catch this program's own mistakes: a panic is kept as a report, with where it happened
/// and the calls that led there, before the program ends as it would have.
pub fn catch(program: &'static str, version: &'static str) {
    let before = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let place = info
            .location()
            .map(|l| format!("{}:{}", l.file(), l.line()))
            .unwrap_or_default();
        let message = info
            .payload()
            .downcast_ref::<&str>()
            .map(|s| (*s).to_owned())
            .or_else(|| info.payload().downcast_ref::<String>().cloned())
            .unwrap_or_default();
        let thread = std::thread::current()
            .name()
            .unwrap_or("unnamed")
            .to_owned();
        let trace = std::backtrace::Backtrace::force_capture();
        // text-check: not for people (a report for developers)
        let details = format!("Thread: {thread}\nAt: {place}\nMessage: {message}\n\n{trace}");
        let _ = save(program, version, &format!("panicked: {message}"), &details); // text-check: not for people (a report or file name)
        before(info);
    }));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reports_read_back_newest_first_and_only_the_newest_are_kept() {
        let d = std::env::temp_dir().join(format!("koreink-problems-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let a = save_in(
            &d,
            "koreink-shell",
            "2.0.3",
            "panicked: oops\nmore",
            "trace",
        )
        .unwrap();
        let b = save_in(&d, "squeekboard", "", "stopped by signal 11", "").unwrap();
        let list = list_in(&d);
        assert_eq!(list.len(), 2);
        // In the same second, by file name.
        assert_eq!(list[0].path, b);
        assert_eq!(list[1].program, "koreink-shell");
        assert_eq!(list[1].what, "panicked: oops");
        assert!(std::fs::read_to_string(&a).unwrap().contains("trace"));
        for _ in 0..KEPT + 3 {
            save_in(&d, "x/../y", "", "", "");
        }
        assert_eq!(list_in(&d).len(), KEPT);
        assert!(
            list_in(&d)
                .iter()
                .all(|r| r.path.parent() == Some(d.as_path()))
        );
        let _ = std::fs::remove_dir_all(&d);
    }
}
