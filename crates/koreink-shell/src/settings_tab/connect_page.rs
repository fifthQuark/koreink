// SPDX-License-Identifier: MIT OR Apache-2.0
//! Settings > Connections > Phones and Computers (docs/22, first part): the switch, paired and
//! available devices, pairing, Add by Address, Refresh, and a paired device's page.

use std::rc::Rc;

use gtk4::prelude::*;
use koreink_text::tr;

use super::{Screen, SettingsTab};
use crate::connect::{Dev, quoted};
use crate::ui::{Group, Ui};

impl SettingsTab {
    /// The row's words in Connections.
    pub(super) fn connect_words(&self) -> String {
        let t = &self.text;
        if !crate::connect::enabled() {
            return tr!(t, "shell-connect-off");
        }
        let devs = crate::connect::get()
            .map(|c| c.devices())
            .unwrap_or_default();
        match devs.iter().find(|d| d.paired && d.connected) {
            Some(d) => quoted(t, &d.name),
            None => tr!(t, "shell-connect-on"),
        }
    }

    /// The devices changed: redraw if a Phones and Computers page shows.
    pub fn connect_changed(&self) {
        if matches!(
            self.stack.borrow().last(),
            Some(Screen::Phones | Screen::ConnectDevice(_))
        ) {
            self.redraw();
        }
    }

    fn dev_row(self: &Rc<Self>, ui: &Ui, d: &Dev) -> gtk4::Widget {
        let t = &self.text;
        let value = if let Some(code) = crate::connect::get().and_then(|c| c.waiting_code(&d.id)) {
            tr!(t, "shell-connect-waiting-code", code = code)
        } else if d.paired && d.connected {
            tr!(t, "shell-connect-connected")
        } else {
            tr!(t, "shell-connect-away")
        };
        let b = ui.row(&quoted(t, &d.name), &value, true);
        if let Some(inner) = b.child().and_downcast::<gtk4::Box>() {
            let icon = ui.icon(d.icon(), 4.0);
            ui.decorative(&icon);
            inner.prepend(&icon);
        }
        self.opens(&b, Screen::ConnectDevice(d.id.clone()));
        b.upcast()
    }

    fn available_row(self: &Rc<Self>, ui: &Ui, d: &Dev) -> gtk4::Widget {
        let t = &self.text;
        let row = gtk4::Box::new(gtk4::Orientation::Horizontal, ui.tokens.gap as i32 * 2);
        row.add_css_class("ki-row");
        let icon = ui.icon(d.icon(), 4.0);
        ui.decorative(&icon);
        row.append(&icon);
        let name = gtk4::Label::new(Some(&quoted(t, &d.name)));
        name.set_hexpand(true);
        name.set_xalign(0.0);
        row.append(&name);
        if let Some(code) = crate::connect::get().and_then(|c| c.waiting_code(&d.id)) {
            row.append(&gtk4::Label::new(Some(&tr!(
                t,
                "shell-connect-waiting-code",
                code = code
            ))));
        } else {
            let pair = ui.button(&tr!(t, "shell-connect-pair"), false);
            ui.named(
                &pair,
                &tr!(t, "shell-connect-pair-with", name = quoted(t, &d.name)),
            );
            let id = d.id.clone();
            pair.connect_clicked(move |_| {
                if let Some(c) = crate::connect::get() {
                    c.pair(&id);
                }
            });
            row.append(&pair);
        }
        row.upcast()
    }

    pub(super) fn phones_page(self: &Rc<Self>, ui: &Ui, page: &gtk4::Box) {
        let t = &self.text;
        page.append(&self.title_row(ui, &tr!(t, "shell-connect-title")));
        let on = crate::connect::enabled();
        let switch = ui.switch_row(&tr!(t, "shell-connect-title"), on);
        if let Some(sw) = switch.last_child().and_downcast::<gtk4::ToggleButton>() {
            let me = Rc::clone(self);
            sw.connect_toggled(move |b| {
                if let Some(c) = crate::connect::get() {
                    c.set_enabled(b.is_active());
                }
                me.redraw();
            });
        }
        let name = ui.row(
            &tr!(t, "shell-connect-this-device"),
            &crate::connect::device_name(),
            false,
        );
        let mut parts: Vec<gtk4::Widget> = vec![
            ui.list(vec![Group {
                heading: None,
                rows: vec![switch.upcast(), name.upcast()],
            }])
            .upcast(),
        ];
        parts.push(self.para(ui, &tr!(t, "shell-connect-about")).upcast());
        if on {
            let devs = crate::connect::get()
                .map(|c| c.devices())
                .unwrap_or_default();
            let paired: Vec<gtk4::Widget> = devs
                .iter()
                .filter(|d| d.paired)
                .map(|d| self.dev_row(ui, d))
                .collect();
            let near: Vec<gtk4::Widget> = devs
                .iter()
                .filter(|d| !d.paired)
                .map(|d| self.available_row(ui, d))
                .collect();
            let mut groups = Vec::new();
            if !paired.is_empty() {
                groups.push(Group {
                    heading: Some(tr!(t, "shell-connect-paired-heading")),
                    rows: paired,
                });
            }
            if !near.is_empty() {
                groups.push(Group {
                    heading: Some(tr!(t, "shell-connect-available")),
                    rows: near,
                });
            }
            if groups.is_empty() {
                parts.push(self.para(ui, &tr!(t, "shell-connect-none")).upcast());
            } else {
                parts.push(ui.list(groups).upcast());
            }
            let buttons = gtk4::Box::new(gtk4::Orientation::Horizontal, ui.tokens.gap as i32 * 2);
            buttons.set_homogeneous(true);
            let add = ui.button(&tr!(t, "shell-connect-add"), false);
            self.opens(&add, Screen::ConnectAddress);
            let refresh = ui.button(&tr!(t, "shell-connect-refresh"), false);
            refresh.connect_clicked(|_| {
                if let Some(c) = crate::connect::get() {
                    c.refresh();
                }
            });
            buttons.append(&add);
            buttons.append(&refresh);
            parts.push(buttons.upcast());
        }
        for p in parts {
            page.append(&p);
        }
    }

    pub(super) fn connect_device_page(self: &Rc<Self>, ui: &Ui, page: &gtk4::Box, id: &str) {
        let t = &self.text;
        let devs = crate::connect::get()
            .map(|c| c.devices())
            .unwrap_or_default();
        let Some(d) = devs.into_iter().find(|d| d.id == id) else {
            page.append(&self.title_row(ui, &tr!(t, "shell-connect-title")));
            page.append(&self.para(ui, &tr!(t, "shell-connect-gone")));
            return;
        };
        page.append(&self.title_row(ui, &quoted(t, &d.name)));
        let mut rows: Vec<gtk4::Widget> = Vec::new();
        let state = if d.connected {
            tr!(t, "shell-connect-connected")
        } else {
            tr!(t, "shell-connect-away")
        };
        rows.push(
            ui.row(&tr!(t, "shell-connect-state"), &state, false)
                .upcast(),
        );
        if let Some((charge, charging)) = d.battery {
            let words = if charging {
                tr!(
                    t,
                    "shell-connect-battery-charging",
                    percent = u32::from(charge)
                )
            } else {
                tr!(t, "shell-connect-battery-left", percent = u32::from(charge))
            };
            rows.push(
                ui.row(&tr!(t, "shell-connect-battery"), &words, false)
                    .upcast(),
            );
        }
        // Files on their way, updated at most every 2 seconds (docs/22).
        for m in crate::connect::get()
            .map(|c| c.moving(&d.id))
            .unwrap_or_default()
        {
            let name = if m.incoming {
                tr!(
                    t,
                    "shell-connect-receiving",
                    file = crate::connect::isolated(&m.file)
                )
            } else {
                tr!(
                    t,
                    "shell-connect-sending",
                    file = crate::connect::isolated(&m.file)
                )
            };
            let value = tr!(t, "shell-connect-battery-left", percent = m.percent());
            rows.push(ui.row(&name, &value, false).upcast());
        }
        let open = ui.switch_row(
            &tr!(t, "shell-connect-open-books"),
            crate::connect::open_books(&d.id),
        );
        if let Some(sw) = open.last_child().and_downcast::<gtk4::ToggleButton>() {
            let id = d.id.clone();
            sw.connect_toggled(move |b| crate::connect::set_open_books(&id, b.is_active()));
        }
        rows.push(open.upcast());
        page.append(&ui.list(vec![Group {
            heading: None,
            rows,
        }]));
        let buttons = gtk4::Box::new(gtk4::Orientation::Horizontal, ui.tokens.gap as i32 * 2);
        buttons.set_homogeneous(true);
        let ping = ui.button(&tr!(t, "shell-connect-ping-button"), false);
        ping.set_sensitive(d.connected);
        let pid = d.id.clone();
        let me = Rc::clone(self);
        ping.connect_clicked(move |_| {
            if let Some(c) = crate::connect::get() {
                c.ping(&pid);
            }
            me.note
                .replace(Some(tr!(&me.text, "shell-connect-ping-sent")));
            me.redraw();
        });
        let unpair = ui.button(&tr!(t, "shell-connect-unpair"), false);
        let uid = d.id.clone();
        let me = Rc::clone(self);
        unpair.connect_clicked(move |_| {
            if let Some(c) = crate::connect::get() {
                c.unpair(&uid);
            }
            me.back();
        });
        buttons.append(&ping);
        buttons.append(&unpair);
        page.append(&buttons);
        page.append(&self.para(ui, &tr!(t, "shell-connect-send-how")));
    }

    pub(super) fn connect_address_page(self: &Rc<Self>, ui: &Ui, page: &gtk4::Box) {
        let t = &self.text;
        page.append(&self.title_row(ui, &tr!(t, "shell-connect-add")));
        page.append(&self.para(ui, &tr!(t, "shell-connect-add-about")));
        let field = ui.field();
        let words = tr!(t, "shell-connect-address");
        ui.named(&field, &words);
        field.set_placeholder_text(Some(&words));
        page.append(&field);
        let add = ui.button(&tr!(t, "shell-connect-add-button"), true);
        let me = Rc::clone(self);
        let f2 = field.clone();
        let go = Rc::new(move || {
            let ok = crate::connect::get().is_some_and(|c| c.add_address(&f2.text()));
            if ok {
                me.back();
            } else {
                me.note
                    .replace(Some(tr!(&me.text, "shell-connect-address-bad")));
                me.redraw();
            }
        });
        let g = Rc::clone(&go);
        add.connect_clicked(move |_| g());
        field.connect_activate(move |_| go());
        page.append(&add);
    }
}
