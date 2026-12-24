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
const MAX_COVER: usize = 8 * 1024 * 1024;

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
PRAGMA user_version = 2;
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

    fn from_key(k: &str) -> Status {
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
}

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
    db: Connection,
    covers: PathBuf,
}

/// The columns [`Library::row`] reads, in its order, then `$rest`.
macro_rules! select_books {
    ($rest:literal) => {
        concat!(
            "SELECT fingerprint, path, format, title, authors, series, series_number, cover, status, opened, author_sort, added, size, language FROM books ",
            $rest
        )
    };
}

impl Library {
    /// Open, or make, the database at `db`. Covers are kept in `covers`.
    pub fn open(db: &Path, covers: &Path) -> Result<Library, LibraryError> {
        if let Some(dir) = db.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let conn = Connection::open(db)?;
        conn.busy_timeout(std::time::Duration::from_secs(5))?;
        conn.execute_batch("PRAGMA journal_mode = WAL; PRAGMA foreign_keys = ON;")?;
        conn.execute_batch(SCHEMA)?;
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
        let data = std::env::var_os("XDG_DATA_HOME")
            .map_or_else(|| home.join(".local/share"), PathBuf::from);
        let cache =
            std::env::var_os("XDG_CACHE_HOME").map_or_else(|| home.join(".cache"), PathBuf::from);
        Library::open(
            &data.join("koreink/library.db"),
            &cache.join("koreink/covers"),
        )
    }

    fn row(&self, r: &rusqlite::Row<'_>) -> rusqlite::Result<Book> {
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
        })
    }

    fn query(&self, sql: &str, args: impl rusqlite::Params) -> Result<Vec<Book>, LibraryError> {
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
        let mut scan = Scan::default();
        let mut seen: HashSet<String> = HashSet::new();
        let mut new_covers = Vec::new();
        let tx = self.db.transaction()?;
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
        tx.commit()?;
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

    /// The book with this fingerprint.
    pub fn book(&self, fingerprint: &str) -> Result<Option<Book>, LibraryError> {
        let sql = select_books!("WHERE fingerprint = ?1");
        Ok(self.query(sql, [fingerprint])?.into_iter().next())
    }

    /// Note that the book was opened at `when`. A book that was Not started or Paused becomes
    /// Reading; Finished and Did not finish stay as they are (docs/10).
    pub fn opened(&mut self, fingerprint: &str, when: i64) -> Result<(), LibraryError> {
        self.db.execute(
            "UPDATE books SET opened = ?2,
             status = CASE WHEN status IN ('not-started', 'paused') THEN 'reading' ELSE status END
             WHERE fingerprint = ?1",
            params![fingerprint, when],
        )?;
        Ok(())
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
                 ORDER BY (SELECT added FROM collection_books c WHERE c.collection = ?1 AND c.fingerprint = books.fingerprint) DESC"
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
        lib.opened(&salt, 100)?;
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
        lib.opened(&salt, 200)?;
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
    fn sort_names() {
        assert_eq!(default_sort("Adela Marlowe"), "Marlowe, Adela");
        assert_eq!(default_sort("Plato"), "Plato");
        assert_eq!(default_sort("村上春樹"), "村上春樹");
    }
}
