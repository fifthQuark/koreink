// SPDX-License-Identifier: MIT OR Apache-2.0
//! The file browser's model (docs/26), shared by the portal's file picker, the Files app and
//! Settings' pickers. No user interface here: listing a folder, sorting, what kind a file is,
//! matching an app's file types, the places to start from, names, and copying and moving folders.
//! Moving to the Trash is GIO's (the freedesktop Trash), in the shell.
//!
//! Nothing here follows a link out of a folder while copying, and nothing panics on what it reads.
#![forbid(unsafe_code)]

use std::cmp::Ordering;
use std::io;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

/// What kind of file, for its icon and for "Show: Pictures".
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Kind {
    /// A folder.
    Folder,
    /// EPUB, comic books, FictionBook, MOBI and the like.
    Book,
    /// PDF.
    Pdf,
    /// PNG, JPEG, GIF, WebP, BMP, TIFF, SVG.
    Picture,
    /// Music and audiobooks.
    Audio,
    /// Films.
    Video,
    /// Plain text, Markdown, notes.
    Text,
    /// Zip, tar and other archives.
    Archive,
    /// Anything else.
    Other,
}

impl Kind {
    /// The Phosphor icon for it (docs/10).
    pub fn icon(self) -> &'static str {
        match self {
            Kind::Folder => "folder",
            Kind::Book => "book",
            Kind::Pdf => "file-pdf",
            Kind::Picture => "file-image",
            Kind::Audio => "file-audio",
            Kind::Video => "file-video",
            Kind::Text => "file-text",
            Kind::Archive => "file-zip",
            Kind::Other => "file",
        }
    }
}

/// Endings and the kind and media type they stand for. The first bytes decide when they say
/// more (`sniff`), so a download named oddly is still shown right (as D93 does for plugins).
const ENDINGS: &[(&str, Kind, &str)] = &[
    ("epub", Kind::Book, "application/epub+zip"),
    ("fb2", Kind::Book, "application/x-fictionbook+xml"),
    ("mobi", Kind::Book, "application/x-mobipocket-ebook"),
    ("azw3", Kind::Book, "application/vnd.amazon.mobi8-ebook"),
    ("djvu", Kind::Book, "image/vnd.djvu"),
    ("cbz", Kind::Book, "application/vnd.comicbook+zip"),
    ("cbr", Kind::Book, "application/vnd.comicbook-rar"),
    ("pdf", Kind::Pdf, "application/pdf"),
    ("png", Kind::Picture, "image/png"),
    ("jpg", Kind::Picture, "image/jpeg"),
    ("jpeg", Kind::Picture, "image/jpeg"),
    ("gif", Kind::Picture, "image/gif"),
    ("webp", Kind::Picture, "image/webp"),
    ("bmp", Kind::Picture, "image/bmp"),
    ("tif", Kind::Picture, "image/tiff"),
    ("tiff", Kind::Picture, "image/tiff"),
    ("svg", Kind::Picture, "image/svg+xml"),
    ("mp3", Kind::Audio, "audio/mpeg"),
    ("m4a", Kind::Audio, "audio/mp4"),
    ("m4b", Kind::Audio, "audio/mp4"),
    ("ogg", Kind::Audio, "audio/ogg"),
    ("opus", Kind::Audio, "audio/ogg"),
    ("flac", Kind::Audio, "audio/flac"),
    ("wav", Kind::Audio, "audio/x-wav"),
    ("mp4", Kind::Video, "video/mp4"),
    ("mkv", Kind::Video, "video/x-matroska"),
    ("webm", Kind::Video, "video/webm"),
    ("txt", Kind::Text, "text/plain"),
    ("md", Kind::Text, "text/markdown"),
    ("html", Kind::Text, "text/html"),
    ("csv", Kind::Text, "text/csv"),
    ("toml", Kind::Text, "application/toml"),
    ("json", Kind::Text, "application/json"),
    ("rnote", Kind::Other, "application/x-rnote"),
    ("xopp", Kind::Other, "application/x-xopp"),
    ("zip", Kind::Archive, "application/zip"),
    ("tar", Kind::Archive, "application/x-tar"),
    ("gz", Kind::Archive, "application/gzip"),
    ("xz", Kind::Archive, "application/x-xz"),
    ("7z", Kind::Archive, "application/x-7z-compressed"),
];

/// The part after the last dot, in small letters; none for a name that starts with its only dot.
pub fn ending(name: &str) -> Option<String> {
    let (stem, end) = name.rsplit_once('.')?;
    (!stem.is_empty() && !end.is_empty()).then(|| end.to_lowercase())
}

/// Kind and media type from the name alone.
pub fn by_name(name: &str) -> (Kind, Option<&'static str>) {
    let Some(end) = ending(name) else {
        return (Kind::Other, None);
    };
    ENDINGS
        .iter()
        .find(|(e, _, _)| *e == end)
        .map_or((Kind::Other, None), |(_, k, m)| (*k, Some(*m)))
}

/// Kind from the first bytes, when they are clear.
pub fn sniff(head: &[u8]) -> Option<(Kind, &'static str)> {
    let starts = |m: &[u8]| head.starts_with(m);
    if starts(b"%PDF-") {
        Some((Kind::Pdf, "application/pdf"))
    } else if starts(b"\x89PNG\r\n\x1a\n") {
        Some((Kind::Picture, "image/png"))
    } else if starts(b"\xff\xd8\xff") {
        Some((Kind::Picture, "image/jpeg"))
    } else if starts(b"GIF87a") || starts(b"GIF89a") {
        Some((Kind::Picture, "image/gif"))
    } else if head.len() >= 12 && starts(b"RIFF") && head.get(8..12) == Some(b"WEBP") {
        Some((Kind::Picture, "image/webp"))
    } else if starts(b"PK\x03\x04") {
        // An EPUB says so in its first file, which is stored first and unpacked (OCF).
        if head
            .windows(20)
            .any(|w| w == b"application/epub+zip")
        {
            Some((Kind::Book, "application/epub+zip"))
        } else {
            None
        }
    } else {
        None
    }
}

/// Kind and media type of a file: its first bytes when they are clear, else its name.
pub fn kind_of(path: &Path) -> (Kind, Option<&'static str>) {
    let name = file_name(path);
    let mut head = [0u8; 64];
    let read = std::fs::File::open(path)
        .and_then(|mut f| io::Read::read(&mut f, &mut head))
        .unwrap_or(0);
    if let Some((k, m)) = head.get(..read).and_then(sniff) {
        return (k, Some(m));
    }
    by_name(&name)
}

/// The last part of a path as text, or the whole path for `/`.
pub fn file_name(path: &Path) -> String {
    path.file_name()
        .map_or_else(|| path.display().to_string(), |n| n.to_string_lossy().into_owned())
}

/// One thing in a folder.
#[derive(Debug, Clone, PartialEq)]
pub struct Entry {
    /// Where it is.
    pub path: PathBuf,
    /// Its name.
    pub name: String,
    /// What kind, from its name (cheap; `kind_of` reads the file).
    pub kind: Kind,
    /// Its media type from its name, if known.
    pub mime: Option<&'static str>,
    /// Bytes, for files.
    pub size: u64,
    /// Last changed.
    pub modified: Option<SystemTime>,
}

impl Entry {
    /// True for a folder.
    pub fn is_folder(&self) -> bool {
        self.kind == Kind::Folder
    }
}

/// How a folder is sorted. Folders always come first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Sort {
    /// A to Z, numbers in order: "Part 2" before "Part 10".
    #[default]
    Name,
    /// Newest first.
    Date,
    /// Largest first.
    Size,
}

impl Sort {
    /// Every order, as offered.
    pub const ALL: [Sort; 3] = [Sort::Name, Sort::Date, Sort::Size];

    /// The word kept in settings.
    pub fn word(self) -> &'static str {
        match self {
            Sort::Name => "name",
            Sort::Date => "date",
            Sort::Size => "size",
        }
    }

    /// From the word kept in settings.
    pub fn from_word(w: &str) -> Option<Sort> {
        Sort::ALL.into_iter().find(|s| s.word() == w)
    }
}

/// Names compared as people expect: case ignored, runs of digits by their value.
pub fn natural(a: &str, b: &str) -> Ordering {
    let (mut x, mut y) = (a.chars().peekable(), b.chars().peekable());
    loop {
        match (x.peek().copied(), y.peek().copied()) {
            (None, None) => return a.cmp(b),
            (None, Some(_)) => return Ordering::Less,
            (Some(_), None) => return Ordering::Greater,
            (Some(c), Some(d)) if c.is_ascii_digit() && d.is_ascii_digit() => {
                let take = |it: &mut std::iter::Peekable<std::str::Chars<'_>>| {
                    let mut s = String::new();
                    while let Some(c) = it.peek().copied().filter(char::is_ascii_digit) {
                        s.push(c);
                        it.next();
                    }
                    s
                };
                let (m, n) = (take(&mut x), take(&mut y));
                let (m2, n2) = (m.trim_start_matches('0'), n.trim_start_matches('0'));
                let o = m2.len().cmp(&n2.len()).then_with(|| m2.cmp(n2));
                if o != Ordering::Equal {
                    return o;
                }
            }
            (Some(c), Some(d)) => {
                let o = c.to_lowercase().cmp(d.to_lowercase());
                if o != Ordering::Equal {
                    return o;
                }
                x.next();
                y.next();
            }
        }
    }
}

/// Sort `entries` in place: folders first, then by `sort`, names breaking ties.
pub fn sort(entries: &mut [Entry], sort: Sort) {
    entries.sort_by(|a, b| {
        b.is_folder()
            .cmp(&a.is_folder())
            .then_with(|| match sort {
                Sort::Name => Ordering::Equal,
                Sort::Date => b.modified.cmp(&a.modified),
                Sort::Size => b.size.cmp(&a.size),
            })
            .then_with(|| natural(&a.name, &b.name))
    });
}

/// What to list in a folder.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Listing {
    /// Names starting with a dot too.
    pub hidden: bool,
    /// Folders only, for choosing a folder.
    pub folders_only: bool,
    /// The order.
    pub sort: Sort,
}

/// The folder's contents, sorted. Links are followed to see what they point to; one that points
/// nowhere is left out. Names that are not text are shown as near as possible.
pub fn list(dir: &Path, how: Listing) -> io::Result<Vec<Entry>> {
    let mut out = Vec::new();
    for item in std::fs::read_dir(dir)? {
        let Ok(item) = item else { continue };
        let name = item.file_name().to_string_lossy().into_owned();
        if !how.hidden && name.starts_with('.') {
            continue;
        }
        let path = item.path();
        let Ok(meta) = std::fs::metadata(&path) else {
            continue;
        };
        let folder = meta.is_dir();
        if how.folders_only && !folder {
            continue;
        }
        let (kind, mime) = if folder {
            (Kind::Folder, None)
        } else {
            by_name(&name)
        };
        out.push(Entry {
            path,
            name,
            kind,
            mime,
            size: if folder { 0 } else { meta.len() },
            modified: meta.modified().ok(),
        });
    }
    sort(&mut out, how.sort);
    Ok(out)
}

/// One rule of an app's file type, as the portal gives it: a glob such as `*.png` (0) or a media
/// type such as `image/png` or `image/*` (1).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Pattern {
    /// Matched against the name, case ignored.
    Glob(String),
    /// Matched against the media type.
    Mime(String),
}

/// A named set of rules, such as "Pictures": `*.png`, `image/jpeg`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Filter {
    /// The app's name for it, shown as it is.
    pub name: String,
    /// Any rule matching is enough.
    pub patterns: Vec<Pattern>,
}

/// True when `name` matches the shell-style `pattern`: `*`, `?` and `[abc]`, case ignored.
pub fn glob(pattern: &str, name: &str) -> bool {
    let p: Vec<char> = pattern.to_lowercase().chars().collect();
    let n: Vec<char> = name.to_lowercase().chars().collect();
    glob_at(&p, &n)
}

fn glob_at(p: &[char], n: &[char]) -> bool {
    match p.split_first() {
        None => n.is_empty(),
        Some(('*', rest)) => (0..=n.len()).any(|i| n.get(i..).is_some_and(|tail| glob_at(rest, tail))),
        Some(('?', rest)) => n.split_first().is_some_and(|(_, tail)| glob_at(rest, tail)),
        Some(('[', rest)) => {
            let Some(close) = rest.iter().position(|c| *c == ']') else {
                return n.first() == Some(&'[') && glob_at(rest, n.get(1..).unwrap_or_default());
            };
            let (set, after) = (rest.get(..close).unwrap_or_default(), rest.get(close + 1..).unwrap_or_default());
            let Some((c, tail)) = n.split_first() else {
                return false;
            };
            let (negate, set) = match set.split_first() {
                Some(('!' | '^', s)) => (true, s),
                _ => (false, set),
            };
            let mut hit = false;
            let mut i = 0;
            while let Some(a) = set.get(i) {
                if set.get(i + 1) == Some(&'-')
                    && let Some(b) = set.get(i + 2)
                {
                    hit |= a <= c && c <= b;
                    i += 3;
                } else {
                    hit |= a == c;
                    i += 1;
                }
            }
            hit != negate && glob_at(after, tail)
        }
        Some((c, rest)) => n.split_first().is_some_and(|(d, tail)| c == d && glob_at(rest, tail)),
    }
}

/// True when the media type `have` is `want`, or inside it (`image/*`). `is_a` can say more,
/// such as the system's media database saying an EPUB is a kind of zip.
pub fn mime_matches(want: &str, have: &str, is_a: &dyn Fn(&str, &str) -> bool) -> bool {
    let want = want.to_lowercase();
    if let Some(group) = want.strip_suffix("/*") {
        return have.split('/').next() == Some(group);
    }
    want == have || is_a(have, &want)
}

impl Filter {
    /// True when the entry is shown under this filter. Folders always are, to go into them.
    /// `mime_of` gives a file's media type when its name says none.
    pub fn accepts(
        &self,
        e: &Entry,
        mime_of: &dyn Fn(&Path) -> Option<String>,
        is_a: &dyn Fn(&str, &str) -> bool,
    ) -> bool {
        if e.is_folder() || self.patterns.is_empty() {
            return true;
        }
        let mut mime: Option<Option<String>> = None;
        self.patterns.iter().any(|p| match p {
            Pattern::Glob(g) => glob(g, &e.name),
            Pattern::Mime(m) => {
                let have = mime
                    .get_or_insert_with(|| {
                        e.mime.map(str::to_owned).or_else(|| mime_of(&e.path))
                    })
                    .clone();
                have.is_some_and(|h| mime_matches(m, &h, is_a))
            }
        })
    }
}

/// A place to start from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Place {
    /// Which place, for its name and icon.
    pub which: Which,
    /// Where it is.
    pub path: PathBuf,
}

/// The places Kore Ink offers, in order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Which {
    /// The person's home folder.
    Home,
    /// The first book folder.
    Books,
    /// Downloads.
    Downloads,
    /// Documents.
    Documents,
    /// Pictures.
    Pictures,
    /// Music.
    Music,
    /// An SD card or USB drive, with its label.
    Card(String),
    /// The whole file system.
    Device,
}

impl Which {
    /// The Phosphor icon for it.
    pub fn icon(&self) -> &'static str {
        match self {
            Which::Home => "house",
            Which::Books => "books",
            Which::Downloads => "download-simple",
            Which::Documents => "file-text",
            Which::Pictures => "file-image",
            Which::Music => "file-audio",
            Which::Card(_) => "hard-drives",
            Which::Device => "desktop",
        }
    }
}

/// Folders a person keeps things in, as the system names them (`xdg-user-dirs`), given as found.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct UserDirs {
    /// Home.
    pub home: Option<PathBuf>,
    /// The first book folder.
    pub books: Option<PathBuf>,
    /// Downloads.
    pub downloads: Option<PathBuf>,
    /// Documents.
    pub documents: Option<PathBuf>,
    /// Pictures.
    pub pictures: Option<PathBuf>,
    /// Music.
    pub music: Option<PathBuf>,
}

/// The places to start from: those that exist, each once, then cards, then the whole device.
pub fn places(dirs: &UserDirs, cards: &[(String, PathBuf)]) -> Vec<Place> {
    let mut out: Vec<Place> = Vec::new();
    let home = dirs.home.clone();
    for (which, path) in [
        (Which::Home, dirs.home.clone()),
        (Which::Books, dirs.books.clone()),
        (Which::Downloads, dirs.downloads.clone()),
        (Which::Documents, dirs.documents.clone()),
        (Which::Pictures, dirs.pictures.clone()),
        (Which::Music, dirs.music.clone()),
    ] {
        let Some(path) = path else { continue };
        // A folder the system sets to home itself (as xdg-user-dirs does when unset) is left out.
        if which != Which::Home && Some(&path) == home.as_ref() {
            continue;
        }
        if path.is_dir() && !out.iter().any(|p| p.path == path) {
            out.push(Place { which, path });
        }
    }
    for (label, path) in cards {
        out.push(Place {
            which: Which::Card(label.clone()),
            path: path.clone(),
        });
    }
    out.push(Place {
        which: Which::Device,
        path: PathBuf::from("/"),
    });
    out
}

/// Why a name cannot be used.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BadName {
    /// Nothing typed, or only spaces.
    Empty,
    /// `/`, or a name that is only dots.
    NotAllowed,
    /// Longer than the file system takes.
    TooLong,
}

/// Checks a name typed for a new file or folder, as it will be used: spaces at the ends removed.
pub fn check_name(name: &str) -> Result<String, BadName> {
    let n = name.trim();
    if n.is_empty() {
        return Err(BadName::Empty);
    }
    if n.contains('/') || n.contains('\0') || n.chars().all(|c| c == '.') {
        return Err(BadName::NotAllowed);
    }
    if n.len() > 255 {
        return Err(BadName::TooLong);
    }
    Ok(n.to_owned())
}

/// `name` in `dir`, or `name (2)`, `name (3)`... before its ending when that is taken.
pub fn free_name(dir: &Path, name: &str) -> PathBuf {
    let first = dir.join(name);
    if std::fs::symlink_metadata(&first).is_err() {
        return first;
    }
    let (stem, end) = match name.rsplit_once('.') {
        Some((s, e)) if !s.is_empty() => (s, format!(".{e}")),
        _ => (name, String::new()),
    };
    (2u32..)
        .map(|n| dir.join(format!("{stem} ({n}){end}"))) // text-check: not for people (a file name)
        .find(|p| std::fs::symlink_metadata(p).is_err())
        .unwrap_or(first)
}

/// Told how many bytes are done of how many, while copying.
pub type Progress<'a> = &'a mut dyn FnMut(u64, u64) -> bool;

/// Bytes in a file or folder, not following links.
pub fn size_of(path: &Path) -> u64 {
    let Ok(m) = std::fs::symlink_metadata(path) else {
        return 0;
    };
    if m.is_dir() {
        std::fs::read_dir(path)
            .map(|r| r.filter_map(Result::ok).map(|e| size_of(&e.path())).sum())
            .unwrap_or(0)
    } else {
        m.len()
    }
}

/// Copy `from` (a file or a whole folder) into `dir`, under a free name. Links are copied as
/// links. `progress` is told bytes done and the total, and stops the copy when it answers false;
/// what was copied so far is then removed. Copying a folder into itself is refused.
pub fn copy_into(from: &Path, dir: &Path, progress: Progress<'_>) -> io::Result<PathBuf> {
    let from_real = std::fs::canonicalize(from)?;
    let dir_real = std::fs::canonicalize(dir)?;
    if dir_real.starts_with(&from_real) {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "into itself")); // text-check: not for people (error kind)
    }
    let to = free_name(dir, &file_name(from));
    let total = size_of(from);
    let mut done = 0;
    match copy_tree(from, &to, &mut done, total, progress) {
        Ok(()) => Ok(to),
        Err(e) => {
            let _ = remove_all(&to);
            Err(e)
        }
    }
}

fn copy_tree(from: &Path, to: &Path, done: &mut u64, total: u64, progress: Progress<'_>) -> io::Result<()> {
    let meta = std::fs::symlink_metadata(from)?;
    if meta.file_type().is_symlink() {
        std::os::unix::fs::symlink(std::fs::read_link(from)?, to)?;
    } else if meta.is_dir() {
        std::fs::create_dir(to)?;
        for item in std::fs::read_dir(from)? {
            let item = item?;
            copy_tree(&item.path(), &to.join(item.file_name()), done, total, progress)?;
        }
    } else {
        let mut src = std::fs::File::open(from)?;
        let mut dst = std::fs::OpenOptions::new().write(true).create_new(true).open(to)?;
        let mut buf = vec![0u8; 256 * 1024];
        loop {
            let n = io::Read::read(&mut src, &mut buf)?;
            if n == 0 {
                break;
            }
            io::Write::write_all(&mut dst, buf.get(..n).unwrap_or_default())?;
            *done += n as u64;
            if !progress(*done, total) {
                return Err(io::Error::new(io::ErrorKind::Interrupted, "stopped")); // text-check: not for people (error kind)
            }
        }
        dst.sync_all()?;
        let _ = std::fs::set_permissions(to, meta.permissions());
    }
    Ok(())
}

/// Remove a file, a link or a whole folder. Links are removed, never followed.
pub fn remove_all(path: &Path) -> io::Result<()> {
    let m = std::fs::symlink_metadata(path)?;
    if m.is_dir() {
        std::fs::remove_dir_all(path)
    } else {
        std::fs::remove_file(path)
    }
}

/// Move `from` into `dir` under a free name: a rename on the same disk, otherwise a copy and
/// then removing the original once the copy is whole.
pub fn move_into(from: &Path, dir: &Path, progress: Progress<'_>) -> io::Result<PathBuf> {
    let from_real = std::fs::canonicalize(from)?;
    let dir_real = std::fs::canonicalize(dir)?;
    if dir_real.starts_with(&from_real) {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "into itself")); // text-check: not for people (error kind)
    }
    if from_real.parent() == Some(dir_real.as_path()) {
        return Ok(from.to_path_buf());
    }
    let to = free_name(dir, &file_name(from));
    match std::fs::rename(from, &to) {
        Ok(()) => Ok(to),
        Err(e) if e.raw_os_error() == Some(18) => {
            // EXDEV: another disk, such as a card.
            let to = copy_into(from, dir, progress)?;
            remove_all(from)?;
            Ok(to)
        }
        Err(e) => Err(e),
    }
}

/// Give `path` a new name in the same folder. A name that is taken is refused, never replaced.
pub fn rename(path: &Path, new_name: &str) -> io::Result<PathBuf> {
    let name = check_name(new_name)
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "name"))?; // text-check: not for people (error kind)
    let parent = path.parent().unwrap_or(Path::new("/"));
    let to = parent.join(&name);
    if to == path {
        return Ok(to);
    }
    if std::fs::symlink_metadata(&to).is_ok() {
        return Err(io::Error::from(io::ErrorKind::AlreadyExists));
    }
    std::fs::rename(path, &to)?;
    Ok(to)
}

/// A new folder in `dir`; a taken name is refused.
pub fn new_folder(dir: &Path, name: &str) -> io::Result<PathBuf> {
    let name = check_name(name)
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "name"))?; // text-check: not for people (error kind)
    let to = dir.join(name);
    std::fs::create_dir(&to)?;
    Ok(to)
}

/// Rows split into pages of `per`: how many pages, and the rows of page `n` (from 1, clamped).
pub fn page<T>(items: &[T], per: usize, n: u32) -> (u32, u32, &[T]) {
    let per = per.max(1);
    let pages = u32::try_from(items.len().div_ceil(per).max(1)).unwrap_or(u32::MAX);
    let n = n.clamp(1, pages);
    let first = usize::try_from(n - 1).unwrap_or(0).saturating_mul(per);
    let rows = items
        .get(first..(first + per).min(items.len()))
        .unwrap_or_default();
    (n, pages, rows)
}

/// `file://` address for a path, with everything outside the safe set written as `%XX`.
pub fn uri(path: &Path) -> String {
    use std::os::unix::ffi::OsStrExt;
    let mut out = String::from("file://");
    for b in path.as_os_str().as_bytes() {
        if b.is_ascii_alphanumeric() || b"/-_.~".contains(b) {
            out.push(char::from(*b));
        } else {
            out.push_str(&format!("%{b:02X}")); // text-check: not for people (percent code)
        }
    }
    out
}

/// The path of a local `file://` address, `%XX` undone. Anything else is not a local path.
pub fn path_of_uri(uri: &str) -> Option<PathBuf> {
    use std::os::unix::ffi::OsStringExt;
    let rest = uri.strip_prefix("file://")?;
    let rest = rest.strip_prefix("localhost").unwrap_or(rest);
    if !rest.starts_with('/') {
        return None;
    }
    let bytes = rest.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while let Some(&b) = bytes.get(i) {
        if b == b'%' {
            let hex = bytes.get(i + 1..i + 3)?;
            let s = std::str::from_utf8(hex).ok()?;
            out.push(u8::from_str_radix(s, 16).ok()?);
            i += 3;
        } else {
            out.push(b);
            i += 1;
        }
    }
    Some(PathBuf::from(std::ffi::OsString::from_vec(out)))
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]
    use super::*;

    fn temp(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("koreink-files-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn names_sort_as_people_expect() {
        let mut v = vec!["Part 10", "part 2", "Part 1", "apple", "Zebra"];
        v.sort_by(|a, b| natural(a, b));
        assert_eq!(v, ["apple", "Part 1", "part 2", "Part 10", "Zebra"]);
    }

    #[test]
    fn folders_come_first_in_every_order() {
        let d = temp("sort");
        std::fs::create_dir(d.join("z folder")).unwrap();
        std::fs::write(d.join("a.txt"), b"1").unwrap();
        std::fs::write(d.join("b.pdf"), b"12345").unwrap();
        std::fs::write(d.join(".hidden"), b"x").unwrap();
        for s in Sort::ALL {
            let l = list(&d, Listing { sort: s, ..Listing::default() }).unwrap();
            assert_eq!(l[0].name, "z folder");
            assert_eq!(l.len(), 3);
        }
        let by_size = list(&d, Listing { sort: Sort::Size, ..Listing::default() }).unwrap();
        assert_eq!(by_size[1].name, "b.pdf");
        let all = list(&d, Listing { hidden: true, ..Listing::default() }).unwrap();
        assert_eq!(all.len(), 4);
        let folders = list(&d, Listing { folders_only: true, ..Listing::default() }).unwrap();
        assert_eq!(folders.len(), 1);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn globs_match_like_a_shell() {
        assert!(glob("*.png", "Moon.PNG"));
        assert!(!glob("*.png", "moon.png.txt"));
        assert!(glob("photo-?.jp[ge]g", "photo-1.jpeg"));
        assert!(glob("[!a]*", "book"));
        assert!(!glob("[!a]*", "apple"));
        assert!(glob("*", ""));
        assert!(glob("[", "["));
    }

    #[test]
    fn filters_take_globs_and_media_types() {
        let e = |name: &str| {
            let (kind, mime) = by_name(name);
            Entry {
                path: PathBuf::from(name),
                name: name.to_owned(),
                kind,
                mime,
                size: 0,
                modified: None,
            }
        };
        let none = |_: &Path| None;
        let no = |_: &str, _: &str| false;
        let pictures = Filter {
            name: "Pictures".into(),
            patterns: vec![Pattern::Mime("image/*".into()), Pattern::Glob("*.xcf".into())],
        };
        assert!(pictures.accepts(&e("a.jpg"), &none, &no));
        assert!(pictures.accepts(&e("a.XCF"), &none, &no));
        assert!(!pictures.accepts(&e("a.pdf"), &none, &no));
        let mut folder = e("x");
        folder.kind = Kind::Folder;
        assert!(pictures.accepts(&folder, &none, &no));
        let zip = Filter { name: "Zip".into(), patterns: vec![Pattern::Mime("application/zip".into())] };
        let epub_is_zip = |have: &str, want: &str| have == "application/epub+zip" && want == "application/zip";
        assert!(zip.accepts(&e("b.epub"), &none, &epub_is_zip));
        let asked = |_: &Path| Some("text/x-rust".to_owned());
        let rust = Filter { name: "Rust".into(), patterns: vec![Pattern::Mime("text/x-rust".into())] };
        assert!(rust.accepts(&e("main.rs"), &asked, &no));
    }

    #[test]
    fn first_bytes_win_over_the_name() {
        assert_eq!(sniff(b"%PDF-1.7").map(|s| s.0), Some(Kind::Pdf));
        let mut epub = b"PK\x03\x04".to_vec();
        epub.extend_from_slice(&[0; 26]);
        epub.extend_from_slice(b"mimetypeapplication/epub+zip");
        assert_eq!(sniff(&epub).map(|s| s.0), Some(Kind::Book));
        assert_eq!(sniff(b"PK\x03\x04plain zip"), None);
        let d = temp("sniff");
        std::fs::write(d.join("odd-name.bin"), b"\x89PNG\r\n\x1a\nrest").unwrap();
        assert_eq!(kind_of(&d.join("odd-name.bin")), (Kind::Picture, Some("image/png")));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn names_are_checked_and_never_replace() {
        assert_eq!(check_name("  Notes "), Ok("Notes".into()));
        assert_eq!(check_name(" "), Err(BadName::Empty));
        assert_eq!(check_name("a/b"), Err(BadName::NotAllowed));
        assert_eq!(check_name(".."), Err(BadName::NotAllowed));
        assert_eq!(check_name(&"x".repeat(300)), Err(BadName::TooLong));
        let d = temp("names");
        std::fs::write(d.join("Notes.pdf"), b"").unwrap();
        assert_eq!(free_name(&d, "Notes.pdf"), d.join("Notes (2).pdf"));
        assert_eq!(free_name(&d, "New"), d.join("New"));
        std::fs::write(d.join("Other.pdf"), b"").unwrap();
        assert!(rename(&d.join("Other.pdf"), "Notes.pdf").is_err());
        assert!(d.join("Other.pdf").exists());
        let r = rename(&d.join("Other.pdf"), "Third.pdf").unwrap();
        assert_eq!(r, d.join("Third.pdf"));
        assert!(new_folder(&d, "Third.pdf").is_err());
        assert!(new_folder(&d, "Folder").unwrap().is_dir());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn copying_and_moving_whole_folders() {
        let d = temp("copy");
        let src = d.join("Trip");
        std::fs::create_dir_all(src.join("Day 1")).unwrap();
        std::fs::write(src.join("Day 1/map.png"), vec![7u8; 300_000]).unwrap();
        std::fs::write(src.join("notes.txt"), b"hello").unwrap();
        std::os::unix::fs::symlink("notes.txt", src.join("link")).unwrap();
        let dest = d.join("Backup");
        std::fs::create_dir(&dest).unwrap();
        let mut seen = 0;
        let to = copy_into(&src, &dest, &mut |done, total| {
            seen = done;
            assert!(done <= total);
            true
        })
        .unwrap();
        assert_eq!(to, dest.join("Trip"));
        assert_eq!(seen, 300_005);
        assert_eq!(std::fs::read(to.join("notes.txt")).unwrap(), b"hello");
        assert!(std::fs::symlink_metadata(to.join("link")).unwrap().file_type().is_symlink());
        // A second copy gets a free name; a stopped copy leaves nothing behind.
        assert!(copy_into(&src, &dest, &mut |_, _| false).is_err());
        assert!(!dest.join("Trip (2)").exists());
        // Into itself is refused.
        assert!(copy_into(&src, &src.join("Day 1"), &mut |_, _| true).is_err());
        let moved = move_into(&src, &dest, &mut |_, _| true).unwrap();
        assert_eq!(moved, dest.join("Trip (2)"));
        assert!(!src.exists());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn places_exist_once_in_order() {
        let d = temp("places");
        for f in ["Books", "Downloads"] {
            std::fs::create_dir(d.join(f)).unwrap();
        }
        let dirs = UserDirs {
            home: Some(d.clone()),
            books: Some(d.join("Books")),
            downloads: Some(d.join("Downloads")),
            documents: Some(d.clone()),
            pictures: Some(d.join("Pictures")),
            music: None,
        };
        let p = places(&dirs, &[("CARD".into(), PathBuf::from("/run/media/ari/CARD"))]);
        let which: Vec<Which> = p.iter().map(|p| p.which.clone()).collect();
        assert_eq!(
            which,
            [Which::Home, Which::Books, Which::Downloads, Which::Card("CARD".into()), Which::Device]
        );
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn pages_and_addresses() {
        let v: Vec<u32> = (1..=7).collect();
        assert_eq!(page(&v, 3, 1), (1, 3, &v[0..3]));
        assert_eq!(page(&v, 3, 9), (3, 3, &v[6..7]));
        assert_eq!(page::<u32>(&[], 3, 2), (1, 1, &[][..]));
        let p = Path::new("/home/ari/ספרים/a b%.pdf");
        let u = uri(p);
        assert!(u.starts_with("file:///home/ari/%D7"));
        assert!(u.ends_with("a%20b%25.pdf"));
        assert_eq!(path_of_uri(&u).unwrap(), p);
        assert_eq!(path_of_uri("https://example.com/a"), None);
        assert_eq!(path_of_uri("file:///a%2"), None);
    }
}
