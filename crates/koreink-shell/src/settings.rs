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

/// The largest number of apps whose own screen settings are kept (D102).
const MAX_APPS: usize = 200;

/// The refresh modes, as the compositor names them, in the order the Screen panel shows them.
pub const MODES: [&str; 4] = ["quality", "auto", "fast", "fastest"];
/// The color modes, as the compositor names them.
pub const TONES: [&str; 3] = ["natural", "vivid", "gray"];
/// The most pages between full cleans that the compositor takes.
const MAX_CLEAN_EVERY: u32 = 1000;

/// Colors for all apps or one app: the color mode, with its strength and contrast in percent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Colors {
    /// One of [`TONES`].
    pub mode: String,
    /// Color strength, 0 to 100.
    pub strength: u8,
    /// Contrast, 0 to 100.
    pub contrast: u8,
}

impl Colors {
    fn from_item(item: &toml_edit::Item) -> Option<Colors> {
        let t = item.as_table_like()?;
        let mode = t.get("mode")?.as_str()?;
        let percent = |k: &str| match t.get(k) {
            None => Some(50),
            Some(v) => u8::try_from(v.as_integer()?).ok().filter(|p| *p <= 100),
        };
        TONES.contains(&mode).then_some(())?;
        Some(Colors {
            mode: mode.to_owned(),
            strength: percent("strength")?,
            contrast: percent("contrast")?,
        })
    }

    fn to_item(&self) -> toml_edit::Item {
        let mut t = toml_edit::InlineTable::new();
        t.insert("mode", self.mode.as_str().into());
        t.insert("strength", i64::from(self.strength).into());
        t.insert("contrast", i64::from(self.contrast).into());
        toml_edit::value(t)
    }
}

/// Everything the Screen panel sets, which the compositor does not keep, so that a restart,
/// such as the one after an update, changes none of it (D102, D114). For all apps:
/// `refresh_mode`, `colors`, `clean_every`, `pen_drawing` and `pen_boost`. Per app, tables by
/// app id: `app_mode`, `app_colors`, `app_pen` and `app_size` (percent).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct AppScreen {
    /// Refresh mode for all apps, one of [`MODES`], once chosen.
    pub mode: Option<String>,
    /// Refresh mode per app.
    pub app_mode: Vec<(String, String)>,
    /// Colors for all apps, once chosen.
    pub colors: Option<Colors>,
    /// Colors per app.
    pub app_colors: Vec<(String, Colors)>,
    /// A full clean every this many pages, 0 off, once chosen.
    pub clean_every: Option<u32>,
    /// Pen drawing for all apps.
    pub pen: bool,
    /// Pen drawing per app.
    pub app_pen: Vec<(String, bool)>,
    /// `pen_boost = false`: the pen saves battery instead of being as fast as it can (D108).
    pub pen_saves_battery: bool,
    /// Size per app, in percent of everything else.
    pub app_size: Vec<(String, u32)>,
}

impl AppScreen {
    /// The commands that give the compositor these settings, which it does not keep.
    pub fn commands(&self) -> Vec<serde_json::Value> {
        let mut out = Vec::new();
        if let Some(m) = &self.mode {
            out.push(serde_json::json!({"cmd": "set-mode", "value": m}));
        }
        for (app, m) in &self.app_mode {
            out.push(serde_json::json!({"cmd": "set-mode", "value": m, "app_id": app}));
        }
        let tone = |c: &Colors| {
            serde_json::json!({
                "cmd": "set-tone", "value": c.mode, "strength": c.strength, "contrast": c.contrast,
            })
        };
        if let Some(c) = &self.colors {
            out.push(tone(c));
        }
        for (app, c) in &self.app_colors {
            let mut cmd = tone(c);
            if let Some(o) = cmd.as_object_mut() {
                o.insert("app_id".into(), serde_json::json!(app));
            }
            out.push(cmd);
        }
        if let Some(n) = self.clean_every {
            out.push(serde_json::json!({"cmd": "set-clean-every", "value": n}));
        }
        out.push(serde_json::json!({"cmd": "set-pen", "value": self.pen}));
        out.push(serde_json::json!({"cmd": "set-pen-boost", "value": !self.pen_saves_battery}));
        for (app, on) in &self.app_pen {
            out.push(serde_json::json!({"cmd": "set-pen", "value": on, "app_id": app}));
        }
        for (app, percent) in &self.app_size {
            out.push(serde_json::json!({
                "cmd": "set-app-size", "app_id": app, "scale": f64::from(*percent) / 100.0,
            }));
        }
        out
    }
}

/// An app id as kept: one word that the compositor takes.
fn app_key_ok(app: &str) -> bool {
    !app.is_empty() && app.len() <= 256 && !app.chars().any(char::is_control)
}

/// Read the pen drawing and size settings at `path`.
pub fn app_screen(path: &Path) -> AppScreen {
    let Some(doc) = read(path) else {
        return AppScreen::default();
    };
    let table = |key: &str| doc.get(key).and_then(toml_edit::Item::as_table);
    let app_pen = table("app_pen")
        .map(|t| {
            t.iter()
                .filter(|(k, _)| app_key_ok(k))
                .filter_map(|(k, v)| Some((k.to_owned(), v.as_bool()?)))
                .take(MAX_APPS)
                .collect()
        })
        .unwrap_or_default();
    let app_size = table("app_size")
        .map(|t| {
            t.iter()
                .filter(|(k, _)| app_key_ok(k))
                .filter_map(|(k, v)| {
                    let p = u32::try_from(v.as_integer()?).ok()?;
                    (50..=300).contains(&p).then(|| (k.to_owned(), p))
                })
                .take(MAX_APPS)
                .collect()
        })
        .unwrap_or_default();
    let app_mode = table("app_mode")
        .map(|t| {
            t.iter()
                .filter(|(k, _)| app_key_ok(k))
                .filter_map(|(k, v)| {
                    let m = v.as_str().filter(|m| MODES.contains(m))?;
                    Some((k.to_owned(), m.to_owned()))
                })
                .take(MAX_APPS)
                .collect()
        })
        .unwrap_or_default();
    let app_colors = table("app_colors")
        .map(|t| {
            t.iter()
                .filter(|(k, _)| app_key_ok(k))
                .filter_map(|(k, v)| Some((k.to_owned(), Colors::from_item(v)?)))
                .take(MAX_APPS)
                .collect()
        })
        .unwrap_or_default();
    AppScreen {
        mode: doc
            .get("refresh_mode")
            .and_then(toml_edit::Item::as_str)
            .filter(|m| MODES.contains(m))
            .map(str::to_owned),
        app_mode,
        colors: doc.get("colors").and_then(Colors::from_item),
        app_colors,
        clean_every: doc
            .get("clean_every")
            .and_then(toml_edit::Item::as_integer)
            .and_then(|n| u32::try_from(n).ok())
            .filter(|n| *n <= MAX_CLEAN_EVERY),
        pen: doc
            .get("pen_drawing")
            .and_then(toml_edit::Item::as_bool)
            .unwrap_or(false),
        app_pen,
        pen_saves_battery: doc
            .get("pen_boost")
            .and_then(toml_edit::Item::as_bool)
            .is_some_and(|on| !on),
        app_size,
    }
}

/// Save pen drawing for one app, or for all apps with `None`.
pub fn save_app_pen(path: &Path, app: Option<&str>, on: bool) -> std::io::Result<()> {
    change(path, |doc| match app {
        None => doc["pen_drawing"] = toml_edit::value(on),
        Some(a) if app_key_ok(a) => {
            if !doc.contains_table("app_pen") {
                doc["app_pen"] = toml_edit::table();
            }
            if let Some(t) = doc["app_pen"].as_table_mut() {
                t[a] = toml_edit::value(on);
            }
        }
        Some(_) => {}
    })
}

/// The apps told to draw with the GPU or without it (D109): the table `app_gpu` (app id = true or
/// false).
pub fn app_gpu(path: &Path) -> Vec<(String, bool)> {
    let doc = read(path).unwrap_or_default();
    let Some(t) = doc.get("app_gpu").and_then(toml_edit::Item::as_table) else {
        return Vec::new();
    };
    t.iter()
        .filter(|(k, _)| app_key_ok(k))
        .filter_map(|(k, v)| Some((k.to_owned(), v.as_bool()?)))
        .take(MAX_APPS)
        .collect()
}

/// Save whether one app draws with the GPU.
pub fn save_app_gpu(path: &Path, app: &str, on: bool) -> std::io::Result<()> {
    if !app_key_ok(app) {
        return Ok(());
    }
    change(path, |doc| {
        if !doc.contains_table("app_gpu") {
            doc["app_gpu"] = toml_edit::table();
        }
        if let Some(t) = doc["app_gpu"].as_table_mut() {
            t[app] = toml_edit::value(on);
        }
    })
}

/// Save whether the pen gets extra speed (D108).
pub fn save_pen_boost(path: &Path, on: bool) -> std::io::Result<()> {
    change(path, |doc| doc["pen_boost"] = toml_edit::value(on))
}

/// Save one app's size in percent; 100 forgets it.
pub fn save_app_size(path: &Path, app: &str, percent: u32) -> std::io::Result<()> {
    if !app_key_ok(app) {
        return Ok(());
    }
    change(path, |doc| {
        if percent == 100 {
            if let Some(t) = doc
                .get_mut("app_size")
                .and_then(toml_edit::Item::as_table_mut)
            {
                t.remove(app);
            }
            return;
        }
        if !doc.contains_table("app_size") {
            doc["app_size"] = toml_edit::table();
        }
        if let Some(t) = doc["app_size"].as_table_mut() {
            t[app] = toml_edit::value(i64::from(percent));
        }
    })
}

/// Keep a Screen panel command that was sent to the compositor, so that it is sent again when
/// the shell starts (D114). Commands that are not the panel's, or have bad values, are left out.
pub fn remember(path: &Path, cmd: &serde_json::Value) -> std::io::Result<()> {
    let text = |k: &str| cmd.get(k).and_then(serde_json::Value::as_str);
    let app = text("app_id");
    if app.is_some_and(|a| !app_key_ok(a)) {
        return Ok(());
    }
    let flag = cmd.get("value").and_then(serde_json::Value::as_bool);
    match text("cmd") {
        Some("set-mode") => {
            let Some(m) = text("value").filter(|m| MODES.contains(m)) else {
                return Ok(());
            };
            set(path, "refresh_mode", "app_mode", app, toml_edit::value(m))
        }
        Some("set-tone") => {
            let percent = |k: &str| match cmd.get(k) {
                None => Some(50),
                Some(v) => v
                    .as_u64()
                    .and_then(|n| u8::try_from(n).ok())
                    .filter(|n| *n <= 100),
            };
            let (Some(mode), Some(strength), Some(contrast)) = (
                text("value").filter(|m| TONES.contains(m)),
                percent("strength"),
                percent("contrast"),
            ) else {
                return Ok(());
            };
            let c = Colors {
                mode: mode.to_owned(),
                strength,
                contrast,
            };
            set(path, "colors", "app_colors", app, c.to_item())
        }
        Some("set-clean-every") => match cmd
            .get("value")
            .and_then(serde_json::Value::as_u64)
            .and_then(|n| u32::try_from(n).ok())
            .filter(|n| *n <= MAX_CLEAN_EVERY)
        {
            Some(n) => change(path, |doc| {
                doc["clean_every"] = toml_edit::value(i64::from(n))
            }),
            None => Ok(()),
        },
        Some("set-pen") => match flag {
            Some(on) => save_app_pen(path, app, on),
            None => Ok(()),
        },
        Some("set-pen-boost") => match flag {
            Some(on) => save_pen_boost(path, on),
            None => Ok(()),
        },
        Some("set-app-size") => {
            let percent = cmd
                .get("scale")
                .and_then(serde_json::Value::as_f64)
                .filter(|s| (0.5..=3.0).contains(s))
                .map(|s| s * 100.0);
            match (app, percent) {
                #[expect(
                    clippy::cast_possible_truncation,
                    clippy::cast_sign_loss,
                    reason = "50 to 300 after the check above"
                )]
                (Some(a), Some(p)) => save_app_size(path, a, p.round() as u32),
                _ => Ok(()),
            }
        }
        _ => Ok(()),
    }
}

/// Save `value` under `all` for all apps, or in the table `per_app` for one app.
fn set(
    path: &Path,
    all: &str,
    per_app: &str,
    app: Option<&str>,
    value: toml_edit::Item,
) -> std::io::Result<()> {
    change(path, |doc| match app {
        None => doc[all] = value,
        Some(a) => {
            if !doc.contains_table(per_app) {
                doc[per_app] = toml_edit::table();
            }
            if let Some(t) = doc[per_app].as_table_mut() {
                let full = t.len() >= MAX_APPS && !t.contains_key(a);
                if !full {
                    t[a] = value;
                }
            }
        }
    })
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
    fn pen_drawing_and_app_sizes_are_kept_per_app() {
        let p = temp("apps");
        assert_eq!(app_screen(&p), AppScreen::default());
        save_app_pen(&p, Some("com.github.flxzt.rnote"), true).unwrap();
        save_app_pen(&p, None, false).unwrap();
        save_app_size(&p, "com.github.flxzt.rnote", 130).unwrap();
        save_app_size(&p, "org.gnome.Papers", 90).unwrap();
        save_app_size(&p, "org.gnome.Papers", 100).unwrap();
        let a = app_screen(&p);
        assert_eq!(a.app_pen, vec![("com.github.flxzt.rnote".to_owned(), true)]);
        assert_eq!(a.app_size, vec![("com.github.flxzt.rnote".to_owned(), 130)]);
        let cmds = a.commands();
        assert_eq!(cmds.len(), 4);
        assert_eq!(
            cmds[3],
            serde_json::json!({"cmd": "set-app-size", "app_id": "com.github.flxzt.rnote", "scale": 1.3})
        );
        // Extra pen speed is on until it is turned off.
        let boost = |on: bool| Some(serde_json::json!({"cmd": "set-pen-boost", "value": on}));
        assert_eq!(cmds.get(1).cloned(), boost(true));
        save_pen_boost(&p, false).unwrap();
        assert_eq!(app_screen(&p).commands().get(1).cloned(), boost(false));
        save_pen_boost(&p, true).unwrap();
        assert_eq!(app_screen(&p).commands().get(1).cloned(), boost(true));
        // Sizes out of range are left out.
        std::fs::write(&p, "[app_size]\nx = 900\ny = 300\n").unwrap();
        assert_eq!(app_screen(&p).app_size, vec![("y".to_owned(), 300)]);
    }

    #[test]
    fn the_gpu_choice_is_kept_per_app() {
        let p = temp("gpu");
        assert!(app_gpu(&p).is_empty());
        save_app_gpu(&p, "a", true).unwrap();
        save_app_gpu(&p, "b", false).unwrap();
        save_app_gpu(&p, "a", false).unwrap();
        save_app_gpu(&p, "", true).unwrap();
        let both = vec![("a".to_owned(), false), ("b".to_owned(), false)];
        assert_eq!(app_gpu(&p), both);
    }

    /// Every command the Screen panel and Quick Settings send is kept, and a shell starting
    /// again, as after an update, sends the same settings back to a compositor that forgot them
    /// (D114).
    #[test]
    fn an_update_keeps_the_screen_panel_settings() {
        use serde_json::json;
        let p = temp("update");
        let rnote = "com.github.flxzt.rnote";
        let sent = [
            json!({"cmd": "set-mode", "value": "fast"}),
            json!({"cmd": "set-mode", "value": "quality", "app_id": rnote}),
            json!({"cmd": "set-tone", "value": "vivid", "strength": 70, "contrast": 40}),
            json!({"cmd": "set-tone", "value": "gray", "strength": 50, "contrast": 80, "app_id": rnote}),
            json!({"cmd": "set-clean-every", "value": 12}),
            json!({"cmd": "set-pen", "value": true, "app_id": rnote}),
            json!({"cmd": "set-pen", "value": false}),
            json!({"cmd": "set-pen-boost", "value": false}),
            json!({"cmd": "set-app-size", "app_id": rnote, "scale": 1.5}),
        ];
        // Earlier values are replaced by later ones.
        remember(&p, &json!({"cmd": "set-mode", "value": "fastest"})).unwrap();
        remember(&p, &json!({"cmd": "set-clean-every", "value": 4})).unwrap();
        for cmd in &sent {
            remember(&p, cmd).unwrap();
        }
        // The file is read again from scratch, as by a shell that has just started.
        let again = app_screen(&p).commands();
        let mut want: Vec<String> = sent.iter().map(ToString::to_string).collect();
        let mut got: Vec<String> = again.iter().map(ToString::to_string).collect();
        want.sort();
        got.sort();
        assert_eq!(got, want);
        // Other settings in the file are kept.
        save(&p, Settings { dark: true }).unwrap();
        assert_eq!(app_screen(&p).commands().len(), again.len());
        assert_eq!(load(&p), Settings { dark: true });
        // Bad values and other commands are not kept.
        for bad in [
            json!({"cmd": "set-mode", "value": "slowest"}),
            json!({"cmd": "set-tone", "value": "vivid", "strength": 101}),
            json!({"cmd": "set-clean-every", "value": 5000}),
            json!({"cmd": "set-app-size", "app_id": rnote, "scale": 9.0}),
            json!({"cmd": "set-mode", "value": "fast", "app_id": ""}),
            json!({"cmd": "rotate", "value": 90}),
        ] {
            remember(&p, &bad).unwrap();
        }
        assert_eq!(app_screen(&p).commands(), again);
        // A hand-edited file with bad values keeps only the good ones.
        std::fs::write(
            &p,
            "refresh_mode = \"slow\"\nclean_every = -3\ncolors = { mode = \"pink\" }\n\
             [app_mode]\na = \"fast\"\nb = 3\n[app_colors]\na = { mode = \"gray\" }\n",
        )
        .unwrap();
        let a = app_screen(&p);
        assert_eq!((a.mode, a.colors, a.clean_every), (None, None, None));
        assert_eq!(a.app_mode, vec![("a".to_owned(), "fast".to_owned())]);
        assert_eq!(
            a.app_colors,
            vec![(
                "a".to_owned(),
                Colors {
                    mode: "gray".to_owned(),
                    strength: 50,
                    contrast: 50
                }
            )]
        );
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
