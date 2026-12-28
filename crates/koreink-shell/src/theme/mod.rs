// SPDX-License-Identifier: MIT OR Apache-2.0
//! Themes (docs/11): theme files, the tokens worked out from them for one screen, and
//! the GTK stylesheet and `theme.json` made from the tokens.
//!
//! A theme is data, never code or CSS (D14). The path is fixed: theme file, then [`Tokens`], then
//! the generated stylesheet. Components use tokens only, so a new theme never touches a page.
//! Plain is built in; it and the other included themes are files in `themes/` (D94).
mod css;
mod file;
mod tokens;

use std::path::{Path, PathBuf};

pub use css::{css, json};
pub use file::{
    Amount, BorderPlaces, BorderStyle, Colors, Control, Corners, Density, Divider, MAX_FILE,
    MonoColors, Problem, ProblemKind, Rgb, Rows, ShadeKind, ShadePlaces, Shadow, Sides, Theme,
    parse, safe_name,
};
pub use tokens::{
    Corrected, Inkmap, MIN_CONTRAST, Monitor, Screen, Seen, Tokens, contrast, tokens,
};

/// File name endings of theme files: installed ones, and shared ones (docs/11).
pub const EXTENSIONS: [&str; 2] = ["toml", "koretheme"];

/// How many `base` steps are followed before giving up, so a loop of bases cannot hang.
const MAX_BASES: usize = 4;

/// Folders searched for themes, the person's own first (docs/11).
pub fn theme_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    let data = std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share")));
    if let Some(d) = data {
        dirs.push(d.join("koreink/themes"));
    }
    dirs.push(PathBuf::from("/usr/share/koreink/themes"));
    if cfg!(debug_assertions) {
        dirs.push(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../themes"));
    }
    dirs
}

/// A theme loaded by name, with the problems found in each file read.
#[derive(Debug)]
pub struct Loaded {
    /// The theme. Plain when the name is not found.
    pub theme: Theme,
    /// Problems, with the file each was found in.
    pub problems: Vec<(PathBuf, Problem)>,
    /// False when no file had that name and Plain was used.
    pub found: bool,
}

/// Load the theme called `name` (its file name without the ending) from `dirs`, following
/// `base` lines down to Plain.
pub fn load(name: &str, dirs: &[PathBuf]) -> Loaded {
    let mut chain = Vec::new();
    let mut problems = Vec::new();
    let mut next = Some(name.to_owned());
    while let Some(n) = next.take() {
        if n == "plain" || chain.len() >= MAX_BASES {
            break;
        }
        let Some((path, text)) = read(&n, dirs) else {
            break;
        };
        next = base_of(&text).filter(|b| b != &n);
        chain.push((path, text));
    }
    let found = name == "plain" || !chain.is_empty();
    let mut theme = Theme::plain();
    for (path, text) in chain.iter().rev() {
        let (t, p) = parse(text, &theme);
        theme = t;
        problems.extend(p.into_iter().map(|p| (path.clone(), p)));
    }
    Loaded {
        theme,
        problems,
        found,
    }
}

fn read(name: &str, dirs: &[PathBuf]) -> Option<(PathBuf, String)> {
    let ok = !name.is_empty()
        && name
            .chars()
            .all(|c| c.is_alphanumeric() || matches!(c, '-' | '_'));
    if !ok {
        return None;
    }
    dirs.iter().find_map(|d| {
        EXTENSIONS.iter().find_map(|ext| {
            let path = d.join(format!("{name}.{ext}"));
            let meta = std::fs::metadata(&path).ok()?;
            if !meta.is_file() || meta.len() > MAX_FILE as u64 {
                return None;
            }
            std::fs::read_to_string(&path).ok().map(|t| (path, t))
        })
    })
}

fn base_of(text: &str) -> Option<String> {
    let doc = toml_edit::Document::parse(text).ok()?;
    doc.as_table()
        .get("base")
        .and_then(toml_edit::Item::as_str)
        .map(str::to_owned)
}

/// Write the tokens to `~/.cache/koreink/theme.json` and the stylesheet to
/// `~/.cache/koreink/koreink.css`, so the built-in reader can match the shell (docs/11). Written
/// beside the old files and renamed over them, so a reader never reads half a file. Failing to
/// write only means the reader keeps its own plain look.
pub fn publish(tokens: &Tokens) {
    let Some(dir) = std::env::var_os("XDG_CACHE_HOME")
        .map(std::path::PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| std::path::PathBuf::from(h).join(".cache")))
        .map(|c| c.join("koreink"))
    else {
        return;
    };
    if std::fs::create_dir_all(&dir).is_err() {
        return;
    }
    for (name, body) in [("theme.json", json(tokens)), ("koreink.css", css(tokens))] {
        let tmp = dir.join(format!(".{name}.tmp")); // text-check: not for people (a file name)
        if std::fs::write(&tmp, body).is_ok() {
            let _ = std::fs::rename(&tmp, dir.join(name));
        }
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]
    use super::*;

    const MONO16: &str = include_str!("../../../../panels/generic-mono16.ini");

    fn screen() -> Screen {
        Screen {
            px_per_mm: 300.0 / 25.4,
            text_scale: 1.0,
            dark: false,
            mono: false,
            two_levels: false,
        }
    }

    #[test]
    fn shipped_plain_file_is_plain() {
        let text = include_str!("../../../../themes/plain.toml");
        let (t, problems) = parse(text, &Theme::plain());
        assert_eq!(problems, vec![]);
        assert_eq!(t, Theme::plain());
    }

    #[test]
    fn example_from_the_docs_reads_with_no_problems() {
        let text = r##"name = "Soft"
base = "plain"            # missing values come from here

[color]
accent = "#1f3a5f"

[color.mono]
accent = "#000000"

[controls]
on = "#cccccc"
bluetooth = "#84b8f4"
fast = "#f8d233"

[corners]
style = "rounded"
size_mm = 2.0

[border]
style = "solid"
width_mm = 0.25
rows = "bottom"

[shading]
amount = "light"
kind = "flat"
where = ["selected", "panels"]
"##;
        let (t, problems) = parse(text, &Theme::plain());
        assert_eq!(problems, vec![]);
        assert_eq!(t.name, "Soft");
        assert_eq!(t.corner_mm, 2.0);
        assert_eq!(t.border_places.rows, Sides::Bottom);
        assert_eq!(t.control(Control::Fast), Rgb([0xf8, 0xd2, 0x33]));
        assert_eq!(t.control(Control::Wifi), Rgb([0xcc, 0xcc, 0xcc]));
        assert!(t.shade_places.selected && t.shade_places.panels && !t.shade_places.title);
    }

    #[test]
    fn bad_lines_are_named_and_keep_the_base() {
        let text = "name = \"X\"\n[corners]\nsize_mm = 9.0\nstyle = \"wavy\"\n[border]\nwidth_mm = 0.5\nglow = 1\n[script]\nrun = \"x\"\n";
        let (t, problems) = parse(text, &Theme::plain());
        assert_eq!(t.corner_mm, 1.5);
        assert_eq!(t.corners, Corners::Rounded);
        assert_eq!(t.border_mm, 0.5);
        let got: Vec<_> = problems
            .iter()
            .map(|p| (p.line, p.key.as_str(), p.kind))
            .collect();
        assert_eq!(
            got,
            vec![
                (3, "corners.size_mm", ProblemKind::BadValue),
                (4, "corners.style", ProblemKind::BadValue),
                (7, "border.glow", ProblemKind::Unknown),
                (8, "script", ProblemKind::Unknown),
            ]
        );
    }

    #[test]
    fn hostile_files_cannot_load_outside_things() {
        for text in [
            "[text]\nfont = \"../../etc/passwd\"\n",
            "[text]\nfont = \"x; } * { color: red\"\n",
            "[icons]\ntheme = \"/usr/share/icons/evil\"\n",
            "name = \"a*/ b\"\n[text]\nfont = \"url(https://x)\"\n",
        ] {
            let (t, problems) = parse(text, &Theme::plain());
            assert!(!problems.is_empty(), "{text}");
            assert_eq!(t.font, None);
            assert_eq!(t.icons, "Phosphor");
        }
        let big = "#".repeat(MAX_FILE + 1);
        let (t, problems) = parse(&big, &Theme::plain());
        assert_eq!(problems[0].kind, ProblemKind::TooLarge);
        assert_eq!(t, Theme::plain());
        let (_, problems) = parse("this is not toml = = =", &Theme::plain());
        assert_eq!(problems[0].kind, ProblemKind::NotToml);
        assert!(load("../etc/passwd", &theme_dirs()).theme == Theme::plain());
    }

    #[test]
    fn sizes_follow_the_docs() {
        let t = tokens(&Theme::plain(), &screen(), &Monitor);
        let mm = |v: f64| (v * 300.0 / 25.4).round() as u32;
        assert_eq!(t.touch, mm(9.0));
        assert_eq!(t.row, mm(11.0));
        assert_eq!(t.margin, mm(5.0));
        assert_eq!(t.gap, mm(2.5));
        assert_eq!(t.corner, mm(1.5));
        assert_eq!(t.border, 3);
        assert_eq!(t.divider, 1);
        assert_eq!(t.text_body, 42);
        assert_eq!(t.text_title, 54);
        assert_eq!(t.cover_width, mm(28.0));
        assert!(t.corrected.is_empty());
        assert_eq!(t.shade, None);
        // A low-resolution screen still gets two-pixel borders.
        let low = tokens(
            &Theme::plain(),
            &Screen {
                px_per_mm: 4.0,
                ..screen()
            },
            &Monitor,
        );
        assert_eq!(low.border, 2);
        // Compact spacing never shrinks rows below the touch minimum.
        let mut compact = Theme::plain();
        compact.density = Density::Compact;
        let c = tokens(&compact, &screen(), &Monitor);
        assert!(c.row >= c.touch && c.row < t.row);
    }

    #[test]
    fn yellow_text_on_white_is_corrected() {
        let mut theme = Theme::plain();
        theme.colors.text = Rgb([0xff, 0xee, 0x00]);
        let t = tokens(&theme, &screen(), &Monitor);
        assert_eq!(t.colors.text, Rgb::BLACK);
        assert_eq!(t.corrected.len(), 1);
        assert_eq!(t.corrected[0].pair, "text on background");
        assert!(t.corrected[0].contrast < MIN_CONTRAST);
    }

    #[test]
    fn dark_mode_keeps_tiles_light_with_black_text() {
        let t = tokens(
            &Theme::plain(),
            &Screen {
                dark: true,
                ..screen()
            },
            &Monitor,
        );
        assert_eq!(t.colors.background, Rgb::BLACK);
        assert_eq!(t.colors.text, Rgb::WHITE);
        assert_eq!(t.colors.accent, Rgb([0x8f, 0xc0, 0xea]));
        let (fill, text) = t.controls[&Control::Wifi];
        assert_eq!(fill, Rgb([0xcc, 0xcc, 0xcc]));
        assert_eq!(text, Rgb::BLACK);
    }

    #[test]
    fn mono_panels_shade_with_one_real_level() {
        let panel = inkmap::Panel::parse(MONO16).unwrap();
        let seen = Inkmap::new(panel, &inkmap::Tone::default());
        let mut theme = Theme::plain();
        theme.shading = Amount::Light;
        theme
            .controls
            .insert(Control::Fast, Rgb([0xf8, 0xd2, 0x33]));
        theme
            .controls
            .insert(Control::Wifi, Rgb([0x7c, 0xcf, 0x9a]));
        let t = tokens(
            &theme,
            &Screen {
                mono: true,
                ..screen()
            },
            &seen,
        );
        let (fill, text) = t.shade.unwrap();
        assert!(seen.flat(fill), "{fill:?} is dithered");
        assert_eq!(text, Rgb::BLACK);
        assert_eq!(t.shade_kind, ShadeKind::Flat);
        // Control colors are decoration: on black-and-white they are all the same gray.
        assert_eq!(t.controls[&Control::Fast], t.controls[&Control::Wifi]);
        assert_eq!(t.colors.accent, Rgb::BLACK);
        let two = tokens(
            &theme,
            &Screen {
                mono: true,
                two_levels: true,
                ..screen()
            },
            &seen,
        );
        assert_eq!(two.shade_kind, ShadeKind::Dots);
    }

    #[test]
    fn stylesheet_and_json_carry_the_tokens() {
        let t = tokens(&Theme::plain(), &screen(), &Monitor);
        let css = css(&t);
        assert!(css.contains(".ki-row { border: none; min-height: 130px;"));
        assert!(css.contains("border-radius: 18px"));
        assert!(css.contains(".ki-tile.on.fast { background-color: #cccccc; color: #000000; }"));
        assert!(css.contains("transition: none; animation: none;"));
        assert!(!css.contains("gradient"));
        assert!(
            !css.contains("solid #000000px"),
            "a style was used where a width belongs"
        );
        let v: serde_json::Value = serde_json::from_str(&json(&t)).unwrap();
        assert_eq!(v["colors"]["accent"], "#1f3a5f");
        assert_eq!(v["px"]["touch"], 106);
        assert_eq!(v["name"], "Plain");
    }

    #[test]
    fn load_follows_bases_and_falls_back() {
        let dir = std::env::temp_dir().join(format!("koreink-theme-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("soft.toml"),
            "name = \"Soft\"\n[corners]\nsize_mm = 3.0\n",
        )
        .unwrap();
        std::fs::write(
            dir.join("mine.koretheme"),
            "name = \"Mine\"\nbase = \"soft\"\n[border]\nstyle = \"double\"\n",
        )
        .unwrap();
        std::fs::write(dir.join("loop.koretheme"), "base = \"loop2\"\n").unwrap();
        std::fs::write(dir.join("loop2.koretheme"), "base = \"loop\"\n").unwrap();
        let dirs = vec![dir.clone()];
        let mine = load("mine", &dirs);
        assert!(mine.found);
        assert_eq!(mine.theme.name, "Mine");
        assert_eq!(mine.theme.corner_mm, 3.0);
        assert_eq!(mine.theme.border, BorderStyle::Double);
        assert!(load("loop", &dirs).found);
        let missing = load("nothing", &dirs);
        assert!(!missing.found);
        assert_eq!(missing.theme, Theme::plain());
        std::fs::remove_dir_all(dir).unwrap();
    }
}
