// SPDX-License-Identifier: MIT OR Apache-2.0
//! On-screen keyboard layouts that people edit (docs/15 "Editing a layout", `KeyboardEdit.png`,
//! D105): a layout is three views, Letters, Capitals and Symbols, each rows of keys. Kore Ink
//! makes a language's standard layout itself from its XKB layout (the letters and capitals of the
//! keys in the letter rows), so no layout file is copied from anywhere. Saving writes an ordinary
//! squeekboard layout file, `~/.local/share/squeekboard/keyboards/<name>.yaml`, and a wide one
//! for landscape; squeekboard looks there before its own layouts. A file is read back with the
//! parts the editor does not understand kept as they were: other views, other sections, and the
//! other lines of each key.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// What a key does.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Kind {
    /// Types its text.
    Text(String),
    /// Capitals while held or locked.
    Shift,
    /// Deletes back.
    Delete,
    /// Enter.
    Enter,
    /// A space.
    Space,
    /// To Symbols.
    Symbols,
    /// Back to Letters, from Symbols.
    Letters,
    /// The next language, and the keyboard's own settings.
    Language,
}

impl Kind {
    /// The keys every layout keeps: they can be moved but not removed (docs/15).
    pub fn required(&self) -> bool {
        !matches!(self, Kind::Text(_))
    }
}

/// How wide a key is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Width {
    /// Narrow, still at least a finger wide.
    Narrow,
    /// Normal.
    #[default]
    Normal,
    /// Wide.
    Wide,
    /// The space bar.
    Space,
}

impl Width {
    /// Width units in squeekboard's outlines, upright.
    fn units(self) -> f64 {
        match self {
            Width::Narrow => 28.0,
            Width::Normal => 35.0,
            Width::Wide => 52.0,
            Width::Space => 140.0,
        }
    }

    fn outline(self) -> &'static str {
        match self {
            Width::Narrow => "koreink-narrow",
            Width::Normal => "koreink-normal",
            Width::Wide => "koreink-wide",
            Width::Space => "koreink-space",
        } // text-check: not for people (outline names)
    }

    fn from_outline(name: &str) -> Width {
        match name {
            "koreink-narrow" => Width::Narrow,
            "koreink-wide" | "altline" | "special" | "wide" => Width::Wide,
            "koreink-space" | "spaceline" => Width::Space,
            _ => Width::Normal,
        }
    }
}

/// One key.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Key {
    /// What it does.
    pub kind: Kind,
    /// How wide it is.
    pub width: Width,
    /// Its button's lines the editor does not understand, such as an icon, kept as they were.
    pub other: Vec<String>,
}

impl Key {
    /// A key that types `text`.
    pub fn text(text: &str) -> Key {
        Key {
            kind: Kind::Text(text.to_owned()),
            width: Width::Normal,
            other: Vec::new(),
        }
    }

    fn special(kind: Kind, width: Width) -> Key {
        Key {
            kind,
            width,
            other: Vec::new(),
        }
    }
}

/// The three views the editor shows.
pub const VIEWS: [&str; 3] = ["base", "upper", "numbers"]; // text-check: not for people (squeekboard view names)

/// A layout.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Layout {
    /// Letters, Capitals and Symbols: rows of keys.
    pub views: [Vec<Vec<Key>>; 3],
    /// Other views, as they were: name, then the rows as written.
    pub other_views: Vec<(String, Vec<String>)>,
    /// Other top-level sections, as they were.
    pub other_sections: Vec<String>,
}

/// Why a layout is not used.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Problem {
    /// A row with no key.
    EmptyRow,
    /// A required key is missing from a view.
    Missing(Kind),
    /// A key types nothing.
    EmptyKey,
}

/// The letter rows of a keyboard, as XKB names them: AD01 to AD12, AC01 to AC11 and AB01 to
/// AB10, as Linux key codes plus 8.
const ROWS: [&[u32]; 3] = [
    &[24, 25, 26, 27, 28, 29, 30, 31, 32, 33, 34, 35],
    &[38, 39, 40, 41, 42, 43, 44, 45, 46, 47, 48],
    &[52, 53, 54, 55, 56, 57, 58, 59, 60, 61],
];

/// The Symbols view of every standard layout: digits, then common signs.
const SYMBOLS: [&str; 3] = ["1234567890", "@#$%&-+()/", "*\"':;!?,"]; // text-check: not for people (keys)

/// The characters `layout` types on the letter rows, at `level` (0 letters, 1 capitals), as
/// XKB gives them. Keys that type no letter are left out, so punctuation stays on Symbols.
fn xkb_rows(layout: &str, level: u32) -> Option<Vec<Vec<String>>> {
    use xkbcommon::xkb;
    if layout.is_empty()
        || !layout
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_')
    {
        return None;
    }
    let ctx = xkb::Context::new(xkb::CONTEXT_NO_FLAGS);
    let keymap =
        xkb::Keymap::new_from_names(&ctx, "", "", layout, "", None, xkb::KEYMAP_COMPILE_NO_FLAGS)?;
    let rows: Vec<Vec<String>> = ROWS
        .iter()
        .map(|codes| {
            codes
                .iter()
                .filter_map(|c| {
                    let sym = *keymap
                        .key_get_syms_by_level(xkb::Keycode::new(*c), 0, level)
                        .first()?;
                    let ch = char::from_u32(xkb::keysym_to_utf32(sym))?;
                    ch.is_alphabetic().then(|| ch.to_string())
                })
                .collect()
        })
        .collect();
    rows.iter().all(|r| !r.is_empty()).then_some(rows)
}

impl Layout {
    /// The standard layout for the XKB layout `xkb`, such as `us` or `il`, or `None` when XKB
    /// does not know it.
    pub fn standard(xkb: &str) -> Option<Layout> {
        let letters = xkb_rows(xkb, 0)?;
        // A script with no capitals types the same on both: Shift on a Hebrew layout gives
        // Latin capitals, which are not this language's.
        let capitals = xkb_rows(xkb, 1)
            .filter(|caps| {
                caps.iter()
                    .flatten()
                    .zip(letters.iter().flatten())
                    .all(|(c, l)| *c != *l && l.to_uppercase() == *c)
                    && caps.iter().map(Vec::len).eq(letters.iter().map(Vec::len))
            })
            .unwrap_or_else(|| letters.clone());
        let bottom = |to: Kind| {
            vec![
                Key::special(to, Width::Wide),
                Key::special(Kind::Language, Width::Normal),
                Key::special(Kind::Space, Width::Space),
                Key::text("."),
                Key::special(Kind::Enter, Width::Wide),
            ]
        };
        let view = |rows: &[Vec<String>]| -> Vec<Vec<Key>> {
            let mut out: Vec<Vec<Key>> = Vec::new();
            for (i, r) in rows.iter().enumerate() {
                let mut keys: Vec<Key> = r.iter().map(|t| Key::text(t)).collect();
                if i == rows.len() - 1 {
                    keys.insert(0, Key::special(Kind::Shift, Width::Wide));
                    keys.push(Key::special(Kind::Delete, Width::Wide));
                }
                out.push(keys);
            }
            out.push(bottom(Kind::Symbols));
            out
        };
        let mut symbols: Vec<Vec<Key>> = SYMBOLS
            .iter()
            .map(|r| r.chars().map(|c| Key::text(&c.to_string())).collect())
            .collect();
        if let Some(last) = symbols.last_mut() {
            last.push(Key::special(Kind::Delete, Width::Wide));
        }
        symbols.push(bottom(Kind::Letters));
        Some(Layout {
            views: [view(&letters), view(&capitals), symbols],
            other_views: Vec::new(),
            other_sections: Vec::new(),
        })
    }

    /// Check the layout before it is used: every row has a key, every key types something,
    /// and Space, Enter, Delete, the language key and the key between views are in each view;
    /// Shift in Letters and Capitals.
    pub fn check(&self) -> Result<(), Problem> {
        for (i, view) in self.views.iter().enumerate() {
            if view.is_empty() || view.iter().any(Vec::is_empty) {
                return Err(Problem::EmptyRow);
            }
            let has = |k: &Kind| view.iter().flatten().any(|key| key.kind == *k);
            let mut need = vec![Kind::Space, Kind::Enter, Kind::Delete, Kind::Language];
            if i == 2 {
                need.push(Kind::Letters);
            } else {
                need.push(Kind::Symbols);
                need.push(Kind::Shift);
            }
            if let Some(k) = need.into_iter().find(|k| !has(k)) {
                return Err(Problem::Missing(k));
            }
            if view
                .iter()
                .flatten()
                .any(|k| matches!(&k.kind, Kind::Text(t) if t.is_empty()))
            {
                return Err(Problem::EmptyKey);
            }
        }
        Ok(())
    }

    /// The squeekboard layout file. `wide` makes the landscape one, with every key wider.
    pub fn to_yaml(&self, wide: bool) -> String {
        let scale = if wide { 1.6 } else { 1.0 };
        let mut o = String::new();
        o.push_str("# Made by Kore Ink's keyboard editor (Settings > Keyboard). It is an ordinary squeekboard\n# layout: edit it by hand or copy it to another device if you like.\n---\noutlines:\n");
        for w in [Width::Narrow, Width::Normal, Width::Wide, Width::Space] {
            // text-check: not for people (file format)
            o.push_str(&format!(
                "    {}: {{ width: {}, height: 52 }}\n",
                w.outline(),
                w.units() * scale
            )); // text-check: not for people (file format)
        }
        o.push_str("\nviews:\n");
        let mut buttons: Vec<(String, &Key)> = Vec::new();
        for (v, view) in self.views.iter().enumerate() {
            o.push_str(&format!("    {}:\n", VIEWS[v])); // text-check: not for people (file format)
            for (r, row) in view.iter().enumerate() {
                let names: Vec<String> = row
                    .iter()
                    .enumerate()
                    .map(|(c, k)| {
                        let name = format!("k{v}-{r}-{c}"); // text-check: not for people (button names)
                        buttons.push((name.clone(), k));
                        name
                    })
                    .collect();
                o.push_str(&format!("        - \"{}\"\n", names.join(" "))); // text-check: not for people (file format)
            }
        }
        for (name, rows) in &self.other_views {
            o.push_str(&format!("    {name}:\n")); // text-check: not for people (file format)
            for r in rows {
                o.push_str(&format!("        - {r}\n")); // text-check: not for people (file format)
            }
        }
        o.push_str("\nbuttons:\n");
        for (name, k) in buttons {
            // text-check: not for people (file format)
            o.push_str(&format!(
                "    {name}:\n        outline: \"{}\"\n",
                k.width.outline()
            )); // text-check: not for people (file format)
            let lines: Vec<String> = match &k.kind {
                Kind::Text(t) => vec![
                    format!("text: {}", quote(t)), // text-check: not for people (file format)
                    format!("label: {}", quote(t)), // text-check: not for people (file format)
                ],
                Kind::Space => vec!["text: \" \"".into(), "label: \" \"".into()],
                Kind::Shift => vec![
                    "action:".into(),
                    "    locking:".into(),
                    "        lock_view: \"upper\"".into(),
                    "        unlock_view: \"base\"".into(),
                    "icon: \"key-shift\"".into(),
                ],
                Kind::Delete => vec![
                    "action: erase".into(),
                    "icon: \"edit-clear-symbolic\"".into(),
                ],
                Kind::Enter => vec!["keysym: \"Return\"".into(), "icon: \"key-enter\"".into()],
                Kind::Symbols => vec![
                    "action:".into(),
                    "    set_view: \"numbers\"".into(),
                    "label: \"123\"".into(),
                ],
                Kind::Letters => vec![
                    "action:".into(),
                    "    set_view: \"base\"".into(),
                    "label: \"ABC\"".into(),
                ],
                Kind::Language => vec![
                    "action: show_prefs".into(),
                    "icon: \"keyboard-mode-symbolic\"".into(),
                ],
            };
            for l in lines {
                o.push_str("        ");
                o.push_str(&l);
                o.push('\n');
            }
            for l in &k.other {
                o.push_str("        ");
                o.push_str(l);
                o.push('\n');
            }
        }
        for s in &self.other_sections {
            o.push('\n');
            o.push_str(s.trim_end());
            o.push('\n');
        }
        o
    }

    /// Read a squeekboard layout file: the three views, with each key's kind and width, and
    /// the rest kept. `None` when it has no Letters view the editor can read.
    pub fn from_yaml(text: &str) -> Option<Layout> {
        let sections = top_sections(text);
        let mut views: BTreeMap<String, Vec<String>> = BTreeMap::new();
        let mut view_order: Vec<String> = Vec::new();
        let mut buttons: BTreeMap<String, Vec<String>> = BTreeMap::new();
        let mut other_sections = Vec::new();
        for (name, body) in &sections {
            match name.as_str() {
                "views" => {
                    for (v, lines) in sub_sections(body) {
                        let rows = lines
                            .iter()
                            .filter_map(|l| l.trim().strip_prefix('-'))
                            .map(|r| r.trim().to_owned())
                            .collect();
                        view_order.push(v.clone());
                        views.insert(v, rows);
                    }
                }
                "buttons" => {
                    for (b, lines) in sub_sections(body) {
                        buttons.insert(b, lines);
                    }
                }
                "outlines" | "---" => {}
                _ => other_sections.push(body.join("\n")),
            }
        }
        let key_of = |name: &str| -> Key {
            let lines = buttons.get(name).cloned().unwrap_or_default();
            parse_key(name, &lines)
        };
        let mut layout = Layout {
            other_sections,
            ..Layout::default()
        };
        for (i, v) in VIEWS.iter().enumerate() {
            let rows = views.get(*v)?;
            layout.views[i] = rows
                .iter()
                .map(|r| unquote(r).split_whitespace().map(key_of).collect())
                .collect();
        }
        layout.other_views = view_order
            .into_iter()
            .filter(|v| !VIEWS.contains(&v.as_str()))
            .filter_map(|v| views.get(&v).map(|rows| (v.clone(), rows.clone())))
            .collect();
        Some(layout)
    }
}

/// `s` as a YAML string in double quotes.
fn quote(s: &str) -> String {
    let mut o = String::from("\"");
    for c in s.chars() {
        match c {
            '"' => o.push_str("\\\""),
            '\\' => o.push_str("\\\\"),
            c => o.push(c),
        }
    }
    o.push('"');
    o
}

/// A YAML scalar without its quotes.
fn unquote(s: &str) -> String {
    let s = s.trim();
    if let Some(inner) = s.strip_prefix('"').and_then(|x| x.strip_suffix('"')) {
        let mut o = String::new();
        let mut chars = inner.chars();
        while let Some(c) = chars.next() {
            if c == '\\' {
                match chars.next() {
                    Some('n') => o.push('\n'),
                    Some(x) => o.push(x),
                    None => {}
                }
            } else {
                o.push(c);
            }
        }
        o
    } else if let Some(inner) = s.strip_prefix('\'').and_then(|x| x.strip_suffix('\'')) {
        inner.replace("''", "'")
    } else {
        s.to_owned()
    }
}

/// The file's top-level sections, each with its lines, the first line its own.
fn top_sections(text: &str) -> Vec<(String, Vec<String>)> {
    let mut out: Vec<(String, Vec<String>)> = Vec::new();
    for line in text.lines() {
        if line.trim().is_empty() || line.trim_start().starts_with('#') && !line.starts_with(' ') {
            continue;
        }
        if !line.starts_with(' ') {
            let name = line
                .split(':')
                .next()
                .unwrap_or("")
                .trim()
                .trim_matches('"')
                .to_owned();
            out.push((name, vec![line.to_owned()]));
        } else if let Some(last) = out.last_mut() {
            last.1.push(line.to_owned());
        }
    }
    out
}

/// The entries one level in: each name with the lines below it, made relative to it.
fn sub_sections(body: &[String]) -> Vec<(String, Vec<String>)> {
    let mut out: Vec<(String, Vec<String>)> = Vec::new();
    let mut indent: Option<usize> = None;
    for line in body.iter().skip(1) {
        if line.trim().is_empty() || line.trim_start().starts_with('#') {
            continue;
        }
        let depth = line.len() - line.trim_start().len();
        let level = *indent.get_or_insert(depth);
        if depth == level {
            let t = line.trim();
            let (name, rest) = split_key(t);
            let mut lines = Vec::new();
            // An entry written on one line, such as `name: { ... }`.
            if !rest.is_empty() {
                lines.push(rest.to_owned());
            }
            out.push((name, lines));
        } else if let Some(last) = out.last_mut() {
            let cut = line
                .char_indices()
                .nth(level + 4)
                .map_or(line.len(), |(i, _)| i);
            let own = if line[..cut].trim().is_empty() {
                &line[cut..]
            } else {
                line.trim_start()
            };
            last.1.push(own.to_owned());
        }
    }
    out
}

/// `name: rest` with the name unquoted; a name may be quoted and hold a colon.
fn split_key(t: &str) -> (String, &str) {
    if t.starts_with('"') {
        let mut esc = false;
        for (i, c) in t.char_indices().skip(1) {
            if esc {
                esc = false;
            } else if c == '\\' {
                esc = true;
            } else if c == '"' {
                let rest = t[i + 1..]
                    .trim_start()
                    .strip_prefix(':')
                    .unwrap_or("")
                    .trim();
                return (unquote(&t[..=i]), rest);
            }
        }
    }
    match t.split_once(':') {
        Some((n, r)) => (unquote(n), r.trim()),
        None => (unquote(t), ""),
    }
}

/// A key from its button's lines; a key with no button types its own name.
fn parse_key(name: &str, lines: &[String]) -> Key {
    let mut text: Option<String> = None;
    let mut label: Option<String> = None;
    let mut keysym: Option<String> = None;
    let mut outline: Option<String> = None;
    let mut action = String::new();
    let mut other = Vec::new();
    let mut in_action = false;
    for l in lines {
        let nested = l.starts_with(' ');
        if nested && in_action {
            action.push(' ');
            action.push_str(l.trim());
            continue;
        }
        in_action = false;
        let (k, v) = split_key(l.trim());
        match k.as_str() {
            "text" => text = Some(unquote(v)),
            "label" => label = Some(unquote(v)),
            "keysym" => keysym = Some(unquote(v)),
            "outline" => outline = Some(unquote(v)),
            "action" => {
                action = v.to_owned();
                in_action = true;
            }
            // Kore Ink writes the icon of each special key again from its kind.
            "icon" => {}
            _ => other.push(l.clone()),
        }
    }
    let kind = if action.contains("erase") {
        Kind::Delete
    } else if action.contains("locking") {
        Kind::Shift
    } else if action.contains("show_prefs") {
        Kind::Language
    } else if action.contains("set_view") {
        if action.contains("\"base\"") || action.contains(" base") {
            Kind::Letters
        } else {
            Kind::Symbols
        }
    } else if keysym.as_deref() == Some("Return") {
        Kind::Enter
    } else if text.as_deref() == Some(" ") || name == "space" {
        Kind::Space
    } else {
        Kind::Text(text.or(label).or(keysym).unwrap_or_else(|| name.to_owned()))
    };
    let width = outline.as_deref().map_or_else(
        || {
            if kind == Kind::Space {
                Width::Space
            } else {
                Width::Normal
            }
        },
        Width::from_outline,
    );
    Key { kind, width, other }
}

/// Where squeekboard looks for the person's own layouts: `$XDG_DATA_HOME/squeekboard/keyboards`.
pub fn folder() -> Option<PathBuf> {
    let base = std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| std::env::var_os("HOME").map(|h| Path::new(&h).join(".local/share")))?;
    Some(base.join("squeekboard").join("keyboards"))
}

/// The file for `xkb`'s layout, and its landscape one.
fn files(xkb: &str) -> Option<(PathBuf, PathBuf)> {
    if xkb.is_empty() || !xkb.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
        return None;
    }
    let dir = folder()?;
    Some((
        dir.join(format!("{xkb}.yaml")), // text-check: not for people (file name)
        dir.join(format!("{xkb}_wide.yaml")), // text-check: not for people (file name)
    ))
}

/// What [`load`] found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Saved {
    /// No layout of the person's own: the standard one is used.
    None,
    /// Their own layout.
    Own(Layout),
    /// A file is there but cannot be used.
    Unreadable,
}

/// The person's own layout for `xkb`, when there is one.
pub fn load(xkb: &str) -> Saved {
    let Some((upright, _)) = files(xkb) else {
        return Saved::None;
    };
    let Ok(text) = std::fs::read_to_string(&upright) else {
        return Saved::None;
    };
    match Layout::from_yaml(&text).filter(|l| l.check().is_ok()) {
        Some(l) => Saved::Own(l),
        None => Saved::Unreadable,
    }
}

/// Save `layout` for `xkb`, upright and wide.
pub fn save(xkb: &str, layout: &Layout) -> std::io::Result<()> {
    let Some((upright, wide)) = files(xkb) else {
        return Err(std::io::ErrorKind::InvalidInput.into());
    };
    if let Some(dir) = upright.parent() {
        std::fs::create_dir_all(dir)?;
    }
    for (path, w) in [(&upright, false), (&wide, true)] {
        let tmp = path.with_extension("yaml.new");
        std::fs::write(&tmp, layout.to_yaml(w))?;
        std::fs::rename(&tmp, path)?;
    }
    Ok(())
}

/// Put back the standard layout: the person's files are kept once, for Undo, beside them.
pub fn put_back(xkb: &str) -> std::io::Result<()> {
    let Some((upright, wide)) = files(xkb) else {
        return Ok(());
    };
    for p in [upright, wide] {
        if p.exists() {
            std::fs::rename(&p, p.with_extension("yaml.undo"))?;
        }
    }
    Ok(())
}

/// Whether Undo can bring back what Put Back Standard took away.
pub fn can_undo(xkb: &str) -> bool {
    files(xkb).is_some_and(|(u, _)| u.with_extension("yaml.undo").exists())
}

/// Bring back the files Put Back Standard kept.
pub fn undo(xkb: &str) -> std::io::Result<()> {
    let Some((upright, wide)) = files(xkb) else {
        return Ok(());
    };
    for p in [upright, wide] {
        let kept = p.with_extension("yaml.undo");
        if kept.exists() {
            std::fs::rename(&kept, &p)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn texts(row: &[Key]) -> String {
        row.iter()
            .map(|k| match &k.kind {
                Kind::Text(t) => t.clone(),
                other => format!("<{other:?}>"),
            })
            .collect::<Vec<_>>()
            .join(" ")
    }

    #[test]
    fn standard_layouts_come_from_xkb() {
        let Some(us) = Layout::standard("us") else {
            unreachable!("XKB knows us");
        };
        assert_eq!(texts(&us.views[0][0]), "q w e r t y u i o p");
        assert_eq!(texts(&us.views[1][1]), "A S D F G H J K L");
        assert_eq!(texts(&us.views[0][2]), "<Shift> z x c v b n m <Delete>");
        assert_eq!(texts(&us.views[2][0]), "1 2 3 4 5 6 7 8 9 0");
        assert_eq!(us.check(), Ok(()));
        // Hebrew: letters only, the same on Capitals.
        let Some(he) = Layout::standard("il") else {
            unreachable!("XKB knows il");
        };
        assert!(texts(&he.views[0][0]).starts_with("ק ר א ט ו ן ם פ"));
        assert_eq!(he.views[0], he.views[1]);
        assert!(Layout::standard("no-such-layout").is_none());
        assert!(Layout::standard("../x").is_none());
    }

    #[test]
    fn a_layout_survives_writing_and_reading() {
        let Some(mut l) = Layout::standard("us") else {
            unreachable!("XKB knows us");
        };
        l.views[0][0].push(Key::text("\""));
        l.views[0][0][0].width = Width::Wide;
        l.other_views
            .push(("eschars".into(), vec!["\"a b\"".into()]));
        let text = l.to_yaml(false);
        let back = Layout::from_yaml(&text);
        assert_eq!(back.as_ref().map(|b| &b.views), Some(&l.views));
        assert_eq!(back.map(|b| b.other_views), Some(l.other_views.clone()));
        // The wide file differs only in its outlines.
        assert!(
            l.to_yaml(true)
                .contains("koreink-normal: { width: 56, height: 52 }")
        );
    }

    #[test]
    fn hand_edits_the_editor_does_not_know_are_kept() {
        let Some(l) = Layout::standard("us") else {
            unreachable!("XKB knows us");
        };
        let mut text = l.to_yaml(false);
        text = text.replace(
            "    k0-0-0:\n        outline: \"koreink-normal\"\n",
            "    k0-0-0:\n        outline: \"koreink-normal\"\n        modifier: \"Control\"\n",
        );
        text.push_str("\nfuture_section:\n    something: 1\n");
        let Some(back) = Layout::from_yaml(&text) else {
            unreachable!("it reads its own file");
        };
        assert_eq!(
            back.views[0][0][0].other,
            vec!["modifier: \"Control\"".to_owned()]
        );
        let again = back.to_yaml(false);
        assert!(again.contains("        modifier: \"Control\"\n"));
        assert!(again.contains("future_section:\n    something: 1"));
    }

    /// Writes the standard layouts to `KOREINK_LAYOUT_OUT`, to try them in squeekboard by hand.
    #[test]
    #[ignore = "writes files for a check by hand"]
    fn write_sample() -> std::io::Result<()> {
        let Some(dir) = std::env::var_os("KOREINK_LAYOUT_OUT") else {
            return Ok(());
        };
        for xkb in ["us", "il"] {
            if let Some(l) = Layout::standard(xkb) {
                std::fs::write(
                    Path::new(&dir).join(format!("{xkb}.yaml")),
                    l.to_yaml(false),
                )?;
            }
        }
        Ok(())
    }

    #[test]
    fn broken_layouts_are_not_used() {
        let Some(mut l) = Layout::standard("us") else {
            unreachable!("XKB knows us");
        };
        for row in &mut l.views[2] {
            row.retain(|k| k.kind != Kind::Letters);
        }
        assert_eq!(l.check(), Err(Problem::Missing(Kind::Letters)));
        let Some(mut l) = Layout::standard("us") else {
            unreachable!("XKB knows us");
        };
        l.views[0][0].clear();
        assert_eq!(l.check(), Err(Problem::EmptyRow));
        assert!(Layout::from_yaml("not: a layout\n").is_none());
    }
}
