// SPDX-License-Identifier: MIT OR Apache-2.0
//! `plugin.toml`, the description every plugin ships (docs/13, "Manifest").
//!
//! A manifest comes from anyone who wrote a plugin, so reading one never panics, and a plugin with
//! a broken manifest is simply not offered. Keys Kore Ink does not know are ignored, so later
//! versions can add some.

use std::collections::BTreeMap;

/// Largest manifest read.
pub const MAX_FILE: usize = 64 * 1024;

/// Longest id, name or label kept.
const MAX_TEXT: usize = 200;

/// The protocol version this crate speaks.
pub const PROTOCOL: u32 = 1;

/// What a plugin can do. The shell calls only what the manifest lists.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Ability {
    /// `list` and `cover`: items in folders.
    List,
    /// `search`.
    Search,
    /// `content`: what opens for an item.
    Content,
    /// `refresh`: changes since last time.
    Refresh,
    /// `event`: state changes such as read and unread.
    State,
    /// `action`: commands on items.
    Actions,
    /// Working with the open book in the built-in reader.
    Reader,
}

impl Ability {
    /// The name in `plugin.toml`.
    pub fn name(self) -> &'static str {
        match self {
            Ability::List => "list",
            Ability::Search => "search",
            Ability::Content => "content",
            Ability::Refresh => "refresh",
            Ability::State => "state",
            Ability::Actions => "actions",
            Ability::Reader => "reader",
        }
    }

    /// The ability called `name`, if Kore Ink knows it.
    pub fn parse(name: &str) -> Option<Ability> {
        [
            Ability::List,
            Ability::Search,
            Ability::Content,
            Ability::Refresh,
            Ability::State,
            Ability::Actions,
            Ability::Reader,
        ]
        .into_iter()
        .find(|a| a.name() == name)
    }
}

/// How much of a source goes into the index for searching every source (docs/12).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Index {
    /// Everything the source lists.
    #[default]
    Full,
    /// Only recent items.
    Recent,
    /// Nothing.
    None,
}

/// A whole home page the plugin offers, chosen in Settings.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HomePage {
    /// Its id, sent back in `home_page` requests.
    pub id: String,
    /// Its name, with translations.
    pub name: Text,
}

/// What the open book may tell the plugin (docs/13, "`sees`").
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Sees {
    /// Title, author, language, identifier, fingerprint; book opened and closed.
    Book,
    /// The selected text and where it is.
    Selection,
    /// A dictionary lookup.
    Lookup,
    /// Highlights, notes and bookmarks.
    Notes,
    /// Place and percent; page turns.
    Position,
    /// The text of the page or chapter.
    Text,
}

/// What a plugin may ask the open book for (docs/13, "`changes`").
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Changes {
    /// Underline or shade words without saving notes.
    Marks,
    /// Add a highlight or note.
    AddNote,
    /// Change a highlight or note.
    EditNote,
    /// Go to a position.
    Goto,
    /// Answer dictionary lookups.
    Dictionary,
    /// One short text in the status line.
    Status,
}

/// Where a reader button shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Place {
    /// Text is selected.
    Selection,
    /// A word is open in the dictionary.
    Lookup,
    /// The book's More page.
    Menu,
    /// Can be chosen as a gesture while a book is open.
    Gesture,
}

/// A button in the built-in reader.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Button {
    /// Its id, sent back when pressed.
    pub id: String,
    /// Its label, with translations.
    pub label: Text,
    /// A Phosphor icon name, if any.
    pub icon: Option<String>,
    /// Where it shows. Never empty.
    pub places: Vec<Place>,
}

/// The `[reader]` table.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Reader {
    /// What the plugin is told. Shown to the person and enforced.
    pub sees: Vec<Sees>,
    /// What the plugin may do. Shown to the person and enforced.
    pub changes: Vec<Changes>,
    /// Its buttons.
    pub buttons: Vec<Button>,
}

/// A text with translations: `name = "Feeds"` and `name.he = "..."`.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Text {
    /// The text in English, the fallback.
    pub english: String,
    /// Translations by language tag.
    pub translated: BTreeMap<String, String>,
}

impl Text {
    /// The text for the first language in `langs` that has one, else English. A tag matches
    /// itself or its main language: `pt-BR` finds `pt`.
    pub fn get(&self, langs: &[&str]) -> &str {
        for lang in langs {
            if let Some(t) = self.translated.get(*lang) {
                return t;
            }
            if let Some((main, _)) = lang.split_once('-')
                && let Some(t) = self.translated.get(main)
            {
                return t;
            }
        }
        &self.english
    }
}

/// A plugin's description.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Manifest {
    /// Reverse-domain id, such as `org.example.feeds`.
    pub id: String,
    /// Name shown to people.
    pub name: Text,
    /// One line saying what it does, if given.
    pub description: Option<Text>,
    /// The plugin's own version, such as `1.2`, if given; shown when it is updated (D93).
    pub version: Option<String>,
    /// Protocol version. Only 1 exists.
    pub protocol: u32,
    /// The program to run: a name on `PATH`, or a path relative to the manifest's folder.
    pub exec: String,
    /// What it can do, without repeats.
    pub abilities: Vec<Ability>,
    /// File types it accepts, as media types.
    pub opens: Vec<String>,
    /// Hosts it says it talks to. Shown, not enforced in protocol 1 (docs/12).
    pub network: Vec<String>,
    /// Shortest useful time between refreshes, in hours.
    pub refresh_hours: Option<u32>,
    /// May offer one section on the Books page.
    pub home: bool,
    /// How much of it is indexed.
    pub index: Index,
    /// Whole home pages it offers.
    pub home_pages: Vec<HomePage>,
    /// What it does with the open book, when it has the `reader` ability.
    pub reader: Option<Reader>,
    /// Labels of setting fields by id, with translations (`[labels]` table).
    pub labels: BTreeMap<String, Text>,
}

/// Why a manifest cannot be used. The key names where, for the log.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Problem {
    /// Over [`MAX_FILE`].
    TooLarge,
    /// Not TOML.
    NotToml,
    /// A required key is missing.
    Missing(&'static str),
    /// A key has a value of the wrong kind or out of range.
    BadValue(String),
    /// A protocol version this Kore Ink does not speak.
    Protocol(u32),
}

impl Manifest {
    /// True when the manifest lists `a`.
    pub fn has(&self, a: Ability) -> bool {
        self.abilities.contains(&a)
    }

    /// Read a manifest.
    pub fn parse(text: &str) -> Result<Manifest, Problem> {
        if text.len() > MAX_FILE {
            return Err(Problem::TooLarge);
        }
        let doc = text
            .parse::<toml_edit::DocumentMut>()
            .map_err(|_| Problem::NotToml)?;
        let root = doc.as_table();
        let id = string(root, "id")?.ok_or(Problem::Missing("id"))?;
        if !valid_id(&id) {
            return Err(Problem::BadValue("id".into()));
        }
        let name = text_of(root, "name")?.ok_or(Problem::Missing("name"))?;
        let description = text_of(root, "description")?;
        let version = string(root, "version")?;
        if version
            .as_deref()
            .is_some_and(|v| v.is_empty() || v.len() > 64 || v.chars().any(char::is_control))
        {
            return Err(Problem::BadValue("version".into()));
        }
        let protocol = match root.get("protocol") {
            None => return Err(Problem::Missing("protocol")),
            Some(item) => item
                .as_integer()
                .and_then(|p| u32::try_from(p).ok())
                .ok_or_else(|| Problem::BadValue("protocol".into()))?,
        };
        if protocol != PROTOCOL {
            return Err(Problem::Protocol(protocol));
        }
        let exec = string(root, "exec")?.ok_or(Problem::Missing("exec"))?;
        if exec.is_empty() || exec.chars().any(char::is_control) || exec.contains("..") {
            return Err(Problem::BadValue("exec".into()));
        }
        let mut abilities = Vec::new();
        for a in strings(root, "abilities")? {
            // Unknown abilities are a later protocol's; ignore them.
            if let Some(a) = Ability::parse(&a)
                && !abilities.contains(&a)
            {
                abilities.push(a);
            }
        }
        let opens = strings(root, "opens")?;
        if opens.iter().any(|m| !valid_media_type(m)) {
            return Err(Problem::BadValue("opens".into()));
        }
        let network = strings(root, "network")?;
        let refresh_hours = match root.get("refresh_hours") {
            None => None,
            Some(item) => Some(
                item.as_integer()
                    .and_then(|h| u32::try_from(h).ok())
                    .filter(|h| (1..=24 * 365).contains(h))
                    .ok_or_else(|| Problem::BadValue("refresh_hours".into()))?,
            ),
        };
        let home = match root.get("home") {
            None => false,
            Some(item) => item
                .as_bool()
                .ok_or_else(|| Problem::BadValue("home".into()))?,
        };
        let index = match string(root, "index")?.as_deref() {
            None | Some("full") => Index::Full,
            Some("recent") => Index::Recent,
            Some("none") => Index::None,
            Some(_) => return Err(Problem::BadValue("index".into())),
        };
        let mut home_pages = Vec::new();
        if let Some(item) = root.get("home_page") {
            let pages = item
                .as_array_of_tables()
                .ok_or_else(|| Problem::BadValue("home_page".into()))?;
            for t in pages {
                let id = string(t, "id")?.ok_or(Problem::Missing("home_page.id"))?;
                if !valid_id(&id) {
                    return Err(Problem::BadValue("home_page.id".into()));
                }
                let name = text_of(t, "name")?.ok_or(Problem::Missing("home_page.name"))?;
                home_pages.push(HomePage { id, name });
            }
        }
        let reader = if abilities.contains(&Ability::Reader) {
            Some(reader(root)?)
        } else {
            None
        };
        let mut labels = BTreeMap::new();
        if let Some(t) = root.get("labels").and_then(toml_edit::Item::as_table) {
            for (key, _) in t.iter() {
                if let Some(text) = text_of(t, key)? {
                    labels.insert(key.to_owned(), text);
                }
            }
        }
        Ok(Manifest {
            id,
            name,
            description,
            version,
            protocol,
            exec,
            abilities,
            opens,
            network,
            refresh_hours,
            home,
            index,
            home_pages,
            reader,
            labels,
        })
    }
}

fn reader(root: &toml_edit::Table) -> Result<Reader, Problem> {
    let Some(t) = root.get("reader") else {
        return Ok(Reader::default());
    };
    let t = t
        .as_table()
        .ok_or_else(|| Problem::BadValue("reader".into()))?;
    let mut r = Reader::default();
    for s in strings(t, "sees")? {
        let v = match s.as_str() {
            "book" => Sees::Book,
            "selection" => Sees::Selection,
            "lookup" => Sees::Lookup,
            "notes" => Sees::Notes,
            "position" => Sees::Position,
            "text" => Sees::Text,
            // Asking to see something unknown cannot be granted: refuse the plugin.
            _ => return Err(Problem::BadValue("reader.sees".into())),
        };
        if !r.sees.contains(&v) {
            r.sees.push(v);
        }
    }
    for s in strings(t, "changes")? {
        let v = match s.as_str() {
            "marks" => Changes::Marks,
            "add_note" => Changes::AddNote,
            "edit_note" => Changes::EditNote,
            "goto" => Changes::Goto,
            "dictionary" => Changes::Dictionary,
            "status" => Changes::Status,
            _ => return Err(Problem::BadValue("reader.changes".into())),
        };
        if !r.changes.contains(&v) {
            r.changes.push(v);
        }
    }
    if let Some(item) = t.get("button") {
        let buttons = item
            .as_array_of_tables()
            .ok_or_else(|| Problem::BadValue("reader.button".into()))?;
        for b in buttons {
            let id = string(b, "id")?.ok_or(Problem::Missing("reader.button.id"))?;
            if !valid_id(&id) {
                return Err(Problem::BadValue("reader.button.id".into()));
            }
            let label = text_of(b, "label")?.ok_or(Problem::Missing("reader.button.label"))?;
            let icon = string(b, "icon")?;
            if icon.as_deref().is_some_and(|i| !valid_id(i)) {
                return Err(Problem::BadValue("reader.button.icon".into()));
            }
            let mut places = Vec::new();
            for p in strings(b, "places")? {
                let v = match p.as_str() {
                    "selection" => Place::Selection,
                    "lookup" => Place::Lookup,
                    "menu" => Place::Menu,
                    "gesture" => Place::Gesture,
                    _ => continue,
                };
                if !places.contains(&v) {
                    places.push(v);
                }
            }
            if places.is_empty() {
                return Err(Problem::BadValue("reader.button.places".into()));
            }
            r.buttons.push(Button {
                id,
                label,
                icon,
                places,
            });
        }
    }
    Ok(r)
}

/// Ids are short and made of letters, digits, `.`, `-` and `_`.
fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= MAX_TEXT
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'))
}

fn valid_media_type(m: &str) -> bool {
    let Some((a, b)) = m.split_once('/') else {
        return false;
    };
    let ok = |s: &str| {
        !s.is_empty()
            && s.len() <= 127
            && s.chars()
                .all(|c| c.is_ascii_alphanumeric() || "!#$&-^_.+".contains(c))
    };
    ok(a) && ok(b)
}

fn clean(s: &str) -> Option<String> {
    let s = s.trim();
    (!s.is_empty() && s.chars().count() <= MAX_TEXT && !s.chars().any(char::is_control))
        .then(|| s.to_owned())
}

fn string(t: &toml_edit::Table, key: &str) -> Result<Option<String>, Problem> {
    match t.get(key) {
        None => Ok(None),
        Some(item) => item
            .as_str()
            .and_then(clean)
            .map(Some)
            .ok_or_else(|| Problem::BadValue(key.to_owned())),
    }
}

/// A text and its translations. docs/13 writes `name.he = "..."` beside `name = "..."`, which
/// TOML cannot hold together, so two spellings are read: `name.en` with `name.he` (a dotted
/// table), or `name` with `name_translations = { he = "..." }`. Recorded in D52.
fn text_of(t: &toml_edit::Table, key: &str) -> Result<Option<Text>, Problem> {
    let bad = || Problem::BadValue(key.to_owned());
    let mut text = match t.get(key) {
        None => return Ok(None),
        Some(item) => {
            if let Some(s) = item.as_str() {
                Text {
                    english: clean(s).ok_or_else(bad)?,
                    translated: BTreeMap::new(),
                }
            } else if let Some(table) = item.as_table_like() {
                // `name.en = "Feeds"` and `name.he = "..."`.
                let mut out = Text::default();
                for (lang, v) in table.iter() {
                    let v = v.as_str().and_then(clean).ok_or_else(bad)?;
                    if lang == "en" {
                        out.english = v;
                    } else if valid_lang(lang) {
                        out.translated.insert(lang.to_owned(), v);
                    }
                }
                if out.english.is_empty() {
                    return Err(bad());
                }
                out
            } else {
                return Err(bad());
            }
        }
    };
    if let Some(table) = t
        .get(&format!("{key}_translations")) // text-check: not for people (manifest key)
        .and_then(toml_edit::Item::as_table_like)
    {
        for (lang, v) in table.iter() {
            if valid_lang(lang)
                && let Some(v) = v.as_str().and_then(clean)
            {
                text.translated.insert(lang.to_owned(), v);
            }
        }
    }
    Ok(Some(text))
}

fn valid_lang(tag: &str) -> bool {
    !tag.is_empty() && tag.len() <= 35 && tag.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
}

fn strings(t: &toml_edit::Table, key: &str) -> Result<Vec<String>, Problem> {
    match t.get(key) {
        None => Ok(Vec::new()),
        Some(item) => {
            let arr = item
                .as_array()
                .ok_or_else(|| Problem::BadValue(key.to_owned()))?;
            if arr.len() > 64 {
                return Err(Problem::BadValue(key.to_owned()));
            }
            arr.iter()
                .map(|v| {
                    v.as_str()
                        .and_then(clean)
                        .ok_or_else(|| Problem::BadValue(key.to_owned()))
                })
                .collect()
        }
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::indexing_slicing)]
    use super::*;

    const DOCS_EXAMPLE: &str = r#"
id = "org.example.feeds"
name = "Feeds"
protocol = 1
exec = "feeds-plugin"
abilities = ["list", "content", "refresh", "state", "actions"]
opens = []                    # file types it accepts, for example ["text/x-opml"]
network = ["*"]               # shown to the person, not enforced
refresh_hours = 6             # shortest useful interval. The shell decides when
home = true                   # may offer one section on the Books page
index = "full"                # full, recent or none: see docs/12

[[home_page]]                 # optional: a whole home page to choose in Settings
id = "paper"
name = "Morning paper"
"#;

    #[test]
    fn the_docs_example_reads() {
        let m = Manifest::parse(DOCS_EXAMPLE).unwrap();
        assert_eq!(m.id, "org.example.feeds");
        assert_eq!(m.name.english, "Feeds");
        assert!(m.has(Ability::Refresh) && !m.has(Ability::Search));
        assert_eq!(m.refresh_hours, Some(6));
        assert!(m.home);
        assert_eq!(m.home_pages[0].id, "paper");
        assert_eq!(m.reader, None);
    }

    #[test]
    fn the_docs_reader_example_reads() {
        let m = Manifest::parse(
            r#"
id = "org.example.anki"
name = "Anki"
protocol = 1
exec = "anki-plugin"
abilities = ["reader"]

[reader]
sees = ["selection", "lookup", "book"]
changes = ["marks"]

[[reader.button]]
id = "add"
label = "Add to Anki"
icon = "cards"
places = ["selection", "lookup"]

[[reader.button]]
id = "make"
label = "Make Anki cards"
places = ["menu"]
"#,
        )
        .unwrap();
        let r = m.reader.unwrap();
        assert_eq!(r.sees, vec![Sees::Selection, Sees::Lookup, Sees::Book]);
        assert_eq!(r.changes, vec![Changes::Marks]);
        assert_eq!(r.buttons.len(), 2);
        assert_eq!(r.buttons[0].places, vec![Place::Selection, Place::Lookup]);
        assert_eq!(r.buttons[1].icon, None);
    }

    #[test]
    fn translations_and_language_fallback() {
        let m = Manifest::parse(
            r#"
id = "org.example.x"
protocol = 1
exec = "x"
name.en = "Feeds"
name.he = "עדכונים"
name.pt = "Feeds pt"
description = "Articles"
description_translations = { ja = "記事" }
"#,
        )
        .unwrap();
        assert_eq!(m.name.get(&["he", "en"]), "עדכונים");
        assert_eq!(m.name.get(&["pt-BR"]), "Feeds pt");
        assert_eq!(m.name.get(&["fr"]), "Feeds");
        assert_eq!(m.description.unwrap().get(&["ja"]), "記事");
    }

    #[test]
    fn bad_manifests_are_refused_without_panicking() {
        let base = "id = \"a.b\"\nname = \"N\"\nprotocol = 1\nexec = \"x\"\n";
        assert!(Manifest::parse(base).is_ok());
        let cases = [
            ("", Problem::Missing("id")),
            ("id = 5", Problem::BadValue("id".into())),
            (
                "id = \"a b\"\nname=\"N\"\nprotocol=1\nexec=\"x\"",
                Problem::BadValue("id".into()),
            ),
            (
                "id = \"a\"\nname=\"N\"\nprotocol=2\nexec=\"x\"",
                Problem::Protocol(2),
            ),
            (
                "id = \"a\"\nname=\"N\"\nprotocol=1\nexec=\"../x\"",
                Problem::BadValue("exec".into()),
            ),
            (
                "id = \"a\"\nname=\"N\"\nprotocol=1",
                Problem::Missing("exec"),
            ),
            ("[[[", Problem::NotToml),
        ];
        for (text, want) in cases {
            assert_eq!(Manifest::parse(text), Err(want), "{text}");
        }
        assert_eq!(
            Manifest::parse(&format!("{base}refresh_hours = 0")),
            Err(Problem::BadValue("refresh_hours".into()))
        );
        assert_eq!(
            Manifest::parse(&format!("{base}opens = [\"not a type\"]")),
            Err(Problem::BadValue("opens".into()))
        );
        assert_eq!(
            Manifest::parse(&format!(
                "{base}abilities = [\"reader\"]\n[reader]\nsees = [\"everything\"]"
            )),
            Err(Problem::BadValue("reader.sees".into()))
        );
        assert_eq!(
            Manifest::parse(&"#".repeat(MAX_FILE + 1)),
            Err(Problem::TooLarge)
        );
        // Unknown abilities and keys belong to later versions and are ignored.
        let m =
            Manifest::parse(&format!("{base}abilities = [\"list\", \"later\"]\nnew = 1")).unwrap();
        assert_eq!(m.abilities, vec![Ability::List]);
    }
    #[test]
    fn a_reader_plugin_with_buttons_reads() {
        // As the Anki plugin in the owner's plugins repository has it (D93).
        let text = "id = \"org.example.anki\"\nname = \"Anki\"\n\
            description = \"Save selected text as Anki cards.\"\nprotocol = 1\n\
            exec = \"./anki.py\"\nabilities = [\"reader\"]\nnetwork = []\nindex = \"none\"\n\n\
            [reader]\nsees = [\"selection\", \"lookup\", \"book\"]\nchanges = [\"marks\"]\n\n\
            [[reader.button]]\nid = \"add\"\nlabel = \"Add to Anki\"\nicon = \"cards\"\n\
            places = [\"selection\", \"lookup\"]\n\n\
            [[reader.button]]\nid = \"make\"\nlabel = \"Make Anki cards\"\nplaces = [\"menu\"]\n";
        let m = Manifest::parse(text).unwrap();
        assert_eq!(m.version, None);
        let r = m.reader.unwrap();
        assert_eq!(r.buttons.len(), 2);
    }
}
