// SPDX-License-Identifier: MIT OR Apache-2.0
//! Settings > Text and size: Kore Ink's own font, bold and text size, and the font for books and
//! articles (docs/15, "Fonts"), and the size of everything (docs/10). Kept in `shell.toml` beside
//! the other settings.

use std::path::Path;

/// Fonts for Kore Ink, in the order offered, when installed. The first is the default.
pub const UI_FONTS: [&str; 6] = [
    "Atkinson Hyperlegible",
    "OpenDyslexic",
    "Lexend",
    "Noto Sans",
    // Serif fonts that come with the distributions' own font packages (D80).
    "Noto Serif",
    "DejaVu Serif",
];

/// Fonts for books and articles, in the order offered, when installed. The first is the default.
pub const BOOK_FONTS: [&str; 9] = [
    "Literata",
    "Bitter",
    "Merriweather",
    "Source Serif 4",
    // Serif fonts that come with the distributions' own font packages, so a serif is offered
    // even where none of the above is installed (D80).
    "Noto Serif",
    "DejaVu Serif",
    "Atkinson Hyperlegible",
    "OpenDyslexic",
    "Lexend",
];

/// What a font in the lists is for, shown beside its name (docs/15, "Easier fonts").
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Note {
    /// Atkinson Hyperlegible.
    Clear,
    /// OpenDyslexic.
    Dyslexia,
    /// Lexend.
    Easier,
    /// Noto Sans.
    Languages,
}

/// The note shown beside `font`, if any.
pub fn note(font: &str) -> Option<Note> {
    match font {
        "Atkinson Hyperlegible" => Some(Note::Clear),
        "OpenDyslexic" => Some(Note::Dyslexia),
        "Lexend" => Some(Note::Easier),
        "Noto Sans" => Some(Note::Languages),
        _ => None,
    }
}

/// Text at Normal, as a share of the designed size (D80).
pub const NORMAL_TEXT: f64 = 0.9;

/// The size of everything at Normal, as a share of the designed size (D80).
pub const NORMAL_EVERYTHING: f64 = 0.9;

/// Where the text size is kept. Not `text_size`, which held the sizes before Normal became 90%,
/// so an old Small is not read as the new, smaller one (D80).
const TEXT_SIZE_KEY: &str = "ui_text_size";
/// Where the size of everything is kept, for the same reason not `size`.
const SIZE_KEY: &str = "everything_size";

/// Kore Ink's text size, apart from the size of everything (docs/10). Normal is 90% of the
/// designed size (D80); the others step down and up from it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TextSize {
    /// 80% of Normal.
    Smallest,
    /// 90% of Normal.
    Small,
    /// 90% of the designed size.
    #[default]
    Normal,
    /// 115%.
    Large,
    /// 130%.
    Larger,
}

impl TextSize {
    /// Every size, smallest first.
    pub const ALL: [TextSize; 5] = [
        TextSize::Smallest,
        TextSize::Small,
        TextSize::Normal,
        TextSize::Large,
        TextSize::Larger,
    ];

    /// How much larger than the designed size.
    pub fn scale(self) -> f64 {
        let of_normal = match self {
            TextSize::Smallest => 0.8,
            TextSize::Small => 0.9,
            TextSize::Normal => 1.0,
            TextSize::Large => 1.15,
            TextSize::Larger => 1.3,
        };
        NORMAL_TEXT * of_normal
    }

    /// How much larger than Normal, for apps' `text-scaling-factor` (docs/26).
    pub fn factor(self) -> f64 {
        self.scale() / NORMAL_TEXT
    }

    fn word(self) -> &'static str {
        match self {
            TextSize::Smallest => "smallest",
            TextSize::Small => "small",
            TextSize::Normal => "normal",
            TextSize::Large => "large",
            TextSize::Larger => "larger",
        }
    }

    fn from_word(w: &str) -> Option<TextSize> {
        TextSize::ALL.into_iter().find(|s| s.word() == w)
    }
}

/// Size of everything: the compositor's scale, which makes buttons, icons and text larger
/// together in Kore Ink and in apps (docs/10).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Everything {
    /// 80% of Normal. Below the 9 mm touch minimum.
    Smallest,
    /// 90% of Normal. May be below the 9 mm touch minimum.
    Small,
    /// 90% of the designed size (D80).
    #[default]
    Normal,
    /// 115%.
    Large,
    /// 130%.
    Larger,
    /// 150%.
    Largest,
}

impl Everything {
    /// Every size, smallest first.
    pub const ALL: [Everything; 6] = [
        Everything::Smallest,
        Everything::Small,
        Everything::Normal,
        Everything::Large,
        Everything::Larger,
        Everything::Largest,
    ];

    /// The word on the control socket (`set-size`) and in `shell.toml`.
    pub fn word(self) -> &'static str {
        match self {
            Everything::Smallest => "smallest",
            Everything::Small => "small",
            Everything::Normal => "normal",
            Everything::Large => "large",
            Everything::Larger => "larger",
            Everything::Largest => "largest",
        }
    }

    /// The saved size.
    pub fn load(path: &Path) -> Everything {
        crate::settings::text_value(path, SIZE_KEY)
            .and_then(|w| Everything::ALL.into_iter().find(|s| s.word() == w))
            .unwrap_or_default()
    }

    /// Save this size.
    pub fn save(self, path: &Path) -> std::io::Result<()> {
        crate::settings::save_text_value(path, SIZE_KEY, self.word())
    }

    /// The output scale: Normal is 90% of the designed size, and the others step from it (D80).
    pub fn scale(self) -> f64 {
        let of_normal = match self {
            Everything::Smallest => 0.8,
            Everything::Small => 0.9,
            Everything::Normal => 1.0,
            Everything::Large => 1.15,
            Everything::Larger => 1.3,
            Everything::Largest => 1.5,
        };
        NORMAL_EVERYTHING * of_normal
    }

    /// The command that sets it in the compositor.
    pub fn command(self) -> serde_json::Value {
        serde_json::json!({ "cmd": "set-size", "scale": self.scale() }) // text-check: not for people (control socket)
    }
}

/// How large covers are in the Library's grid (Settings > Library Covers). Medium by default.
/// All three were made smaller after the owner found the default too large on the Boox (D86,
/// D87): on its 7-inch screen Medium puts seven covers in a row, about a quarter of the width
/// they had when a short row was spread across the page.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum CoverSize {
    /// About 10 mm wide.
    Small,
    /// About 13 mm wide.
    #[default]
    Medium,
    /// About 19 mm wide.
    Large,
}

impl CoverSize {
    /// Every size, smallest first.
    pub const ALL: [CoverSize; 3] = [CoverSize::Small, CoverSize::Medium, CoverSize::Large];

    /// Width of a cover in millimetres.
    pub fn mm(self) -> f64 {
        match self {
            CoverSize::Small => 10.0,
            CoverSize::Medium => 13.0,
            CoverSize::Large => 19.0,
        }
    }

    fn word(self) -> &'static str {
        match self {
            CoverSize::Small => "small",
            CoverSize::Medium => "medium",
            CoverSize::Large => "large",
        }
    }

    /// The size kept in `path`.
    pub fn load(path: &Path) -> CoverSize {
        crate::settings::text_value(path, "library_covers")
            .and_then(|w| CoverSize::ALL.into_iter().find(|s| s.word() == w))
            .unwrap_or_default()
    }

    /// The size kept in `shell.toml`.
    pub fn load_saved() -> CoverSize {
        crate::settings::path()
            .as_deref()
            .map(CoverSize::load)
            .unwrap_or_default()
    }

    /// Keep this size.
    pub fn save(self, path: &Path) -> std::io::Result<()> {
        crate::settings::save_text_value(path, "library_covers", self.word())
    }
}

/// The Fonts page's settings.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fonts {
    /// Kore Ink's font.
    pub ui_font: String,
    /// Kore Ink's text in bold.
    pub ui_bold: bool,
    /// Kore Ink's text size.
    pub text_size: TextSize,
    /// The font for books and articles.
    pub book_font: String,
    /// Books in bold.
    pub book_bold: bool,
    /// Readers that listen are told the book font.
    pub offer: bool,
}

impl Default for Fonts {
    fn default() -> Self {
        Fonts {
            ui_font: UI_FONTS[0].to_owned(),
            ui_bold: false,
            text_size: TextSize::Normal,
            book_font: BOOK_FONTS[0].to_owned(),
            book_bold: false,
            offer: true,
        }
    }
}

/// True for a family name that can go into a stylesheet and a settings file as it is.
pub fn plain_name(name: &str) -> bool {
    !name.is_empty()
        && name.chars().count() <= 64
        && name
            .chars()
            .all(|c| c.is_alphanumeric() || matches!(c, ' ' | '-' | '_' | '.'))
}

impl Fonts {
    /// Read from `shell.toml`; what is missing or unusable keeps its default.
    pub fn load(path: &Path) -> Fonts {
        use crate::settings::{flag_or, text_value};
        let d = Fonts::default();
        let font = |key: &str, default: String| {
            text_value(path, key)
                .filter(|f| plain_name(f))
                .unwrap_or(default)
        };
        Fonts {
            ui_font: font("ui_font", d.ui_font),
            ui_bold: flag_or(path, "ui_bold", d.ui_bold),
            text_size: text_value(path, TEXT_SIZE_KEY)
                .and_then(|w| TextSize::from_word(&w))
                .unwrap_or(d.text_size),
            book_font: font("book_font", d.book_font),
            book_bold: flag_or(path, "book_bold", d.book_bold),
            offer: flag_or(path, "offer_book_font", d.offer),
        }
    }

    /// Write to `shell.toml`, keeping its other settings.
    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        use crate::settings::{save_flag, save_text_value};
        save_text_value(path, "ui_font", &self.ui_font)?;
        save_flag(path, "ui_bold", self.ui_bold)?;
        save_text_value(path, TEXT_SIZE_KEY, self.text_size.word())?;
        save_text_value(path, "book_font", &self.book_font)?;
        save_flag(path, "book_bold", self.book_bold)?;
        save_flag(path, "offer_book_font", self.offer)
    }

    /// Put these fonts into `tokens`.
    pub fn apply(&self, tokens: &mut crate::theme::Tokens) {
        if plain_name(&self.ui_font) {
            tokens.font = Some(self.ui_font.clone());
        }
        tokens.bold_text = self.ui_bold;
        if self.offer && plain_name(&self.book_font) {
            tokens.reading_font = Some(self.book_font.clone());
            tokens.reading_bold = self.book_bold;
        }
    }
}

/// The fonts of `offered` that are installed, plus `chosen` when it is installed but not offered,
/// such as one added from a file.
pub fn installed(installed: &[String], offered: &[&str], chosen: &str) -> Vec<String> {
    let mut v: Vec<String> = offered
        .iter()
        .filter(|f| installed.iter().any(|n| n == *f))
        .map(|f| (*f).to_owned())
        .collect();
    if !v.iter().any(|f| f == chosen) && installed.iter().any(|n| n == chosen) {
        v.push(chosen.to_owned());
    }
    v
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;

    #[test]
    fn fonts_are_kept_with_the_other_settings() {
        let d = std::env::temp_dir().join(format!("koreink-fonts-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let p = d.join("shell.toml");
        assert_eq!(Fonts::load(&p), Fonts::default());
        crate::settings::save_flag(&p, "dark", true).unwrap();
        let f = Fonts {
            ui_font: "Lexend".into(),
            ui_bold: true,
            text_size: TextSize::Larger,
            book_font: "Bitter".into(),
            book_bold: true,
            offer: false,
        };
        f.save(&p).unwrap();
        assert_eq!(Fonts::load(&p), f);
        assert!(crate::settings::flag(&p, "dark"));
        // A name that could break the stylesheet is not used.
        crate::settings::save_text_value(&p, "ui_font", "x; } * { color: red").unwrap();
        assert_eq!(Fonts::load(&p).ui_font, UI_FONTS[0]);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn the_size_of_everything_is_kept() {
        let d = std::env::temp_dir().join(format!("koreink-size-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let p = d.join("shell.toml");
        assert_eq!(Everything::load(&p), Everything::Normal);
        Everything::Largest.save(&p).unwrap();
        assert_eq!(Everything::load(&p), Everything::Largest);
        assert_eq!(Everything::Largest.command()["scale"], 1.35);
        assert!(
            Everything::ALL
                .windows(2)
                .all(|w| w[0].scale() < w[1].scale())
        );
        // A size kept before Normal moved is not read as one of the new sizes.
        crate::settings::save_text_value(&p, "size", "small").unwrap();
        crate::settings::save_text_value(&p, "text_size", "small").unwrap();
        Everything::Normal.save(&p).unwrap();
        assert_eq!(Everything::load(&p), Everything::Normal);
        assert_eq!(Fonts::load(&p).text_size, TextSize::Normal);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn the_library_cover_size_is_kept() {
        let d = std::env::temp_dir().join(format!("koreink-covers-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let p = d.join("shell.toml");
        assert_eq!(CoverSize::load(&p), CoverSize::Medium);
        CoverSize::Small.save(&p).unwrap();
        assert_eq!(CoverSize::load(&p), CoverSize::Small);
        assert!(CoverSize::ALL.windows(2).all(|w| w[0].mm() < w[1].mm()));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn only_installed_fonts_are_offered() {
        let have: Vec<String> = ["DejaVu Sans", "Lexend", "Atkinson Hyperlegible", "Mine"]
            .map(String::from)
            .to_vec();
        assert_eq!(
            installed(&have, &UI_FONTS, "Atkinson Hyperlegible"),
            ["Atkinson Hyperlegible", "Lexend"]
        );
        assert_eq!(
            installed(&have, &UI_FONTS, "Mine"),
            ["Atkinson Hyperlegible", "Lexend", "Mine"]
        );
        assert_eq!(installed(&have, &UI_FONTS, "Gone").len(), 2);
    }

    #[test]
    fn the_offered_font_reaches_the_theme_only_when_offered() {
        let screen = crate::theme::Screen {
            px_per_mm: 6.0,
            text_scale: 1.0,
            dark: false,
            mono: true,
            two_levels: false,
        };
        let mut t = crate::theme::tokens(
            &crate::theme::Theme::plain(),
            &screen,
            &crate::theme::Monitor,
        );
        let mut f = Fonts {
            book_bold: true,
            ..Fonts::default()
        };
        f.apply(&mut t);
        assert_eq!(t.font.as_deref(), Some("Atkinson Hyperlegible"));
        assert_eq!(t.reading_font.as_deref(), Some("Literata"));
        assert!(t.reading_bold);
        let mut t2 = t.clone();
        t2.reading_font = None;
        f.offer = false;
        f.apply(&mut t2);
        assert_eq!(t2.reading_font, None);
    }
}
