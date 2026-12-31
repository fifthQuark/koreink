// SPDX-License-Identifier: MIT OR Apache-2.0
//! Backups and moving to another device (docs/24, D110).
//!
//! A backup is one file, made by one person from their own session, that holds what that person
//! needs to carry on reading somewhere else: their books, their notes, each book's details,
//! collections and status, their reading times, their settings, their own themes and plugins,
//! their catalogs and their dictionaries. It is a plain tar archive ending in `.koreink-backup`:
//!
//! - `koreink-backup.json` first: what is inside, who made it and when ([`Manifest`]).
//! - The files, under names that say what they are (see [`Part`] and [`places`]).
//! - `SHA256SUMS` last: the SHA-256 of every file before it. Nothing is brought back until every
//!   sum is right, so a damaged or cut-short file changes nothing.
//!
//! **What is left out,** on purpose: every password and sign-in (catalog passwords, the sync
//! account's key, what other plugins keep in their own folders), the PIN and the account's
//! password, Wi-Fi networks, other people's files, apps installed on the system, caches, removed
//! books waiting to be deleted, and books in folders outside the home folder, such as a memory
//! card. Since no secret is in it, the file is **not encrypted**: anyone who has it can read the
//! person's notes and see what they read, and the pages say so.
//!
//! **Several people.** Each person backs up and brings back only their own files, from their own
//! session, as an ordinary Linux user. Nothing here runs as root, creates a user or sets a PIN.
//!
//! **Bringing back** ([`restore`]) unpacks into a folder of its own first and checks every sum.
//! Only then are files put in place. A file that is already there and differs is moved aside to
//! `~/.local/share/koreink/backup/before-<time>/`, never deleted. Books already there are kept.
//! Catalogs are added to those already set up. Paths inside settings and notes are changed from
//! the old home folder and book folders to the new ones.

#![forbid(unsafe_code)]

mod make;
pub mod places;
mod read;

pub use make::{Item, MakeError, Options, Plan, file_name, make, plan};
pub use places::{Part, Places};
pub use read::{Contents, ReadError, Restored, check, open, restore};

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

/// The list of what is inside, the first file in a backup.
pub const MANIFEST: &str = "koreink-backup.json"; // text-check: not for people (a file name)
/// The sums of every file, the last file in a backup.
pub const SUMS: &str = "SHA256SUMS"; // text-check: not for people (a file name)
/// The end of a backup file's name.
pub const EXTENSION: &str = "koreink-backup"; // text-check: not for people (a file name)
/// The format written; files of a newer format are refused rather than half understood.
pub const FORMAT: u64 = 1;
/// Longest manifest read.
pub const MAX_MANIFEST: u64 = 1024 * 1024;
/// Longest list of sums read.
pub const MAX_SUMS: u64 = 64 * 1024 * 1024;
/// Most files in one backup.
pub const MAX_FILES: usize = 1_000_000;

/// `name` looks like a backup file.
pub fn looks_like_backup(name: &str) -> bool {
    name.rsplit_once('.')
        .is_some_and(|(stem, ext)| !stem.is_empty() && ext.eq_ignore_ascii_case(EXTENSION))
}

/// How far making or bringing back a backup is, shared with the page that shows it, and a way
/// to stop it.
#[derive(Debug, Clone, Default)]
pub struct Progress {
    done: Arc<AtomicU64>,
    total: Arc<AtomicU64>,
    stop: Arc<AtomicBool>,
}

impl Progress {
    /// Bytes done so far.
    pub fn done(&self) -> u64 {
        self.done.load(Ordering::Relaxed)
    }

    /// Bytes in all.
    pub fn total(&self) -> u64 {
        self.total.load(Ordering::Relaxed)
    }

    /// 0 to 100.
    pub fn percent(&self) -> u8 {
        let total = self.total();
        if total == 0 {
            return 0;
        }
        u8::try_from(self.done().min(total).saturating_mul(100) / total).unwrap_or(100)
    }

    /// Ask the work to stop. It stops at the next file and leaves nothing half done.
    pub fn stop(&self) {
        self.stop.store(true, Ordering::Relaxed);
    }

    /// The work was asked to stop.
    pub fn stopped(&self) -> bool {
        self.stop.load(Ordering::Relaxed)
    }

    fn start(&self, total: u64) {
        self.total.store(total, Ordering::Relaxed);
        self.done.store(0, Ordering::Relaxed);
    }

    fn add(&self, n: u64) {
        self.done.fetch_add(n, Ordering::Relaxed);
    }
}

/// A sign-in that does not come along and has to be given again after bringing a backup back.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SignIn {
    /// A catalog that had a user name or password, by its name.
    Catalog(String),
    /// The sync account (CrossPoint Sync or KOReader Sync), by its server.
    Sync(String),
    /// A plugin that keeps things of its own, such as a sign-in, by its id. It has to be set up
    /// again.
    Plugin(String),
}

impl SignIn {
    fn to_json(&self) -> serde_json::Value {
        let (kind, name) = match self {
            SignIn::Catalog(n) => ("catalog", n),
            SignIn::Sync(n) => ("sync", n),
            SignIn::Plugin(n) => ("plugin", n),
        };
        serde_json::json!({"kind": kind, "name": name})
    }

    fn from_json(v: &serde_json::Value) -> Option<SignIn> {
        let name = v.get("name")?.as_str()?.to_owned();
        if name.chars().count() > 200 {
            return None;
        }
        match v.get("kind")?.as_str()? {
            "catalog" => Some(SignIn::Catalog(name)),
            "sync" => Some(SignIn::Sync(name)),
            "plugin" => Some(SignIn::Plugin(name)),
            _ => None,
        }
    }
}

/// Files and bytes in each part.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Sizes {
    /// By [`Part`], in [`Part::ALL`]'s order: (files, bytes).
    pub parts: [(u64, u64); Part::ALL.len()],
}

impl Sizes {
    /// Files and bytes of one part.
    pub fn of(&self, part: Part) -> (u64, u64) {
        self.parts.get(part.index()).copied().unwrap_or_default()
    }

    /// Bytes in all.
    pub fn bytes(&self) -> u64 {
        self.parts.iter().map(|(_, b)| *b).sum()
    }

    fn add(&mut self, part: Part, bytes: u64) {
        if let Some(p) = self.parts.get_mut(part.index()) {
            p.0 += 1;
            p.1 += bytes;
        }
    }
}

/// What a backup says about itself, in `koreink-backup.json`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Manifest {
    /// Kore Ink's version that made it.
    pub version: String,
    /// When, in seconds since 1970.
    pub made: i64,
    /// The person's name as Kore Ink showed it, for the pages.
    pub person: String,
    /// Their home folder then, to change paths to the new one.
    pub home: String,
    /// Their book folders then; the first is the main one.
    pub folders: Vec<String>,
    /// Book files are inside, not only their notes.
    pub books: bool,
    /// Files and bytes in each part.
    pub sizes: Sizes,
    /// Sign-ins to give again.
    pub sign_in_again: Vec<SignIn>,
    /// Book folders left out because they are outside the home folder.
    pub folders_left_out: Vec<String>,
}

impl Manifest {
    fn to_json(&self) -> serde_json::Value {
        let parts: serde_json::Map<String, serde_json::Value> = Part::ALL
            .iter()
            .map(|p| {
                let (files, bytes) = self.sizes.of(*p);
                (p.key().to_owned(), serde_json::json!([files, bytes]))
            })
            .collect();
        serde_json::json!({
            "format": FORMAT,
            "kind": "koreink-backup",
            "version": self.version,
            "made": self.made,
            "person": self.person,
            "home": self.home,
            "folders": self.folders,
            "books": self.books,
            "parts": parts,
            "sign_in_again": self.sign_in_again.iter().map(SignIn::to_json).collect::<Vec<_>>(),
            "folders_left_out": self.folders_left_out,
        })
    }

    fn from_json(v: &serde_json::Value) -> Result<Manifest, ReadError> {
        if v.get("kind").and_then(serde_json::Value::as_str) != Some("koreink-backup") {
            return Err(ReadError::NotABackup);
        }
        match v.get("format").and_then(serde_json::Value::as_u64) {
            Some(FORMAT) => {}
            Some(f) if f > FORMAT => return Err(ReadError::Newer),
            _ => return Err(ReadError::NotABackup),
        }
        let text = |k: &str| -> String {
            v.get(k)
                .and_then(serde_json::Value::as_str)
                .unwrap_or_default()
                .chars()
                .take(4096)
                .collect()
        };
        let list = |k: &str| -> Vec<String> {
            v.get(k)
                .and_then(serde_json::Value::as_array)
                .map(|a| {
                    a.iter()
                        .filter_map(serde_json::Value::as_str)
                        .take(1000)
                        .map(str::to_owned)
                        .collect()
                })
                .unwrap_or_default()
        };
        let mut sizes = Sizes::default();
        if let Some(parts) = v.get("parts").and_then(serde_json::Value::as_object) {
            for p in Part::ALL {
                if let Some(a) = parts.get(p.key()).and_then(serde_json::Value::as_array)
                    && let (Some(f), Some(b)) = (
                        a.first().and_then(serde_json::Value::as_u64),
                        a.get(1).and_then(serde_json::Value::as_u64),
                    )
                    && let Some(slot) = sizes.parts.get_mut(p.index())
                {
                    *slot = (f, b);
                }
            }
        }
        let folders = list("folders");
        let home = text("home");
        if folders.is_empty() || !home.starts_with('/') {
            return Err(ReadError::NotABackup);
        }
        Ok(Manifest {
            version: text("version"),
            made: v
                .get("made")
                .and_then(serde_json::Value::as_i64)
                .unwrap_or(0),
            person: text("person"),
            home,
            folders,
            books: v
                .get("books")
                .and_then(serde_json::Value::as_bool)
                .unwrap_or(false),
            sizes,
            sign_in_again: v
                .get("sign_in_again")
                .and_then(serde_json::Value::as_array)
                .map(|a| a.iter().take(1000).filter_map(SignIn::from_json).collect())
                .unwrap_or_default(),
            folders_left_out: list("folders_left_out"),
        })
    }
}

/// Seconds since 1970.
pub fn now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_secs()).unwrap_or(i64::MAX))
}

/// Free bytes where `dir` is.
pub fn free_space(dir: &std::path::Path) -> Option<u64> {
    let s = rustix::fs::statvfs(dir).ok()?;
    Some(s.f_bavail.saturating_mul(s.f_frsize))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn backup_names() {
        assert!(looks_like_backup("Erez 2026-12-30.koreink-backup"));
        assert!(looks_like_backup("a.KOREINK-BACKUP"));
        assert!(!looks_like_backup(".koreink-backup"));
        assert!(!looks_like_backup("book.epub"));
    }

    #[test]
    fn manifest_round_trip_and_refusals() {
        let mut sizes = Sizes::default();
        sizes.add(Part::Books, 10);
        sizes.add(Part::Notes, 3);
        let m = Manifest {
            version: "0.1.0".into(),
            made: 5,
            person: "Erez".into(),
            home: "/home/erez".into(),
            folders: vec!["/home/erez/Books".into()],
            books: true,
            sizes,
            sign_in_again: vec![SignIn::Catalog("Calibre".into()), SignIn::Sync("s".into())],
            folders_left_out: vec!["/media/card/Books".into()],
        };
        assert_eq!(Manifest::from_json(&m.to_json()).ok(), Some(m.clone()));
        let mut newer = m.to_json();
        newer["format"] = serde_json::json!(FORMAT + 1);
        assert!(matches!(Manifest::from_json(&newer), Err(ReadError::Newer)));
        let mut other = m.to_json();
        other["kind"] = serde_json::json!("something-else");
        assert!(matches!(
            Manifest::from_json(&other),
            Err(ReadError::NotABackup)
        ));
    }

    #[test]
    fn progress_percent() {
        let p = Progress::default();
        assert_eq!(p.percent(), 0);
        p.start(200);
        p.add(50);
        assert_eq!(p.percent(), 25);
        p.add(500);
        assert_eq!(p.percent(), 100);
    }
}
