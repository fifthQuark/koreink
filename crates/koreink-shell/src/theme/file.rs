// SPDX-License-Identifier: MIT OR Apache-2.0
//! Theme files (docs/11, "File format"): what a theme can set, Plain, and reading a file.

use std::collections::BTreeMap;

/// Largest theme file read, in bytes. Added themes are untrusted (docs/11).
pub const MAX_FILE: usize = 64 * 1024;

/// Longest name, font or icon theme accepted, in characters.
const MAX_NAME: usize = 64;

/// An sRGB color, `#rrggbb` in files.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rgb(pub [u8; 3]);

impl Rgb {
    /// Black.
    pub const BLACK: Rgb = Rgb([0, 0, 0]);
    /// White.
    pub const WHITE: Rgb = Rgb([255, 255, 255]);

    /// Read `#rrggbb`.
    pub fn parse(text: &str) -> Option<Rgb> {
        let hex = text.strip_prefix('#')?;
        if hex.len() != 6 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
            return None;
        }
        let byte = |i: usize| {
            hex.get(i..i + 2)
                .and_then(|h| u8::from_str_radix(h, 16).ok())
        };
        Some(Rgb([byte(0)?, byte(2)?, byte(4)?]))
    }

    /// `#rrggbb`.
    pub fn hex(self) -> String {
        let [r, g, b] = self.0;
        format!("#{r:02x}{g:02x}{b:02x}")
    }
}

/// The six theme colors (docs/11, "Color").
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Colors {
    /// Page background.
    pub background: Rgb,
    /// Text and icons.
    pub text: Rgb,
    /// Marks the selected item, always with a bold label or a thick border.
    pub accent: Rgb,
    /// Text on the accent.
    pub on_accent: Rgb,
    /// Fill of a selected item when the theme shades selected items.
    pub selected: Rgb,
    /// Borders and lines.
    pub border: Rgb,
}

/// The same six colors, each one optional: the separate set for black-and-white (`[color.mono]`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct MonoColors {
    /// See [`Colors::background`].
    pub background: Option<Rgb>,
    /// See [`Colors::text`].
    pub text: Option<Rgb>,
    /// See [`Colors::accent`].
    pub accent: Option<Rgb>,
    /// See [`Colors::on_accent`].
    pub on_accent: Option<Rgb>,
    /// See [`Colors::selected`].
    pub selected: Option<Rgb>,
    /// See [`Colors::border`].
    pub border: Option<Rgb>,
}

/// Controls that may have their own color (docs/11, "Control colors").
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Control {
    /// Wi-Fi tile.
    Wifi,
    /// Bluetooth tile.
    Bluetooth,
    /// Airplane mode tile.
    Airplane,
    /// Color tile.
    Color,
    /// Dark mode tile.
    Dark,
    /// Fast mode tile.
    Fast,
    /// Front light slider.
    FrontLight,
    /// Warmth slider.
    Warmth,
}

impl Control {
    /// Every control, in file order.
    pub const ALL: [Control; 8] = [
        Control::Wifi,
        Control::Bluetooth,
        Control::Airplane,
        Control::Color,
        Control::Dark,
        Control::Fast,
        Control::FrontLight,
        Control::Warmth,
    ];

    /// Name in theme files, stylesheet classes and `theme.json`.
    pub fn name(self) -> &'static str {
        match self {
            Control::Wifi => "wifi",
            Control::Bluetooth => "bluetooth",
            Control::Airplane => "airplane",
            Control::Color => "color",
            Control::Dark => "dark",
            Control::Fast => "fast",
            Control::FrontLight => "front_light",
            Control::Warmth => "warmth",
        }
    }

    fn from_name(name: &str) -> Option<Control> {
        Control::ALL.into_iter().find(|c| c.name() == name)
    }
}

macro_rules! words {
    ($(#[$doc:meta])* $name:ident { $($(#[$vdoc:meta])* $variant:ident = $word:literal),+ $(,)? }) => {
        $(#[$doc])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq)]
        pub enum $name { $($(#[$vdoc])* $variant),+ }
        impl $name {
            /// The word used in theme files and `theme.json`.
            pub fn word(self) -> &'static str {
                match self { $($name::$variant => $word),+ }
            }
            fn from_word(word: &str) -> Option<$name> {
                match word { $($word => Some($name::$variant),)+ _ => None }
            }
        }
    };
}

words!(
    /// Corner style.
    Corners { /** Square. */ Square = "square", /** Rounded. */ Rounded = "rounded", /** Cut. */ Cut = "cut" }
);
words!(
    /// Border style.
    BorderStyle {
        /** One line. */ Solid = "solid",
        /** Two lines. */ Double = "double",
        /** Dashes. */ Dashed = "dashed",
        /** No border. */ None = "none",
    }
);
words!(
    /// Which sides of a thing have a border.
    Sides { /** All sides. */ All = "all", /** Bottom only. */ Bottom = "bottom", /** None. */ None = "none" }
);
words!(
    /// How much shading.
    Amount {
        /** No shading. */ None = "none",
        /** Light. */ Light = "light",
        /** Medium. */ Medium = "medium",
        /** Heavy. */ Heavy = "heavy",
    }
);
words!(
    /// How shading is drawn.
    ShadeKind {
        /** One real gray level of the panel. */ Flat = "flat",
        /** A dot pattern. */ Dots = "dots",
        /** A line pattern. */ Lines = "lines",
        /** A hatch pattern. */ Hatch = "hatch",
    }
);
words!(
    /// Shadow under raised things.
    Shadow { /** None. */ None = "none", /** A solid offset block, no blur. */ Hard = "hard" }
);
words!(
    /// Dividers between rows.
    Divider { /** A line. */ Line = "line", /** A dotted line. */ Dotted = "dotted", /** Space only. */ Space = "space" }
);
words!(
    /// How lists are drawn.
    Rows { /** Grouped in a bordered box. */ Panel = "panel", /** Lines only. */ Open = "open" }
);
words!(
    /// Spacing.
    Density { /** Less space. */ Compact = "compact", /** Normal. */ Normal = "normal", /** More space. */ Roomy = "roomy" }
);

/// Where borders go, set separately for four kinds of thing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BorderPlaces {
    /// Buttons.
    pub buttons: Sides,
    /// List rows.
    pub rows: Sides,
    /// Tiles.
    pub tiles: Sides,
    /// Panels, such as list groups.
    pub panels: Sides,
}

/// Where shading is used.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ShadePlaces {
    /// Selected items.
    pub selected: bool,
    /// Panels.
    pub panels: bool,
    /// The title row.
    pub title: bool,
    /// Buttons.
    pub buttons: bool,
}

/// Everything a theme sets (docs/11, "What a theme can set").
#[derive(Debug, Clone, PartialEq)]
pub struct Theme {
    /// Name shown on the Theme page. Data, so not translated.
    pub name: String,
    /// Colors.
    pub colors: Colors,
    /// The separate set for black-and-white panels and color off.
    pub mono: MonoColors,
    /// Color of a control when it is on, for any control without its own.
    pub control_on: Rgb,
    /// Controls with their own color.
    pub controls: BTreeMap<Control, Rgb>,
    /// Corner style.
    pub corners: Corners,
    /// Corner size, 0 to 4 mm.
    pub corner_mm: f64,
    /// Border style.
    pub border: BorderStyle,
    /// Border width, 0.15 to 1 mm. Never under 2 pixels when drawn.
    pub border_mm: f64,
    /// Where borders go.
    pub border_places: BorderPlaces,
    /// Shading amount.
    pub shading: Amount,
    /// Shading kind.
    pub shade_kind: ShadeKind,
    /// Where shading goes.
    pub shade_places: ShadePlaces,
    /// Shadow.
    pub shadow: Shadow,
    /// Dividers.
    pub divider: Divider,
    /// Lists.
    pub rows: Rows,
    /// Font family. `None` is the system font. A font chosen in Settings wins.
    pub font: Option<String>,
    /// Bold headings.
    pub bold_headings: bool,
    /// Spacing.
    pub density: Density,
    /// Icon theme.
    pub icons: String,
}

impl Theme {
    /// Plain, the default theme and the base of every other (docs/10 "Sizes" and "Color").
    pub fn plain() -> Theme {
        Theme {
            name: "Plain".into(),
            colors: Colors {
                background: Rgb::WHITE,
                text: Rgb::BLACK,
                accent: Rgb([0x1f, 0x3a, 0x5f]),
                on_accent: Rgb::WHITE,
                selected: Rgb([0xcc, 0xcc, 0xcc]),
                border: Rgb::BLACK,
            },
            mono: MonoColors {
                accent: Some(Rgb::BLACK),
                ..MonoColors::default()
            },
            control_on: Rgb([0xcc, 0xcc, 0xcc]),
            controls: BTreeMap::new(),
            corners: Corners::Rounded,
            corner_mm: 1.5,
            border: BorderStyle::Solid,
            border_mm: 0.25,
            border_places: BorderPlaces {
                buttons: Sides::All,
                rows: Sides::None,
                tiles: Sides::All,
                panels: Sides::All,
            },
            shading: Amount::None,
            shade_kind: ShadeKind::Flat,
            shade_places: ShadePlaces::default(),
            shadow: Shadow::None,
            divider: Divider::Line,
            rows: Rows::Panel,
            font: None,
            bold_headings: true,
            density: Density::Normal,
            icons: "Phosphor".into(),
        }
    }

    /// The color a control shows when on.
    pub fn control(&self, control: Control) -> Rgb {
        self.controls
            .get(&control)
            .copied()
            .unwrap_or(self.control_on)
    }
}

/// What was wrong with one line of a theme file. The line keeps its base theme's value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Problem {
    /// Line number, from 1. 0 when the whole file is unreadable.
    pub line: usize,
    /// The setting, such as `corners.size_mm`. Empty when the whole file is unreadable.
    pub key: String,
    /// What was wrong.
    pub kind: ProblemKind,
}

/// Kinds of [`Problem`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProblemKind {
    /// The file is over [`MAX_FILE`] bytes.
    TooLarge,
    /// The file is not TOML.
    NotToml,
    /// The value has the wrong form or is out of range.
    BadValue,
    /// The setting is not known. It is ignored, and kept when the file is saved again.
    Unknown,
}

/// Read a theme file. Missing values come from `base`, and so do values with problems.
pub fn parse(text: &str, base: &Theme) -> (Theme, Vec<Problem>) {
    let mut reader = Reader {
        text,
        theme: base.clone(),
        problems: Vec::new(),
    };
    if text.len() > MAX_FILE {
        reader.whole(ProblemKind::TooLarge);
        return (reader.theme, reader.problems);
    }
    let Ok(doc) = toml_edit::Document::parse(text) else {
        reader.whole(ProblemKind::NotToml);
        return (reader.theme, reader.problems);
    };
    reader.read(doc.as_table());
    (reader.theme, reader.problems)
}

struct Reader<'a> {
    text: &'a str,
    theme: Theme,
    problems: Vec<Problem>,
}

impl Reader<'_> {
    fn whole(&mut self, kind: ProblemKind) {
        self.problems.push(Problem {
            line: 0,
            key: String::new(),
            kind,
        });
    }

    fn problem(&mut self, item: &toml_edit::Item, key: &str, kind: ProblemKind) {
        let line = item
            .span()
            .and_then(|s| self.text.get(..s.start))
            .map_or(0, |before| before.matches('\n').count() + 1);
        self.problems.push(Problem {
            line,
            key: key.to_owned(),
            kind,
        });
    }

    fn read(&mut self, root: &toml_edit::Table) {
        for (key, item) in root.iter() {
            match (key, item) {
                ("name", _) => {
                    if let Some(name) = item.as_str().and_then(safe_name) {
                        self.theme.name = name;
                    } else {
                        self.problem(item, key, ProblemKind::BadValue);
                    }
                }
                // The base is chosen by whoever calls `parse`; the line is only checked here.
                ("base", _) => {
                    if item.as_str().and_then(safe_name).is_none() {
                        self.problem(item, key, ProblemKind::BadValue);
                    }
                }
                ("color", toml_edit::Item::Table(t)) => self.colors(t),
                ("controls", toml_edit::Item::Table(t)) => self.controls(t),
                ("corners", toml_edit::Item::Table(t)) => self.corners(t),
                ("border", toml_edit::Item::Table(t)) => self.border(t),
                ("shading", toml_edit::Item::Table(t)) => self.shading(t),
                ("depth", toml_edit::Item::Table(t)) => self.section(t, "depth", Self::depth),
                ("dividers", toml_edit::Item::Table(t)) => {
                    self.section(t, "dividers", Self::dividers);
                }
                ("lists", toml_edit::Item::Table(t)) => self.section(t, "lists", Self::lists),
                ("text", toml_edit::Item::Table(t)) => self.section(t, "text", Self::text_line),
                ("spacing", toml_edit::Item::Table(t)) => {
                    self.section(t, "spacing", Self::spacing);
                }
                ("icons", toml_edit::Item::Table(t)) => self.section(t, "icons", Self::icons),
                _ => self.problem(item, key, ProblemKind::Unknown),
            }
        }
    }

    /// Read each line of a simple section with `line`, which returns false for a bad value.
    fn section(
        &mut self,
        table: &toml_edit::Table,
        name: &str,
        line: fn(&mut Self, &str, &toml_edit::Item) -> Option<bool>,
    ) {
        for (key, item) in table.iter() {
            let full = format!("{name}.{key}"); // text-check: not for people (settings file key)
            match line(self, key, item) {
                Some(true) => {}
                Some(false) => self.problem(item, &full, ProblemKind::BadValue),
                None => self.problem(item, &full, ProblemKind::Unknown),
            }
        }
    }

    fn colors(&mut self, table: &toml_edit::Table) {
        for (key, item) in table.iter() {
            let full = format!("color.{key}"); // text-check: not for people (settings file key)
            if key == "mono" {
                if let toml_edit::Item::Table(mono) = item {
                    self.mono_colors(mono);
                } else {
                    self.problem(item, &full, ProblemKind::BadValue);
                }
                continue;
            }
            let Some(slot) = color_slot(&mut self.theme.colors, key) else {
                self.problem(item, &full, ProblemKind::Unknown);
                continue;
            };
            match item.as_str().and_then(Rgb::parse) {
                Some(c) => *slot = c,
                None => self.problem(item, &full, ProblemKind::BadValue),
            }
        }
    }

    fn mono_colors(&mut self, table: &toml_edit::Table) {
        for (key, item) in table.iter() {
            let full = format!("color.mono.{key}"); // text-check: not for people (settings file key)
            let mono = &mut self.theme.mono;
            let slot = match key {
                "background" => &mut mono.background,
                "text" => &mut mono.text,
                "accent" => &mut mono.accent,
                "on_accent" => &mut mono.on_accent,
                "selected" => &mut mono.selected,
                "border" => &mut mono.border,
                _ => {
                    self.problem(item, &full, ProblemKind::Unknown);
                    continue;
                }
            };
            match item.as_str().and_then(Rgb::parse) {
                Some(c) => *slot = Some(c),
                None => self.problem(item, &full, ProblemKind::BadValue),
            }
        }
    }

    fn controls(&mut self, table: &toml_edit::Table) {
        for (key, item) in table.iter() {
            let full = format!("controls.{key}"); // text-check: not for people (settings file key)
            let Some(c) = item.as_str().and_then(Rgb::parse) else {
                let kind = if key == "on" || Control::from_name(key).is_some() {
                    ProblemKind::BadValue
                } else {
                    ProblemKind::Unknown
                };
                self.problem(item, &full, kind);
                continue;
            };
            if key == "on" {
                self.theme.control_on = c;
            } else if let Some(control) = Control::from_name(key) {
                self.theme.controls.insert(control, c);
            } else {
                self.problem(item, &full, ProblemKind::Unknown);
            }
        }
    }

    fn corners(&mut self, table: &toml_edit::Table) {
        self.section(table, "corners", |r, key, item| match key {
            "style" => Some(set(&mut r.theme.corners, word(item, Corners::from_word))),
            "size_mm" => Some(set(&mut r.theme.corner_mm, mm(item, 0.0, 4.0))),
            _ => None,
        });
    }

    fn border(&mut self, table: &toml_edit::Table) {
        self.section(table, "border", |r, key, item| {
            let places = &mut r.theme.border_places;
            match key {
                "style" => Some(set(&mut r.theme.border, word(item, BorderStyle::from_word))),
                "width_mm" => Some(set(&mut r.theme.border_mm, mm(item, 0.15, 1.0))),
                "buttons" => Some(set(&mut places.buttons, word(item, Sides::from_word))),
                "rows" => Some(set(&mut places.rows, word(item, Sides::from_word))),
                "tiles" => Some(set(&mut places.tiles, word(item, Sides::from_word))),
                "panels" => Some(set(&mut places.panels, word(item, Sides::from_word))),
                _ => None,
            }
        });
    }

    fn shading(&mut self, table: &toml_edit::Table) {
        self.section(table, "shading", |r, key, item| match key {
            "amount" => Some(set(&mut r.theme.shading, word(item, Amount::from_word))),
            "kind" => Some(set(
                &mut r.theme.shade_kind,
                word(item, ShadeKind::from_word),
            )),
            "where" => Some(set(&mut r.theme.shade_places, shade_places(item))),
            _ => None,
        });
    }

    fn depth(&mut self, key: &str, item: &toml_edit::Item) -> Option<bool> {
        (key == "shadow").then(|| set(&mut self.theme.shadow, word(item, Shadow::from_word)))
    }

    fn dividers(&mut self, key: &str, item: &toml_edit::Item) -> Option<bool> {
        (key == "style").then(|| set(&mut self.theme.divider, word(item, Divider::from_word)))
    }

    fn lists(&mut self, key: &str, item: &toml_edit::Item) -> Option<bool> {
        (key == "rows").then(|| set(&mut self.theme.rows, word(item, Rows::from_word)))
    }

    fn text_line(&mut self, key: &str, item: &toml_edit::Item) -> Option<bool> {
        match key {
            "font" => Some(set(
                &mut self.theme.font,
                item.as_str().and_then(safe_name).map(Some),
            )),
            "bold_headings" => Some(set(&mut self.theme.bold_headings, item.as_bool())),
            _ => None,
        }
    }

    fn spacing(&mut self, key: &str, item: &toml_edit::Item) -> Option<bool> {
        (key == "density").then(|| set(&mut self.theme.density, word(item, Density::from_word)))
    }

    fn icons(&mut self, key: &str, item: &toml_edit::Item) -> Option<bool> {
        (key == "theme").then(|| set(&mut self.theme.icons, item.as_str().and_then(safe_name)))
    }
}

fn set<T>(slot: &mut T, value: Option<T>) -> bool {
    match value {
        Some(v) => {
            *slot = v;
            true
        }
        None => false,
    }
}

fn word<T>(item: &toml_edit::Item, from: fn(&str) -> Option<T>) -> Option<T> {
    item.as_str().and_then(from)
}

fn mm(item: &toml_edit::Item, low: f64, high: f64) -> Option<f64> {
    let v = item.as_float().or_else(|| {
        item.as_integer()
            .and_then(|i| i32::try_from(i).ok().map(f64::from))
    })?;
    (low..=high).contains(&v).then_some(v)
}

fn shade_places(item: &toml_edit::Item) -> Option<ShadePlaces> {
    let mut places = ShadePlaces::default();
    for v in item.as_array()? {
        match v.as_str()? {
            "selected" => places.selected = true,
            "panels" => places.panels = true,
            "title" => places.title = true,
            "buttons" => places.buttons = true,
            _ => return None,
        }
    }
    Some(places)
}

fn color_slot<'a>(colors: &'a mut Colors, key: &str) -> Option<&'a mut Rgb> {
    match key {
        "background" => Some(&mut colors.background),
        "text" => Some(&mut colors.text),
        "accent" => Some(&mut colors.accent),
        "on_accent" => Some(&mut colors.on_accent),
        "selected" => Some(&mut colors.selected),
        "border" => Some(&mut colors.border),
        _ => None,
    }
}

/// A name, font or icon theme: short, one line, and nothing that could be a path, an address or
/// a stylesheet (docs/11: "no paths, addresses or scripts").
pub fn safe_name(text: &str) -> Option<String> {
    let ok = !text.trim().is_empty()
        && text.chars().count() <= MAX_NAME
        && !text.contains("..")
        && text.chars().all(|c| {
            !c.is_control()
                && !matches!(
                    c,
                    '/' | '\\' | ':' | ';' | '{' | '}' | '"' | '\'' | '<' | '>' | '@'
                )
        });
    ok.then(|| text.trim().to_owned())
}
