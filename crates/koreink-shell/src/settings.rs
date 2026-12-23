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
    let mut doc = read(path).unwrap_or_default();
    doc["dark"] = toml_edit::value(s.dark);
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
}
