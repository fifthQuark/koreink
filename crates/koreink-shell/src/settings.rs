// SPDX-License-Identifier: MIT OR Apache-2.0
//! The shell's own settings: `$XDG_CONFIG_HOME/koreink/shell.toml`, else
//! `~/.config/koreink/shell.toml`. Hand edits and keys the shell does not know are kept when it
//! saves. A missing or bad file gives the defaults and never stops the shell (docs/01).

use std::path::{Path, PathBuf};

/// Largest settings file read.
const MAX_FILE: u64 = 64 * 1024;

/// Where the file is.
pub fn path() -> Option<PathBuf> {
    let base = std::env::var_os("XDG_CONFIG_HOME")
        .filter(|d| !d.is_empty())
        .map(PathBuf::from)
        .or_else(|| {
            std::env::var_os("HOME")
                .filter(|h| !h.is_empty())
                .map(|h| Path::new(&h).join(".config"))
        })?;
    Some(base.join("koreink").join("shell.toml"))
}

/// What the shell remembers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Settings {
    /// Dark mode (docs/11).
    pub dark: bool,
}

/// Read the settings at `path`. Anything missing or wrong keeps its default.
pub fn load(path: &Path) -> Settings {
    let Some(doc) = read(path) else {
        return Settings::default();
    };
    Settings {
        dark: doc
            .get("dark")
            .and_then(toml_edit::Item::as_bool)
            .unwrap_or(false),
    }
}

fn read(path: &Path) -> Option<toml_edit::DocumentMut> {
    let meta = std::fs::metadata(path).ok()?;
    if !meta.is_file() || meta.len() > MAX_FILE {
        return None;
    }
    std::fs::read_to_string(path).ok()?.parse().ok()
}

/// Save `s` at `path`, keeping the rest of the file. Writes a new file and renames it, so a
/// power cut never leaves half a file.
pub fn save(path: &Path, s: Settings) -> std::io::Result<()> {
    change(path, |doc| doc["dark"] = toml_edit::value(s.dark))
}

/// The interface language chosen in Settings, as a BCP 47 tag (docs/15), or `None` to follow
/// the system.
pub fn language(path: &Path) -> Option<String> {
    read(path)?
        .get("language")
        .and_then(toml_edit::Item::as_str)
        .map(str::trim)
        .filter(|l| {
            !l.is_empty()
                && l.len() < 36
                && l.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
        })
        .map(str::to_owned)
}

/// Book folders added in Settings, besides `~/Books` (docs/10). Only absolute paths are kept.
pub fn book_folders(path: &Path) -> Vec<PathBuf> {
    let Some(doc) = read(path) else {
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

/// When the person last made a backup (D110), in seconds since 1970.
pub fn backup_made(path: &Path) -> Option<i64> {
    read(path)?
        .get("backup_made")
        .and_then(toml_edit::Item::as_integer)
        .filter(|t| *t > 0)
}

/// Remember that a backup was just made.
pub fn save_backup_made(path: &Path, when: i64) -> std::io::Result<()> {
    change(path, |doc| doc["backup_made"] = toml_edit::value(when))
}

/// Save the interface language, or follow the system again with `None`.
pub fn save_language(path: &Path, language: Option<&str>) -> std::io::Result<()> {
    change(path, |doc| match language {
        Some(l) => doc["language"] = toml_edit::value(l),
        None => {
            doc.remove("language");
        }
    })
}

/// Save the added book folders.
pub fn save_book_folders(path: &Path, folders: &[PathBuf]) -> std::io::Result<()> {
    change(path, |doc| {
        let mut a = toml_edit::Array::new();
        for f in folders {
            if let Some(s) = f.to_str() {
                a.push(s);
            }
        }
        doc["book_folders"] = toml_edit::value(a);
    })
}

/// A true or false setting, false when missing.
pub fn flag(path: &Path, key: &str) -> bool {
    read(path)
        .and_then(|d| d.get(key).and_then(toml_edit::Item::as_bool))
        .unwrap_or(false)
}

/// A true or false setting, or `default` when it is missing.
pub fn flag_or(path: &Path, key: &str, default: bool) -> bool {
    read(path)
        .and_then(|d| d.get(key).and_then(toml_edit::Item::as_bool))
        .unwrap_or(default)
}

/// Save a true or false setting.
pub fn save_flag(path: &Path, key: &str, value: bool) -> std::io::Result<()> {
    change(path, |doc| doc[key] = toml_edit::value(value))
}

/// A short text setting, such as where first start was.
pub fn text_value(path: &Path, key: &str) -> Option<String> {
    read(path)?
        .get(key)
        .and_then(toml_edit::Item::as_str)
        .filter(|s| s.len() < 100)
        .map(str::to_owned)
}

/// Save a short text setting.
pub fn save_text_value(path: &Path, key: &str, value: &str) -> std::io::Result<()> {
    change(path, |doc| doc[key] = toml_edit::value(value))
}

/// Change the file at `path` with `f`, keeping the rest, through a new file and a rename.
fn change(path: &Path, f: impl FnOnce(&mut toml_edit::DocumentMut)) -> std::io::Result<()> {
    let mut doc = read(path).unwrap_or_default();
    f(&mut doc);
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let tmp = path.with_extension("toml.new");
    std::fs::write(&tmp, doc.to_string())?;
    std::fs::rename(&tmp, path)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;

    fn temp(name: &str) -> PathBuf {
        let d =
            std::env::temp_dir().join(format!("koreink-settings-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        d.join("koreink").join("shell.toml")
    }

    #[test]
    fn missing_file_gives_defaults_and_save_creates_it() {
        let p = temp("new");
        assert_eq!(load(&p), Settings::default());
        save(&p, Settings { dark: true }).unwrap();
        assert_eq!(load(&p), Settings { dark: true });
    }

    #[test]
    fn save_keeps_other_keys_and_comments() {
        let p = temp("keep");
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(&p, "# mine\nlater = 3\ndark = false\n").unwrap();
        save(&p, Settings { dark: true }).unwrap();
        let text = std::fs::read_to_string(&p).unwrap();
        assert!(text.contains("# mine"));
        assert!(text.contains("later = 3"));
        assert_eq!(load(&p), Settings { dark: true });
    }

    #[test]
    fn bad_files_give_defaults() {
        let p = temp("bad");
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(&p, "dark = \"yes\"\n").unwrap();
        assert_eq!(load(&p), Settings::default());
        std::fs::write(&p, "dark = [").unwrap();
        assert_eq!(load(&p), Settings::default());
        std::fs::write(&p, vec![b'#'; 70_000]).unwrap();
        assert_eq!(load(&p), Settings::default());
    }

    #[test]
    fn language_and_book_folders_keep_the_rest() {
        let p = temp("lang");
        assert_eq!(language(&p), None);
        assert_eq!(book_folders(&p), Vec::<PathBuf>::new());
        save(&p, Settings { dark: true }).unwrap();
        save_language(&p, Some("ja")).unwrap();
        save_book_folders(&p, &[PathBuf::from("/media/card/Books")]).unwrap();
        assert_eq!(language(&p).as_deref(), Some("ja"));
        assert_eq!(book_folders(&p), vec![PathBuf::from("/media/card/Books")]);
        assert_eq!(load(&p), Settings { dark: true });
        save_language(&p, None).unwrap();
        assert_eq!(language(&p), None);
        std::fs::write(
            &p,
            "language = \"ja; rm\"\nbook_folders = [\"relative\", 3]\n",
        )
        .unwrap();
        assert_eq!(language(&p), None);
        assert_eq!(book_folders(&p), Vec::<PathBuf>::new());
    }
}
