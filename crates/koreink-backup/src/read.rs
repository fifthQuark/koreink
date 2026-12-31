// SPDX-License-Identifier: MIT OR Apache-2.0
//! Reading a backup: what it says it holds ([`open`]), checking every file in it ([`check`]),
//! and bringing it back ([`restore`]).

use std::collections::{BTreeMap, BTreeSet};
use std::fs::File;
use std::io::{self, BufReader, Read, Write};
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};

use crate::make::hex;
use crate::places::{OPDS, Part, Places, SHELL_FILE, moved, read_small, safe_name};
use crate::{MANIFEST, MAX_FILES, MAX_MANIFEST, MAX_SUMS, Manifest, Progress, SUMS, SignIn, Sizes};

/// Why a backup cannot be read or brought back. When bringing back fails, nothing on the device
/// has changed, unless it says otherwise.
#[derive(Debug)]
pub enum ReadError {
    /// The file cannot be read.
    Unreadable(io::Error),
    /// It is not a Kore Ink backup.
    NotABackup,
    /// It was made by a newer Kore Ink, in a format this one does not know.
    Newer,
    /// It is damaged or cut short: a sum is wrong, or a file is missing or out of place.
    Damaged,
    /// Not enough room on the device: bytes needed and free.
    NoRoom {
        /// Bytes needed.
        needed: u64,
        /// Bytes free.
        free: u64,
    },
    /// Files could not be written on the device.
    Unwritable(io::Error),
    /// Files were being put in place when one could not be: those before it are back, and what
    /// they replaced is in this folder.
    Partly(PathBuf, io::Error),
    /// The person stopped it.
    Stopped,
}

impl std::fmt::Display for ReadError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // For logs and the command line; the pages say it in the person's language.
        match self {
            ReadError::Unreadable(e) => write!(f, "cannot read: {e}"), // text-check: not for people
            ReadError::NotABackup => f.write_str("not a Kore Ink backup"), // text-check: not for people
            ReadError::Newer => f.write_str("made by a newer Kore Ink"), // text-check: not for people
            ReadError::Damaged => f.write_str("damaged"), // text-check: not for people
            ReadError::NoRoom { needed, free } => {
                // text-check: not for people
                write!(f, "no room: {needed} needed, {free} free")
            }
            ReadError::Unwritable(e) => write!(f, "cannot write: {e}"), // text-check: not for people
            ReadError::Partly(p, e) => {
                // text-check: not for people
                write!(f, "partly done ({e}); replaced files in {}", p.display())
            }
            ReadError::Stopped => f.write_str("stopped"), // text-check: not for people
        }
    }
}

/// A backup, checked.
#[derive(Debug, Clone)]
pub struct Contents {
    /// What it says about itself.
    pub manifest: Manifest,
    /// Files and bytes in each part, as counted.
    pub sizes: Sizes,
    /// Books in it that are already on this device, the same.
    pub books_here: u64,
    /// Bytes it would add to this device.
    pub needs: u64,
}

/// What bringing a backup back did.
#[derive(Debug, Clone)]
pub struct Restored {
    /// What it says about itself.
    pub manifest: Manifest,
    /// Files and bytes put in place, in each part.
    pub sizes: Sizes,
    /// Files that were already there, the same, and were left alone.
    pub same: u64,
    /// Where files that were replaced now are, if any were.
    pub kept: Option<PathBuf>,
    /// Sign-ins to give again.
    pub sign_in_again: Vec<SignIn>,
}

/// What a backup says about itself. Reads only its first file.
pub fn open(file: &Path) -> Result<Manifest, ReadError> {
    let f = File::open(file).map_err(ReadError::Unreadable)?;
    let mut tar = tar::Archive::new(BufReader::new(f));
    let mut entries = tar.entries().map_err(|_| ReadError::NotABackup)?;
    let first = entries
        .next()
        .ok_or(ReadError::NotABackup)?
        .map_err(|_| ReadError::NotABackup)?;
    read_manifest(first)
}

fn read_manifest<R: Read>(mut e: tar::Entry<'_, R>) -> Result<Manifest, ReadError> {
    let name = e.path_bytes().into_owned();
    if name != MANIFEST.as_bytes()
        || e.header().entry_type() != tar::EntryType::Regular
        || e.size() > MAX_MANIFEST
    {
        return Err(ReadError::NotABackup);
    }
    let mut bytes = Vec::new();
    e.by_ref()
        .take(MAX_MANIFEST)
        .read_to_end(&mut bytes)
        .map_err(|_| ReadError::NotABackup)?;
    let v: serde_json::Value = serde_json::from_slice(&bytes).map_err(|_| ReadError::NotABackup)?;
    Manifest::from_json(&v)
}

/// Read every file in `file` once, checking names and sums, giving each to `sink` with its name,
/// size and whether it is a program. Returns the manifest when every sum is right.
fn pass(
    file: &Path,
    progress: &Progress,
    mut sink: impl FnMut(&str, u64, bool, &mut dyn Read) -> Result<(), ReadError>,
) -> Result<Manifest, ReadError> {
    let f = File::open(file).map_err(ReadError::Unreadable)?;
    let total = f.metadata().map(|m| m.len()).unwrap_or(0);
    progress.start(total);
    let mut tar = tar::Archive::new(BufReader::with_capacity(256 * 1024, f));
    let mut entries = tar.entries().map_err(|_| ReadError::NotABackup)?;
    let manifest = read_manifest(
        entries
            .next()
            .ok_or(ReadError::NotABackup)?
            .map_err(|_| ReadError::NotABackup)?,
    )?;
    let mut seen: BTreeMap<String, String> = BTreeMap::new();
    let mut sums: Option<BTreeMap<String, String>> = None;
    for e in entries {
        if progress.stopped() {
            return Err(ReadError::Stopped);
        }
        let mut e = e.map_err(|_| ReadError::Damaged)?;
        if sums.is_some() {
            return Err(ReadError::Damaged); // Nothing may follow the sums.
        }
        let kind = e.header().entry_type();
        if kind == tar::EntryType::Directory {
            continue;
        }
        if kind != tar::EntryType::Regular {
            return Err(ReadError::Damaged);
        }
        let name =
            String::from_utf8(e.path_bytes().into_owned()).map_err(|_| ReadError::Damaged)?;
        let size = e.size();
        if name == SUMS {
            if size > MAX_SUMS {
                return Err(ReadError::Damaged);
            }
            let mut text = String::new();
            e.by_ref()
                .take(MAX_SUMS)
                .read_to_string(&mut text)
                .map_err(|_| ReadError::Damaged)?;
            sums = Some(parse_sums(&text).ok_or(ReadError::Damaged)?);
            continue;
        }
        if !safe_name(&name) || Part::of(&name).is_none() || seen.contains_key(&name) {
            return Err(ReadError::Damaged);
        }
        if seen.len() >= MAX_FILES {
            return Err(ReadError::Damaged);
        }
        let exec = e.header().mode().is_ok_and(|m| m & 0o111 != 0);
        let mut r = Checked {
            inner: &mut e,
            hash: Sha256::new(),
            read: 0,
            progress,
        };
        sink(&name, size, exec, &mut r)?;
        io::copy(&mut r, &mut io::sink()).map_err(|_| ReadError::Damaged)?;
        if r.read != size {
            return Err(ReadError::Damaged);
        }
        let sum = hex(&r.hash.finalize());
        seen.insert(name, sum);
    }
    let sums = sums.ok_or(ReadError::Damaged)?;
    if sums != seen {
        return Err(ReadError::Damaged);
    }
    Ok(manifest)
}

struct Checked<'a, 'b, R> {
    inner: &'b mut R,
    hash: Sha256,
    read: u64,
    progress: &'a Progress,
}

impl<R: Read> Read for Checked<'_, '_, R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let n = self.inner.read(buf)?;
        let got = buf.get(..n).unwrap_or_default();
        self.hash.update(got);
        self.read += n as u64;
        self.progress.add(n as u64);
        Ok(n)
    }
}

fn parse_sums(text: &str) -> Option<BTreeMap<String, String>> {
    let mut out = BTreeMap::new();
    for line in text.lines() {
        let (sum, name) = line.split_once("  ")?;
        if sum.len() != 64 || !sum.bytes().all(|b| b.is_ascii_hexdigit()) {
            return None;
        }
        if out
            .insert(name.to_owned(), sum.to_ascii_lowercase())
            .is_some()
        {
            return None;
        }
    }
    Some(out)
}

/// Check every file in a backup, and see what it would add to this device.
pub fn check(file: &Path, places: &Places, progress: &Progress) -> Result<Contents, ReadError> {
    let mut sizes = Sizes::default();
    let mut books_here = 0;
    let mut needs = 0;
    let manifest = open(file)?;
    let got = pass(file, progress, |name, size, _, r| {
        let Some(part) = Part::of(name) else {
            return Err(ReadError::Damaged);
        };
        sizes.add(part, size);
        // Here only when the same: same size, then the same sum.
        let dest = destination(places, &manifest, name)
            .filter(|d| std::fs::metadata(d).is_ok_and(|m| m.is_file() && m.len() == size));
        let here = match dest {
            Some(d) => {
                let mut h = Sha256::new();
                let mut buf = vec![0u8; 64 * 1024];
                loop {
                    let n = r.read(&mut buf).map_err(|_| ReadError::Damaged)?;
                    if n == 0 {
                        break;
                    }
                    h.update(buf.get(..n).unwrap_or_default());
                }
                sum_of(&d).is_some_and(|s| s == h.finalize().to_vec())
            }
            None => false,
        };
        if part == Part::Books && here {
            books_here += 1;
        } else {
            needs += size;
        }
        Ok(())
    })?;
    let free = crate::free_space(&places.home).unwrap_or(u64::MAX);
    let needed = needs + 1024 * 1024;
    if free < needed {
        return Err(ReadError::NoRoom { needed, free });
    }
    Ok(Contents {
        manifest: got,
        sizes,
        books_here,
        needs,
    })
}

/// Where a file in the backup goes on this device, or `None` when it has no place here, such as
/// a book from a folder outside the old home folder.
pub(crate) fn destination(places: &Places, m: &Manifest, name: &str) -> Option<PathBuf> {
    let (top, rest) = name.split_once('/')?;
    let data = places.koreink_data();
    Some(match top {
        "books" => {
            let (n, inside) = rest.split_once('/')?;
            folder_base(places, m, n.parse().ok()?)?.join(inside)
        }
        "notes" => {
            // The reader keeps notes by the book's whole path.
            let old = Path::new("/").join(rest);
            let new = remap(places, m, &old);
            let rel = new.strip_prefix("/").ok()?;
            places.reader_data().join("notes").join(rel)
        }
        "reader" => places.reader_data().join(rest),
        "library" => data.join(rest),
        "settings" => places.config.join(rest),
        "look" => data.join(rest),
        "sources" if rest == "catalogs.json" => data.join("plugin-data").join(OPDS).join(rest),
        "sources" => data.join(rest),
        "dictionaries" => places.dictionaries().join(rest),
        _ => return None,
    })
}

/// Where book folder `n` of the backup is on this device: the main one is the main one, others
/// keep their place in the home folder.
fn folder_base(places: &Places, m: &Manifest, n: usize) -> Option<PathBuf> {
    if n == 0 {
        return Some(places.main_books().to_path_buf());
    }
    let old = Path::new(m.folders.get(n)?);
    moved(old, Path::new(&m.home), &places.home)
}

/// A path from the old device, as it is on this one.
fn remap(places: &Places, m: &Manifest, old: &Path) -> PathBuf {
    let mut folders: Vec<(usize, &String)> = m.folders.iter().enumerate().collect();
    folders.sort_by_key(|(_, f)| std::cmp::Reverse(f.len()));
    for (n, f) in folders {
        if let Some(base) = folder_base(places, m, n)
            && let Some(p) = moved(old, Path::new(f), &base)
        {
            return p;
        }
    }
    moved(old, Path::new(&m.home), &places.home).unwrap_or_else(|| old.to_path_buf())
}

/// Bring a backup back into `places`. See the crate's documentation for what happens to what is
/// already there.
pub fn restore(file: &Path, places: &Places, progress: &Progress) -> Result<Restored, ReadError> {
    let manifest = open(file)?;
    let free = crate::free_space(&places.home).unwrap_or(u64::MAX);
    let needed = manifest.sizes.bytes() + 1024 * 1024;
    if free < needed {
        return Err(ReadError::NoRoom { needed, free });
    }
    let work = places.work();
    std::fs::create_dir_all(&work).map_err(ReadError::Unwritable)?;
    let _ = std::fs::set_permissions(&work, std::fs::Permissions::from_mode(0o700));
    let stamp = crate::now();
    let staging = work.join(format!("restoring-{stamp}")); // text-check: not for people (a folder name)
    if staging.exists() {
        std::fs::remove_dir_all(&staging).map_err(ReadError::Unwritable)?;
    }
    std::fs::create_dir(&staging).map_err(ReadError::Unwritable)?;
    let mut staged: Vec<String> = Vec::new();
    let got = pass(file, progress, |name, _, exec, r| {
        let to = staging.join(name);
        if let Some(parent) = to.parent() {
            std::fs::create_dir_all(parent).map_err(ReadError::Unwritable)?;
        }
        let mut out = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(if exec { 0o755 } else { 0o644 })
            .open(&to)
            .map_err(ReadError::Unwritable)?;
        io::copy(r, &mut out).map_err(|e| {
            if e.kind() == io::ErrorKind::InvalidData || e.kind() == io::ErrorKind::UnexpectedEof {
                ReadError::Damaged
            } else {
                ReadError::Unwritable(e)
            }
        })?;
        out.sync_all().map_err(ReadError::Unwritable)?;
        staged.push(name.to_owned());
        Ok(())
    });
    let manifest = match got {
        Ok(m) if m == manifest => m,
        Ok(_) => {
            let _ = std::fs::remove_dir_all(&staging);
            return Err(ReadError::Damaged);
        }
        Err(e) => {
            let _ = std::fs::remove_dir_all(&staging);
            return Err(e);
        }
    };
    let before = work.join(format!("before-{stamp}")); // text-check: not for people (a folder name)
    let mut done = Restored {
        manifest: manifest.clone(),
        sizes: Sizes::default(),
        same: 0,
        kept: None,
        sign_in_again: manifest.sign_in_again.clone(),
    };
    for name in &staged {
        let from = staging.join(name);
        let Some(to) = destination(places, &manifest, name) else {
            continue;
        };
        let part = Part::of(name).unwrap_or(Part::Settings);
        let size = std::fs::metadata(&from).map(|m| m.len()).unwrap_or(0);
        let placed = if name == "sources/catalogs.json" {
            place_catalogs(&from, &to, &before).map(|()| true)
        } else {
            // text-check: not for people
            if *name == format!("settings/{SHELL_FILE}") {
                rewrite_shell(&from, places, &manifest);
            }
            if part == Part::Library {
                // A database's journals belong to the copy being replaced.
                for end in ["-wal", "-shm", "-journal"] {
                    let mut j = to.clone().into_os_string();
                    j.push(end);
                    let j = PathBuf::from(j);
                    if j.exists() {
                        let aside = before.join(format!("{name}{end}"));
                        if let Err(e) = move_file(&j, &aside) {
                            let _ = std::fs::remove_dir_all(&staging);
                            return Err(partly(&before, e));
                        }
                    }
                }
            }
            place(&from, &to, &before.join(name))
        };
        match placed {
            Ok(true) => done.sizes.add(part, size),
            Ok(false) => done.same += 1,
            Err(e) => {
                let _ = std::fs::remove_dir_all(&staging);
                return Err(partly(&before, e));
            }
        }
    }
    let _ = std::fs::remove_dir_all(&staging);
    if before.exists() {
        done.kept = Some(before);
    }
    Ok(done)
}

fn partly(before: &Path, e: io::Error) -> ReadError {
    ReadError::Partly(before.to_path_buf(), e)
}

/// Put `from` at `to`. What is at `to` and differs goes to `aside` first. False when `to` was
/// already the same file.
fn place(from: &Path, to: &Path, aside: &Path) -> io::Result<bool> {
    if let Ok(m) = std::fs::symlink_metadata(to) {
        if m.is_file() && same_file(from, to) {
            return Ok(false);
        }
        move_file(to, aside)?;
    }
    if let Some(parent) = to.parent() {
        std::fs::create_dir_all(parent)?;
    }
    move_file(from, to)?;
    Ok(true)
}

fn same_file(a: &Path, b: &Path) -> bool {
    let (Ok(ma), Ok(mb)) = (std::fs::metadata(a), std::fs::metadata(b)) else {
        return false;
    };
    ma.len() == mb.len() && sum_of(a).is_some() && sum_of(a) == sum_of(b)
}

fn sum_of(p: &Path) -> Option<Vec<u8>> {
    let mut f = File::open(p).ok()?;
    let mut h = Sha256::new();
    let mut buf = vec![0u8; 64 * 1024];
    loop {
        let n = f.read(&mut buf).ok()?;
        if n == 0 {
            break;
        }
        h.update(buf.get(..n)?);
    }
    Some(h.finalize().to_vec())
}

/// Rename, or copy and remove when `to` is on another file system.
fn move_file(from: &Path, to: &Path) -> io::Result<()> {
    if let Some(parent) = to.parent() {
        std::fs::create_dir_all(parent)?;
    }
    match std::fs::rename(from, to) {
        Ok(()) => Ok(()),
        Err(e) if e.raw_os_error() == Some(rustix::io::Errno::XDEV.raw_os_error()) => {
            if std::fs::symlink_metadata(from)?.is_dir() {
                return Err(e);
            }
            std::fs::copy(from, to)?;
            File::open(to)?.sync_all()?;
            std::fs::remove_file(from)
        }
        Err(e) => Err(e),
    }
}

/// The book folders in the backup's `shell.toml`, changed to this device's.
fn rewrite_shell(file: &Path, places: &Places, m: &Manifest) {
    let Some(text) = read_small(file, 1024 * 1024) else {
        return;
    };
    let Ok(mut doc) = text.parse::<toml_edit::DocumentMut>() else {
        return;
    };
    let Some(list) = doc
        .get_mut("book_folders")
        .and_then(toml_edit::Item::as_array_mut)
    else {
        return;
    };
    let mut new = toml_edit::Array::new();
    for v in list.iter() {
        if let Some(s) = v.as_str() {
            new.push(
                remap(places, m, Path::new(s))
                    .to_string_lossy()
                    .into_owned(),
            );
        }
    }
    *list = new;
    let _ = std::fs::write(file, doc.to_string());
}

/// Add the backup's catalogs to those already set up here: a catalog already here, by its
/// address, is kept as it is, with its sign-in. The list stays readable by the person only.
fn place_catalogs(from: &Path, to: &Path, before: &Path) -> io::Result<()> {
    let bad = || io::Error::other("catalogs"); // text-check: not for people
    let theirs: serde_json::Value =
        serde_json::from_str(&read_small(from, 4 * 1024 * 1024).ok_or_else(bad)?)
            .map_err(|_| bad())?;
    let here: Option<serde_json::Value> =
        read_small(to, 4 * 1024 * 1024).and_then(|t| serde_json::from_str(&t).ok());
    let merged = match here {
        Some(mut here)
            if here
                .get("catalogs")
                .is_some_and(serde_json::Value::is_array) =>
        {
            let list = here
                .get_mut("catalogs")
                .and_then(serde_json::Value::as_array_mut)
                .ok_or_else(bad)?;
            let url =
                |c: &serde_json::Value| c.get("url").and_then(|u| u.as_str()).map(str::to_owned);
            let urls: BTreeSet<String> = list.iter().filter_map(url).collect();
            let mut ids: BTreeSet<String> = list
                .iter()
                .filter_map(|c| c.get("id").and_then(|i| i.as_str()).map(str::to_owned))
                .collect();
            let mut next = ids
                .iter()
                .filter_map(|i| i.strip_prefix('c').and_then(|n| n.parse::<u64>().ok()))
                .max()
                .unwrap_or(0)
                + 1;
            for c in theirs
                .get("catalogs")
                .and_then(serde_json::Value::as_array)
                .into_iter()
                .flatten()
            {
                if url(c).is_some_and(|u| urls.contains(&u)) || list.len() >= 100 {
                    continue;
                }
                let mut c = c.clone();
                let id = c.get("id").and_then(|i| i.as_str()).map(str::to_owned);
                if id.as_ref().is_none_or(|i| ids.contains(i)) {
                    let new_id = format!("c{next}"); // text-check: not for people (an id)
                    next += 1;
                    c["id"] = serde_json::json!(new_id);
                }
                if let Some(i) = c.get("id").and_then(|i| i.as_str()) {
                    ids.insert(i.to_owned());
                }
                list.push(c);
            }
            here
        }
        Some(_) => {
            // Unreadable here: kept aside, and the backup's list used.
            move_file(to, &before.join("sources/catalogs.json"))?;
            theirs
        }
        None => theirs,
    };
    let dir = to.parent().ok_or_else(bad)?;
    std::fs::create_dir_all(dir)?;
    std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700))?;
    let temp = dir.join(".catalogs.json.new");
    let mut f = std::fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(0o600)
        .open(&temp)?;
    f.write_all(&serde_json::to_vec_pretty(&merged).map_err(|_| bad())?)?;
    f.sync_all()?;
    std::fs::rename(&temp, to)?;
    let _ = std::fs::remove_file(from);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn places(home: &str) -> Places {
        let h = PathBuf::from(home);
        Places {
            config: h.join(".config/koreink"),
            data_home: h.join(".local/share"),
            books: vec![h.join("Books"), h.join("Comics")],
            home: h,
        }
    }

    fn manifest() -> Manifest {
        Manifest {
            version: "0".into(),
            made: 0,
            person: "A".into(),
            home: "/home/a".into(),
            folders: vec!["/home/a/Books".into(), "/home/a/More/Comics".into()],
            books: true,
            sizes: Sizes::default(),
            sign_in_again: Vec::new(),
            folders_left_out: Vec::new(),
        }
    }

    #[test]
    fn destinations_follow_the_new_home() {
        let p = places("/home/b");
        let m = manifest();
        let d = |n: &str| destination(&p, &m, n).map(|d| d.to_string_lossy().into_owned());
        assert_eq!(
            d("books/0/Dune.epub").as_deref(),
            Some("/home/b/Books/Dune.epub")
        );
        assert_eq!(
            d("books/1/x.cbz").as_deref(),
            Some("/home/b/More/Comics/x.cbz")
        );
        assert_eq!(d("books/7/x.cbz"), None);
        assert_eq!(
            d("notes/home/a/Books/Dune.sdr/metadata.epub.lua").as_deref(),
            Some(
                "/home/b/.local/share/koreink-reader/notes/home/b/Books/Dune.sdr/metadata.epub.lua"
            )
        );
        assert_eq!(
            d("sources/catalogs.json").as_deref(),
            Some("/home/b/.local/share/koreink/plugin-data/org.koreink.opds/catalogs.json")
        );
        assert_eq!(
            d("settings/shell.toml").as_deref(),
            Some("/home/b/.config/koreink/shell.toml")
        );
        assert_eq!(
            d("dictionaries/en/en.ifo").as_deref(),
            Some("/home/b/.local/share/stardict/dic/en/en.ifo")
        );
    }

    #[test]
    fn sums_parse_strictly() {
        let a = "a".repeat(64);
        assert!(parse_sums(&format!("{a}  books/0/x\n")).is_some());
        assert!(parse_sums(&format!("{a} books/0/x\n")).is_none());
        assert!(parse_sums(&format!("{a}  x\n{a}  x\n")).is_none());
        assert!(parse_sums("zz  x\n").is_none());
    }
}
