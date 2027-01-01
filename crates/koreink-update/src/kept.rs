// SPDX-License-Identifier: MIT OR Apache-2.0
//! The versions this device keeps, to go back to (D132, `docs/23` "Going back").
//!
//! After an update of Kore Ink installs, the root helper moves the checked update (its signed list
//! and packages) into a folder of its own in [`DIR`], named by its version, and notes in
//! `state.toml` that this version still has to show it works. The shell marks it working once it
//! has run a while ([`mark_working`]). At each start of the device, `koreink-recovery boot` counts
//! the starts of a version that has not shown it works yet ([`on_boot`]), and goes back to the
//! last working one after [`MAX_STARTS`].
//!
//! Two folders are kept at most: the version that still has to show it works, and the last
//! working one. Every function takes the folder it works in, so it is tested in a temporary one.

use std::path::{Path, PathBuf};

/// Where kept versions are, owned by root and readable by everyone.
pub const DIR: &str = "/var/lib/koreink/versions"; // text-check: not for people (a path)
/// Starts that did not show the version works, before going back by itself.
pub const MAX_STARTS: u32 = 3;
const STATE: &str = "state.toml"; // text-check: not for people (a file name)
/// Longest state file read.
const MAX_STATE: u64 = 4096;

/// What `state.toml` says.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct State {
    /// The last version that ran well.
    pub working: Option<String>,
    /// The version the last update installed, until it shows it works.
    pub pending: Option<String>,
    /// How many times the device started with `pending` installed.
    pub starts: u32,
    /// The last time the device went back: from this version, to that one, and whether it went
    /// back by itself.
    pub went_back: Option<WentBack>,
}

/// A going back, to tell the person about.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WentBack {
    /// The version that did not work.
    pub from: String,
    /// The version installed again.
    pub to: String,
    /// True when it happened by itself at a start; false when the person chose it.
    pub by_itself: bool,
}

/// True for a version as package managers write them: letters, digits and `.+-_~:`.
pub fn valid_version(v: &str) -> bool {
    !v.is_empty()
        && v.len() <= 64
        && !v.starts_with('.')
        && v.chars()
            .all(|c| c.is_ascii_alphanumeric() || ".+-_~:".contains(c))
}

impl State {
    /// Read `text`. Anything damaged is left out.
    pub fn parse(text: &str) -> State {
        let Ok(doc) = text.parse::<toml_edit::DocumentMut>() else {
            return State::default();
        };
        let word = |key: &str| {
            doc.get(key)
                .and_then(|v| v.as_str())
                .filter(|s| valid_version(s))
                .map(str::to_owned)
        };
        let went_back = match (word("went-back-from"), word("went-back-to")) {
            (Some(from), Some(to)) => Some(WentBack {
                from,
                to,
                by_itself: doc
                    .get("went-back-by-itself")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(false),
            }),
            _ => None,
        };
        State {
            working: word("working"),
            pending: word("pending"),
            starts: doc
                .get("starts")
                .and_then(|v| v.as_integer())
                .and_then(|n| u32::try_from(n).ok())
                .unwrap_or(0),
            went_back,
        }
    }

    /// The file's text. Versions are checked words, so they need no escaping.
    pub fn text(&self) -> String {
        let mut s =
            String::from("# Written by Kore Ink's update and recovery helpers (docs/23).\n"); // text-check: not for people (a file comment)
        if let Some(w) = self.working.as_deref().filter(|v| valid_version(v)) {
            s.push_str(&format!("working = \"{w}\"\n")); // text-check: not for people (a file)
        }
        if let Some(p) = self.pending.as_deref().filter(|v| valid_version(v)) {
            s.push_str(&format!("pending = \"{p}\"\nstarts = {}\n", self.starts)); // text-check: not for people (a file)
        }
        if let Some(b) = &self.went_back
            && valid_version(&b.from)
            && valid_version(&b.to)
        {
            s.push_str(&format!(
                // text-check: not for people (log)
                "went-back-from = \"{}\"\nwent-back-to = \"{}\"\nwent-back-by-itself = {}\n", // text-check: not for people (a file)
                b.from, b.to, b.by_itself
            ));
        }
        s
    }
}

/// The state in `dir`; empty when there is none or it cannot be read.
pub fn read(dir: &Path) -> State {
    use std::io::Read as _;
    let mut text = String::new();
    let got = std::fs::File::open(dir.join(STATE))
        .and_then(|f| f.take(MAX_STATE).read_to_string(&mut text));
    match got {
        Ok(_) => State::parse(&text),
        Err(_) => State::default(),
    }
}

/// Write `state` into `dir`, whole or not at all.
pub fn write(dir: &Path, state: &State) -> std::io::Result<()> {
    use std::io::Write as _;
    use std::os::unix::fs::OpenOptionsExt as _;
    std::fs::create_dir_all(dir)?;
    let tmp = dir.join(".state.toml.new"); // text-check: not for people (a file name)
    let _ = std::fs::remove_file(&tmp);
    let mut f = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o644)
        .open(&tmp)?;
    f.write_all(state.text().as_bytes())?;
    f.sync_all()?;
    std::fs::rename(&tmp, dir.join(STATE))
}

/// The folder of a kept `version` in `dir`.
pub fn folder(dir: &Path, version: &str) -> Option<PathBuf> {
    valid_version(version).then(|| dir.join(version))
}

/// The versions kept in `dir`, sorted.
pub fn kept(dir: &Path) -> Vec<String> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut v: Vec<String> = entries
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
        .filter_map(|e| e.file_name().to_str().map(str::to_owned))
        .filter(|n| valid_version(n))
        .collect();
    v.sort();
    v
}

/// The version to offer going back to: the last working one, when it is kept and is not
/// `installed`.
pub fn back_to(dir: &Path, installed: Option<&str>) -> Option<String> {
    let s = read(dir);
    let w = s.working?;
    (Some(w.as_str()) != installed && kept(dir).contains(&w)).then_some(w)
}

/// Keep the update in `from`, which installed `version`, and note that it has yet to show it
/// works. `from` is moved, so it must be in the same file system as `dir`.
pub fn keep(dir: &Path, version: &str, from: &Path) -> std::io::Result<()> {
    let to = folder(dir, version).ok_or_else(|| std::io::Error::other("version"))?; // text-check: not for people (an error kind)
    std::fs::create_dir_all(dir)?;
    let mut state = read(dir);
    if state.working.as_deref() == Some(version) {
        // The same version again: it already works.
        state.pending = None;
        state.starts = 0;
    } else {
        state.pending = Some(version.to_owned());
        state.starts = 0;
    }
    if to.exists() {
        std::fs::remove_dir_all(&to)?;
    }
    std::fs::rename(from, &to)?;
    write(dir, &state)?;
    prune(dir, &state);
    Ok(())
}

/// The installed version runs well: it is the working one from now on. True when the state
/// changed.
pub fn mark_working(dir: &Path, installed: &str) -> std::io::Result<bool> {
    if !valid_version(installed) {
        return Ok(false);
    }
    let mut state = read(dir);
    if state.working.as_deref() == Some(installed) && state.pending.is_none() {
        return Ok(false);
    }
    state.working = Some(installed.to_owned());
    if state.pending.is_some() {
        state.pending = None;
        state.starts = 0;
    }
    write(dir, &state)?;
    prune(dir, &state);
    Ok(true)
}

/// Remove kept folders other than the working and the pending version.
fn prune(dir: &Path, state: &State) {
    for v in kept(dir) {
        let keep = state.working.as_deref() == Some(v.as_str())
            || state.pending.as_deref() == Some(v.as_str());
        if !keep {
            let _ = std::fs::remove_dir_all(dir.join(&v));
        }
    }
}

/// What a start of the device does about versions.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Boot {
    /// Nothing to do.
    Nothing,
    /// The pending version started this many times.
    Counted(u32),
    /// Go back from the pending version to the working one.
    GoBack {
        /// The version that did not show it works.
        from: String,
        /// The last working version, kept.
        to: String,
    },
}

/// Count a start of the device with `installed` (the main package's version), in `state`, and
/// say whether to go back. `kept` lists the kept versions.
pub fn on_boot(state: &mut State, installed: Option<&str>, kept: &[String]) -> Boot {
    let Some(pending) = state.pending.clone() else {
        return Boot::Nothing;
    };
    if installed != Some(pending.as_str()) {
        // Something else changed the packages since: nothing to count.
        state.pending = None;
        state.starts = 0;
        return Boot::Nothing;
    }
    state.starts = state.starts.saturating_add(1);
    match &state.working {
        Some(w) if state.starts > MAX_STARTS && *w != pending && kept.contains(w) => Boot::GoBack {
            from: pending,
            to: w.clone(),
        },
        _ => Boot::Counted(state.starts),
    }
}

/// The device went back from `from` to `to`: note it, so Home can say so.
pub fn went_back(dir: &Path, from: &str, to: &str, by_itself: bool) -> std::io::Result<()> {
    let mut state = read(dir);
    state.pending = None;
    state.starts = 0;
    state.working = Some(to.to_owned());
    state.went_back = Some(WentBack {
        from: from.to_owned(),
        to: to.to_owned(),
        by_itself,
    });
    write(dir, &state)?;
    // The version that did not work is not offered again.
    let _ = std::fs::remove_dir_all(dir.join(from));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!(
            "koreink-kept-{name}-{}", // text-check: not for people (a folder name)
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn update(base: &Path, v: &str) -> PathBuf {
        let d = base.join(format!("unpacked-{v}"));
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join("update.toml"), v).unwrap();
        d
    }

    #[test]
    fn state_reads_back() {
        let s = State {
            working: Some("0.1.0-r3".into()),
            pending: Some("0.1.0-r4".into()),
            starts: 2,
            went_back: Some(WentBack {
                from: "0.1.0-r5".into(),
                to: "0.1.0-r3".into(),
                by_itself: true,
            }),
        };
        assert_eq!(State::parse(&s.text()), s);
        assert_eq!(State::parse("nonsense ="), State::default());
        // A version that is not a plain word is left out, so it cannot name another folder.
        assert_eq!(State::parse("working = \"../etc\"\n").working, None);
    }

    #[test]
    fn an_update_is_kept_until_it_works() {
        let base = temp("keep");
        let dir = base.join("versions");
        mark_working(&dir, "1").unwrap();
        keep(&dir, "2", &update(&base, "2")).unwrap();
        let s = read(&dir);
        assert_eq!(s.working.as_deref(), Some("1"));
        assert_eq!(s.pending.as_deref(), Some("2"));
        // The first version came with the device, so there is nothing to go back to yet.
        assert_eq!(back_to(&dir, Some("2")), None);
        assert!(mark_working(&dir, "2").unwrap());
        assert_eq!(kept(&dir), vec!["2".to_owned()]);
        keep(&dir, "3", &update(&base, "3")).unwrap();
        assert_eq!(kept(&dir), vec!["2".to_owned(), "3".to_owned()]);
        assert_eq!(back_to(&dir, Some("3")), Some("2".to_owned()));
        // A third update before the second worked keeps the working one, not the one between.
        keep(&dir, "4", &update(&base, "4")).unwrap();
        assert_eq!(kept(&dir), vec!["2".to_owned(), "4".to_owned()]);
        assert!(!mark_working(&dir, "../x").unwrap());
        let _ = std::fs::remove_dir_all(base);
    }

    #[test]
    fn three_failed_starts_go_back() {
        let kept = vec!["2".to_owned(), "3".to_owned()];
        let mut s = State {
            working: Some("2".into()),
            pending: Some("3".into()),
            starts: 0,
            went_back: None,
        };
        for n in 1..=MAX_STARTS {
            assert_eq!(on_boot(&mut s, Some("3"), &kept), Boot::Counted(n));
        }
        assert_eq!(
            on_boot(&mut s, Some("3"), &kept),
            Boot::GoBack {
                from: "3".into(),
                to: "2".into()
            }
        );
        // Not when the working version was not kept.
        let mut s2 = State {
            working: Some("1".into()),
            pending: Some("3".into()),
            starts: MAX_STARTS,
            went_back: None,
        };
        assert_eq!(on_boot(&mut s2, Some("3"), &kept), Boot::Counted(4));
        // Packages changed by other means: nothing is counted.
        let mut s3 = State {
            working: Some("2".into()),
            pending: Some("3".into()),
            starts: 2,
            went_back: None,
        };
        assert_eq!(on_boot(&mut s3, Some("9"), &kept), Boot::Nothing);
        assert_eq!(s3.pending, None);
    }

    #[test]
    fn going_back_is_noted() {
        let base = temp("back");
        let dir = base.join("versions");
        mark_working(&dir, "2").unwrap();
        keep(&dir, "2", &update(&base, "2a")).unwrap();
        keep(&dir, "3", &update(&base, "3")).unwrap();
        went_back(&dir, "3", "2", true).unwrap();
        let s = read(&dir);
        assert_eq!(s.working.as_deref(), Some("2"));
        assert_eq!(s.pending, None);
        assert!(s.went_back.is_some_and(|b| b.by_itself && b.from == "3"));
        assert_eq!(kept(&dir), vec!["2".to_owned()]);
        let _ = std::fs::remove_dir_all(base);
    }
}
