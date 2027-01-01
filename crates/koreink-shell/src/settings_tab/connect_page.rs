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
        tr!(
            t,
            "shell-clock",
            hours = format!("{:02}", then.hour()),
            minutes = format!("{:02}", then.minute())
        )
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
}
