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

/// Whether Power and Page Down together take a screenshot (docs/25): on unless turned off.
pub(super) fn power_screenshot() -> bool {
    file()
        .and_then(|p| std::fs::read_to_string(p).ok())
        .and_then(|t| t.parse::<toml_edit::DocumentMut>().ok())
        .and_then(|d| d.get("power_screenshot").and_then(toml_edit::Item::as_bool))
        .unwrap_or(true)
}

/// Turn Power and Page Down screenshots on or off. False when it could not be saved.
pub(super) fn set_power_screenshot(on: bool) -> bool {
    change(|doc| {
        doc.insert("power_screenshot", toml_edit::value(on)); // text-check: not for people (a setting's key)
    })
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
        let has_own = !b.built_in.is_empty();
        // This Device or Remote, as in the design; without buttons of its own, Remote alone.
        let remote = !has_own || self.buttons_remote.get();
        if has_own {
            let names = [
                tr!(t, "shell-buttons-this-device"),
                tr!(t, "shell-buttons-remote"),
            ];
            let seg = ui.segments(&names, usize::from(remote));
            let mut c = seg.first_child();
            let mut i = 0;
            while let Some(w) = c {
                c = w.next_sibling();
                if let Ok(button) = w.downcast::<gtk4::Button>() {
                    let me = Rc::clone(self);
                    let to_remote = i == 1;
                    button.connect_clicked(move |_| {
                        me.buttons_remote.set(to_remote);
                        me.redraw();
                    });
                }
                i += 1;
            }
            page.append(&seg);
        }
        let setup = ui.row(&tr!(t, "shell-buttons-setup"), "", true);
        self.opens(&setup, Screen::ButtonSetup);
        if !remote {
            page.append(&self.buttons_picture_panel(ui, &b));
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
            let reversed = b
                .built_in
                .iter()
                .any(|d| b.chosen.get(d).is_some_and(|c| c.reverse));
            let rev = self.reverse_row(ui, b.built_in.clone(), reversed);
            page.append(&ui.list(vec![Group {
                heading: None,
                rows: vec![follow.upcast(), rev.upcast(), setup.upcast()],
            }]));
            return;
        }
        // Remote: each page turner that was set up, then Set Up by Pressing.
        let mut groups = Vec::new();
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
        groups.push(Group {
            heading: None,
            rows: vec![setup.upcast()],
        });
        page.append(&ui.list(groups));
        page.append(&self.para(ui, &tr!(t, "shell-buttons-remote-about")));
    }

    /// The device with its buttons, next filled, the key to the picture, and Turn the Device.
    fn buttons_picture_panel(self: &Rc<Self>, ui: &Ui, b: &PageButtons) -> gtk4::Box {
        let t = &self.text;
        // Turn the Device turns it clockwise, as the person would. The picture then turns the
        // other way to stay upright, so the previews go 0, 270, 180, 90 degrees.
        let turn = [0, 3, 2, 1]
            .get(self.buttons_turn.get() % 4)
            .copied()
            .unwrap_or(0);
        let panel = gtk4::Box::new(gtk4::Orientation::Horizontal, ui.tokens.gap as i32 * 2);
        panel.add_css_class("ki-group");
        panel.set_overflow(gtk4::Overflow::Hidden);
        panel.add_css_class("ki-buttons-picture");
        let margin = ui.tokens.gap as i32 * 2;
        let picture = device_picture(ui, &b.preview, turn, true);
        picture.set_margin_top(margin);
        picture.set_margin_bottom(margin);
        picture.set_margin_start(margin);
        picture.set_hexpand(true);
        panel.append(&picture);
        let side = gtk4::Box::new(gtk4::Orientation::Vertical, ui.tokens.gap as i32);
        side.set_valign(gtk4::Align::Center);
        side.set_margin_end(margin);
        for (filled, words) in [
            (true, tr!(t, "shell-buttons-next-page")),
            (false, tr!(t, "shell-buttons-previous-page")),
        ] {
            let line = gtk4::Box::new(gtk4::Orientation::Horizontal, ui.tokens.gap as i32);
            line.append(&swatch(ui, filled));
            let l = ui.text_label(&words);
            l.set_xalign(0.0);
            line.append(&l);
            side.append(&line);
        }
        let turn_b = gtk4::Button::new();
        turn_b.add_css_class("ki-button");
        let inner = gtk4::Box::new(gtk4::Orientation::Horizontal, ui.tokens.gap as i32);
        inner.set_halign(gtk4::Align::Center);
        inner.append(&ui.icon("device-rotate", 5.0));
        inner.append(&ui.text_label(&tr!(t, "shell-buttons-turn")));
        turn_b.set_child(Some(&inner));
        ui.named(&turn_b, &tr!(t, "shell-buttons-turn"));
        let me = Rc::clone(self);
        turn_b.connect_clicked(move |_| {
            me.buttons_turn.set((me.buttons_turn.get() + 1) % 4);
            me.redraw();
        });
        side.append(&turn_b);
        panel.append(&side);
        panel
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

    /// Set Up Buttons: next, then previous, on one device (design `ButtonsSetup`).
    pub(super) fn button_setup_page(self: &Rc<Self>, ui: &Ui, page: &gtk4::Box) {
        let t = &self.text;
        page.append(&self.title_row(ui, &tr!(t, "shell-buttons-setup-title")));
        let step = self.setup.borrow().clone();
        let (big, small) = match &step {
            Setup::Next => (
                tr!(t, "shell-buttons-press-next"),
                tr!(t, "shell-buttons-step", step = 1),
            ),
            Setup::Previous { device, .. } => (
                tr!(t, "shell-buttons-press-previous"),
                format!(
                    "{}\n{}",
                    tr!(t, "shell-buttons-step", step = 2),
                    tr!(t, "shell-buttons-got-next", device = device.clone())
                ),
            ),
            Setup::Done { device } => (
                tr!(t, "shell-buttons-done"),
                tr!(t, "shell-buttons-saved", device = device.clone()),
            ),
            Setup::NotSaved => (tr!(t, "shell-buttons-not-saved"), String::new()),
        };
        let margin = ui.tokens.gap as i32 * 2;
        let col = gtk4::Box::new(gtk4::Orientation::Vertical, ui.tokens.gap as i32 * 2);
        col.set_vexpand(true);
        col.set_valign(gtk4::Align::Center);
        let h = ui.heading(&big);
        h.add_css_class("ki-message-title");
        h.set_wrap(true);
        h.set_xalign(0.5);
        h.set_margin_start(margin);
        h.set_margin_end(margin);
        h.set_justify(gtk4::Justification::Center);
        col.append(&h);
        if !small.is_empty() {
            let p = ui.paragraph(&small);
            p.set_wrap(true);
            p.set_xalign(0.5);
            p.set_margin_start(margin);
            p.set_margin_end(margin);
            p.set_justify(gtk4::Justification::Center);
            col.append(&p);
        }
        let b = self.page_buttons.borrow().clone();
        if !b.preview.is_empty() && !matches!(step, Setup::NotSaved) {
            let picture = device_picture(ui, &b.preview, 0, false);
            picture.set_halign(gtk4::Align::Center);
            picture.set_margin_top(margin);
            col.append(&picture);
        }
        page.append(&col);
        let finished = matches!(step, Setup::Done { .. } | Setup::NotSaved);
        let words = if finished {
            tr!(t, "shell-buttons-finished")
        } else {
            tr!(t, "shell-buttons-cancel")
        };
        let done = ui.button(&words, false);
        done.set_size_request(ui.px(60.0), -1);
        done.set_halign(gtk4::Align::Center);
        done.set_margin_bottom(margin);
        let me = Rc::clone(self);
        done.connect_clicked(move |_| me.back());
        page.append(&done);
    }

    /// Listen for the button for next page.
    pub(super) fn start_setup(self: &Rc<Self>) {
        self.setup.replace(Setup::Next);
        self.note.replace(None);
        send(&self.text, &json!({"cmd": "learn-buttons", "value": true}));
        self.redraw();
    }
}

/// A small square: filled for next page, outlined for previous.
fn swatch(ui: &Ui, filled: bool) -> gtk4::DrawingArea {
    let a = gtk4::DrawingArea::new();
    let size = ui.px(5.0);
    a.set_content_width(size);
    a.set_content_height(size);
    a.set_valign(gtk4::Align::Center);
    let (fg, bg) = (ui.tokens.colors.text, ui.tokens.colors.background);
    let line = f64::from(ui.tokens.border.max(1));
    a.set_draw_func(move |_, cr, w, h| {
        rounded(
            cr,
            line / 2.0,
            line / 2.0,
            f64::from(w) - line,
            f64::from(h) - line,
            4.0,
        );
        set(cr, if filled { fg } else { bg });
        let _ = cr.fill_preserve();
        set(cr, fg);
        cr.set_line_width(line);
        let _ = cr.stroke();
    });
    ui.decorative(&a);
    a
}

fn set(cr: &gtk4::cairo::Context, c: crate::theme::Rgb) {
    let [r, g, b] = c.0;
    cr.set_source_rgb(
        f64::from(r) / 255.0,
        f64::from(g) / 255.0,
        f64::from(b) / 255.0,
    );
}

fn rounded(cr: &gtk4::cairo::Context, x: f64, y: f64, w: f64, h: f64, r: f64) {
    let r = r.min(w / 2.0).min(h / 2.0).max(0.0);
    cr.new_sub_path();
    cr.arc(x + w - r, y + r, r, -std::f64::consts::FRAC_PI_2, 0.0);
    cr.arc(x + w - r, y + h - r, r, 0.0, std::f64::consts::FRAC_PI_2);
    cr.arc(
        x + r,
        y + h - r,
        r,
        std::f64::consts::FRAC_PI_2,
        std::f64::consts::PI,
    );
    cr.arc(
        x + r,
        y + r,
        r,
        std::f64::consts::PI,
        1.5 * std::f64::consts::PI,
    );
    cr.close_path();
}

/// The device as the person holds it, turned `turn` quarter turns, with its buttons where they
/// are seen. With `mark_next`, the button for next page is filled. Buttons on one edge are drawn
/// in their order, spread out, since data files give their order more surely than their places.
fn device_picture(
    ui: &Ui,
    preview: &[crate::control::PreviewButton],
    turn: usize,
    mark_next: bool,
) -> gtk4::DrawingArea {
    let a = gtk4::DrawingArea::new();
    let long = ui.px(36.0);
    let short = ui.px(27.0);
    let upright = turn.is_multiple_of(2);
    let (w, h) = if upright {
        (short, long)
    } else {
        (long, short)
    };
    a.set_content_width(w);
    a.set_content_height(h);
    a.set_halign(gtk4::Align::Center);
    a.set_valign(gtk4::Align::Center);
    // Each button: its edge (0 left, 1 right, 2 top, 3 bottom), place along it, and next.
    let mut buttons: Vec<(u8, f64, bool)> = preview
        .iter()
        .filter_map(|p| {
            let (x, y) = *p.seen.get(turn)?;
            let next = *p.next.get(turn)? && mark_next;
            let edge = if x < 0.01 {
                0
            } else if x > 0.99 {
                1
            } else if y < 0.01 {
                2
            } else {
                3
            };
            let along = if edge < 2 { y } else { x };
            Some((edge, along, next))
        })
        .collect();
    buttons.sort_by(|p, q| p.0.cmp(&q.0).then(p.1.total_cmp(&q.1)));
    let (fg, bg) = (ui.tokens.colors.text, ui.tokens.colors.background);
    let line = f64::from(ui.tokens.border.max(1)) * 1.5;
    let pad = f64::from(ui.px(3.0));
    let (dw, dh) = (f64::from(w), f64::from(h));
    a.set_draw_func(move |_, cr, w, h| {
        // The device keeps its shape in the middle of whatever room it is given.
        let (ox, oy) = ((f64::from(w) - dw) / 2.0, (f64::from(h) - dh) / 2.0);
        let (bx, by, bw, bh) = (ox + pad, oy + pad, dw - 2.0 * pad, dh - 2.0 * pad);
        rounded(cr, bx, by, bw, bh, pad);
        set(cr, bg);
        let _ = cr.fill_preserve();
        set(cr, fg);
        cr.set_line_width(line);
        let _ = cr.stroke();
        let inset = pad * 0.8;
        rounded(
            cr,
            bx + inset,
            by + inset,
            bw - 2.0 * inset,
            bh - 2.0 * inset,
            pad * 0.3,
        );
        let _ = cr.stroke();
        for edge in 0..4u8 {
            let on_edge: Vec<&(u8, f64, bool)> = buttons.iter().filter(|b| b.0 == edge).collect();
            let n = on_edge.len() as f64;
            let size = 0.6 / n.max(1.0);
            let thick = pad * 1.1;
            for (i, b) in on_edge.iter().enumerate() {
                // Spread over the middle of the edge, in order, with a small gap between.
                let start = 0.2 + size * i as f64 + size * 0.05;
                let len = size * 0.9;
                let (x, y, bw2, bh2) = match edge {
                    0 => (bx - thick / 2.0, by + bh * start, thick, bh * len),
                    1 => (bx + bw - thick / 2.0, by + bh * start, thick, bh * len),
                    2 => (bx + bw * start, by - thick / 2.0, bw * len, thick),
                    _ => (bx + bw * start, by + bh - thick / 2.0, bw * len, thick),
                };
                rounded(cr, x, y, bw2, bh2, thick / 3.0);
                set(cr, if b.2 { fg } else { bg });
                let _ = cr.fill_preserve();
                set(cr, fg);
                let _ = cr.stroke();
            }
        }
    });
    ui.decorative(&a);
    a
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
