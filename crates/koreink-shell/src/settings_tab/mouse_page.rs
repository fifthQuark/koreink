// SPDX-License-Identifier: MIT OR Apache-2.0
//! Settings > Mouse and Touchpad (docs/04, "Mouse and touchpad"; D96): pointer speed, the main
//! button, natural scrolling and, with a touchpad, tap to click. The row and page appear while a
//! mouse or touchpad is connected. Choices are saved in `~/.config/koreink/mouse.toml`, which the
//! compositor reads again after each change.

use std::path::PathBuf;
use std::rc::Rc;

use gtk4::prelude::*;
use koreink_text::tr;
use serde_json::json;

use super::SettingsTab;
use crate::control::Mouse;
use crate::ui::{Group, Ui};

/// Speeds as `mouse.toml` names them, in the order shown.
const SPEEDS: [&str; 3] = ["slow", "normal", "fast"];

/// The file the compositor reads.
fn file() -> Option<PathBuf> {
    crate::settings::path().and_then(|p| p.parent().map(|d| d.join("mouse.toml")))
}

/// What `mouse.toml` says now, as (speed, left-handed, natural scrolling, tap to click), with the
/// compositor's standard values for anything missing.
fn saved() -> (String, bool, bool, bool) {
    let doc = file()
        .and_then(|p| std::fs::read_to_string(p).ok())
        .and_then(|t| t.parse::<toml_edit::DocumentMut>().ok())
        .unwrap_or_default();
    let flag = |k: &str, standard: bool| {
        doc.get(k)
            .and_then(toml_edit::Item::as_bool)
            .unwrap_or(standard)
    };
    let speed = doc
        .get("speed")
        .and_then(toml_edit::Item::as_str)
        .filter(|s| SPEEDS.contains(s))
        .unwrap_or("normal")
        .to_owned();
    (
        speed,
        flag("left-handed", false),
        flag("natural-scrolling", false),
        flag("tap-to-click", true),
    )
}

/// Change `mouse.toml` with `f`, keeping what it does not touch, and tell the compositor.
fn change(f: impl FnOnce(&mut toml_edit::DocumentMut)) -> std::io::Result<()> {
    let path = file().ok_or_else(|| std::io::Error::other("HOME"))?; // text-check: not for people (an error kind)
    let mut doc = std::fs::read_to_string(&path)
        .ok()
        .and_then(|t| t.parse::<toml_edit::DocumentMut>().ok())
        .unwrap_or_default();
    f(&mut doc);
    let dir = path.parent().ok_or_else(|| std::io::Error::other("HOME"))?; // text-check: not for people (an error kind)
    std::fs::create_dir_all(dir)?;
    let tmp = path.with_extension("toml.new");
    std::fs::write(&tmp, doc.to_string())?;
    std::fs::rename(&tmp, &path)?;
    let _ = crate::control::send(&json!({"cmd": "reload-mouse"}));
    Ok(())
}

impl SettingsTab {
    /// The compositor's report on mice and touchpads.
    pub fn set_mouse(&self, m: &Mouse) {
        let was = self.mouse.replace(m.clone());
        if was.devices.is_empty() != m.devices.is_empty() || was.touchpad != m.touchpad {
            self.redraw();
        }
    }

    /// True while a mouse or touchpad is connected, so Settings shows its row.
    pub(super) fn has_mouse(&self) -> bool {
        !self.mouse.borrow().devices.is_empty()
    }

    fn speed_name(&self, word: &str) -> String {
        let t = &self.text;
        match word {
            "slow" => tr!(t, "shell-mouse-slow"),
            "fast" => tr!(t, "shell-mouse-fast"),
            _ => tr!(t, "shell-mouse-normal"),
        }
    }

    /// The row's value in Settings: the pointer speed.
    pub(super) fn mouse_words(&self) -> String {
        self.speed_name(&saved().0)
    }

    /// Save one change and draw the page again, or say why it was not saved.
    fn mouse_change(self: &Rc<Self>, f: impl FnOnce(&mut toml_edit::DocumentMut)) {
        if let Err(e) = change(f) {
            self.note.replace(Some(tr!(
                self.text,
                "shell-not-saved",
                reason = e.to_string()
            )));
        }
        self.redraw();
    }

    /// A heading with its choice under it, kept together on one page.
    fn headed(&self, ui: &Ui, heading: &str, choice: gtk4::Widget) -> gtk4::Widget {
        let b = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
        let h = ui.heading(heading);
        h.add_css_class("ki-group-heading");
        b.append(&h);
        b.append(&choice);
        b.upcast()
    }

    pub(super) fn mouse_page(self: &Rc<Self>, ui: &Ui, page: &gtk4::Box, height: i32) {
        let t = &self.text;
        let (speed, left_handed, natural, tap) = saved();
        page.append(&self.title_row(ui, &tr!(t, "shell-mouse-title")));
        let mut parts: Vec<gtk4::Widget> = Vec::new();

        let names: Vec<String> = SPEEDS.iter().map(|s| self.speed_name(s)).collect();
        let at = SPEEDS.iter().position(|s| *s == speed).unwrap_or(1);
        let me = Rc::clone(self);
        parts.push(self.headed(
            ui,
            &tr!(t, "shell-mouse-speed"),
            self.pick_one(
                ui,
                &names,
                at,
                self.width.get(),
                Rc::new(move |i| {
                    if let Some(word) = SPEEDS.get(i) {
                        me.mouse_change(|doc| {
                            doc.insert("speed", toml_edit::value(*word));
                        });
                    }
                }),
            ),
        ));

        let names = [tr!(t, "shell-mouse-left"), tr!(t, "shell-mouse-right")];
        let me = Rc::clone(self);
        let buttons = self.pick_one(
            ui,
            &names,
            usize::from(left_handed),
            self.width.get(),
            Rc::new(move |i| {
                me.mouse_change(|doc| {
                    doc.insert("left-handed", toml_edit::value(i == 1));
                });
            }),
        );
        // Left and Right name the mouse's own buttons, so they stay where those are, also in
        // right-to-left languages.
        buttons.set_direction(gtk4::TextDirection::Ltr);
        parts.push(self.headed(ui, &tr!(t, "shell-mouse-main-button"), buttons));

        let mut rows: Vec<gtk4::Widget> = Vec::new();
        let switch = |name: &str, key: &'static str, on: bool| {
            let row = ui.switch_row(name, on);
            if let Some(sw) = row.last_child().and_downcast::<gtk4::ToggleButton>() {
                let me = Rc::clone(self);
                sw.connect_toggled(move |s| {
                    let on = s.is_active();
                    me.mouse_change(|doc| {
                        doc.insert(key, toml_edit::value(on));
                    });
                });
            }
            row
        };
        rows.push(switch(&tr!(t, "shell-mouse-natural"), "natural-scrolling", natural).upcast());
        if self.mouse.borrow().touchpad {
            rows.push(switch(&tr!(t, "shell-mouse-tap"), "tap-to-click", tap).upcast());
        }
        parts.push(
            ui.list(vec![Group {
                heading: None,
                rows,
            }])
            .upcast(),
        );

        for words in [tr!(t, "shell-mouse-edges"), tr!(t, "shell-mouse-wheel")] {
            let note = self.para(ui, &words);
            note.add_css_class("ki-note");
            parts.push(note.upcast());
        }
        let me = Rc::clone(self);
        let go: Rc<dyn Fn(u32)> = Rc::new(move |n| {
            me.sub_page.set(n);
            me.redraw();
        });
        self.paged(ui, page, parts, height, &self.sub_page, go);
    }
}
