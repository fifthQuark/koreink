// SPDX-License-Identifier: MIT OR Apache-2.0
//! The library database, `~/.local/share/koreink/library.db`: one row for each book found in the
//! book folders, known by its fingerprint, with its details, status and when it was last opened.
//! A book whose file goes away keeps its row, so its status comes back with it (docs/19).

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use rusqlite::{Connection, OptionalExtension, params};

use crate::details::{self, Details};
use crate::fingerprint::fingerprint;

/// Deepest folder nesting looked into.
const MAX_DEPTH: usize = 16;
/// Most files looked at in one scan.
const MAX_FILES: usize = 200_000;
/// Largest cover kept.
pub(crate) const MAX_COVER: usize = 8 * 1024 * 1024;
/// The library's own note of how covers were last looked for, and its value now: books read
/// with an older way that found no cover are looked at again.
const COVER_FINDER_KEY: &str = "cover_finder"; // text-check: not for people
const COVER_FINDER: &str = "2"; // text-check: not for people

const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS books (
    id INTEGER PRIMARY KEY,
    fingerprint TEXT NOT NULL UNIQUE,
    path TEXT NOT NULL,
    size INTEGER NOT NULL,
    modified INTEGER NOT NULL,
    format TEXT NOT NULL,
    title TEXT NOT NULL,
    authors TEXT NOT NULL,
    author_sort TEXT NOT NULL,
    series TEXT,
    series_number REAL,
    language TEXT,
    year INTEGER,
    cover TEXT,
    status TEXT NOT NULL DEFAULT 'not-started',
    added INTEGER NOT NULL,
    opened INTEGER,
    present INTEGER NOT NULL DEFAULT 1
);
CREATE INDEX IF NOT EXISTS books_opened ON books (opened);
CREATE INDEX IF NOT EXISTS books_path ON books (path);
CREATE TABLE IF NOT EXISTS collections (
    id INTEGER PRIMARY KEY,
    name TEXT NOT NULL UNIQUE,
    created INTEGER NOT NULL
);
CREATE TABLE IF NOT EXISTS collection_books (
    collection INTEGER NOT NULL REFERENCES collections (id) ON DELETE CASCADE,
    fingerprint TEXT NOT NULL,
    added INTEGER NOT NULL,
    PRIMARY KEY (collection, fingerprint)
);
CREATE TABLE IF NOT EXISTS removed (
    fingerprint TEXT PRIMARY KEY,
    original TEXT NOT NULL,
    stored TEXT NOT NULL,
    removed INTEGER NOT NULL
);
CREATE TABLE IF NOT EXISTS prefs (
    key TEXT PRIMARY KEY,
    value TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS edits (
    fingerprint TEXT NOT NULL,
    field TEXT NOT NULL,
    value TEXT NOT NULL,
    PRIMARY KEY (fingerprint, field)
);
PRAGMA user_version = 4;
";

/// A book's status (docs/10, Book status).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    /// Not opened yet.
    NotStarted,
    /// Being read.
    Reading,
    /// Set aside for now.
    Paused,
    /// Read to the end.
    Finished,
    /// Left unfinished.
    DidNotFinish,
}

impl Status {
    /// How it is stored.
    pub fn key(self) -> &'static str {
        match self {
            Status::NotStarted => "not-started",
            Status::Reading => "reading",
            Status::Paused => "paused",
            Status::Finished => "finished",
            Status::DidNotFinish => "did-not-finish",
        }
    }

    /// The status stored as `k`; anything else is Not started.
    pub fn from_key(k: &str) -> Status {
        match k {
            "reading" => Status::Reading,
            "paused" => Status::Paused,
            "finished" => Status::Finished,
            "did-not-finish" => Status::DidNotFinish,
            _ => Status::NotStarted,
        }
    }
}

/// One book, as the library knows it.
#[derive(Debug, Clone, PartialEq)]
pub struct Book {
    /// The fingerprint of its content.
    pub fingerprint: String,
    /// Where the file is.
    pub path: PathBuf,
    /// Lower-case file extension.
    pub format: String,
    /// Title.
    pub title: String,
    /// Authors.
    pub authors: Vec<String>,
    /// How each author sorts, such as "Marlowe, Adela", one for each of `authors`.
    pub author_sort: Vec<String>,
    /// Series and number.
    pub series: Option<(String, Option<f64>)>,
    /// The cover picture, when the book has one.
    pub cover: Option<PathBuf>,
    /// Status.
    pub status: Status,
    /// When it was last opened, in seconds since 1970.
    pub opened: Option<i64>,
    /// When it was first found, in seconds since 1970.
    pub added: i64,
    /// File size in bytes.
    pub size: u64,
    /// Language code from the file, such as `en`.
    pub language: Option<String>,
    /// Year published, from the file.
    pub year: Option<i32>,
}

/// A book removed from the device and kept for [`KEEP_REMOVED`] seconds (docs/19).
#[derive(Debug, Clone, PartialEq)]
pub struct Removed {
    /// The book as it was.
    pub book: Book,
    /// When it was removed, in seconds since 1970.
    pub when: i64,
}

/// How long a removed book is kept before it is deleted: 30 days.
pub const KEEP_REMOVED: i64 = 30 * 24 * 60 * 60;

/// A collection: a group the person makes (docs/19).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Collection {
    /// Its number in the database.
    pub id: i64,
    /// Its name.
    pub name: String,
    /// How many of its books are on the device.
    pub count: u64,
}

/// What a scan found.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Scan {
    /// New books.
    pub added: usize,
    /// Books found at a new place.
    pub moved: usize,
    /// Books whose file is gone.
    pub gone: usize,
}

/// Why the library could not be used.
#[derive(Debug)]
pub enum LibraryError {
    /// The database.
    Db(rusqlite::Error),
    /// A file or folder.
    Io(std::io::Error),
}

impl From<rusqlite::Error> for LibraryError {
    fn from(e: rusqlite::Error) -> Self {
        LibraryError::Db(e)
    }
}

impl From<std::io::Error> for LibraryError {
    fn from(e: std::io::Error) -> Self {
        LibraryError::Io(e)
    }
}

impl std::fmt::Display for LibraryError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            LibraryError::Db(e) => e.fmt(f),
            LibraryError::Io(e) => e.fmt(f),
        }
    }
}

/// Kore Ink's own data folder, `~/.local/share/koreink`.
pub fn data_dir() -> PathBuf {
    let home = std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_default();
    std::env::var_os("XDG_DATA_HOME")
        .map_or_else(|| home.join(".local/share"), PathBuf::from)
        .join("koreink")
}

/// Where removed books are kept for 30 days: `~/.local/share/koreink/removed` (docs/19).
pub fn removed_store() -> PathBuf {
    data_dir().join("removed")
}

/// Seconds since 1970.
pub fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_secs()).unwrap_or(i64::MAX))
}

fn modified(meta: &std::fs::Metadata) -> i64 {
    meta.modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map_or(0, |d| i64::try_from(d.as_secs()).unwrap_or(i64::MAX))
}

fn path_text(p: &Path) -> Option<&str> {
    p.to_str()
}

/// The library database.
#[derive(Debug)]
pub struct Library {
    pub(crate) db: Connection,
    pub(crate) covers: PathBuf,
}

/// The columns [`Library::row`] reads, in its order, then `$rest`. They come from
/// `shown_books`: each book's own details with the person's edits over them (docs/19), so every
/// page shows the same title.
macro_rules! select_books {
    ($rest:literal) => {
        concat!(
            "SELECT fingerprint, path, format, title, authors, series, series_number, cover, status, opened, author_sort, added, size, language, year FROM shown_books ",
            $rest
        )
    };
}
pub(crate) use select_books;

impl Library {
    /// Open, or make, the database at `db`. Covers are kept in `covers`.
    pub fn open(db: &Path, covers: &Path) -> Result<Library, LibraryError> {
        if let Some(dir) = db.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let conn = Connection::open(db)?;
        // Long enough for another scan of every folder, with its covers, to finish first.
        conn.busy_timeout(std::time::Duration::from_secs(30))?;
        // Turning WAL on takes a lock even when it is on already, which a second program
        // opening at the same moment would see as "database is locked".
        let mode: String = conn.query_row("PRAGMA journal_mode", [], |r| r.get(0))?;
        if !mode.eq_ignore_ascii_case("wal") {
            conn.execute_batch("PRAGMA journal_mode = WAL;")?;
        }
        conn.execute_batch("PRAGMA foreign_keys = ON;")?;
        conn.execute_batch(SCHEMA)?;
        conn.execute_batch(crate::edits::SHOWN_BOOKS)?;
        Ok(Library {
            db: conn,
            covers: covers.to_owned(),
        })
    }

    /// The usual places: `~/.local/share/koreink/library.db` and `~/.cache/koreink/covers`.
    pub fn open_default() -> Result<Library, LibraryError> {
        let home = std::env::var_os("HOME")
            .map(PathBuf::from)
            .unwrap_or_default();
        let cache =
            std::env::var_os("XDG_CACHE_HOME").map_or_else(|| home.join(".cache"), PathBuf::from);
        Library::open(
            &data_dir().join("library.db"),
            &cache.join("koreink/covers"),
        )
    }
    pub(crate) fn row(&self, r: &rusqlite::Row<'_>) -> rusqlite::Result<Book> {
        let authors: String = r.get(4)?;
        let series: Option<String> = r.get(5)?;
        let cover: Option<String> = r.get(7)?;
        let status: String = r.get(8)?;
        let author_sort: String = r.get(10)?;
        Ok(Book {
            fingerprint: r.get(0)?,
            path: PathBuf::from(r.get::<_, String>(1)?),
            format: r.get(2)?,
            title: r.get(3)?,
            authors: authors
                .lines()
                .filter(|l| !l.is_empty())
                .map(str::to_owned)
                .collect(),
            series: series.map(|s| (s, r.get::<_, Option<f64>>(6).ok().flatten())),
            cover: cover.map(|c| self.covers.join(c)),
            status: Status::from_key(&status),
            opened: r.get(9)?,
            author_sort: author_sort
                .lines()
                .filter(|l| !l.is_empty())
                .map(str::to_owned)
                .collect(),
            added: r.get(11)?,
            size: u64::try_from(r.get::<_, i64>(12)?).unwrap_or(0),
            language: r.get(13)?,
            year: r.get(14)?,
        })
    }

    pub(crate) fn query(
        &self,
        sql: &str,
        args: impl rusqlite::Params,
    ) -> Result<Vec<Book>, LibraryError> {
        let mut st = self.db.prepare(sql)?;
        let rows = st.query_map(args, |r| self.row(r))?;
        Ok(rows.collect::<Result<Vec<_>, _>>()?)
    }

    /// Look through `folders`, nested folders too, and bring the database up to date.
    pub fn scan(&mut self, folders: &[PathBuf]) -> Result<Scan, LibraryError> {
        let mut found = Vec::new();
        for f in folders {
            walk(f, 0, &mut found);
        }
        let mut known: HashMap<String, (String, i64, i64)> = HashMap::new();
        {
            let mut st = self
                .db
                .prepare("SELECT path, fingerprint, size, modified FROM books WHERE present = 1")?;
            let rows = st.query_map([], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    (r.get::<_, String>(1)?, r.get(2)?, r.get(3)?),
                ))
            })?;
            for row in rows {
                let (p, v) = row?;
                known.insert(p, v);
            }
        }
        // Books read before covers were also looked for on the cover page have their cover
        // looked for again, once (D85).
        let look_again: HashSet<String> =
            if self.pref(COVER_FINDER_KEY)?.as_deref() == Some(COVER_FINDER) {
                HashSet::new()
            } else {
                let mut st = self
                    .db
                    .prepare("SELECT fingerprint FROM books WHERE present = 1 AND cover IS NULL")?;
                let rows = st.query_map([], |r| r.get::<_, String>(0))?;
                rows.collect::<Result<_, _>>()?
            };
        let mut scan = Scan::default();
        let mut seen: HashSet<String> = HashSet::new();
        let mut new_covers = Vec::new();
        let mut returned: Vec<PathBuf> = Vec::new();
        // Immediate, so a second scan waits its turn (busy_timeout) instead of failing with
        // "database is locked" when both read first and then write.
        let tx = self
            .db
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        let time = now();
        for (path, meta) in found {
            let Some(text) = path_text(&path) else {
                continue;
            };
            let size = i64::try_from(meta.len()).unwrap_or(i64::MAX);
            let when = modified(&meta);
            if let Some((fp, s, m)) = known.get(text)
                && *s == size
                && *m == when
            {
                seen.insert(fp.clone());
                if look_again.contains(fp)
                    && let Some((b, ext)) = details::read(&path)
                        .cover
                        .filter(|(b, _)| b.len() <= MAX_COVER)
                {
                    let name = format!("{fp}.{ext}"); // text-check: not for people
                    tx.execute(
                        "UPDATE books SET cover = ?2 WHERE fingerprint = ?1",
                        params![fp, name],
                    )?;
                    new_covers.push((name, b));
                }
                continue;
            }
            let Ok(fp) = fingerprint(&path) else { continue };
            if !seen.insert(fp.clone()) {
                continue; // A second copy of a book already found in this scan.
            }
            let old: Option<String> = tx
                .query_row(
                    "SELECT path FROM books WHERE fingerprint = ?1",
                    [&fp],
                    |r| r.get(0),
                )
                .optional()?;
            match old {
                Some(old) => {
                    tx.execute(
                        "UPDATE books SET path = ?2, size = ?3, modified = ?4, present = 1 WHERE fingerprint = ?1",
                        params![fp, text, size, when],
                    )?;
                    if old != text {
                        scan.moved += 1;
                    }
                    // A removed book that came back, such as downloaded again: its kept copy goes.
                    let stored: Option<String> = tx
                        .query_row(
                            "SELECT stored FROM removed WHERE fingerprint = ?1",
                            [&fp],
                            |r| r.get(0),
                        )
                        .optional()?;
                    if let Some(stored) = stored {
                        tx.execute("DELETE FROM removed WHERE fingerprint = ?1", [&fp])?;
                        returned.push(PathBuf::from(stored));
                    }
                }
                None => {
                    let d: Details = details::read(&path);
                    let cover =
                        d.cover
                            .as_ref()
                            .filter(|(b, _)| b.len() <= MAX_COVER)
                            .map(|(b, ext)| {
                                let name = format!("{fp}.{ext}"); // text-check: not for people
                                new_covers.push((name.clone(), b.clone()));
                                name
                            });
                    let sort: Vec<String> = d
                        .authors
                        .iter()
                        .zip(&d.author_sort)
                        .map(|(a, s)| s.clone().unwrap_or_else(|| default_sort(a)))
                        .collect();
                    tx.execute(
                        "INSERT INTO books (fingerprint, path, size, modified, format, title, authors, author_sort, series,
                         series_number, language, year, cover, added) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)",
                        params![
                            fp,
                            text,
                            size,
                            when,
                            d.format,
                            d.title,
                            d.authors.join("\n"),
                            sort.join("\n"),
                            d.series.as_ref().map(|s| s.0.clone()),
                            d.series.as_ref().and_then(|s| s.1),
                            d.language,
                            d.year,
                            cover,
                            time
                        ],
                    )?;
                    scan.added += 1;
                }
            }
        }
        let gone: Vec<String> = known
            .values()
            .map(|v| v.0.clone())
            .filter(|fp| !seen.contains(fp))
            .collect();
        for fp in &gone {
            tx.execute("UPDATE books SET present = 0 WHERE fingerprint = ?1", [fp])?;
        }
        scan.gone = gone.len();
        tx.execute(
            "INSERT INTO prefs (key, value) VALUES (?1, ?2) ON CONFLICT (key) DO UPDATE SET value = ?2",
            params![COVER_FINDER_KEY, COVER_FINDER],
        )?;
        tx.commit()?;
        for stored in returned {
            let _ = std::fs::remove_file(&stored);
            if let Some(dir) = stored.parent() {
                let _ = std::fs::remove_dir(dir);
            }
        }
        if !new_covers.is_empty() {
            std::fs::create_dir_all(&self.covers)?;
            for (name, bytes) in new_covers {
                let dest = self.covers.join(&name);
                let tmp = self.covers.join(format!(".{name}.tmp")); // text-check: not for people
                std::fs::write(&tmp, bytes)?;
                std::fs::rename(&tmp, &dest)?;
            }
        }
        Ok(scan)
    }

    /// The book to continue: the last opened one whose status is Reading.
    pub fn current(&self) -> Result<Option<Book>, LibraryError> {
        let sql = select_books!(
            "WHERE present = 1 AND status = 'reading' AND opened IS NOT NULL ORDER BY opened DESC LIMIT 1"
        );
        Ok(self.query(sql, [])?.into_iter().next())
    }

    /// Opened books, most recent first, leaving out `skip`.
    pub fn recent(&self, limit: usize, skip: Option<&str>) -> Result<Vec<Book>, LibraryError> {
        let sql = select_books!(
            "WHERE present = 1 AND opened IS NOT NULL AND fingerprint IS NOT ?1
             ORDER BY opened DESC LIMIT ?2"
        );
        let mut books = self.query(sql, params![skip, i64::try_from(limit).unwrap_or(i64::MAX)])?;
        // Fill up with the newest books never opened, so a new device is not empty.
        if books.len() < limit {
            let sql = select_books!(
                "WHERE present = 1 AND opened IS NULL ORDER BY added DESC, title LIMIT ?1"
            );
            let more = self.query(sql, [i64::try_from(limit - books.len()).unwrap_or(0)])?;
            books.extend(more);
        }
        Ok(books)
    }

    /// How many books are on the device.
    pub fn count(&self) -> Result<u64, LibraryError> {
        let n: i64 =
            self.db
                .query_row("SELECT count(*) FROM books WHERE present = 1", [], |r| {
                    r.get(0)
                })?;
        Ok(u64::try_from(n).unwrap_or(0))
    }

    /// The book on the device whose file is at `path`.
    pub fn book_at(&self, path: &Path) -> Result<Option<Book>, LibraryError> {
        let Some(text) = path_text(path) else {
            return Ok(None);
        };
        Ok(self
            .query(select_books!("WHERE present = 1 AND path = ?1"), [text])?
            .into_iter()
            .next())
    }

    /// The book with this fingerprint.
    pub fn book(&self, fingerprint: &str) -> Result<Option<Book>, LibraryError> {
        let sql = select_books!("WHERE fingerprint = ?1");
        Ok(self.query(sql, [fingerprint])?.into_iter().next())
    }

    /// Note that the book was opened at `when`. A book that was Not started or Paused becomes
    /// Reading; Finished and Did not finish stay as they are (docs/10).
    pub fn opened(&mut self, fingerprint: &str, when: i64) -> Result<Option<Status>, LibraryError> {
        let before = self.book(fingerprint)?.map(|b| b.status);
        self.db.execute(
            "UPDATE books SET opened = ?2,
             status = CASE WHEN status IN ('not-started', 'paused') THEN 'reading' ELSE status END
             WHERE fingerprint = ?1",
            params![fingerprint, when],
        )?;
        let after = self.book(fingerprint)?.map(|b| b.status);
        Ok(after.filter(|a| Some(*a) != before))
    }

    /// Give a book with no cover of its own the picture `bytes`, such as one the sync server
    /// found (D91). A book that has a cover keeps it. Returns whether it was set.
    pub fn set_found_cover(
        &mut self,
        fingerprint: &str,
        bytes: &[u8],
    ) -> Result<bool, LibraryError> {
        let Some(ext) = picture_ext(bytes) else {
            return Ok(false);
        };
        if bytes.len() > MAX_COVER || fingerprint.contains(['/', '.']) {
            return Ok(false);
        }
        match self.book(fingerprint)? {
            Some(b) if b.cover.is_none() => {}
            _ => return Ok(false),
        }
        let name = format!("{fingerprint}.{ext}"); // text-check: not for people
        std::fs::create_dir_all(&self.covers)?;
        let tmp = self.covers.join(format!(".{name}.tmp")); // text-check: not for people
        std::fs::write(&tmp, bytes)?;
        std::fs::rename(&tmp, self.covers.join(&name))?;
        self.db.execute(
            "UPDATE books SET cover = ?2 WHERE fingerprint = ?1",
            params![fingerprint, name],
        )?;
        Ok(true)
    }

    /// Set a book's status.
    pub fn set_status(&mut self, fingerprint: &str, status: Status) -> Result<(), LibraryError> {
        self.db.execute(
            "UPDATE books SET status = ?2 WHERE fingerprint = ?1",
            params![fingerprint, status.key()],
        )?;
        Ok(())
    }
}

impl Library {
    /// Every book on the device, in no set order.
    pub fn all(&self) -> Result<Vec<Book>, LibraryError> {
        self.query(select_books!("WHERE present = 1"), [])
    }

    /// The collections, by name, with how many of their books are on the device.
    pub fn collections(&self) -> Result<Vec<Collection>, LibraryError> {
        let mut st = self.db.prepare(
            "SELECT c.id, c.name, count(b.id) FROM collections c
             LEFT JOIN collection_books cb ON cb.collection = c.id
             LEFT JOIN books b ON b.fingerprint = cb.fingerprint AND b.present = 1
             GROUP BY c.id ORDER BY c.name",
        )?;
        let rows = st.query_map([], |r| {
            Ok(Collection {
                id: r.get(0)?,
                name: r.get(1)?,
                count: u64::try_from(r.get::<_, i64>(2)?).unwrap_or(0),
            })
        })?;
        Ok(rows.collect::<Result<Vec<_>, _>>()?)
    }

    /// The books of a collection that are on the device, last added first.
    pub fn collection_books(&self, collection: i64) -> Result<Vec<Book>, LibraryError> {
        self.query(
            select_books!(
                "WHERE present = 1 AND fingerprint IN (SELECT fingerprint FROM collection_books WHERE collection = ?1)
                 ORDER BY (SELECT added FROM collection_books c WHERE c.collection = ?1 AND c.fingerprint = shown_books.fingerprint) DESC"
            ),
            [collection],
        )
    }

    /// The collections a book is in.
    pub fn book_collections(&self, fingerprint: &str) -> Result<Vec<i64>, LibraryError> {
        let mut st = self
            .db
            .prepare("SELECT collection FROM collection_books WHERE fingerprint = ?1")?;
        let rows = st.query_map([fingerprint], |r| r.get(0))?;
        Ok(rows.collect::<Result<Vec<_>, _>>()?)
    }

    /// Every book's collections, by fingerprint.
    pub fn memberships(&self) -> Result<std::collections::HashMap<String, Vec<i64>>, LibraryError> {
        let mut st = self
            .db
            .prepare("SELECT fingerprint, collection FROM collection_books ORDER BY collection")?;
        let rows = st.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?)))?;
        let mut out: std::collections::HashMap<String, Vec<i64>> = std::collections::HashMap::new();
        for row in rows {
            let (fp, c) = row?;
            out.entry(fp).or_default().push(c);
        }
        Ok(out)
    }

    /// Make a collection, or find the one with that name. Names are trimmed; an empty one is refused.
    pub fn new_collection(&mut self, name: &str) -> Result<Option<i64>, LibraryError> {
        let name = name.trim();
        if name.is_empty() {
            return Ok(None);
        }
        self.db.execute(
            "INSERT INTO collections (name, created) VALUES (?1, ?2) ON CONFLICT (name) DO NOTHING",
            params![name, now()],
        )?;
        Ok(Some(self.db.query_row(
            "SELECT id FROM collections WHERE name = ?1",
            [name],
            |r| r.get(0),
        )?))
    }

    /// Put a book in a collection, or take it out. A series is never changed by this (docs/19).
    pub fn set_in_collection(
        &mut self,
        collection: i64,
        fingerprint: &str,
        inside: bool,
    ) -> Result<(), LibraryError> {
        if inside {
            self.db.execute(
                "INSERT INTO collection_books (collection, fingerprint, added) VALUES (?1, ?2, ?3)
                 ON CONFLICT DO NOTHING",
                params![collection, fingerprint, now()],
            )?;
        } else {
            self.db.execute(
                "DELETE FROM collection_books WHERE collection = ?1 AND fingerprint = ?2",
                params![collection, fingerprint],
            )?;
        }
        Ok(())
    }

    /// Remove a collection. Its books stay.
    pub fn delete_collection(&mut self, collection: i64) -> Result<(), LibraryError> {
        self.db
            .execute("DELETE FROM collections WHERE id = ?1", [collection])?;
        Ok(())
    }
}

impl Library {
    /// A setting kept with the library, such as how the Library tab is sorted.
    pub fn pref(&self, key: &str) -> Result<Option<String>, LibraryError> {
        Ok(self
            .db
            .query_row("SELECT value FROM prefs WHERE key = ?1", [key], |r| {
                r.get(0)
            })
            .optional()?)
    }

    /// Keep a setting; `None` removes it.
    pub fn set_pref(&mut self, key: &str, value: Option<&str>) -> Result<(), LibraryError> {
        match value {
            Some(v) => self.db.execute(
                "INSERT INTO prefs (key, value) VALUES (?1, ?2) ON CONFLICT (key) DO UPDATE SET value = ?2",
                params![key, v],
            )?,
            None => self.db.execute("DELETE FROM prefs WHERE key = ?1", [key])?,
        };
        Ok(())
    }

    /// Move a book's file into `store`, to be kept for 30 days (docs/19). Its row, status,
    /// collections and notes stay, and KOReader's `.sdr` folder beside it is left where it is, so
    /// they are all there if the book comes back.
    pub fn remove(&mut self, fingerprint: &str, store: &Path) -> Result<(), LibraryError> {
        let Some(book) = self.book(fingerprint)? else {
            return Ok(());
        };
        let dir = store.join(fingerprint);
        std::fs::create_dir_all(&dir)?;
        let name = book
            .path
            .file_name()
            .map_or_else(|| std::ffi::OsString::from("book"), ToOwned::to_owned);
        let dest = dir.join(name);
        move_file(&book.path, &dest)?;
        let (Some(original), Some(stored)) = (path_text(&book.path), path_text(&dest)) else {
            return Err(LibraryError::Io(std::io::Error::other("path is not text")));
        };
        self.db.execute(
            "INSERT INTO removed (fingerprint, original, stored, removed) VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT (fingerprint) DO UPDATE SET original = ?2, stored = ?3, removed = ?4",
            params![fingerprint, original, stored, now()],
        )?;
        self.db.execute(
            "UPDATE books SET present = 0 WHERE fingerprint = ?1",
            [fingerprint],
        )?;
        Ok(())
    }

    /// Removed books, last removed first.
    pub fn removed(&self) -> Result<Vec<Removed>, LibraryError> {
        let mut st = self
            .db
            .prepare("SELECT fingerprint, removed FROM removed ORDER BY removed DESC")?;
        let rows: Vec<(String, i64)> = st
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<Result<_, _>>()?;
        let mut out = Vec::new();
        for (fp, when) in rows {
            if let Some(book) = self.book(&fp)? {
                out.push(Removed { book, when });
            }
        }
        Ok(out)
    }

    /// Put a removed book back where it was, or beside it with a number when that name is taken.
    pub fn bring_back(&mut self, fingerprint: &str) -> Result<Option<PathBuf>, LibraryError> {
        let row: Option<(String, String)> = self
            .db
            .query_row(
                "SELECT original, stored FROM removed WHERE fingerprint = ?1",
                [fingerprint],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?;
        let Some((original, stored)) = row else {
            return Ok(None);
        };
        let dest = free_name(Path::new(&original));
        if let Some(dir) = dest.parent() {
            std::fs::create_dir_all(dir)?;
        }
        move_file(Path::new(&stored), &dest)?;
        if let Some(dir) = Path::new(&stored).parent() {
            let _ = std::fs::remove_dir(dir);
        }
        let meta = std::fs::metadata(&dest)?;
        let text = path_text(&dest)
            .ok_or_else(|| LibraryError::Io(std::io::Error::other("path is not text")))?;
        self.db.execute(
            "UPDATE books SET path = ?2, present = 1, size = ?3, modified = ?4 WHERE fingerprint = ?1",
            params![fingerprint, text, i64::try_from(meta.len()).unwrap_or(i64::MAX), modified(&meta)],
        )?;
        self.db
            .execute("DELETE FROM removed WHERE fingerprint = ?1", [fingerprint])?;
        Ok(Some(dest))
    }

    /// Where a removed book's file is kept until it is deleted.
    pub fn removed_file(&self, fingerprint: &str) -> Result<Option<PathBuf>, LibraryError> {
        let stored: Option<String> = self
            .db
            .query_row(
                "SELECT stored FROM removed WHERE fingerprint = ?1",
                [fingerprint],
                |r| r.get(0),
            )
            .optional()?;
        Ok(stored.map(PathBuf::from).filter(|p| p.is_file()))
    }

    /// KOReader's notes for a removed book, if they are still beside where the book was: the
    /// `metadata.<format>.lua` file in the `.sdr` folder named after the book.
    pub fn removed_notes(&self, fingerprint: &str) -> Result<Option<PathBuf>, LibraryError> {
        let original: Option<String> = self
            .db
            .query_row(
                "SELECT original FROM removed WHERE fingerprint = ?1",
                [fingerprint],
                |r| r.get(0),
            )
            .optional()?;
        Ok(original
            .as_deref()
            .and_then(|o| koreader_notes(Path::new(o)))
            .filter(|p| p.is_file()))
    }

    /// Delete a removed book's file now. Its row, status, collections and notes stay, so they
    /// return if the same book comes back (docs/19). KOReader's notes are deleted only when
    /// `with_notes` is true, which only the person's own tick at that moment sets.
    pub fn delete_removed(
        &mut self,
        fingerprint: &str,
        with_notes: bool,
    ) -> Result<(), LibraryError> {
        if with_notes && let Some(notes) = self.removed_notes(fingerprint)? {
            delete_koreader_notes(&notes)?;
        }
        let stored: Option<String> = self
            .db
            .query_row(
                "SELECT stored FROM removed WHERE fingerprint = ?1",
                [fingerprint],
                |r| r.get(0),
            )
            .optional()?;
        if let Some(stored) = stored {
            match std::fs::remove_file(&stored) {
                Ok(()) => {}
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                Err(e) => return Err(e.into()),
            }
            if let Some(dir) = Path::new(&stored).parent() {
                let _ = std::fs::remove_dir(dir);
            }
        }
        self.db
            .execute("DELETE FROM removed WHERE fingerprint = ?1", [fingerprint])?;
        Ok(())
    }

    /// Delete removed books kept longer than [`KEEP_REMOVED`] before `now`. Returns how many.
    pub fn expire_removed(&mut self, now: i64) -> Result<usize, LibraryError> {
        let old: Vec<String> = {
            let mut st = self
                .db
                .prepare("SELECT fingerprint FROM removed WHERE removed <= ?1")?;
            st.query_map([now - KEEP_REMOVED], |r| r.get(0))?
                .collect::<Result<_, _>>()?
        };
        for fp in &old {
            // Notes are never deleted without asking.
            self.delete_removed(fp, false)?;
        }
        Ok(old.len())
    }
}

/// Where KOReader keeps its notes for the book at `book`: `<name>.sdr/metadata.<format>.lua`
/// beside it.
fn koreader_notes(book: &Path) -> Option<PathBuf> {
    let stem = book.file_stem()?;
    let format = book.extension()?.to_str()?.to_lowercase();
    let mut dir = stem.to_owned();
    dir.push(".sdr");
    Some(
        book.with_file_name(dir)
            .join(format!("metadata.{format}.lua")), // text-check: not for people (file name)
    )
}

/// Delete KOReader's notes file and its backup, and the `.sdr` folder when nothing else of
/// KOReader's is left in it, such as another format's notes.
fn delete_koreader_notes(notes: &Path) -> std::io::Result<()> {
    for p in [notes.to_path_buf(), notes.with_extension("lua.old")] {
        match std::fs::remove_file(&p) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(e),
        }
    }
    let Some(dir) = notes.parent() else {
        return Ok(());
    };
    let others = std::fs::read_dir(dir)?.filter_map(Result::ok).any(|e| {
        e.file_name()
            .to_str()
            .is_some_and(|n| n.starts_with("metadata.") && n.contains(".lua"))
    });
    if !others {
        std::fs::remove_dir_all(dir)?;
    }
    Ok(())
}

/// Move a file, copying it when it is on another file system.
fn move_file(from: &Path, to: &Path) -> std::io::Result<()> {
    if to.exists() {
        return Err(std::io::Error::new(
            std::io::ErrorKind::AlreadyExists,
            "destination exists",
        ));
    }
    match std::fs::rename(from, to) {
        Ok(()) => Ok(()),
        Err(e) if e.raw_os_error() == Some(18) => {
            // EXDEV: another file system. Copy, make sure it is written, then remove the old one.
            std::fs::copy(from, to)?;
            std::fs::File::open(to)?.sync_all()?;
            std::fs::remove_file(from)
        }
        Err(e) => Err(e),
    }
}

/// `path`, or the same name with " (2)", " (3)" and so on before the extension when it is taken.
fn free_name(path: &Path) -> PathBuf {
    if !path.exists() {
        return path.to_owned();
    }
    let stem = path
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    let ext = path.extension().map(|e| e.to_string_lossy().into_owned());
    for n in 2..1000 {
        let name = match &ext {
            Some(e) => format!("{stem} ({n}).{e}"), // text-check: not for people (a file name)
            None => format!("{stem} ({n})"),        // text-check: not for people (a file name)
        };
        let p = path.with_file_name(name);
        if !p.exists() {
            return p;
        }
    }
    path.to_owned()
}

/// The file extension for a picture's bytes: PNG, JPEG, GIF or WebP, or `None` for anything else.
pub(crate) fn picture_ext(bytes: &[u8]) -> Option<&'static str> {
    if bytes.starts_with(b"\x89PNG") {
        Some("png")
    } else if bytes.starts_with(&[0xff, 0xd8, 0xff]) {
        Some("jpg")
    } else if bytes.starts_with(b"GIF8") {
        Some("gif")
    } else if bytes.len() > 12 && &bytes[..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        Some("webp")
    } else {
        None
    }
}

/// "Adela Marlowe" sorts as "Marlowe, Adela". Names in scripts without spaces stay as they are.
pub fn default_sort(name: &str) -> String {
    let name = name.trim();
    match name.rsplit_once(' ') {
        Some((first, last)) if !first.trim().is_empty() => format!("{last}, {}", first.trim()), // text-check: not for people
        _ => name.to_owned(),
    }
}

fn walk(dir: &Path, depth: usize, out: &mut Vec<(PathBuf, std::fs::Metadata)>) {
    if depth > MAX_DEPTH {
        return;
    }
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    let mut entries: Vec<_> = entries.flatten().collect();
    entries.sort_by_key(std::fs::DirEntry::file_name);
    for e in entries {
        if out.len() >= MAX_FILES {
            return;
        }
        let name = e.file_name();
        let name = name.to_string_lossy();
        if name.starts_with('.') {
            continue;
        }
        let path = e.path();
        let Ok(kind) = e.file_type() else { continue };
        if kind.is_dir() {
            // KOReader keeps notes in `book.sdr` beside the book.
            if !name.ends_with(".sdr") {
                walk(&path, depth + 1, out);
            }
        } else if details::format_of(&path).is_some()
            && let Ok(meta) = std::fs::metadata(&path)
            && meta.is_file()
        {
            out.push((path, meta));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Temp(PathBuf);
    impl Drop for Temp {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn temp(name: &str) -> Temp {
        let p = std::env::temp_dir().join(format!("koreink-lib-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&p);
        let _ = std::fs::create_dir_all(&p);
        Temp(p)
    }

    fn titles(books: &[Book]) -> Vec<&str> {
        books.iter().map(|b| b.title.as_str()).collect()
    }

    #[test]
    fn scan_move_remove_and_recent() -> Result<(), LibraryError> {
        let t = temp("scan");
        let books = t.0.join("Books");
        std::fs::create_dir_all(books.join("Nested/deeper"))?;
        std::fs::create_dir_all(books.join("A.sdr"))?;
        std::fs::write(books.join("Salt Road.pdf"), b"%PDF salt")?;
        std::fs::write(books.join("Nested/deeper/North Light.txt"), b"north")?;
        std::fs::write(books.join("A.sdr/metadata.pdf.lua"), b"x")?;
        std::fs::write(books.join(".hidden.pdf"), b"hidden")?;
        std::fs::write(books.join("notes.doc"), b"no")?;
        let mut lib = Library::open(&t.0.join("library.db"), &t.0.join("covers"))?;
        let s = lib.scan(std::slice::from_ref(&books))?;
        assert_eq!(
            s,
            Scan {
                added: 2,
                moved: 0,
                gone: 0
            }
        );
        assert_eq!(lib.count()?, 2);
        // Nothing opened yet: recent shows the new books, and nothing to continue.
        assert_eq!(lib.current()?, None);
        assert_eq!(lib.recent(4, None)?.len(), 2);

        // A second scan of unchanged files does nothing.
        assert_eq!(lib.scan(std::slice::from_ref(&books))?, Scan::default());

        // Moving a book keeps it, with its status.
        let salt = fingerprint(&books.join("Salt Road.pdf"))?;
        assert_eq!(lib.opened(&salt, 100)?, Some(Status::Reading));
        std::fs::rename(
            books.join("Salt Road.pdf"),
            books.join("Nested/Salt Road (moved).pdf"),
        )?;
        assert_eq!(
            lib.scan(std::slice::from_ref(&books))?,
            Scan {
                added: 0,
                moved: 1,
                gone: 0
            }
        );
        let cur = lib.current()?;
        assert_eq!(
            cur.as_ref().map(|b| (b.title.as_str(), b.status)),
            Some(("Salt Road", Status::Reading))
        );
        assert_eq!(
            cur.map(|b| b.path),
            Some(books.join("Nested/Salt Road (moved).pdf"))
        );

        // Removing it keeps the row, and bringing it back keeps the status.
        let moved = books.join("Nested/Salt Road (moved).pdf");
        let bytes = std::fs::read(&moved)?;
        std::fs::remove_file(&moved)?;
        assert_eq!(
            lib.scan(std::slice::from_ref(&books))?,
            Scan {
                added: 0,
                moved: 0,
                gone: 1
            }
        );
        assert_eq!(lib.count()?, 1);
        assert_eq!(lib.current()?, None);
        std::fs::write(books.join("again.pdf"), bytes)?;
        assert_eq!(
            lib.scan(std::slice::from_ref(&books))?,
            Scan {
                added: 0,
                moved: 1,
                gone: 0
            }
        );
        assert_eq!(lib.book(&salt)?.map(|b| b.status), Some(Status::Reading));

        // Recent: opened ones first, the current one left out, then new books.
        let north = fingerprint(&books.join("Nested/deeper/North Light.txt"))?;
        lib.opened(&north, 50)?;
        assert_eq!(titles(&lib.recent(4, Some(&salt))?), vec!["North Light"]);
        assert_eq!(
            titles(&lib.recent(4, None)?),
            vec!["Salt Road", "North Light"]
        );

        // Finished books leave Continue, and opening them does not change that.
        lib.set_status(&salt, Status::Finished)?;
        assert_eq!(lib.opened(&salt, 200)?, None, "Finished stays");
        assert_eq!(
            lib.current()?.map(|b| b.title),
            Some("North Light".to_owned())
        );
        // Paused becomes Reading when opened.
        lib.set_status(&north, Status::Paused)?;
        assert_eq!(lib.current()?, None);
        lib.opened(&north, 300)?;
        assert_eq!(
            lib.current()?.map(|b| b.title),
            Some("North Light".to_owned())
        );
        Ok(())
    }

    #[test]
    fn covers_are_saved() -> Result<(), LibraryError> {
        let t = temp("covers");
        let books = t.0.join("Books");
        std::fs::create_dir_all(&books)?;
        let zip = crate::zip::tests::make(&[
            (
                "ComicInfo.xml",
                b"<ComicInfo><Title>Birds</Title></ComicInfo>",
                false,
            ),
            ("01.png", b"PNGDATA", false),
        ]);
        std::fs::write(books.join("b.cbz"), zip)?;
        let mut lib = Library::open(&t.0.join("library.db"), &t.0.join("covers"))?;
        lib.scan(&[books])?;
        let b = lib.recent(1, None)?.pop();
        let cover = b.as_ref().and_then(|b| b.cover.clone());
        assert_eq!(b.map(|b| b.title), Some("Birds".to_owned()));
        assert_eq!(
            cover.map(|c| std::fs::read(c).ok()),
            Some(Some(b"PNGDATA".to_vec()))
        );

        // A book found before the cover finder of D85 is looked at again once, so a cover the
        // older way missed is found without the book changing.
        lib.db.execute("UPDATE books SET cover = NULL", [])?;
        lib.set_pref(COVER_FINDER_KEY, Some("1"))?;
        std::fs::remove_dir_all(t.0.join("covers"))?;
        lib.scan(std::slice::from_ref(&t.0.join("Books")))?;
        let cover = lib.recent(1, None)?.pop().and_then(|b| b.cover);
        assert_eq!(
            cover.map(|c| std::fs::read(c).ok()),
            Some(Some(b"PNGDATA".to_vec()))
        );
        assert_eq!(lib.pref(COVER_FINDER_KEY)?.as_deref(), Some(COVER_FINDER));
        Ok(())
    }

    #[test]
    fn collections_hold_books_and_leave_series_alone() -> Result<(), LibraryError> {
        let t = temp("collections");
        let books = t.0.join("Books");
        std::fs::create_dir_all(&books)?;
        std::fs::write(books.join("a.pdf"), b"a")?;
        std::fs::write(books.join("b.pdf"), b"b")?;
        let mut lib = Library::open(&t.0.join("library.db"), &t.0.join("covers"))?;
        lib.scan(std::slice::from_ref(&books))?;
        let a = fingerprint(&books.join("a.pdf"))?;
        let summer = lib.new_collection(" Summer ")?.unwrap_or_default();
        let sea = lib.new_collection("Sea")?.unwrap_or_default();
        assert_eq!(lib.new_collection("Summer")?, Some(summer));
        assert_eq!(lib.new_collection("  ")?, None);
        lib.set_in_collection(summer, &a, true)?;
        lib.set_in_collection(sea, &a, true)?;
        lib.set_in_collection(sea, &a, true)?;
        let names: Vec<(String, u64)> = lib
            .collections()?
            .into_iter()
            .map(|c| (c.name, c.count))
            .collect();
        assert_eq!(names, vec![("Sea".to_owned(), 1), ("Summer".to_owned(), 1)]);
        assert_eq!(lib.collection_books(sea)?.len(), 1);
        let mut inside = lib.book_collections(&a)?;
        inside.sort_unstable();
        assert_eq!(inside, vec![summer, sea]);
        assert_eq!(lib.book(&a)?.and_then(|b| b.series), None);
        lib.set_in_collection(sea, &a, false)?;
        assert_eq!(lib.collection_books(sea)?.len(), 0);
        lib.delete_collection(summer)?;
        assert_eq!(lib.all()?.len(), 2);
        assert_eq!(lib.book_collections(&a)?, Vec::<i64>::new());
        Ok(())
    }

    #[test]
    fn koreader_notes_go_only_when_asked() -> Result<(), LibraryError> {
        let t = temp("notes");
        let books = t.0.join("Books");
        let store = t.0.join("removed");
        std::fs::create_dir_all(books.join("A.sdr"))?;
        std::fs::create_dir_all(books.join("B.sdr"))?;
        std::fs::write(books.join("A.epub"), b"aaa")?;
        std::fs::write(books.join("A.sdr/metadata.epub.lua"), b"notes")?;
        std::fs::write(books.join("A.sdr/metadata.epub.lua.old"), b"older")?;
        std::fs::write(books.join("B.epub"), b"bbb")?;
        std::fs::write(books.join("B.sdr/metadata.epub.lua"), b"notes")?;
        std::fs::write(books.join("B.sdr/metadata.pdf.lua"), b"the pdf's notes")?;
        let mut lib = Library::open(&t.0.join("library.db"), &t.0.join("covers"))?;
        lib.scan(std::slice::from_ref(&books))?;
        let a = fingerprint(&books.join("A.epub"))?;
        let b = fingerprint(&books.join("B.epub"))?;
        lib.remove(&a, &store)?;
        lib.remove(&b, &store)?;
        assert_eq!(
            lib.removed_notes(&a)?,
            Some(books.join("A.sdr/metadata.epub.lua"))
        );
        let kept = lib
            .removed_file(&a)?
            .ok_or(std::io::Error::other("no kept file"))?;
        assert!(
            kept.starts_with(&store),
            "the kept copy, not where the book was"
        );
        assert_eq!(std::fs::read(&kept)?, b"aaa");
        // Expiry never deletes notes.
        lib.expire_removed(now() + KEEP_REMOVED + 1)?;
        assert!(books.join("A.sdr/metadata.epub.lua").exists());
        assert!(books.join("B.sdr/metadata.epub.lua").exists());

        // The same books downloaded again, removed, and deleted with a tick for the notes.
        std::fs::write(books.join("A.epub"), b"aaa")?;
        std::fs::write(books.join("B.epub"), b"bbb")?;
        lib.scan(std::slice::from_ref(&books))?;
        lib.remove(&a, &store)?;
        lib.remove(&b, &store)?;
        lib.delete_removed(&a, true)?;
        lib.delete_removed(&b, true)?;
        assert!(
            !books.join("A.sdr").exists(),
            "the folder goes with its only notes"
        );
        assert!(!books.join("B.sdr/metadata.epub.lua").exists());
        assert!(
            books.join("B.sdr/metadata.pdf.lua").exists(),
            "another format's notes stay"
        );
        Ok(())
    }

    #[test]
    fn removing_keeps_the_book_for_undo() -> Result<(), LibraryError> {
        let t = temp("remove");
        let books = t.0.join("Books");
        let store = t.0.join("removed");
        std::fs::create_dir_all(books.join("A.sdr"))?;
        std::fs::write(books.join("A.pdf"), b"aaa")?;
        std::fs::write(books.join("A.sdr/metadata.pdf.lua"), b"notes")?;
        std::fs::write(books.join("B.pdf"), b"bbb")?;
        let mut lib = Library::open(&t.0.join("library.db"), &t.0.join("covers"))?;
        lib.scan(std::slice::from_ref(&books))?;
        let a = fingerprint(&books.join("A.pdf"))?;
        let b = fingerprint(&books.join("B.pdf"))?;
        lib.set_status(&a, Status::Finished)?;
        let c = lib.new_collection("Sea")?.unwrap_or_default();
        lib.set_in_collection(c, &a, true)?;

        lib.remove(&a, &store)?;
        assert!(!books.join("A.pdf").exists());
        assert!(
            books.join("A.sdr/metadata.pdf.lua").exists(),
            "notes stay where they were"
        );
        assert_eq!(lib.count()?, 1);
        // A scan does not bring it back, nor lose it.
        lib.scan(std::slice::from_ref(&books))?;
        assert_eq!(
            lib.removed()?
                .iter()
                .map(|r| r.book.title.as_str())
                .collect::<Vec<_>>(),
            vec!["A"]
        );

        // Undo: back where it was, with its status and collection.
        let back = lib.bring_back(&a)?;
        assert_eq!(back, Some(books.join("A.pdf")));
        assert_eq!(std::fs::read(books.join("A.pdf"))?, b"aaa");
        assert_eq!(lib.book(&a)?.map(|b| b.status), Some(Status::Finished));
        assert_eq!(lib.collection_books(c)?.len(), 1);
        assert!(lib.removed()?.is_empty());

        // A name taken meanwhile gets a number.
        lib.remove(&a, &store)?;
        std::fs::write(books.join("A.pdf"), b"other")?;
        assert_eq!(lib.bring_back(&a)?, Some(books.join("A (2).pdf")));

        // Delete now, and expiry after 30 days, delete the file but keep the row.
        lib.remove(&b, &store)?;
        lib.delete_removed(&b, false)?;
        assert!(lib.removed()?.is_empty());
        assert_eq!(lib.book(&b)?.map(|b| b.title), Some("B".to_owned()));
        lib.remove(&a, &store)?;
        assert_eq!(lib.expire_removed(now())?, 0);
        assert_eq!(lib.expire_removed(now() + KEEP_REMOVED + 1)?, 1);
        assert!(
            std::fs::read_dir(&store)?.next().is_none(),
            "the store is empty again"
        );

        // The same book downloaded again while removed: it is back, and the kept copy goes.
        std::fs::write(books.join("B.pdf"), b"bbb")?;
        lib.scan(std::slice::from_ref(&books))?;
        lib.remove(&b, &store)?;
        assert_eq!(lib.removed()?.len(), 1);
        std::fs::write(books.join("B again.pdf"), b"bbb")?;
        lib.scan(std::slice::from_ref(&books))?;
        assert!(lib.removed()?.is_empty());
        assert!(std::fs::read_dir(&store)?.next().is_none());

        // Settings.
        assert_eq!(lib.pref("sort")?, None);
        lib.set_pref("sort", Some("author"))?;
        lib.set_pref("sort", Some("year"))?;
        assert_eq!(lib.pref("sort")?.as_deref(), Some("year"));
        lib.set_pref("sort", None)?;
        assert_eq!(lib.pref("sort")?, None);
        Ok(())
    }

    #[test]
    fn sort_names() {
        assert_eq!(default_sort("Adela Marlowe"), "Marlowe, Adela");
        assert_eq!(default_sort("Plato"), "Plato");
        assert_eq!(default_sort("村上春樹"), "村上春樹");
    }
}
