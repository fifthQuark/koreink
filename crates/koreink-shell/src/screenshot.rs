// SPDX-License-Identifier: MIT OR Apache-2.0
//! Screenshots (docs/25, D112): from quick settings or a gesture, the compositor saves the screen
//! to `~/Pictures/Screenshots`, in the colors apps drew or, if Settings > Screen says so, as the
//! panel shows it. None while Reading mode is locked, and none while the PIN pad or the
//! permission dialog shows.

use std::path::PathBuf;
use std::rc::Rc;

use gtk4::gio;
use gtk4::glib;
use koreink_text::{Text, tr};
use serde_json::json;

/// `shell.toml`: save screenshots as the panel shows them.
pub const EINK_KEY: &str = "screenshot_eink"; // text-check: not for people (a settings key)

/// True when Settings > Screen > Screenshots says E-ink Look.
pub fn eink() -> bool {
    crate::settings::path().is_some_and(|p| crate::settings::flag(&p, EINK_KEY))
}

/// The folder they go in: Pictures/Screenshots.
pub fn folder() -> Option<PathBuf> {
    glib::user_special_dir(glib::UserDirectory::Pictures)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join("Pictures")))
        .map(|p| p.join("Screenshots"))
}

/// Unicode's first-strong and left-to-right isolates, and the end of one. Fluent puts the first
/// around each date and time, which a file name must not carry.
const FSI: char = '\u{2068}';
const LRI: char = '\u{2066}';
const PDI: char = '\u{2069}';

/// A file name that is not taken yet, such as `Screenshot 2027-01-01 10-42-05.png`, and the
/// same name to show, with the date, the time and the end such as `.png` each kept left to
/// right, so a right-to-left language does not turn them around.
fn file_name(text: &Text, dir: &std::path::Path) -> Option<(PathBuf, String)> {
    let now = crate::timezone::now().ok()?;
    let date = now.format("%Y-%m-%d").ok()?.to_string(); // text-check: not for people (a date format)
    let time = now.format("%H-%M-%S").ok()?.to_string(); // text-check: not for people (a time format)
    let words = tr!(text, "shell-shot-file", date = date, time = time).replace('/', "-");
    let base: String = words.chars().filter(|c| ![FSI, PDI].contains(c)).collect();
    let mut name = format!("{base}.png"); // text-check: not for people (a file name)
    let mut n = 2;
    while dir.join(&name).exists() {
        name = format!("{base} ({n}).png"); // text-check: not for people (a file name)
        n += 1;
    }
    let shown = format!(
        "{}{LRI}{}{PDI}",
        words.replace(FSI, &LRI.to_string()),
        &name[base.len()..]
    );
    Some((dir.join(name), shown))
}

/// Take one now. `blocked` says the PIN pad or the permission dialog shows.
pub fn take(text: &Rc<Text>, eink: bool, blocked: bool) {
    if blocked || crate::people::locked() {
        crate::notify::own(
            &tr!(text, "shell-shot-off"),
            &tr!(text, "shell-shot-off-text"),
        );
        return;
    }
    let saved = folder().and_then(|dir| {
        std::fs::create_dir_all(&dir).ok()?;
        let (path, name) = file_name(text, &dir)?;
        let what = if eink { "mapped" } else { "source" }; // text-check: not for people (compositor words)
        crate::control::send(&json!({"cmd": "shot", "path": path, "what": what}))
            .ok()
            .map(|()| (path, name))
    });
    let Some((path, name)) = saved else {
        crate::notify::own(&tr!(text, "shell-shot-failed"), "");
        return;
    };
    let viewer = gio::AppInfo::default_for_type("image/png", false); // text-check: not for people (a MIME type)
    let buttons = viewer
        .is_some()
        .then(|| ("open".to_owned(), tr!(text, "shell-shot-open"))) // text-check: not for people (a key)
        .into_iter()
        .collect();
    crate::notify::own_ask(
        &tr!(text, "shell-shot-saved"),
        &name,
        buttons,
        Rc::new(move |key| {
            if key == "open" // text-check: not for people (a key)
                && let Some(app) = &viewer
            {
                let _ = crate::launch::launch(app, &[gio::File::for_path(&path)]);
            }
        }),
    );
}

#[cfg(test)]
mod tests {
    #[test]
    fn names_carry_no_isolates() {
        let locales = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../locales");
        let he = "he".parse().unwrap(); // text-check: not for people (a language tag)
        let text = koreink_text::Text::new(&[he], &[locales]);
        let dir = std::env::temp_dir();
        let (path, shown) = super::file_name(&text, &dir).unwrap();
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        assert!(!name.contains(['\u{2068}', '\u{2066}', '\u{2069}']));
        assert!(name.ends_with(".png")); // text-check: not for people (a file name)
        assert!(shown.contains('\u{2066}'));
    }
}
