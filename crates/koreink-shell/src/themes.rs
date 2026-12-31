// SPDX-License-Identifier: MIT OR Apache-2.0
//! The themes on the device (docs/11, "Included themes" and "Themes made by users"): which one is
//! in use, the list the Theme page shows, and the person's own theme files.
//!
//! The theme in use is kept in `shell.toml` as `theme`, the name of its file without the ending.
//! While the theme editor is open, the theme being changed is shown instead, so changes show at
//! once; it is never saved until Save is pressed.

use std::cell::RefCell;
use std::path::{Path, PathBuf};

use crate::theme::{
    self, Amount, BorderStyle, Control, Corners, Density, MAX_FILE, Rgb, ShadeKind, Theme,
};

/// The key in `shell.toml`.
const KEY: &str = "theme"; // text-check: not for people (settings file key)

/// The included themes, in the order the Theme page shows them (`Theme.png`).
pub const INCLUDED: [&str; 7] = [
    "plain", "soft", "print", "bold", "signal", "harbor", "garden",
];

/// Ending of a theme added from a file, and of a shared one (docs/11).
const SHARED: &str = "koretheme"; // text-check: not for people (a file name ending)

/// Ending of a theme made on the device.
const MADE: &str = "toml"; // text-check: not for people (a file name ending)

thread_local! {
    /// The theme being changed in the editor, shown in place of the one in use.
    static DRAFT: RefCell<Option<Theme>> = const { RefCell::new(None) };
}

/// Where a theme on the Theme page came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Origin {
    /// Included with Kore Ink.
    Included,
    /// Included, with colored controls.
    IncludedColor,
    /// Made on this device.
    Made,
    /// Added from a file.
    Added,
}

impl Origin {
    /// True for themes the person may change, rename and delete.
    pub fn own(self) -> bool {
        matches!(self, Origin::Made | Origin::Added)
    }
}

/// One theme the Theme page offers.
#[derive(Debug, Clone)]
pub struct Entry {
    /// Its file name without the ending: what `shell.toml` keeps.
    pub stem: String,
    /// The theme, read with its bases.
    pub theme: Theme,
    /// Where it came from.
    pub origin: Origin,
    /// Its file, for the person's own themes.
    pub path: Option<PathBuf>,
    /// Settings in its files that could not be read and were left as their base had them.
    pub problems: usize,
}

/// The person's own theme folder, `~/.local/share/koreink/themes`.
pub fn own_dir() -> Option<PathBuf> {
    let dirs = theme::theme_dirs();
    dirs.first().filter(|d| !d.starts_with("/usr")).cloned()
}

/// The theme chosen in Settings, by file name; Plain when none was chosen, and in a safe start
/// (docs/23).
pub fn chosen() -> String {
    if crate::recovery::safe().is_some() {
        return "plain".to_owned(); // text-check: not for people (a file name)
    }
    crate::settings::path()
        .and_then(|p| crate::settings::text_value(&p, KEY))
        .filter(|s| valid_stem(s))
        .unwrap_or_else(|| "plain".to_owned()) // text-check: not for people (a file name)
}

/// Use the theme called `stem` from now on.
pub fn choose(stem: &str) -> std::io::Result<()> {
    let p = crate::settings::path().ok_or_else(|| std::io::Error::other("HOME"))?; // text-check: not for people (an error kind)
    crate::settings::save_text_value(&p, KEY, stem)
}

/// The theme to draw the shell with: the one being changed in the editor, or the chosen one.
/// Plain when the chosen one has gone.
pub fn current() -> Theme {
    if let Some(t) = DRAFT.with(|d| d.borrow().clone()) {
        return t;
    }
    theme::load(&chosen(), &theme::theme_dirs()).theme
}

/// Show `theme` in place of the one in use while it is changed, or stop with `None`.
pub fn set_draft(theme: Option<Theme>) {
    DRAFT.with(|d| d.replace(theme));
}

/// The theme being changed, if the editor is open.
pub fn draft() -> Option<Theme> {
    DRAFT.with(|d| d.borrow().clone())
}

/// Every theme, included ones first, then the person's own by name. Read again each time, so a
/// file put in the folder by hand shows without a restart (docs/11).
pub fn list() -> Vec<Entry> {
    list_in(&theme::theme_dirs(), own_dir().as_deref())
}

fn list_in(dirs: &[PathBuf], own: Option<&Path>) -> Vec<Entry> {
    let mut out: Vec<Entry> = Vec::new();
    let shipped: Vec<PathBuf> = dirs
        .iter()
        .filter(|d| Some(d.as_path()) != own)
        .cloned()
        .collect();
    for stem in INCLUDED {
        let loaded = theme::load(stem, &shipped);
        if !loaded.found {
            continue;
        }
        let origin = if colored(&loaded.theme) {
            Origin::IncludedColor
        } else {
            Origin::Included
        };
        out.push(Entry {
            stem: stem.to_owned(),
            problems: loaded.problems.len(),
            theme: loaded.theme,
            origin,
            path: None,
        });
    }
    let mut mine: Vec<Entry> = Vec::new();
    if let Some(own) = own {
        for path in files(own) {
            let Some(stem) = path.file_stem().and_then(|s| s.to_str()).map(str::to_owned) else {
                continue;
            };
            if INCLUDED.contains(&stem.as_str()) || mine.iter().any(|e| e.stem == stem) {
                // An own file never takes the place of an included theme.
                continue;
            }
            let loaded = theme::load(&stem, &[own.to_path_buf()]);
            let added = path.extension().is_some_and(|e| e == SHARED);
            mine.push(Entry {
                stem,
                problems: loaded.problems.len(),
                theme: loaded.theme,
                origin: if added { Origin::Added } else { Origin::Made },
                path: Some(path),
            });
        }
    }
    mine.sort_by_key(|e| e.theme.name.to_lowercase());
    out.extend(mine);
    out
}

/// Theme files in `dir`, sorted.
fn files(dir: &Path) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            p.is_file()
                && p.extension()
                    .and_then(|e| e.to_str())
                    .is_some_and(|e| theme::EXTENSIONS.contains(&e))
                && p.file_stem()
                    .and_then(|s| s.to_str())
                    .is_some_and(valid_stem)
        })
        .collect();
    v.sort();
    v
}

/// A file name the theme loader accepts.
fn valid_stem(s: &str) -> bool {
    !s.is_empty()
        && s.chars().count() <= 64
        && s.chars()
            .all(|c| c.is_alphanumeric() || matches!(c, '-' | '_'))
}

/// A theme with colored controls, marked "color" on the Theme page: any control not gray.
pub fn colored(t: &Theme) -> bool {
    let gray = |c: &Rgb| c.0.iter().all(|v| Some(v) == c.0.first());
    !gray(&t.control_on) || t.controls.values().any(|c| !gray(c))
}

/// A file name for a theme called `name`: letters and numbers, with dashes for the rest.
pub fn stem_for(name: &str) -> String {
    let mut s = String::new();
    for c in name.trim().chars().flat_map(char::to_lowercase) {
        if c.is_alphanumeric() {
            s.push(c);
        } else if !s.ends_with('-') {
            s.push('-');
        }
    }
    let s: String = s.trim_matches('-').chars().take(48).collect();
    if s.is_empty() {
        "theme".to_owned() // text-check: not for people (a file name)
    } else {
        s
    }
}

/// `wanted`, or `wanted` with a number added, so it is none of `taken` (docs/11: a theme with the
/// name of another gets a number added; it never replaces one silently).
fn unique(wanted: &str, taken: &[String], join: &str) -> String {
    let lower: Vec<String> = taken.iter().map(|t| t.to_lowercase()).collect();
    if !lower.contains(&wanted.to_lowercase()) {
        return wanted.to_owned();
    }
    (2..1000)
        .map(|n| format!("{wanted}{join}{n}")) // text-check: not for people (a name with a number)
        .find(|c| !lower.contains(&c.to_lowercase()))
        .unwrap_or_else(|| wanted.to_owned())
}

/// A name for a theme that no other theme has: `wanted`, or `wanted` with a number.
pub fn free_name(wanted: &str, keep: Option<&str>) -> String {
    let taken: Vec<String> = list()
        .into_iter()
        .filter(|e| Some(e.stem.as_str()) != keep)
        .map(|e| e.theme.name)
        .collect();
    unique(wanted.trim(), &taken, " ")
}

/// Why a theme was not saved or added.
#[derive(Debug)]
pub enum Failed {
    /// No home folder.
    NoFolder,
    /// The file could not be read or written.
    Io(std::io::Error),
    /// The file is over 64 KB.
    TooLarge,
    /// The file is not a theme file.
    NotTheme,
}

impl std::fmt::Display for Failed {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // The Theme page puts these in words; this is for logs.
        match self {
            Failed::NoFolder => write!(f, "HOME"), // text-check: not for people (log)
            Failed::Io(e) => write!(f, "{e}"),
            Failed::TooLarge => write!(f, "too large"), // text-check: not for people (log)
            Failed::NotTheme => write!(f, "not a theme"), // text-check: not for people (log)
        }
    }
}

/// Save `theme` as the person's own. With `stem`, the file of that own theme is written again,
/// keeping settings this version does not know; otherwise a new file is made. Returns the file
/// name without the ending.
pub fn save(theme: &Theme, stem: Option<&str>) -> Result<String, Failed> {
    let own = own_dir().ok_or(Failed::NoFolder)?;
    std::fs::create_dir_all(&own).map_err(Failed::Io)?;
    let existing = stem.and_then(|s| {
        list()
            .into_iter()
            .find(|e| e.stem == s && e.origin.own())
            .and_then(|e| e.path)
    });
    let (path, stem) = match existing {
        Some(p) => {
            let s = p
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or_default()
                .to_owned();
            (p, s)
        }
        None => {
            let taken: Vec<String> = list().into_iter().map(|e| e.stem).collect();
            let s = unique(&stem_for(&theme.name), &taken, "-");
            (own.join(format!("{s}.{MADE}")), s)
        }
    };
    let old = std::fs::read_to_string(&path).ok();
    write(&path, &to_file(theme, old.as_deref())).map_err(Failed::Io)?;
    Ok(stem)
}

/// Delete one of the person's own themes. Deleting the one in use returns to Plain (docs/11).
pub fn delete(stem: &str) -> std::io::Result<()> {
    let Some(path) = list()
        .into_iter()
        .find(|e| e.stem == stem && e.origin.own())
        .and_then(|e| e.path)
    else {
        return Ok(());
    };
    std::fs::remove_file(path)?;
    if chosen() == stem {
        choose("plain")?; // text-check: not for people (a file name)
    }
    Ok(())
}

/// Add a theme from a file chosen anywhere: checked, then copied into the person's own folder
/// with its text as it was, so settings this version does not know are kept. Returns its file
/// name without the ending, and how many settings could not be read.
pub fn add(file: &Path) -> Result<(String, usize), Failed> {
    let meta = std::fs::metadata(file).map_err(Failed::Io)?;
    if meta.len() > MAX_FILE as u64 {
        return Err(Failed::TooLarge);
    }
    let text = std::fs::read_to_string(file).map_err(|_| Failed::NotTheme)?;
    let mut doc = text
        .parse::<toml_edit::DocumentMut>()
        .map_err(|_| Failed::NotTheme)?;
    // Read on Plain: an added file is untrusted, and its base may not be on this device.
    let (theme, problems) = theme::parse(&text, &Theme::plain());
    let base_found = doc
        .get("base")
        .and_then(toml_edit::Item::as_str)
        .is_none_or(|b| b == "plain" || list().iter().any(|e| e.stem == b));
    if !base_found {
        doc.remove("base");
    }
    let name = free_name(&theme.name, None);
    if name != theme.name || doc.get("name").is_none() {
        doc["name"] = toml_edit::value(name.clone());
    }
    let own = own_dir().ok_or(Failed::NoFolder)?;
    std::fs::create_dir_all(&own).map_err(Failed::Io)?;
    let taken: Vec<String> = list().into_iter().map(|e| e.stem).collect();
    let from_file = file
        .file_stem()
        .and_then(|s| s.to_str())
        .map_or_else(|| stem_for(&name), stem_for);
    let stem = unique(&from_file, &taken, "-");
    write(&own.join(format!("{stem}.{SHARED}")), &doc.to_string()).map_err(Failed::Io)?;
    Ok((stem, problems.len()))
}

/// Share a theme as one `.koretheme` file in the home folder, where it can be copied off the
/// device. Returns the file written.
pub fn share(entry: &Entry) -> Result<PathBuf, Failed> {
    let home = std::env::var_os("HOME")
        .map(PathBuf::from)
        .ok_or(Failed::NoFolder)?;
    let old = entry
        .path
        .as_deref()
        .and_then(|p| std::fs::read_to_string(p).ok());
    let stem = stem_for(&entry.theme.name);
    let mut path = home.join(format!("{stem}.{SHARED}"));
    let mut n = 2;
    while path.exists() && n < 1000 {
        path = home.join(format!("{stem}-{n}.{SHARED}")); // text-check: not for people (a file name)
        n += 1;
    }
    write(&path, &to_file(&entry.theme, old.as_deref())).map_err(Failed::Io)?;
    Ok(path)
}

/// Write beside the file and rename over it, so a half-written theme is never read.
fn write(path: &Path, text: &str) -> std::io::Result<()> {
    let tmp = path.with_extension("new"); // text-check: not for people (a file name ending)
    std::fs::write(&tmp, text)?;
    std::fs::rename(&tmp, path)
}

/// A theme as a file (docs/11, "File format"): every setting written out on Plain, so it looks
/// the same on any device. Settings in `old` that this version does not know are kept.
pub fn to_file(t: &Theme, old: Option<&str>) -> String {
    use toml_edit::{Array, DocumentMut, Item, Table, value};
    let mut doc = DocumentMut::new();
    doc["name"] = value(t.name.clone());
    doc["base"] = value("plain"); // text-check: not for people (a file name)
    let mut color = Table::new();
    let c = t.colors;
    for (k, v) in [
        ("background", c.background),
        ("text", c.text),
        ("accent", c.accent),
        ("on_accent", c.on_accent),
        ("selected", c.selected),
        ("border", c.border),
    ] {
        color[k] = value(v.hex());
    }
    let mut mono = Table::new();
    let m = t.mono;
    for (k, v) in [
        ("background", m.background),
        ("text", m.text),
        ("accent", m.accent),
        ("on_accent", m.on_accent),
        ("selected", m.selected),
        ("border", m.border),
    ] {
        if let Some(v) = v {
            mono[k] = value(v.hex());
        }
    }
    color["mono"] = Item::Table(mono);
    doc["color"] = Item::Table(color);
    let mut controls = Table::new();
    controls["on"] = value(t.control_on.hex());
    for (control, rgb) in &t.controls {
        controls[control.name()] = value(rgb.hex());
    }
    doc["controls"] = Item::Table(controls);
    let mut corners = Table::new();
    corners["style"] = value(t.corners.word());
    corners["size_mm"] = value(t.corner_mm);
    doc["corners"] = Item::Table(corners);
    let mut border = Table::new();
    border["style"] = value(t.border.word());
    border["width_mm"] = value(t.border_mm);
    let p = t.border_places;
    for (k, v) in [
        ("buttons", p.buttons),
        ("rows", p.rows),
        ("tiles", p.tiles),
        ("panels", p.panels),
    ] {
        border[k] = value(v.word());
    }
    doc["border"] = Item::Table(border);
    let mut shading = Table::new();
    shading["amount"] = value(t.shading.word());
    shading["kind"] = value(t.shade_kind.word());
    let mut places = Array::new();
    let s = t.shade_places;
    for (on, word) in [
        (s.selected, "selected"),
        (s.panels, "panels"),
        (s.title, "title"),
        (s.buttons, "buttons"),
    ] {
        if on {
            places.push(word);
        }
    }
    shading["where"] = value(places);
    doc["shading"] = Item::Table(shading);
    let mut one = |section: &str, key: &str, v: toml_edit::Value| {
        let mut table = Table::new();
        table[key] = Item::Value(v);
        doc[section] = Item::Table(table);
    };
    one("depth", "shadow", t.shadow.word().into());
    one("dividers", "style", t.divider.word().into());
    one("lists", "rows", t.rows.word().into());
    one("spacing", "density", t.density.word().into());
    one("icons", "theme", t.icons.as_str().into());
    let mut text = Table::new();
    if let Some(f) = &t.font {
        text["font"] = value(f.clone());
    }
    text["bold_headings"] = value(t.bold_headings);
    doc["text"] = Item::Table(text);
    if let Some(old) = old.and_then(|o| o.parse::<DocumentMut>().ok()) {
        keep_unknown(&mut doc, old.as_table());
    }
    let mut out = String::from("# Kore Ink theme (docs/11).\n"); // text-check: not for people (a file comment)
    out.push_str(&doc.to_string());
    out
}

/// Copy what `old` has and `doc` lacks, so a setting this version does not know is kept.
fn keep_unknown(doc: &mut toml_edit::DocumentMut, old: &toml_edit::Table) {
    for (key, item) in old {
        if key == "base" {
            continue;
        }
        match (doc.get_mut(key), item) {
            (None, _) => {
                doc[key] = item.clone();
            }
            (Some(toml_edit::Item::Table(new)), toml_edit::Item::Table(old)) => {
                for (k, v) in old {
                    // A font taken off in the editor stays off.
                    let cleared = key == "text" && k == "font";
                    if !cleared && !new.contains_key(k) {
                        new[k] = v.clone();
                    }
                }
            }
            _ => {}
        }
    }
}

/// Corner choices in the editor, as in `ThemeEditor.png`: Square, Round and Rounder.
pub const CORNERS: [(Corners, f64); 3] = [
    (Corners::Square, 0.0),
    (Corners::Rounded, 1.5),
    (Corners::Rounded, 3.0),
];

/// Border choices in the editor: Thin, Medium and Thick, in millimetres.
pub const BORDERS: [f64; 3] = [0.25, 0.4, 0.6];

/// Shading choices in the editor.
pub const SHADING: [Amount; 4] = [Amount::None, Amount::Light, Amount::Medium, Amount::Heavy];

/// Spacing choices in the editor.
pub const SPACING: [Density; 3] = [Density::Compact, Density::Normal, Density::Roomy];

/// Colors offered for a control, known to work on e-ink (docs/11): Signal's six, gray and white.
pub const SWATCHES: [Rgb; 8] = [
    Rgb([0x7c, 0xcf, 0x9a]),
    Rgb([0x84, 0xb8, 0xf4]),
    Rgb([0xc3, 0xb2, 0xef]),
    Rgb([0xf3, 0xa6, 0xcd]),
    Rgb([0xf9, 0xab, 0x66]),
    Rgb([0xf8, 0xd2, 0x33]),
    Rgb([0xcc, 0xcc, 0xcc]),
    Rgb([0xff, 0xff, 0xff]),
];

/// The controls the editor offers, as in `ThemeEditor.png`.
pub const EDITED: [Control; 6] = [
    Control::Wifi,
    Control::Bluetooth,
    Control::Airplane,
    Control::Color,
    Control::Dark,
    Control::Fast,
];

/// Which corner choice `t` is nearest.
pub fn corner_choice(t: &Theme) -> usize {
    if t.corners != Corners::Rounded || t.corner_mm < 0.75 {
        0
    } else if t.corner_mm < 2.25 {
        1
    } else {
        2
    }
}

/// Which border choice `t` is nearest.
pub fn border_choice(t: &Theme) -> usize {
    BORDERS
        .iter()
        .enumerate()
        .min_by(|a, b| {
            (a.1 - t.border_mm)
                .abs()
                .total_cmp(&(b.1 - t.border_mm).abs())
        })
        .map_or(0, |(i, _)| i)
}

/// Set the corners to choice `i`.
pub fn set_corners(t: &mut Theme, i: usize) {
    if let Some((style, mm)) = CORNERS.get(i) {
        t.corners = *style;
        t.corner_mm = *mm;
    }
}

/// Set the borders to choice `i`. A theme with no border gets a solid one.
pub fn set_borders(t: &mut Theme, i: usize) {
    if let Some(mm) = BORDERS.get(i) {
        t.border_mm = *mm;
        if t.border == BorderStyle::None {
            t.border = BorderStyle::Solid;
        }
    }
}

/// Set the shading amount. Shading with nowhere to go shades selected items and the title row.
pub fn set_shading(t: &mut Theme, amount: Amount) {
    t.shading = amount;
    let p = t.shade_places;
    if amount != Amount::None && !(p.selected || p.panels || p.title || p.buttons) {
        t.shade_places.selected = true;
        t.shade_places.title = true;
    }
}

/// True when `t` draws a pattern that this version shows as flat shading (D94).
pub fn pattern(t: &Theme) -> bool {
    t.shading != Amount::None && t.shade_kind != ShadeKind::Flat
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]
    use super::*;

    fn shipped() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../themes")
    }

    #[test]
    fn included_themes_read_with_no_problems() {
        let dir = shipped();
        for stem in INCLUDED {
            let text = std::fs::read_to_string(dir.join(format!("{stem}.toml"))).unwrap();
            let (_, problems) = theme::parse(&text, &Theme::plain());
            assert_eq!(problems, vec![], "{stem}");
            assert!(
                theme::load(stem, std::slice::from_ref(&dir)).found,
                "{stem}"
            );
        }
        let list = list_in(&[dir], None);
        let names: Vec<&str> = list.iter().map(|e| e.theme.name.as_str()).collect();
        assert_eq!(
            names,
            [
                "Plain", "Soft", "Print", "Bold", "Signal", "Harbor", "Garden"
            ]
        );
        let color: Vec<&str> = list
            .iter()
            .filter(|e| e.origin == Origin::IncludedColor)
            .map(|e| e.stem.as_str())
            .collect();
        assert_eq!(color, ["signal", "harbor", "garden"]);
        assert!(list.iter().all(|e| e.problems == 0));
    }

    #[test]
    fn signal_has_the_documented_colors() {
        let t = theme::load("signal", &[shipped()]).theme;
        let hex: Vec<String> = EDITED.iter().map(|c| t.control(*c).hex()).collect();
        assert_eq!(
            hex,
            [
                "#7ccf9a", "#84b8f4", "#f9ab66", "#f3a6cd", "#c3b2ef", "#f8d233"
            ]
        );
    }

    #[test]
    fn included_themes_stay_readable() {
        use theme::{Monitor, Screen, Seen as _, tokens};
        for stem in INCLUDED {
            let t = theme::load(stem, &[shipped()]).theme;
            for dark in [false, true] {
                for mono in [false, true] {
                    let screen = Screen {
                        px_per_mm: 4.9,
                        text_scale: 1.0,
                        dark,
                        mono,
                        two_levels: false,
                    };
                    let k = tokens(&t, &screen, &Monitor);
                    assert!(
                        k.corrected.is_empty(),
                        "{stem} {dark} {mono}: {:?}",
                        k.corrected
                    );
                    for (control, (fill, text)) in &k.controls {
                        let c = theme::contrast(Monitor.luminance(*fill), Monitor.luminance(*text));
                        assert!(c >= 4.5, "{stem} {control:?} {c}");
                    }
                }
            }
        }
    }

    #[test]
    fn a_theme_written_out_reads_back_the_same() {
        for stem in INCLUDED {
            let t = theme::load(stem, &[shipped()]).theme;
            let text = to_file(&t, None);
            let (back, problems) = theme::parse(&text, &Theme::plain());
            assert_eq!(problems, vec![], "{stem}\n{text}");
            assert_eq!(back, t, "{stem}");
        }
    }

    #[test]
    fn unknown_settings_are_kept_when_saved_again() {
        let old =
            "name = \"Mine\"\nglow = 3\n[corners]\nstyle = \"cut\"\nwave = true\n[future]\nx = 1\n";
        let (t, _) = theme::parse(old, &Theme::plain());
        let text = to_file(&t, Some(old));
        assert!(text.contains("glow = 3"), "{text}");
        assert!(text.contains("wave = true"), "{text}");
        assert!(text.contains("[future]"), "{text}");
        let (back, _) = theme::parse(&text, &Theme::plain());
        assert_eq!(back.corners, Corners::Cut);
    }

    #[test]
    fn names_and_file_names() {
        assert_eq!(stem_for("Evening desk"), "evening-desk");
        assert_eq!(stem_for("  ../../etc  "), "etc");
        assert_eq!(stem_for("ערב"), "ערב");
        assert_eq!(stem_for("!!!"), "theme");
        let taken = vec!["Soft".to_owned(), "Soft 2".to_owned()];
        assert_eq!(unique("soft", &taken, " "), "soft 3");
        assert_eq!(unique("Mine", &taken, " "), "Mine");
    }

    #[test]
    fn own_themes_are_listed_after_the_included_and_cannot_replace_them() {
        let own = std::env::temp_dir().join(format!("koreink-own-{}", std::process::id()));
        std::fs::create_dir_all(&own).unwrap();
        std::fs::write(own.join("soft.toml"), "name = \"Fake Soft\"\n").unwrap();
        std::fs::write(own.join("evening.toml"), "name = \"Evening desk\"\n").unwrap();
        std::fs::write(own.join("from-sam.koretheme"), "name = \"From Sam\"\n").unwrap();
        std::fs::write(own.join("bad name.koretheme"), "name = \"Bad\"\n").unwrap();
        let list = list_in(&[own.clone(), shipped()], Some(&own));
        let names: Vec<(&str, Origin)> = list
            .iter()
            .map(|e| (e.theme.name.as_str(), e.origin))
            .collect();
        assert_eq!(names[1], ("Soft", Origin::Included));
        assert_eq!(names[7], ("Evening desk", Origin::Made));
        assert_eq!(names[8], ("From Sam", Origin::Added));
        assert_eq!(names.len(), 9);
        std::fs::remove_dir_all(own).unwrap();
    }

    #[test]
    fn editor_choices() {
        let mut t = Theme::plain();
        assert_eq!(corner_choice(&t), 1);
        assert_eq!(border_choice(&t), 0);
        set_corners(&mut t, 2);
        assert_eq!((t.corners, t.corner_mm), (Corners::Rounded, 3.0));
        set_borders(&mut t, 2);
        assert_eq!(border_choice(&t), 2);
        set_shading(&mut t, Amount::Light);
        assert!(t.shade_places.selected && t.shade_places.title);
        t.border = BorderStyle::None;
        set_borders(&mut t, 1);
        assert_eq!(t.border, BorderStyle::Solid);
    }
}
