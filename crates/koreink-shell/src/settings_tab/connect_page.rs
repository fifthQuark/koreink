// SPDX-License-Identifier: MIT OR Apache-2.0
//! Settings > Connections > Phones and Computers (docs/22, first part): the switch, paired and
//! available devices, pairing, Add by Address, Refresh, and a paired device's page.

use std::cell::Cell;
use std::rc::Rc;

use gtk4::prelude::*;
use koreink_text::tr;
use serde_json::json;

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
            Some(
                Screen::Phones
                    | Screen::ConnectDevice(_)
                    | Screen::Messages(_)
                    | Screen::Conversation(..)
                    | Screen::TheirCommands(_)
            )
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
        // This device's name, as others see it, can be changed here (the owner).
        let name = gtk4::Box::new(gtk4::Orientation::Horizontal, ui.tokens.gap as i32 * 2);
        name.add_css_class("ki-row");
        let label = gtk4::Label::new(Some(&tr!(t, "shell-connect-this-device")));
        label.set_xalign(0.0);
        let field = ui.field();
        ui.named(&field, &tr!(t, "shell-connect-this-device"));
        field.set_text(&crate::connect::device_name());
        field.set_max_length(32);
        field.set_hexpand(true);
        let me = Rc::clone(self);
        field.connect_activate(move |f| {
            let saved = crate::connect::save_device_name(&f.text());
            if saved && let Some(c) = crate::connect::get() {
                c.restart();
            }
            let note = if saved {
                tr!(&me.text, "shell-connect-name-saved")
            } else {
                tr!(&me.text, "shell-connect-name-empty")
            };
            me.note.replace(Some(note));
            me.redraw();
        });
        name.append(&label);
        name.append(&field);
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
            let on = crate::connect::actions(t)
                .iter()
                .filter(|(k, _)| crate::connect::in_list(crate::connect::COMMANDS, k))
                .count();
            let value = if on == 0 {
                tr!(t, "shell-connect-commands-none")
            } else {
                tr!(t, "shell-connect-commands-some", count = on as u32)
            };
            let row = ui.row(&tr!(t, "shell-connect-commands"), &value, true);
            self.opens(&row, Screen::ConnectCommands);
            parts.push(
                ui.list(vec![Group {
                    heading: None,
                    rows: vec![row.upcast()],
                }])
                .upcast(),
            );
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
        if let Some((kind, strength)) = &d.signal {
            let words = tr!(
                t,
                "shell-connect-signal-value",
                kind = kind.clone(),
                bars = u32::from(*strength)
            );
            rows.push(
                ui.row(&tr!(t, "shell-connect-signal"), &words, false)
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
        // What it may do (`KdeDeviceMore`): the phone's notifications and calls here, at first on;
        // this device's notifications on it, at first off, as in KDE.
        for (key, on_at_first, words) in [
            (
                crate::connect::NOTES_OFF,
                true,
                tr!(t, "shell-connect-notes-here"),
            ),
            (
                crate::connect::SEND_NOTES,
                false,
                tr!(t, "shell-connect-notes-there"),
            ),
            (
                crate::connect::CALLS_OFF,
                true,
                tr!(t, "shell-connect-calls"),
            ),
            (
                crate::connect::CLIPBOARD_AUTO,
                false,
                tr!(t, "shell-connect-clipboard-auto"),
            ),
            (
                crate::connect::INPUT_OFF,
                true,
                tr!(t, "shell-connect-input-here"),
            ),
        ] {
            let listed = crate::connect::in_list(key, &d.id);
            let row = ui.switch_row(&words, listed != on_at_first);
            if let Some(sw) = row.last_child().and_downcast::<gtk4::ToggleButton>() {
                let id = d.id.clone();
                sw.connect_toggled(move |b| {
                    crate::connect::set_in_list(key, &id, b.is_active() != on_at_first);
                });
            }
            rows.push(row.upcast());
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
        if d.kind == "phone" {
            let messages = ui.button(&tr!(t, "shell-connect-messages"), false);
            messages.set_sensitive(d.connected && !crate::people::locked());
            self.opens(&messages, Screen::Messages(d.id.clone()));
            buttons.append(&messages);
        }
        buttons.append(&ping);
        buttons.append(&unpair);
        page.append(&buttons);
        // Ring it, send the clipboard, and for a computer lock it or run its commands.
        let more = gtk4::Box::new(gtk4::Orientation::Horizontal, ui.tokens.gap as i32 * 2);
        more.set_homogeneous(true);
        let find = ui.button(&tr!(t, "shell-connect-ring"), false);
        let clip = ui.button(&tr!(t, "shell-connect-send-clipboard"), false);
        for b in [&find, &clip] {
            b.set_sensitive(d.connected && !crate::people::locked());
        }
        let (i1, i2) = (d.id.clone(), d.id.clone());
        let me = Rc::clone(self);
        find.connect_clicked(move |_| {
            if let Some(c) = crate::connect::get() {
                c.find(&i1);
            }
            me.note
                .replace(Some(tr!(&me.text, "shell-connect-ringing")));
            me.redraw();
        });
        let me = Rc::clone(self);
        clip.connect_clicked(move |_| {
            if let Some(c) = crate::connect::get() {
                c.send_clipboard(&i2);
            }
            me.note
                .replace(Some(tr!(&me.text, "shell-connect-clipboard-sent")));
            me.redraw();
        });
        more.append(&find);
        more.append(&clip);
        if d.kind != "phone" {
            let lock = ui.button(&tr!(t, "shell-connect-lock-it"), false);
            lock.set_sensitive(d.connected);
            let i3 = d.id.clone();
            lock.connect_clicked(move |_| {
                if let Some(c) = crate::connect::get() {
                    c.lock_them(&i3);
                }
            });
            let cmds = ui.button(&tr!(t, "shell-connect-their-commands"), false);
            cmds.set_sensitive(d.connected && !crate::people::locked());
            self.opens(&cmds, Screen::TheirCommands(d.id.clone()));
            more.append(&lock);
            more.append(&cmds);
        }
        page.append(&more);
        // This device as the computer's touchpad, keyboard or presenter remote (docs/22, part 5).
        if d.kind != "phone" {
            let input = gtk4::Box::new(gtk4::Orientation::Horizontal, ui.tokens.gap as i32 * 2);
            input.set_homogeneous(true);
            let pad = ui.button(&tr!(t, "shell-connect-touchpad"), false);
            let present = ui.button(&tr!(t, "shell-connect-presenter"), false);
            for b in [&pad, &present] {
                b.set_sensitive(d.connected && !crate::people::locked());
            }
            self.opens(&pad, Screen::Touchpad(d.id.clone()));
            self.opens(&present, Screen::Presenter(d.id.clone()));
            input.append(&pad);
            input.append(&present);
            page.append(&input);
        }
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

/// When a message came: the time today, else the date.
fn when(t: &koreink_text::Text, ms: i64) -> String {
    let Ok(then) = gtk4::glib::DateTime::from_unix_local(ms / 1000) else {
        return String::new();
    };
    let today = gtk4::glib::DateTime::now_local().is_ok_and(|n| n.ymd() == then.ymd());
    if today {
        crate::topbar::clock_now(t, then.hour(), then.minute())
    } else {
        then.format("%x").map(|s| s.to_string()).unwrap_or_default() // text-check: not for people (a date format)
    }
}

impl SettingsTab {
    /// Messages through a phone (`KdeMessages`): the conversations, newest first.
    pub(super) fn messages_page(self: &Rc<Self>, ui: &Ui, page: &gtk4::Box, id: &str) {
        let t = &self.text;
        page.append(&self.title_row(ui, &tr!(t, "shell-connect-messages")));
        let Some(c) = crate::connect::get() else {
            return;
        };
        let phone = c.devices().into_iter().find(|d| d.id == id);
        let name = phone
            .as_ref()
            .map(|d| quoted(t, &d.name))
            .unwrap_or_default();
        page.append(&self.para(ui, &tr!(t, "shell-connect-through", name = name)));
        let list = c.conversations(id);
        if list.is_empty() {
            // Asked each time the page opens; the phone answers with its newest of each.
            c.ask_messages(id, None);
            page.append(&self.para(ui, &tr!(t, "shell-connect-messages-none")));
            return;
        }
        let rows: Vec<gtk4::Widget> = list
            .iter()
            .take(8)
            .map(|m| {
                let preview = if m.body.is_empty() && m.attachments > 0 {
                    tr!(t, "shell-connect-picture")
                } else {
                    m.body.lines().next().unwrap_or_default().to_owned()
                };
                let b = ui.row(&m.who(), &when(t, m.date), true);
                ui.named(
                    &b,
                    &tr!(
                        t,
                        "shell-connect-conversation-with",
                        who = m.who(),
                        last = preview.clone()
                    ),
                );
                if let Some(inner) = b.child().and_downcast::<gtk4::Box>()
                    && let Some(first) = inner.first_child().and_downcast::<gtk4::Label>()
                {
                    // The last message under the name, as drawn.
                    first.set_text(&format!("{}\n{preview}", m.who())); // text-check: not for people (two lines)
                    if !m.read {
                        first.add_css_class("ki-unread");
                    }
                }
                self.opens(&b, Screen::Conversation(id.to_owned(), m.thread));
                b.upcast()
            })
            .collect();
        page.append(&ui.list(vec![Group {
            heading: None,
            rows,
        }]));
        let refresh = ui.button(&tr!(t, "shell-connect-refresh"), false);
        let (c2, i2) = (Rc::clone(&c), id.to_owned());
        refresh.connect_clicked(move |_| c2.ask_messages(&i2, None));
        page.append(&refresh);
    }

    /// One conversation (`KdeConversation`): the newest messages, and a field to answer.
    pub(super) fn conversation_page(
        self: &Rc<Self>,
        ui: &Ui,
        page: &gtk4::Box,
        id: &str,
        thread: i64,
    ) {
        let t = &self.text;
        let Some(c) = crate::connect::get() else {
            return;
        };
        let all = c.conversation(id, thread);
        let who = all.last().map(crate::connect::Sms::who).unwrap_or_default();
        page.append(&self.title_row(ui, &who));
        if all.len() < 2 {
            c.ask_messages(id, Some(thread));
        }
        let list = gtk4::Box::new(gtk4::Orientation::Vertical, ui.tokens.gap as i32 * 2);
        // The newest that fit a page; drawn once, never scrolled or animated (docs/22).
        let start = all.len().saturating_sub(6);
        for m in all.iter().skip(start) {
            let body = if m.body.is_empty() && m.attachments > 0 {
                tr!(t, "shell-connect-picture")
            } else {
                m.body.clone()
            };
            let bubble = gtk4::Label::new(Some(&body));
            bubble.set_wrap(true);
            bubble.set_wrap_mode(gtk4::pango::WrapMode::WordChar);
            bubble.set_max_width_chars(28);
            bubble.set_xalign(0.0);
            bubble.add_css_class("ki-bubble");
            let time = gtk4::Label::new(Some(&when(t, m.date)));
            time.add_css_class("ki-bubble-time");
            let one = gtk4::Box::new(gtk4::Orientation::Vertical, ui.tokens.gap as i32 / 2);
            let side = if m.sent {
                bubble.add_css_class("ki-bubble-mine");
                gtk4::Align::End
            } else {
                gtk4::Align::Start
            };
            one.set_halign(side);
            bubble.set_halign(side);
            time.set_halign(side);
            one.append(&bubble);
            one.append(&time);
            list.append(&one);
        }
        // The newest sit just above the field, as in a chat.
        let room = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
        room.set_vexpand(true);
        page.append(&room);
        page.append(&list);
        let Some(last) = all.last() else { return };
        let addresses = last.addresses.clone();
        let row = gtk4::Box::new(gtk4::Orientation::Horizontal, ui.tokens.gap as i32 * 2);
        let field = ui.field();
        let words = tr!(t, "shell-connect-message");
        ui.named(&field, &words);
        field.set_placeholder_text(Some(&words));
        field.set_hexpand(true);
        let sendb = ui.button(&tr!(t, "shell-connect-send"), true);
        let me = Rc::clone(self);
        let (f2, i2) = (field.clone(), id.to_owned());
        let go = Rc::new(move || {
            let text = f2.text().to_string();
            if text.trim().is_empty() {
                return;
            }
            c.send_sms(&i2, &addresses, &text);
            f2.set_text("");
            me.note
                .replace(Some(tr!(&me.text, "shell-connect-message-sent")));
            me.redraw();
        });
        let g = Rc::clone(&go);
        sendb.connect_clicked(move |_| g());
        field.connect_activate(move |_| go());
        row.append(&field);
        row.append(&sendb);
        page.append(&row);
    }
}

impl SettingsTab {
    /// Which of Kore Ink's actions paired phones and computers may run (docs/22), none at first.
    pub(super) fn connect_commands_page(self: &Rc<Self>, ui: &Ui, page: &gtk4::Box) {
        let t = &self.text;
        page.append(&self.title_row(ui, &tr!(t, "shell-connect-commands")));
        page.append(&self.para(ui, &tr!(t, "shell-connect-commands-about")));
        let rows: Vec<gtk4::Widget> = crate::connect::actions(t)
            .into_iter()
            .map(|(key, name)| {
                let row = ui.switch_row(
                    &name,
                    crate::connect::in_list(crate::connect::COMMANDS, &key),
                );
                if let Some(sw) = row.last_child().and_downcast::<gtk4::ToggleButton>() {
                    sw.connect_toggled(move |b| {
                        crate::connect::set_in_list(crate::connect::COMMANDS, &key, b.is_active());
                        if let Some(c) = crate::connect::get() {
                            c.send_commands();
                        }
                    });
                }
                row.upcast()
            })
            .collect();
        page.append(&ui.list(vec![Group {
            heading: None,
            rows,
        }]));
    }

    /// A computer's own commands, as it lists them; a tap runs one there.
    pub(super) fn their_commands_page(self: &Rc<Self>, ui: &Ui, page: &gtk4::Box, id: &str) {
        let t = &self.text;
        page.append(&self.title_row(ui, &tr!(t, "shell-connect-their-commands")));
        let Some(c) = crate::connect::get() else {
            return;
        };
        let list = c.their_commands(id);
        if list.is_empty() {
            c.ask_theirs(id);
            page.append(&self.para(ui, &tr!(t, "shell-connect-their-commands-none")));
            return;
        }
        let rows: Vec<gtk4::Widget> = list
            .into_iter()
            .take(10)
            .map(|(key, name)| {
                let row = ui.row(&name, "", false);
                let (c2, i2) = (Rc::clone(&c), id.to_owned());
                let me = Rc::clone(self);
                row.connect_clicked(move |_| {
                    c2.run_theirs(&i2, &key);
                    me.note
                        .replace(Some(tr!(&me.text, "shell-connect-command-sent")));
                    me.redraw();
                });
                row.upcast()
            })
            .collect();
        page.append(&ui.list(vec![Group {
            heading: None,
            rows,
        }]));
    }

    /// This device as a computer's touchpad and keyboard (`KdeTouchpad`). A finger's moves are
    /// sent and nothing here is redrawn while it moves.
    pub(super) fn touchpad_page(self: &Rc<Self>, ui: &Ui, page: &gtk4::Box, id: &str) {
        let t = &self.text;
        let name = crate::connect::get()
            .and_then(|c| c.devices().into_iter().find(|d| d.id == id))
            .map(|d| d.name)
            .unwrap_or_default();
        page.append(&self.title_row(
            ui,
            &tr!(
                t,
                "shell-connect-touchpad-for",
                name = crate::connect::isolated(&name)
            ),
        ));
        page.append(&self.para(ui, &tr!(t, "shell-connect-touchpad-about")));
        let Some(c) = crate::connect::get() else {
            return;
        };
        let area = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
        area.add_css_class("ki-tablet-area");
        area.set_vexpand(true);
        ui.named(&area, &tr!(t, "shell-connect-touchpad-area"));
        // One finger: the change since the last update, a little faster than the finger.
        let drag = gtk4::GestureDrag::new();
        let last = Rc::new(Cell::new((0.0, 0.0)));
        let moved = Rc::new(Cell::new(false));
        let (l, m) = (Rc::clone(&last), Rc::clone(&moved));
        drag.connect_drag_begin(move |_, _, _| {
            l.set((0.0, 0.0));
            m.set(false);
        });
        let (c2, i2, l, m) = (
            Rc::clone(&c),
            id.to_owned(),
            Rc::clone(&last),
            Rc::clone(&moved),
        );
        drag.connect_drag_update(move |_, x, y| {
            let (px, py) = l.get();
            let (dx, dy) = (x - px, y - py);
            l.set((x, y));
            if dx.abs() + dy.abs() > 1.0 {
                m.set(true);
            }
            c2.pad(&i2, json!({"do": "move", "dx": dx * 2.0, "dy": dy * 2.0}));
        });
        // A tap that did not move is a click.
        let (c2, i2, m) = (Rc::clone(&c), id.to_owned(), Rc::clone(&moved));
        drag.connect_drag_end(move |_, _, _| {
            if !m.get() {
                c2.pad(&i2, json!({"do": "click", "button": "left"}));
            }
        });
        area.add_controller(drag);
        // Two fingers scroll: the move of the point between them.
        let two = gtk4::GestureZoom::new();
        let mid = Rc::new(Cell::new(None::<f64>));
        let md = Rc::clone(&mid);
        two.connect_begin(move |g, _| md.set(g.bounding_box_center().map(|(_, y)| y)));
        let (c2, i2, md) = (Rc::clone(&c), id.to_owned(), Rc::clone(&mid));
        two.connect_update(move |g, _| {
            if let (Some(was), Some((_, y))) = (md.get(), g.bounding_box_center()) {
                md.set(Some(y));
                c2.pad(&i2, json!({"do": "scroll", "dy": was - y}));
            }
        });
        let md = Rc::clone(&mid);
        two.connect_end(move |_, _| md.set(None));
        area.add_controller(two);
        page.append(&area);
        let buttons = gtk4::Box::new(gtk4::Orientation::Horizontal, ui.tokens.gap as i32 * 2);
        buttons.set_homogeneous(true);
        for (words, what) in [
            (
                tr!(t, "shell-connect-left-click"),
                json!({"do": "click", "button": "left"}),
            ),
            (
                tr!(t, "shell-connect-right-click"),
                json!({"do": "click", "button": "right"}),
            ),
        ] {
            let b = ui.button(&words, false);
            let (c2, i2) = (Rc::clone(&c), id.to_owned());
            b.connect_clicked(move |_| c2.pad(&i2, what.clone()));
            buttons.append(&b);
        }
        let keyboard = ui.button(&tr!(t, "shell-connect-keyboard"), false);
        buttons.append(&keyboard);
        page.append(&buttons);
        // Keyboard: a field whose text goes with Send or Enter, and a few keys a field cannot send.
        let typing = gtk4::Box::new(gtk4::Orientation::Vertical, ui.tokens.gap as i32 * 2);
        typing.set_visible(false);
        let line = gtk4::Box::new(gtk4::Orientation::Horizontal, ui.tokens.gap as i32 * 2);
        let field = ui.field();
        let words = tr!(t, "shell-connect-type-there");
        ui.named(&field, &words);
        field.set_placeholder_text(Some(&words));
        field.set_hexpand(true);
        let send = ui.button(&tr!(t, "shell-connect-type-send"), true);
        let go = {
            let (c2, i2, f) = (Rc::clone(&c), id.to_owned(), field.clone());
            Rc::new(move || {
                let text = f.text();
                if !text.is_empty() {
                    c2.pad(&i2, json!({"do": "type", "text": text.as_str()}));
                    f.set_text("");
                }
            })
        };
        let g = Rc::clone(&go);
        send.connect_clicked(move |_| g());
        field.connect_activate(move |_| go());
        line.append(&field);
        line.append(&send);
        typing.append(&line);
        let keys = gtk4::Box::new(gtk4::Orientation::Horizontal, ui.tokens.gap as i32 * 2);
        keys.set_homogeneous(true);
        for (words, code) in [
            (tr!(t, "shell-connect-key-backspace"), 14),
            (tr!(t, "shell-connect-key-enter"), 28),
            (tr!(t, "shell-connect-key-escape"), 1),
        ] {
            let b = ui.button(&words, false);
            let (c2, i2) = (Rc::clone(&c), id.to_owned());
            b.connect_clicked(move |_| c2.pad(&i2, json!({"do": "key", "code": code})));
            keys.append(&b);
        }
        typing.append(&keys);
        page.append(&typing);
        let (ty, f) = (typing.clone(), field.clone());
        keyboard.connect_clicked(move |_| {
            ty.set_visible(!ty.is_visible());
            if ty.is_visible() {
                f.grab_focus();
            }
        });
    }

    /// This device as a presenter remote for a computer (`KdePresenter`): large Back and Next,
    /// the page turn buttons, and the pen held above the screen moving the computer's pointer.
    pub(super) fn presenter_page(self: &Rc<Self>, ui: &Ui, page: &gtk4::Box, id: &str) {
        let t = &self.text;
        let name = crate::connect::get()
            .and_then(|c| c.devices().into_iter().find(|d| d.id == id))
            .map(|d| d.name)
            .unwrap_or_default();
        page.append(&self.title_row(
            ui,
            &tr!(
                t,
                "shell-connect-presenter-for",
                name = crate::connect::isolated(&name)
            ),
        ));
        let Some(c) = crate::connect::get() else {
            return;
        };
        let big = gtk4::Box::new(gtk4::Orientation::Horizontal, ui.tokens.gap as i32 * 2);
        big.set_homogeneous(true);
        big.set_vexpand(true);
        // Page Up and Page Down, which presentation programs take as back and next.
        let mut next = None;
        for (words, code) in [
            (tr!(t, "shell-connect-present-back"), 104),
            (tr!(t, "shell-connect-present-next"), 109),
        ] {
            let b = ui.button(&words, false);
            b.set_vexpand(true);
            let (c2, i2) = (Rc::clone(&c), id.to_owned());
            b.connect_clicked(move |_| c2.pad(&i2, json!({"do": "key", "code": code})));
            big.append(&b);
            next = Some(b);
        }
        // The page turn buttons reach this page as Page Up and Page Down, or arrows.
        let keys = gtk4::EventControllerKey::new();
        keys.set_propagation_phase(gtk4::PropagationPhase::Capture);
        let (c2, i2) = (Rc::clone(&c), id.to_owned());
        keys.connect_key_pressed(move |_, key, _, _| {
            use gtk4::gdk::Key;
            let code = match key {
                Key::Page_Up | Key::Left | Key::Up => 104,
                Key::Page_Down | Key::Right | Key::Down => 109,
                _ => return gtk4::glib::Propagation::Proceed,
            };
            c2.pad(&i2, json!({"do": "key", "code": code}));
            gtk4::glib::Propagation::Stop
        });
        page.add_controller(keys);
        // The pen held just above the screen points: a part of this page is the same part of the
        // computer's screen. Touching with it or a finger does not point.
        let hover = gtk4::EventControllerMotion::new();
        let last = Rc::new(Cell::new(None::<(f64, f64)>));
        let (c2, i2, l, p) = (Rc::clone(&c), id.to_owned(), Rc::clone(&last), page.clone());
        hover.connect_motion(move |m, x, y| {
            let pen = m
                .current_event_device()
                .is_some_and(|d| d.source() == gtk4::gdk::InputSource::Pen);
            if !pen {
                return;
            }
            if let Some((px, py)) = l.get() {
                let (w, h) = (f64::from(p.width().max(1)), f64::from(p.height().max(1)));
                c2.present(&i2, Some(((x - px) / w, (y - py) / h)));
            }
            l.set(Some((x, y)));
        });
        let (c2, i2, l) = (Rc::clone(&c), id.to_owned(), Rc::clone(&last));
        hover.connect_leave(move |_| {
            l.set(None);
            c2.present(&i2, None);
        });
        page.add_controller(hover);
        page.append(&big);
        page.append(&self.para(ui, &tr!(t, "shell-connect-present-about")));
        let done = ui.button(&tr!(t, "shell-connect-present-done"), true);
        let me = Rc::clone(self);
        done.connect_clicked(move |_| me.back());
        page.append(&done);
        if let Some(n) = next {
            n.grab_focus();
        }
    }
}
