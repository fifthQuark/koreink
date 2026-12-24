// SPDX-License-Identifier: MIT OR Apache-2.0
//! Dictionaries (docs/17, "Dictionaries"): the StarDict files in `~/.local/share/stardict/dic`,
//! and the settings the built-in reader reads from `~/.config/koreink/dictionaries.toml`. The
//! shell keeps the list and the file; looking words up is the reader's, through `sdcv`.

use std::path::{Path, PathBuf};

/// The settings in `dictionaries.toml`.
#[derive(Debug, Clone, PartialEq)]
pub struct Config {
    /// Dictionary names in lookup order.
    pub order: Vec<String>,
    /// Dictionaries turned off.
    pub off: Vec<String>,
    /// The first dictionary for books in a language, by language code.
    pub first: Vec<(String, String)>,
    /// Similar words when the word itself is not found.
    pub similar: bool,
    /// Keep a list of words looked up.
    pub history: bool,
}

impl Default for Config {
    fn default() -> Config {
        Config {
            order: Vec::new(),
            off: Vec::new(),
            first: Vec::new(),
            similar: true,
            history: true,
        }
    }
}

/// `~/.config/koreink/dictionaries.toml`, beside `shell.toml`.
pub fn config_file() -> Option<PathBuf> {
    crate::settings::path().and_then(|p| p.parent().map(|d| d.join("dictionaries.toml")))
}

/// The StarDict folder: `STARDICT_DATA_DIR/dic`, as `sdcv` reads it, or
/// `~/.local/share/stardict/dic`.
pub fn data_dir() -> PathBuf {
    if let Some(d) = std::env::var_os("STARDICT_DATA_DIR").filter(|d| !d.is_empty()) {
        return PathBuf::from(d).join("dic");
    }
    gtk4::glib::user_data_dir().join("stardict/dic")
}

/// The list of words looked up, kept by the reader.
pub fn lookups_file() -> PathBuf {
    gtk4::glib::user_data_dir().join("koreink-reader/lookups.txt")
}

fn quote(s: &str) -> String {
    let mut out = String::from("\"");
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\t' => out.push_str("\\t"),
            c if c.is_control() => {}
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn unquote(v: &str) -> Option<String> {
    let inner = v.trim().strip_prefix('"')?.strip_suffix('"')?;
    let mut out = String::new();
    let mut chars = inner.chars();
    while let Some(c) = chars.next() {
        if c == '\\' {
            match chars.next()? {
                'n' => out.push('\n'),
                't' => out.push('\t'),
                other => out.push(other),
            }
        } else {
            out.push(c);
        }
    }
    Some(out)
}

fn strings(v: &str) -> Vec<String> {
    let Some(inner) = v.trim().strip_prefix('[').and_then(|v| v.strip_suffix(']')) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    let mut rest = inner;
    while let Some(start) = rest.find('"') {
        let after = &rest[start + 1..];
        let mut end = None;
        let mut escaped = false;
        for (i, c) in after.char_indices() {
            if escaped {
                escaped = false;
            } else if c == '\\' {
                escaped = true;
            } else if c == '"' {
                end = Some(i);
                break;
            }
        }
        let Some(end) = end else { break };
        if let Some(s) = unquote(&format!("\"{}\"", &after[..end])) {
            out.push(s);
        }
        rest = &after[end + 1..];
    }
    out
}

impl Config {
    /// Read the file. A missing or odd file gives the defaults.
    pub fn load(file: Option<&Path>) -> Config {
        let mut c = Config::default();
        let Some(text) = file.and_then(|f| std::fs::read_to_string(f).ok()) else {
            return c;
        };
        let mut table = String::new();
        for line in text.lines() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            if let Some(t) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
                t.trim().clone_into(&mut table);
                continue;
            }
            let Some((key, value)) = line.split_once('=') else {
                continue;
            };
            let (key, value) = (key.trim(), value.trim());
            match (table.as_str(), key) {
                ("", "order") => c.order = strings(value),
                ("", "off") => c.off = strings(value),
                ("", "similar") => c.similar = value != "false",
                ("", "history") => c.history = value != "false",
                ("first", lang) => {
                    if let Some(n) = unquote(value) {
                        c.first.push((lang.to_owned(), n));
                    }
                }
                _ => {}
            }
        }
        c
    }

    /// The file's text.
    pub fn to_toml(&self) -> String {
        let list = |v: &[String]| {
            let items: Vec<String> = v.iter().map(|s| quote(s)).collect();
            format!("[{}]", items.join(", "))
        };
        let mut out = String::from(
            "# Kore Ink's dictionaries (docs/17). Settings > Dictionaries writes this file; the\n# built-in reader reads it.\n", // text-check: not for people (a file comment)
        );
        out.push_str(&format!("order = {}\n", list(&self.order))); // text-check: not for people (a key)
        out.push_str(&format!("off = {}\n", list(&self.off))); // text-check: not for people (a key)
        out.push_str(&format!("similar = {}\n", self.similar)); // text-check: not for people (a key)
        out.push_str(&format!("history = {}\n", self.history)); // text-check: not for people (a key)
        if !self.first.is_empty() {
            out.push_str("\n[first]\n"); // text-check: not for people (a table)
            for (lang, name) in &self.first {
                let lang: String = lang
                    .chars()
                    .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
                    .collect();
                if !lang.is_empty() {
                    out.push_str(&format!("{lang} = {}\n", quote(name)));
                }
            }
        }
        out
    }

    /// Write the file.
    pub fn save(&self, file: &Path) -> std::io::Result<()> {
        if let Some(dir) = file.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let tmp = file.with_extension("toml.new");
        std::fs::write(&tmp, self.to_toml())?;
        std::fs::rename(tmp, file)
    }

    /// The first dictionary for books in `lang`.
    pub fn first_for(&self, lang: &str) -> Option<&str> {
        self.first
            .iter()
            .find(|(l, _)| l == lang)
            .map(|(_, n)| n.as_str())
    }

    /// Set or clear the first dictionary for `lang`.
    pub fn set_first(&mut self, lang: &str, name: Option<&str>) {
        self.first.retain(|(l, _)| l != lang);
        if let Some(n) = name {
            self.first.push((lang.to_owned(), n.to_owned()));
        }
    }

    /// The installed dictionaries in lookup order: those in `order` first, then the rest by
    /// name.
    pub fn ordered(&self, installed: &[Dict]) -> Vec<Dict> {
        let mut out: Vec<Dict> = self
            .order
            .iter()
            .filter_map(|n| installed.iter().find(|d| &d.name == n).cloned())
            .collect();
        for d in installed {
            if !out.iter().any(|o| o.name == d.name) {
                out.push(d.clone());
            }
        }
        out
    }

    /// Move a dictionary up one place in the order of `installed`.
    pub fn move_up(&mut self, installed: &[Dict], name: &str) {
        let mut names: Vec<String> = self
            .ordered(installed)
            .into_iter()
            .map(|d| d.name)
            .collect();
        if let Some(i) = names.iter().position(|n| n == name)
            && i > 0
        {
            names.swap(i, i - 1);
        }
        self.order = names;
    }

    /// Turn a dictionary on or off.
    pub fn set_on(&mut self, name: &str, on: bool) {
        self.off.retain(|n| n != name);
        if !on {
            self.off.push(name.to_owned());
        }
    }
}

/// An installed dictionary.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Dict {
    /// `bookname` in its `.ifo` file.
    pub name: String,
    /// How many words it has.
    pub words: usize,
}

fn read_ifo(p: &Path) -> Option<Dict> {
    let text = std::fs::read_to_string(p).ok()?;
    if !text.starts_with("StarDict's dict ifo file") {
        return None;
    }
    let field = |k: &str| {
        text.lines()
            .find_map(|l| l.strip_prefix(k).and_then(|v| v.strip_prefix('=')))
            .map(str::trim)
    };
    let name = field("bookname").filter(|n| !n.is_empty())?;
    Some(Dict {
        name: name.to_owned(),
        words: field("wordcount").and_then(|w| w.parse().ok()).unwrap_or(0),
    })
}

/// The dictionaries in `dir`: `.ifo` files there or one or two folders down.
pub fn installed(dir: &Path) -> Vec<Dict> {
    let mut out = Vec::new();
    let mut stack = vec![(dir.to_owned(), 0)];
    while let Some((d, depth)) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&d) else {
            continue;
        };
        for e in entries.flatten() {
            let p = e.path();
            if p.is_dir() && depth < 2 {
                stack.push((p, depth + 1));
            } else if p.extension().is_some_and(|x| x == "ifo")
                && let Some(d) = read_ifo(&p)
            {
                out.push(d);
            }
        }
    }
    out.sort_by(|a, b| a.name.cmp(&b.name));
    out.dedup_by(|a, b| a.name == b.name);
    out
}

/// The dictionary a folder holds, if it holds one: its `.ifo` file and name.
pub fn in_folder(dir: &Path) -> Option<(PathBuf, Dict)> {
    let entries = std::fs::read_dir(dir).ok()?;
    entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "ifo"))
        .find_map(|p| read_ifo(&p).map(|d| (p, d)))
}

/// Why a dictionary could not be added.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CannotAdd {
    /// The folder has no StarDict dictionary.
    NotADictionary,
    /// One with the same name is already installed.
    AlreadyThere,
    /// The files could not be copied.
    Copy,
}

/// Copy the StarDict dictionary in `dir` into `to`, in a folder named after its `.ifo` file.
/// Only the dictionary's own files are copied: `.ifo`, `.idx`, `.idx.gz`, `.dict`, `.dict.dz`,
/// `.syn` and `.syn.dz` with the same name.
pub fn add_from(dir: &Path, to: &Path) -> Result<Dict, CannotAdd> {
    let (ifo, dict) = in_folder(dir).ok_or(CannotAdd::NotADictionary)?;
    if installed(to).iter().any(|d| d.name == dict.name) {
        return Err(CannotAdd::AlreadyThere);
    }
    let stem = ifo
        .file_stem()
        .and_then(|s| s.to_str())
        .ok_or(CannotAdd::NotADictionary)?
        .to_owned();
    let folder = to.join(&stem);
    if folder.exists() {
        return Err(CannotAdd::AlreadyThere);
    }
    std::fs::create_dir_all(&folder).map_err(|_| CannotAdd::Copy)?;
    let mut copied = false;
    for ext in ["ifo", "idx", "idx.gz", "dict", "dict.dz", "syn", "syn.dz"] {
        let name = format!("{stem}.{ext}");
        let from = dir.join(&name);
        // Plain files only, not links that could point anywhere.
        if from.symlink_metadata().is_ok_and(|m| m.is_file()) {
            if std::fs::copy(&from, folder.join(&name)).is_err() {
                let _ = std::fs::remove_dir_all(&folder);
                return Err(CannotAdd::Copy);
            }
            copied |= ext.starts_with("dict");
        }
    }
    if !copied {
        let _ = std::fs::remove_dir_all(&folder);
        return Err(CannotAdd::NotADictionary);
    }
    Ok(dict)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("koreink-dict-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let _ = std::fs::create_dir_all(&d);
        d
    }

    fn write_dict(dir: &Path, stem: &str, name: &str) {
        let _ = std::fs::create_dir_all(dir);
        let _ = std::fs::write(
            dir.join(format!("{stem}.ifo")),
            format!("StarDict's dict ifo file\nversion=2.4.2\nbookname={name}\nwordcount=3\n"),
        );
        let _ = std::fs::write(dir.join(format!("{stem}.idx")), b"x");
        let _ = std::fs::write(dir.join(format!("{stem}.dict")), b"y");
    }

    #[test]
    fn settings_are_written_and_read_back() {
        let d = temp("conf");
        let f = d.join("dictionaries.toml");
        let mut c = Config {
            order: vec!["Sea Words".into(), "Harbor \"Terms\"".into()],
            ..Config::default()
        };
        c.set_on("Word Origins", false);
        c.similar = false;
        c.set_first("he", Some("Hebrew Words"));
        c.set_first("en", Some("Sea Words"));
        c.set_first("en", Some("Harbor \"Terms\""));
        c.save(&f).unwrap_or_else(|e| panic!("{e}"));
        let back = Config::load(Some(&f));
        assert_eq!(back, c);
        assert_eq!(back.first_for("en"), Some("Harbor \"Terms\""));
        c.set_first("en", None);
        assert_eq!(c.first_for("en"), None);
        c.set_on("Word Origins", true);
        assert!(c.off.is_empty());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn dictionaries_are_ordered_and_moved() {
        let all = vec![
            Dict {
                name: "A".into(),
                words: 1,
            },
            Dict {
                name: "B".into(),
                words: 2,
            },
            Dict {
                name: "C".into(),
                words: 3,
            },
        ];
        let mut c = Config {
            order: vec!["C".into(), "Gone".into()],
            ..Config::default()
        };
        let names =
            |c: &Config| -> Vec<String> { c.ordered(&all).into_iter().map(|d| d.name).collect() };
        assert_eq!(names(&c), ["C", "A", "B"]);
        c.move_up(&all, "B");
        assert_eq!(names(&c), ["C", "B", "A"]);
        c.move_up(&all, "C");
        assert_eq!(names(&c), ["C", "B", "A"], "the first stays first");
    }

    #[test]
    fn a_dictionary_is_added_from_a_folder() {
        let d = temp("add");
        let from = d.join("Downloads/sea");
        write_dict(&from, "sea-words", "Sea Words");
        let _ = std::fs::write(from.join("notes.txt"), b"not copied");
        let to = d.join("dic");
        assert_eq!(installed(&to), Vec::new());
        let added = add_from(&from, &to).unwrap_or_else(|e| panic!("{e:?}"));
        assert_eq!(added.name, "Sea Words");
        assert!(to.join("sea-words/sea-words.dict").exists());
        assert!(!to.join("sea-words/notes.txt").exists());
        assert_eq!(installed(&to).len(), 1);
        assert_eq!(add_from(&from, &to), Err(CannotAdd::AlreadyThere));
        assert_eq!(
            add_from(&d.join("Downloads"), &to),
            Err(CannotAdd::NotADictionary)
        );
        let _ = std::fs::remove_dir_all(&d);
    }
}
