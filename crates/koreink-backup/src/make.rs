// SPDX-License-Identifier: MIT OR Apache-2.0
//! Making a backup: first a [`Plan`] of what would go in and how big it is, then [`make`].

use std::fs::File;
use std::io::{self, BufWriter, Read, Write};
use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};

use crate::places::{OPDS, Part, Places, SYNC_FILE, read_small};
use crate::{MANIFEST, Manifest, Progress, SignIn, Sizes};

/// Deepest folder looked into.
const MAX_DEPTH: usize = 40;

/// Choices for one backup.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Options {
    /// Book files go in. Without them only their notes and details do, and the books have to
    /// come back another way, such as from their catalogs.
    pub books: bool,
}

impl Default for Options {
    fn default() -> Self {
        Options { books: true }
    }
}

/// One file that would go in.
#[derive(Debug, Clone)]
pub struct Item {
    /// Its name in the backup.
    pub name: String,
    /// What it is.
    pub part: Part,
    /// Its size now.
    pub size: u64,
    exec: bool,
    from: From,
}

#[derive(Debug, Clone)]
enum From {
    File(PathBuf),
    /// Already read and changed, such as a list with its passwords taken out.
    Bytes(Vec<u8>),
    /// A SQLite database, copied whole when the backup is made.
    Db(PathBuf),
}

/// What a backup of `places` would hold.
#[derive(Debug, Clone)]
pub struct Plan {
    /// Every file that would go in.
    pub items: Vec<Item>,
    /// Files and bytes in each part, with the books.
    pub sizes: Sizes,
    /// Sign-ins that stay behind.
    pub sign_in_again: Vec<SignIn>,
    /// Book folders that go in; the first is the main one.
    pub folders: Vec<PathBuf>,
    /// Book folders left out, being outside the home folder.
    pub folders_left_out: Vec<PathBuf>,
}

impl Plan {
    /// Bytes that `options` would put in.
    pub fn bytes(&self, options: &Options) -> u64 {
        self.chosen(options).map(|i| i.size).sum()
    }

    fn chosen<'a>(&'a self, options: &'a Options) -> impl Iterator<Item = &'a Item> + 'a {
        self.items
            .iter()
            .filter(|i| options.books || i.part != Part::Books)
    }
}

/// Why a backup could not be made. Nothing is left behind where it was being saved.
#[derive(Debug)]
pub enum MakeError {
    /// Not enough room where it was to be saved: bytes needed and free.
    NoRoom {
        /// Bytes needed.
        needed: u64,
        /// Bytes free.
        free: u64,
    },
    /// It could not be written there.
    Unwritable(io::Error),
    /// A file could not be read, or changed while it was being saved.
    Unreadable(PathBuf),
    /// The person stopped it.
    Stopped,
}

impl std::fmt::Display for MakeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // For logs and the command line; the pages say it in the person's language.
        match self {
            MakeError::NoRoom { needed, free } => {
                // text-check: not for people
                write!(f, "no room: {needed} needed, {free} free")
            }
            MakeError::Unwritable(e) => write!(f, "cannot write: {e}"), // text-check: not for people
            MakeError::Unreadable(p) => write!(f, "cannot read {}", p.display()), // text-check: not for people
            MakeError::Stopped => f.write_str("stopped"), // text-check: not for people
        }
    }
}

/// Look at what a backup of `places` would hold. Reads folders and two small files; copies
/// nothing.
pub fn plan(places: &Places) -> Plan {
    let mut p = Plan {
        items: Vec::new(),
        sizes: Sizes::default(),
        sign_in_again: Vec::new(),
        folders: Vec::new(),
        folders_left_out: Vec::new(),
    };
    // Book folders, with KOReader's notes beside the books.
    for (i, folder) in places.books.iter().enumerate() {
        if i > 0 && !folder.starts_with(&places.home) {
            p.folders_left_out.push(folder.clone());
            continue;
        }
        if p.folders.iter().any(|f| folder.starts_with(f)) {
            // Inside a folder already in: its books go in under that folder.
            continue;
        }
        p.folders.push(folder.clone());
    }
    let folders = p.folders.clone();
    for (i, folder) in folders.iter().enumerate() {
        let skip: Vec<PathBuf> = folders
            .iter()
            .filter(|f| *f != folder && f.starts_with(folder))
            .cloned()
            .collect();
        // text-check: not for people
        add_tree(&mut p, folder, &format!("books/{i}"), &skip);
    }
    // The built-in reader's notes and places; its own copies of book files stay.
    let reader = places.reader_data();
    add_tree(&mut p, &reader.join("notes"), "notes", &[]);
    add_tree(
        &mut p,
        &reader,
        "reader",
        &[reader.join("notes"), reader.join("backup")],
    );
    // Details, collections, status and reading times.
    let data = places.koreink_data();
    for db in ["library.db", "reading.db"] {
        let path = data.join(db);
        if let Ok(m) = std::fs::symlink_metadata(&path)
            && m.is_file()
        {
            push(
                &mut p,
                // text-check: not for people
                format!("library/{db}"),
                m.len(),
                false,
                From::Db(path),
            );
        }
    }
    // Settings: all of Kore Ink's files, the sync account without its key.
    add_tree(
        &mut p,
        &places.config,
        "settings",
        &[places.config.join(SYNC_FILE)],
    );
    if let Some(text) = read_small(&places.config.join(SYNC_FILE), 64 * 1024) {
        let (kept, sign_in) = without_sync_key(&text);
        p.sign_in_again.extend(sign_in);
        let bytes = kept.into_bytes();
        push(
            &mut p,
            // text-check: not for people
            format!("settings/{SYNC_FILE}"),
            bytes.len() as u64,
            false,
            From::Bytes(bytes),
        );
    }
    add_tree(&mut p, &data.join("themes"), "look/themes", &[]);
    if let Ok(m) = std::fs::symlink_metadata(data.join("sleep-picture"))
        && m.is_file()
    {
        push(
            &mut p,
            "look/sleep-picture".to_owned(),
            m.len(),
            false,
            From::File(data.join("sleep-picture")),
        );
    }
    // Sources: plugins the person installed, and catalogs without passwords. What other plugins
    // keep in their own folders may hold sign-ins, so it stays, and they are set up again.
    add_tree(&mut p, &data.join("plugins"), "sources/plugins", &[]);
    let plugin_data = data.join("plugin-data");
    if let Some(text) = read_small(
        &plugin_data.join(OPDS).join("catalogs.json"),
        4 * 1024 * 1024,
    ) && let Some((bytes, sign_in)) = without_passwords(&text)
    {
        p.sign_in_again.extend(sign_in);
        push(
            &mut p,
            "sources/catalogs.json".to_owned(),
            bytes.len() as u64,
            false,
            From::Bytes(bytes),
        );
    }
    let mut others: Vec<String> = std::fs::read_dir(&plugin_data)
        .map(|rd| {
            rd.flatten()
                .filter(|e| e.path().is_dir())
                .filter(|e| {
                    std::fs::read_dir(e.path()).is_ok_and(|mut inside| inside.next().is_some())
                })
                .map(|e| e.file_name().to_string_lossy().into_owned())
                .filter(|id| id != OPDS && !id.starts_with('.'))
                .collect()
        })
        .unwrap_or_default();
    others.sort();
    p.sign_in_again
        .extend(others.into_iter().map(SignIn::Plugin));
    add_tree(&mut p, &places.dictionaries(), "dictionaries", &[]);
    p
}

fn push(p: &mut Plan, name: String, size: u64, exec: bool, from: From) {
    if p.items.len() >= crate::MAX_FILES {
        return;
    }
    let Some(part) = Part::of(&name) else {
        return;
    };
    p.sizes.add(part, size);
    p.items.push(Item {
        name,
        part,
        size,
        exec,
        from,
    });
}

/// Every file under `dir`, named `prefix/…`, hidden ones, links and `skip` left out.
fn add_tree(p: &mut Plan, dir: &Path, prefix: &str, skip: &[PathBuf]) {
    let mut stack = vec![(dir.to_path_buf(), prefix.to_owned(), 0usize)];
    while let Some((dir, prefix, depth)) = stack.pop() {
        if depth > MAX_DEPTH || skip.contains(&dir) {
            continue;
        }
        let Ok(rd) = std::fs::read_dir(&dir) else {
            continue;
        };
        let mut entries: Vec<_> = rd.flatten().collect();
        entries.sort_by_key(std::fs::DirEntry::file_name);
        let mut folders = Vec::new();
        for e in entries {
            let Some(n) = e.file_name().to_str().map(str::to_owned) else {
                continue; // A name that is not text cannot be put back the same way.
            };
            if n.starts_with('.') || n.len() > 255 {
                continue;
            }
            let Ok(m) = std::fs::symlink_metadata(e.path()) else {
                continue;
            };
            let name = format!("{prefix}/{n}");
            if m.is_dir() {
                folders.push((e.path(), name, depth + 1));
            } else if m.is_file() && !skip.contains(&e.path()) {
                push(
                    p,
                    name,
                    m.len(),
                    m.mode() & 0o111 != 0,
                    From::File(e.path()),
                );
            }
        }
        // Depth first, in name order.
        stack.extend(folders.into_iter().rev());
    }
}

/// The sync account without its key, its device id and its last sync, turned off until the
/// person signs in again, and the sign-in to give again.
fn without_sync_key(text: &str) -> (String, Option<SignIn>) {
    let mut out = String::new();
    let mut server = String::new();
    let mut had_key = false;
    for line in text.lines() {
        let key = line.split_once('=').map(|(k, _)| k.trim());
        match key {
            Some("key") => {
                had_key = line
                    .split_once('=')
                    .is_some_and(|(_, v)| !v.trim().is_empty());
                continue;
            }
            Some("device_id" | "last_sync") => continue,
            Some("on") => {
                out.push_str("on = false\n");
                continue;
            }
            Some("server") => {
                server = line
                    .split_once('=')
                    .map(|(_, v)| v.trim().to_owned())
                    .unwrap_or_default();
            }
            _ => {}
        }
        out.push_str(line);
        out.push('\n');
    }
    let sign_in = (had_key && !server.is_empty()).then_some(SignIn::Sync(server));
    (out, sign_in)
}

/// The OPDS plugin's `catalogs.json` without passwords, and the catalogs that had a sign-in.
fn without_passwords(text: &str) -> Option<(Vec<u8>, Vec<SignIn>)> {
    let mut v: serde_json::Value = serde_json::from_str(text).ok()?;
    let mut sign_in = Vec::new();
    for c in v.get_mut("catalogs")?.as_array_mut()? {
        let Some(o) = c.as_object_mut() else {
            continue;
        };
        let had_password = o.remove("password").is_some_and(|p| !p.is_null());
        let has_user = o.get("user").is_some_and(|u| !u.is_null());
        if had_password || has_user {
            let title = o
                .get("title")
                .and_then(serde_json::Value::as_str)
                .unwrap_or_default()
                .to_owned();
            sign_in.push(SignIn::Catalog(title));
        }
    }
    Some((serde_json::to_vec_pretty(&v).ok()?, sign_in))
}

/// A free name for a backup in `dir`: `stem.koreink-backup`, or with ` (2)` and so on.
pub fn file_name(dir: &Path, stem: &str) -> PathBuf {
    let clean: String = stem
        .chars()
        .map(|c| if c == '/' || c.is_control() { ' ' } else { c })
        .take(80)
        .collect();
    let clean = clean
        .trim_start_matches(|c: char| c == '.' || c.is_whitespace())
        .trim_end()
        .to_owned();
    let clean = if clean.is_empty() {
        "koreink".to_owned() // text-check: not for people (a file name)
    } else {
        clean
    };
    let mut n = 1;
    loop {
        let name = if n == 1 {
            format!("{clean}.{}", crate::EXTENSION)
        } else {
            format!("{clean} ({n}).{}", crate::EXTENSION) // text-check: not for people (a file name)
        };
        let p = dir.join(name);
        if std::fs::symlink_metadata(&p).is_err() || n > 999 {
            return p;
        }
        n += 1;
    }
}

/// Reads through to a hash, counting bytes and telling `progress`.
struct Hashing<'a, R> {
    inner: R,
    hash: Sha256,
    read: u64,
    progress: &'a Progress,
}

impl<R: Read> Read for Hashing<'_, R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let n = self.inner.read(buf)?;
        let got = buf.get(..n).unwrap_or_default();
        self.hash.update(got);
        self.read += n as u64;
        self.progress.add(n as u64);
        Ok(n)
    }
}

pub(crate) fn hex(bytes: &[u8]) -> String {
    use std::fmt::Write as _;
    let mut s = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        let _ = write!(s, "{b:02x}");
    }
    s
}

/// Make the backup that `plan` describes at `to`, a file name from [`file_name`]. It is written
/// next to `to` under a hidden name first and renamed when complete, so a stopped or failed
/// backup leaves nothing that looks like one.
pub fn make(
    plan: &Plan,
    options: &Options,
    places: &Places,
    person: &str,
    to: &Path,
    progress: &Progress,
) -> Result<(), MakeError> {
    let dir = to.parent().unwrap_or(Path::new("."));
    let needed = plan.bytes(options) + 1024 * (plan.items.len() as u64 + 2) + 1024 * 1024;
    let free = crate::free_space(dir).unwrap_or(u64::MAX);
    if free < needed {
        return Err(MakeError::NoRoom { needed, free });
    }
    // text-check: not for people
    let temp = dir.join(format!(
        ".{}.part",
        to.file_name()
            .map(|n| n.to_string_lossy())
            .unwrap_or_default()
    ));
    let got = write_all(plan, options, places, person, &temp, progress);
    match got {
        Ok(()) => std::fs::rename(&temp, to).map_err(|e| {
            let _ = std::fs::remove_file(&temp);
            MakeError::Unwritable(e)
        }),
        Err(e) => {
            let _ = std::fs::remove_file(&temp);
            Err(e)
        }
    }
}

fn write_all(
    plan: &Plan,
    options: &Options,
    places: &Places,
    person: &str,
    temp: &Path,
    progress: &Progress,
) -> Result<(), MakeError> {
    let file = std::fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(0o600)
        .open(temp)
        .map_err(MakeError::Unwritable)?;
    let chosen: Vec<&Item> = plan.chosen(options).collect();
    let mut sizes = Sizes::default();
    for i in &chosen {
        sizes.add(i.part, i.size);
    }
    progress.start(sizes.bytes());
    let home = places.home.to_string_lossy().into_owned();
    let manifest = Manifest {
        version: env!("CARGO_PKG_VERSION").to_owned(),
        made: crate::now(),
        person: person.to_owned(),
        home,
        folders: plan
            .folders
            .iter()
            .map(|f| f.to_string_lossy().into_owned())
            .collect(),
        books: options.books,
        sizes,
        sign_in_again: plan.sign_in_again.clone(),
        folders_left_out: plan
            .folders_left_out
            .iter()
            .map(|f| f.to_string_lossy().into_owned())
            .collect(),
    };
    let mut tar = tar::Builder::new(BufWriter::with_capacity(256 * 1024, file));
    let mtime = u64::try_from(crate::now()).unwrap_or(0);
    let bytes = serde_json::to_vec_pretty(&manifest.to_json())
        .map_err(|e| MakeError::Unwritable(io::Error::other(e)))?;
    append(&mut tar, MANIFEST, &bytes, 0o644, mtime).map_err(MakeError::Unwritable)?;
    let mut sums = String::new();
    let snap_dir = places.work();
    for item in chosen {
        if progress.stopped() {
            return Err(MakeError::Stopped);
        }
        let mode = if item.exec { 0o755 } else { 0o644 };
        let sum = match &item.from {
            From::Bytes(b) => {
                progress.add(b.len() as u64);
                append(&mut tar, &item.name, b, mode, mtime).map_err(MakeError::Unwritable)?
            }
            From::File(path) => append_file(&mut tar, &item.name, path, mode, progress)?,
            From::Db(path) => {
                let snap = snapshot(path, &snap_dir, item.name.ends_with("library.db"))
                    .ok_or_else(|| MakeError::Unreadable(path.clone()))?;
                let got = append_file(&mut tar, &item.name, &snap, mode, progress);
                let _ = std::fs::remove_file(&snap);
                got?
            }
        };
        sums.push_str(&format!("{sum}  {}\n", item.name)); // text-check: not for people (a sum line)
    }
    append(&mut tar, crate::SUMS, sums.as_bytes(), 0o644, mtime).map_err(MakeError::Unwritable)?;
    let mut out = tar
        .into_inner()
        .map_err(MakeError::Unwritable)?
        .into_inner()
        .map_err(|e| MakeError::Unwritable(e.into_error()))?;
    out.flush().map_err(MakeError::Unwritable)?;
    out.sync_all().map_err(MakeError::Unwritable)?;
    Ok(())
}

fn header(size: u64, mode: u32, mtime: u64) -> tar::Header {
    let mut h = tar::Header::new_gnu();
    h.set_size(size);
    h.set_mode(mode);
    h.set_mtime(mtime);
    h.set_entry_type(tar::EntryType::Regular);
    h
}

/// Add bytes; their SHA-256.
fn append<W: Write>(
    tar: &mut tar::Builder<W>,
    name: &str,
    bytes: &[u8],
    mode: u32,
    mtime: u64,
) -> io::Result<String> {
    let mut h = header(bytes.len() as u64, mode, mtime);
    tar.append_data(&mut h, name, bytes)?;
    Ok(hex(&Sha256::digest(bytes)))
}

/// Add a file as it is now; its SHA-256. A file that changes size while it is read is refused,
/// since the archive would be wrong.
fn append_file<W: Write>(
    tar: &mut tar::Builder<W>,
    name: &str,
    path: &Path,
    mode: u32,
    progress: &Progress,
) -> Result<String, MakeError> {
    let unreadable = || MakeError::Unreadable(path.to_path_buf());
    let f = File::open(path).map_err(|_| unreadable())?;
    let m = f.metadata().map_err(|_| unreadable())?;
    let size = m.len();
    let mtime = u64::try_from(m.mtime()).unwrap_or(0);
    let mut h = header(size, mode, mtime);
    let mut r = Hashing {
        inner: f.take(size),
        hash: Sha256::new(),
        read: 0,
        progress,
    };
    tar.append_data(&mut h, name, &mut r)
        .map_err(MakeError::Unwritable)?;
    if r.read != size {
        return Err(unreadable());
    }
    Ok(hex(&r.hash.finalize()))
}

/// A whole copy of a SQLite database, made while it may be in use, in `dir`. In the library's
/// copy, books removed and waiting to be deleted are forgotten, since their files stay behind.
fn snapshot(db: &Path, dir: &Path, library: bool) -> Option<PathBuf> {
    std::fs::create_dir_all(dir).ok()?;
    let out = dir.join(format!(".snapshot-{}.db", std::process::id())); // text-check: not for people (a file name)
    let _ = std::fs::remove_file(&out);
    let src = rusqlite::Connection::open_with_flags(db, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)
        .ok()?;
    src.busy_timeout(std::time::Duration::from_secs(5)).ok()?;
    src.execute("VACUUM INTO ?1", [out.to_str()?]).ok()?;
    drop(src);
    let copy = rusqlite::Connection::open(&out).ok()?;
    let _ = copy.execute_batch("PRAGMA journal_mode = DELETE;");
    if library {
        let has_removed: bool = copy
            .query_row(
                "SELECT count(*) FROM sqlite_master WHERE type = 'table' AND name = 'removed'",
                [],
                |r| r.get::<_, i64>(0),
            )
            .is_ok_and(|n| n > 0);
        if has_removed {
            copy.execute("DELETE FROM removed", []).ok()?;
        }
    }
    drop(copy);
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sync_key_left_out() {
        let (kept, sign_in) = without_sync_key(
            "server = https://sync.example.org\nuser = erez\nkey = 0123abcd\ndevice_id = d1\non = true\nlast_sync = 5\nsync_every = 30\n",
        );
        assert!(!kept.contains("0123abcd"));
        assert!(!kept.contains("d1"));
        assert!(!kept.contains("last_sync"));
        assert!(kept.contains("on = false"));
        assert!(kept.contains("user = erez"));
        assert!(kept.contains("sync_every = 30"));
        assert_eq!(
            sign_in,
            Some(SignIn::Sync("https://sync.example.org".into()))
        );
        let (_, none) = without_sync_key("server = https://s\nkey = \n");
        assert_eq!(none, None);
    }

    #[test]
    fn catalog_passwords_left_out() {
        let (bytes, sign_in) = without_passwords(
            r#"{"catalogs":[{"id":"c1","title":"Home","url":"https://h/opds","user":"me","password":"hunter2","plain_ok":false},{"id":"c2","title":"Gutenberg","url":"https://g/opds"}]}"#,
        )
        .unwrap_or_default();
        let text = String::from_utf8(bytes).unwrap_or_default();
        assert!(!text.contains("hunter2"));
        assert!(text.contains("\"user\": \"me\""));
        assert!(text.contains("Gutenberg"));
        assert_eq!(sign_in, vec![SignIn::Catalog("Home".into())]);
    }

    #[test]
    fn free_names() {
        let dir = std::env::temp_dir().join(format!("kb-names-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let a = file_name(&dir, "Erez 2026-12-30");
        assert_eq!(
            a.file_name().and_then(|n| n.to_str()),
            Some("Erez 2026-12-30.koreink-backup")
        );
        let _ = std::fs::write(&a, b"x");
        let b = file_name(&dir, "Erez 2026-12-30");
        assert_eq!(
            b.file_name().and_then(|n| n.to_str()),
            Some("Erez 2026-12-30 (2).koreink-backup")
        );
        let c = file_name(&dir, "../.x/y\n");
        assert!(c.starts_with(&dir));
        assert_eq!(c.parent(), Some(dir.as_path()));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
