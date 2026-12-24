// SPDX-License-Identifier: MIT OR Apache-2.0
//! Settings > Page Turn Buttons (docs/04, "Page turn buttons"; D74): Reverse the Buttons for
//! this device and for each remote, Follow How I Hold It, and Set Up by Pressing. Choices are
//! saved in `~/.config/koreink/buttons.toml`, which the compositor reads again after each change.

use std::path::PathBuf;
use std::rc::Rc;

use gtk4::prelude::*;
use koreink_text::tr;
use serde_json::json;

use super::{Screen, SettingsTab};
use crate::control::PageButtons;
use crate::shell::send;
use crate::ui::{Group, Ui};

/// Where set-up is.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub(super) enum Setup {
    /// Waiting for the button for next page.
    #[default]
    Next,
    /// Waiting for the button for previous page, on `device`, whose next is `next`.
    Previous { device: String, next: u32 },
    /// Saved for `device`.
    Done { device: String },
    /// Saving failed.
    NotSaved,
}

/// The file the compositor reads (docs/04).
fn file() -> Option<PathBuf> {
    crate::settings::path().and_then(|p| p.parent().map(|d| d.join("buttons.toml")))
}

/// Change `buttons.toml` with `f`, keeping what it does not touch, and tell the compositor.
fn change(f: impl FnOnce(&mut toml_edit::DocumentMut)) -> bool {
    let Some(path) = file() else { return false };
    let mut doc = std::fs::read_to_string(&path)
        .ok()
        .and_then(|t| t.parse::<toml_edit::DocumentMut>().ok())
        .unwrap_or_default();
    f(&mut doc);
    let Some(dir) = path.parent() else {
        return false;
    };
    let tmp = path.with_extension("toml.new");
    let ok = std::fs::create_dir_all(dir).is_ok()
        && std::fs::write(&tmp, doc.to_string()).is_ok()
        && std::fs::rename(&tmp, &path).is_ok();
    if ok {
        let _ = crate::control::send(&json!({"cmd": "reload-buttons"}));
    }
    ok
}

/// The table for one device, made if missing.
fn device_table<'a>(
    doc: &'a mut toml_edit::DocumentMut,
    name: &str,
) -> Option<&'a mut toml_edit::Table> {
    if !doc.get("device").is_some_and(toml_edit::Item::is_table) {
        let mut t = toml_edit::Table::new();
        t.set_implicit(true);
        doc.insert("device", toml_edit::Item::Table(t));
    }
    let devices = doc["device"].as_table_mut()?;
    if !devices.get(name).is_some_and(toml_edit::Item::is_table) {
        devices.insert(name, toml_edit::Item::Table(toml_edit::Table::new()));
    }
    devices[name].as_table_mut()
}

impl SettingsTab {
    /// The compositor's report on page buttons.
    pub fn set_page_buttons(&self, b: &PageButtons) {
        let was = self.page_buttons.replace(b.clone());
        if was != *b
            && matches!(
                self.stack.borrow().last(),
                None | Some(Screen::PageButtons | Screen::ButtonSetup)
            )
        {
            self.redraw();
        }
    }

    /// A key pressed while set-up listens.
    pub fn button_pressed(&self, device: &str, code: u32) {
        if !matches!(self.stack.borrow().last(), Some(Screen::ButtonSetup)) {
            return;
        }
        let now = self.setup.borrow().clone();
        let next = match now {
            Setup::Next => Setup::Previous {
                device: device.to_owned(),
                next: code,
            },
            Setup::Previous { device: d, next } if d == device && next != code => {
                let saved = change(|doc| {
                    if let Some(t) = device_table(doc, device) {
                        t.insert("next", toml_edit::value(i64::from(next)));
                        t.insert("previous", toml_edit::value(i64::from(code)));
                    }
                });
                if saved {
                    Setup::Done { device: d }
                } else {
                    Setup::NotSaved
                }
            }
            // Another device or the same button: wait for the right one. The compositor stops
            // listening after two presses, so listen again.
            Setup::Previous { .. } => {
                send(&self.text, &json!({"cmd": "learn-buttons", "value": true}));
                self.note
                    .replace(Some(tr!(self.text, "shell-buttons-same-device")));
                now
            }
            other => other,
        };
        self.setup.replace(next);
        self.redraw();
    }

    /// Leaving set-up stops the listening.
    pub(super) fn stop_setup(&self) {
        send(&self.text, &json!({"cmd": "learn-buttons", "value": false}));
    }

    /// The row's value in Settings: Reversed, or Standard.
    pub(super) fn buttons_words(&self) -> String {
        let b = self.page_buttons.borrow();
        let reversed = b
            .built_in
            .iter()
            .any(|d| b.chosen.get(d).is_some_and(|c| c.reverse));
        if reversed {
            tr!(self.text, "shell-buttons-reversed")
        } else {
            tr!(self.text, "shell-buttons-standard")
        }
    }

    pub(super) fn buttons_page(self: &Rc<Self>, ui: &Ui, page: &gtk4::Box) {
        let t = &self.text;
        page.append(&self.title_row(ui, &tr!(t, "shell-buttons-title")));
        let b = self.page_buttons.borrow().clone();
        let mut groups = Vec::new();

        // This device's own buttons.
        if !b.built_in.is_empty() {
            let reversed = b
                .built_in
                .iter()
                .any(|d| b.chosen.get(d).is_some_and(|c| c.reverse));
            let rev = self.reverse_row(ui, b.built_in.clone(), reversed);
            let follow = ui.switch_row(&tr!(t, "shell-buttons-follow"), b.follow);
            if let Some(sw) = follow.last_child().and_downcast::<gtk4::ToggleButton>() {
                let me = Rc::clone(self);
                sw.connect_toggled(move |s| {
                    let on = s.is_active();
                    if !change(|doc| {
                        doc.insert("follow", toml_edit::value(on));
                    }) {
                        me.note
                            .replace(Some(tr!(me.text, "shell-buttons-not-saved")));
                        me.redraw();
                    }
                });
            }
            groups.push(Group {
                heading: Some(tr!(t, "shell-buttons-this-device")),
                rows: vec![rev.upcast(), follow.upcast()],
            });
        }
        // Each remote that was set up.
        for (name, c) in &b.chosen {
            if b.built_in.contains(name) {
                continue;
            }
            let rev = self.reverse_row(ui, vec![name.clone()], c.reverse);
            groups.push(Group {
                heading: Some(name.clone()),
                rows: vec![rev.upcast()],
            });
        }
        if !groups.is_empty() {
            page.append(&ui.list(groups));
        }
        let setup = ui.row(&tr!(t, "shell-buttons-setup"), "", true);
        self.opens(&setup, Screen::ButtonSetup);
        page.append(&ui.list(vec![Group {
            heading: None,
            rows: vec![setup.upcast()],
        }]));
        page.append(&self.para(ui, &tr!(t, "shell-buttons-about")));
        if b.chosen.keys().any(|n| !b.built_in.contains(n)) || b.built_in.is_empty() {
            page.append(&self.para(ui, &tr!(t, "shell-buttons-remote-about")));
        }
    }

    /// Reverse the Buttons, saved for each of `devices`.
    fn reverse_row(self: &Rc<Self>, ui: &Ui, devices: Vec<String>, on: bool) -> gtk4::Box {
        let row = ui.switch_row(&tr!(self.text, "shell-buttons-reverse"), on);
        if let Some(sw) = row.last_child().and_downcast::<gtk4::ToggleButton>() {
            let me = Rc::clone(self);
            sw.connect_toggled(move |s| {
                let on = s.is_active();
                let saved = change(|doc| {
                    for d in &devices {
                        if let Some(t) = device_table(doc, d) {
                            t.insert("reverse", toml_edit::value(on));
                        }
                    }
                });
                if !saved {
                    me.note
                        .replace(Some(tr!(me.text, "shell-buttons-not-saved")));
                    me.redraw();
                }
            });
        }
        row
    }

    /// Set Up by Pressing: next, then previous, on one device.
    pub(super) fn button_setup_page(self: &Rc<Self>, ui: &Ui, page: &gtk4::Box) {
        let t = &self.text;
        page.append(&self.title_row(ui, &tr!(t, "shell-buttons-setup")));
        let step = self.setup.borrow().clone();
        let (big, small) = match &step {
            Setup::Next => (
                tr!(t, "shell-buttons-press-next"),
                tr!(t, "shell-buttons-press-about"),
            ),
            Setup::Previous { device, .. } => (
                tr!(t, "shell-buttons-press-previous"),
                tr!(t, "shell-buttons-got-next", device = device.clone()),
            ),
            Setup::Done { device } => (
                tr!(t, "shell-buttons-done"),
                tr!(t, "shell-buttons-saved", device = device.clone()),
            ),
            Setup::NotSaved => (tr!(t, "shell-buttons-not-saved"), String::new()),
        };
        let box_ = gtk4::Box::new(gtk4::Orientation::Vertical, ui.tokens.gap as i32 * 2);
        box_.add_css_class("ki-group");
        box_.set_vexpand(true);
        let margin = ui.tokens.gap as i32 * 2;
        let h = ui.heading(&big);
        h.set_wrap(true);
        h.set_xalign(0.5);
        h.set_margin_start(margin);
        h.set_margin_end(margin);
        h.set_justify(gtk4::Justification::Center);
        h.set_valign(gtk4::Align::End);
        h.set_vexpand(true);
        box_.append(&h);
        if !small.is_empty() {
            let p = ui.paragraph(&small);
            p.set_wrap(true);
            p.set_xalign(0.5);
            p.set_margin_start(margin);
            p.set_margin_end(margin);
            p.set_justify(gtk4::Justification::Center);
            p.set_halign(gtk4::Align::Center);
            p.set_valign(gtk4::Align::Start);
            p.set_vexpand(true);
            box_.append(&p);
        }
        page.append(&box_);
        let again = matches!(step, Setup::Done { .. } | Setup::NotSaved);
        let words = if again {
            tr!(t, "shell-buttons-again")
        } else {
            tr!(t, "shell-buttons-start-over")
        };
        let b = ui.button(&words, false);
        b.set_halign(gtk4::Align::Center);
        b.set_margin_bottom(ui.tokens.gap as i32 * 2);
        let me = Rc::clone(self);
        b.connect_clicked(move |_| me.start_setup());
        page.append(&b);
    }

    /// Listen for the button for next page.
    pub(super) fn start_setup(self: &Rc<Self>) {
        self.setup.replace(Setup::Next);
        self.note.replace(None);
        send(&self.text, &json!({"cmd": "learn-buttons", "value": true}));
        self.redraw();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_device_table_is_added_and_others_kept() {
        let mut doc = "follow = false\n[device.\"Old Turner\"]\nnext = 1\n"
            .parse::<toml_edit::DocumentMut>()
            .unwrap();
        device_table(&mut doc, "gpio-keys")
            .unwrap()
            .insert("reverse", toml_edit::value(true));
        let text = doc.to_string();
        assert!(text.contains("follow = false"), "{text}");
        assert!(text.contains("[device.\"Old Turner\"]"), "{text}");
        assert!(text.contains("[device.gpio-keys]"), "{text}");
        assert!(text.contains("reverse = true"), "{text}");
        let mut empty = toml_edit::DocumentMut::new();
        device_table(&mut empty, "A Turner")
            .unwrap()
            .insert("next", toml_edit::value(109));
        assert!(empty.to_string().contains("next = 109"));
    }
}
