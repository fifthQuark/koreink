// SPDX-License-Identifier: MIT OR Apache-2.0
//! Settings > Gestures (docs/04 "Gestures", `Gestures.png`, `GestureAction.png`, D134): what
//! each gesture does, gestures inside apps, the edge size, and the standard set again. The
//! compositor watches the gestures; the shell writes `~/.config/koreink/gestures.toml`, keeping
//! what it does not change (such as each app's own section), and sends `reload-gestures`.

use std::path::PathBuf;
use std::rc::Rc;

use gtk4::gio;
use gtk4::prelude::*;
use koreink_text::tr;
use serde_json::json;

use super::{Screen, SettingsTab};
use crate::ui::{Choice, Ui};

/// The icon beside each gesture, in the order of [`GESTURES`] (`Gestures.png`).
const ICONS: [&str; 9] = [
    "arrow-down",
    "arrow-up",
    "arrow-circle-up",
    "arrow-elbow-right-up",
    "arrow-elbow-left-up",
    "caret-double-down",
    "caret-double-up",
    "hand-tap",
    "arrows-vertical",
]; // text-check: not for people (icon names)

/// Each gesture: its name in the file, and its standard action (docs/04).
pub(super) const GESTURES: [(&str, &str); 9] = [
    ("edge-top", "quick-settings"),
    ("edge-bottom", "home"),
    ("edge-bottom-hold", "recents"),
    ("corner-bottom-right", "screen-panel"),
    ("corner-bottom-left", "back"),
    ("two-down", "clean"),
    ("two-up", "none"),
    ("two-tap", "none"),
    ("slide-left", "none"),
]; // text-check: not for people (file names)

/// The actions offered, in the order of `GestureAction.png`. An app comes last, as `app:<id>`.
const ACTIONS: [&str; 13] = [
    "none",
    "home",
    "back",
    "recents",
    "quick-settings",
    "screen-panel",
    "clean",
    "next-refresh-mode",
    "light",
    "dark",
    "rotate",
    "sleep",
    "screenshot",
]; // text-check: not for people (file values)

/// Actions only a slide can have: they follow the finger.
const SLIDE_ACTIONS: [&str; 2] = ["light-level", "warmth-level"]; // text-check: not for people (file values)

/// Edge sizes, as saved.
const EDGES: [&str; 3] = ["small", "normal", "large"]; // text-check: not for people (file values)

/// The file the compositor reads.
fn file() -> Option<PathBuf> {
    crate::settings::path().and_then(|p| p.parent().map(|d| d.join("gestures.toml")))
}

fn read_doc() -> toml_edit::DocumentMut {
    file()
        .and_then(|p| std::fs::read_to_string(p).ok())
        .filter(|t| t.len() <= 64 * 1024)
        .and_then(|t| t.parse::<toml_edit::DocumentMut>().ok())
        .unwrap_or_default()
}

/// Whether `action` is one the compositor takes for `gesture`.
fn known(gesture: &str, action: &str) -> bool {
    ACTIONS.contains(&action)
        || (gesture == "slide-left" && SLIDE_ACTIONS.contains(&action))
        || action.strip_prefix("app:").is_some_and(|id| {
            !id.is_empty() && id.len() <= 255 && !id.chars().any(char::is_control)
        })
}

/// What a gesture does now: its line in the file when the compositor would take it, else the
/// standard action.
pub(super) fn action(doc: &toml_edit::DocumentMut, gesture: &str) -> String {
    let standard = GESTURES
        .iter()
        .find(|(g, _)| *g == gesture)
        .map_or("none", |(_, a)| *a);
    doc.get(gesture)
        .and_then(toml_edit::Item::as_str)
        .filter(|a| known(gesture, a))
        .unwrap_or(standard)
        .to_owned()
}

/// How many gestures do something.
pub(super) fn in_use() -> usize {
    let doc = read_doc();
    GESTURES
        .iter()
        .filter(|(g, _)| action(&doc, g) != "none")
        .count()
}

/// Change `gestures.toml` with `f`, keeping what it does not touch, and tell the compositor.
fn change(f: impl FnOnce(&mut toml_edit::DocumentMut)) -> bool {
    let Some(path) = file() else { return false };
    let mut doc = read_doc();
    f(&mut doc);
    let Some(dir) = path.parent() else {
        return false;
    };
    let tmp = path.with_extension("toml.new");
    let ok = std::fs::create_dir_all(dir).is_ok()
        && std::fs::write(&tmp, doc.to_string()).is_ok()
        && std::fs::rename(&tmp, &path).is_ok();
    if ok {
        let _ = crate::control::send(&json!({"cmd": "reload-gestures"}));
    }
    ok
}

/// The apps that can be opened, by name.
fn apps() -> Vec<gio::AppInfo> {
    let mut all: Vec<gio::AppInfo> = gio::AppInfo::all()
        .into_iter()
        .filter(|a| a.should_show())
        .collect();
    all.sort_by_key(|a| gtk4::glib::CollationKey::from(a.display_name().as_str()));
    all
}

/// An app's id as the compositor knows it: its desktop file's name without `.desktop`.
fn app_id(a: &gio::AppInfo) -> Option<String> {
    a.id()
        .map(|id| id.trim_end_matches(".desktop").to_owned()) // text-check: not for people (file ending)
        .filter(|id| !id.is_empty())
}

/// A row with an icon at its start, its name, the value, and the arrow that says it opens a page.
fn icon_row(ui: &Ui, icon: &str, name: &str, value: &str) -> gtk4::Button {
    let b = gtk4::Button::new();
    b.add_css_class("ki-row");
    let inner = gtk4::Box::new(gtk4::Orientation::Horizontal, ui.tokens.gap as i32 * 2);
    let pic = ui.icon(icon, 5.0);
    ui.decorative(&pic);
    inner.append(&pic);
    let n = ui.text_label(name);
    n.set_hexpand(true);
    n.set_xalign(0.0);
    n.set_ellipsize(gtk4::pango::EllipsizeMode::End);
    inner.append(&n);
    let v = ui.text_label(value);
    v.set_xalign(1.0);
    inner.append(&v);
    inner.append(&ui.icon("caret-right", 5.0));
    b.set_child(Some(&inner));
    ui.named(&b, name);
    b.update_property(&[gtk4::accessible::Property::Description(value)]);
    b
}

impl SettingsTab {
    /// A gesture's name, as in the table of docs/04.
    fn gesture_name(&self, gesture: &str) -> String {
        let t = &self.text;
        match gesture {
            "edge-top" => tr!(t, "shell-gesture-edge-top"),
            "edge-bottom" => tr!(t, "shell-gesture-edge-bottom"),
            "edge-bottom-hold" => tr!(t, "shell-gesture-edge-bottom-hold"),
            "corner-bottom-right" => tr!(t, "shell-gesture-corner-right"),
            "corner-bottom-left" => tr!(t, "shell-gesture-corner-left"),
            "two-down" => tr!(t, "shell-gesture-two-down"),
            "two-up" => tr!(t, "shell-gesture-two-up"),
            "two-tap" => tr!(t, "shell-gesture-two-tap"),
            _ => tr!(t, "shell-gesture-slide-left"),
        }
    }

    /// An action's name; an app is named by itself.
    fn action_name(&self, action: &str) -> String {
        let t = &self.text;
        match action {
            "none" => tr!(t, "shell-gesture-do-none"),
            "home" => tr!(t, "shell-gesture-do-home"),
            "back" => tr!(t, "shell-gesture-do-back"),
            "recents" => tr!(t, "shell-gesture-do-recents"),
            "quick-settings" => tr!(t, "shell-gesture-do-quick-settings"),
            "screen-panel" => tr!(t, "shell-gesture-do-screen-panel"),
            "clean" => tr!(t, "shell-gesture-do-clean"),
            "next-refresh-mode" => tr!(t, "shell-gesture-do-next-refresh"),
            "light" => tr!(t, "shell-gesture-do-light"),
            "dark" => tr!(t, "shell-gesture-do-dark"),
            "rotate" => tr!(t, "shell-gesture-do-rotate"),
            "sleep" => tr!(t, "shell-gesture-do-sleep"),
            "screenshot" => tr!(t, "shell-gesture-do-screenshot"),
            "light-level" => tr!(t, "shell-gesture-do-light-level"),
            "warmth-level" => tr!(t, "shell-gesture-do-warmth-level"),
            "reading-mode" => tr!(t, "shell-gesture-do-reading-mode"),
            other => {
                let id = other.strip_prefix("app:").unwrap_or(other);
                apps()
                    .into_iter()
                    .find(|a| app_id(a).as_deref() == Some(id))
                    .map_or_else(|| id.to_owned(), |a| a.display_name().to_string())
            }
        }
    }

    /// The Gestures row's value, such as "6 in use".
    pub(super) fn gestures_words(&self) -> String {
        tr!(self.text, "shell-gestures-in-use", count = in_use())
    }

    /// Gestures (`Gestures.png`).
    pub(super) fn gestures_page(self: &Rc<Self>, ui: &Ui, page: &gtk4::Box) {
        let t = &self.text;
        page.append(&self.title_row(ui, &tr!(t, "shell-gestures-title")));
        let doc = read_doc();
        let panel = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
        panel.add_css_class("ki-group");
        panel.set_overflow(gtk4::Overflow::Hidden);
        for (i, ((g, _), icon)) in GESTURES.iter().zip(ICONS).enumerate() {
            let b = icon_row(
                ui,
                icon,
                &self.gesture_name(g),
                &self.action_name(&action(&doc, g)),
            );
            self.opens(&b, Screen::GestureAction { at: i });
            panel.append(&b);
        }
        page.append(&panel);

        let panel = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
        panel.add_css_class("ki-group");
        panel.set_overflow(gtk4::Overflow::Hidden);
        let in_apps = doc
            .get("in-apps")
            .and_then(toml_edit::Item::as_bool)
            .unwrap_or(true);
        let row = ui.switch_row(&tr!(t, "shell-gestures-in-apps"), in_apps);
        if let Some(sw) = row.last_child().and_downcast::<gtk4::ToggleButton>() {
            let me = Rc::clone(self);
            sw.connect_toggled(move |s| {
                let on = s.is_active();
                if !change(|doc| {
                    doc.insert("in-apps", toml_edit::value(on));
                }) {
                    me.note
                        .replace(Some(tr!(me.text, "shell-gestures-not-saved")));
                    me.redraw();
                }
            });
        }
        panel.append(&row);
        let edge = doc
            .get("edge-size")
            .and_then(toml_edit::Item::as_str)
            .filter(|e| EDGES.contains(e))
            .unwrap_or("normal");
        let b = ui.row(&tr!(t, "shell-gestures-edge"), &self.edge_name(edge), true);
        self.opens(&b, Screen::GestureEdge);
        panel.append(&b);
        let b = ui.row(&tr!(t, "shell-gestures-standard"), "", true);
        let me = Rc::clone(self);
        b.connect_clicked(move |_| {
            // Every gesture, Use Gestures Inside Apps and the edge size; each app's own section
            // and press and hold stay as they are.
            let saved = change(|doc| {
                for (g, _) in GESTURES {
                    doc.remove(g);
                }
                doc.remove("in-apps");
                doc.remove("edge-size");
            });
            me.note.replace(Some(if saved {
                tr!(me.text, "shell-gestures-standard-done")
            } else {
                tr!(me.text, "shell-gestures-not-saved")
            }));
            me.redraw();
        });
        panel.append(&b);
        page.append(&panel);
        if let Some(n) = self.note.borrow().clone() {
            page.append(&ui.paragraph(&n));
        }
    }

    fn edge_name(&self, edge: &str) -> String {
        match edge {
            "small" => tr!(self.text, "shell-gestures-edge-small"),
            "large" => tr!(self.text, "shell-gestures-edge-large"),
            _ => tr!(self.text, "shell-gestures-edge-normal"),
        }
    }

    /// What one gesture does (`GestureAction.png`), with Open an App last.
    pub(super) fn gesture_action_page(self: &Rc<Self>, ui: &Ui, page: &gtk4::Box, at: usize) {
        let t = &self.text;
        let Some((gesture, _)) = GESTURES.get(at).copied() else {
            return;
        };
        page.append(&self.title_row(ui, &self.gesture_name(gesture)));
        let now = action(&read_doc(), gesture);
        let mut keys: Vec<&str> = ACTIONS.to_vec();
        if gesture == "slide-left" {
            keys.extend(SLIDE_ACTIONS);
        }
        let panel = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
        panel.add_css_class("ki-group");
        panel.set_overflow(gtk4::Overflow::Hidden);
        panel.add_css_class("ki-compact");
        let mut first: Option<gtk4::CheckButton> = None;
        for key in keys {
            let chosen = key == now;
            let note = match key {
                "light" | "dark" => tr!(t, "shell-gesture-on-or-off"),
                "light-level" | "warmth-level" => tr!(t, "shell-gesture-follows"),
                _ => String::new(),
            };
            let b = ui.choice(
                &Choice {
                    name: self.action_name(key),
                    note,
                },
                chosen,
                first.as_ref(),
            );
            b.add_css_class("ki-row");
            first.get_or_insert_with(|| b.clone());
            let me = Rc::clone(self);
            b.connect_toggled(move |b| {
                if b.is_active() && !chosen {
                    me.set_gesture(gesture, key);
                }
            });
            panel.append(&b);
        }
        // Open an App: chosen when an app is set, with its name; the list opens from it.
        let app = now.starts_with("app:");
        let b = ui.choice(
            &Choice {
                name: tr!(t, "shell-gesture-do-app"),
                note: if app {
                    self.action_name(&now)
                } else {
                    tr!(t, "shell-gesture-choose")
                },
            },
            app,
            first.as_ref(),
        );
        b.add_css_class("ki-row");
        let me = Rc::clone(self);
        b.connect_toggled(move |b| {
            if b.is_active() {
                me.open(Screen::GestureApp { at });
            }
        });
        panel.append(&b);
        page.append(&panel);
        if let Some(n) = self.note.borrow().clone() {
            page.append(&ui.paragraph(&n));
        }
    }

    /// Set what `gesture` does, then go back to Gestures.
    fn set_gesture(self: &Rc<Self>, gesture: &'static str, action: &str) {
        let a = action.to_owned();
        if change(|doc| {
            doc.insert(gesture, toml_edit::value(a));
        }) {
            self.back();
        } else {
            self.note
                .replace(Some(tr!(self.text, "shell-gestures-not-saved")));
            self.redraw();
        }
    }

    /// The app a gesture opens.
    pub(super) fn gesture_app_page(self: &Rc<Self>, ui: &Ui, page: &gtk4::Box, at: usize) {
        let t = &self.text;
        let Some((gesture, _)) = GESTURES.get(at).copied() else {
            return;
        };
        page.append(&self.title_row(ui, &tr!(t, "shell-gesture-do-app")));
        let list: Vec<(String, String)> = apps()
            .iter()
            .filter_map(|a| app_id(a).map(|id| (a.display_name().to_string(), id)))
            .collect();
        if list.is_empty() {
            page.append(&ui.paragraph(&tr!(t, "shell-gesture-no-apps")));
            return;
        }
        let now = action(&read_doc(), gesture);
        let panel = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
        panel.add_css_class("ki-group");
        panel.set_overflow(gtk4::Overflow::Hidden);
        panel.add_css_class("ki-compact");
        let mut first: Option<gtk4::CheckButton> = None;
        for (name, id) in list {
            let key = format!("app:{id}"); // text-check: not for people (file value)
            let chosen = key == now;
            let b = ui.choice(
                &Choice {
                    name,
                    note: String::new(),
                },
                chosen,
                first.as_ref(),
            );
            b.add_css_class("ki-row");
            first.get_or_insert_with(|| b.clone());
            let me = Rc::clone(self);
            b.connect_toggled(move |b| {
                if b.is_active() && !chosen && me.set_gesture_quietly(gesture, &key) {
                    // Back past the actions page too, to Gestures.
                    me.back();
                    me.back();
                }
            });
            panel.append(&b);
        }
        page.append(&panel);
    }

    /// Set what `gesture` does; false and a note when it could not be saved.
    fn set_gesture_quietly(self: &Rc<Self>, gesture: &'static str, action: &str) -> bool {
        let a = action.to_owned();
        let ok = change(|doc| {
            doc.insert(gesture, toml_edit::value(a));
        });
        if !ok {
            self.note
                .replace(Some(tr!(self.text, "shell-gestures-not-saved")));
            self.redraw();
        }
        ok
    }

    /// Edge size: Small, Normal or Large, with how wide each is.
    pub(super) fn gesture_edge_page(self: &Rc<Self>, ui: &Ui, page: &gtk4::Box) {
        let t = &self.text;
        page.append(&self.title_row(ui, &tr!(t, "shell-gestures-edge")));
        let now = read_doc()
            .get("edge-size")
            .and_then(toml_edit::Item::as_str)
            .filter(|e| EDGES.contains(e))
            .unwrap_or("normal")
            .to_owned();
        let panel = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
        panel.add_css_class("ki-group");
        panel.set_overflow(gtk4::Overflow::Hidden);
        let mut first: Option<gtk4::CheckButton> = None;
        for (key, mm) in EDGES.into_iter().zip([3, 5, 8]) {
            let chosen = key == now;
            let b = ui.choice(
                &Choice {
                    name: self.edge_name(key),
                    note: tr!(t, "shell-gestures-edge-mm", mm = mm),
                },
                chosen,
                first.as_ref(),
            );
            b.add_css_class("ki-row");
            first.get_or_insert_with(|| b.clone());
            let me = Rc::clone(self);
            b.connect_toggled(move |b| {
                if b.is_active() && !chosen {
                    if change(|doc| {
                        doc.insert("edge-size", toml_edit::value(key));
                    }) {
                        me.back();
                    } else {
                        me.note
                            .replace(Some(tr!(me.text, "shell-gestures-not-saved")));
                        me.redraw();
                    }
                }
            });
            panel.append(&b);
        }
        page.append(&panel);
        page.append(&ui.paragraph(&tr!(t, "shell-gestures-edge-note")));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn actions_follow_the_file_and_fall_back_to_the_standard_ones() {
        let doc: toml_edit::DocumentMut = "two-tap = \"rotate\"\nedge-top = \"light-level\"\n\
             slide-left = \"warmth-level\"\ntwo-up = \"app:org.koreader.KOReader\"\n\
             [app.\"org.example.Draw\"]\noff = true\n"
            .parse()
            .unwrap_or_default();
        assert_eq!(action(&doc, "two-tap"), "rotate");
        // Only a slide follows the finger; anything else not taken is the standard action.
        assert_eq!(action(&doc, "edge-top"), "quick-settings");
        assert_eq!(action(&doc, "slide-left"), "warmth-level");
        assert_eq!(action(&doc, "two-up"), "app:org.koreader.KOReader");
        assert_eq!(action(&doc, "edge-bottom"), "home");
        let empty = toml_edit::DocumentMut::new();
        let used = GESTURES
            .iter()
            .filter(|(g, _)| action(&empty, g) != "none")
            .count();
        assert_eq!(used, 6, "the standard set uses six gestures (Gestures.png)");
    }
}
