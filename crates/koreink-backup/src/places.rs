// SPDX-License-Identifier: MIT OR Apache-2.0
//! Where a person's things are, and under which name each kind is kept in a backup.
//!
//! | In the backup | On the device | Part |
//! |---|---|---|
//! | `books/N/…` | book folder N (0 is the main one, `~/Books`) | books, or notes for `.sdr` folders |
//! | `notes/…` | `~/.local/share/koreink-reader/notes/…`, the built-in reader's notes, by book path | notes |
//! | `reader/…` | the rest of `~/.local/share/koreink-reader`, but its `backup` folder | notes |
//! | `library/library.db`, `library/reading.db` | `~/.local/share/koreink/` | library |
//! | `settings/…` | `~/.config/koreink/…` | settings |
//! | `look/themes/…`, `look/sleep-picture` | `~/.local/share/koreink/` | settings |
//! | `sources/plugins/…` | `~/.local/share/koreink/plugins/…`, plugins the person installed | sources |
//! | `sources/catalogs.json` | the catalogs' list, without passwords | sources |
//! | `dictionaries/…` | `~/.local/share/stardict/dic/…` | dictionaries |

use std::path::{Component, Path, PathBuf};

/// The OPDS plugin's id. Its catalogs come along without their passwords.
pub const OPDS: &str = "org.koreink.opds"; // text-check: not for people (an id)
/// The sync account's file in the settings folder; it comes along without its key.
pub const SYNC_FILE: &str = "reader-sync.conf"; // text-check: not for people (a file name)
/// The shell's settings file, whose book folders are changed to the new home folder.
pub const SHELL_FILE: &str = "shell.toml"; // text-check: not for people (a file name)

/// The kinds of things in a backup, as the pages list them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Part {
    /// Book files.
    Books,
    /// Highlights, notes, bookmarks and places, from both readers.
    Notes,
    /// Each book's details, collections, status and reading times.
    Library,
    /// Settings, themes and the sleep picture.
    Settings,
    /// Catalogs and plugins.
    Sources,
    /// Dictionaries.
    Dictionaries,
}

impl Part {
    /// Every part, in the order shown.
    pub const ALL: [Part; 6] = [
        Part::Books,
        Part::Notes,
        Part::Library,
        Part::Settings,
        Part::Sources,
        Part::Dictionaries,
    ];

    pub(crate) fn index(self) -> usize {
        Part::ALL.iter().position(|p| *p == self).unwrap_or(0)
    }

    pub(crate) fn key(self) -> &'static str {
        match self {
            Part::Books => "books",
            Part::Notes => "notes",
            Part::Library => "library",
            Part::Settings => "settings",
            Part::Sources => "sources",
            Part::Dictionaries => "dictionaries",
        }
    }

    /// The part a name in a backup belongs to, or `None` for a name Kore Ink does not use.
    pub fn of(name: &str) -> Option<Part> {
        let (top, rest) = name.split_once('/')?;
        if rest.is_empty() {
            return None;
        }
        Some(match top {
            "books" => {
                // books/N/… : notes when inside a `.sdr` folder.
                let (n, inside) = rest.split_once('/')?;
                if n.parse::<usize>().is_err() || inside.is_empty() {
                    return None;
                }
                if inside.split('/').any(is_sdr) {
                    Part::Notes
                } else {
                    Part::Books
                }
            }
            "notes" | "reader" => Part::Notes,
            "library" if rest == "library.db" || rest == "reading.db" => Part::Library,
            "settings" => Part::Settings,
            "look" if rest == "sleep-picture" || rest.starts_with("themes/") => Part::Settings,
            "sources" if rest == "catalogs.json" || rest.starts_with("plugins/") => Part::Sources,
            "dictionaries" => Part::Dictionaries,
            _ => return None,
        })
    }
}

/// A folder name of KOReader's notes beside a book.
pub(crate) fn is_sdr(name: &str) -> bool {
    name.len() > 4 && name.ends_with(".sdr")
}

/// Where one person's things are.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Places {
    /// The home folder.
    pub home: PathBuf,
    /// `$XDG_CONFIG_HOME/koreink`.
    pub config: PathBuf,
    /// `$XDG_DATA_HOME`.
    pub data_home: PathBuf,
    /// Book folders; the first is the main one, where downloads go.
    pub books: Vec<PathBuf>,
}

impl Places {
    /// The signed-in person's places, from the environment and `shell.toml`, as the shell finds
    /// them (`KOREINK_BOOKS`, else `~/Books`, then the added book folders).
    pub fn from_env() -> Option<Places> {
        let home = std::env::var_os("HOME")
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())?;
        let dir = |var: &str, fallback: &str| {
            std::env::var_os(var)
                .map(PathBuf::from)
                .filter(|p| p.is_absolute())
                .unwrap_or_else(|| home.join(fallback))
        };
        let config = dir("XDG_CONFIG_HOME", ".config").join("koreink");
        let data_home = dir("XDG_DATA_HOME", ".local/share");
        let main = std::env::var_os("KOREINK_BOOKS")
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
            .unwrap_or_else(|| home.join("Books"));
        let mut books = vec![main];
        for f in added_book_folders(&config.join(SHELL_FILE)) {
            if !books.contains(&f) {
                books.push(f);
            }
        }
        Some(Places {
            home,
            config,
            data_home,
            books,
        })
    }

    /// `~/.local/share/koreink`.
    pub fn koreink_data(&self) -> PathBuf {
        self.data_home.join("koreink")
    }

    /// `~/.local/share/koreink-reader`.
    pub fn reader_data(&self) -> PathBuf {
        self.data_home.join("koreink-reader")
    }

    /// Where dictionaries are, `~/.local/share/stardict/dic`.
    pub fn dictionaries(&self) -> PathBuf {
        self.data_home.join("stardict/dic")
    }

    /// Kore Ink's own folder for backups at work: unpacking, and files moved aside.
    pub fn work(&self) -> PathBuf {
        self.koreink_data().join("backup")
    }

    /// The main book folder.
    pub fn main_books(&self) -> &Path {
        self.books
            .first()
            .map_or(self.home.as_path(), PathBuf::as_path)
    }
}

/// The added book folders in `shell.toml`.
fn added_book_folders(path: &Path) -> Vec<PathBuf> {
    let Some(text) = read_small(path, 1024 * 1024) else {
        return Vec::new();
    };
    let Ok(doc) = text.parse::<toml_edit::DocumentMut>() else {
        return Vec::new();
    };
    doc.get("book_folders")
        .and_then(toml_edit::Item::as_array)
        .map(|a| {
            a.iter()
                .filter_map(|v| v.as_str())
                .map(PathBuf::from)
                .filter(|p| p.is_absolute())
                .collect()
        })
        .unwrap_or_default()
}

/// A text file of at most `max` bytes.
pub(crate) fn read_small(path: &Path, max: u64) -> Option<String> {
    use std::io::Read;
    let f = std::fs::File::open(path).ok()?;
    if f.metadata().ok()?.len() > max {
        return None;
    }
    let mut s = String::new();
    f.take(max).read_to_string(&mut s).ok()?;
    Some(s)
}

/// `name` is a safe relative path inside a backup: plain parts only, no `..`, no root, no empty
/// part, nothing hidden at the top.
pub(crate) fn safe_name(name: &str) -> bool {
    if name.is_empty() || name.len() > 4096 || name.contains('\0') || name.contains('\\') {
        return false;
    }
    let p = Path::new(name);
    p.components().all(|c| matches!(c, Component::Normal(_)))
        && name
            .split('/')
            .all(|s| !s.is_empty() && s != "." && s != ".." && s.len() <= 255)
}

/// `path` with its start `from` changed to `to`, if it starts there.
pub(crate) fn moved(path: &Path, from: &Path, to: &Path) -> Option<PathBuf> {
    let rest = path.strip_prefix(from).ok()?;
    Some(if rest.as_os_str().is_empty() {
        to.to_path_buf()
    } else {
        to.join(rest)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parts_of_names() {
        assert_eq!(Part::of("books/0/Dune.epub"), Some(Part::Books));
        assert_eq!(
            Part::of("books/1/a/Dune.sdr/metadata.epub.lua"),
            Some(Part::Notes)
        );
        assert_eq!(
            Part::of("notes/home/a/Books/Dune.sdr/x.lua"),
            Some(Part::Notes)
        );
        assert_eq!(Part::of("library/library.db"), Some(Part::Library));
        assert_eq!(Part::of("library/other.db"), None);
        assert_eq!(Part::of("settings/shell.toml"), Some(Part::Settings));
        assert_eq!(Part::of("look/themes/sea.toml"), Some(Part::Settings));
        assert_eq!(Part::of("sources/catalogs.json"), Some(Part::Sources));
        assert_eq!(
            Part::of("sources/plugins/p/plugin.toml"),
            Some(Part::Sources)
        );
        assert_eq!(Part::of("sources/other.json"), None);
        assert_eq!(Part::of("books/x/a.epub"), None);
        assert_eq!(Part::of("books/0/"), None);
        assert_eq!(Part::of("etc/passwd"), None);
        assert_eq!(Part::of("settings"), None);
    }

    #[test]
    fn safe_names_only() {
        assert!(safe_name("books/0/a b/c.epub"));
        assert!(safe_name("books/0/.hidden"));
        for bad in [
            "",
            "/etc/passwd",
            "books/../x",
            "books/./x",
            "books//x",
            "books/0/a\\b",
            "a\0b",
        ] {
            assert!(!safe_name(bad), "{bad}");
        }
    }

    #[test]
    fn moving_paths() {
        assert_eq!(
            moved(
                Path::new("/home/a/Books/x"),
                Path::new("/home/a"),
                Path::new("/home/b")
            ),
            Some(PathBuf::from("/home/b/Books/x"))
        );
        assert_eq!(
            moved(
                Path::new("/home/a"),
                Path::new("/home/a"),
                Path::new("/home/b")
            ),
            Some(PathBuf::from("/home/b"))
        );
        assert_eq!(
            moved(
                Path::new("/home/ab/x"),
                Path::new("/home/a"),
                Path::new("/home/b")
            ),
            None
        );
    }
}
